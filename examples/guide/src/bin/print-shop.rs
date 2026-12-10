#[tokio::main]
async fn main() -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8000").await?;
    fastrust::axum::serve(listener, fastrust_guide::app()).await
}
