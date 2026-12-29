//! Best-effort, request-scoped work after the response body.
use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard},
};

use axum::{
    extract::{FromRequestParts, Request},
    http::{Method, StatusCode, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};

use crate::{ApiInput, OperationDoc, Schemas, extra::AfterResponse};

type Job = Pin<Box<dyn Future<Output = ()> + Send + 'static>>;

/// A queue shared by a handler and its dependencies for one request. Tasks are
/// polled in insertion order after a successful or redirect response body
/// finishes, and discarded on errors or cancellation. Not a durable job queue.
#[derive(Clone)]
pub struct BackgroundTasks(Arc<Mutex<Option<Vec<Job>>>>);

impl BackgroundTasks {
    /// Queue a task without polling it. Returns false if this handle has
    /// outlived the handler and the queue is already closed.
    pub fn add(&self, job: impl Future<Output = ()> + Send + 'static) -> bool {
        if let Some(pending) = self.lock().as_mut() {
            pending.push(Box::pin(job));
            true
        } else {
            false
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Vec<Job>>> {
        self.0.lock().unwrap_or_else(|err| err.into_inner())
    }
    fn close(&self) -> Vec<Job> {
        self.lock().take().unwrap_or_default()
    }
}

impl<S: Send + Sync> FromRequestParts<S> for BackgroundTasks {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Self>()
            .cloned()
            .ok_or(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

impl ApiInput for BackgroundTasks {
    const USES_BACKGROUND_TASKS: bool = true;
    fn describe_input(_: &str, _: &mut OperationDoc, _: &mut Schemas) {}
}

struct Scope(BackgroundTasks);

impl Drop for Scope {
    fn drop(&mut self) {
        // A cancelled handler never reaches the after-response wrapper. Seal
        // the queue even if application code kept a clone of its handle.
        drop(self.0.close());
    }
}

/// Middleware for hand-written axum routes using [`BackgroundTasks`]. A
/// FastRust route installs it automatically when its registered input declares
/// [`ApiInput::USES_BACKGROUND_TASKS`].
pub async fn background_task_scope(mut request: Request, next: Next) -> Response {
    let head = request.method() == Method::HEAD;
    let queue = BackgroundTasks(Arc::new(Mutex::new(Some(Vec::new()))));
    request.extensions_mut().insert(queue.clone());
    let scope = Scope(queue);
    let response = next.run(request).await;
    let pending = scope.0.close();
    if pending.is_empty() || !(response.status().is_success() || response.status().is_redirection())
    {
        return response;
    }

    let run = async move {
        for job in pending {
            job.await;
        }
    };
    if head {
        // axum drops the body without polling it for HEAD. Keep the original
        // size hint so the client still receives the GET representation length.
        tokio::spawn(run);
        response
    } else {
        AfterResponse(response, run).into_response()
    }
}
