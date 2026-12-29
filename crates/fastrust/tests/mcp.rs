#![cfg(feature = "mcp")]

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    middleware,
    response::Response,
};
use fastrust::{Mcp, prelude::*, rmcp};
use rmcp::{handler::server::wrapper::Parameters, tool, tool_router};
use serde_json::{Value, json};
use tower::ServiceExt;

struct Inventory {
    reams: u32,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Order {
    reams: u32,
}

#[tool_router]
impl Inventory {
    /// Check whether the shop has enough paper.
    #[tool]
    async fn available(&self, Parameters(order): Parameters<Order>) -> String {
        (self.reams >= order.reams).to_string()
    }

    #[tool]
    async fn broken(&self) -> Result<String, String> {
        Err("private inventory database error".into())
    }
}

fn tools() -> Mcp<Inventory> {
    Mcp::new(Inventory { reams: 5 }, Inventory::tool_router())
}

#[get("/jobs")]
async fn jobs() -> Json<u32> {
    Json(7)
}

fn request(path: &str, method: &str, params: Value) -> Request<Body> {
    Request::post(path)
        .header(header::HOST, "localhost:8000")
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header(header::CONTENT_TYPE, "application/json")
        .header("mcp-protocol-version", "2025-11-25")
        .body(Body::from(
            json!({
                "jsonrpc":"2.0", "id": 1, "method": method, "params": params,
            })
            .to_string(),
        ))
        .unwrap()
}

async fn rpc(router: &Router, path: &str, method: &str, params: Value) -> Value {
    let response = router
        .clone()
        .oneshot(request(path, method, params))
        .await
        .unwrap();
    let status = response.status();
    assert!(!response.headers().contains_key("mcp-session-id"));
    let bytes = to_bytes(response.into_body(), 16384).await.unwrap();
    assert_eq!(status, StatusCode::OK, "{bytes:?}");
    let message: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(message["id"], 1, "{message}");
    message
}

#[tokio::test]
async fn tools_are_explicit_stateless_and_separate_from_openapi() {
    let api = FastRust::new("Inventory", "2.1")
        .route(jobs())
        .dependency::<Basic>()
        .mcp(tools());
    let document = api.openapi();
    assert_eq!(document["paths"].as_object().unwrap().len(), 1);
    assert!(document["paths"]["/jobs"]["get"].is_object());
    let router = api.into_router();
    let jobs = Request::get("/jobs").body(Body::empty()).unwrap();
    assert_eq!(
        router.clone().oneshot(jobs).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let hello = rpc(
        &router,
        "/mcp",
        "initialize",
        json!({
            "protocolVersion":"2025-11-25", "capabilities":{},
            "clientInfo":{"name":"test", "version":"1"}
        }),
    )
    .await;
    assert_eq!(hello["result"]["serverInfo"]["name"], "Inventory");
    assert_eq!(hello["result"]["serverInfo"]["version"], "2.1");
    let list = rpc(&router, "/mcp", "tools/list", json!({})).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    let names: Vec<_> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["available", "broken"]);
    assert_eq!(tools[0]["inputSchema"]["required"], json!(["reams"]));
    let valid = json!({"name":"available", "arguments":{"reams": 3}});
    let result = rpc(&router, "/mcp", "tools/call", valid).await;
    assert_eq!(result["result"]["content"][0]["text"], "true", "{result}");
    let hidden = rpc(&router, "/mcp", "tools/call", json!({"name":"jobs"})).await;
    assert!(hidden["error"].is_object());
}

#[tokio::test]
async fn errors_do_not_disclose_tool_internals_or_allow_injected_state() {
    let router = FastRust::new("Shop", "1")
        .docs(false)
        .mcp(tools().path("/assistant"))
        .into_router();
    for args in [
        json!({"name":"available", "arguments":{"reams":"private text"}}),
        json!({"name":"available", "arguments":{"reams":2,"inventory":"private"}}),
        json!({"name":"broken", "arguments":{}}),
    ] {
        let response = rpc(&router, "/assistant", "tools/call", args).await;
        assert_eq!(response["result"]["isError"], true, "{response}");
        assert!(!response.to_string().contains("private"));
    }
    let req = request("/mcp", "tools/list", json!({}));
    assert_eq!(
        router.clone().oneshot(req).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    let get = Request::get("/assistant").body(Body::empty()).unwrap();
    assert_eq!(
        router.oneshot(get).await.unwrap().status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
}

#[tokio::test]
async fn host_and_origin_checks_are_specific_to_each_mount() {
    let api = FastRust::new("Shop", "1")
        .mcp(tools())
        .mcp(
            tools()
                .path("/public")
                .allowed_hosts(["api.example.com"])
                .allowed_origins(["https://console.example.com:443"]),
        )
        .into_router();
    for (path, host, origin, status) in [
        ("/mcp", "localhost", None, StatusCode::OK),
        ("/mcp", "other.example", None, StatusCode::FORBIDDEN),
        (
            "/mcp",
            "localhost",
            Some("https://other.example"),
            StatusCode::FORBIDDEN,
        ),
        ("/public", "localhost", None, StatusCode::FORBIDDEN),
        (
            "/public",
            "api.example.com",
            Some("https://console.example.com"),
            StatusCode::OK,
        ),
        (
            "/public",
            "api.example.com",
            Some("https://console.example.com:444"),
            StatusCode::FORBIDDEN,
        ),
    ] {
        let mut req = request(path, "tools/list", json!({}));
        req.headers_mut()
            .insert(header::HOST, host.parse().unwrap());
        if let Some(origin) = origin {
            req.headers_mut()
                .insert(header::ORIGIN, origin.parse().unwrap());
        }
        let res = api.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), status, "{path} {host} {origin:?}");
    }
}

#[tokio::test]
async fn an_outer_authorization_layer_covers_both_entry_points() {
    let router = FastRust::new("Shop", "1")
        .mcp(tools())
        .route(jobs())
        .into_router()
        .layer(middleware::from_fn(
            |_: Request<Body>, _: middleware::Next| async {
                Response::builder()
                    .status(StatusCode::UNAUTHORIZED)
                    .body(Body::empty())
                    .unwrap()
            },
        ));
    for req in [
        Request::get("/jobs").body(Body::empty()).unwrap(),
        request("/mcp", "tools/list", json!({})),
    ] {
        assert_eq!(
            router.clone().oneshot(req).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
}

#[test]
#[should_panic(expected = "Overlapping method route")]
fn duplicate_mount_is_a_startup_error() {
    let _ = FastRust::new("Shop", "1")
        .mcp(tools())
        .mcp(tools())
        .into_router();
}
