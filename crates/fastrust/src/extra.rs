//! Shared request dependencies, HTTP errors and streaming responses.
#[cfg(any(feature = "multipart", feature = "ws"))]
use crate::ApiInput;
pub use crate::background::{BackgroundTasks, background_task_scope};
pub use crate::dependency::{DependencyOverride, Depends, RequestScoped, request_scope};
use crate::{ApiOutput, OperationDoc, Schemas, response::on_body_complete};
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response, Sse},
};
use std::future::Future;

/// A status and a public message, serialized as `{"detail":"..."}`.
/// Log internal diagnostics separately.
#[derive(Debug, Clone)]
pub struct HttpError<T = String> {
    pub status: StatusCode,
    pub detail: T,
}
impl HttpError {
    pub fn new(status: StatusCode, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
        }
    }
}
impl<T> HttpError<T> {
    /// Preserve a structured JSON detail such as a public domain error.
    pub fn with_detail(status: StatusCode, detail: T) -> Self {
        Self { status, detail }
    }

    /// Attach response headers (for example Retry-After) to this error.
    pub fn with_headers(self, headers: axum::http::HeaderMap) -> (axum::http::HeaderMap, Self) {
        (headers, self)
    }
}
#[derive(serde::Serialize, schemars::JsonSchema)]
struct ErrorBody<T> {
    detail: T,
}
impl<T: serde::Serialize> IntoResponse for HttpError<T> {
    fn into_response(self) -> Response {
        let mut response = crate::Json(ErrorBody {
            detail: self.detail,
        })
        .into_response();
        if response.status().is_success() {
            *response.status_mut() = self.status;
        }
        response
    }
}
impl<T: schemars::JsonSchema> ApiOutput for HttpError<T> {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        op.json_response::<ErrorBody<T>>(schemas);
    }
}

/// Run a short task after the HTTP body has been consumed by the server.
/// If the original body is cancelled or suppressed (for example by a HEAD
/// request), the task is skipped. Use [`BackgroundTasks`] for work that should
/// also run after HEAD. Use a durable queue for critical work.
pub struct AfterResponse<T, F>(pub T, pub F);

impl<T, F> IntoResponse for AfterResponse<T, F>
where
    T: IntoResponse,
    F: Future<Output = ()> + Send + 'static,
{
    fn into_response(self) -> Response {
        on_body_complete(self.0.into_response(), move || {
            tokio::spawn(self.1);
        })
    }
}
impl<T: ApiOutput, F> ApiOutput for AfterResponse<T, F> {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        T::describe_output(op, schemas)
    }
}

impl<S> ApiOutput for Sse<S> {
    fn describe_output(op: &mut OperationDoc, _: &mut Schemas) {
        op.success(
            "Event stream",
            "text/event-stream",
            // SSE permits plain text, JSON and comment-only heartbeats.
            // Describe the decoded fields without requiring a data payload.
            serde_json::json!({
                "type": "string",
                "x-item-schema": {
                    "type": "object",
                    "properties": {
                        "data": { "type": "string" },
                        "event": { "type": "string" },
                        "id": { "type": "string" },
                        "retry": { "type": "integer", "minimum": 0 }
                    }
                }
            }),
        );
    }
}

#[cfg(feature = "multipart")]
impl ApiInput for axum::extract::Multipart {
    fn describe_input(_: &str, op: &mut OperationDoc, _: &mut Schemas) {
        // Field names and cardinality are application-defined.
        op.body(
            true,
            "multipart/form-data",
            serde_json::json!({"type":"object","additionalProperties":true}),
        );
    }
}
#[cfg(feature = "ws")]
impl ApiInput for axum::extract::ws::WebSocketUpgrade {
    fn describe_input(_: &str, _: &mut OperationDoc, _: &mut Schemas) {}
}
