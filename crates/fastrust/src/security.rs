//! [`Basic`], [`Bearer`] and [`ApiKey`] read credentials. [`Authenticated`] and
//! [`OAuth2`] check tokens using application-supplied verifiers.

use axum::{
    extract::{FromRequestParts, OptionalFromRequestParts},
    http::{HeaderMap, HeaderName, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::json;
use std::{fmt, future::Future, marker::PhantomData, sync::Arc};

use crate::{ApiInput, ApiOutput, OperationDoc, Schemas};

#[derive(Debug, Serialize, JsonSchema)]
struct AuthDetail {
    detail: &'static str,
}

/// Return this from a verifier to deny a request. Unauthorized bearer responses
/// include a `WWW-Authenticate: Bearer` challenge.
#[derive(Clone, Copy, Debug)]
pub struct AuthError {
    status: StatusCode,
    challenge: Option<&'static str>,
}

impl AuthError {
    pub fn unauthorized() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            challenge: Some("Bearer"),
        }
    }

    pub fn forbidden() -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            challenge: None,
        }
    }

    /// Challenge for HTTP Basic authentication.
    pub fn basic_unauthorized() -> Self {
        Self {
            challenge: Some("Basic"),
            ..Self::unauthorized()
        }
    }

    fn api_key() -> Self {
        Self {
            challenge: Some("APIKey"),
            ..Self::unauthorized()
        }
    }

    fn not_configured() -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            challenge: None,
        }
    }

    pub fn status(&self) -> StatusCode {
        self.status
    }
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.status.fmt(f)
    }
}

impl std::error::Error for AuthError {}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let detail = match self.status {
            StatusCode::UNAUTHORIZED => "Not authenticated",
            StatusCode::FORBIDDEN => "Insufficient permissions",
            _ => "Authentication service unavailable",
        };
        let mut response = (self.status, axum::Json(AuthDetail { detail })).into_response();
        if let Some(challenge) = self.challenge {
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                axum::http::HeaderValue::from_static(challenge),
            );
        }
        response
    }
}

impl ApiOutput for AuthError {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        op.json_error::<AuthDetail>(401, "Not authenticated", schemas);
        op.json_error::<AuthDetail>(403, "Insufficient permissions", schemas);
    }
}

// Reject ambiguous credentials, including duplicate authorization headers.
fn one_header<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Result<Option<&'a str>, ()> {
    let mut values = headers.get_all(name).iter();
    match (values.next(), values.next()) {
        (None, _) => Ok(None),
        (Some(value), None) => value
            .to_str()
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(Some)
            .ok_or(()),
        _ => Err(()),
    }
}

/// Raw OAuth 2.0 bearer credential. This extractor checks the header syntax,
/// not the signature, expiry, issuer, audience, or permissions.
pub struct Bearer(String);

impl Bearer {
    pub fn token(&self) -> &str {
        &self.0
    }

    fn read(parts: &Parts) -> Result<Option<Self>, AuthError> {
        let Some(header) = one_header(&parts.headers, &header::AUTHORIZATION)
            .map_err(|_| AuthError::unauthorized())?
        else {
            return Ok(None);
        };
        let (scheme, token) = header.split_once(' ').ok_or_else(AuthError::unauthorized)?;
        let token = token.trim_start_matches(' ');
        // RFC 6750 b64token: a nonempty base followed by optional padding.
        let base = token.trim_end_matches('=');
        let legal = !base.is_empty()
            && base
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-._~+/".contains(&c));
        if !scheme.eq_ignore_ascii_case("Bearer") || !legal {
            return Err(AuthError::unauthorized());
        }
        Ok(Some(Self(token.to_owned())))
    }
}

impl fmt::Debug for Bearer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Bearer([redacted])")
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Bearer {
    type Rejection = AuthError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, AuthError> {
        Self::read(parts)?.ok_or_else(AuthError::unauthorized)
    }
}
impl<S: Send + Sync> OptionalFromRequestParts<S> for Bearer {
    type Rejection = AuthError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Option<Self>, AuthError> {
        Self::read(parts)
    }
}

