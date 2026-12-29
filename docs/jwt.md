---
description: Run a Rust resource server that verifies JWT access tokens and checks the issuer, audience, expiry and scope before serving a report.
---

# Verify JWT access tokens

The [reports service](../examples/identity/src/lib.rs) is a small resource server. Its verifier receives a bearer token and the scopes required by a route. It verifies an Ed25519 signature with a configured public key, then returns a subject the handler can use. The server never receives the private signing key.

## Run it locally

From the repository root, with Rust, a POSIX shell and curl installed, run:

```sh
sh examples/identity/demo.sh
```

The [demo](../examples/identity/demo.sh) generates a fresh key, mints two five-minute access tokens, starts a server on an OS-assigned loopback port, and calls it with curl. It keeps the public key and curl header files in a private temporary directory, leaves the signing key in memory only, and removes the temporary files at exit.

| Request | Credential | Result |
| --- | --- | --- |
| `GET /session` | None | 200, JSON `null` |
| `GET /reports/count` | None | 401 with `WWW-Authenticate: Bearer` |
| `POST /reports` | `reports:read` | 403; no report is created |
| `POST /reports` | `reports:write` | 201, `{"number":1,"created_by":"demo-reader"}` |
| `GET /reports/count` | `reports:read` | 200, JSON `1` |

The count is process-local and resets when the example restarts. The session handler uses an optional identity: an absent token permits anonymous access; an invalid token still receives 401.

## What the verifier checks

The application uses [jsonwebtoken](https://docs.rs/jsonwebtoken/) with a single allowed algorithm, `EdDSA`, selected at startup. The configured key must be a PEM Ed25519 public key. The verification policy does not choose a key, algorithm or issuer based on a token's unverified contents.

The token must have the configured issuer, include this API in its audience, have an unexpired integer `exp`, and contain a nonempty string `sub`. The verifier honors `nbf` when present and uses zero clock leeway. The token must be labeled `at+jwt`, an access-token type; this example does not use identity tokens as API credentials. Its exact, space-delimited scope check distinguishes `reports:read` from `reports:read-all`.

FastRust API's `OAuth2<Provider, ReadReports>` extractor supplies the same scope to the verifier and to the route's OpenAPI security requirement. Authentication failures return 401 without disclosing which check failed. A verified identity without a required scope receives 403. [Integration tests](../examples/identity/tests/requests.rs) cover those paths with fresh signing keys, including expired and not-yet-valid tokens, another issuer, a different audience, signature mismatch, a different algorithm, and an access-token type mismatch.

```sh
cargo test --locked -p fastrust-identity
```

## Connect your own issuer

Given an identity provider that issues this same access-token profile, set the trust configuration before starting the server. The following values are placeholders; use the issuer and API audience published by your provider and a trusted copy of its public key.

```sh
export JWT_PUBLIC_KEY_FILE=/path/to/issuer-ed25519-public.pem
export JWT_ISSUER=https://identity.example.com/tenant
export JWT_AUDIENCE=reports-api
export LISTEN_ADDR=127.0.0.1:3010
cargo run --locked -p fastrust-identity
```

A provider-issued access token goes in the standard `Authorization: Bearer …` header. To avoid putting a token on the curl command line, keep that header in a private file and call:

```sh
curl -H @/path/to/private-bearer.header http://127.0.0.1:3010/reports/count
```

The OpenAPI document points to the issuer's discovery URL for client tools. The resource server itself does not fetch discovery metadata or rotate keys: this example loads one pinned public key at startup. For a managed OIDC provider with rotating keys, integrate its supported SDK or a JWKS verifier with a trusted issuer configuration, bounded key refresh and validation of the provider's documented access-token profile. If your provider uses RS256, a different token type, or an array of scope claims, adapt and test the policy explicitly instead of accepting extra algorithms or token types by default.

The local issuer is a Cargo **example** used for demos. There is no password database, sign-in endpoint, refresh token store, or token minting endpoint in the resource server. An external authorization server handles login and token issuance for a deployed service.
