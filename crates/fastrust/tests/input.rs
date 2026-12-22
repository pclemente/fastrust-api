//! Exercise extraction and rejection through the same Tower service as HTTP.
use axum::{
    Extension, Router,
    body::{Body, to_bytes},
    extract::DefaultBodyLimit,
    http::{Request, StatusCode},
    routing::{get, post},
};
use fastrust::{
    ApiKey, ApiKeyName, AuthError, Authenticated, Bearer, Cookie, Form, Header, Json, Path, Query,
    ValidatedJson, VerifyBearer,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;
use validator::Validate;

#[derive(Deserialize, Serialize, Validate, JsonSchema)]
struct Item {
    #[validate(length(min = 2))]
    name: String,
    #[validate(range(min = 1, max = 10))]
    quantity: u8,
}

#[derive(Deserialize, Serialize, Validate, JsonSchema)]
struct Order {
    #[validate(nested)]
    items: Vec<Item>,
}

async fn order(ValidatedJson(order): ValidatedJson<Order>) -> Json<Order> {
    Json(order)
}

async fn request(app: Router, req: Request<Body>) -> (StatusCode, Value) {
    let res = app.oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = to_bytes(res.into_body(), 1024 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}
fn body_req(path: &str, content_type: &str, body: &str) -> Request<Body> {
    Request::post(path)
        .header("content-type", content_type)
        .body(Body::from(body.to_owned()))
        .unwrap()
}
fn get_req(path: &str) -> Request<Body> {
    Request::get(path).body(Body::empty()).unwrap()
}

#[tokio::test]
async fn nested_model_rules_and_field_types_report_paths_without_echoing_values() {
    let app = Router::new().route("/", post(order));
    let (status, ok) = request(
        app.clone(),
        body_req(
            "/",
            "application/json",
            r#"{"items":[{"name":"tea","quantity":2}]}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ok["items"][0]["name"], "tea");

    let (status, err) = request(
        app.clone(),
        body_req(
            "/",
            "application/json",
            r#"{"items":[{"name":"x","quantity":11}]}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err["detail"][0]["loc"], json!(["body", "items", 0, "name"]));
    assert_eq!(
        err["detail"][1]["loc"],
        json!(["body", "items", 0, "quantity"])
    );
    assert_eq!(err["detail"][0]["ctx"], json!({"min_length":2}));
    assert_eq!(err["detail"][1]["ctx"], json!({"le":10}));

    for (input, field, typ) in [
        (r#"{"items":[{"name":"ok"}]}"#, "quantity", "missing"),
        (
            r#"{"items":[{"name":"ok","quantity":"private-value"}]}"#,
            "quantity",
            "int_type",
        ),
    ] {
        let (status, err) = request(app.clone(), body_req("/", "application/json", input)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(err["detail"][0]["loc"], json!(["body", "items", 0, field]));
        assert_eq!(err["detail"][0]["type"], typ);
        assert!(err["detail"][0].get("ctx").is_none());
        assert!(!err.to_string().contains("private-value"));
    }
}

#[tokio::test]
async fn bad_json_wrong_media_type_and_body_limit_remain_distinguishable() {
    let app = Router::new()
        .route("/", post(order))
        .layer(DefaultBodyLimit::max(12));
    for (content_type, body, status, code) in [
        ("application/json", "{", 422, "json_invalid"),
        ("text/plain", "{}", 415, "media_type"),
        (
            "application/json",
            r#"{"items": [ ] }"#,
            413,
            "body_too_large",
        ),
    ] {
        let (actual, err) = request(app.clone(), body_req("/", content_type, body)).await;
        assert_eq!(actual.as_u16(), status);
        assert_eq!(err["detail"][0]["type"], code);
    }
}

#[tokio::test]
async fn optional_json_accepts_absence_but_rejects_invalid_models() {
    async fn optional(value: Option<ValidatedJson<Item>>) -> Json<bool> {
        Json(value.is_some())
    }
    let app = Router::new().route("/", post(optional));
    let (status, body) =
        request(app.clone(), Request::post("/").body(Body::empty()).unwrap()).await;
    assert_eq!((status, body), (StatusCode::OK, json!(false)));
    let (status, _) = request(
        app,
        body_req("/", "application/json", r#"{"name":"x","quantity":3}"#),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[derive(Deserialize, Serialize)]
struct Search {
    #[serde(default)]
    tag: Vec<String>,
    limit: u16,
}
#[derive(Deserialize)]
struct Client {
    #[serde(rename = "x-client-id")]
    id: u32,
}
#[derive(Deserialize)]
struct Cookies {
    theme: String,
}

#[tokio::test]
async fn query_form_header_and_cookie_use_wire_names_and_preserve_array_values() {
    async fn search(Query(s): Query<Search>) -> Json<Search> {
        Json(s)
    }
    async fn form(Form(s): Form<Search>) -> Json<Search> {
        Json(s)
    }
    async fn prefs(Header(h): Header<Client>, Cookie(c): Cookie<Cookies>) -> Json<Value> {
        Json(json!([h.id, c.theme]))
    }
    let app = Router::new()
        .route("/", get(search).post(form))
        .route("/prefs", get(prefs));
    for req in [
        get_req("/?tag=tea&tag=coffee&limit=2"),
        body_req(
            "/",
            "application/x-www-form-urlencoded",
            "tag=tea&tag=coffee&limit=2",
        ),
    ] {
        assert_eq!(
            request(app.clone(), req).await,
            (StatusCode::OK, json!({"tag":["tea","coffee"], "limit":2}))
        );
    }
    let (status, errors) = request(app.clone(), get_req("/?limit=no")).await;
    assert_eq!(status.as_u16(), 422);
    assert_eq!(errors["detail"][0]["loc"], json!(["query", "limit"]));
    let req = Request::get("/prefs")
        .header("x-client-id", "12")
        .header("cookie", "another=1; theme=blue%2Fwhite")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        request(app.clone(), req).await,
        (StatusCode::OK, json!([12, "blue%2Fwhite"]))
    );
    let (status, errors) = request(app, get_req("/prefs")).await;
    assert_eq!(status.as_u16(), 422);
    assert_eq!(errors["detail"][0]["loc"], json!(["header", "x-client-id"]));
}

#[tokio::test]
async fn path_rejections_identify_the_route_capture() {
    async fn by_id(Path(id): Path<u64>) -> Json<u64> {
        Json(id)
    }
    async fn pair(Path((id, seq)): Path<(u64, u32)>) -> Json<Value> {
        Json(json!([id, seq]))
    }
    let app = Router::new()
        .route("/{id}", get(by_id))
        .route("/{id}/{seq}", get(pair));
    for (uri, capture) in [("/two", "id"), ("/22/three", "seq")] {
        let (status, errors) = request(app.clone(), get_req(uri)).await;
        assert_eq!(status.as_u16(), 422);
        assert_eq!(errors["detail"][0]["loc"], json!(["path", capture]));
    }
}

struct ServiceKey;
impl ApiKeyName for ServiceKey {
    const NAME: &'static str = "x-service-key";
}

struct TestVerifier;
impl VerifyBearer for TestVerifier {
    type Identity = u64;
    async fn verify(&self, token: &str) -> Result<u64, AuthError> {
        match token {
            "test-session" => Ok(7),
            "denied" => Err(AuthError::forbidden()),
            _ => Err(AuthError::unauthorized()),
        }
    }
}

#[tokio::test]
async fn auth_challenges_missing_credentials_and_runs_the_configured_verifier() {
    async fn who(Authenticated(id): Authenticated<TestVerifier>) -> Json<u64> {
        Json(id)
    }
    async fn opt(token: Option<Bearer>) -> Json<bool> {
        Json(token.is_some())
    }
    async fn key(k: ApiKey<ServiceKey>) -> Json<bool> {
        Json(k.key() == "demo")
    }
    let routes = Router::new()
        .route("/", get(who))
        .route("/opt", get(opt))
        .route("/key", get(key));
    let app = routes.clone().layer(Extension(Arc::new(TestVerifier)));
    let res = app.clone().oneshot(get_req("/")).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(res.headers()["www-authenticate"], "Bearer");
    let auth = |path, token| {
        Request::get(path)
            .header("authorization", token)
            .body(Body::empty())
            .unwrap()
    };
    for (token, status) in [
        ("Bearer test-session", 200),
        ("bEaReR test-session", 200),
        ("Bearer denied", 403),
        ("Bearer unknown", 401),
        ("Bearer a, b", 401),
    ] {
        assert_eq!(
            request(app.clone(), auth("/", token)).await.0.as_u16(),
            status
        );
    }
    assert_eq!(
        request(routes, auth("/", "Bearer test-session"))
            .await
            .0
            .as_u16(),
        500
    );
    assert_eq!(request(app.clone(), get_req("/opt")).await.1, json!(false));
    assert_eq!(
        request(app.clone(), auth("/opt", "Basic a"))
            .await
            .0
            .as_u16(),
        401
    );
    let req = Request::get("/key")
        .header("x-service-key", "demo")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        request(app.clone(), req).await,
        (StatusCode::OK, json!(true))
    );
    let ambiguous = Request::get("/")
        .header("authorization", "Bearer test-session")
        .header("authorization", "Bearer unknown")
        .body(Body::empty())
        .unwrap();
    assert_eq!(request(app, ambiguous).await.0.as_u16(), 401);
}

use fastrust::{ApiKeyLocation, Basic, FastRust, OAuth2, OAuthFlow, RequiredScopes, VerifyOAuth2};

struct CookieKey;
impl ApiKeyName for CookieKey {
    const NAME: &'static str = "sid";
    const LOCATION: ApiKeyLocation = ApiKeyLocation::Cookie;
}
struct QueryKey;
impl ApiKeyName for QueryKey {
    const NAME: &'static str = "access_key";
    const LOCATION: ApiKeyLocation = ApiKeyLocation::Query;
}

#[fastrust::get("/legacy")]
async fn legacy(basic: Basic) -> Json<bool> {
    Json(basic.username() == "sam" && basic.password() == "x:y")
}
#[fastrust::get("/keys")]
async fn keys(a: ApiKey<CookieKey>, b: ApiKey<QueryKey>) -> Json<bool> {
    Json(a.key() == "one" && b.key() == "two")
}

struct Provider;
impl VerifyOAuth2 for Provider {
    type Identity = &'static str;
    const SCHEME: &'static str = "Accounts";
    const SCOPES: &'static [(&'static str, &'static str)] = &[("orders:read", "Read orders")];
    const FLOWS: &'static [OAuthFlow] = &[OAuthFlow::AuthorizationCode {
        authorization_url: "https://example.org/authorize",
        token_url: "https://example.org/token",
    }];
    async fn verify(&self, token: &str, scopes: &[&str]) -> Result<Self::Identity, AuthError> {
        match token {
            "valid" if scopes == ["orders:read"] => Ok("reader"),
            "wrong-scope" => Err(AuthError::forbidden()),
            _ => Err(AuthError::unauthorized()),
        }
    }
}
struct ReadOrders;
impl RequiredScopes for ReadOrders {
    const SCOPES: &'static [&'static str] = &["orders:read"];
}

#[fastrust::get("/oauth")]
async fn scoped(user: OAuth2<Provider, ReadOrders>) -> Json<String> {
    Json(user.identity.to_owned())
}
#[fastrust::post("/order")]
async fn schema_order(ValidatedJson(order): ValidatedJson<Order>) -> Json<Order> {
    Json(order)
}

#[tokio::test]
async fn security_schemes_and_field_constraints_match_the_http_contract() {
    let api = FastRust::new("orders", "1")
        .route(legacy())
        .route(keys())
        .route(scoped())
        .route(schema_order());
    let doc = api.openapi();
    let named = &doc["components"]["schemas"]["Output.Issue"];
    let inline = &doc["paths"]["/order"]["post"]["responses"]["422"]["content"]["application/json"]
        ["schema"]["properties"]["detail"]["items"];
    for issue in [named, inline] {
        assert_eq!(issue["properties"]["ctx"]["type"], "object");
        assert!(
            !issue["required"]
                .as_array()
                .unwrap()
                .contains(&json!("ctx"))
        );
    }
    let schemes = &doc["components"]["securitySchemes"];
    assert_eq!(
        schemes["Accounts"]["flows"]["authorizationCode"]["scopes"]["orders:read"],
        "Read orders"
    );
    assert_eq!(
        doc["paths"]["/oauth"]["get"]["security"],
        json!([{"Accounts":["orders:read"]}])
    );
    assert_eq!(schemes["Basic"]["scheme"], "basic");
    assert_eq!(schemes["ApiKey.cookie.sid"]["in"], "cookie");
    assert_eq!(schemes["ApiKey.query.access_5fkey"]["in"], "query");
    let attrs = &doc["components"]["schemas"]["Input.Item"]["properties"];
    assert_eq!(attrs["quantity"]["maximum"], 10);
    assert_eq!(attrs["name"]["minLength"], 2);

    let app = api.into_router().layer(Extension(Arc::new(Provider)));
    for (token, status) in [("valid", 200), ("wrong-scope", 403), ("invalid", 401)] {
        let req = Request::get("/oauth")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap();
        assert_eq!(request(app.clone(), req).await.0.as_u16(), status);
    }
    let req = Request::get("/keys?access_key=two")
        .header("cookie", "sid=one")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        request(app.clone(), req).await,
        (StatusCode::OK, json!(true))
    );
    let req = Request::get("/keys?access_key=a&access_key=b")
        .header("cookie", "sid=one")
        .body(Body::empty())
        .unwrap();
    assert_eq!(request(app.clone(), req).await.0, StatusCode::UNAUTHORIZED);
    let req = Request::get("/legacy")
        .header("authorization", "Basic c2FtOng6eQ==")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        request(app.clone(), req).await,
        (StatusCode::OK, json!(true))
    );
    let res = app.oneshot(get_req("/legacy")).await.unwrap();
    assert_eq!(res.headers()["www-authenticate"], "Basic");
}

#[fastrust::get("/broken")]
async fn broken() -> ValidatedJson<Item> {
    ValidatedJson(Item {
        name: "secret".to_owned(),
        quantity: 42,
    })
}
#[tokio::test]
async fn response_validation_returns_a_documented_500_without_model_details() {
    let api = FastRust::new("test", "1").route(broken());
    assert!(api.openapi()["paths"]["/broken"]["get"]["responses"]["500"].is_object());
    let (status, err) = request(api.into_router(), get_req("/broken")).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(err, json!({"detail":"Internal server error"}));
}

#[tokio::test]
async fn root_list_errors_identify_array_index_and_not_an_internal_field() {
    async fn batch(_: ValidatedJson<Vec<Item>>) -> Json<bool> {
        Json(true)
    }
    let app = Router::new().route("/", post(batch));
    let (status, err) = request(
        app,
        body_req("/", "application/json", r#"[{"name":"x","quantity":2}]"#),
    )
    .await;
    assert_eq!(status.as_u16(), 422);
    assert_eq!(err["detail"][0]["loc"], json!(["body", 0, "name"]));
}

use fastrust::PatchField;
#[derive(Deserialize, Serialize, JsonSchema)]
struct PatchEvent {
    #[serde(default, skip_serializing_if = "PatchField::is_missing")]
    venue: PatchField<String>,
}
#[fastrust::patch("/event")]
async fn patch_event(Json(event): Json<PatchEvent>) -> Json<Option<String>> {
    let mut existing = Some("hall".to_owned());
    event.venue.apply(&mut existing);
    Json(existing)
}
#[tokio::test]
async fn patch_fields_can_clear_a_value_without_treating_omission_as_null() {
    let api = FastRust::new("test", "1").route(patch_event());
    let doc = api.openapi();
    let schema = &doc["components"]["schemas"]["Input.PatchEvent"];
    assert!(schema["required"].is_null());
    assert_eq!(
        schema["properties"]["venue"]["type"],
        json!(["string", "null"])
    );
    let app = api.into_router();
    for (body, expected) in [
        ("{}", json!("hall")),
        (r#"{"venue":null}"#, Value::Null),
        (r#"{"venue":"studio"}"#, json!("studio")),
    ] {
        let req = Request::patch("/event")
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();
        assert_eq!(request(app.clone(), req).await, (StatusCode::OK, expected));
    }
}

#[cfg(feature = "model-types")]
mod model_formats {
    use super::*;
    use fastrust::model_types::{DateTime, NaiveDate, Url, Utc, Uuid};

    #[derive(Deserialize, Serialize, JsonSchema)]
    struct Reservation {
        id: Uuid,
        day: NaiveDate,
        booked_at: DateTime<Utc>,
        callback: Url,
    }
    #[fastrust::post("/reservations")]
    async fn reservation(body: Json<Reservation>) -> Json<Reservation> {
        body
    }

    #[tokio::test]
    async fn structured_scalar_formats_are_documented_and_invalid_values_are_rejected() {
        let api = FastRust::new("test", "1").route(reservation());
        let doc = api.openapi();
        let attrs = &doc["components"]["schemas"]["Input.Reservation"]["properties"];
        for (name, format) in [
            ("id", "uuid"),
            ("day", "date"),
            ("booked_at", "date-time"),
            ("callback", "uri"),
        ] {
            assert_eq!(attrs[name]["format"], format);
        }
        let app = api.into_router();
        let good = json!({"id":"2bf84b54-7679-4bdd-b4e3-f4db37194c8c","day":"2026-01-03",
            "booked_at":"2026-01-03T00:15:41+00:00","callback":"https://example.org/callback"});
        assert_eq!(
            request(
                app.clone(),
                body_req("/reservations", "application/json", &good.to_string())
            )
            .await
            .0,
            StatusCode::OK
        );
        for (field, val) in [
            ("id", "no"),
            ("day", "2026-02-30"),
            ("booked_at", "yesterday"),
            ("callback", "not a URL"),
        ] {
            let mut bad = good.clone();
            bad[field] = json!(val);
            let (status, err) = request(
                app.clone(),
                body_req("/reservations", "application/json", &bad.to_string()),
            )
            .await;
            assert_eq!(status.as_u16(), 422);
            assert_eq!(err["detail"][0]["loc"], json!(["body", field]));
        }
    }
}

#[tokio::test]
async fn raw_credentials_are_redacted_and_optional_extractors_reject_bad_credentials() {
    async fn redact(b: Bearer, k: ApiKey<ServiceKey>) -> Json<String> {
        Json(format!("{b:?} {k:?}"))
    }
    async fn basic(b: Option<Basic>) -> Json<Option<String>> {
        Json(b.map(|v| format!("{v:?}")))
    }
    async fn key(k: Option<ApiKey<ServiceKey>>) -> Json<bool> {
        Json(k.is_some())
    }
    let routes = Router::new()
        .route("/", get(redact))
        .route("/basic", get(basic))
        .route("/key", get(key));
    let req = Request::get("/")
        .header("authorization", "Bearer private-bearer")
        .header("x-service-key", "private-key")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        request(routes.clone(), req).await.1,
        "Bearer([redacted]) ApiKey([redacted])"
    );
    let req = Request::get("/basic")
        .header("authorization", "Basic c2FtOng6eQ==")
        .body(Body::empty())
        .unwrap();
    assert_eq!(request(routes.clone(), req).await.1, "Basic([redacted])");
    assert_eq!(
        request(routes.clone(), get_req("/basic")).await.1,
        Value::Null
    );
    assert_eq!(request(routes.clone(), get_req("/key")).await.1, false);
    for req in [
        Request::get("/basic")
            .header("authorization", "Basic private-bad")
            .body(Body::empty())
            .unwrap(),
        Request::get("/key")
            .header("x-service-key", "private-first")
            .header("x-service-key", "private-second")
            .body(Body::empty())
            .unwrap(),
    ] {
        assert_eq!(
            request(routes.clone(), req).await,
            (
                StatusCode::UNAUTHORIZED,
                json!({"detail":"Not authenticated"})
            )
        );
    }
}

#[fastrust::get("/reader")]
async fn reader(user: Option<OAuth2<Provider, ReadOrders>>) -> Json<bool> {
    Json(user.is_some())
}
#[tokio::test]
async fn optional_verified_auth_has_an_anonymous_alternative_but_never_ignores_a_rejected_token() {
    let api = FastRust::new("test", "1").route(reader());
    assert_eq!(
        api.openapi()["paths"]["/reader"]["get"]["security"],
        json!([{"Accounts":["orders:read"]},{}])
    );
    let app = api.into_router().layer(Extension(Arc::new(Provider)));
    assert_eq!(
        request(app.clone(), get_req("/reader")).await,
        (StatusCode::OK, json!(false))
    );
    for (auth, expected) in [
        ("Bearer valid", 200),
        ("Bearer invalid", 401),
        ("Bearer wrong-scope", 403),
        ("Basic xyz", 401),
    ] {
        let req = Request::get("/reader")
            .header("authorization", auth)
            .body(Body::empty())
            .unwrap();
        assert_eq!(request(app.clone(), req).await.0.as_u16(), expected);
    }
}

#[fastrust::post("/items/{quantity}")]
async fn create_item(Path(quantity): Path<u8>) -> (StatusCode, ValidatedJson<Item>) {
    (
        StatusCode::CREATED,
        ValidatedJson(Item {
            name: "paper".into(),
            quantity,
        }),
    )
}

type PixelMap = std::collections::BTreeMap<(u8, u8), u8>;

#[fastrust::post("/invalid-map", status = 204)]
fn invalid_map() -> (StatusCode, Json<PixelMap>) {
    // A JSON object cannot represent tuple keys.
    (StatusCode::CREATED, Json(PixelMap::from([((1, 2), 3)])))
}

#[tokio::test]
async fn status_tuples_preserve_json_failures() {
    let api = FastRust::new("print", "1")
        .route(create_item())
        .route(invalid_map());
    let spec = api.openapi();
    let responses = &spec["paths"]["/items/{quantity}"]["post"]["responses"];
    assert!(responses["500"].is_object());
    assert!(responses["default"]["content"]["application/json"].is_object());
    let app = api.into_router();
    for (uri, expected, body) in [
        (
            "/items/3",
            StatusCode::CREATED,
            json!({"name": "paper", "quantity": 3}),
        ),
        (
            "/items/0",
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"detail": "Internal server error"}),
        ),
        (
            "/invalid-map",
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"detail": "Internal server error"}),
        ),
    ] {
        let req = Request::post(uri).body(Body::empty()).unwrap();
        assert_eq!(request(app.clone(), req).await, (expected, body), "{uri}");
    }
}
