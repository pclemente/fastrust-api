use axum::{Router, http::StatusCode};
use fastrust::prelude::*;
use tower_http::trace::TraceLayer;

#[derive(Deserialize, JsonSchema, Validate)]
struct QuoteRequest {
    /// Number of copies of the print edition.
    #[validate(range(min = 1, max = 100))]
    copies: u32,
}

#[derive(Serialize, JsonSchema)]
struct Quote {
    total_cents: u32,
    currency: &'static str,
}

/// Price a print run.
///
/// Prices are in euro cents. The first hundred copies have a fixed unit price.
#[post("/quotes", tags = ["printing"])]
async fn quote(ValidatedJson(order): ValidatedJson<QuoteRequest>) -> Json<Quote> {
    Json(Quote {
        total_cents: order.copies * 450,
        currency: "EUR",
    })
}

/// Look up a print run by its number.
#[get("/runs/{id}", tags = ["printing"])]
async fn run_number(Path(id): Path<u64>) -> Json<u64> {
    Json(id)
}

/// Report that the process can serve traffic.
#[get("/health", tags = ["operations"], status = 204)]
async fn health() -> StatusCode {
    StatusCode::NO_CONTENT
}

pub fn api() -> FastRust {
    FastRust::new("Print shop", "1.0.0")
        .route(quote())
        .route(run_number())
        .route(health())
}

pub fn app() -> Router {
    api().into_router().layer(TraceLayer::new_for_http())
}

pub fn init_logging() {
    use tracing_subscriber::EnvFilter;
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| "tower_http=debug".into()),
        )
        .with_target(false)
        .init();
}
