# FastRust endpoint macros

The `#[get]`, `#[post]` and other HTTP method attributes connect a Rust handler
to an axum route and its OpenAPI operation. Applications should depend on
`fastrust-api` and import the attributes from `fastrust::prelude::*`.

The [first endpoint tutorial](https://pclemente.github.io/fastrust-api/guide/tutorial/first-steps/)
shows a complete handler, the request that calls it, and its interactive docs.
