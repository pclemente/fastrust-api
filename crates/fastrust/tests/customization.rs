use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fastrust::prelude::*;
use serde_json::{Value, json};
use tower::ServiceExt;

#[derive(Serialize, JsonSchema)]
struct ClientError {
    fields: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
struct Message {
    value: u32,
}

#[post("/messages")]
async fn message(Json(payload): Json<Message>) -> Json<u32> {
    Json(payload.value)
}

#[get("/manual", responses = [(422, String)])]
async fn manual() -> (StatusCode, &'static str) {
    (StatusCode::UNPROCESSABLE_ENTITY, "business rule")
}

#[tokio::test]
async fn a_typed_validation_formatter_changes_only_framework_422s_and_their_documentation() {
    let api = FastRust::new("Requests", "1")
        .route(message())
        .route(manual())
        .on_validation_error(|error| ClientError {
            fields: error
                .detail
                .iter()
                .map(|issue| issue.kind.clone())
                .collect(),
        });
    let doc = api.openapi();
    let schema = &doc["paths"]["/messages"]["post"]["responses"]["422"]["content"]["application/json"]
        ["schema"];
    let model = doc
        .pointer(schema["$ref"].as_str().unwrap().trim_start_matches('#'))
        .unwrap();
    assert_eq!(model["properties"]["fields"]["items"]["type"], "string");
    let untouched = &doc["paths"]["/manual"]["get"]["responses"]["422"]["content"];
    assert!(untouched["text/plain"].is_object());
    assert!(untouched.get("application/json").is_none());

    let app = api.into_router();
    let bad = app
        .clone()
        .oneshot(
            Request::post("/messages")
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let wire: Value =
        serde_json::from_slice(&to_bytes(bad.into_body(), 1024).await.unwrap()).unwrap();
    assert_eq!(wire, json!({"fields":["missing"]}));
    let wrong_media = app
        .clone()
        .oneshot(
            Request::post("/messages")
                .header("content-type", "application/octet-stream")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong_media.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let wire: Value =
        serde_json::from_slice(&to_bytes(wrong_media.into_body(), 1024).await.unwrap()).unwrap();
    assert!(wire["detail"].is_array());

    let direct = app
        .oneshot(Request::get("/manual").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(direct.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        to_bytes(direct.into_body(), 128).await.unwrap(),
        "business rule"
    );
}

#[cfg(feature = "docs-ui")]
#[tokio::test]
async fn swagger_options_survive_html_embedding_as_json_and_retain_local_mount_urls() {
    let args = json!({"docExpansion":"none", "displayRequestDuration":true, "filter":"Research <Beta> & Partners"});
    let app = FastRust::new("Browser", "1")
        .openapi_url("/internal/spec")
        .docs_url("/help/api")
        .swagger_ui_parameters(args.clone())
        .into_router();
    let html = app
        .oneshot(Request::get("/help/api").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let body = to_bytes(html.into_body(), 8192).await.unwrap();
    let html = std::str::from_utf8(&body).unwrap();
    let data = html
        .split_once("id=\"swagger-options\">")
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    assert!(!data.contains('<'));
    assert_eq!(serde_json::from_str::<Value>(data).unwrap(), args);
    assert!(html.contains(r#"data-schema="../internal/spec""#));
}

#[tokio::test]
async fn outgoing_contracts_use_provider_serialization_and_never_expose_a_receiver_route() {
    #[derive(JsonSchema)]
    struct Event {
        #[allow(dead_code)]
        label: String,
        #[allow(dead_code)]
        #[serde(skip_serializing)]
        internal: String,
    }
    #[derive(JsonSchema)]
    struct Receipt {
        #[allow(dead_code)]
        #[serde(rename(deserialize = "receiverId", serialize = "id"))]
        id: String,
    }
    let event = Webhook::post::<Event>("message.delivered")
        .summary("A message was delivered")
        .response(204, "Recorded")
        .json_response::<Receipt>(202, "Queued");
    let service = FastRust::new("Events", "1")
        .webhook(event.clone())
        .route(message().callback("{$request.header.callback-url}", event));
    let doc = service.openapi();
    let named = &doc["webhooks"]["message.delivered"]["post"];
    let callback = &doc["paths"]["/messages"]["post"]["callbacks"]["message.delivered"]["{$request.header.callback-url}"]
        ["post"];
    assert_eq!(named, callback);
    assert_eq!(named["responses"]["204"], json!({"description":"Recorded"}));
    let body = &named["requestBody"]["content"]["application/json"]["schema"]["$ref"];
    let fields = &doc
        .pointer(body.as_str().unwrap().trim_start_matches('#'))
        .unwrap()["properties"];
    assert!(fields.get("label").is_some());
    assert!(fields.get("internal").is_none());
    let ack = &named["responses"]["202"]["content"]["application/json"]["schema"]["$ref"];
    let receipt = doc
        .pointer(ack.as_str().unwrap().trim_start_matches('#'))
        .unwrap();
    assert!(receipt["properties"].get("receiverId").is_some());
    assert!(receipt["properties"].get("id").is_none());
    let router = service.into_router();
    assert_eq!(
        router
            .oneshot(
                Request::post("/message.delivered")
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );
}
