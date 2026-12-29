use std::{
    future::{pending, poll_fn},
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
    time::Duration,
};

use axum::{
    body::{Body, Bytes, to_bytes},
    extract::FromRequestParts,
    http::{Request, StatusCode, request::Parts},
    response::Response,
};
use fastrust::{
    extra::{DependencyOverride, Depends, RequestScoped},
    prelude::*,
};
use http_body::{Body as HttpBody, Frame};
use tower::ServiceExt;

fn get(path: &str) -> Request<Body> {
    Request::get(path).body(Body::empty()).unwrap()
}

async fn within<T>(future: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), future)
        .await
        .expect("a released slot should let the request proceed")
}

// Poll once to show a request has really queued, without timing a sleep.
fn assert_queued<T>(future: Pin<&mut impl Future<Output = T>>) {
    assert!(
        future
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
}

type Events = Arc<Mutex<Vec<i8>>>;

// Non-cloneable. Positive entries record acquisition and negative ones cleanup.
struct Lease<const ID: i8>(Events);
impl<const ID: i8> Drop for Lease<ID> {
    fn drop(&mut self) {
        self.0.lock().unwrap().push(-ID);
    }
}
impl<const ID: i8> FromRequestParts<()> for Lease<ID> {
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, _: &()) -> Result<Self, Self::Rejection> {
        let events = parts.extensions.get::<Events>().unwrap().clone();
        events.lock().unwrap().push(ID);
        Ok(Self(events))
    }
}
impl<const ID: i8> ApiInput for Lease<ID> {
    fn describe_input(_: &str, _: &mut OperationDoc, _: &mut Schemas) {}
}

#[derive(Deserialize, JsonSchema)]
struct Tenant {
    #[serde(rename = "x-tenant")]
    id: String,
}

#[get("/reports", dependencies = [RequestScoped<Lease<2>>])]
async fn reports(
    first: RequestScoped<Lease<1>>,
    again: RequestScoped<Lease<1>>,
    tenant: RequestScoped<Header<Tenant>>,
) -> Json<String> {
    assert!(std::ptr::eq(&*first, &*again));
    Json(tenant.0.id.clone())
}

#[tokio::test]
async fn guards_are_reused_and_unwind_in_reverse_order_on_success_and_rejection() {
    let events = Events::default();
    let api = FastRust::new("Reports", "1")
        .dependency::<RequestScoped<Lease<1>>>()
        .route(reports());
    let doc = api.openapi();
    let op = &doc["paths"]["/reports"]["get"];
    assert_eq!(op["parameters"][0]["name"], "x-tenant");
    assert_eq!(op["parameters"][0]["required"], true);
    assert!(op["responses"]["422"].is_object());
    let app = api
        .into_router()
        .layer(Extension(events.clone()))
        .layer(RequestScoped::<Lease<1>>::max_concurrency(1))
        .layer(RequestScoped::<Header<Tenant>>::max_concurrency(1));

    let rejected = app.clone().oneshot(get("/reports")).await.unwrap();
    assert_eq!(rejected.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let bytes = to_bytes(rejected.into_body(), 1024).await.unwrap();
    let error: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        error["detail"][0]["loc"],
        serde_json::json!(["header", "x-tenant"])
    );
    assert_eq!(*events.lock().unwrap(), [1, 2, -2, -1]);

    events.lock().unwrap().clear();
    let mut request = get("/reports");
    request
        .headers_mut()
        .insert("x-tenant", "blue".parse().unwrap());
    let response = within(app.oneshot(request)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(*events.lock().unwrap(), [1, 2]);
    let mut body = response.into_body();
    let frame = poll_fn(|cx| Pin::new(&mut body).poll_frame(cx))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(frame.into_data().unwrap(), r#""blue""#);
    // The final frame releases both leases even while the body object is alive.
    assert_eq!(*events.lock().unwrap(), [1, 2, -2, -1]);
}

#[get("/download", dependencies = [RequestScoped<Lease<1>>])]
async fn download() -> &'static str {
    "file"
}

#[get("/hang", dependencies = [RequestScoped<Lease<1>>])]
async fn hang() {
    pending().await
}

#[tokio::test]
async fn a_shared_limit_covers_the_body_and_cancellation_releases_the_next_waiter() {
    let events = Events::default();
    let router = FastRust::new("Files", "1")
        .route(download())
        .route(hang())
        .into_router()
        .layer(Extension(events.clone()));
    let limit = RequestScoped::<Lease<1>>::max_concurrency(1);
    let app = router.clone().layer(limit.clone());
    let other = router.clone().layer(limit);
    let first = app.clone().oneshot(get("/download")).await.unwrap();
    let mut cancelled = Box::pin(other.clone().oneshot(get("/download")));
    assert_queued(cancelled.as_mut());
    drop(cancelled);
    let mut next = Box::pin(other.oneshot(get("/download")));
    assert_queued(next.as_mut());
    assert_eq!(*events.lock().unwrap(), [1]);
    drop(first);
    let response = within(next).await.unwrap();
    assert_eq!(to_bytes(response.into_body(), 16).await.unwrap(), "file");
    assert_eq!(*events.lock().unwrap(), [1, -1, 1, -1]);

    events.lock().unwrap().clear();
    let mut handler = Box::pin(app.clone().oneshot(get("/hang")));
    assert_queued(handler.as_mut());
    let independent = router.layer(RequestScoped::<Lease<1>>::max_concurrency(1));
    let response = within(independent.oneshot(get("/download"))).await.unwrap();
    assert_eq!(*events.lock().unwrap(), [1, 1]);
    drop(response);
    drop(handler);
    assert_eq!(*events.lock().unwrap(), [1, 1, -1, -1]);

    let head = Request::head("/download").body(Body::empty()).unwrap();
    let response = within(app.oneshot(head)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.body().is_end_stream());
    assert_eq!(*events.lock().unwrap(), [1, 1, -1, -1, 1, -1]);
}

struct BrokenStream(bool);

impl HttpBody for BrokenStream {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        if std::mem::take(&mut self.0) {
            Poll::Ready(Some(Ok(Frame::data(Bytes::from_static(b"first")))))
        } else {
            Poll::Ready(Some(Err(std::io::Error::other("stream interrupted"))))
        }
    }
}

