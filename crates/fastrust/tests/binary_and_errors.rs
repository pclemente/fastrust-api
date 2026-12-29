use fastrust::{
    axum::{
        body::{Body, to_bytes},
        http::{HeaderMap, Request, StatusCode, header},
    },
    extra::HttpError,
    prelude::*,
};
use serde_json::{Value, json};
use tower::ServiceExt;

#[derive(Deserialize, Serialize, JsonSchema)]
struct Attachment {
    data: Base64Bytes,
}
#[post("/attachments")]
async fn echo(attachment: Json<Attachment>) -> Json<Attachment> {
    attachment
}
#[derive(Serialize, JsonSchema)]
struct Retry {
    retry_seconds: u8,
}
#[get("/limited", responses=[(429,HttpError<Retry>)])]
async fn limited() -> Result<String, (HeaderMap, HttpError<Retry>)> {
    let mut headers = HeaderMap::new();
    headers.insert(header::RETRY_AFTER, "30".parse().unwrap());
    Err(
        HttpError::with_detail(StatusCode::TOO_MANY_REQUESTS, Retry { retry_seconds: 30 })
            .with_headers(headers),
    )
}
#[tokio::test]
async fn models_accept_both_base64_alphabets_and_emit_the_url_safe_form() {
    let app = FastRust::new("Media", "1").route(echo());
    let spec = app.openapi();
    assert!(
        spec["components"]["schemas"]
            .as_object()
            .unwrap()
            .values()
            .any(|s| s["properties"]["data"]["format"] == "base64url")
    );
    let app = app.into_router();
    for (input, expected) in [
        ("-_8=", Some("-_8=")),
        ("+/8", Some("-_8=")),
        ("aGk", Some("aGk=")),
        ("", Some("")),
        ("Zh==", None),
        ("not base64!", None),
    ] {
        let req = Request::post("/attachments")
            .header("content-type", "application/json")
            .body(Body::from(json!({"data":input}).to_string()))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), if expected.is_some() { 200 } else { 422 });
        let v: Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 2048).await.unwrap()).unwrap();
        if let Some(data) = expected {
            assert_eq!(v, json!({"data":data}));
        } else {
            assert_eq!(v["detail"][0]["loc"], json!(["body", "data"]));
        }
    }
}
#[tokio::test]
async fn domain_error_retains_public_json_and_headers() {
    let app = FastRust::new("Limits", "1").route(limited());
    let spec = app.openapi();
    assert!(spec["paths"]["/limited"]["get"]["responses"]["429"]["content"]["application/json"]["schema"].is_object());
    let res = app
        .into_router()
        .oneshot(Request::get("/limited").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), 429);
    assert_eq!(res.headers()[header::RETRY_AFTER], "30");
    let v: Value = serde_json::from_slice(&to_bytes(res.into_body(), 1024).await.unwrap()).unwrap();
    assert_eq!(v, json!({"detail":{"retry_seconds":30}}));
}

#[derive(JsonSchema)]
struct BrokenDetail;

impl Serialize for BrokenDetail {
    fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("private serialization detail"))
    }
}

#[get("/broken-error")]
async fn broken_error() -> (StatusCode, HttpError<BrokenDetail>) {
    (
        StatusCode::ACCEPTED,
        HttpError::with_detail(StatusCode::BAD_REQUEST, BrokenDetail),
    )
}

#[tokio::test]
async fn error_serialization_failure_keeps_a_generic_500_even_inside_a_status_tuple() {
    use axum::response::IntoResponse;

    let direct = HttpError::with_detail(StatusCode::BAD_REQUEST, BrokenDetail).into_response();
    let routed = FastRust::new("Errors", "1")
        .route(broken_error())
        .into_router()
        .oneshot(Request::get("/broken-error").body(Body::empty()).unwrap())
        .await
        .unwrap();
    for response in [direct, routed] {
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({"detail":"Internal server error"})
        );
    }
}

#[tokio::test]
async fn a_broken_validation_formatter_does_not_return_serde_diagnostics() {
    let app = FastRust::new("Attachments", "1")
        .route(echo())
        .on_validation_error(|_| BrokenDetail)
        .into_router();
    let request = Request::post("/attachments")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(body, r#"{"detail":"Internal server error"}"#);
}
