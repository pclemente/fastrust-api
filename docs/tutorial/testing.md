---
description: Exercise a Rust route without opening a port. Test a successful quote, a missing print and an invalid order with Tower, then check the OpenAPI contract.
---

# Test the HTTP contract

Test the route with an HTTP request so the router, extractor, validation and
serializer all run. Tower's `oneshot` does this without binding a port.

<!-- source: examples/guide/tests/tutorial.rs#wire -->
```rust
#[tokio::test]
async fn two_copies_with_rush_delivery_cost_eleven_euros() {
    let request = Request::post("/prints/1/quote?rush=true")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"copies":2}"#))
        .unwrap();
    let response = fastrust_guide::app().oneshot(request).await.unwrap();
    assert_eq!(response.status(), 200);
    let bytes = to_bytes(response.into_body(), 1024).await.unwrap();
    let price: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(price, json!({"print_id": 1, "total_cents": 1100}));
}
```

The test uses `axum::body::{Body, to_bytes}`, `axum::http::Request`,
`serde_json::{json, Value}` and `tower::ServiceExt`. The complete
[test file](../../examples/guide/tests/tutorial.rs) includes the imports,
both rejection paths and assertions on the `404` and `422` schemas.

```sh
cargo test --locked -p fastrust-guide
```

## Review contract changes

In the print shop starter, run `cargo contract > docs/openapi.json` and inspect
the diff. A new optional field may be harmless for your clients. A renamed field,
a new required property, or a different status can break them. Do not hand-edit
the OpenAPI JSON to make a test pass: fix the Rust type or the operation metadata.

Use actual sockets for WebSocket upgrades and disconnect behavior. For
database-backed code, use an isolated database so an HTTP test can check both
the response and what was committed. [Persist a resource](database.md) shows
the next step.
