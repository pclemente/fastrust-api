# FastRust API

Build HTTP services in Rust from typed handlers. FastRust pairs an axum router
with an OpenAPI 3.1 document. The same models drive Serde parsing, validation
and the documentation served at `/docs` and `/redoc`.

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

let app = FastRust::new("Orders", "1.0").route(total()).into_router();
```

The Cargo package is **fastrust-api** and its Rust library name is **fastrust**.
Turn off default features to omit the embedded documentation viewers; the
OpenAPI endpoint still works. See the
[repository](https://github.com/pclemente/fastrust-api) for a runnable starter,
migration guide, SQLx example and deployment recipes.