impl ApiInput for Bearer {
    fn describe_input(_: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        op.security(
            "Bearer",
            json!({"type": "http", "scheme": "bearer"}),
            schemas,
        );
        op.json_error::<AuthDetail>(401, "Not authenticated", schemas);
    }
}

/// Location of an API key on the wire.
#[derive(Clone, Copy, Debug)]
pub enum ApiKeyLocation {
    Header,
    Query,
    Cookie,
}

impl ApiKeyLocation {
    fn as_str(self) -> &'static str {
        match self {
            Self::Header => "header",
            Self::Query => "query",
            Self::Cookie => "cookie",
        }
    }
}

/// Names the parameter from which to read a key. The default location is a header.
pub trait ApiKeyName {
    const LOCATION: ApiKeyLocation = ApiKeyLocation::Header;
    const NAME: &'static str;
}

/// Raw API key read from the location specified by `N`.
pub struct ApiKey<N>(String, PhantomData<fn() -> N>);

impl<N: ApiKeyName> ApiKey<N> {
    pub fn key(&self) -> &str {
        &self.0
    }

    fn read(parts: &Parts) -> Result<Option<Self>, AuthError> {
        let key = match N::LOCATION {
            ApiKeyLocation::Header => {
                let name = HeaderName::from_bytes(N::NAME.as_bytes())
                    .map_err(|_| AuthError::not_configured())?;
                one_header(&parts.headers, &name)
                    .map_err(|_| AuthError::api_key())?
                    .map(str::to_owned)
            }
            ApiKeyLocation::Query => {
                let mut entries =
                    form_urlencoded::parse(parts.uri.query().unwrap_or_default().as_bytes())
                        .filter(|(k, _)| k == N::NAME);
                let first = entries.next().map(|(_, v)| v.into_owned());
                if entries.next().is_some() {
                    return Err(AuthError::api_key());
                }
                first
            }
            ApiKeyLocation::Cookie => {
                let mut found = None;
                for line in parts.headers.get_all(header::COOKIE) {
                    let line = line.to_str().map_err(|_| AuthError::api_key())?;
                    for cookie in cookie::Cookie::split_parse(line) {
                        let cookie = cookie.map_err(|_| AuthError::api_key())?;
                        if cookie.name() == N::NAME {
                            if found.is_some() {
                                return Err(AuthError::api_key());
                            }
                            found = Some(cookie.value_trimmed().to_owned());
                        }
                    }
                }
                found
            }
        };
        match key {
            Some(k) if k.trim().is_empty() => Err(AuthError::api_key()),
            Some(k) => Ok(Some(Self(k, PhantomData))),
            None => Ok(None),
        }
    }
}
impl<N> fmt::Debug for ApiKey<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey([redacted])")
    }
}
impl<S: Send + Sync, N: ApiKeyName> FromRequestParts<S> for ApiKey<N> {
    type Rejection = AuthError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, AuthError> {
        Self::read(parts)?.ok_or_else(AuthError::api_key)
    }
}
impl<S: Send + Sync, N: ApiKeyName> OptionalFromRequestParts<S> for ApiKey<N> {
    type Rejection = AuthError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Option<Self>, AuthError> {
        Self::read(parts)
    }
}
impl<N: ApiKeyName> ApiInput for ApiKey<N> {
    fn describe_input(_: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        // Component keys must match [a-zA-Z0-9._-]+, while HTTP token characters are broader.
        let mut id = format!("ApiKey.{}.", N::LOCATION.as_str());
        for b in N::NAME.bytes() {
            if b.is_ascii_alphanumeric() || b"-.".contains(&b) {
                id.push(b as char);
            } else {
                use std::fmt::Write;
                let _ = write!(id, "_{b:02x}");
            }
        }
        op.security(
            &id,
            json!({"type": "apiKey", "in": N::LOCATION.as_str(), "name": N::NAME}),
            schemas,
        );
        op.json_error::<AuthDetail>(401, "Not authenticated", schemas);
    }
}

/// The application implements token verification and returns its domain identity.
/// Install one shared verifier with `axum::Extension(Arc::new(verifier))`.
pub trait VerifyBearer: Send + Sync + 'static {
    type Identity: Send;
    fn verify(&self, token: &str)
    -> impl Future<Output = Result<Self::Identity, AuthError>> + Send;
}

