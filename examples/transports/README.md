# Forms, files and live connections

Run `cargo run -p fastrust-transports` and open [the demo](http://127.0.0.1:3001/play/). The page submits a form, uploads a file, listens for three progress events and sends a WebSocket message. It uses browser APIs and has no build step.

| Endpoint | Try it |
| --- | --- |
| `POST /labels` | `curl -d 'name=desk+label' http://127.0.0.1:3001/labels` |
| `POST /uploads` | `curl -F 'file=@Cargo.toml' http://127.0.0.1:3001/uploads` |
| `GET /progress` | `curl -N http://127.0.0.1:3001/progress` |
| `/echo` | Connect to `ws://127.0.0.1:3001/echo` and send text or binary data. |

`ValidatedForm<Label>` applies the same model rules as a JSON endpoint. The upload handler counts bytes as they arrive; it neither saves the file nor collects it into a single buffer. The complete multipart request, including headers and boundaries, must fit in 1 MiB. Larger requests receive 413.

Open [the API docs](http://127.0.0.1:3001/docs) for the HTTP operations. The WebSocket upgrade and static file service are mounted on the underlying axum router. OpenAPI does not describe WebSocket messages.

The demo serves its assets from `examples/transports/public` by default. When you move the binary, copy that directory and set `ASSET_DIR` to its new location. A separate frontend at `http://127.0.0.1:5173` may call the HTTP endpoints via CORS. Browser WebSockets check their origin separately; the demo permits its own origin and that frontend. The echo service is unauthenticated and binds to loopback.

Run `cargo test -p fastrust-transports` to exercise the HTTP contract, body limit, event stream, static assets, allowed origins and a real WebSocket upgrade.
