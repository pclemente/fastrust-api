//! A GraphQL endpoint and a typed FastRust endpoint share one HTTP service.
use async_graphql::{EmptyMutation, EmptySubscription, Object, Schema};
use axum::{
    Router,
    extract::{DefaultBodyLimit, MatchedPath, Request, State},
    http::HeaderMap,
    middleware::{Next, from_fn},
    response::Response,
    routing::post,
};
use fastrust::prelude::*;
use opentelemetry::{
    propagation::{Extractor, TextMapPropagator},
    trace::{TraceContextExt, TracerProvider},
};
use opentelemetry_sdk::{propagation::TraceContextPropagator, trace::SdkTracerProvider};
use tracing::{Instrument, Span, field::Empty};
use tracing_opentelemetry::OpenTelemetrySpanExt;
use tracing_subscriber::prelude::*;

/// Request bodies for this small, read-only demo may contain at most 16 KiB.
pub const MAX_GRAPHQL_BYTES: usize = 16 * 1024;
type Catalog = Schema<Query, EmptyMutation, EmptySubscription>;

struct Query;
#[Object]
impl Query {
    async fn book(&self) -> Book {
        Book
    }
}
struct Book;
#[Object]
impl Book {
    async fn title(&self) -> &'static str {
        "The Left Hand of Darkness"
    }
    async fn related(&self) -> Book {
        Book
    }
}

async fn graphql(
    State(schema): State<Catalog>,
    axum::Json(query): axum::Json<async_graphql::Request>,
) -> axum::Json<async_graphql::Response> {
    axum::Json(schema.execute(query).await)
}

#[get("/edition/{id}")]
async fn edition_number(Path(id): Path<u32>) -> Json<u32> {
    Json(id)
}

pub fn app() -> Router {
    let schema = Schema::build(Query, EmptyMutation, EmptySubscription)
        .limit_depth(4)
        .limit_complexity(32)
        .finish();
    let graphql = Router::new()
        .route("/graphql", post(graphql))
        .layer(DefaultBodyLimit::max(MAX_GRAPHQL_BYTES))
        .with_state(schema);
    FastRust::new("Library", "1")
        .route(edition_number())
        .into_router()
        .merge(graphql)
        .layer(from_fn(trace_http))
}

/// Both stdout and a real collector can use the same tracing subscriber.
pub fn subscriber(provider: &SdkTracerProvider) -> impl tracing::Subscriber + Send + Sync {
    let tracer = provider.tracer("fastrust-interop");
    tracing_subscriber::registry().with(tracing_opentelemetry::layer().with_tracer(tracer))
}

struct TraceHeaders<'a>(&'a HeaderMap);
impl Extractor for TraceHeaders<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key)?.to_str().ok()
    }
    fn keys(&self) -> Vec<&str> {
        self.0.keys().map(|k| k.as_str()).collect()
    }
}

async fn trace_http(req: Request, next: Next) -> Response {
    // Record a bounded route template, never query text, secrets or raw paths.
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", |p| p.as_str());
    let method = match req.method().as_str() {
        m @ ("GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS" | "TRACE"
        | "CONNECT") => m,
        _ => "_OTHER",
    };
    let parent = TraceContextPropagator::new().extract(&TraceHeaders(req.headers()));
    let span = tracing::info_span!("http.request", otel.name = %format!("{method} {route}"), otel.kind = "server",
        http.request.method = method, http.route = route, http.response.status_code = Empty, otel.status_code = Empty);
    if parent.span().span_context().is_valid() {
        let _ = span.set_parent(parent);
    }
    async move {
        let res = next.run(req).await;
        Span::current().record(
            "http.response.status_code",
            i64::from(res.status().as_u16()),
        );
        if res.status().is_server_error() {
            Span::current().record("otel.status_code", "ERROR");
        }
        res
    }
    .instrument(span)
    .await
}
