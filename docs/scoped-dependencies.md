# Share request checks across routes

A handler should only take an identity or a request header as an argument when
it needs the value. To require a check but discard its result, register its
extractor as a dependency. It runs on the HTTP request and contributes its
parameters, security scheme and rejection responses to the operation's OpenAPI
contract.

```rust
use fastrust::prelude::*;

#[derive(Deserialize, JsonSchema, Validate)]
struct Tenant {
    #[serde(rename = "x-tenant")]
    #[validate(length(min = 1))]
    id: String,
}

#[get("/jobs")]
async fn jobs() -> Json<Vec<String>> { Json(vec![]) }

fn api() -> FastRust {
    let team = ApiRouter::new().dependency::<ValidatedHeader<Tenant>>().route(jobs());
    FastRust::new("Jobs", "1").include_router("/team", team)
}
```

`GET /team/jobs` without `x-tenant` returns 422. Its OpenAPI operation lists
that header even though `jobs` takes no arguments. Apply the same extractor to
a single operation with `#[get("/jobs", dependencies = [ValidatedHeader<Tenant>])]`
or `jobs().dependency::<ValidatedHeader<Tenant>>()`. To require it on every
user route, call `FastRust::dependency::<ValidatedHeader<Tenant>>()`. The
generated schema, Swagger UI and ReDoc endpoints remain available for browsing.

Guards run in this order: application, outer router, inner router, endpoint,
then the handler's arguments. Within one scope they run in declaration order.
The first rejection stops the chain. Each guard must implement
`axum::extract::FromRequestParts<()>` and `ApiInput`: it can read path, query,
headers and request extensions without consuming the body. Use a body extractor
in the handler when the check needs the payload.

If a guard and the handler read the same `?page=` key, both must accept its
value. A guard that reads plain text and a handler that reads a `u32` produce
one integer parameter in OpenAPI. Compatible bounds from both models still
apply. When the same wire value has two different shapes (for example,
`tag=tea` read as both a string and a list), OpenAPI shows the primary type
and records the other schema in `x-fastrust-also-parsed-as`. For predictable
generated clients, use the same field type in both readers.

**Authentication.** Register a verified extractor such as
`Authenticated<MyVerifier>` and supply the verifier through an axum `Extension`
as shown in the [security guide](security.md). A group-level requirement is
still required when an outer group declares the same credential optional.
`Bearer` alone parses a credential; it does not verify a token.

**Sharing a value.** Register `fastrust::extra::Depends<MyExtractor>` (for a
cloneable extractor) at each place that needs the same lookup. The group and
handler then use the same per-request cached value. A test replacement supplied
by `Extension(DependencyOverride(replacement))` applies to the group and handler
lookups on that router. Plain extractors are evaluated at each declaration.

**Versioned groups.** A group can also set `.deprecated(true)`,
`.include_in_schema(false)`, or a common response such as
`.response::<Json<Problem>>(409)`. Nearest declarations win: an endpoint's
explicit 409 description overrides the group's 409. Hiding a group removes it
from the schema, not from routing. Mounting the same group under two prefixes
disambiguates inferred operation IDs with method and path; explicit IDs must
remain unique.

## Format validation errors for an existing client

```rust
use fastrust::prelude::*;

#[derive(Serialize, JsonSchema)]
struct Problems { messages: Vec<String> }

let app = FastRust::new("Jobs", "1").on_validation_error(|error| Problems {
    messages: error.detail.iter().map(|issue| issue.msg.clone()).collect(),
});
```

Responses keep status 422, and OpenAPI uses the schema of `Problems`.
An explicit application 422, authentication failure or body limit rejection
keeps its own response. For arbitrary custom statuses, return a typed response
and document it with the endpoint's `responses` option.

## Change the Swagger UI

Use `.swagger_ui_parameters(serde_json::json!({"docExpansion":"none",
"displayRequestDuration":true}))` to collapse operations initially and show
request duration. Options are passed as JSON data and multiple calls merge.
Use `.openapi_url(...)` and `.docs_url(...)` to change the local schema and
viewer paths. FastRust owns these URLs, the mount element, and the offline
validator settings.

## Describe outbound notifications