/// A verified bearer identity, available only after the shared verifier accepts
/// the request. Missing verifier configuration fails closed.
pub struct Authenticated<V: VerifyBearer>(pub V::Identity);

impl<V: VerifyBearer> Clone for Authenticated<V>
where
    V::Identity: Clone,
{
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<S: Send + Sync, V: VerifyBearer> FromRequestParts<S> for Authenticated<V> {
    type Rejection = AuthError;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, AuthError> {
        let bearer = <Bearer as FromRequestParts<S>>::from_request_parts(parts, state).await?;
        let verifier = parts
            .extensions
            .get::<Arc<V>>()
            .ok_or_else(AuthError::not_configured)?;
        verifier.verify(bearer.token()).await.map(Self)
    }
}
impl<S: Send + Sync, V: VerifyBearer> OptionalFromRequestParts<S> for Authenticated<V> {
    type Rejection = AuthError;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Option<Self>, AuthError> {
        // Only a missing header means anonymous. A bad credential still fails.
        if !parts.headers.contains_key(header::AUTHORIZATION) {
            return Ok(None);
        }
        <Self as FromRequestParts<S>>::from_request_parts(parts, state)
            .await
            .map(Some)
    }
}
impl<V: VerifyBearer> ApiInput for Authenticated<V> {
    fn describe_input(name: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        Bearer::describe_input(name, op, schemas);
        op.json_error::<AuthDetail>(403, "Insufficient permissions", schemas);
    }
}

/// Username and password from HTTP Basic authentication. The handler must verify
/// the credentials; neither the encoded header nor the password is included in
/// the Debug representation.
pub struct Basic {
    username: String,
    password: String,
}

impl Basic {
    pub fn username(&self) -> &str {
        &self.username
    }
    pub fn password(&self) -> &str {
        &self.password
    }

    fn read(parts: &Parts) -> Result<Option<Self>, AuthError> {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let Some(auth) = one_header(&parts.headers, &header::AUTHORIZATION)
            .map_err(|_| AuthError::basic_unauthorized())?
        else {
            return Ok(None);
        };
        let (scheme, value) = auth
            .split_once(' ')
            .ok_or_else(AuthError::basic_unauthorized)?;
        if !scheme.eq_ignore_ascii_case("basic") {
            return Err(AuthError::basic_unauthorized());
        }
        let decoded = STANDARD
            .decode(value.trim_start_matches(' '))
            .map_err(|_| AuthError::basic_unauthorized())?;
        let decoded = std::str::from_utf8(&decoded).map_err(|_| AuthError::basic_unauthorized())?;
        if decoded.chars().any(char::is_control) {
            return Err(AuthError::basic_unauthorized());
        }
        let (username, password) = decoded
            .split_once(':')
            .ok_or_else(AuthError::basic_unauthorized)?;
        Ok(Some(Self {
            username: username.to_owned(),
            password: password.to_owned(),
        }))
    }
}
impl fmt::Debug for Basic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Basic([redacted])")
    }
}
impl<S: Send + Sync> FromRequestParts<S> for Basic {
    type Rejection = AuthError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, AuthError> {
        Self::read(parts)?.ok_or_else(AuthError::basic_unauthorized)
    }
}
impl<S: Send + Sync> OptionalFromRequestParts<S> for Basic {
    type Rejection = AuthError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Option<Self>, AuthError> {
        Self::read(parts)
    }
}
impl ApiInput for Basic {
    fn describe_input(_: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        op.security("Basic", json!({"type":"http","scheme":"basic"}), schemas);
        op.json_error::<AuthDetail>(401, "Not authenticated", schemas);
    }
}

/// Advertised OAuth 2.0 flows of the external authorization server. FastRust
/// acts as the resource server; it does not issue or refresh tokens.
#[derive(Clone, Copy, Debug)]
pub enum OAuthFlow {
    AuthorizationCode {
        authorization_url: &'static str,
        token_url: &'static str,
    },
    ClientCredentials {
        token_url: &'static str,
    },
    /// For compatibility with existing identity providers.
    Password {
        token_url: &'static str,
    },
    /// For compatibility with existing identity providers.
    Implicit {
        authorization_url: &'static str,
    },
}

