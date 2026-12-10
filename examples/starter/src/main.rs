use std::{env, net::SocketAddr};
use tokio::{net::TcpListener, signal};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    fastrust_starter::init_logging();
    let addr: SocketAddr = env::var("LISTEN_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8000".into())
        .parse()?;
    let listener = TcpListener::bind(addr).await?;
    eprintln!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, fastrust_starter::app())
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn shutdown() {
    #[cfg(unix)]
    {
        let mut term =
            signal::unix::signal(signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! { _ = signal::ctrl_c() => (), _ = term.recv() => () }
    }
    #[cfg(not(unix))]
    let _ = signal::ctrl_c().await;
}
