---
description: Check which FastAPI behaviours carry over to Rust, what needs an explicit change and which client requests to replay before switching servers.
---

# FastAPI migration: what carries over?

FastRust API takes its design cues from [FastAPI](https://github.com/fastapi/fastapi).
This inventory follows the FastAPI 0.170.4 [tutorial](https://github.com/fastapi/fastapi/tree/0.170.4/docs/en/docs/tutorial)
and [advanced guide](https://github.com/fastapi/fastapi/tree/0.170.4/docs/en/docs/advanced).
It describes the HTTP behavior and development workflow you can reproduce in
Rust. Python code, third-party FastAPI extensions, and Pydantic models do not
run unchanged. The [chapter-by-chapter feature index](feature-index.md) covers 109 upstream topics in the audited directories. The [conformance suite](../conformance/README.md) describes which HTTP behaviors are compared against a live FastAPI server.

| Area | In this release | Evidence / boundary |
| --- | --- | --- |
| Typed handlers, routers and versions | Method attributes, groups, prefixes, tags, stable operation IDs, summaries, descriptions, deprecation, alternate status codes; optional 307 slash redirects | [Contract tests](../crates/fastrust/tests/contract.rs). Use prefixes for versioning. |
| Request data | Path, repeated query keys, headers, cookies, JSON, URL-encoded forms, multipart, optional models, body size limits | [Input tests](../crates/fastrust/tests/input.rs). See [form and file models](validation.md). Use a named Serde struct to embed multiple fields in one JSON body. Explicitly rename header fields such as `x-request-id`. |
| Models | Nested records and lists, enums, constraints, defaults, aliases, nullable vs missing PATCH fields; optional UUID, date/time and URL types | [Model guide](validation.md). [Opt individual fields into flexible boolean and integer parsing](validation.md#port-a-field-that-accepted-flexible-booleans-or-integers). Rust and Pydantic can report different sets of errors for the same invalid object. |
| Responses | Typed serialization, separate public output types, optional output validation, status codes, cookies/headers, HTML, bytes and custom errors | A Rust return type determines visible fields. Dynamic JSON detail and response headers are covered in [HTTP responses](http-responses.md). Choose a separate response struct for public views instead of runtime include/exclude lists. |
| Error handling | Structured field paths in `422`, separate limits/media-type errors, application errors with status and detail | Error codes, message text, and the number of errors can differ from FastAPI. Use the [typed hook](scoped-dependencies.md) to customize validation responses. |
| Dependencies | App, router and route guards, per-request caching, typed overrides, concurrency limits and resources tied to the response | [Scoped dependencies](scoped-dependencies.md). Use Rust `Drop` for synchronous cleanup. Await fallible work before returning success. |
| MCP tools | Optional stateless Streamable HTTP at `/mcp`, typed input and structured output | [Run the stock lookup](mcp.md). Tools are registered explicitly. FastMCP decorators, prompts, resources and session state require separate application code. |
| Security | HTTP Basic, bearer, API keys, OAuth2 flows and scopes in OpenAPI; async verification hooks | [Security guide](security.md). Credential parsing is distinct from verification. Issuing tokens, signing keys and user storage belong to the application or identity provider. |
| OpenAPI and docs | OpenAPI 3.1, separate input/output components, Swagger UI, ReDoc, configurable docs paths, hidden routes, local assets, proxy server URLs, editable operation and document metadata | [Checked-in spec](openapi.json). You can add callbacks and webhook descriptions explicitly; declaring one does not send it. |
| Middleware and lifecycle | Tower layers, startup/shutdown, pooling, graceful drain, ordered, request-scoped background tasks | [Advanced guide](advanced.md). Durable background work needs a queue, especially on Lambda. |
| Streaming and browser APIs | Multipart uploads, SSE, JSON Lines, WebSocket upgrade, static serving and CORS | [Transport playground](../examples/transports) and [JSON Lines](recipes.md). OpenAPI describes HTTP; it doesn't describe WebSocket frames. |
| Storage and settings | Real SQLite/SQLx example, dependency-injected clients, typed config from environment | [Posts app](../examples/posts) and [recipes](recipes.md). There is no built-in ORM, migrations engine or Pydantic Settings interpreter. |
| Development and testing | Auto-rebuild on save with last-good-server behavior, Tower HTTP tests, actual socket and Lambda runtime tests, checked-in schema diff | [Contributor instructions](../AGENTS.md). A Rust rebuild takes time; new code is available after it compiles. |
| Integrations | Native axum router for Tower, embedded sub-apps, Rust template engines, tracing and OpenAPI client generators | [Advanced guide](advanced.md). Python ASGI/WSGI middleware, Jinja configuration, `async def` introspection, and Python dependency decorators require a port. |

## Moving from 0.3 to 0.4

Upgrade the framework, CLI and any direct macro dependency together. A plain
`fastrust-api` dependency selects the right macros. The optional `mcp` feature
is off by default. The starter's OpenAPI document is unchanged.

If you send a custom response, check how it is framed. A `205` has no body
and one `Content-Length: 0`. A `204` omits that header. A `HEAD` request
uses `GET` unless the application supplies an explicit handler. Its response
has no payload. Background tasks queued by that handler now run even when
the body would have been a stream.

## Before cutting over

Keep a corpus of real requests, including rejected ones and unknown fields.
Run it against both implementations. Compare status, headers, response JSON
and the relevant OpenAPI fragments. For a payment amount, identifier or
timestamp, match the representation explicitly instead of relying on a default
coercion. Switch one route at a time. Performance measurements should use your
actual queries, authentication and deployment limits.
