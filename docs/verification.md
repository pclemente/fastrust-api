---
description: Run the Rust test suite and compare a live FastRust API with FastAPI. See which HTTP, OpenAPI and MCP behaviours each check covers.
---

# What is tested?

A passing contract test tells you something specific: the two implementations
behaved as expected for those inputs. It doesn't tell you that every Pydantic
model, ASGI extension, or application behaves identically.

| Check | What is actually exercised |
| --- | --- |
| [Side-by-side conformance](../conformance/README.md) | Starts two real HTTP servers and sends the same requests to FastRust API and the pinned Python FastAPI app. Checks each contract independently as well as explicitly expected differences. |
| [MCP tools](../crates/fastrust/tests/mcp.rs) | Exercise tool discovery, input errors, an outer authorization layer, host and origin handling and separate mounts. The [comparison suite](../conformance/run.py) also calls both implementations with a Python MCP client. |
| [Resource lifetimes](../crates/fastrust/tests/dependency_lifetimes.rs) | Hold a per-request resource through the response, exercise cancellation and test that a waiting request gets the next permit. |
| [Validation oracle](../crates/fastrust/tests/input_oracle.rs) | Replays requests captured from [FastAPI and Pydantic](../conformance/oracles/inputs.py), including malformed JSON, nested fields, uploads and token-request forms. Rejected input is deliberately excluded from public error messages. |
| [Scalar coercion](../crates/fastrust/tests/coercion.rs) | Checks 120 recorded JSON body and query cases for opt-in boolean and integer adapters. Two large floating-point values are deliberately rejected to avoid rounding an integer ID. |
| [Core HTTP and schema tests](../crates/fastrust/tests) | Request validation, output filtering, dependencies and overrides, authentication, slash redirects, cancellation, background tasks and schema generation. |
| [Tutorial](../examples/guide) | The Rust snippets are taken from compiled sources. HTTP tests check the quoted prices, rejection locations and documented responses. Rustdoc compiles code blocks from the advanced, HTTP responses and API documentation guides. |
| [Posts](../examples/posts/tests/api.rs) and [transports](../examples/transports/src/tests.rs) | Write and query a real SQLite database; exercise URL-encoded and multipart bodies, SSE, and a live WebSocket handshake and message. |
| [Signed identity](../examples/identity) and [integration recipes](observability.md) | Verify JWTs with an ephemeral key, hit protected routes, bound GraphQL queries and inspect a propagated trace in an exporter. |
| [Documentation build](../scripts/test-manual.py) | Check local links and fragments, search without a CDN, open a search result, read the Rust and HTTP references and navigate on a narrow screen. |
| [Generated client](../scripts/smoke-client.py) | Generate a Python client from the starter schema. Send a valid quote and a rejected one, check the parsed response models, then call a path parameter and a bodyless health endpoint. |
| [Development CLI](../crates/fastrust-cli/tests) | Start real Cargo projects, reload on a good edit, keep the old service on a failed build, and verify signal handling and exit codes. |
| [Deployment](deployment.md) | Build the native bootstrap and invoke it via the Lambda Runtime HTTP protocol. CI builds the container, rolls it into Kubernetes and sends HTTP requests through its Service. An AWS account deployment is a separate check. |

## Run the main checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo test -p fastrust-api --no-default-features --locked
cargo test -p fastrust-api --no-default-features --features mcp --test mcp --locked
cargo contract > /tmp/print-shop.json
diff -u docs/openapi.json /tmp/print-shop.json
```

The optional integration example has a separate lockfile. To run it:

```sh
cargo test --locked --manifest-path examples/interop/Cargo.toml
```

See the [conformance instructions](../conformance/README.md) to bring up the
comparison services. The [feature index](feature-index.md) covers the audited
upstream chapters; the [compatibility guide](compatibility.md) explains where
the two runtimes should be expected to differ.
