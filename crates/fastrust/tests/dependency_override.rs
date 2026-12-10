use axum::{
    Extension, Router,
    body::{Body, to_bytes},
    extract::FromRequestParts,
    http::{Request, StatusCode, request::Parts},
    routing::get,
};
use fastrust::extra::{DependencyOverride, Depends};
use tower::ServiceExt;

#[derive(Clone)]
struct Tenant(String);

impl<S: Send + Sync> FromRequestParts<S> for Tenant {
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .headers
            .get("x-tenant")
            .and_then(|h| h.to_str().ok())
            .map(|s| Self(s.to_owned()))
            .ok_or(StatusCode::UNAUTHORIZED)
    }
}

#[derive(Clone)]
struct Workspace(String);
impl<S: Send + Sync> FromRequestParts<S> for Workspace {
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Depends(tenant) = Depends::<Tenant>::from_request_parts(parts, state).await?;
        Ok(Self(format!("tenant:{}", tenant.0)))
    }
}

#[tokio::test]
async fn an_override_replaces_a_nested_lookup_only_on_the_router_that_installs_it() {
    async fn workspace(Depends(workspace): Depends<Workspace>) -> String {
        workspace.0
    }
    let real = Router::new().route("/", get(workspace));
    let test = real
        .clone()
        .layer(Extension(DependencyOverride(Tenant("test-1".to_owned()))));
    let req = || Request::get("/").body(Body::empty()).unwrap();
    assert_eq!(
        real.clone().oneshot(req()).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
    let res = test.oneshot(req()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(res.into_body(), 64).await.unwrap(),
        "tenant:test-1"
    );
    let req = Request::get("/")
        .header("x-tenant", "real")
        .body(Body::empty())
        .unwrap();
    let res = real.oneshot(req).await.unwrap();
    assert_eq!(to_bytes(res.into_body(), 64).await.unwrap(), "tenant:real");
}
