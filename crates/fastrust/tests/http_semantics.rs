use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    http::{Method, Request, StatusCode, header},
    response::{IntoResponse, Response},
};
use fastrust::prelude::*;
use tower::ServiceExt;

async fn send(router: &Router, method: Method, uri: &str) -> Response {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    router.clone().oneshot(request).await.unwrap()
}

async fn body(response: Response) -> Bytes {
    to_bytes(response.into_body(), 1024).await.unwrap()
}

#[get("/jobs/{id}", status = 202)]
async fn job(Path(id): Path<u32>, #[undocumented] method: Method) -> impl IntoResponse {
    ([("x-method", method.as_str().to_owned())], Json(id))
}

#[tokio::test]
async fn head_falls_back_to_get_with_validation_and_no_extra_operation() {
    let group = ApiRouter::new().include_router("/v1", ApiRouter::new().route(job()));
    let api = FastRust::new("Printing", "1").include_router("/api", group);
    let spec = api.openapi();
    let item = spec["paths"]["/api/v1/jobs/{id}"].as_object().unwrap();
    assert_eq!(item.len(), 1);
    assert!(item["get"]["responses"]["202"].is_object());

    let router = api.into_router();
    let uri = "/api/v1/jobs/42";
    let get = send(&router, Method::GET, uri).await;
    let head = send(&router, Method::HEAD, uri).await;
    assert_eq!(get.status(), StatusCode::ACCEPTED);
    assert_eq!(head.status(), get.status());
    assert_eq!(head.headers()["x-method"], "HEAD");
    assert_eq!(
        head.headers()[header::CONTENT_TYPE],
        get.headers()[header::CONTENT_TYPE]
    );
    assert_eq!(
        head.headers()[header::CONTENT_LENGTH],
        body(get).await.len().to_string()
    );
    assert!(body(head).await.is_empty());

    let bad = send(&router, Method::HEAD, "/api/v1/jobs/bad").await;
    assert_eq!(bad.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body(bad).await.is_empty());
    let post = send(&router, Method::POST, uri).await;
    assert_eq!(post.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        post.headers()[header::ALLOW]
            .to_str()
            .unwrap()
            .split(',')
            .map(str::trim)
            .collect::<Vec<_>>(),
        ["GET", "HEAD"]
    );
}

#[head("/jobs/{id}", status = 204)]
async fn job_headers(Path(_): Path<u32>) {}

#[tokio::test]
async fn explicit_head_wins_in_either_router_order() {
    for pair in [[job(), job_headers()], [job_headers(), job()]] {
        let api = pair
            .into_iter()
            .fold(FastRust::new("Jobs", "1"), |api, route| {
                api.include_router("/api", ApiRouter::new().route(route))
            });
        let spec = api.openapi();
        let item = &spec["paths"]["/api/jobs/{id}"];
        assert!(item["get"]["responses"]["202"].is_object());
        assert!(item["head"]["responses"]["204"].is_object());
        let router = api.into_router();
        let post = send(&router, Method::POST, "/api/jobs/1").await;
        let mut allowed: Vec<_> = post.headers()[header::ALLOW]
            .to_str()
            .unwrap()
            .split(',')
            .map(str::trim)
            .collect();
        allowed.sort_unstable();
        assert_eq!(allowed, ["GET", "HEAD"]);
        let head = send(&router, Method::HEAD, "/api/jobs/1").await;
        assert_eq!(head.status(), StatusCode::NO_CONTENT);
        assert!(!head.headers().contains_key(header::CONTENT_LENGTH));
        assert!(body(head).await.is_empty());
        assert_eq!(
            body(send(&router, Method::GET, "/api/jobs/1").await).await,
            "1"
        );
    }
}

#[post("/reset", status = 205)]
async fn reset() -> Json<bool> {
    Json(true)
}

#[post("/conditional", response = Json<bool>, responses = [(205, ())])]
async fn conditional() -> impl IntoResponse {
    let mut response = (StatusCode::RESET_CONTENT, Json(false)).into_response();
    let headers = response.headers_mut();
    headers.append(header::CONTENT_LENGTH, "5".parse().unwrap());
    headers.append(header::CONTENT_LENGTH, "99".parse().unwrap());
    headers.insert(header::TRANSFER_ENCODING, "chunked".parse().unwrap());
    headers.insert("x-revision", "7".parse().unwrap());
    response
}

#[tokio::test]
async fn declared_and_dynamic_reset_have_exactly_one_zero_length_and_no_payload() {
    let api = FastRust::new("Printing", "1")
        .route(reset())
        .route(conditional());
    let spec = api.openapi();
    let router = api.into_router();
    for path in ["/reset", "/conditional"] {
        let response = send(&router, Method::POST, path).await;
        assert_eq!(response.status(), StatusCode::RESET_CONTENT);
        let headers = response.headers();
        if path == "/conditional" {
            assert_eq!(headers["x-revision"], "7");
        }
        assert_eq!(headers.get_all(header::CONTENT_LENGTH).iter().count(), 1);
        assert_eq!(headers[header::CONTENT_LENGTH], "0");
        assert!(!headers.contains_key(header::TRANSFER_ENCODING));
        assert!(body(response).await.is_empty());
        let reset = &spec["paths"][path]["post"]["responses"]["205"];
        assert!(reset["description"].is_string() && reset.get("content").is_none());
    }
}

