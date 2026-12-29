# FastRust API

Build HTTP services in Rust from typed handlers. FastRust pairs an axum router
with an OpenAPI 3.1 document. The same models drive Serde parsing, validation
and the documentation served at `/docs` and `/redoc`.

The optional [MCP example](https://pclemente.github.io/fastrust-api/guide/mcp/)
shares a stock lookup between `GET /stock/paper` and a typed `get_stock` tool.
Only applications that enable the `mcp` feature pull in the Rust MCP SDK.

## Try an endpoint

Start with Rust 1.95 or later. Cargo installs the `fastrust-api` package
under the name `fastrust` used in the example.

```sh
cargo new print-shop
cd print-shop
cargo add fastrust-api@0.4 --rename fastrust
cargo add serde@1 --features derive
cargo add validator@0.20 --features derive
cargo add schemars@1
cargo add tokio@1 --features macros,rt-multi-thread,net
```

Replace `src/main.rs` with this program.

```rust
use fastrust::prelude::*;

#[derive(Deserialize, JsonSchema, Validate)]
struct Order {
    #[validate(range(min = 1, max = 100))]
    quantity: u32,
}

/// Calculate an order total in cents.
#[post("/total")]
async fn total(ValidatedJson(order): ValidatedJson<Order>) -> Json<u32> {
    Json(order.quantity * 450)
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = FastRust::new("Orders", "1.0").route(total()).into_router();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8000").await?;
    fastrust::axum::serve(listener, app).await
}
```

Run `cargo run`, then open [the interactive docs](http://localhost:8000/docs)
or send a request in another terminal.

```sh
curl -i localhost:8000/total -H 'Content-Type: application/json' -d '{"quantity":3}'
```

Three copies return 200 with the JSON number `1350`. Zero returns 422 at
`["body","quantity"]`. Open `/openapi.json` to see the same field bounds.

Turn off default features to omit the embedded documentation viewers while
keeping OpenAPI. The [developer guide](https://pclemente.github.io/fastrust-api/guide/)
covers hot reload, SQLx, Lambda and container deployments. Try
[porting one FastAPI route](https://pclemente.github.io/fastrust-api/guide/port-one-endpoint/)
to check whether your existing client keeps working.
