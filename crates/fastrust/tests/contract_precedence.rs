use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use fastrust::prelude::*;
use serde_json::{Value, json};
use tower::ServiceExt;

#[derive(Deserialize, JsonSchema)]
struct TextPage {
    page: String,
}

#[derive(Deserialize, JsonSchema, Validate)]
struct Page {
    #[validate(range(min = 1, max = 100))]
    page: u32,
}

#[derive(Deserialize, JsonSchema, Validate)]
struct WiderRange {
    #[serde(rename = "page")]
    #[validate(range(min = 0, max = 250))]
    _page: u32,
}

#[get("/pages", dependencies = [Query<TextPage>])]
async fn pages(ValidatedQuery(page): ValidatedQuery<Page>) -> Json<u32> {
    Json(page.page)
}

#[get("/spelling", dependencies = [ValidatedQuery<Page>])]
async fn spelling(Query(page): Query<TextPage>) -> String {
    page.page
}

async fn get(router: &Router, uri: &str) -> (StatusCode, String, String) {
    let response = router
        .clone()
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let media = response.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .to_owned();
    let body = to_bytes(response.into_body(), 50_000).await.unwrap();
    (status, media, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn endpoint_contract_wins_over_router_responses_and_a_broader_parameter() {
    let group = ApiRouter::new()
        .response::<String>(200)
        .response::<String>(422)
        .route(pages().dependency::<ValidatedQuery<WiderRange>>())
        .route(spelling().dependency::<ValidatedQuery<WiderRange>>());
    let router = FastRust::new("Pages", "1")
        .include_router("/v1", group)
        .into_router();
    let (_, _, spec) = get(&router, "/openapi.json").await;
    let spec: Value = serde_json::from_str(&spec).unwrap();
    for route in ["/v1/pages", "/v1/spelling"] {
        let op = &spec["paths"][route]["get"];
        let params = op["parameters"].as_array().unwrap();
        assert_eq!(params.len(), 1);
        assert_eq!(params[0]["name"], "page");
        assert_eq!(params[0]["required"], true);
        assert_eq!(params[0]["schema"]["type"], "integer");
        assert_eq!(params[0]["schema"]["maximum"], 100);
        assert!(op["responses"]["422"]["content"]["application/json"].is_object());
        let (status, media, body) = get(&router, &format!("{route}?page=more")).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(media, "application/json");
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["detail"][0]["loc"], json!(["query", "page"]));
        assert_eq!(
            get(&router, &format!("{route}?page=101")).await.0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let content = &spec["paths"]["/v1/pages"]["get"]["responses"]["200"]["content"];
    assert_eq!(content["application/json"]["schema"]["type"], "integer");
    assert!(content.get("text/plain").is_none());
    let (status, media, body) = get(&router, "/v1/pages?page=12").await;
    assert_eq!(
        (status, media.as_str(), body.as_str()),
        (StatusCode::OK, "application/json", "12")
    );
}

#[derive(Deserialize, JsonSchema)]
struct Flag {
    #[serde(rename = "page")]
    _page: bool,
}

#[tokio::test]
async fn a_guard_and_handler_can_each_supply_one_end_of_a_range() {
    #[derive(Deserialize, JsonSchema, Validate)]
    struct AtLeast {
        #[serde(rename = "page")]
        #[validate(range(min = 2))]
        _page: i32,
    }
    #[derive(Deserialize, JsonSchema, Validate)]
    struct AtMost {
        #[validate(range(max = 10))]
        page: u16,
    }
    #[get("/limited", dependencies = [ValidatedQuery<AtLeast>])]
    async fn limited(ValidatedQuery(q): ValidatedQuery<AtMost>) -> Json<u16> {
        Json(q.page)
    }

    let api = FastRust::new("Limits", "1").route(limited());
    let spec = api.openapi();
    let param = &spec["paths"]["/limited"]["get"]["parameters"][0]["schema"];
    assert_eq!(param["type"], "integer");
    let rules = param["allOf"].as_array().unwrap();
    assert!(rules.iter().any(|r| r["minimum"] == 2));
    assert!(rules.iter().any(|r| r["maximum"] == 10));
    let router = api.into_router();
    assert_eq!(
        get(&router, "/limited?page=1").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(get(&router, "/limited?page=2").await.2, "2");
    assert_eq!(
        get(&router, "/limited?page=11").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[test]
#[should_panic(expected = "incompatible declarations for query parameter 'page' on '/pages'")]
fn incompatible_shared_parameter_reports_the_route_before_serving() {
    let _ = FastRust::new("Pages", "1")
        .route(pages().dependency::<Query<Flag>>())
        .into_router();
}

#[tokio::test]
async fn defaulted_extractors_can_always_omit_a_shared_key() {
    #[derive(Deserialize, JsonSchema)]
    struct Toggle {
        #[serde(rename = "page", default)]
        _page: bool,
    }
    #[derive(Deserialize, JsonSchema)]
    struct Number {
        #[serde(default)]
        page: u8,
    }
    #[get("/defaults", dependencies = [Query<Toggle>])]
    async fn defaults(Query(q): Query<Number>) -> Json<u8> {
        Json(q.page)
    }
    let api = FastRust::new("Defaults", "1").route(defaults());
    let doc = api.openapi();
    let param = &doc["paths"]["/defaults"]["get"]["parameters"][0];
    assert_eq!(param["required"], false);
    assert_eq!(param["schema"], false);
    let router = api.into_router();
    assert_eq!(get(&router, "/defaults").await.2, "0");
    assert_eq!(
        get(&router, "/defaults?page=1").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[tokio::test]
async fn different_decoders_can_accept_the_same_wire_value() {
    #[derive(Deserialize, JsonSchema)]
    struct Pages {
        #[serde(rename = "page")]
        _pages: Vec<String>,
    }
    #[derive(Deserialize, JsonSchema, Validate)]
    struct ShortText {
        #[serde(rename = "page")]
        #[validate(length(max = 2))]
        _page: String,
    }
    #[get("/single", dependencies = [Query<Pages>])]
    async fn single(Query(q): Query<TextPage>) -> String {
        q.page
    }
    #[get("/digits", dependencies = [ValidatedQuery<ShortText>])]
    async fn digits(ValidatedQuery(q): ValidatedQuery<Page>) -> Json<u32> {
        Json(q.page)
    }
    let api = FastRust::new("Pages", "1").route(single()).route(digits());
    let spec = api.openapi();
    let schema = &spec["paths"]["/digits"]["get"]["parameters"][0]["schema"];
    assert_eq!(schema["type"], "integer");
    assert_eq!(schema["x-fastrust-also-parsed-as"][0]["maxLength"], 2);
    let router = api.into_router();
    assert_eq!(get(&router, "/single?page=tea").await.2, "tea");
    assert_eq!(
        get(&router, "/single?page=tea&page=coffee").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(get(&router, "/digits?page=42").await.2, "42");
    assert_eq!(
        get(&router, "/digits?page=100").await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
}

#[test]
#[should_panic(expected = "use Query<T> with a struct containing a named field")]
fn scalar_query_points_to_the_supported_declaration() {
    #[get("/search")]
    async fn search(Query(page): Query<u32>) -> Json<u32> {
        Json(page)
    }
    let _ = FastRust::new("Search", "1").route(search()).into_router();
}

#[tokio::test]
async fn mixed_case_header_with_lowercase_serde_alias_remains_supported() {
    #[derive(Deserialize, JsonSchema)]
    struct RequestId {
        #[serde(rename = "X-Request-Id", alias = "x-request-id")]
        id: String,
    }
    #[get("/trace")]
    async fn trace(Header(request): Header<RequestId>) -> String {
        request.id
    }
    let api = FastRust::new("Trace", "1").route(trace());
    assert_eq!(
        api.openapi()["paths"]["/trace"]["get"]["parameters"][0]["name"],
        "X-Request-Id"
    );
    let response = api
        .into_router()
        .oneshot(
            Request::get("/trace")
                .header("X-Request-Id", "req-123")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(response.into_body(), 1024).await.unwrap(),
        "req-123"
    );
}
