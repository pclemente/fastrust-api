# Beyond a single router

FastRust API owns the endpoint contract, model extractors, documentation routes and TCP lifespan helper. Once you call `into_router()`, you have an axum router. Use that boundary when adding middleware, templates, static assets or another application.

## Start once, share a pool, drain before closing

A SQLx pool is already cheap to clone. Create it before serving, extract a clone with `Extension<SqlitePool>`, and close it after active requests finish. This example uses SQLx 0.8 with the `runtime-tokio` and `sqlite` features; the caller supplies its shutdown signal.

```rust
use fastrust::{extra::HttpError, http::StatusCode, prelude::*};
use sqlx::SqlitePool;
use std::{future::Future, io};
use tokio::net::TcpListener;

#[get("/database-version", responses = [(503, HttpError)])]
async fn version(Extension(pool): Extension<SqlitePool>) -> Result<String, HttpError> {
    sqlx::query_scalar("SELECT sqlite_version()")
        .fetch_one(&pool).await
        .map_err(|_| HttpError::new(StatusCode::SERVICE_UNAVAILABLE, "Database unavailable"))
}

pub async fn serve_database(
    listener: TcpListener,
    url: String,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    FastRust::new("Catalog", "1")
        .route(version())
        .serve_with_lifespan(
            listener,
            async move { SqlitePool::connect(&url).await.map_err(io::Error::other) },
            shutdown,
            |pool| async move { pool.close().await; Ok(()) },
        )
        .await
}
```