#[get("/broken", status = 200)]
async fn broken(_lease: RequestScoped<Lease<1>>) -> Response {
    Response::new(Body::new(BrokenStream(true)))
}

#[tokio::test]
async fn a_stream_error_releases_resources_at_the_failed_frame() {
    let events = Events::default();
    let response = FastRust::new("Files", "1")
        .route(broken())
        .into_router()
        .layer(Extension(events.clone()))
        .oneshot(get("/broken"))
        .await
        .unwrap();
    let mut body = response.into_body();
    let frame = poll_fn(|cx| Pin::new(&mut body).poll_frame(cx))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(frame.into_data().unwrap(), "first");
    assert_eq!(*events.lock().unwrap(), [1]);
    assert!(
        poll_fn(|cx| Pin::new(&mut body).poll_frame(cx))
            .await
            .unwrap()
            .is_err()
    );
    assert_eq!(*events.lock().unwrap(), [1, -1]);
}

#[derive(Clone)]
struct Lookup(&'static str);
impl FromRequestParts<()> for Lookup {
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, _: &()) -> Result<Self, Self::Rejection> {
        match parts.uri.query() {
            Some("wait") => pending().await,
            Some("reject") => Err(StatusCode::FORBIDDEN),
            _ => Ok(Self("resolved")),
        }
    }
}

#[tokio::test]
async fn ordinary_limits_cover_only_extraction_and_overrides_skip_the_wait() {
    async fn lookup(Depends(value): Depends<Lookup>) -> &'static str {
        value.0
    }
    let app = axum::Router::new()
        .route("/", axum::routing::get(lookup))
        .layer(Depends::<Lookup>::max_concurrency(1));
    let mut blocked = Box::pin(app.clone().oneshot(get("/?wait")));
    assert_queued(blocked.as_mut());
    let mut queued = Box::pin(app.clone().oneshot(get("/?reject")));
    assert_queued(queued.as_mut());

    let replacement = app
        .clone()
        .layer(Extension(DependencyOverride(Lookup("test"))));
    let response = within(replacement.oneshot(get("/"))).await.unwrap();
    assert_eq!(to_bytes(response.into_body(), 32).await.unwrap(), "test");
    drop(blocked);
    let rejected = within(queued).await.unwrap();
    assert_eq!(rejected.status(), StatusCode::FORBIDDEN);
    let first = within(app.clone().oneshot(get("/"))).await.unwrap();
    let second = within(app.oneshot(get("/"))).await.unwrap();
    for response in [first, second] {
        assert_eq!(
            to_bytes(response.into_body(), 32).await.unwrap(),
            "resolved"
        );
    }
}

#[test]
#[should_panic(expected = "dependency concurrency must be positive")]
fn zero_concurrency_is_a_configuration_error() {
    let _ = RequestScoped::<Lease<1>>::max_concurrency(0);
}

#[tokio::test]
async fn a_formatted_validation_error_keeps_its_lease_through_the_replacement_body() {
    let events = Events::default();
    let app = FastRust::new("Reports", "1")
        .dependency::<RequestScoped<Lease<1>>>()
        .route(reports())
        .on_validation_error(|_| "tenant required")
        .into_router()
        .layer(Extension(events.clone()))
        .layer(RequestScoped::<Lease<1>>::max_concurrency(1));
    let rejected = app.clone().oneshot(get("/reports")).await.unwrap();
    assert_eq!(rejected.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(*events.lock().unwrap(), [1, 2]);
    let mut waiting = Box::pin(app.oneshot(get("/reports")));
    assert_queued(waiting.as_mut());
    let bytes = to_bytes(rejected.into_body(), 1024).await.unwrap();
    assert_eq!(bytes, r#""tenant required""#);
    let next = within(waiting).await.unwrap();
    assert_eq!(*events.lock().unwrap(), [1, 2, -2, -1, 1, 2]);
    drop(next);
    assert_eq!(*events.lock().unwrap(), [1, 2, -2, -1, 1, 2, -2, -1]);
}
