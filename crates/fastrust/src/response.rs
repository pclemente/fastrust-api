//! Response policy shared by generated handlers and the OpenAPI renderer.

use axum::{
    body::{Body, Bytes},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use http_body::{Body as HttpBody, Frame, SizeHint};
use std::{
    pin::Pin,
    task::{Context, Poll, ready},
};

pub(crate) fn allows_body(status: u16) -> bool {
    status >= 200 && !matches!(status, 204 | 205 | 304)
}

pub fn finish_response(mut response: Response, declared: Option<u16>) -> Response {
    // A status tuple can overwrite the error status set by a JSON serializer.
    // Restore the failure before applying any declared success status.
    if response
        .extensions_mut()
        .remove::<crate::input::JsonFailure>()
        .is_some()
    {
        *response.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
    } else if let Some(code) = declared
        && response.status().is_success()
    {
        *response.status_mut() = StatusCode::from_u16(code).expect("validated primary status");
    }

    let status = response.status();
    if !allows_body(status.as_u16()) {
        *response.body_mut() = Body::new(NoContent);
        let headers = response.headers_mut();
        headers.remove(header::CONTENT_TYPE);
        headers.remove(header::TRANSFER_ENCODING);
        if status == StatusCode::RESET_CONTENT {
            // 205 needs explicit framing. Replace *all* caller-supplied lengths.
            headers.insert(header::CONTENT_LENGTH, HeaderValue::from_static("0"));
        } else {
            headers.remove(header::CONTENT_LENGTH);
        }
    }
    response
}

// Body::empty advertises an exact length of zero. axum turns an exact size
// hint into a Content-Length header, which is forbidden on 204 and 1xx.
// An ended body with the default, unspecified size leaves framing to HTTP.
struct NoContent;

impl HttpBody for NoContent {
    type Data = Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        Poll::Ready(None)
    }

    fn is_end_stream(&self) -> bool {
        true
    }
}

// Run the callback once on success. An error or abandoned body drops the
// callback and anything it owns, including any request-scoped resources.
pub(crate) fn on_body_complete(
    response: Response,
    finish: impl FnOnce() + Send + 'static,
) -> Response {
    response.map(|body| {
        if body.is_end_stream() {
            finish();
            body
        } else {
            Body::new(CompletionBody {
                inner: body,
                finish: Some(Box::new(finish)),
            })
        }
    })
}

struct CompletionBody {
    inner: Body,
    finish: Option<Box<dyn FnOnce() + Send>>,
}
impl HttpBody for CompletionBody {
    type Data = Bytes;
    type Error = axum::Error;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        let frame = ready!(Pin::new(&mut self.inner).poll_frame(cx));
        if matches!(frame, Some(Err(_))) {
            self.finish.take();
        } else if (frame.is_none() || self.inner.is_end_stream())
            && let Some(finish) = self.finish.take()
        {
            finish();
        }
        Poll::Ready(frame)
    }
    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }
}

pub async fn run_sync<F, R>(handler: F) -> Response
where
    F: FnOnce() -> R + Send + 'static,
    R: IntoResponse,
{
    match tokio::task::spawn_blocking(move || handler().into_response()).await {
        Ok(response) => response,
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error").into_response(),
    }
}
