use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::FromRequestParts,
    http::{Request, StatusCode, request::Parts},
};
use fastrust::{
    extra::{DependencyOverride, Depends},
    prelude::*,
};
use serde_json::{Value, json};
use tower::ServiceExt;

struct TokenVerifier;
impl VerifyBearer for TokenVerifier {
    type Identity = ();
    async fn verify(&self, token: &str) -> Result<(), AuthError> {
        if token == "allowed" {
            Ok(())
        } else {
            Err(AuthError::forbidden())
        }
    }
}

#[derive(Deserialize, JsonSchema)]
struct TenantHeader {
    #[serde(rename = "x-tenant")]
    tenant: String,
}
#[derive(Clone)]
struct Tenant(String);
impl<S: Send + Sync> FromRequestParts<S> for Tenant {
    type Rejection = fastrust::RequestError;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Arc<AtomicUsize>>()
            .unwrap()
            .fetch_add(1, Ordering::SeqCst);
        let Header(header) = Header::<TenantHeader>::from_request_parts(parts, state).await?;
        Ok(Self(header.tenant))
    }
}
impl ApiInput for Tenant {
    fn describe_input(name: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        Header::<TenantHeader>::describe_input(name, op, schemas);
    }
}

#[get("/public")]
async fn public() -> &'static str {
    "ok"
}

#[post("/run")]
async fn run(Depends(tenant): Depends<Tenant>, Json(value): Json<String>) -> Json<String> {
    Json(format!("{}:{value}", tenant.0))
}

fn app() -> FastRust {
    let protected = ApiRouter::new()
        .route(run().dependency::<Depends<Tenant>>())
        .dependency::<Authenticated<TokenVerifier>>();
    let org = ApiRouter::new()
        .dependency::<Depends<Tenant>>()
        .include_router("/tools", protected);
    // Adding the app guard last must protect all registered user operations.
    FastRust::new("Scopes", "1")
        .route(public())
        .include_router("/org", org)
        .dependency::<Option<Bearer>>()
}

async fn request(
    router: &Router,
    method: &str,
    path: &str,
    tenant: Option<&str>,
    token: Option<&str>,
) -> (StatusCode, Vec<u8>) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(tenant) = tenant {
        req = req.header("x-tenant", tenant);
    }
    if let Some(token) = token {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    let res = router
        .clone()
        .oneshot(req.body(Body::from(r#""data""#)).unwrap())
        .await
        .unwrap();
    (
        res.status(),
        to_bytes(res.into_body(), 100_000).await.unwrap().to_vec(),
    )
}

#[tokio::test]
async fn groups_run_in_order_keep_the_body_and_share_cached_values_with_the_handler() {
    let count = Arc::new(AtomicUsize::new(0));
    let router = app()
        .into_router()
        .layer(Extension(count.clone()))
        .layer(Extension(Arc::new(TokenVerifier)));
    let path = "/org/tools/run";
    // Parent headers are checked before child credentials.
    assert_eq!(
        request(&router, "POST", path, None, None).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        request(&router, "POST", path, Some("north"), None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&router, "POST", path, Some("north"), Some("invalid"))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let before = count.load(Ordering::SeqCst);
    let (status, body) = request(&router, "POST", path, Some("north"), Some("allowed")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        "north:data"
    );
    assert_eq!(count.load(Ordering::SeqCst), before + 1);
    // A replacement in a separate router instance is seen by all three Depends<Tenant> lookups.
    let test = router
        .clone()
        .layer(Extension(DependencyOverride(Tenant("test".into()))));
    let (status, body) = request(&test, "POST", path, None, Some("allowed")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), "test:data");
    assert_eq!(count.load(Ordering::SeqCst), before + 1);
    assert_eq!(
        request(&router, "GET", "/public", None, None).await.0,
        StatusCode::OK
    );
    assert_eq!(
        request(&router, "DELETE", path, None, None).await.0,
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert_eq!(
        request(&router, "GET", "/missing", None, None).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn scoped_parameters_security_and_rejections_match_the_http_contract() {
    let router = app().into_router();
    let (status, wire) = request(&router, "GET", "/openapi.json", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let doc: Value = serde_json::from_slice(&wire).unwrap();
    let op = &doc["paths"]["/org/tools/run"]["post"];
    let public = &doc["paths"]["/public"]["get"];
    assert_eq!(public["security"], json!([{"Bearer": []}, {}]));
    // Outer optional auth must never weaken the inner required check.
    assert_eq!(op["security"], json!([{"Bearer": []}]));
    assert_eq!(op["parameters"].as_array().unwrap().len(), 1);
    assert_eq!(op["parameters"][0]["name"], "x-tenant");
    assert_eq!(op["parameters"][0]["required"], true);
    assert!(op["responses"]["401"].is_object());
    assert!(op["responses"]["403"].is_object());
    assert!(op["responses"]["422"].is_object());
    assert_eq!(
        op["requestBody"]["content"]["application/json"]["schema"]["type"],
        "string"
    );
    assert!(public.get("parameters").is_none());
    assert!(public["responses"].get("422").is_none());
}

#[get("/one")]
async fn one() {}
#[get("/two", responses = [(409, Json<u32>)])]
async fn two() {}

#[tokio::test]
async fn mounting_routers_twice_disambiguates_ids_and_honors_local_metadata() {
    let child = ApiRouter::new()
        .route(one())
        .route(two())
        .response::<String>(409);
    let group = ApiRouter::new()
        .include_router("/group", child)
        .response::<Json<bool>>(409);
    let api = FastRust::new("Versions", "1")
        .include_router("/v1", group.clone().deprecated(true))
        .include_router("/v2", group.clone())
        .include_router("/preview", group.include_in_schema(false));
    let doc = api.openapi();
    let old = &doc["paths"]["/v1/group/one"]["get"];
    let new = &doc["paths"]["/v2/group/one"]["get"];
    assert_ne!(old["operationId"], new["operationId"]);
    assert!(old["operationId"].as_str().unwrap().contains("v1"));
    assert_eq!(old["deprecated"], true);
    assert!(new.get("deprecated").is_none());
    assert!(new["responses"]["409"]["content"]["text/plain"].is_object());
    assert_eq!(
        doc["paths"]["/v2/group/two"]["get"]["responses"]["409"]["content"]["application/json"]["schema"]
            ["type"],
        "integer"
    );
    assert!(doc["paths"].get("/preview/group/one").is_none());
    assert_eq!(
        request(&api.into_router(), "GET", "/preview/group/one", None, None)
            .await
            .0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_capture_with_a_static_prefix_agrees_on_the_wire_and_in_openapi() {
    #[get("/job-{number}")]
    async fn numbered(Path(number): Path<u32>) -> Json<u32> {
        Json(number)
    }
    let api = FastRust::new("Jobs", "1").route(numbered());
    let doc = api.openapi();
    let param = &doc["paths"]["/job-{number}"]["get"]["parameters"][0];
    assert_eq!(param["name"], "number");
    assert_eq!(param["schema"]["type"], "integer");
    let (status, bytes) = request(&api.into_router(), "GET", "/job-42", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, b"42");
}
