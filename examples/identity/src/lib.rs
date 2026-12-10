use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use fastrust::{axum::Router, prelude::*, serde_json::json};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use url::Url;

pub struct Provider {
    key: DecodingKey,
    validation: Validation,
    discovery: String,
}

impl Provider {
    /// The trust anchor and validation policy come from server configuration.
    pub fn new(public_pem: &[u8], issuer: &str, audience: &str) -> io::Result<Self> {
        let invalid = |message| io::Error::new(io::ErrorKind::InvalidInput, message);
        let url =
            Url::parse(issuer).map_err(|_| invalid("JWT_ISSUER must be an absolute HTTPS URL"))?;
        if url.scheme() != "https"
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(invalid(
                "JWT_ISSUER must be an HTTPS issuer URL without credentials, query or fragment",
            ));
        }
        if audience.trim().is_empty() {
            return Err(invalid("JWT_AUDIENCE is required"));
        }
        let key = DecodingKey::from_ed_pem(public_pem)
            .map_err(|_| invalid("expected an Ed25519 public key in PEM format"))?;
        let mut validation = Validation::new(Algorithm::EdDSA);
        validation.set_issuer(&[issuer]);
        validation.set_audience(&[audience]);
        validation.set_required_spec_claims(&["iss", "aud", "exp", "sub"]);
        validation.validate_exp = true;
        validation.validate_nbf = true;
        validation.leeway = 0;
        let discovery = format!(
            "{}/.well-known/openid-configuration",
            issuer.trim_end_matches('/')
        );
        Ok(Self {
            key,
            validation,
            discovery,
        })
    }
}

#[derive(Deserialize)]
struct AccessClaims {
    // The provider uses the JWT scalar issuer claim and integral NumericDate.
    // jsonwebtoken checks these values against the validation policy.
    #[serde(rename = "iss")]
    _issuer: String,
    #[serde(rename = "exp")]
    _expires_at: u64,
    sub: String,
    #[serde(default)]
    scope: String,
}

impl VerifyOAuth2 for Provider {
    type Identity = String;
    const SCHEME: &'static str = "ReportsIssuer";
    // app() sets the public URL from trusted issuer configuration at startup.
    const OPENID_CONNECT_URL: Option<&'static str> = Some(".well-known/openid-configuration");
    const SCOPES: &'static [(&'static str, &'static str)] = &[
        ("reports:read", "Read the report count"),
        ("reports:write", "Create a report"),
    ];

    async fn verify(
        &self,
        token: &str,
        required_scopes: &[&str],
    ) -> Result<Self::Identity, AuthError> {
        let verified = decode::<AccessClaims>(token, &self.key, &self.validation)
            .map_err(|_| AuthError::unauthorized())?;
        if !verified
            .header
            .typ
            .as_deref()
            .is_some_and(|typ| typ.eq_ignore_ascii_case("at+jwt"))
            || verified.claims.sub.trim().is_empty()
        {
            return Err(AuthError::unauthorized());
        }
        if !required_scopes.iter().all(|scope| {
            verified
                .claims
                .scope
                .split(' ')
                .any(|granted| granted == *scope)
        }) {
            return Err(AuthError::forbidden());
        }
        Ok(verified.claims.sub)
    }
}

struct ReadReports;
impl RequiredScopes for ReadReports {
    const SCOPES: &'static [&'static str] = &["reports:read"];
}
struct WriteReports;
impl RequiredScopes for WriteReports {
    const SCOPES: &'static [&'static str] = &["reports:write"];
}

/// Return the verified subject, or null for an anonymous request.
#[get("/session")]
async fn session(identity: Option<OAuth2<Provider>>) -> Json<Option<String>> {
    Json(identity.map(|value| value.identity))
}

#[get("/reports/count")]
async fn count(
    _: OAuth2<Provider, ReadReports>,
    Extension(counter): Extension<Arc<AtomicU64>>,
) -> Json<u64> {
    Json(counter.load(Ordering::Relaxed))
}

#[derive(Serialize, JsonSchema)]
struct Report {
    number: u64,
    created_by: String,
}

#[post("/reports", status = 201)]
async fn create_report(
    identity: OAuth2<Provider, WriteReports>,
    Extension(counter): Extension<Arc<AtomicU64>>,
) -> Json<Report> {
    Json(Report {
        number: counter.fetch_add(1, Ordering::Relaxed) + 1,
        created_by: identity.identity,
    })
}

pub fn app(provider: Provider) -> Router {
    let discovery = provider.discovery.clone();
    FastRust::new("Reports", "1")
        .route(session())
        .route(count())
        .route(create_report())
        .transform_openapi(move |doc| {
            doc["components"]["securitySchemes"][Provider::SCHEME]["openIdConnectUrl"] =
                json!(discovery);
        })
        .into_router()
        .layer(Extension(Arc::new(provider)))
        .layer(Extension(Arc::new(AtomicU64::new(0))))
}