/// Supply the authorization server's settings and verify signatures or introspect
/// tokens, including their issuer, audience, expiry and all required scopes.
pub trait VerifyOAuth2: Send + Sync + 'static {
    type Identity: Send;
    const SCHEME: &'static str;
    const FLOWS: &'static [OAuthFlow] = &[];
    /// Describe this issuer as an OpenID Connect provider. Discovery and token
    /// verification stay in the application's SDK or verifier.
    const OPENID_CONNECT_URL: Option<&'static str> = None;
    const SCOPES: &'static [(&'static str, &'static str)];
    fn verify(
        &self,
        token: &str,
        required_scopes: &[&str],
    ) -> impl Future<Output = Result<Self::Identity, AuthError>> + Send;
}

/// Scopes required by a particular endpoint.
pub trait RequiredScopes {
    const SCOPES: &'static [&'static str];
}

pub struct NoScopes;
impl RequiredScopes for NoScopes {
    const SCOPES: &'static [&'static str] = &[];
}

/// A verified identity. The same list of scopes goes into OpenAPI and to the
/// runtime verifier. Register the verifier as `Extension(Arc::new(verifier))`.
pub struct OAuth2<V: VerifyOAuth2, R: RequiredScopes = NoScopes> {
    pub identity: V::Identity,
    marker: PhantomData<fn() -> R>,
}
impl<V: VerifyOAuth2, R: RequiredScopes> Clone for OAuth2<V, R>
where
    V::Identity: Clone,
{
    fn clone(&self) -> Self {
        Self {
            identity: self.identity.clone(),
            marker: PhantomData,
        }
    }
}

impl<S: Send + Sync, V: VerifyOAuth2, R: RequiredScopes> FromRequestParts<S> for OAuth2<V, R> {
    type Rejection = AuthError;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, AuthError> {
        let bearer = <Bearer as FromRequestParts<S>>::from_request_parts(parts, state).await?;
        let verifier = parts
            .extensions
            .get::<Arc<V>>()
            .ok_or_else(AuthError::not_configured)?;
        let identity = verifier.verify(bearer.token(), R::SCOPES).await?;
        Ok(Self {
            identity,
            marker: PhantomData,
        })
    }
}
impl<S: Send + Sync, V: VerifyOAuth2, R: RequiredScopes> OptionalFromRequestParts<S>
    for OAuth2<V, R>
{
    type Rejection = AuthError;
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Option<Self>, AuthError> {
        if !parts.headers.contains_key(header::AUTHORIZATION) {
            return Ok(None);
        }
        <Self as FromRequestParts<S>>::from_request_parts(parts, state)
            .await
            .map(Some)
    }
}
impl<V: VerifyOAuth2, R: RequiredScopes> ApiInput for OAuth2<V, R> {
    fn describe_input(_: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        let scopes = V::SCOPES
            .iter()
            .map(|(k, v)| (k.to_string(), json!(v)))
            .collect::<serde_json::Map<_, _>>();
        assert!(
            R::SCOPES.iter().all(|s| scopes.contains_key(*s)),
            "unknown OAuth scope in '{}'",
            V::SCHEME
        );
        if let Some(url) = V::OPENID_CONNECT_URL {
            assert!(
                V::FLOWS.is_empty(),
                "choose OAuth flows or OpenID Connect discovery, not both"
            );
            op.security_scopes(
                V::SCHEME,
                json!({"type":"openIdConnect","openIdConnectUrl":url}),
                R::SCOPES,
                schemas,
            );
            AuthError::describe_output(op, schemas);
            return;
        }
        let mut flows = serde_json::Map::new();
        for flow in V::FLOWS {
            let (name, mut flow) = match flow {
                OAuthFlow::AuthorizationCode {
                    authorization_url,
                    token_url,
                } => (
                    "authorizationCode",
                    json!({"authorizationUrl":authorization_url, "tokenUrl":token_url}),
                ),
                OAuthFlow::ClientCredentials { token_url } => {
                    ("clientCredentials", json!({"tokenUrl":token_url}))
                }
                OAuthFlow::Password { token_url } => ("password", json!({"tokenUrl":token_url})),
                OAuthFlow::Implicit { authorization_url } => {
                    ("implicit", json!({"authorizationUrl":authorization_url}))
                }
            };
            flow["scopes"] = json!(scopes);
            assert!(
                flows.insert(name.into(), flow).is_none(),
                "duplicate {name} flow in '{}'",
                V::SCHEME
            );
        }
        assert!(!flows.is_empty(), "no OAuth flows for '{}'", V::SCHEME);
        op.security_scopes(
            V::SCHEME,
            json!({"type":"oauth2","flows":flows}),
            R::SCOPES,
            schemas,
        );
        AuthError::describe_output(op, schemas);
    }
}

