use fastrust::axum::{
    body::{Body, to_bytes},
    http::Request,
};
use serde_json::{Value, json};
use tower::ServiceExt;

// guide:start wire
#[tokio::test]
async fn two_copies_with_rush_delivery_cost_eleven_euros() {
    let request = Request::post("/prints/1/quote?rush=true")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"copies":2}"#))
        .unwrap();
    let response = fastrust_guide::app().oneshot(request).await.unwrap();
    assert_eq!(response.status(), 200);
    let bytes = to_bytes(response.into_body(), 1024).await.unwrap();
    let price: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(price, json!({"print_id": 1, "total_cents": 1100}));
}
// guide:end wire

#[tokio::test]
async fn clients_can_distinguish_a_missing_print_from_an_invalid_order() {
    for (url, body, status, missing) in [
        ("/prints/99/quote", r#"{"copies":2}"#, 404, true),
        ("/prints/1/quote", r#"{"copies":0}"#, 422, false),
    ] {
        let req = Request::post(url)
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();
        let res = fastrust_guide::app().oneshot(req).await.unwrap();
        assert_eq!(res.status(), status);
        let value: Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 2048).await.unwrap()).unwrap();
        if missing {
            assert_eq!(value, json!({"detail":{"print_id":99}}));
        } else {
            assert_eq!(value["detail"][0]["loc"], json!(["body", "copies"]));
        }
    }
    let res = fastrust_guide::app()
        .oneshot(Request::get("/openapi.json").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let spec: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 65536).await.unwrap()).unwrap();
    let responses = &spec["paths"]["/prints/{id}/quote"]["post"]["responses"];
    for code in ["200", "404", "422"] {
        assert!(responses[code]["content"]["application/json"]["schema"].is_object());
    }
}
