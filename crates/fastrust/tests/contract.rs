use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use fastrust::prelude::*;
use serde_json::{Value, json};
use tower::ServiceExt;

#[derive(Serialize, Deserialize, JsonSchema)]
struct Credential {
    user: String,
    #[serde(skip_serializing)]
    passphrase: String,
}

// The parent schema contains no Serde annotations: its input and output contracts
// still have to refer to the correct nested Credential definition.
#[derive(Serialize, Deserialize, JsonSchema)]
struct Envelope {
    credential: Credential,
}

#[post("/accounts/{account}", status = 201)]
async fn create_account(Path(account): Path<u32>, Json(body): Json<Envelope>) -> Json<Envelope> {
    assert_eq!(account, 7);
    assert_eq!(body.credential.passphrase, "local-only");
    Json(body)
}

#[get("/accounts/{account}")]
async fn read_account() -> &'static str {
    "account"
}

fn contract_app() -> FastRust {
    let routes = ApiRouter::new()
        .tag("accounts")
        .route(create_account())
        .route(read_account());
    FastRust::new("Accounts", "1")
        .include_router("/v1", routes)
        .server("/proxy")
        .transform_openapi(|doc| doc["info"]["license"] = json!({"name": "MIT"}))
}

fn resolve<'a>(doc: &'a Value, schema: &'a Value) -> &'a Value {
    if let Some(reference) = schema["$ref"].as_str() {
        doc.pointer(reference.strip_prefix('#').unwrap()).unwrap()
    } else {
        schema
    }
}

#[tokio::test]
async fn grouped_runtime_and_contract_honor_nested_input_and_output_types() {
    let router = contract_app().into_router();
    let response = router
        .clone()
        .oneshot(
            Request::post("/v1/accounts/7")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"credential":{"user":"fred","passphrase":"local-only"}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = to_bytes(response.into_body(), 1024).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"credential":{"user":"fred"}})
    );

    let response = router
        .oneshot(Request::get("/openapi.json").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    let body = to_bytes(response.into_body(), 50_000).await.unwrap();
    let doc: Value = serde_json::from_slice(&body).unwrap();
    let path = &doc["paths"]["/v1/accounts/{account}"];
    assert_eq!(path["get"]["operationId"], "read_account");
    let op = &path["post"];
    assert_eq!(op["tags"], json!(["accounts"]));
    assert_eq!(op["parameters"][0]["name"], "account");
    assert_eq!(op["parameters"][0]["schema"]["type"], "integer");
    assert_eq!(doc["servers"][0]["url"], "/proxy");
    assert_eq!(doc["info"]["license"]["name"], "MIT");

    let input = resolve(
        &doc,
        &op["requestBody"]["content"]["application/json"]["schema"],
    );
    let input_child = resolve(&doc, &input["properties"]["credential"]);
    assert!(input_child["properties"].get("passphrase").is_some());

    let output = resolve(
        &doc,
        &op["responses"]["201"]["content"]["application/json"]["schema"],
    );
    let output_child = resolve(&doc, &output["properties"]["credential"]);
    assert!(output_child["properties"].get("passphrase").is_none());
    assert_eq!(output_child["properties"]["user"]["type"], "string");
}

#[tokio::test]
async fn docs_can_be_exported_without_serving_them() {
    let app = contract_app().docs(false);
    assert_eq!(app.openapi()["openapi"], "3.1.0");
    let router = app.into_router();
    for url in [
        "/openapi.json",
        "/docs",
        "/redoc",
        "/_fastrust/swagger-ui-bundle.js",
    ] {
        assert_eq!(
            router
                .clone()
                .oneshot(Request::get(url).body(Body::empty()).unwrap())
                .await
                .unwrap()
                .status(),
            StatusCode::NOT_FOUND
        );
    }
}

