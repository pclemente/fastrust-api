use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn call(app: &Router, method: Method, path: &str, data: Value) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(data.to_string()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn create_list_like_and_reject_invalid_posts() {
    let app = fastrust_posts::app(fastrust_posts::connect("sqlite::memory:").await.unwrap());
    let (status, bad) = call(
        &app,
        Method::POST,
        "/v1/posts",
        json!({"title":"","author":"Pablo"}),
    )
    .await;
    assert_eq!(status, 422);
    assert_eq!(bad["detail"][0]["loc"], json!(["body", "title"]));
    assert_eq!(
        call(&app, Method::POST, "/v1/posts/99/likes", Value::Null).await,
        (StatusCode::NOT_FOUND, json!({"detail":"Post not found"}))
    );
    let (status, new) = call(
        &app,
        Method::POST,
        "/v1/posts",
        json!({"title":"From Python to Rust","author":"Pablo"}),
    )
    .await;
    assert_eq!(status, 201);
    assert_eq!(new["likes"], 0);
    let (status, liked) = call(
        &app,
        Method::POST,
        &format!("/v1/posts/{}/likes", new["id"]),
        Value::Null,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(liked["likes"], 1);
    let (status, rows) = call(&app, Method::GET, "/v1/posts?limit=1", Value::Null).await;
    assert_eq!(status, 200);
    assert_eq!(rows, json!([liked]));
    assert_eq!(
        call(&app, Method::GET, "/v1/posts?limit=101", Value::Null)
            .await
            .0,
        422
    );
    let (status, spec) = call(&app, Method::GET, "/openapi.json", Value::Null).await;
    assert_eq!(status, 200);
    assert!(spec["paths"]["/v1/posts/{id}/likes"]["post"]["responses"]["404"]["content"]["application/json"]["schema"].is_object());
}
