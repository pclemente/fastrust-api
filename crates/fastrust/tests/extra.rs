use axum::{
    Extension, Router,
    body::{Body, to_bytes},
    extract::FromRequestParts,
    http::{Request, request::Parts},
    response::IntoResponse,
    routing::get,
};
use fastrust::extra::{AfterResponse, Depends};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tower::ServiceExt;

#[derive(Clone)]
struct Ticket(usize);
impl<S: Send + Sync> FromRequestParts<S> for Ticket {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let count = parts.extensions.get::<Arc<AtomicUsize>>().unwrap();
        Ok(Self(count.fetch_add(1, Ordering::SeqCst)))
    }
}

#[tokio::test]
async fn dependency_is_resolved_once_per_request() {
    let count = Arc::new(AtomicUsize::new(0));
    let app = Router::new()
        .route(
            "/",
            get(
                |Depends(a): Depends<Ticket>, Depends(b): Depends<Ticket>| async move {
                    assert_eq!(a.0, b.0);
                    a.0.to_string()
                },
            ),
        )
        .layer(Extension(count.clone()));
    for next in ["0", "1"] {
        let res = app
            .clone()
            .oneshot(Request::get("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(to_bytes(res.into_body(), 32).await.unwrap(), next);
    }
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn completed_and_abandoned_bodies_have_different_task_lifetimes() {
    let (tx, mut rx) = tokio::sync::oneshot::channel();
    let delivered = AfterResponse("accepted", async {
        let _ = tx.send(1);
    })
    .into_response();
    assert!(matches!(
        rx.try_recv(),
        Err(tokio::sync::oneshot::error::TryRecvError::Empty)
    ));
    assert_eq!(
        to_bytes(delivered.into_body(), 128).await.unwrap(),
        "accepted"
    );
    assert_eq!(rx.await.unwrap(), 1);

    let (tx, rx) = tokio::sync::oneshot::channel();
    let cancelled = AfterResponse("accepted", async {
        let _ = tx.send(1);
    })
    .into_response();
    drop(cancelled);
    assert!(rx.await.is_err());
}
