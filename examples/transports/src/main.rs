use axum::{
    Router,
    extract::{
        DefaultBodyLimit, Multipart,
        multipart::MultipartError,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response, Sse, sse::Event},
};
use fastrust::prelude::*;
use futures_util::{Stream, stream};
use std::{convert::Infallible, path::PathBuf, pin::Pin, time::Duration};
use tower_http::{cors::CorsLayer, services::ServeDir};

const LISTEN: &str = "127.0.0.1:3001";
const LOCAL_UI: &str = "http://127.0.0.1:3001";
const DEV_UI: &str = "http://127.0.0.1:5173";
const MAX_BODY: usize = 1024 * 1024;

#[derive(Deserialize, Serialize, JsonSchema, Validate)]
struct Label {
    #[validate(length(min = 1, max = 60))]
    name: String,
}

/// Read a label from a URL-encoded form.
#[post("/labels", tags = ["forms"])]
async fn label(ValidatedForm(label): ValidatedForm<Label>) -> Json<Label> {
    Json(label)
}

#[derive(Serialize, JsonSchema)]
struct UploadReceipt {
    parts: usize,
    bytes: usize,
}

/// Count uploaded fields and their combined contents.
///
/// The 1 MiB request limit includes the multipart boundary and headers.
/// Fields are read a chunk at a time; nothing is written to disk.
#[post("/uploads", tags = ["forms"], response = Json<UploadReceipt>, responses = [(400, String), (413, String)])]
async fn upload(mut form: Multipart) -> Result<Json<UploadReceipt>, MultipartError> {
    let mut receipt = UploadReceipt { parts: 0, bytes: 0 };
    while let Some(mut field) = form.next_field().await? {
        receipt.parts += 1;
        while let Some(chunk) = field.chunk().await? {
            receipt.bytes += chunk.len();
        }
    }
    Ok(Json(receipt))
}

type EventFeed = Pin<Box<dyn Stream<Item = Result<Event, Infallible>> + Send>>;

/// Watch a three-step job finish.
#[get("/progress", tags = ["events"])]
async fn progress() -> Sse<EventFeed> {
    let events = stream::unfold(1, |step| async move {
        if step > 3 {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
        let event = Event::default()
            .event("step")
            .id(step.to_string())
            .data(step.to_string());
        Some((Ok(event), step + 1))
    });
    Sse::new(Box::pin(events))
}

// OpenAPI describes HTTP operations, not a WebSocket conversation. Mount
// this handler on the underlying router, outside the HTTP contract.
async fn echo(headers: HeaderMap, socket: WebSocketUpgrade) -> Response {
    // Browser WebSockets do not use CORS preflight. Check Origin here as well.
    if let Some(origin) = headers.get(header::ORIGIN)
        && origin != LOCAL_UI
        && origin != DEV_UI
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    socket
        .max_frame_size(64 * 1024)
        .max_message_size(64 * 1024)
        .on_upgrade(echo_frames)
}

async fn echo_frames(mut socket: WebSocket) {
    while let Some(Ok(message)) = socket.recv().await {
        let data = match message {
            data @ (Message::Text(_) | Message::Binary(_)) => data,
            Message::Close(_) => break,
            // Axum handles ping/pong control frames.
            _ => continue,
        };
        if socket.send(data).await.is_err() {
            break;
        }
    }
}

fn app() -> Router {
    let assets = std::env::var_os("ASSET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("public"));
    let cors = CorsLayer::new()
        .allow_origin([HeaderValue::from_static(DEV_UI)])
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE]);

    FastRust::new("Transport examples", "0.1.0")
        .route(label())
        .route(upload())
        .route(progress())
        .into_router()
        .route("/echo", axum::routing::get(echo))
        .nest_service("/play", ServeDir::new(assets))
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(cors)
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(LISTEN).await?;
    println!("Open {LOCAL_UI}/play/ for the browser demo.");
    axum::serve(listener, app()).await
}

#[cfg(test)]
mod tests;
