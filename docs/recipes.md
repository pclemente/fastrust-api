# Small patterns for an API service

## A bounded page size

Make pagination part of the query model. Defaults and limits then apply to normal HTTP requests, and clients can see the constraints in OpenAPI.

```rust
use fastrust::prelude::*;

fn page_size() -> u32 { 25 }

#[derive(Deserialize, JsonSchema, Validate)]
struct Page {
    #[serde(default)]
    offset: u32,
    #[serde(default = "page_size")]
    #[validate(range(min = 1, max = 100))]
    limit: u32,
}

#[get("/page")]
async fn page(ValidatedQuery(page): ValidatedQuery<Page>) -> Json<(u32, u32)> {
    Json((page.offset, page.limit))
}
```

Bind both numbers when building a database query. For a large table, an indexed cursor is often a better API than a large offset; the same extractor can read and validate your cursor model.

## Settings and dependencies

Parse environment settings once at startup. For example, `std::env::var("LISTEN_ADDR")?.parse::<std::net::SocketAddr>()?` validates a listen address before binding a socket. Put the resulting settings and database pool into a small application state struct. Add `Extension(Arc::new(state))` to the router and accept `Extension<Arc<AppState>>` in handlers. An application that needs nested configuration or secrets can choose a configuration library independently of the framework.

For values computed from a request, use `fastrust::extra::Depends<T>`, where `T` implements axum's `FromRequestParts`, plus `Clone + Send + Sync + 'static`. The first successful resolution is cached on that request. A dependency can resolve another dependency by calling `Depends::<Other>::from_request_parts(parts, state).await?`. Use a cheap value or an `Arc` for anything expensive to clone. When the endpoint uses a macro, implement `ApiInput` for your own extractor to describe the parameters or security it requires.

Tests can replace a dependency without changing handlers or a global registry:

```rust
use fastrust::{axum::Extension, extra::DependencyOverride};

// Given a completed axum router and a domain extractor named Tenant:
let test_app = app.clone().layer(Extension(DependencyOverride(Tenant("test-1".into()))));
```

Every `Depends<Tenant>` lookup on `test_app` now returns the supplied value, including lookups inside another dependency. The original router continues to resolve the real extractor. An override applies to `Depends<T>`; it doesn't intercept a handler that asks axum for a bare `T`. See the [nested override test](../crates/fastrust/tests/dependency_override.rs) for a complete example. For identity checks in a regular request, see [Authentication](security.md).

## JSON Lines over HTTP

Enable the `json-lines` feature. The handler's return type describes the model for each record; the response can start before the last record is ready.

```rust
use fastrust::prelude::*;
use futures_util::stream;

#[derive(Serialize, JsonSchema)]
struct Counter { value: u32 }

#[get("/counters")]
async fn counters() -> JsonLines<Counter> {
    JsonLines::new(stream::iter((1..=3).map(|value| Counter { value })))
}
```

The response has `Content-Type: application/jsonl`, and its body is:

```jsonl
{"value":1}
{"value":2}
{"value":3}
```

Use `JsonLines::try_new` for a fallible source such as a database cursor, or `JsonLines::validated` to apply the item's validator rules. A client disconnect drops the source. If a record fails after response headers have been sent, the stream stops; HTTP cannot replace the status already sent to the client. OpenAPI 3.1 represents the response as a string with an `x-item-schema` extension that identifies the schema for each line.
