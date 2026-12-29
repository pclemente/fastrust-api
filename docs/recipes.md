---
description: Port a FastAPI streaming generator to Rust. Compare JSON Lines and server-sent events byte by byte and keep large IDs intact in JavaScript.
---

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

## Port a streaming generator

With [FastAPI 0.170.2](https://github.com/fastapi/fastapi/releases/tag/0.170.2),
a generator's return annotation can affect the JSON a client receives. Both
price endpoints in the [Python example](../conformance/reference.py) yield
`Decimal("12.34")` and `Decimal("5.60")`. Compare what arrives on the wire
before choosing the item type in [Rust](../conformance/src/main.rs).

| Request | Python return annotation | Rust response | Second record |
| --- | --- | --- | --- |
| `GET /v1/prices/text` | `collections.abc.Iterator` | `JsonLines<&'static str>` | `"5.60"` |
| `GET /v1/prices/numbers` | `collections.abc.Iterable` | `JsonLines<f64>` | `5.6` |
| `GET /v1/events` | `collections.abc.AsyncIterator` with `EventSourceResponse` | axum `Sse` | `data: 2` followed by a blank line |

The numbers here are fixed examples for serialization. Use integer minor units
or a decimal type for price calculations. A client that needs the trailing
zero should keep the string representation.

The [comparison runner](../conformance/run.py) checks the exact bytes and
delimiters. In FastAPI, look for `itemSchema` on the media type. FastRust
uses `schema.x-item-schema` in OpenAPI 3.1. For server-sent events it describes
`data`, `event`, `id` and `retry`. A raw axum event can carry plain text, so
clients should only parse `data` as JSON when the application promises JSON.

### Keep large IDs intact

`GET /v1/item-ids` takes no body. It returns 200 with `application/jsonl`.
The quotes on the second line matter. A JavaScript client that parsed the
same digits as a number would round the ID down to `9007199254740992`.

```jsonl
"1"
"9007199254740993"
```

[FastAPI 0.170.3](https://github.com/fastapi/fastapi/pull/17065) recognises
an `Annotated` return type around a streaming iterator. In the
[Python handler](../conformance/reference.py), the iterator yields integers
and a Pydantic `PlainSerializer` writes each one as a string.

In [Rust](../conformance/src/main.rs), `ItemId` wraps a `u64`.
Its Serde implementation writes a string and `#[schemars(with = "String")]`
describes that same value to OpenAPI. `JsonLines<ItemId>` uses both.

For the same IDs over SSE, `GET /v1/item-events` returns 200 with
`text/event-stream`. The handler calls `Event::json_data(id)` so the client
receives `data: "9007199254740993"` followed by a blank line. An axum
`Event` can carry arbitrary text. The route uses `.document(...)` to declare
that this particular stream always sends JSON and that decoding `data` gives
the client a string.
