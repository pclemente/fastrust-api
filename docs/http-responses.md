---
description: Return JSON errors with headers, set a cookie and serve binary data from a Rust endpoint. Learn what clients see in the OpenAPI document.
---

# Working with HTTP responses

A JSON endpoint should normally return `Json<PublicModel>`. Use the underlying
HTTP types when the caller needs a header, a redirect, a cookie, or a file.

## JSON error details and headers

`HttpError<T>` serializes an error as `{"detail": ...}`. The detail may be a
string or a public struct. A 429 can also carry a `Retry-After` header; that
header is useful even to a caller that doesn't read the body.

```rust
use fastrust::{extra::HttpError, http::{HeaderMap, StatusCode, header}, prelude::*};

#[derive(Serialize, JsonSchema)]
struct Retry { retry_seconds: u8 }

#[get("/limited", responses = [(429, HttpError<Retry>)])]
async fn limited() -> Result<String, (HeaderMap, HttpError<Retry>)> {
    let mut headers = HeaderMap::new();
    headers.insert(header::RETRY_AFTER, "30".parse().unwrap());
    Err(HttpError::with_detail(StatusCode::TOO_MANY_REQUESTS, Retry { retry_seconds: 30 })
        .with_headers(headers))
}
```

The [wire test](../crates/fastrust/tests/binary_and_errors.rs) asserts the 429,
the header, the JSON detail and that the spec contains the typed error body.
For application-wide validation error formatting, use
[the validation response hook](scoped-dependencies.md).

## Set and read a cookie

A response can return `(HeaderMap, Json<T>)`. For a cookie, append a
`SET_COOKIE` header rather than joining cookies with a comma. Use a cookie
builder for dynamic values and attributes. This example sets a fixed
display preference; session cookies also need the policy for your origin,
lifetime and HTTPS deployment.

```rust
use fastrust::{http::{HeaderMap, HeaderValue, header}, prelude::*};

#[post("/preferences/compact")]
async fn compact() -> (HeaderMap, Json<bool>) {
    let mut headers = HeaderMap::new();
    headers.append(header::SET_COOKIE, HeaderValue::from_static(
        "layout=compact; Path=/; SameSite=Lax; HttpOnly; Secure"
    ));
    (headers, Json(true))
}
```

The `Secure` attribute is for HTTPS. On the next suitable request, use
`Cookie<Preferences>` to read the field; a request cookie contains just the
name and value, not the response-only attributes. To delete this cookie,
send the same name, path and domain with `Max-Age=0`.

## Send binary data

For a small blob **inside** JSON, use `Base64Bytes`:

```rust
use fastrust::prelude::*;

#[derive(Deserialize, Serialize, JsonSchema)]
struct Attachment { data: Base64Bytes }

#[post("/attachments")]
async fn attachment(value: Json<Attachment>) -> Json<Attachment> { value }
```

The value `{"data":"+/8"}` is accepted and returns `{"data":"-_8="}`.
The wire schema says `type: string, format: base64url`. Padded or unpadded
input can use the standard or URL-safe alphabet; invalid bytes produce 422.
Base64 expands the payload, so use streamed multipart for large uploads.

For a file on disk, mount `tower_http::services::ServeFile` for a fixed
download, or `ServeDir` for an asset directory. These services handle
streaming, conditional requests and byte ranges. They sit outside automatic
handler schema inference; explicitly document a public download operation
if it is part of an SDK contract.

## Raw request and response

A custom input can use axum's request parts or the incoming body. Place the
body-consuming argument last. An argument marked `#[undocumented]` skips
the `ApiInput` hooks. Add missing contract details with `Route::document`.
Leave `RequestScoped<T>` and `BackgroundTasks` unmarked so FastRust can
[install the middleware they need](scoped-dependencies.md#middleware-for-custom-extractors).

`impl IntoResponse` can return HTML, a redirect, bytes or an HTTP response.
When its type is opaque, document the response explicitly. See the [transport example](../examples/transports/src/main.rs).
