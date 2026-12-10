use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
    response::Response,
};
use fastrust::prelude::*;
use tower::ServiceExt;

#[post("/items/{id}/")]
async fn set_item(Path(_): Path<u32>) -> &'static str {
    "saved"
}
#[get("/items/static")]
async fn explicit() -> &'static str {
    "exact"
}
#[get("/archive")]
async fn archive() -> &'static str {
    "archive"
}

fn app(redirect: bool) -> Router {
    FastRust::new("Routes", "1")
        .redirect_slashes(redirect)
        .route(set_item())
        .route(explicit())
        .route(archive())
        .into_router()
}
async fn request(router: &Router, method: Method, uri: &str) -> Response {
    router
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header(header::HOST, "elsewhere.invalid")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn canonical_urls_take_precedence_over_alternate_slash_and_unknown_paths_stay_unknown() {
    let router = app(true);
    let redirect = request(&router, Method::POST, "/items/7?view=full%2Fname&flag").await;
    assert_eq!(redirect.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        redirect.headers()[header::LOCATION],
        "/items/7/?view=full%2Fname&flag"
    );
    assert_eq!(
        request(&router, Method::POST, "/items/7/").await.status(),
        StatusCode::OK
    );
    assert_eq!(
        request(&router, Method::GET, "/items/static")
            .await
            .status(),
        StatusCode::OK
    );
    // A real path with the wrong method must remain a 405 rather than redirecting.
    assert_eq!(
        request(&router, Method::POST, "/items/static")
            .await
            .status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert_eq!(
        request(&router, Method::GET, "/missing/").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(&router, Method::GET, "/").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(&router, Method::GET, "/archive/").await.headers()[header::LOCATION],
        "/archive"
    );
    assert_eq!(
        request(&app(false), Method::GET, "/archive/")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn redirect_location_retains_outer_mount_and_ignores_supplied_authority() {
    let router = Router::new().nest("/api", app(true));
    let redirect = request(
        &router,
        Method::POST,
        "http://elsewhere.invalid/api/items/9?q=x",
    )
    .await;
    assert_eq!(redirect.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(redirect.headers()[header::LOCATION], "/api/items/9/?q=x");
}
