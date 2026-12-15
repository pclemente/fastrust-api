use axum::{
    body::Body,
    extract::DefaultBodyLimit,
    http::{Method, Request, StatusCode, header},
};
use fastrust::prelude::*;
use tower::ServiceExt;

#[derive(Deserialize, JsonSchema)]
struct Label {
    name: String,
}

#[get("/labels")]
async fn label(Form(label): Form<Label>) -> String {
    label.name
}

#[tokio::test]
async fn get_and_head_forms_enforce_body_limit_and_media_type() {
    let router = FastRust::new("Forms", "1")
        .route(label())
        .into_router()
        .layer(DefaultBodyLimit::max(8));
    let form = "application/x-www-form-urlencoded; charset=utf-8";
    for method in [Method::GET, Method::HEAD] {
        for (media, body, expected) in [
            (Some(form), "name=ink", StatusCode::OK),
            (Some(form), "name=blue", StatusCode::PAYLOAD_TOO_LARGE),
            (
                Some("text/plain"),
                "name=ink",
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
            ),
            (None, "name=ink", StatusCode::UNSUPPORTED_MEDIA_TYPE),
            (None, "", StatusCode::UNPROCESSABLE_ENTITY),
        ] {
            let mut request = Request::builder().method(&method).uri("/labels?name=query");
            if let Some(media) = media {
                request = request.header(header::CONTENT_TYPE, media);
            }
            let response = router
                .clone()
                .oneshot(request.body(Body::from(body)).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected, "{method} {media:?} {body:?}");
        }
    }
}
