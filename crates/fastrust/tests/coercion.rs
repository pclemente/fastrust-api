#![cfg(feature = "coerce")]

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fastrust::prelude::*;
use serde_json::{Value, json};
use tower::ServiceExt;

#[derive(Deserialize, Serialize, JsonSchema)]
struct Flag {
    #[serde(with = "coerce::Bool")]
    value: bool,
}
#[derive(Deserialize, Serialize, JsonSchema)]
struct Count {
    #[serde(with = "coerce::Int::<i64>")]
    value: i64,
}
#[fastrust::post("/flags")]
async fn flag_in(Json(body): Json<Flag>) -> Json<Flag> {
    Json(body)
}
#[fastrust::get("/flags")]
async fn flag_query(Query(body): Query<Flag>) -> Json<Flag> {
    Json(body)
}
#[fastrust::post("/counts")]
async fn count_in(Json(body): Json<Count>) -> Json<Count> {
    Json(body)
}
#[fastrust::get("/counts")]
async fn count_query(Query(body): Query<Count>) -> Json<Count> {
    Json(body)
}
fn api() -> FastRust {
    FastRust::new("types", "1")
        .route(flag_in())
        .route(flag_query())
        .route(count_in())
        .route(count_query())
}

#[tokio::test]
async fn selected_json_and_query_representations_match_the_pinned_oracle() {
    let app = api().into_router();
    let cases: Vec<Vec<Value>> =
        serde_json::from_str(include_str!("fixtures/input-oracle/coercion.json")).unwrap();
    for case in cases {
        let (method, path, raw) = (
            case[0].as_str().unwrap(),
            case[1].as_str().unwrap(),
            case[2].as_str().unwrap(),
        );
        let req = match method {
            "POST" => Request::post(path)
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"value":{raw}}}"#)))
                .unwrap(),
            "GET" => {
                let query = form_urlencoded::Serializer::new(String::new())
                    .append_pair("value", raw)
                    .finish();
                Request::get(format!("{path}?{query}"))
                    .body(Body::empty())
                    .unwrap()
            }
            _ => unreachable!(),
        };
        let res = app.clone().oneshot(req).await.unwrap();
        let status = res.status().as_u16();
        let data: Value =
            serde_json::from_slice(&to_bytes(res.into_body(), 8192).await.unwrap()).unwrap();
        let python_status = case[3].as_u64().unwrap() as u16;
        if method == "POST"
            && path == "/counts"
            && matches!(raw, "9007199254740992.0" | "9007199254740993.0")
        {
            // The float representation can round an ID before Serde sees it.
            assert_eq!((python_status, status), (200, 422));
        } else {
            assert_eq!(status, python_status, "{method} {path} {raw:?}: {data}");
        }
        if status == 200 {
            assert_eq!(data, json!({"value":case[4]}), "{method} {path} {raw:?}");
        } else {
            assert_eq!(
                data["detail"][0]["loc"],
                json!([if method == "POST" { "body" } else { "query" }, "value"])
            );
        }
    }
}

#[test]
fn schemas_document_broad_inputs_and_native_outputs_without_changing_neighboring_fields() {
    let doc = api().openapi();
    for (model, output_type) in [("Flag", "boolean"), ("Count", "integer")] {
        let response =
            &doc["components"]["schemas"][format!("Output.{model}")]["properties"]["value"];
        assert_eq!(response["type"], output_type, "{response}");
        let input = &doc["components"]["schemas"][format!("Input.{model}")]["properties"]["value"];
        let branches = input["anyOf"].as_array().unwrap();
        assert!(
            branches
                .iter()
                .any(|b| b["type"] == "string" && b["pattern"].is_string())
        );
        assert!(branches.iter().any(|b| b["type"] == "boolean"));
        assert!(branches.iter().any(|b| b["type"] == "integer"));
    }
    #[derive(Deserialize, Serialize, JsonSchema)]
    struct Mixed {
        #[serde(with = "coerce::Int::<u8>")]
        permissive: u8,
        strict: u8,
    }
    for (data, ok) in [
        (r#"{"permissive":"255.0","strict":1}"#, true),
        (r#"{"permissive":"256","strict":1}"#, false),
        (r#"{"permissive":-1,"strict":1}"#, false),
        (r#"{"permissive":1,"strict":"1"}"#, false),
    ] {
        assert_eq!(serde_json::from_str::<Mixed>(data).is_ok(), ok, "{data}");
    }
}

#[tokio::test]
async fn repeated_query_values_cannot_ambiguously_select_a_scalar() {
    let res = api()
        .into_router()
        .oneshot(
            Request::get("/flags?value=yes&value=no")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
