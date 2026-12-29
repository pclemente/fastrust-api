---
description: Run an MCP tool and an HTTP endpoint on one Rust server. See how discovery, typed arguments, response schemas and access control work with FastRust API.
---

# Serve a stock lookup over HTTP and MCP

A customer wants to know how much paper is left. Your shop already answers
`GET /stock/paper`. Now an assistant needs the same answer. Give it a
`get_stock` tool that calls the same Rust function. The assistant needs no
access to the operations that place or cancel orders.

## Try it locally

[Watch the 21-second walkthrough](https://github.com/pclemente/fastrust-api/releases/download/v0.4.0/fastrust-api-inventory.mp4) or start the shop yourself.

[Download the Rust project (14 KiB)](https://github.com/pclemente/fastrust-api/releases/download/v0.4.0/fastrust-inventory-0.4.0.zip)
and unzip it. With Rust 1.95 or later and port 8000 free, run the following
commands from the directory containing the extracted folder.

```sh
cd fastrust-inventory
cargo test --locked
cargo run --locked
```

The three tests check what each client can discover, validate the arguments
and compare the two stock counts. The first build downloads crates from
the registry.

If you already cloned the [repository](https://github.com/pclemente/fastrust-api),
run `cargo run --locked -p fastrust-inventory` at its root instead. Both
versions use the [same application code](../examples/inventory/src).

Open [Swagger UI](http://127.0.0.1:8000/docs) or run this in another terminal.

```sh
curl -fsS http://127.0.0.1:8000/stock/paper
```

The HTTP response is **200** with `{"available":5}`. Connect an MCP client
using **Streamable HTTP** at `http://127.0.0.1:8000/mcp`. List the tools,
choose `get_stock` and pass `{"item":"paper"}`. Its `structuredContent`
contains the same JSON object.

You can also inspect a single JSON-RPC call with curl. A normal MCP client
handles version negotiation and discovery for you.

```sh
curl -fsS http://127.0.0.1:8000/mcp \
  -H 'Content-Type: application/json' \
  -H 'Accept: application/json, text/event-stream' \
  -H 'MCP-Protocol-Version: 2025-11-25' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_stock","arguments":{"item":"paper"}}}'
```

Try `"arguments":{}`. The tool reports `isError: true` because `item` is
required. Tool errors go through MCP. A client looking only at the HTTP status
would miss this error. Opening `/mcp` in a browser sends a GET and returns 405.

## Register the tool

For an existing FastRust API project on 0.4, enable the `mcp` Cargo feature.
Keep Serde with `derive`, Schemars and Tokio as direct dependencies, as in
[first steps](tutorial/first-steps.md). FastRust re-exports the Rust MCP SDK
as `rmcp`. Using that import keeps the macro and transport versions aligned.

```sh
cargo add fastrust-api@0.4.0 --rename fastrust --features mcp
```

Here is the complete [inventory library](../examples/inventory/src/lib.rs).
The HTTP and MCP wrappers extract their own input types. The shared
`lookup` function knows nothing about either protocol.

<!-- source: examples/inventory/src/lib.rs -->
```rust
//! One stock lookup, exposed independently over HTTP and MCP.
use fastrust::{Mcp, prelude::*, rmcp};
use rmcp::{handler::server::wrapper::Parameters, tool, tool_router};

#[derive(Serialize, JsonSchema)]
struct Stock {
    available: u32,
}

fn lookup(item: &str) -> Stock {
    Stock {
        available: if item == "paper" { 5 } else { 0 },
    }
}

#[get("/stock/{item}", operation_id = "stock")]
pub async fn stock(Path(item): Path<String>) -> Json<Stock> {
    Json(lookup(&item))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Lookup {
    item: String,
}

pub struct Inventory;

#[tool_router]
impl Inventory {
    /// Check the number of units available at the print shop.
    #[tool]
    async fn get_stock(&self, Parameters(input): Parameters<Lookup>) -> rmcp::Json<Stock> {
        rmcp::Json(lookup(&input.item))
    }
}

pub fn tools() -> Mcp<Inventory> {
    Mcp::new(Inventory, Inventory::tool_router())
}
```

The tool's description comes from its doc comment. Its input schema requires
`item`, and `deny_unknown_fields` rejects unexpected arguments. Returning
`rmcp::Json<Stock>` gives the client a structured result. In a real shop,
put a shared pool on `Inventory` and pass it to the lookup.

In [main.rs](../examples/inventory/src/main.rs), add the route and tool
independently.

<!-- source: examples/inventory/src/main.rs -->
```rust
use fastrust::{FastRust, axum};
use fastrust_inventory::{stock, tools};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = FastRust::new("Print shop", "1")
        .route(stock())
        .mcp(tools())
        .into_router();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8000").await?;
    println!("HTTP docs at http://127.0.0.1:8000/docs");
    println!("MCP tools at http://127.0.0.1:8000/mcp");
    axum::serve(listener, app).await
}
```

Take out `.mcp(tools())` and the HTTP route still works. Take out
`.route(stock())` and the MCP client can still call the tool. Swagger and
OpenAPI describe the HTTP operation. The MCP client discovers the tool
through `tools/list`.

## Before you expose it to other clients

Keep the loopback binding for local development. The default host list is
local and requests carrying a browser `Origin` are rejected by default.
Behind a proxy, configure the host the service actually receives. If you
intend to accept a browser origin, include its port in the allowlist.

```rust
let endpoint = tools()
    .path("/assistant")
    .allowed_hosts(["api.example.com"])
    .allowed_origins(["https://console.example.com:443"]);
```

**Authenticate the caller separately.** Non-browser clients can omit
`Origin`. HTTP route dependencies apply only to HTTP operations. To enforce
a shared policy, apply authentication middleware to the axum router returned
by `into_router()`. Check permissions for the requested action inside the
tool or the shared service as well. See the [authorization test](../crates/fastrust/tests/mcp.rs)
and [authentication guide](security.md).

This adapter supports stateless tool calls. For sessions, prompts or
resources, mount an SDK service configured for those capabilities. The
[comparison suite](../conformance/README.md) runs the same client against
FastAPI and FastRust API and checks discovery, typed arguments, a stock
result and a missing argument.
