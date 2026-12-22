use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fastrust::prelude::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tower::ServiceExt;

#[derive(Deserialize, Serialize, JsonSchema)]
struct Sheet {
    copies: u32,
}

#[post("/sheets")]
async fn sheets(body: Json<Vec<Sheet>>) -> Json<Vec<Sheet>> {
    body
}

#[derive(Deserialize, Serialize, JsonSchema)]
struct Cover(Sheet);

#[derive(Deserialize, Serialize, JsonSchema)]
enum Layout {
    Plain,
    Pair(Sheet, Sheet),
    Cover(Cover),
    Custom { page: Sheet },
}

#[derive(Deserialize, Serialize, JsonSchema)]
struct Job {
    layout: Layout,
    inserts: BTreeMap<String, Option<Sheet>>,
    dimensions: (u32, u32),
    metadata: Value,
}

#[post("/jobs")]
async fn jobs(body: Json<Job>) -> Json<Job> {
    body
}

async fn send(app: &Router, path: &str, body: &str) -> (StatusCode, Value) {
    let req = Request::post(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let data = to_bytes(res.into_body(), 8192).await.unwrap();
    (status, serde_json::from_slice(&data).unwrap())
}

#[tokio::test]
async fn lists_accept_named_objects_and_report_the_invalid_item() {
    let api = FastRust::new("Print", "1").route(sheets());
    let spec = api.openapi();
    let op = &spec["paths"]["/sheets"]["post"];
    let schema = &op["requestBody"]["content"]["application/json"]["schema"];
    assert_eq!(schema["type"], "array");
    assert!(op["responses"]["422"].is_object());
    let app = api.into_router();
    let valid = json!([{"copies":3}]);
    assert_eq!(
        send(&app, "/sheets", &valid.to_string()).await,
        (StatusCode::OK, valid)
    );
    for input in [r#"[{"copies":3},[2]]"#, r#"[{"copies":3},[2,3]]"#] {
        let (status, body) = send(&app, "/sheets", input).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["detail"][0]["loc"], json!(["body", 1]));
        assert_eq!(body["detail"][0]["type"], "model_attributes_type");
    }
    let (_, body) = send(&app, "/sheets", "[[1],").await;
    assert_eq!(body["detail"][0]["type"], "json_invalid");
}

#[tokio::test]
async fn typed_containers_keep_their_shapes_and_untyped_data_is_unchanged() {
    let app = FastRust::new("Print", "1").route(jobs()).into_router();
    let sheet = json!({"copies":3});
    let mut job =
        json!({"inserts":{"front":null,"back":sheet},"dimensions":[8,12],"metadata":[[3],null,{}]});
    for layout in [
        json!("Plain"),
        json!({"Pair":[sheet,sheet]}),
        json!({"Cover":sheet}),
        json!({"Custom":{"page":sheet}}),
    ] {
        job["layout"] = layout;
        let (code, got) = send(&app, "/jobs", &job.to_string()).await;
        assert_eq!(code, StatusCode::OK, "{got}");
        assert_eq!(got, job);
    }
    job["inserts"]["back"] = json!([3]);
    let (code, got) = send(&app, "/jobs", &job.to_string()).await;
    assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(got["detail"][0]["loc"], json!(["body", "inserts", "back"]));
    job["inserts"]["back"] = sheet.clone();
    for layout in [
        json!({"Pair":[sheet,[3]]}),
        json!({"Cover":[3]}),
        json!({"Custom":[sheet]}),
        json!({"Custom":{"page":[3]}}),
    ] {
        job["layout"] = layout;
        assert_eq!(
            send(&app, "/jobs", &job.to_string()).await.0,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{job}"
        );
    }
}
