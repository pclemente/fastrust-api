use axum::{
    body::{Body, to_bytes},
    extract::FromRequestParts,
    http::{Request, StatusCode, request::Parts},
};
use fastrust::prelude::*;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};
use tower::ServiceExt;

async fn within<F: Future>(future: F) -> F::Output {
    tokio::time::timeout(std::time::Duration::from_secs(5), future)
        .await
        .expect("request-scoped task completed")
}

struct QueueAudit;
impl ApiInput for QueueAudit {
    const USES_BACKGROUND_TASKS: bool = true;
    fn describe_input(_: &str, _: &mut OperationDoc, _: &mut Schemas) {}
}
impl FromRequestParts<()> for QueueAudit {
    type Rejection = StatusCode;
    async fn from_request_parts(parts: &mut Parts, state: &()) -> Result<Self, Self::Rejection> {
        let queue = BackgroundTasks::from_request_parts(parts, state).await?;
        let tx = parts
            .extensions
            .get::<mpsc::UnboundedSender<u8>>()
            .unwrap()
            .clone();
        queue.add(async move {
            let _ = tx.send(1);
        });
        Ok(Self)
    }
}

#[get("/queue", dependencies = [QueueAudit])]
async fn queue(
    tasks: BackgroundTasks,
    Extension(tx): Extension<mpsc::UnboundedSender<u8>>,
) -> &'static str {
    let first = tx.clone();
    tasks.add(async move {
        tokio::task::yield_now().await;
        let _ = first.send(2);
    });
    tasks.add(async move {
        let _ = tx.send(3);
    });
    "queued"
}

#[get("/guard-only", dependencies = [QueueAudit])]
async fn guard_only() -> &'static str {
    "guard"
}

#[get("/no-queue")]
async fn no_queue(scope: Option<Extension<BackgroundTasks>>) -> Json<bool> {
    Json(scope.is_some())
}

#[tokio::test]
async fn handlers_and_dependencies_share_an_ordered_queue_only_when_requested() {
    let (tx, mut rx) = mpsc::unbounded_channel::<u8>();
    let app = FastRust::new("Jobs", "1")
        .route(queue())
        .route(guard_only())
        .route(no_queue())
        .into_router()
        .layer(Extension(tx));
    let request = |url| Request::get(url).body(Body::empty()).unwrap();
    let res = app.clone().oneshot(request("/queue")).await.unwrap();
    assert!(
        rx.try_recv().is_err(),
        "handler returned, but its body has not been read"
    );
    assert_eq!(to_bytes(res.into_body(), 16).await.unwrap(), "queued");
    for expected in [1, 2, 3] {
        assert_eq!(within(rx.recv()).await.unwrap(), expected);
    }
    let res = app.clone().oneshot(request("/guard-only")).await.unwrap();
    assert_eq!(to_bytes(res.into_body(), 16).await.unwrap(), "guard");
    assert_eq!(within(rx.recv()).await.unwrap(), 1);
    let res = app.oneshot(request("/no-queue")).await.unwrap();
    assert_eq!(to_bytes(res.into_body(), 16).await.unwrap(), "false");
}

#[derive(Clone)]
struct Probe(Arc<Mutex<Option<oneshot::Sender<()>>>>);
#[derive(Clone)]
struct Captured(Arc<Mutex<Option<BackgroundTasks>>>);

fn record(tasks: BackgroundTasks, probe: Probe, captured: Captured) {
    let tx = probe.0.lock().unwrap().take().unwrap();
    tasks.add(async move {
        let _ = tx.send(());
    });
    *captured.0.lock().unwrap() = Some(tasks);
}
#[get("/body")]
async fn body(
    tasks: BackgroundTasks,
    Extension(probe): Extension<Probe>,
    Extension(captured): Extension<Captured>,
) -> &'static str {
    record(tasks, probe, captured);
    "response"
}
#[get("/failure")]
async fn failure(
    tasks: BackgroundTasks,
    Extension(probe): Extension<Probe>,
    Extension(captured): Extension<Captured>,
) -> StatusCode {
    record(tasks, probe, captured);
    StatusCode::BAD_REQUEST
}

#[tokio::test]
async fn failed_or_abandoned_responses_drop_their_tasks_without_polling_them() {
    for path in ["/body", "/failure"] {
        let (tx, rx) = oneshot::channel();
        let captured = Captured(Arc::new(Mutex::new(None)));
        let app = FastRust::new("Jobs", "1")
            .route(body())
            .route(failure())
            .into_router()
            .layer(Extension(Probe(Arc::new(Mutex::new(Some(tx))))))
            .layer(Extension(captured.clone()));
        let res = app
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let late = captured.0.lock().unwrap().take().unwrap();
        assert!(!late.add(async {}), "queue is closed when handler returns");
        if path == "/failure" {
            assert_eq!(res.status(), StatusCode::BAD_REQUEST);
            let _ = to_bytes(res.into_body(), 32).await.unwrap();
        } else {
            drop(res);
        }
        assert!(
            within(rx).await.is_err(),
            "job was dropped without being polled"
        );
    }
}

#[get("/wait")]
async fn wait(
    tasks: BackgroundTasks,
    Extension(probe): Extension<Probe>,
    Extension(captured): Extension<Captured>,
    Extension(started): Extension<Arc<tokio::sync::Notify>>,
) {
    record(tasks, probe, captured);
    started.notify_one();
    std::future::pending().await
}

#[tokio::test]
async fn cancelling_a_handler_seals_handles_and_releases_the_queued_futures() {
    let (tx, rx) = oneshot::channel();
    let captured = Captured(Arc::new(Mutex::new(None)));
    let started = Arc::new(tokio::sync::Notify::new());
    let app = FastRust::new("Jobs", "1")
        .route(wait())
        .into_router()
        .layer(Extension(Probe(Arc::new(Mutex::new(Some(tx))))))
        .layer(Extension(captured.clone()))
        .layer(Extension(started.clone()));
    let service = tokio::spawn(app.oneshot(Request::get("/wait").body(Body::empty()).unwrap()));
    within(started.notified()).await;
    service.abort();
    assert!(service.await.unwrap_err().is_cancelled());
    assert!(within(rx).await.is_err());
    assert!(!captured.0.lock().unwrap().take().unwrap().add(async {}));
}
