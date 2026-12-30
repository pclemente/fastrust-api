---
description: Share one lookup across Rust handlers and guards, bound concurrent checkouts and keep a resource alive until a streaming response ends.
---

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

Guards run from the application through each nested router to the endpoint,
then the handler's arguments. Within one scope they run in declaration order.
The first rejection stops the chain. Each guard implements
`axum::extract::FromRequestParts<()>` and `ApiInput`. It can read the path,
query, headers and request extensions. When the check needs the payload,
use a body extractor in the handler.

If a guard and the handler read the same `?page=` key, both must accept its
value. A guard that reads plain text and a handler that reads a `u32` produce
one integer parameter in OpenAPI. Compatible bounds from both models still
apply. When the same wire value has two different shapes (for example,
`tag=tea` read as both a string and a list), OpenAPI shows the primary type
and records the other schema in `x-fastrust-also-parsed-as`. For predictable
generated clients, use the same field type in both readers.

`Bearer` parses a credential. To verify it, register an extractor such as
`Authenticated<MyVerifier>` and supply the verifier through an axum `Extension`
as shown in the [security guide](security.md). If an inner group requires a
credential, an outer group making it optional does not relax that check.

A versioned group can also set `.deprecated(true)`,
`.include_in_schema(false)`, or a common response such as
`.response::<Json<Problem>>(409)`. An endpoint's explicit 409 description
overrides the group's 409. Hidden groups still handle requests. Mounting the
same group under two prefixes disambiguates inferred operation IDs with method
and path. Explicit IDs must remain unique.

## Share a lookup or a resource

Import `Depends`, `RequestScoped` and `DependencyOverride` from
`fastrust::extra`. Use the same wrapper and extractor type in each guard
and handler that needs to share a value.

| What the request needs | How to declare it | What happens on a second lookup |
| --- | --- | --- |
| A fresh check every time | `T` | Runs the extractor again. |
| A cloneable result such as an identity | `Depends<T>` | Clones the first successful result. Use an `Arc` for large values. |
| A lease or guard that must outlive the handler | `RequestScoped<T>` | Borrows the same resource through a new handle. `T` can be non-cloneable. |

The cache lasts for one request. To replace a lookup in a test, add
`.layer(Extension(DependencyOverride(replacement)))` to the axum router.
Every `Depends<T>` lookup for that type then uses the replacement, including
nested lookups. Plain extractors and `RequestScoped<T>` keep their own behavior.

### Port a dependency alias

Send `GET /v1/dependency?a=red` with the header `x-tenant: blue` and no
body to the [comparison service](../conformance/README.md). Both servers
return 200 with `{"value":"blue","same":true}`. The two arguments share one
lookup. Only the header appears in OpenAPI.

