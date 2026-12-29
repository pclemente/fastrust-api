---
description: Look up route attributes, request extractors and optional Cargo features. Check how FastRust API handles HEAD requests and empty responses.
---

# Endpoint and extractor reference

Choose an argument by the part of the request it reads. The
[generated Rust reference](https://pclemente.github.io/fastrust-api/rust/fastrust/)
lists signatures and trait bounds.

| Where the value comes from | Argument or return type | What a caller sends or sees |
| --- | --- | --- |
| URL path | `Path<T>`, `ValidatedPath<T>` | `/prints/42`. Match multiple named captures with a struct. |
| Query string | `Query<T>`, `ValidatedQuery<T>` | `?limit=10&tag=paper&tag=ink`. Use a vector for repeated keys. For `?copies=1` or `?copies=all`, see [mixed input types](validation.md#accept-a-count-or-a-label). |
| HTTP headers | `Header<T>`, `ValidatedHeader<T>` | Use a Serde rename for a field such as `x-request-id`. |
| Cookies | `Cookie<T>`, `ValidatedCookie<T>` | Fields come from the `Cookie` request header. |
| JSON body | `Json<T>`, `ValidatedJson<T>` | Set `Content-Type: application/json`. The validated variant applies model field rules. |
| HTML form | `Form<T>`, `ValidatedForm<T>` | URL-encoded form fields. Use `OAuth2PasswordRequestFormStrict` for a password grant requiring `grant_type=password`. |
| Form with files | `MultipartForm<T>` | Enable `multipart` for a bounded model with named file parts. Use axum's streaming multipart extractor for larger files. See [file and form models](validation.md). |
| Shared application service | `Extension<T>` | Usually a connection pool or an `Arc` installed on the router. No public input. |
| Request-local lookup | `fastrust::extra::Depends<T>` | Clones the first successful result within one request. |
| Resource held through a response | `fastrust::extra::RequestScoped<T>` | Shares a single value until the response body finishes or is dropped. See [resource lifetimes](scoped-dependencies.md#keep-a-resource-until-the-response-body-finishes). |
| Work after a response | `BackgroundTasks` | No public input. A dependency and its handler can add short tasks to the same ordered queue. See [execution and cancellation](scoped-dependencies.md#queue-several-short-tasks-after-a-response). |
| Identity | `Authenticated<V>`, `OAuth2<V, S>` | A bearer token checked by your verifier. See [authentication](security.md). |
| Binary embedded in JSON | `Base64Bytes` in a model | Output uses padded URL-safe base64. Use multipart for large files. |
| Streaming | axum `Sse`, `JsonLines<T>` | `text/event-stream` or `application/jsonl`. Enable `json-lines` for the latter. |
| HTTP output | `Json<T>`, `ValidatedJson<T>`, `Result<…, HttpError<T>>` | The model supplies the body schema. Use public output types and declare error statuses. |

## Route options

`#[get]`, `#[post]`, `#[put]`, `#[patch]`, `#[delete]`, `#[head]`, `#[options]` and
`#[trace]` take an English path with `{name}` captures. Register each handler
by calling its generated constructor, for example `.route(get_print())`.

| Attribute option | When to use it |
| --- | --- |
| `tags = ["printing"]` | Group related operations in the docs and generated clients. |
| `status = 201` | Set the documented status and replace any 2xx status the handler returns. |
| `responses = [(404, HttpError<MissingPrint>)]` | Document another possible status and its public JSON detail type. |
| `operation_id = "getPrint"` | Pin the operation name used by generated clients. |
| `summary = "...", description = "..."` | Override the summary and description taken from the handler's doc comment. |
| `dependencies = [Guard]` | Apply a header/auth/dependency check whose value the handler doesn't need. |
| `deprecated`, `include_in_schema = false` | Mark an operation deprecated or exclude it from the schema. Neither is authorization. |
| `response = Json<PublicPrint>` | Describe an opaque `impl IntoResponse` return explicitly. The handler must actually return that contract. |

Prefer an `async fn` for async clients and database calls. A plain `fn` handler
runs on the blocking pool after extraction. Pass owned, sendable arguments into
it. Limit slow or CPU-heavy jobs because they can keep running after a timeout.

## HEAD requests

In the [comparison app](../conformance/src/main.rs), `GET /v1/worker/42`
returns `[42,true]`. Send `HEAD /v1/worker/42` and the same handler runs.
The response is 200 with `Content-Type: application/json`, `Content-Length: 9`
and an empty body. The length describes the bytes a GET would have sent.
For a stream of unknown size, FastRust drops the body without reading it.

The fallback keeps the request method as HEAD and runs the GET route's
dependencies and validation. `HEAD /v1/worker/no` returns 422 without a body.
`HEAD /v1/credential-kind` without credentials returns 401 and
`WWW-Authenticate: Basic`. OpenAPI lists only the declared GET operation.
The `Allow` header reflects the fallback. `POST /v1/worker/42` returns 405
with `Allow: GET, HEAD`. A POST-only path such as `/v1/jobs` rejects HEAD
with 405 and `Allow: POST`.

Use an explicit HEAD handler to skip expensive work or a required GET body.
The comparison app mounts this handler under `/v1`.

```rust
use fastrust::prelude::*;

#[head("/labels", status = 204, operation_id = "probe_labels")]
async fn probe_labels() {}
```

Now `HEAD /v1/labels` returns 204 without the GET form. The explicit handler
takes precedence in either registration order and has its own OpenAPI
operation. Put any checks both methods need on their [shared router](scoped-dependencies.md).

## Reset Content

Use `205 Reset Content` to tell the client to reset the form or view it just
submitted. For a route that always resets on success, declare the status
on the handler.

```rust
use fastrust::prelude::*;

#[post("/reset", status = 205, operation_id = "reset")]
async fn reset() {}
```

For a conditional reset, leave `status` unset so the handler can choose
between successful responses. Document the extra response with
`responses = [(205, ())]` and return `StatusCode::RESET_CONTENT` on that branch.
The [HTTP cases](../conformance/cases.py) exercise both `POST /v1/reset` and
`POST /v1/reset-if-empty`. Each returns 205 with an empty body and a single
`Content-Length: 0`, even when the handler set a different length. The 205
response in OpenAPI has no `content` entry.

## Choose optional features

`docs-ui` is enabled by default and embeds the viewer assets. The JSON contract
still works without it. Enable `multipart`, `ws`, `json-lines`, `model-types`, `coerce` or `mcp`
on the `fastrust` dependency when an application needs them. Development
tooling, SQLx, JWT libraries and AWS Lambda are separate from the framework's
default runtime. For middleware, use the axum router returned by
`FastRust::into_router`. See [Beyond a single router](advanced.md).
