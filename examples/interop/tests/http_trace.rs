use fastrust_interop::{MAX_GRAPHQL_BYTES, app, subscriber};
use opentelemetry::trace::SpanKind;
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
use serde_json::{Value, json};
use std::time::Duration;

#[tokio::test(flavor = "current_thread")]
async fn real_http_queries_respect_limits_and_export_server_spans() {
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let _subscriber = tracing::subscriber::set_default(subscriber(&provider));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(
        axum::serve(listener, app())
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .into_future(),
    );
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .no_proxy()
        .build()
        .unwrap();

    let res = client
        .post(format!("{base}/graphql"))
        .header(
            "traceparent",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
        )
        .json(&json!({"query":"{ book { title } }"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(
        res.json::<Value>().await.unwrap(),
        json!({"data":{"book":{"title":"The Left Hand of Darkness"}}})
    );
    let res = client
        .get(format!("{base}/edition/12"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.json::<Value>().await.unwrap(), 12);

    // GraphQL validation failures are transported as successful HTTP responses.
    let wide = (0..40)
        .map(|i| format!("alias{i}:title"))
        .collect::<Vec<_>>()
        .join(" ");
    for (query, message) in [
        (
            "{ book { related { related { related { title } } } } }".to_owned(),
            "deep",
        ),
        (format!("{{ book {{ {wide} }} }}"), "complex"),
    ] {
        let response = client
            .post(format!("{base}/graphql"))
            .json(&json!({"query":query}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let data = response.json::<Value>().await.unwrap();
        assert!(
            data["errors"][0]["message"]
                .as_str()
                .unwrap()
                .to_lowercase()
                .contains(message),
            "{data}"
        );
        assert!(data["data"].is_null());
    }
    let response = client
        .post(format!("{base}/graphql"))
        .json(&json!({"query":" ".repeat(MAX_GRAPHQL_BYTES)}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 413);
    let doc = client
        .get(format!("{base}/openapi.json"))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert!(doc["paths"]["/edition/{id}"].is_object());
    assert!(doc["paths"]["/graphql"].is_null());

    stop.send(()).unwrap();
    drop(client);
    server.await.unwrap().unwrap();
    provider.force_flush().unwrap();
    let spans = exporter.get_finished_spans().unwrap();
    let graphql = spans
        .iter()
        .find(|span| span.parent_span_is_remote)
        .expect("exported span with inbound parent");
    assert_eq!(
        graphql.span_context.trace_id().to_string(),
        "4bf92f3577b34da6a3ce929d0e0e4736"
    );
    assert_eq!(graphql.parent_span_id.to_string(), "00f067aa0ba902b7");
    assert_eq!(graphql.span_kind, SpanKind::Server);
    assert_eq!(graphql.name, "POST /graphql");
    assert!(
        graphql
            .attributes
            .iter()
            .any(|a| a.key.as_str() == "http.response.status_code" && a.value.to_string() == "200")
    );
    assert!(spans.iter().any(|s| s.name == "GET /edition/{id}"));
    assert!(spans.iter().any(|s| {
        s.attributes
            .iter()
            .any(|a| a.key.as_str() == "http.response.status_code" && a.value.to_string() == "413")
    }));
    provider.shutdown().unwrap();
}
