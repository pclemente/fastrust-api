//! Shared request dependencies, HTTP errors and streaming responses.
pub use crate::background::{BackgroundTasks, background_task_scope};
use crate::{ApiInput, ApiOutput, OperationDoc, Schemas};
use axum::{
    body::{Body, Bytes},
    extract::FromRequestParts,
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response, Sse},
};
use http_body::{Body as HttpBody, Frame, SizeHint};
use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

/// Resolve an axum extractor once per request. Cloning a dependency should be
/// cheap; wrap expensive results in an Arc. Rejections are never cached.
#[derive(Debug, Clone)]
pub struct Depends<T>(pub T);

/// Supply a replacement for every `Depends<T>` lookup on this router, including
/// a lookup performed by another dependency. Install with
/// `Extension(DependencyOverride(value))`, typically on a test router.
#[derive(Clone)]
pub struct DependencyOverride<T>(pub T);

#[derive(Clone)]
struct Cached<T>(T);

impl<S, T> FromRequestParts<S> for Depends<T>
where
    S: Send + Sync,
    T: FromRequestParts<S> + Clone + Send + Sync + 'static,
{
    type Rejection = T::Rejection;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        if let Some(replacement) = parts.extensions.get::<DependencyOverride<T>>() {
            return Ok(Self(replacement.0.clone()));
        }
        if let Some(cached) = parts.extensions.get::<Cached<T>>() {
            return Ok(Self(cached.0.clone()));
        }
        let value = T::from_request_parts(parts, state).await?;
        parts.extensions.insert(Cached(value.clone()));
        Ok(Self(value))
    }
}
impl<T: ApiInput> ApiInput for Depends<T> {
    const USES_BACKGROUND_TASKS: bool = T::USES_BACKGROUND_TASKS;
    fn describe_input(name: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        T::describe_input(name, op, schemas)
    }
}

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
        (
            self.status,
            axum::Json(ErrorBody {
                detail: self.detail,
            }),
        )
            .into_response()
    }
}
impl<T: schemars::JsonSchema> ApiOutput for HttpError<T> {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        op.json_response::<ErrorBody<T>>(schemas);
    }
}

/// Run a short task after the HTTP body has been consumed by the server.
/// Skips the task if a stream is cancelled before its last frame. This does
/// not acknowledge network delivery. Use a durable queue for critical work.
pub struct AfterResponse<T, F>(pub T, pub F);

impl<T, F> IntoResponse for AfterResponse<T, F>
where
    T: IntoResponse,
    F: Future<Output = ()> + Send + 'static,
{
    fn into_response(self) -> Response {
        self.0.into_response().map(|body| {
            if body.is_end_stream() {
                tokio::spawn(self.1);
                body
            } else {
                Body::new(TaskBody {
                    inner: body,
                    task: Some(Box::pin(self.1)),
                })
            }
        })
    }
}
impl<T: ApiOutput, F> ApiOutput for AfterResponse<T, F> {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        T::describe_output(op, schemas)
    }
}
struct TaskBody<F> {
    inner: Body,
    task: Option<Pin<Box<F>>>,
}
impl<F: Future<Output = ()> + Send + 'static> HttpBody for TaskBody<F> {
    type Data = Bytes;
    type Error = axum::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        let frame = Pin::new(&mut self.inner).poll_frame(cx);
        match &frame {
            Poll::Ready(Some(Err(_))) => {
                self.task.take();
            }
            Poll::Ready(None) | Poll::Ready(Some(Ok(_)))
                if self.inner.is_end_stream() || matches!(frame, Poll::Ready(None)) =>
            {
                if let Some(task) = self.task.take() {
                    tokio::spawn(task);
                }
            }
            _ => {}
        }
        frame
    }
    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }
}

impl<S> ApiOutput for Sse<S> {
    fn describe_output(op: &mut OperationDoc, _: &mut Schemas) {
        op.success(
            "Event stream",
            "text/event-stream",
            serde_json::json!({"type":"string"}),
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
