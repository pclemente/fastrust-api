//! Cached request extractors and resources held through the response body.
use std::{
    marker::PhantomData,
    ops::Deref,
    sync::{Arc, Mutex, Weak},
};

use axum::{
    Extension,
    extract::{FromRequestParts, Request},
    http::{StatusCode, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::{ApiInput, OperationDoc, Schemas, response::on_body_complete};

/// Resolve an axum extractor once per request. Cloning a dependency should be
/// cheap. Wrap expensive results in an Arc. Rejections are never cached.
#[derive(Debug, Clone)]
pub struct Depends<T>(pub T);

/// Supply a replacement for every [`Depends<T>`] lookup on this router, including
/// a lookup performed by another dependency. Install with
/// `Extension(DependencyOverride(value))`, typically on a test router.
#[derive(Clone)]
pub struct DependencyOverride<T>(pub T);

#[derive(Clone)]
struct Cached<T>(T);

impl<T: 'static> Depends<T> {
    /// Limit concurrent calls to `T::from_request_parts` on this router.
    /// Add with `.layer(Depends::<T>::max_concurrency(4))`. Extra calls wait
    /// asynchronously. A cache hit or override needs no slot.
    ///
    /// Clone the layer to share its limit across routers. Each call creates a
    /// fresh limit. Panics for zero or a value above [`Semaphore::MAX_PERMITS`].
    pub fn max_concurrency(max: usize) -> Extension<impl Clone + Send + Sync + 'static> {
        Limit::<Self>::layer(max)
    }
}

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
        let permit = Limit::<Self>::acquire(parts).await;
        let value = T::from_request_parts(parts, state).await?;
        drop(permit);
        parts.extensions.insert(Cached(value.clone()));
        Ok(Self(value))
    }
}

impl<T: ApiInput> ApiInput for Depends<T> {
    const USES_BACKGROUND_TASKS: bool = T::USES_BACKGROUND_TASKS;
    const USES_REQUEST_SCOPE: bool = T::USES_REQUEST_SCOPE;
    fn describe_input(name: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        T::describe_input(name, op, schemas)
    }
}

/// Resolve one resource per request and keep it alive through the response
/// body. Use as a handler parameter or a `.dependency::<RequestScoped<T>>()`
/// guard. Dereference it to borrow `T`, which need not implement `Clone`.
///
/// FastRust installs [`request_scope`] automatically. The scope drops its
/// resources in reverse acquisition order on completion, error or cancellation.
/// Moving a handle out of the request extends that resource's lifetime.
/// Cleanup uses synchronous `Drop`. Await fallible work such as committing a
/// transaction inside the handler.
pub struct RequestScoped<T> {
    resource: Arc<Resource<T>>,
}

struct Resource<T> {
    // Fields drop in declaration order. Keep the slot through T's cleanup.
    value: T,
    _permit: Option<OwnedSemaphorePermit>,
}

impl<T> Deref for RequestScoped<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.resource.value
    }
}

impl<T: 'static> RequestScoped<T> {
    /// Limit concurrent resources, including streamed responses, by adding
    /// `.layer(RequestScoped::<T>::max_concurrency(4))` to a router.
    /// Extra requests wait asynchronously until a resource is dropped.
    ///
    /// Clone the layer to share its limit across routers. Each call creates a
    /// fresh limit. Panics for zero or a value above [`Semaphore::MAX_PERMITS`].
    pub fn max_concurrency(max: usize) -> Extension<impl Clone + Send + Sync + 'static> {
        Limit::<Self>::layer(max)
    }
}

impl<S, T> FromRequestParts<S> for RequestScoped<T>
where
    S: Send + Sync,
    T: FromRequestParts<S> + Send + Sync + 'static,
{
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        // The request extensions index resources by type. Only the stack and
        // returned handles own them, so dropping the extensions can't reorder cleanup.
        if let Some(resource) = parts
            .extensions
            .get::<Weak<Resource<T>>>()
            .and_then(Weak::upgrade)
        {
            return Ok(Self { resource });
        }
        let resources = parts
            .extensions
            .get::<Weak<Resources>>()
            .and_then(Weak::upgrade)
            .ok_or_else(|| StatusCode::INTERNAL_SERVER_ERROR.into_response())?;
        let permit = Limit::<Self>::acquire(parts).await;
        let value = T::from_request_parts(parts, state)
            .await
            .map_err(IntoResponse::into_response)?;
        let resource = Arc::new(Resource {
            value,
            _permit: permit,
        });
        resources
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(resource.clone());
        parts.extensions.insert(Arc::downgrade(&resource));
        Ok(Self { resource })
    }
}

impl<T: ApiInput> ApiInput for RequestScoped<T> {
    const USES_BACKGROUND_TASKS: bool = T::USES_BACKGROUND_TASKS;
    const USES_REQUEST_SCOPE: bool = true;
    fn describe_input(name: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        T::describe_input(name, op, schemas)
    }
}

#[derive(Default)]
struct Resources(Mutex<Vec<Arc<dyn Send + Sync>>>);

impl Drop for Resources {
    fn drop(&mut self) {
        let stack = self.0.get_mut().unwrap_or_else(|error| error.into_inner());
        stack.drain(..).rev().for_each(drop);
    }
}

/// Middleware for hand-written axum routes using [`RequestScoped`]. FastRust
/// installs this layer only on routes that declare [`ApiInput::USES_REQUEST_SCOPE`].
pub async fn request_scope(mut request: Request, next: Next) -> Response {
    let resources = Arc::new(Resources::default());
    request.extensions_mut().insert(Arc::downgrade(&resources));
    let response = next.run(request).await;
    on_body_complete(response, move || drop(resources))
}

// Key the layer by the full extractor type. An ordinary lookup and a guarded
// resource may use the same T on one route without waiting on their own slot.
struct Limit<T>(Arc<Semaphore>, PhantomData<fn() -> T>);

impl<T> Clone for Limit<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

impl<T: 'static> Limit<T> {
    fn layer(max: usize) -> Extension<Self> {
        assert!(max > 0, "dependency concurrency must be positive");
        Extension(Self(Arc::new(Semaphore::new(max)), PhantomData))
    }

    async fn acquire(parts: &Parts) -> Option<OwnedSemaphorePermit> {
        let slots = parts.extensions.get::<Self>()?.0.clone();
        Some(
            slots
                .acquire_owned()
                .await
                .expect("the private dependency semaphore is never closed"),
        )
    }
}
