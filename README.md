<p align="center"><img src="docs/media/wordmark.svg" width="100%" alt="FastRust API — The FastAPI experience, in Rust."></p>

[![CI](https://github.com/pclemente/fastrust-api/actions/workflows/ci.yml/badge.svg)](https://github.com/pclemente/fastrust-api/actions/workflows/ci.yml) · [Developer guide](https://pclemente.github.io/fastrust-api/guide/) · [Rust API reference](https://pclemente.github.io/fastrust-api/rust/fastrust/) · [Sample HTTP API](https://pclemente.github.io/fastrust-api/reference.html) · [Migration guide](docs/migration.md) · [Compatibility](docs/compatibility.md)

Write a typed Rust handler. Get request validation, an OpenAPI 3.1 contract, and
interactive docs from the same types. Run the router as a small HTTP service in
Kubernetes or pass it to the native AWS Lambda runtime.

What I like about FastAPI is the short distance between writing an endpoint
and trying it in a browser. I wanted to keep that when moving an API to Rust.
FastRust API builds on axum, Serde, Schemars and validator. If you already use
Tower middleware or have a SQLx pool, bring them along.

### Try it

With [Rust installed](https://rustup.rs/):

```sh
git clone https://github.com/pclemente/fastrust-api
cd fastrust-api
cargo dev
```

Open **[localhost:8000/docs](http://localhost:8000/docs)** and try
`POST /quotes`. Leave the server running, change the unit price in
[the handler](examples/starter/src/lib.rs), save, and send the request again.
The watcher rebuilds and restarts the server. If a change doesn't compile,
the last good build keeps serving while you fix it.

```sh
curl -s localhost:8000/quotes -H 'Content-Type: application/json' -d '{"copies":3}'
# {"total_cents":1350,"currency":"EUR"}
```

### One endpoint, one contract

```rust
use fastrust::prelude::*;

#[derive(Deserialize, JsonSchema, Validate)]
struct QuoteRequest {
    #[validate(range(min = 1, max = 100))]
    copies: u32,
}

#[derive(Serialize, JsonSchema)]
struct Quote {
    total_cents: u32,
    currency: &'static str,
}

/// Price a print run.
#[post("/quotes", tags = ["printing"])]
async fn quote(ValidatedJson(order): ValidatedJson<QuoteRequest>) -> Json<Quote> {
    Json(Quote { total_cents: order.copies * 450, currency: "EUR" })
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = FastRust::new("Print shop", "1.0.0").route(quote()).into_router();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8000").await?;
    fastrust::axum::serve(listener, app).await
}
```

Send `{"copies":0}` and the handler never runs. The response is `422` and
points to `["body","copies"]`. The same minimum and maximum appear in
[/openapi.json](docs/openapi.json), Swagger UI at `/docs`, and ReDoc at
`/redoc`. Both viewers ship locally; they work without a CDN.

To use the tagged GitHub release in your own crate:

```toml
[dependencies]
fastrust = { package = "fastrust-api", git = "https://github.com/pclemente/fastrust-api", tag = "v0.2.0" }
serde = { version = "1", features = ["derive"] }
schemars = "1"
validator = { version = "0.20", features = ["derive"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

### Pick a starting point

| I want to… | Start here |
| --- | --- |
| Build my first Rust API from an empty project | [First steps](https://pclemente.github.io/fastrust-api/guide/tutorial/first-steps/), from installation to a working request |
| Move an existing FastAPI route | [Python and Rust side by side](docs/migration.md) |
| Connect a database | [Working SQLx posts service](examples/posts), with a pool, parameterized queries, and real SQLite tests |
| Validate a model, including partial updates | [Request and response models](docs/validation.md) |
| Authenticate a request | [Security schemes](docs/security.md) or [verify a signed JWT and require a scope](docs/jwt.md) |
| Stream events, handle uploads or open a WebSocket | [Transport examples and browser playground](examples/transports) |
| Share a dependency or queue work after a response | [App, router and route dependencies](docs/scoped-dependencies.md) |
| Use middleware, generate a client or trace a request | [Advanced guide](docs/advanced.md) and [GraphQL and OpenTelemetry](docs/observability.md) |
| Run on Lambda or roll out to Kubernetes | [Deployment guide](docs/deployment.md) and [Linux release binaries](docs/release-artifacts.md) |
| Evaluate speed on my own machine | [Reproducible HTTP comparison](docs/performance.md) |
| Have an AI agent change an endpoint | [Contributor instructions](AGENTS.md) and the [checked-in OpenAPI contract](docs/openapi.json) |

The types give an AI coding agent the same feedback a maintainer gets: the
compiler checks the handler, an HTTP test checks what a caller sees, and
`cargo contract` shows the schema diff. If an agent changes a required field
or a response status, the pull request has something concrete to review.

The [test guide](https://pclemente.github.io/fastrust-api/guide/verification/) shows how to run the real FastAPI comparison, binary and browser checks yourself.

This is an early independent framework. Read the [compatibility notes](docs/compatibility.md)
before migrating a service that depends on Python coercion, a custom Pydantic
validator, or ASGI middleware.

### Credit

[Sebastián Ramírez (@tiangolo)](https://github.com/tiangolo) created
[FastAPI](https://fastapi.tiangolo.com/). Its approach to type-driven validation,
automatic documentation and a quick edit–reload loop inspired this project.
FastRust API is independently maintained and is not an official FastAPI port.

[MIT license](LICENSE). The bundled documentation viewers retain their
[upstream licenses and notices](crates/fastrust/assets/licenses).
