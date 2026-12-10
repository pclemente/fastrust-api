// This example uses futures-util's stream::unfold (available with this feature).
#![cfg(feature = "json-lines")]

use axum::{
    body::{Body, Bytes, to_bytes},
    extract::FromRequestParts,
    http::{Request, StatusCode, request::Parts},
    response::Response,
};
use fastrust::prelude::*;
use std::{convert::Infallible, sync::Arc};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tower::ServiceExt;

struct DownloadSlot(OwnedSemaphorePermit);
impl FromRequestParts<()> for DownloadSlot {
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, _: &()) -> Result<Self, Self::Rejection> {
        let slots = parts
            .extensions
            .get::<Arc<Semaphore>>()
            .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
        slots
            .clone()
            .try_acquire_owned()
            .map(Self)
            .map_err(|_| StatusCode::TOO_MANY_REQUESTS)
    }
}
impl ApiInput for DownloadSlot {
    fn describe_input(_: &str, op: &mut OperationDoc, _: &mut Schemas) {
        op.empty_response(429, "No download slot available");
    }
}
#[get("/download", status = 200)]
async fn download(DownloadSlot(permit): DownloadSlot) -> Response {
    // The response owns the permit, including while a slow client reads it.
    let chunks =
        futures_util::stream::unfold((Some("data"), permit), |(chunk, permit)| async move {
            Some((
                Ok::<Bytes, Infallible>(Bytes::from_static(chunk?.as_bytes())),
                (None, permit),
            ))
        });
    Response::new(Body::from_stream(chunks))
}

#[tokio::test]
async fn stream_owns_its_request_resource_until_body_completion_or_cancellation() {
    let slots = Arc::new(Semaphore::new(1));
    let router = FastRust::new("Downloads", "1")
        .route(download())
        .into_router()
        .layer(Extension(slots.clone()));
    let request = || Request::get("/download").body(Body::empty()).unwrap();
    let first = router.clone().oneshot(request()).await.unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    let busy = router.clone().oneshot(request()).await.unwrap();
    assert_eq!(busy.status(), StatusCode::TOO_MANY_REQUESTS);
    drop(first);
    assert_eq!(slots.available_permits(), 1);
    let completed = router.oneshot(request()).await.unwrap();
    assert_eq!(slots.available_permits(), 0);
    assert_eq!(to_bytes(completed.into_body(), 16).await.unwrap(), "data");
    assert_eq!(slots.available_permits(), 1);
}
