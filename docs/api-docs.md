---
description: Move or disable Swagger UI and ReDoc, add metadata to an OpenAPI operation and check the generated document in a test.
---

# Customize the docs and OpenAPI

`FastRust::new(title, version)` records the API's public version. Route doc
comments and the types accepted and returned by each handler make up the
contract. The default addresses are:

| Path | Audience |
| --- | --- |
| `/docs` | Someone who wants to send a request from a browser |
| `/redoc` | Someone reading the API reference |
| `/openapi.json` | SDK generators, contract tests and other tools |

## Move or disable a viewer

```rust
use fastrust::{FastRust, serde_json::json};

fn configured() -> FastRust {
    FastRust::new("Print orders", "1.0")
        .description("Prices are returned as integer euro cents.")
        .openapi_url("/meta/schema.json")
        .docs_url("/help/api")
        .redoc_url(None)
        .swagger_ui_parameters(json!({"docExpansion": "none", "displayRequestDuration": true}))
}
```

Pass `.docs(false)` to disable the served docs and schema together, or vary
that option using configuration loaded at startup. You can still call
`.openapi()` offline. To omit the bundled UIs from the compiled server, turn
off the `docs-ui` Cargo feature. For a completely different viewer, mount
your own HTML on the underlying axum router and point it at the JSON URL.
The built-in offline assets have a reproducible [vendor script](../scripts/vendor-docs.py).

## Add metadata without editing generated JSON

Use `Route::document` for one operation. Use `FastRust::transform_openapi`
for document-wide fields such as license, contact or tag descriptions:

```rust
use fastrust::{FastRust, serde_json::json};

fn publication(api: FastRust) -> FastRust {
    api.transform_openapi(|doc| {
        doc["info"]["license"] = json!({"name":"MIT", "identifier":"MIT"});
        doc["tags"] = json!([{"name":"prices", "description":"Print quotes in euros."}]);
    })
}
```

For an example value, use a Schemars example on the model, or set an
operation's `requestBody.content.application/json.examples` in its document
hook. Examples are public data, so use illustrative values without credentials.
Request and response schemas use separate namespaces; a Serde field skipped
during serialization should never appear as a promised output. The
[contract tests](../crates/fastrust/tests/contract.rs) exercise nested
asymmetric input/output schemas and mounting behind a prefix.

To generate an SDK, follow the [client generation example](advanced.md#generate-a-client-from-the-contract).
