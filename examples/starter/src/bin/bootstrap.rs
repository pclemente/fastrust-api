#[tokio::main]
async fn main() -> Result<(), lambda_http::Error> {
    fastrust_starter::init_logging();
    lambda_http::run(fastrust_starter::app()).await
}
