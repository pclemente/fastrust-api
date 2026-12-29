---
description: Follow a request from a Rust route macro to an axum handler. See which dependencies ship with the server and how to inspect them with Cargo.
---

# How FastRust API is built

An application builds and serves its API with Rust. You need a Rust toolchain
and a linker to build it. Once built, the server runs without Cargo, the
development CLI, Python, or Go.

## Follow one request

Take `POST /quotes` in the [starter](../examples/starter/src/lib.rs):

1. At compile time, the [endpoint macro](../crates/fastrust-macros/src/lib.rs)
   expands `#[post]` into Rust code that registers the handler and describes
   the operation. The macro runs on the build machine.
2. At startup, [the framework](../crates/fastrust/src/app.rs) assembles an
   axum router. With the schema endpoint enabled, it serializes the OpenAPI
   document once. Requests to `/openapi.json` reuse those bytes.
3. For an incoming quote, `ValidatedJson<QuoteRequest>` deserializes the
   body and applies the field rules. Invalid input becomes a 422 response.
   Otherwise the handler calculates the price and returns `Json<Quote>`.

The [HTTP binary](../examples/starter/src/main.rs) serves that router on a TCP
listener. The [Lambda bootstrap](../examples/starter/src/bin/bootstrap.rs)
passes the same router to `lambda_http`. Only the bootstrap needs the Lambda
adapter. A database pool, authentication verifier, or middleware layer belongs
to the application that uses it.

## Where changes belong

The [builder](../crates/fastrust/src/app.rs) collects route definitions.
[Routing](../crates/fastrust/src/app/routing.rs) installs the handler and the
guards it needs. [Document generation](../crates/fastrust/src/app/document.rs)
uses the same route definitions to build the contract. A single
[response policy](../crates/fastrust/src/response.rs) defines which status
codes allow content in both places.

[Request-scoped resources](../crates/fastrust/src/dependency.rs) are kept
alive through the response body. A route that needs neither a resource nor
background work pays for neither middleware layer.

The optional [MCP adapter](../crates/fastrust/src/app/mcp.rs) mounts a
separate service on the same router. The Rust MCP SDK handles the protocol.
The [inventory example](../examples/inventory/src/lib.rs) shares one stock
lookup between a route and a tool. Exposing either one is a separate decision.
The starter, its Lambda entry point and the CLI build without the SDK.

## What the other languages do

GitHub counts source files across the repository, including tests and tools.
That language breakdown is different from the dependencies of an application.
Installing from a Git tag can put those files in Cargo's local checkout, just
as downloading GitHub's source archive does. Cargo does not compile or run
them when it builds your API.

| Task | What runs, and where |
| --- | --- |
| Develop with hot reload | The separate [Rust CLI](../crates/fastrust-cli/README.md) watches the project, calls Cargo, and restarts the compiled server. It isn't linked into the application. |
| Browse an application's API | Rust serves the schema. With `docs-ui` enabled, it also serves Swagger UI and ReDoc assets; their JavaScript runs in the visitor's browser. Building or serving these pages needs neither Node.js nor the manual's Python tools. |
| Compare behavior with FastAPI | The [conformance suite](../conformance/README.md) runs a real Python FastAPI/Pydantic app and a Rust app and sends requests to each. Python also records validation cases as JSON. The Rust tests replay that JSON without starting Python. |
| Compare performance | A [Go HTTP client](../benchmarks/client.go) sends the same workload to the two servers and checks the responses. A [Python runner](../benchmarks/run.py) starts and measures them. Go is needed only to reproduce this benchmark. |
| Publish the manual and verify releases | The [site builder](../scripts/build-site.py) builds the manual with MkDocs and the Rust reference with rustdoc. Separate checks drive a browser, generate a client, or simulate a Lambda invocation. These run on a contributor's machine or in CI. |

## Check the boundary yourself

From the framework checkout:

```sh
cargo build --locked
cargo tree --locked -p fastrust-starter -e normal,build
cargo tree --locked -p fastrust-starter --features lambda -e normal,build
cargo package --locked -p fastrust-api --list
```

The first command builds the framework and its proc macros. Use
`cargo build --workspace --locked` when you also want the CLI and workspace
examples. The two trees let you see exactly what the Lambda feature adds. The
last command lists the framework's source distribution, including Rust tests
and recorded JSON data. It is separate from the compiled binary you deploy.
CI runs [the dependency and package checks](../scripts/check-architecture.sh)
so that a change to a manifest is reviewed against these boundaries.

The [container](../Dockerfile) ships the compiled HTTP starter and license
notices. The [Lambda ZIP](release-artifacts.md) ships the native bootstrap
and notices. Neither contains a language interpreter or the benchmark client.
