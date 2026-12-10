use fastrust_identity::{Provider, app};
use std::{env, fs};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let key = fs::read(env::var("JWT_PUBLIC_KEY_FILE")?)?;
    let provider = Provider::new(&key, &env::var("JWT_ISSUER")?, &env::var("JWT_AUDIENCE")?)?;
    let listener =
        TcpListener::bind(env::var("LISTEN_ADDR").unwrap_or_else(|_| "127.0.0.1:3010".into()))
            .await?;
    eprintln!("Reports API: http://{}", listener.local_addr()?);
    fastrust::axum::serve(listener, app(provider)).await?;
    Ok(())
}