#[cfg(feature = "docs-ui")]
#[tokio::test]
async fn both_documentation_views_and_their_assets_work_under_a_prefix() {
    let router = axum::Router::new().nest("/service", contract_app().into_router());
    for (view, name) in [
        ("docs", "swagger-ui-bundle.js"),
        ("redoc", "redoc.standalone.js"),
    ] {
        let page = router
            .clone()
            .oneshot(
                Request::get(format!("/service/{view}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let bytes = to_bytes(page.into_body(), 16_384).await.unwrap();
        let html = std::str::from_utf8(&bytes).unwrap();
        assert!(html.contains(&format!("./_fastrust/{name}")));
        let asset = router
            .clone()
            .oneshot(
                Request::get(format!("/service/_fastrust/{name}"))
                    .header(header::ACCEPT_ENCODING, "gzip")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(asset.headers()[header::CONTENT_ENCODING], "gzip");
        let bytes = to_bytes(asset.into_body(), 2_000_000).await.unwrap();
        assert_eq!(bytes[..2], [0x1f, 0x8b]);
    }
}

#[test]
fn operation_callback_can_register_its_own_typed_payload() {
    #[derive(JsonSchema)]
    #[allow(dead_code)]
    struct Event {
        account: u32,
    }

    let route = read_account().document(|operation, schemas| {
        operation["callbacks"] = json!({
            "accountChanged": {"{$request.header.callback-url}": {"post": {
                "requestBody": {"content": {"application/json": {"schema": schemas.output::<Event>()}}},
                "responses": {"200": {"description": "Event received"}}
            }}}
        });
    });
    let doc = FastRust::new("Callbacks", "1").route(route).openapi();
    let callback = &doc["paths"]["/accounts/{account}"]["get"]["callbacks"]["accountChanged"]["{$request.header.callback-url}"]
        ["post"];
    let event = resolve(
        &doc,
        &callback["requestBody"]["content"]["application/json"]["schema"],
    );
    assert_eq!(event["properties"]["account"]["type"], "integer");
}

#[tokio::test]
async fn hidden_versioned_nested_route_still_serves_and_schema_url_is_configurable() {
    #[get("/private", include_in_schema = false)]
    async fn private() -> &'static str {
        "ok"
    }
    let group = ApiRouter::new().include_router("/accounts", ApiRouter::new().route(private()));
    let root = FastRust::new("Versioned", "2")
        .include_router("/api/v2", group)
        .openapi_url("/meta/schema.json")
        .redoc_url(None)
        .docs_url("/guide/api");
    assert_eq!(root.openapi()["paths"], json!({}));
    let router = root.into_router();
    let status = |url| {
        let r = router.clone();
        async move {
            r.oneshot(Request::get(url).body(Body::empty()).unwrap())
                .await
                .unwrap()
                .status()
        }
    };
    assert_eq!(status("/api/v2/accounts/private").await, StatusCode::OK);
    assert_eq!(status("/openapi.json").await, StatusCode::NOT_FOUND);
    assert_eq!(status("/meta/schema.json").await, StatusCode::OK);
    assert_eq!(status("/redoc").await, StatusCode::NOT_FOUND);
    assert_eq!(
        status("/_fastrust/redoc.standalone.js").await,
        StatusCode::NOT_FOUND
    );
    #[cfg(feature = "docs-ui")]
    {
        let view = router
            .oneshot(Request::get("/guide/api").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let view = to_bytes(view.into_body(), 16384).await.unwrap();
        let html = std::str::from_utf8(&view).unwrap();
        assert!(html.contains("../meta/schema.json"));
        assert!(html.contains("../_fastrust/swagger-ui-bundle.js"));
    }
    #[cfg(not(feature = "docs-ui"))]
    assert_eq!(status("/guide/api").await, StatusCode::NOT_FOUND);
}

#[test]
fn renamed_models_and_properties_round_trip_through_component_references() {
    #[derive(Serialize, JsonSchema)]
    #[schemars(rename = "v2[record]/~.ñ")]
    struct Record {
        #[serde(rename = "event.name[0]")]
        label: String,
    }
    #[derive(Serialize, JsonSchema)]
    struct Payload {
        // "examples" is a real field here, not the schema annotation.
        examples: Record,
    }
    #[get("/")]
    async fn root() -> Json<Payload> {
        Json(Payload {
            examples: Record {
                label: "ready".into(),
            },
        })
    }

    let group = ApiRouter::new().include_router("/v1/", ApiRouter::new().route(root()));
    let doc = FastRust::new("Names", "1")
        .include_router("/api/", group)
        .openapi();
    let op = &doc["paths"]["/api/v1/"]["get"];
    let payload = resolve(
        &doc,
        &op["responses"]["200"]["content"]["application/json"]["schema"],
    );
    let record = resolve(&doc, &payload["properties"]["examples"]);
    assert_eq!(record["properties"]["event.name[0]"]["type"], "string");
    assert!(
        doc["components"]["schemas"]
            .as_object()
            .unwrap()
            .keys()
            .all(|k| k
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)))
    );
}