// An asynchronous producer could wait forever for its first item. HEAD must
// drop it without polling and still run the work queued by the handler.
#[get("/stream", response = String)]
async fn stream(
    tasks: BackgroundTasks,
    Extension(tx): Extension<tokio::sync::mpsc::UnboundedSender<&'static str>>,
) -> Body {
    struct Producer(tokio::sync::mpsc::UnboundedSender<&'static str>);
    impl Drop for Producer {
        fn drop(&mut self) {
            self.0.send("closed").unwrap();
        }
    }
    impl http_body::Body for Producer {
        type Data = Bytes;
        type Error = std::convert::Infallible;
        fn poll_frame(
            self: std::pin::Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
            panic!("HEAD must not read a stream")
        }
    }
    let producer = Producer(tx.clone());
    tasks.add(async move { tx.send("audit").unwrap() });
    Body::new(producer)
}

#[tokio::test]
async fn head_closes_a_stream_and_runs_its_background_tasks() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<&'static str>();
    let router = FastRust::new("Printing", "1")
        .route(stream())
        .into_router()
        .layer(Extension(tx));
    let head = send(&router, Method::HEAD, "/stream").await;
    assert_eq!(head.status(), StatusCode::OK);
    assert!(!head.headers().contains_key(header::CONTENT_LENGTH));
    assert!(body(head).await.is_empty());
    drop(router);
    let mut events = Vec::new();
    while let Some(event) = rx.recv().await {
        events.push(event);
    }
    events.sort_unstable();
    assert_eq!(events, ["audit", "closed"]);
}

#[head("/openapi.json", status = 204)]
async fn schema_headers() {}

#[cfg(feature = "docs-ui")]
#[head("/docs", status = 204)]
async fn docs_headers() {}

#[tokio::test]
async fn framework_gets_also_accept_an_explicit_head_without_a_duplicate_allow() {
    let api = FastRust::new("Shop", "1").route(schema_headers());
    #[cfg(feature = "docs-ui")]
    let api = api.route(docs_headers());
    let router = api.into_router();
    for path in [
        "/openapi.json",
        #[cfg(feature = "docs-ui")]
        "/docs",
    ] {
        let get = send(&router, Method::GET, path).await;
        assert_eq!(get.status(), StatusCode::OK);
        assert!(!to_bytes(get.into_body(), 16_384).await.unwrap().is_empty());
        let head = send(&router, Method::HEAD, path).await;
        assert_eq!(head.status(), StatusCode::NO_CONTENT);
        assert!(!head.headers().contains_key(header::CONTENT_LENGTH));
        let post = send(&router, Method::POST, path).await;
        assert_eq!(post.status(), StatusCode::METHOD_NOT_ALLOWED);
        let mut allowed: Vec<_> = post.headers()[header::ALLOW]
            .to_str()
            .unwrap()
            .split(',')
            .map(str::trim)
            .collect();
        allowed.sort_unstable();
        assert_eq!(allowed, ["GET", "HEAD"]);
    }
}

#[derive(Deserialize, JsonSchema)]
struct Revision {
    #[serde(rename = "x-revision")]
    _revision: u32,
}

#[head("/revision", dependencies = [Header<Revision>])]
async fn revision_headers() -> &'static str {
    "current"
}

#[get("/revision")]
async fn revision() -> &'static str {
    "public"
}

#[tokio::test]
async fn explicit_head_has_its_own_guards_with_or_without_get() {
    for with_get in [false, true] {
        let mut api = FastRust::new("Shop", "1").route(revision_headers());
        if with_get {
            api = api.route(revision());
        }
        let spec = api.openapi();
        let item = &spec["paths"]["/revision"];
        assert_eq!(item["head"]["parameters"][0]["name"], "x-revision");
        assert_eq!(item.get("get").is_some(), with_get);
        let router = api.into_router();
        let get = send(&router, Method::GET, "/revision").await;
        if with_get {
            assert_eq!(body(get).await, "public");
        } else {
            assert_eq!(get.status(), StatusCode::METHOD_NOT_ALLOWED);
            assert_eq!(get.headers()[header::ALLOW], "HEAD");
        }
        let missing = send(&router, Method::HEAD, "/revision").await;
        assert_eq!(missing.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert!(body(missing).await.is_empty());
        let req = Request::head("/revision")
            .header("x-revision", "2")
            .body(Body::empty())
            .unwrap();
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_LENGTH], "7");
        assert!(body(response).await.is_empty());
    }
}
