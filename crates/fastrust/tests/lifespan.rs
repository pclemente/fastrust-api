use std::{io, sync::Arc, time::Duration};

use fastrust::prelude::*;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{Notify, oneshot},
};

#[derive(Default)]
struct Gates {
    entered: Notify,
    release: Notify,
    startup_returned: Notify,
}

#[get("/hold")]
async fn hold(Extension(gates): Extension<Arc<Gates>>) -> &'static str {
    gates.entered.notify_one();
    gates.release.notified().await;
    "finished"
}

#[tokio::test]
async fn teardown_waits_for_active_requests_to_drain() {
    tokio::time::timeout(Duration::from_secs(10), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let shared = Arc::new(Gates::default());
        let state = shared.clone();
        let (signal, stop) = oneshot::channel();
        let (cleaned, mut observed) = oneshot::channel();

        let server = tokio::spawn(
            FastRust::new("Lifespan", "1")
                .route(hold())
                .serve_with_lifespan(
                    listener,
                    async move {
                        state.startup_returned.notify_one();
                        Ok(state)
                    },
                    async move {
                        let _ = stop.await;
                    },
                    move |_| async move {
                        cleaned.send(()).unwrap();
                        Ok(())
                    },
                ),
        );
        shared.startup_returned.notified().await;
        let mut connection = TcpStream::connect(addr).await.unwrap();
        connection
            .write_all(b"GET /hold HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        shared.entered.notified().await;
        signal.send(()).unwrap();
        // Wait for the listening socket to close, proving graceful shutdown
        // has started while the handler still holds its state.
        loop {
            if TcpStream::connect(addr).await.is_err() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(matches!(
            observed.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        shared.release.notify_one();
        let mut body = String::new();
        connection.read_to_string(&mut body).await.unwrap();
        assert!(body.ends_with("finished"));
        server.await.unwrap().unwrap();
        observed.await.unwrap();
    })
    .await
    .expect("server drain completes");
}

#[tokio::test]
async fn failed_startup_does_not_serve_or_call_cleanup() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let result = FastRust::new("Lifespan", "1")
        .serve_with_lifespan(
            listener,
            async { Err::<(), _>(io::Error::other("startup failed")) },
            std::future::pending(),
            |()| async { panic!("no state was initialized") },
        )
        .await;
    assert_eq!(result.unwrap_err().to_string(), "startup failed");
    assert!(TcpStream::connect(addr).await.is_err());
}
