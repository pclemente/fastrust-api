# Endpoint and extractor reference

Use the [generated Rust API reference](https://pclemente.github.io/fastrust-api/rust/fastrust/)
for signatures and trait bounds. This page answers a different question: which
part of the request does a handler argument read?

| Where the value comes from | Argument or return type | What a caller sends or sees |
| --- | --- | --- |
| URL path | `Path<T>`, `ValidatedPath<T>` | `/prints/42`. Match multiple named captures with a struct. |
| Query string | `Query<T>`, `ValidatedQuery<T>` | `?limit=10&tag=paper&tag=ink`. Use a vector for repeated keys. |
| HTTP headers | `Header<T>`, `ValidatedHeader<T>` | Use a Serde rename for a field such as `x-request-id`. |
| Cookies | `Cookie<T>`, `ValidatedCookie<T>` | Fields come from the `Cookie` request header. |
| JSON body | `Json<T>`, `ValidatedJson<T>` | Set `Content-Type: application/json`. The validated variant applies model field rules. |
| HTML form | `Form<T>`, `ValidatedForm<T>` | URL-encoded form fields. Use `OAuth2PasswordRequestFormStrict` for a password grant requiring `grant_type=password`. |
| Form with files | `MultipartForm<T>` | Enable `multipart` for a bounded model with named file parts. Use axum's streaming multipart extractor for larger files. See [file and form models](validation.md). |
| Shared application service | `Extension<T>` | Usually a connection pool or an `Arc` installed on the router. No public input. |
| Request-local dependency | `Depends<T>` | Reuses the first successful result within one request. |
| Work after a response | `BackgroundTasks` | No public input. A dependency and its handler can add short tasks to the same ordered queue. See [execution and cancellation](scoped-dependencies.md#queue-several-short-tasks-after-a-response). |
| Identity | `Authenticated<V>`, `OAuth2<V, S>` | A bearer token checked by your verifier; see [authentication](security.md). |
| Binary embedded in JSON | `Base64Bytes` in a model | A base64 string; output uses padded URL-safe base64. Use multipart for large files. |
| Streaming | axum `Sse`, `JsonLines<T>` | `text/event-stream` or `application/jsonl`. Enable `json-lines` for the latter. |
| HTTP output | `Json<T>`, `ValidatedJson<T>`, `Result<…, HttpError<T>>` | The model supplies the body schema. Use public output types and declare error statuses. |

## Route options

`#[get]`, `#[post]`, `#[put]`, `#[patch]`, `#[delete]`, `#[head]`, `#[options]` and
`#[trace]` take an English path with `{name}` captures. Register the route by
calling the generated constructor: `.route(get_print())`.

| Attribute option | When to use it |
| --- | --- |
| `tags = ["printing"]` | Group related operations in the docs and generated clients. |
| `status = 201` | Set the default successful HTTP response and its documented status. |
| `responses = [(404, HttpError<MissingPrint>)]` | Document another possible status and its public JSON detail type. |
| `operation_id = "getPrint"` | Pin the operation name used by generated clients. |
| `summary = "...", description = "..."` | Override the summary and description taken from the handler's doc comment. |
| `dependencies = [Guard]` | Apply a header/auth/dependency check whose value the handler doesn't need. |
| `deprecated`, `include_in_schema = false` | Mark an operation deprecated or exclude it from the schema. Neither is authorization. |
| `response = Json<PublicPrint>` | Describe an opaque `impl IntoResponse` return explicitly. The handler must actually return that contract. |

Prefer an `async fn` for async clients and database calls. A plain `fn` handler
runs on the blocking pool after extraction. Pass owned, sendable arguments into
it. Timeouts do not cancel blocking work already running; put limits around
slow or CPU-heavy jobs.

## Choose optional features

`docs-ui` is enabled by default and embeds the viewer assets. The JSON contract
still works without it. Enable `multipart`, `ws`, `json-lines` or `model-types`
on the `fastrust` dependency when an application needs them. Development
tooling, SQLx, JWT libraries and AWS Lambda are separate from the framework's
default runtime. For middleware, use the axum router returned by
`FastRust::into_router`; see [Beyond a single router](advanced.md).