In [FastAPI 0.170.4](https://github.com/fastapi/fastapi/pull/17068), wrapping
a dependency alias in another `Annotated` preserves the dependency. In Rust
the alias `type TenantGuard = RequestScoped<Header<Tenant>>;` keeps the
source and lifetime explicit. The names of the handler arguments have no
effect on which header the client sends.

## Keep a resource until the response body finishes

A download handler can return before the server has read the first chunk.
Use `RequestScoped<T>` to hold a lease or concurrency slot until the server
finishes with the body.

The [comparison app](../conformance/src/main.rs) makes reuse visible by asking
for the same tenant twice. `GET /v1/dependency` with `x-tenant: blue` returns
200 and `{"value":"blue","same":true}`. Without the header, it returns 422
at `["header","x-tenant"]`. OpenAPI lists the required header once.

```rust
use fastrust::{axum, extra::RequestScoped, prelude::*};

#[derive(Deserialize, JsonSchema)]
struct Tenant {
    #[serde(rename = "x-tenant")]
    tenant: String,
}

#[derive(Serialize, JsonSchema)]
struct TenantCheck {
    value: String,
    same: bool,
}

type TenantGuard = RequestScoped<Header<Tenant>>;

#[get("/dependency", operation_id = "dependency")]
async fn dependency(a: TenantGuard, b: TenantGuard) -> Json<TenantCheck> {
    Json(TenantCheck {
        value: a.0.tenant.clone(),
        same: std::ptr::eq(&*a, &*b),
    })
}

fn app() -> axum::Router {
    FastRust::new("Printing", "1")
        .include_router("/v1", ApiRouter::new().route(dependency()))
        .into_router()
        .layer(TenantGuard::max_concurrency(1))
}
```

The pointer comparison proves both arguments use the same value and one slot.
In an application, a router guard and a handler can share a lease this way.
Acquire it in `FromRequestParts` and release it in `Drop`. The scope releases
resources in reverse acquisition order when the body finishes, fails or is
abandoned. Cancelling a handler also releases its resources. A handle moved
into another task keeps its lease and slot until the task drops it.

When porting FastAPI dependencies that use `yield`, `@contextmanager` or
`@asynccontextmanager`, check what cleanup does. Acquisition can await I/O,
but Rust's `Drop` runs synchronously. Await a fallible database commit in the
handler before reporting success. For a pool shared across requests, use
`serve_with_lifespan` and `Extension`.

### Limit concurrent lookups

For a slow identity lookup, use `Depends<Identity>` in the handler and apply
`.layer(Depends::<Identity>::max_concurrency(4))`. A fifth call waits
asynchronously until any lookup finishes. Its slot becomes available even
while the handler runs. Cache hits and test overrides skip the queue.
With `RequestScoped<T>`, the slot stays with the resource through cleanup.

Each call to `max_concurrency` creates an independent limit. Clone a layer to
share slots across routers. The limit applies to that extractor type in the
current process. Choose a positive count and acquire multiple resources in the
same order on every route. To reject a busy request immediately with 429,
use [a guard with `try_acquire_owned`](../crates/fastrust/tests/request_resources.rs).

The [HTTP tests](../crates/fastrust/tests/dependency_lifetimes.rs) exercise
queued requests, cancellation, stream errors, cleanup order and the OpenAPI
parameters for a shared dependency.

## Queue several short tasks after a response

A handler and its dependencies can request the same `BackgroundTasks` extractor.
Adding a future queues it without polling it.

```rust
use fastrust::prelude::*;

#[post("/jobs/{id}/receipt", status = 202)]
async fn receipt(Path(id): Path<u64>, tasks: BackgroundTasks) {
    tasks.add(async move { println!("receipt for job {id}"); });
}
```

FastRust runs queued futures in insertion order after the server consumes a
2xx or 3xx response body. Empty bodies are already complete. For a successful
or redirecting [HEAD request](endpoints.md#head-requests), the queue starts
when the handler returns because the server skips the body. None of these
events confirms network delivery.

A 4xx/5xx response, handler cancellation, failed body or abandoned stream
discards the queue. The handle closes when the handler returns. A late call
to `add` returns `false`. Handle errors inside each future. A panic ends
that queue's worker.

The [queue tests](../crates/fastrust/tests/background_tasks.rs) cover ordering,
dependency-only queues, failures and cancellation. Use `extra::AfterResponse`
for a single task tied to consuming a particular body. If HEAD suppresses
that body before it is consumed, the task is skipped.

Use a durable queue for work that must finish. In particular, Lambda may freeze
a process immediately after an invocation returns. Await an enqueue to the
durable service before acknowledging a critical job.

## Middleware for custom extractors

Leave `BackgroundTasks` and `RequestScoped<T>` arguments unmarked.
`#[undocumented]` skips the argument's entire `ApiInput` registration,
including the flags FastRust uses to install middleware. The extractor can
then fail with a 500 if nothing else on the route requests that middleware.

For a private resource with no client input, give its extractor an empty
`describe_input` implementation. The [lease example](../crates/fastrust/tests/dependency_lifetimes.rs)
uses this pattern. Declaring `RequestScoped<Lease>` on the route supplies
the scope flag automatically.

```rust
impl ApiInput for Lease {
    fn describe_input(_: &str, _: &mut OperationDoc, _: &mut Schemas) {}
}
```

If a custom extractor calls another extractor internally, declare the
middleware it needs on its own `ApiInput` implementation.

| Internal lookup | Associated constant | Middleware for a hand-built axum router |
| --- | --- | --- |
| `RequestScoped<T>` | `const USES_REQUEST_SCOPE: bool = true;` | `fastrust::extra::request_scope` |
| `BackgroundTasks` | `const USES_BACKGROUND_TASKS: bool = true;` | `fastrust::extra::background_task_scope` |

On a hand-built axum router, wrap the affected routes with
`.route_layer(axum::middleware::from_fn(fastrust::extra::request_scope))`
for resources. Use the same pattern with `background_task_scope` for queued
tasks. FastRust installs these layers on routes that declare them.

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

This adds `webhooks.job.ready` to OpenAPI 3.1 with a JSON request schema.
The name identifies an outbound event. To tie the notification to a particular
operation, use
`create_job().callback("{$request.body#/callback_url}", ready)`. Both forms
use the model your service serializes. A `.json_response::<Receipt>(202,
"Queued")` describes the reply your service deserializes. Sending the event,
choosing a trusted destination and retrying delivery belong to the application.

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
not-modified response. FastRust omits the body on the wire and in the schema.
