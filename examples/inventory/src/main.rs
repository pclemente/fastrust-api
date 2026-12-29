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
