use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    response::Redirect,
};
use fastrust::prelude::*;
use tower::ServiceExt;

#[get("/old")]
async fn old() -> RedirectTo<301> {
    RedirectTo::to_static("/current")
}
#[get("/done")]
async fn done() -> Redirect {
    Redirect::to("/receipt")
}
#[get("/maybe/{id}", status = 307, responses=[(404, String)])]
async fn maybe(Path(id): Path<u64>) -> Result<Redirect, (StatusCode, &'static str)> {
    if id == 1 {
        Ok(Redirect::temporary("/receipt"))
    } else {
        Err((StatusCode::NOT_FOUND, "missing receipt"))
    }
}
#[get("/cached", status = 304)]
async fn cached() -> &'static str {
    "should never be sent"
}

#[tokio::test]
async fn redirect_codes_locations_and_no_content_responses_match_the_wire() {
    let api = FastRust::new("Responses", "1")
        .route(old())
        .route(done())
        .route(maybe())
        .route(cached());
    let doc = api.openapi();
    let paths = &doc["paths"];
    for (path, code) in [("/old", "301"), ("/done", "3XX"), ("/maybe/{id}", "307")] {
        let responses = &paths[path]["get"]["responses"];
        assert!(responses.get("200").is_none());
        assert_eq!(responses[code]["headers"]["Location"]["required"], true);
        assert!(responses[code].get("content").is_none());
    }
    assert!(
        paths["/cached"]["get"]["responses"]["304"]
            .get("content")
            .is_none()
    );
    let router = api.into_router();
    for (path, code, loc) in [
        ("/old", 301, Some("/current")),
        ("/done", 303, Some("/receipt")),
        ("/maybe/1", 307, Some("/receipt")),
        ("/maybe/2", 404, None),
        ("/cached", 304, None),
    ] {
        let response = router
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), code);
        assert_eq!(
            response
                .headers()
                .get(header::LOCATION)
                .map(|v| v.to_str().unwrap()),
            loc
        );
        let body = to_bytes(response.into_body(), 1024).await.unwrap();
        if code == 404 {
            assert_eq!(body, "missing receipt");
        } else {
            assert!(body.is_empty());
        }
    }
}
