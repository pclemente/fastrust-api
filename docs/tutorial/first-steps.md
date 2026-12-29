---
description: Start with an empty Cargo project, serve your first Rust endpoint and try it in Swagger UI. Change the handler and watch the server reload.
---

# Your first endpoint

You will build `GET /hello/Ada`. It returns HTTP 200 and
`{"message":"Hello, Ada!"}`. No account, database, or cloud service is needed.

## Start from an empty project

Install [Rust with rustup](https://rustup.rs/), then open a new terminal and check `rustc --version` (1.95 or later). If this terminal cannot find `cargo` after a default rustup install on macOS or Linux, run `. "$HOME/.cargo/env"`. A minimal Linux installation also needs a C linker, usually provided by its C build tools.

From a directory where you want to create the project:

```sh
cargo new hello-api
cd hello-api
cargo add fastrust-api@0.4.0 --rename fastrust
cargo add serde --features derive
cargo add schemars@1
cargo add tokio@1 --features macros,rt-multi-thread,net
```

The dependency alias is `fastrust`. The similarly named `fastrust` package on crates.io
is a different project. Keep Serde and Schemars as direct dependencies because their
derive macros generate references to those crates.

## Write the handler

Replace `src/main.rs` with the following complete program:

<!-- source: examples/guide/src/bin/hello.rs -->
```rust
use fastrust::prelude::*;

#[derive(Serialize, JsonSchema)]
struct Greeting {
    message: String,
}

/// Greet a reader by name.
#[get("/hello/{name}")]
async fn hello(Path(name): Path<String>) -> Json<Greeting> {
    Json(Greeting {
        message: format!("Hello, {name}!"),
    })
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = FastRust::new("Hello API", "1.0")
        .route(hello())
        .into_router();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8000").await?;
    fastrust::axum::serve(listener, app).await
}
```

`Path<String>` takes the `name` segment from the URL. Returning `Json<Greeting>`
serializes a response and describes its fields in OpenAPI. The doc comment becomes
the operation summary. Register the handler with `.route(hello())`.

## Make the request

Run `cargo run`, then open another terminal:

```sh
curl -i http://127.0.0.1:8000/hello/Ada
```

Without curl, open [the hello endpoint](http://127.0.0.1:8000/hello/Ada) in your browser. Expect HTTP 200, `content-type: application/json`, and
`{"message":"Hello, Ada!"}`. Visit [localhost:8000/docs](http://localhost:8000/docs),
expand the operation, choose **Try it out**, enter `Ada`, and select **Execute**.
ReDoc is at `/redoc`; the JSON contract is at `/openapi.json`.

## Edit and reload

Stop the server with Ctrl+C to free port 8000. Install the CLI once, then start it from the `hello-api` directory:

```sh
cargo install fastrust-cli --version 0.4.0 --locked
fastrust dev
```

`fastrust dev` automatically detects this project's single binary. Change the greeting, save the file, and repeat the request after the build finishes. A failed compilation leaves the last working server running. Inside the framework checkout, `cargo dev` is a shortcut for the bundled print shop.

To try an optimized build, stop the watcher with Ctrl+C and run:

```sh
fastrust run
```

This uses Cargo's release profile and starts the same server without a watcher. The first release build recompiles dependencies with optimizations, so wait for Cargo's `Running` line before repeating the curl request. If your own workspace has several runnable binaries, [select a package and binary explicitly](../troubleshooting.md#which-application-will-the-cli-start).

See the [CLI reference](https://pclemente.github.io/fastrust-api/guide/cli/) for workspace selection and server arguments.

Continue to [Model a request](request-models.md).