In a Kubernetes process, handle SIGTERM as well as Ctrl-C; the [starter](../examples/starter/src/main.rs) does both. A failed startup returns an error before any request is served. The [lifespan tests](../crates/fastrust/tests/lifespan.rs) hold an active connection through shutdown and check the order, including the failed-startup case. For a value computed **per request**, use `Depends<T>` instead of creating another application pool. [Dependency caching and test replacements](recipes.md#settings-and-dependencies) use the same extractor interface.

## Set policy on the HTTP service

Add `tower-http = { version = "0.6", features = ["cors", "compression-gzip", "set-header"] }` to the **application**. The framework itself need not depend on these layers.

```rust
use fastrust::{FastRust, axum::Router, http::{HeaderName, HeaderValue, Method, header}};
use tower_http::{compression::CompressionLayer, cors::CorsLayer, set_header::SetResponseHeaderLayer};

pub fn http_service(api: FastRust) -> Router {
    api.into_router()
        .layer(CompressionLayer::new().gzip(true))
        .layer(SetResponseHeaderLayer::if_not_present(
            HeaderName::from_static("x-content-type-options"),
            HeaderValue::from_static("nosniff"),
        ))
        .layer(CorsLayer::new()
            .allow_origin([HeaderValue::from_static("https://catalog.example")])
            .allow_methods([Method::GET, Method::POST])
            .allow_headers([header::CONTENT_TYPE]))
}
```

Add routes **before** applying the layers. The last layer above receives the request first, so CORS handles preflight before the handlers. Compression negotiates with `Accept-Encoding` and skips unsuitable responses. For static assets, mount `tower_http::services::ServeDir` with `Router::nest_service` and the `fs` feature. The [transport example](../examples/transports/src/main.rs) serves a directory at `/play`, with [HTTP tests](../examples/transports/src/tests.rs) for its HTML, CORS and WebSocket origin checks.

## Work after a response

`AfterResponse` is a FastRust response wrapper. It starts a future when the server consumes the last body frame, or immediately for an empty body. The following handler increments a shared, best-effort counter; register `Extension(Arc::new(AtomicU64::new(0)))` on its router.

```rust
use fastrust::{axum::response::IntoResponse, extra::AfterResponse, prelude::*};
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

#[post("/observations", status = 202, response = String)]
pub async fn observe(Extension(count): Extension<Arc<AtomicU64>>) -> impl IntoResponse {
    AfterResponse("accepted", async move { count.fetch_add(1, Ordering::Relaxed); })
}
```

Consuming a body does not prove delivery to the client. If the body is abandoned early, the task is dropped. The TCP lifespan helper drains HTTP requests; it does not join arbitrary spawned tasks. On Lambda, the environment can freeze as soon as the invocation returns. For work that must happen (sending an invoice, for example), persist it or await a queue acknowledgement **before** returning 202. Use the [Lambda entry point](../examples/starter/src/bin/bootstrap.rs) for HTTP API events; it uses the runtime adapter rather than a listening socket.

## A shared contract, or independent sub-applications

`ApiRouter` is the FastRust tool for **one** OpenAPI document: `api.include_router("/v1", ApiRouter::new().tag("catalog").route(list()))` publishes a grouped handler under `/v1`. To give a sub-application its **own** reference instead, mount its axum service:

```rust
use fastrust::{FastRust, axum::Router};

pub fn mount(catalog: FastRust, billing: FastRust) -> Router {
    Router::new()
        .nest("/catalog", catalog.server("/catalog").into_router())
        .nest("/billing", billing.server("/billing").into_router())
}
```

Now `/catalog/docs` loads `/catalog/openapi.json`. Billing routes are absent from the catalog contract. `server("/catalog")` supplies the public base URL to OpenAPI clients; it **does not** mount or strip paths. With an ingress that already strips `/catalog`, serve the child router directly and keep that server URL. If the ingress preserves the prefix, use `nest` as above. Do not add the same prefix to each handler and to the server URL. The [mount tests](../crates/fastrust/tests/contract.rs) request the HTML, schema and assets under a prefix.

## Render HTML with an ordinary Rust template engine

Axum's `Html<String>` works as a FastRust response. This example uses `minijinja = "2"`. Compile templates at startup and share the environment, as you would a connection pool. The `.html` suffix enables MiniJinja's default HTML escaping.

```rust
use fastrust::{axum::{Router, response::Html}, extra::HttpError, http::StatusCode, prelude::*};
use minijinja::{Environment, context};
use std::sync::Arc;

#[get("/welcome/{name}", responses = [(500, HttpError)])]
async fn welcome(
    Path(name): Path<String>,
    Extension(env): Extension<Arc<Environment<'static>>>,
) -> Result<Html<String>, HttpError> {
    env.get_template("welcome.html")
        .and_then(|page| page.render(context! { name => name }))
        .map(Html)
        .map_err(|_| HttpError::new(StatusCode::INTERNAL_SERVER_ERROR, "Page unavailable"))
}

pub fn pages() -> Result<Router, minijinja::Error> {
    let mut env = Environment::new();
    env.add_template("welcome.html", "<h1>Hello, {{ name }}</h1>")?;
    Ok(FastRust::new("Pages", "1").route(welcome()).into_router()
        .layer(Extension(Arc::new(env))))
}
```

## Document outbound events

Use `Route::document` to modify **one** operation while the shared schema registry is available. Below, `registration` is your `POST /subscriptions` route, whose JSON body contains `callback_url`. The runtime expression tells consumers where your application will send subsequent events. A top-level webhook describes an event independent of any specific request.

```rust
use fastrust::{Route, prelude::*, serde_json::json};

#[derive(Serialize, JsonSchema)]
struct PrintFinished { run_id: u64 }

pub fn notifications(registration: Route) -> FastRust {
    let registration = registration.document(|operation, schemas| {
        operation["callbacks"] = json!({
            "printFinished": { "{$request.body#/callback_url}": { "post": {
                "requestBody": { "required": true, "content": {
                    "application/json": { "schema": schemas.output::<PrintFinished>() }
                }},
                "responses": { "204": { "description": "Event accepted" } }
            }}}
        });
    });
    FastRust::new("Events", "1").route(registration).transform_openapi(|spec| {
        spec["webhooks"] = json!({
            "printerOnline": { "post": {
                "responses": { "204": { "description": "Notification accepted" } }
            }}
        });
    })
}
```

These hooks change the published contract. Your delivery code still owns persistence, authentication of recipients, retries and deduplication. A [contract test](../crates/fastrust/tests/contract.rs) resolves the registered callback payload reference.

## Generate a client from the contract

From the repository root, export the starter schema and generate a Python package with the external `openapi-python-client` tool. Pick an empty directory for the output.

```sh
cargo contract > /tmp/print-shop.json
python3 -m venv /tmp/print-client-tools
. /tmp/print-client-tools/bin/activate
pip install openapi-python-client==0.28.3
openapi-python-client generate --path /tmp/print-shop.json --output-path /tmp/print_client --meta none
```

With the starter running, execute this with `PYTHONPATH=/tmp` in that environment:

```python
from print_client import Client
from print_client.api.printing import quote
from print_client.models import InputQuoteRequest, OutputQuote

with Client(base_url="http://127.0.0.1:8000") as client:
    result = quote.sync(client=client, body=InputQuoteRequest(copies=3))
    assert isinstance(result, OutputQuote)
    assert result.total_cents == 1350
```

Tags and operation IDs affect generated names. Set a stable `operation_id` in the route attribute before distributing an SDK; review the generated diff when the contract changes.
