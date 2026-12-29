use super::*;
use axum::{
    body::{Body, to_bytes},
    http::{Request, header},
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::time::timeout;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Error as SocketError, Message as Frame, client::IntoClientRequest},
};
use tower::ServiceExt;

async fn request(
    method: Method,
    path: &str,
    content_type: &str,
    body: impl Into<Body>,
) -> Response {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::CONTENT_TYPE, content_type)
        .body(body.into())
        .unwrap();
    app().oneshot(request).await.unwrap()
}

async fn json(response: Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 128 * 1024).await.unwrap()).unwrap()
}

#[tokio::test]
async fn form_validation_and_multipart_match_the_http_contract() {
    let media = "application/x-www-form-urlencoded";
    let valid = request(Method::POST, "/labels", media, "name=desk+label").await;
    assert_eq!(valid.status(), StatusCode::OK);
    assert_eq!(json(valid).await, json!({"name":"desk label"}));

    let invalid = request(Method::POST, "/labels", media, "name=").await;
    assert_eq!(invalid.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        json(invalid).await["detail"][0]["loc"],
        json!(["body", "name"])
    );

    let multi = "multipart/form-data; boundary=sample";
    let payload = |contents: &str| {
        format!(
            "--sample\r\nContent-Disposition: form-data; name=\"file\"; filename=\"hello.txt\"\r\n\r\n{contents}\r\n--sample--\r\n"
        )
    };
    let valid = request(Method::POST, "/uploads", multi, payload("hello")).await;
    assert_eq!(valid.status(), StatusCode::OK);
    assert_eq!(json(valid).await, json!({"parts":1,"bytes":5}));
    let oversized = request(
        Method::POST,
        "/uploads",
        multi,
        payload(&"x".repeat(MAX_BODY)),
    )
    .await;
    assert_eq!(oversized.status(), StatusCode::PAYLOAD_TOO_LARGE);

    let doc = json(request(Method::GET, "/openapi.json", "text/plain", "").await).await;
    assert!(doc["paths"]["/uploads"]["post"]["responses"]["413"].is_object());
    assert!(doc["paths"]["/labels"]["post"]["requestBody"]["content"][media].is_object());
    let schema = &doc["paths"]["/progress"]["get"]["responses"]["200"]["content"]["text/event-stream"]
        ["schema"];
    assert_eq!(schema["type"], "string");
    let event = &schema["x-item-schema"];
    assert_eq!(event["type"], "object");
    assert!(event.get("required").is_none());
    for field in ["data", "event", "id"] {
        assert_eq!(event["properties"][field]["type"], "string");
    }
    assert_eq!(
        event["properties"]["retry"],
        json!({"type":"integer","minimum":0})
    );
    assert!(doc["paths"]["/echo"].is_null());
}

#[tokio::test]
async fn sse_sends_each_step_and_then_finishes() {
    let response = request(Method::GET, "/progress", "text/plain", "").await;
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    let bytes = timeout(Duration::from_secs(5), to_bytes(response.into_body(), 4096))
        .await
        .unwrap()
        .unwrap();
    let stream = std::str::from_utf8(&bytes).unwrap();
    let steps = stream
        .split("\n\n")
        .filter(|e| !e.is_empty())
        .collect::<Vec<_>>();
    assert_eq!(steps.len(), 3);
    for (i, event) in steps.iter().enumerate() {
        assert!(event.lines().any(|line| line == "event: step"));
        assert!(event.lines().any(|line| line == format!("data: {}", i + 1)));
    }
}

#[tokio::test]
async fn static_page_and_cors_preflight() {
    let page = request(Method::GET, "/play/index.html", "text/plain", "").await;
    assert_eq!(page.status(), StatusCode::OK);
    assert!(
        page.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
    for origin in [DEV_UI, "https://unlisted.example"] {
        let preflight = Request::builder()
            .method(Method::OPTIONS)
            .uri("/uploads")
            .header(header::ORIGIN, origin)
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .body(Body::empty())
            .unwrap();
        let reply = app().oneshot(preflight).await.unwrap();
        assert_eq!(
            reply
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_some(),
            origin == DEV_UI
        );
    }
}

#[tokio::test]
async fn a_real_websocket_round_trip_and_a_denied_browser_origin() {
    // HTTP upgrades need an actual listener. Binding port zero lets the OS
    // assign an isolated port even when other tests run concurrently.
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let uri = format!("ws://{}/echo", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app()).await.unwrap() });
    timeout(Duration::from_secs(5), async {
        let mut handshake = uri.as_str().into_client_request().unwrap();
        handshake
            .headers_mut()
            .insert(header::ORIGIN, "https://unlisted.example".parse().unwrap());
        let err = connect_async(handshake).await.unwrap_err();
        assert!(
            matches!(err, SocketError::Http(response) if response.status() == StatusCode::FORBIDDEN)
        );
        let (mut client, upgrade) = connect_async(&uri).await.unwrap();
        assert_eq!(upgrade.status(), StatusCode::SWITCHING_PROTOCOLS);
        client.send(Frame::text("hello")).await.unwrap();
        assert_eq!(client.next().await.unwrap().unwrap(), Frame::text("hello"));
        client.close(None).await.unwrap();
    })
    .await
    .unwrap();
    server.abort();
}

#[tokio::test]
async fn a_declared_success_status_preserves_native_errors_and_no_content() {
    #[post("/notes/{id}", status = 201, response = String, responses = [(409, String)])]
    async fn create_note(Path(id): Path<u8>) -> Result<String, (StatusCode, &'static str)> {
        if id == 0 {
            Err((StatusCode::CONFLICT, "Already exists"))
        } else {
            Ok(id.to_string())
        }
    }
    #[delete("/notes/{id}", status = 204)]
    async fn remove_note(Path(id): Path<u8>) -> Json<u8> {
        Json(id)
    }
    let api = FastRust::new("Notes", "1")
        .route(create_note())
        .route(remove_note());
    let responses = &api.openapi()["paths"]["/notes/{id}"]["delete"]["responses"];
    assert!(responses["204"].get("content").is_none());
    let router = api.into_router();
    for (method, path, expected, expected_body) in [
        (Method::POST, "/notes/1", StatusCode::CREATED, "1"),
        (
            Method::POST,
            "/notes/0",
            StatusCode::CONFLICT,
            "Already exists",
        ),
        (Method::DELETE, "/notes/1", StatusCode::NO_CONTENT, ""),
    ] {
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
        assert_eq!(
            to_bytes(response.into_body(), 1024).await.unwrap().as_ref(),
            expected_body.as_bytes()
        );
    }
}
