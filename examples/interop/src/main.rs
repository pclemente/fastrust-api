use opentelemetry_sdk::{Resource, trace::SdkTracerProvider};
use std::{env, error::Error};
use tracing_subscriber::util::SubscriberInitExt;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let provider = SdkTracerProvider::builder()
        .with_resource(Resource::builder().with_service_name("library").build())
        .with_simple_exporter(opentelemetry_stdout::SpanExporter::default())
        .build();
    fastrust_interop::subscriber(&provider).init();
    let listener = tokio::net::TcpListener::bind(
        env::var("LISTEN_ADDR").unwrap_or_else(|_| "127.0.0.1:3010".into()),
    )
    .await?;
    eprintln!("Serving library on http://{}", listener.local_addr()?);
    let result = axum::serve(listener, fastrust_interop::app())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await;
    provider.shutdown()?;
    result?;
    Ok(())
}
