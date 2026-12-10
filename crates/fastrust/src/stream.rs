//! Stream a sequence of typed records without collecting them into a JSON array.
use std::{io, marker::PhantomData};

use axum::{
    body::{Body, Bytes},
    http::header,
    response::{IntoResponse, Response},
};
use futures_util::{Stream, StreamExt};
use schemars::JsonSchema;
use serde::Serialize;
use validator::Validate;

use crate::{ApiOutput, OperationDoc, Schemas};

/// One JSON value per line, with media type `application/jsonl`. Each poll of the
/// response body asks the source for the next item; dropping the body drops the
/// source. An error after headers are sent terminates the body, as HTTP cannot
/// change the status of a stream already in progress.
pub struct JsonLines<T> {
    body: Body,
    marker: PhantomData<fn() -> T>,
}

fn line<T: Serialize>(value: T) -> Result<Bytes, io::Error> {
    let mut data = serde_json::to_vec(&value)
        .map_err(|_| io::Error::other("could not serialize JSON Lines item"))?;
    data.push(b'\n');
    Ok(data.into())
}

// Fusing on the first error releases cursors immediately and prevents a later
// poll from yielding records after a failed line.
fn record_body(records: impl Stream<Item = Result<Bytes, io::Error>> + Send + 'static) -> Body {
    Body::from_stream(futures_util::stream::try_unfold(
        Box::pin(records),
        |mut records| async move {
            let next = records.next().await.transpose()?;
            Ok::<_, io::Error>(next.map(|record| (record, records)))
        },
    ))
}

impl<T: Serialize + 'static> JsonLines<T> {
    /// Serialize one item at a time. Newlines inside strings remain JSON escapes.
    pub fn new(stream: impl Stream<Item = T> + Send + 'static) -> Self {
        Self {
            body: record_body(stream.map(line)),
            marker: PhantomData,
        }
    }

    /// Stream a fallible source, such as a database cursor. Source errors stop
    /// the body and are not sent to the client as records.
    pub fn try_new<E>(stream: impl Stream<Item = Result<T, E>> + Send + 'static) -> Self {
        let body = record_body(stream.map(|item| {
            item.map_err(|_| io::Error::other("JSON Lines source failed"))
                .and_then(line)
        }));
        Self {
            body,
            marker: PhantomData,
        }
    }
}

impl<T: Serialize + Validate + 'static> JsonLines<T> {
    /// Validate business rules before serializing each item.
    pub fn validated(stream: impl Stream<Item = T> + Send + 'static) -> Self {
        let body = record_body(stream.map(|item| {
            item.validate()
                .map_err(|_| io::Error::other("invalid JSON Lines item"))?;
            line(item)
        }));
        Self {
            body,
            marker: PhantomData,
        }
    }
}

impl<T> IntoResponse for JsonLines<T> {
    fn into_response(self) -> Response {
        ([(header::CONTENT_TYPE, "application/jsonl")], self.body).into_response()
    }
}

impl<T: JsonSchema> ApiOutput for JsonLines<T> {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        // OpenAPI 3.1 has no standard per-item schema for streaming responses.
        // Keep the wire format a string and publish the record schema separately.
        op.success(
            "JSON value per line",
            "application/jsonl",
            serde_json::json!({
                "type": "string", "x-item-schema": schemas.output::<T>()
            }),
        );
    }
}
