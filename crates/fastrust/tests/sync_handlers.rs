use axum::{
    body::{Body, to_bytes},
    extract::FromRequestParts,
    http::{Request, StatusCode, request::Parts},
};
use fastrust::prelude::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tower::ServiceExt;

#[derive(Clone)]
struct Call(Arc<AtomicUsize>);
struct ExtractionThread(std::thread::ThreadId);
impl<S: Send + Sync> FromRequestParts<S> for ExtractionThread {
    type Rejection = std::convert::Infallible;
    async fn from_request_parts(_: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Self(std::thread::current().id()))
    }
}

#[post("/tasks/{id}", status = 201, responses = [(409, String)])]
fn execute(
    #[undocumented] extracted: ExtractionThread,
    Path(id): Path<u32>,
    Extension(Call(calls)): Extension<Call>,
) -> Result<Json<u32>, (StatusCode, &'static str)> {
    assert_ne!(
        std::thread::current().id(),
        extracted.0,
        "blocked the extractor's runtime thread"
    );
    calls.fetch_add(1, Ordering::Relaxed);
    match id {
        0 => Err((StatusCode::CONFLICT, "Already exists")),
        1 => panic!("private diagnostic"),
        id => Ok(Json(id)),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn sync_jobs_are_isolated_and_preserve_validation_and_status_codes() {
    let calls = Arc::new(AtomicUsize::new(0));
    let api = FastRust::new("Tasks", "1").route(execute());
    let schema = api.openapi();
    let responses = &schema["paths"]["/tasks/{id}"]["post"]["responses"];
    for status in ["201", "409", "422", "500"] {
        assert!(responses[status].is_object(), "missing {status}");
    }
    let router = api.into_router().layer(Extension(Call(calls.clone())));
    for (id, expected, body) in [
        ("bad", StatusCode::UNPROCESSABLE_ENTITY, None),
        (
            "1",
            StatusCode::INTERNAL_SERVER_ERROR,
            Some("Internal Server Error"),
        ),
        ("0", StatusCode::CONFLICT, Some("Already exists")),
        ("2", StatusCode::CREATED, Some("2")),
    ] {
        let req = Request::post(format!("/tasks/{id}"))
            .body(Body::empty())
            .unwrap();
        let res = router.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), expected);
        if let Some(want) = body {
            assert_eq!(to_bytes(res.into_body(), 256).await.unwrap(), want);
        }
    }
    assert_eq!(calls.load(Ordering::Relaxed), 3);
}
