# ![FastRust API — The FastAPI experience, in Rust.](docs/media/wordmark.svg)

[![CI](https://github.com/pclemente/fastrust-api/actions/workflows/ci.yml/badge.svg)](https://github.com/pclemente/fastrust-api/actions/workflows/ci.yml) · [crates.io](https://crates.io/crates/fastrust-api) · [Developer guide](https://pclemente.github.io/fastrust-api/guide/) · [Rust API reference](https://pclemente.github.io/fastrust-api/rust/fastrust/) · [Browse the sample API](https://pclemente.github.io/fastrust-api/reference.html) · [Releases](https://github.com/pclemente/fastrust-api/releases)

**FastRust API is a web framework for building typed APIs in Rust.** Write a handler, put the validation rules on the request type and open `/docs` to try it. FastRust builds an OpenAPI 3.1 document from those same types. Run the same routes on a server, in Kubernetes or in a serverless function.

Add [`fastrust-api`](https://crates.io/crates/fastrust-api) to an existing Cargo project with Rust 1.95 or later.

```sh
cargo add fastrust-api@0.4.0 --rename fastrust
```

The examples use `fastrust` as the Rust import name. The package called `fastrust` on crates.io belongs to a different project. [Build your first endpoint](https://pclemente.github.io/fastrust-api/guide/tutorial/first-steps/) or [run the print shop](#try-the-starter).

What I like about FastAPI is how quickly I can try something out. I change the model, save the file and send the request again from `/docs`. I wanted to keep that way of working in Rust. FastRust builds on axum, Serde, Schemars and validator. You can use a SQLx pool or a Tower layer directly.

**New in 0.4** · [Expose a stock lookup over HTTP and MCP](#one-stock-lookup-two-clients), [keep a resource alive while a response streams](docs/scoped-dependencies.md) or [check what changed on the wire](docs/compatibility.md#moving-from-03-to-04).

**Do I need Python or Go?** No. The framework, endpoint macros, CLI, HTTP server, and Lambda entry point are Rust. Python runs the FastAPI comparison, builds the project manual, and drives test tools. The one Go file is an HTTP load generator used to benchmark both servers. Neither language is needed to build or deploy your API. [See the architecture and dependency boundaries](docs/architecture.md).

[Try the starter](#try-the-starter) · [Write your own endpoint](#write-your-own-endpoint) · [Migrate from FastAPI](#migrate-from-fastapi) · [Deploy](#deploy-the-same-routes) · [Performance](#performance)

## Try the starter

With [Rust 1.95 or later](https://rustup.rs/) installed, run:

```sh
git clone --branch v0.4.0 https://github.com/pclemente/fastrust-api
cd fastrust-api
cargo dev
```

Open **[localhost:8000/docs](http://localhost:8000/docs)**, expand `POST /quotes`, and choose **Try it out**. The starter is a print shop. A copy costs 450 euro cents, and a run accepts 1–100 copies. From a second terminal:

```sh
curl -sS localhost:8000/quotes -H 'Content-Type: application/json' -d '{"copies":3}'
# {"total_cents":1350,"currency":"EUR"}
```

Change `copies` to `0` and the server returns **422** before the handler runs:

```json
{"detail":[{"loc":["body","copies"],"msg":"Input should be greater than or equal to 1","type":"greater_than_equal","ctx":{"ge":1}}]}
```

Now change `450` to `500` in [the handler](examples/starter/src/lib.rs) and save. After the rebuild, the same three copies cost 1500 cents. If the change doesn't compile, the watcher leaves the last working server up while you fix it.

| Open | What you get |
| --- | --- |
| [`/docs`](http://localhost:8000/docs) | Swagger UI to inspect inputs and send requests |
| [`/redoc`](http://localhost:8000/redoc) | ReDoc to read operations and schemas |
| [`/openapi.json`](http://localhost:8000/openapi.json) | The contract a client generator or CI job can consume |

Both viewers ship with the server and work without a CDN. Stop the starter with Ctrl+C before running another example on port 8000.

## Write your own endpoint

From a directory **outside** the framework checkout, create an empty binary with `cargo new print-shop`, then `cd print-shop`. Replace the empty `[dependencies]` section in its `Cargo.toml` with:

```toml
[dependencies]
fastrust = { package = "fastrust-api", version = "0.4.0" }
serde = { version = "1", features = ["derive"] }
schemars = "1"
validator = { version = "0.20", features = ["derive"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "net"] }
```

Cargo installs [fastrust-api](https://crates.io/crates/fastrust-api) under the import name `fastrust`. Put this complete program in `src/main.rs`.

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

Run `cargo run` and repeat the curl request above. `ValidatedJson` reads the body and checks the field rule. The allowed range appears in OpenAPI, the doc comment becomes the operation summary, and only fields on `Quote` go back to the caller. You can add private fields to an internal model without exposing them through this response.

For hot reload in your own project, stop `cargo run` with Ctrl+C first. Install the [CLI](https://pclemente.github.io/fastrust-api/guide/cli/) once and start the watcher from your application's directory:

```sh
cargo install fastrust-cli --version 0.4.0 --locked
fastrust --version
fastrust dev
```

`cargo dev` is the shortcut in **this repository**. The installed `fastrust dev` finds a single-binary project on its own. Use `fastrust run` to try an optimized build without the watcher. The [five-part tutorial](https://pclemente.github.io/fastrust-api/guide/tutorial/first-steps/) continues through path and query inputs, errors, HTTP tests, and persistence.

## One stock lookup, two clients

How much paper is left in the shop? The website can ask with `GET /stock/paper`.
An assistant can call `get_stock` with `{"item":"paper"}`. Both use the same
[Rust function](examples/inventory/src/lib.rs). You decide which functions a
client can discover as tools.

[Download the standalone Rust project (14 KiB)](https://github.com/pclemente/fastrust-api/releases/download/v0.4.0/fastrust-inventory-0.4.0.zip)
or [watch the 21-second example](https://github.com/pclemente/fastrust-api/releases/download/v0.4.0/fastrust-api-inventory.mp4).
The ZIP includes a lockfile and three tests. Inside the extracted folder,
run `cargo test --locked` and `cargo run --locked` with port 8000 free.

If you already cloned this repository, stop the starter and run the example
from the checkout.

```sh
cargo run --locked -p fastrust-inventory
```

In another terminal, run `curl -fsS http://127.0.0.1:8000/stock/paper`.
You get `{"available":5}`. Point an MCP client at `http://127.0.0.1:8000/mcp`
and call `get_stock` for paper. The same object comes back as structured content.

[Try the tool with curl](docs/mcp.md) and see how to restrict access. The
`mcp` feature is optional. Tools are registered separately from REST routes.
To protect both, apply authentication middleware to the finished axum router.

## Migrate from FastAPI

Start with one endpoint whose clients you know. For `POST /quotes`, try
`{"copies":3}`, `{"copies":0}` and `[3]`. The first returns €13.50. The second
fails on the field. The last fails on the body because the model expects an
object. [Run all three requests](docs/port-one-endpoint.md), then replay a
success and a rejection from your own application.

**[Compare five requests in your browser](https://pclemente.github.io/fastrust-api/compare/).**
Switch from **String "5"** to **Number 5** to see how a pair of quotes
changes the result. You can read both replies without installing either framework.

The [comparison suite](conformance/README.md) sends 56 HTTP cases to FastRust
and FastAPI 0.170.5, checks the two OpenAPI documents and connects an MCP
client to each server. Two cases expect different HTTP status codes. One
sends a numeric string in a JSON integer field. The other sends JSON as
`text/plain`. Even when both servers return 422, the JSON can differ. For
[101 copies](https://pclemente.github.io/fastrust-api/compare/limit.html),
both identify the same field, but only FastAPI includes its value in the error.

If you try a port, [tell me how that endpoint went](https://github.com/pclemente/fastrust-api/issues/new?template=endpoint-port.yml). A route that worked unchanged is useful to hear about, too. The method, an example request and what your client received are enough.

| What you use in FastAPI | What you write in Rust |
| --- | --- |
| Pydantic `BaseModel` and `Field(ge=1, le=100)` | A Serde struct with `JsonSchema` and `Validate`; the same range goes on its field. [Model validation](docs/validation.md) |
| `APIRouter` and `Depends` | Group routes with `ApiRouter`. Use `Extension<T>` for an application service and `Depends<T>` to reuse an extracted value within one request. [Dependencies and overrides](docs/scoped-dependencies.md) |
| A context-managed dependency | Use `RequestScoped<T>` to hold a resource through the response. Limit simultaneous checkouts with `max_concurrency`. [Resource lifetimes](docs/scoped-dependencies.md) |
| `response_model` and `HTTPException` | Return a public output struct or a typed `HttpError`. Declare alternate status codes on the route so clients can discover them. [HTTP responses](docs/http-responses.md) |
| `TestClient` | Send an HTTP request to the router with Tower's `oneshot` and assert on the status and JSON. [A complete test](examples/guide/tests/tutorial.rs) |

For example, Pydantic's ordinary integer field can accept `{"copies":"3"}`. The Rust handler above rejects it because the JSON value is a string. If existing clients rely on that spelling, the optional [boolean and integer adapters](docs/validation.md#port-a-field-that-accepted-flexible-booleans-or-integers) let you opt in **per field**. The [compatibility guide](docs/compatibility.md) and [index of 109 FastAPI topics](docs/feature-index.md) distinguish framework features, integrations, and behavior that needs an explicit port.

## Go beyond a single handler

**A database.** The [posts service](examples/posts/src/lib.rs) revisits my [PyCon FastAPI example](https://github.com/pclemente/pycon-fastapi-example). It opens a SQLx pool at startup, passes it to handlers, and increments a post's likes with one SQL statement. It uses SQLite so you can try it without starting a database server; the original uses MongoDB. From the framework checkout, start it with `cargo run -p fastrust-posts`, then use a second terminal:

```sh
curl -i localhost:8000/v1/posts -H 'Content-Type: application/json' \
  -d '{"title":"Opening night","author":"Ada"}'
curl -sS 'localhost:8000/v1/posts?limit=1'
```

The create call returns 201. The [database tutorial](docs/tutorial/database.md) explains the pool and the [HTTP tests](examples/posts/tests/api.rs) exercise the actual database.

| If your service needs… | Working example or guide |
| --- | --- |
| Authentication and authorization | [Verify a signed JWT](docs/jwt.md) and distinguish a missing identity (401) from a missing scope (403). [Other security schemes](docs/security.md) cover Basic, bearer and API keys. |
| Forms, file uploads, SSE or WebSockets | [Run the transport playground](examples/transports/README.md). The upload example reads chunks as they arrive; the WebSocket example includes a real handshake test. |
| PATCH requests | [Partial updates](docs/validation.md#partial-updates) distinguish a missing field, an explicit null, and a replacement value. |
| Middleware, startup and shutdown | [Use the underlying axum router](docs/advanced.md) to add Tower layers, initialize state and drain requests before closing a pool. |
| Short background work or outbound events | [Share an ordered task queue](docs/scoped-dependencies.md) between dependencies and handlers, or describe a webhook. Use a durable queue for work that must survive a restart. |
| Tracing or GraphQL | [Mount a GraphQL service and export HTTP spans](docs/observability.md). Neither integration adds dependencies to the default build. |

## Deploy the same routes

Pin one release tag across environments. The handlers, validation rules, and OpenAPI contract stay the same; the host determines how requests reach the router.

| Environment | How the request reaches your code |
| --- | --- |
| Server or VM | Run the [HTTP server](examples/starter/src/main.rs) as a native process. It listens on a TCP socket and drains requests on shutdown. |
| Container | The [Docker image](Dockerfile) runs that same HTTP server as a non-root user. Run it on its own or use the [Kubernetes manifest](deploy/kubernetes/app.yaml) for replicas, health probes, and rolling updates. |
| Serverless function | An adapter passes the platform's events to the router. The included [AWS Lambda entry point](examples/starter/src/bin/bootstrap.rs) handles API Gateway HTTP API v2 events. |

The [deployment guide](docs/deployment.md) walks through each setup. To try the starter without compiling it, [download a Linux binary or AWS Lambda ZIP](docs/release-artifacts.md) for x86-64 or ARM64.

Only `docs-ui` is enabled by default in the framework crate. Set `default-features = false` to leave the two viewers out of the binary while keeping `/openapi.json`. MCP, multipart, WebSockets, JSON Lines, additional model types and field coercion are separate [Cargo features](crates/fastrust/Cargo.toml).

## Performance

On an M1 Pro, building an app with 600 routes and OpenAPI took a median
**6.85 ms** in 0.4.0, down from 19.26 ms in 0.3.0. With OpenAPI disabled,
the median went from 0.85 to 0.93 ms.

In a separate local comparison the validated quote endpoint served a median
**22,227 requests/s** in FastRust API 0.4.0 and **6,680** in FastAPI 0.170.1.
That’s five trials with one worker each and no database. [See the setup,
the full range and the commands to repeat both measurements](docs/performance.md).
[Raw HTTP results](benchmarks/sample-0.4.0-m1-pro.json).

## Review an API change

If you’re working with an AI coding agent, give it a method, a path, a sample request and an expected response. Ask for the HTTP test and the OpenAPI diff in the same change. The [Rust working agreements](AGENTS.md) explain how to keep a change small and test it. For a change to the starter, run these from the framework checkout:

```sh
cargo build --locked -p fastrust-starter --features lambda --bin bootstrap
python3 scripts/smoke-lambda.py
cargo contract > docs/openapi.json
git diff -- docs/openapi.json
```

The smoke check sends a quote to the compiled bootstrap through a local Lambda Runtime API. A renamed field or newly required input is visible in the schema diff. The [comparison suite](conformance/README.md) also sends the same requests to real FastAPI and FastRust servers. See [what is tested](docs/verification.md) for the browser, generated client, database and deployment checks, and [Contributing](CONTRIBUTING.md) for the full contributor workflow and release policy.

## Credit and license

[Sebastián Ramírez (@tiangolo)](https://github.com/tiangolo) created [FastAPI](https://fastapi.tiangolo.com/). Its approach to typed validation, automatic documentation and the edit–reload loop inspired FastRust API. This is an independent project.

FastRust API is [MIT licensed](LICENSE). The bundled documentation viewers retain their [upstream licenses and notices](crates/fastrust/assets/licenses).