/// Fields of an OAuth2 password grant. This parses a legacy token endpoint's
/// form; it does not authenticate a user, issue tokens, or select a grant flow.
/// Use [`OAuth2PasswordRequestForm`] or [`OAuth2PasswordRequestFormStrict`].
pub struct PasswordGrant<const STRICT: bool> {
    pub grant_type: Option<String>,
    pub username: String,
    pub password: String,
    pub scopes: Vec<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

/// Accepts an omitted grant_type; if provided, it must be "password".
pub type OAuth2PasswordRequestForm = PasswordGrant<false>;
/// Requires grant_type=password.
pub type OAuth2PasswordRequestFormStrict = PasswordGrant<true>;

impl<const STRICT: bool> fmt::Debug for PasswordGrant<STRICT> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PasswordGrant([redacted])")
    }
}

#[derive(serde::Deserialize)]
struct PasswordFields {
    grant_type: Option<String>,
    username: Option<String>,
    password: Option<String>,
    scope: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
}

impl<S: Send + Sync, const STRICT: bool> axum::extract::FromRequest<S> for PasswordGrant<STRICT> {
    type Rejection = crate::RequestError;
    async fn from_request(req: axum::extract::Request, state: &S) -> Result<Self, Self::Rejection> {
        use crate::{Form, Issue, RequestError};
        let Form(fields) = Form::<PasswordFields>::from_request(req, state).await?;
        let present = |v: Option<String>| v.filter(|s| !s.is_empty());
        let grant_type = present(fields.grant_type);
        let username = present(fields.username);
        let password = present(fields.password);
        let mut detail = Vec::new();
        for (name, missing) in [
            ("grant_type", STRICT && grant_type.is_none()),
            ("username", username.is_none()),
            ("password", password.is_none()),
        ] {
            if missing {
                detail.push(Issue {
                    loc: vec!["body".into(), name.into()],
                    kind: "missing".into(),
                    msg: "Field required".into(),
                    ctx: None,
                });
            } else if name == "grant_type" && grant_type.as_deref().is_some_and(|v| v != "password")
            {
                detail.push(Issue {
                    loc: vec!["body".into(), name.into()],
                    kind: "string_pattern_mismatch".into(),
                    msg: "String should match pattern '^password$'".into(),
                    ctx: Some([("pattern".to_owned(), json!("^password$"))].into()),
                });
            }
        }
        if !detail.is_empty() {
            return Err(RequestError::issues(detail));
        }
        Ok(Self {
            grant_type,
            username: username.expect("required username"),
            password: password.expect("required password"),
            scopes: fields
                .scope
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
            client_id: present(fields.client_id),
            client_secret: present(fields.client_secret),
        })
    }
}

impl<const STRICT: bool> ApiInput for PasswordGrant<STRICT> {
    fn describe_input(_: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        let mut required = vec!["username", "password"];
        if STRICT {
            required.insert(0, "grant_type");
        }
        let schema = json!({"type":"object", "required": required, "properties": {
            "grant_type":{"type":"string","pattern":"^password$"},
            "username":{"type":"string"},"password":{"type":"string","format":"password"},
            "scope":{"type":"string","default":""},
            "client_id":{"type":["string","null"]},
            "client_secret":{"type":["string","null"],"format":"password"}
        }});
        op.body(true, "application/x-www-form-urlencoded", schema);
        op.validation_error();
        op.json_error::<crate::RequestError>(413, "Request body too large", schemas);
        op.json_error::<crate::RequestError>(415, "Unsupported media type", schemas);
    }
}
