#![cfg(feature = "json-lines")]

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    body::{Body, to_bytes},
    http::{Request, header},
    response::IntoResponse,
};
use fastrust::{FastRust, JsonLines};
use futures_util::{StreamExt, stream};
use schemars::JsonSchema;
use serde::Serialize;
use tower::ServiceExt;
use validator::Validate;

#[derive(Serialize, JsonSchema, Validate, Debug)]
struct LogEntry {
    #[validate(length(min = 1))]
    message: String,
}
fn entry(message: &str) -> LogEntry {
    LogEntry {
        message: message.to_owned(),
    }
}

#[fastrust::get("/logs")]
async fn logs() -> JsonLines<LogEntry> {
    JsonLines::new(stream::iter([entry("one\ntwo"), entry("three")]))
}

#[tokio::test]
async fn publishes_record_schema_and_streams_escaped_values_one_per_line() {
    let api = FastRust::new("logs", "1").route(logs());
    let doc = api.openapi();
    let media = &doc["paths"]["/logs"]["get"]["responses"]["200"]["content"]["application/jsonl"];
    assert_eq!(
        media["schema"]["x-item-schema"]["$ref"],
        "#/components/schemas/Output.LogEntry"
    );
    let req = Request::get("/logs").body(Body::empty()).unwrap();
    let res = api.into_router().oneshot(req).await.unwrap();
    assert_eq!(res.headers()[header::CONTENT_TYPE], "application/jsonl");
    let bytes = to_bytes(res.into_body(), 1024).await.unwrap();
    assert_eq!(
        bytes,
        "{\"message\":\"one\\ntwo\"}\n{\"message\":\"three\"}\n"
    );
}

#[tokio::test]
async fn client_cancellation_drops_an_unbounded_source_without_reading_ahead() {
    let polls = Arc::new(AtomicUsize::new(0));
    let observed = polls.clone();
    let source = stream::poll_fn(move |_| {
        std::task::Poll::Ready(Some(observed.fetch_add(1, Ordering::Relaxed)))
    });
    let mut body = JsonLines::new(source)
        .into_response()
        .into_body()
        .into_data_stream();
    assert_eq!(polls.load(Ordering::Relaxed), 0);
    assert_eq!(body.next().await.unwrap().unwrap(), "0\n");
    drop(body);
    assert_eq!(polls.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn invalid_records_and_source_errors_stop_the_body_without_private_details() {
    let rows = stream::iter([
        Ok(entry("ok")),
        Err("database-password"),
        Ok(entry("not-sent")),
    ]);
    let mut stream = JsonLines::try_new(rows)
        .into_response()
        .into_body()
        .into_data_stream();
    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        "{\"message\":\"ok\"}\n"
    );
    let err = stream.next().await.unwrap().unwrap_err().to_string();
    assert!(!err.contains("database-password"));
    assert!(stream.next().await.is_none());
    let res = JsonLines::validated(futures_util::stream::iter([entry("")])).into_response();
    assert!(to_bytes(res.into_body(), 64).await.is_err());
}
