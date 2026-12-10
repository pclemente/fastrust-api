#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database =
        std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://posts.sqlite".to_owned());
    let pool = fastrust_posts::connect(&database).await?;
    let addr = std::env::var("LISTEN_ADDR").unwrap_or_else(|_| "127.0.0.1:8000".to_owned());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    eprintln!("Posts API: http://{addr}/docs");
    axum::serve(listener, fastrust_posts::app(pool.clone()))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    pool.close().await;
    Ok(())
}
