---
description: Verify a bearer token, check OAuth scopes and describe authentication in OpenAPI. See which checks belong in the application.
---

# Authentication

Use `Authenticated<V>` when a handler needs a verified identity. Implement `VerifyBearer` for the service that already knows about your sessions or identity provider, then install one shared instance with an axum extension. Here is a complete in-memory session lookup suitable for a test:

```rust
use std::{collections::HashMap, sync::Arc};
use fastrust::prelude::*;

struct Sessions {
    user_by_token: HashMap<String, u64>,
}

impl VerifyBearer for Sessions {
    type Identity = u64;

    async fn verify(&self, token: &str) -> Result<u64, AuthError> {
        self.user_by_token.get(token).copied().ok_or_else(AuthError::unauthorized)
    }
}

#[get("/me")]
async fn me(Authenticated(user_id): Authenticated<Sessions>) -> Json<u64> {
    Json(user_id)
}

fn app(sessions: Sessions) -> fastrust::axum::Router {
    FastRust::new("Sessions", "1")
        .route(me())
        .into_router()
        .layer(Extension(Arc::new(sessions)))
}
```

The client sends `Authorization: Bearer <token>`. A missing or malformed credential receives 401 with a bearer challenge. The handler runs only if the verifier accepts the token. A verifier can return `AuthError::forbidden()` when an authenticated user cannot perform the operation. Missing verifier configuration fails closed with 500. `Option<Authenticated<V>>` allows an anonymous request when the header is absent; an invalid or rejected token still receives 401 or 403.

For a complete service that verifies signed access tokens, try [Verify a JWT](jwt.md).

## OAuth 2.0 scopes

If an external provider issues your tokens, use `OAuth2<Verifier, Scopes>`. Implement `VerifyOAuth2` with its flow endpoints, supported scopes and verification function. In production, the function should verify tokens with your provider's SDK or introspection endpoint, including expiry, audience, issuer and the requested permissions.

```rust
use fastrust::prelude::*;

struct ReadOrders;
impl RequiredScopes for ReadOrders {
    const SCOPES: &'static [&'static str] = &["orders:read"];
}

// `Provider` is your VerifyOAuth2 implementation. Its Identity here is String.
#[get("/orders/owner")]
async fn owner(auth: OAuth2<Provider, ReadOrders>) -> Json<String> {
    Json(auth.identity)
}
```

The extractor passes `["orders:read"]` to `Provider::verify` and publishes the same requirement on this operation in OpenAPI. The verifier must enforce it. Register the verifier with `Extension(Arc::new(provider))`, just as in the session example. Examples of a complete verifier and assertions for 200, 401 and 403 are in the [HTTP integration tests](../crates/fastrust/tests/input.rs).

To describe an OpenID Connect issuer, set `VerifyOAuth2::OPENID_CONNECT_URL` to `Some("https://issuer.example.org/.well-known/openid-configuration")`, set `SCOPES`, and leave `FLOWS` empty. OpenAPI publishes `type: openIdConnect` and the discovery URL. The same verifier must validate the presented token and endpoint scopes; documenting discovery does not fetch keys or trust an ID token as an access token.

Use `OAuthFlow::AuthorizationCode { authorization_url, token_url }` for an authorization-code provider. Client credentials and the legacy implicit/password flows can also be described. FastRust API acts as the resource server; registration, login, refresh, key rotation and token issuance stay with the authorization server.

## Reading credentials directly

| Extractor | What the handler gets | OpenAPI scheme |
| --- | --- | --- |
| `Bearer` | `token()` returns the parsed token. | HTTP bearer |
| `Basic` | `username()` and `password()` return decoded credentials. | HTTP basic |
| `ApiKey<N>` | `key()` returns the configured header, query or cookie value. | API key, with its location and name |

Define a key's name once:

```rust
use fastrust::prelude::*;

struct ServiceKey;
impl ApiKeyName for ServiceKey {
    const NAME: &'static str = "x-service-key"; // Header by default
}
```

These three extractors parse credentials; the handler or a shared dependency must verify them. They redact credentials in their Debug representation. `Option<Bearer>`, `Option<Basic>` and `Option<ApiKey<N>>` accept missing credentials, while malformed or ambiguous credentials still fail. For existing integrations that need a cookie or query key, set `ApiKeyName::LOCATION` to `ApiKeyLocation::Cookie` or `ApiKeyLocation::Query`. Prefer a header in new clients so the key stays out of URLs and access logs.


## Porting an existing password-grant endpoint

For an existing OAuth2 token endpoint that accepts URL-encoded credentials, take `OAuth2PasswordRequestForm` as the last handler argument. It exposes `username`, `password`, `client_id`, `client_secret`, `grant_type` and a `scopes` list obtained by splitting the form's `scope` field on whitespace. The credentials are not verified by the extractor. Perform verification and token issuance in the application or its identity service.

The permissive form accepts a missing grant type; if supplied it must equal `password`. Use `OAuth2PasswordRequestFormStrict` to require it. Both reject missing or empty usernames and passwords, and redact all fields in Debug. These types support an existing password grant; prefer authorization code with PKCE for a new interactive client.

An optional raw security extractor is intentionally stricter than FastAPI's `auto_error=False`: an absent credential can mean anonymous, but an unrecognized scheme, malformed header or duplicate key does not silently become anonymous. FastRust returns a plain `WWW-Authenticate: Basic` for its default Basic challenge, matching FastAPI's default without a realm.
