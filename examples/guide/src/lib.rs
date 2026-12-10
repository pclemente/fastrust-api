//! The same handlers and model definitions that appear in the tutorial.
use fastrust::{axum::Router, extra::HttpError, http::StatusCode, prelude::*};

// guide:start models
#[derive(Deserialize, JsonSchema, Validate)]
#[serde(deny_unknown_fields)]
struct PrintRequest {
    /// Number of copies in this run.
    #[validate(range(min = 1, max = 100))]
    copies: u32,
}

#[derive(Deserialize, JsonSchema)]
struct Delivery {
    #[serde(default)]
    rush: bool,
}

#[derive(Serialize, JsonSchema)]
struct Price {
    print_id: u64,
    total_cents: u32,
}

#[derive(Serialize, JsonSchema)]
struct UnknownPrint {
    print_id: u64,
}
// guide:end models

// guide:start quote
/// Price a print order.
///
/// Rush delivery adds a flat 200 cents per order. All prices are in euros.
#[post("/prints/{id}/quote", tags = ["prices"], responses = [(404, HttpError<UnknownPrint>)])]
async fn quote(
    Path(id): Path<u64>,
    Query(delivery): Query<Delivery>,
    ValidatedJson(order): ValidatedJson<PrintRequest>,
) -> Result<Json<Price>, HttpError<UnknownPrint>> {
    let unit_cents = match id {
        1 => 450,
        2 => 700,
        _ => {
            return Err(HttpError::with_detail(
                StatusCode::NOT_FOUND,
                UnknownPrint { print_id: id },
            ));
        }
    };
    let shipping = if delivery.rush { 200 } else { 0 };
    Ok(Json(Price {
        print_id: id,
        total_cents: order.copies * unit_cents + shipping,
    }))
}
// guide:end quote

pub fn app() -> Router {
    FastRust::new("Print orders", "1.0")
        .route(quote())
        .into_router()
}

// Rustdoc compiles the actual fenced examples published in the manual.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/advanced.md")]
mod advanced_guide {}
#[cfg(doctest)]
#[doc = include_str!("../../../docs/http-responses.md")]
mod response_guide {}
#[cfg(doctest)]
#[doc = include_str!("../../../docs/api-docs.md")]
mod openapi_guide {}
