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
