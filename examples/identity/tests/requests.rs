#[path = "../support/demo_issuer.rs"]
mod demo_issuer;
use demo_issuer::{AUDIENCE, DemoIssuer, ISSUER};
use fastrust::{
    axum::{
        Router,
        body::{Body, to_bytes},
    },
    http::{Method, Request, StatusCode, header},
};
use fastrust_identity::{Provider, app};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn request(
    router: &Router,
    method: Method,
    path: &str,
    token: Option<&str>,
) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let res = router
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    if res.status() == StatusCode::UNAUTHORIZED {
        assert_eq!(res.headers()[header::WWW_AUTHENTICATE], "Bearer");
    }
    let status = res.status();
    let body = to_bytes(res.into_body(), 256 * 1024).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn authenticated_routes_publish_and_enforce_the_same_scopes() {
    let issuer = DemoIssuer::fresh().unwrap();
    let router = app(Provider::new(issuer.public_pem.as_bytes(), ISSUER, AUDIENCE).unwrap());
    let read = issuer
        .sign(&DemoIssuer::claims("reports:read"), "at+jwt")
        .unwrap();
    let write = issuer
        .sign(&DemoIssuer::claims("reports:write"), "at+jwt")
        .unwrap();
    assert_eq!(
        request(&router, Method::GET, "/session", None).await,
        (StatusCode::OK, Value::Null)
    );
    assert_eq!(
        request(&router, Method::GET, "/session", Some(&read)).await,
        (StatusCode::OK, json!("demo-reader"))
    );
    assert_eq!(
        request(&router, Method::GET, "/reports/count", None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&router, Method::POST, "/reports", Some(&read))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(&router, Method::GET, "/reports/count", Some(&read)).await,
        (StatusCode::OK, json!(0))
    );
    assert_eq!(
        request(&router, Method::POST, "/reports", Some(&write)).await,
        (
            StatusCode::CREATED,
            json!({"number":1,"created_by":"demo-reader"})
        )
    );
    assert_eq!(
        request(&router, Method::GET, "/reports/count", Some(&read)).await,
        (StatusCode::OK, json!(1))
    );

    let (_, doc) = request(&router, Method::GET, "/openapi.json", None).await;
    assert_eq!(
        doc["components"]["securitySchemes"]["ReportsIssuer"]["openIdConnectUrl"],
        format!("{ISSUER}/.well-known/openid-configuration")
    );
    assert_eq!(
        doc["paths"]["/reports/count"]["get"]["security"],
        json!([{"ReportsIssuer":["reports:read"]}])
    );
    assert_eq!(
        doc["paths"]["/reports"]["post"]["security"],
        json!([{"ReportsIssuer":["reports:write"]}])
    );
}

#[tokio::test]
async fn signature_claims_token_type_and_scope_are_checked_before_access() {
    let issuer = DemoIssuer::fresh().unwrap();
    let router = app(Provider::new(issuer.public_pem.as_bytes(), ISSUER, AUDIENCE).unwrap());
    let now = get_current_timestamp();
    let valid = DemoIssuer::claims("reports:read");
    let mut tokens = Vec::new();
    for (field, bad) in [
        ("iss", json!("https://different.example.invalid")),
        ("aud", json!("unrelated-api")),
        ("exp", json!(now - 60)),
        ("nbf", json!(now + 600)),
        ("sub", json!("")),
    ] {
        let mut claims = valid.clone();
        claims[field] = bad;
        tokens.push((field, issuer.sign(&claims, "at+jwt").unwrap()));
    }
    let mut no_exp = valid.clone();
    no_exp.as_object_mut().unwrap().remove("exp");
    tokens.push((
        "missing expiration",
        issuer.sign(&no_exp, "at+jwt").unwrap(),
    ));
    tokens.push((
        "different signer",
        DemoIssuer::fresh().unwrap().sign(&valid, "at+jwt").unwrap(),
    ));
    tokens.push(("other JWT profile", issuer.sign(&valid, "JWT").unwrap()));
    // A real token using a different configured algorithm is still ineligible.
    let mut secret = [0; 32];
    getrandom::fill(&mut secret).unwrap();
    let mut hs = Header::new(Algorithm::HS256);
    hs.typ = Some("at+jwt".into());
    tokens.push((
        "wrong algorithm",
        encode(&hs, &valid, &EncodingKey::from_secret(&secret).unwrap()).unwrap(),
    ));
    for (reason, token) in tokens {
        let (status, body) = request(&router, Method::GET, "/session", Some(&token)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{reason}");
        assert_eq!(body, json!({"detail":"Not authenticated"}));
    }

    let similar = issuer
        .sign(&DemoIssuer::claims("reports:read-all"), "at+jwt")
        .unwrap();
    assert_eq!(
        request(&router, Method::GET, "/reports/count", Some(&similar))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let mut multi = DemoIssuer::claims("profile reports:read reports:write");
    multi["aud"] = json!(["other", AUDIENCE]);
    let token = issuer.sign(&multi, "at+jwt").unwrap();
    assert_eq!(
        request(&router, Method::GET, "/reports/count", Some(&token))
            .await
            .0,
        StatusCode::OK
    );
}