```rust
use fastrust::prelude::*;

#[derive(Serialize, JsonSchema)]
struct JobReady { id: u64 }

let ready = Webhook::post::<JobReady>("job.ready")
    .summary("A job finished").response(204, "Notification recorded");
let api = FastRust::new("Jobs", "1").webhook(ready);
```

This adds `webhooks.job.ready` to OpenAPI 3.1 with a JSON request schema; the
name is an event, not an inbound route. To tie the notification to a particular
operation instead, use
`create_job().callback("{$request.body#/callback_url}", ready)`. Both forms
use the model your service serializes. A `.json_response::<Receipt>(202,
"Queued")` describes the reply your service deserializes. Sending the event,
choosing a trusted destination and retrying delivery belong to the application.

## Keep a resource until the response body finishes

In Python a dependency can `yield` a resource and run cleanup afterward. In
Rust, return an owning guard from a `FromRequestParts` extractor. A local guard
is dropped when its owning future completes or is cancelled. If the resource is
needed **while streaming**, move it into the stream. Returning a streaming
response ends the handler before the client has consumed its body.

For example, a `DownloadSlot` extractor can obtain a
`tokio::sync::OwnedSemaphorePermit` from a shared semaphore and reject with 429
when the pool is full. The stream owns the permit until the last chunk or a
cancelled download:

```rust
let chunks = futures_util::stream::unfold((Some("data"), permit), |(chunk, permit)| async move {
    Some((Ok::<_, std::convert::Infallible>(axum::body::Bytes::from_static(chunk?.as_bytes())),
          (None, permit)))
});
axum::response::Response::new(axum::body::Body::from_stream(chunks))
```

The [working extractor, handler and cancellation test](../crates/fastrust/tests/request_resources.rs)
use a pool with one slot to prove a concurrent request is rejected and that
both completion and an abandoned response release the slot. Do not register
an uncached owning resource as a value-discarding decorator dependency and
expect it to live until the body finishes.

`Drop` cannot await. If success depends on a database commit, await the commit
before returning a successful response and propagate any error. For cleanup
that must finish even after a process crash or Lambda freeze, use the database's
transaction semantics or a durable worker. A detached Tokio task cannot
provide that guarantee.

## Return an exact redirect status

```rust
use fastrust::prelude::*;

#[get("/old-jobs")]
async fn moved() -> RedirectTo<301> { RedirectTo::to_static("/jobs") }
```

`RedirectTo<301>` sends 301 with a `Location` header and documents exactly
that response. Use 302, 303, 307 or 308 as needed. A raw
`axum::response::Redirect` documents the `3XX` range because the function
can choose a code at runtime. When a raw handler always returns, for example,
`Redirect::temporary(...)`, use `status = 307` to document it. Explicit
non-success responses keep their status. Use `status = 304` for a primary
not-modified response; FastRust omits the body on the wire and in the schema.

## Queue several short tasks after a response

A handler and its dependencies can request the same `BackgroundTasks` extractor.
Adding a future queues it without polling it:

```rust
use fastrust::prelude::*;

#[post("/jobs/{id}/receipt", status = 202)]
async fn receipt(Path(id): Path<u64>, tasks: BackgroundTasks) {
    tasks.add(async move { println!("receipt for job {id}"); });
}
```

FastRust runs queued futures in insertion order after the server consumes a
2xx or 3xx response body (an empty body is already complete). This does not
acknowledge network delivery. A rejected request, 4xx/5xx result, handler
cancellation, failed body, or body dropped before completion discards the queue.
The handle closes when the handler returns; a late call to `add` returns
`false`. Handle errors inside each future. A panic ends that queue's worker.

For a custom `FromRequestParts` dependency that looks up the queue internally,
set `const USES_BACKGROUND_TASKS: bool = true;` in its `ApiInput` implementation
or declare `.dependency::<BackgroundTasks>()` on the affected route/group.
Routes without such inputs have no task middleware and no queue. The
[queue tests](../crates/fastrust/tests/background_tasks.rs) cover ordering,
dependency-only queues, failures and cancellation. `AfterResponse` remains
available for attaching one explicitly owned task to a particular response.

Use a durable queue for work that must finish. In particular, Lambda may freeze
a process immediately after an invocation returns. Await an enqueue to the
durable service before acknowledging a critical job.
