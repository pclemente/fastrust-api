---
description: Compare a FastAPI quote handler with its Rust equivalent. Replay the same requests and check the response bodies, status codes and validation errors.
---

# Moving one FastAPI route to Rust

Start with a route whose callers you understand. Save its OpenAPI operation,
two successful calls and one failing call. Those are a better migration target
than the names of the classes in the Python code.

Here is the print shop route from the starter app, written in FastAPI:

```python
from fastapi import FastAPI
from pydantic import BaseModel, Field

app = FastAPI(title="Print shop", version="1.0.0")

class QuoteRequest(BaseModel):
    copies: int = Field(ge=1, le=100)

class Quote(BaseModel):
    total_cents: int
    currency: str

@app.post("/quotes", response_model=Quote, tags=["printing"])
async def quote(order: QuoteRequest) -> Quote:
    """Price a print run."""
    return Quote(total_cents=order.copies * 450, currency="EUR")
```

Compare [the complete Rust handler](../examples/starter/src/lib.rs). The
field rule moves to `#[validate(range(min = 1, max = 100))]`. The request
argument is `ValidatedJson<QuoteRequest>` and the return type is `Json<Quote>`.
Both versions return 1350 euro cents for three copies. A Python model may
accept a numeric string where Rust expects a JSON number. Test the inputs your
clients actually send before switching traffic.

Send named models as JSON objects. The print shop accepts `{"copies":3}`
and rejects `[3]` with 422 at `["body"]`. This also applies to the elements
of a list. In the [comparison service](../conformance/cases.py), sending
`{"displayName":"Issue 4","sheets":[[3]]}` to `POST /v1/jobs` puts the
error at `["body","sheets",0]`. A client that used positional fields with
FastRust v0.2.3 must now send `"sheets":[{"copies":3}]`.

Use a vector, an array or a tuple when order is part of the API. Free-form
`serde_json::Value` fields and custom deserializers that read arbitrary
JSON keep their own rules.

## Try the same client on both versions

Start the Rust starter with `cargo dev` in the repository root. In another
terminal, send these requests. To compare a running copy of the FastAPI route
above, change `base` to its address and run the same two commands.

```sh
base=http://localhost:8000
curl -i "$base/quotes" -H 'Content-Type: application/json' -d '{"copies":3}'
curl -i "$base/quotes" -H 'Content-Type: application/json' -d '{"copies":0}'
```

The first request should return **200** and `{"total_cents":1350,"currency":"EUR"}`.
The second should return **422** and identify `["body","copies"]` in the error
location. If your client reads another part of that error, compare it too.
Check `POST /quotes` in `/openapi.json` for the `copies` bounds and the response
type. Repeat this with a route from your service, then [share the result of your port](https://github.com/pclemente/fastrust-api/issues/new?template=endpoint-port.yml).
One example that a client could use unchanged, or a request that blocked the
move, is enough.

| In a FastAPI app | In FastRust API |
| --- | --- |
| `BaseModel`, `Field` | Serde + `JsonSchema` + `Validate`; see [models](validation.md) |
| Route decorator and docstring | HTTP method attribute and Rust doc comment |
| `APIRouter(prefix=..., tags=...)` | `ApiRouter::new().tag(...)` and `include_router(prefix, routes)` |
| `response_model` and `HTTPException` | Public output struct and `Result<Json<T>, HttpError>`; declare alternate responses on the operation |
| `Depends` | Extractor arguments, `Extension<T>` for application state, `Depends<T>` for request-local caching |
| `TestClient` or HTTPX | Tower `oneshot` for in-process HTTP; real sockets for streaming and upgrades |
| `fastapi dev` | `cargo dev` in this repository; install the watcher for use in another project |

## A database example

The [posts service](../examples/posts/src/lib.rs) revisits my
[PyCon FastAPI example](https://github.com/pclemente/pycon-fastapi-example):
create posts, paginate the feed and add likes. It uses SQLite so you can run it
without a database server. The original uses MongoDB; this version deliberately
uses numeric IDs, an atomic SQL update, and a new versioned route layout.
It illustrates the migration rather than reproducing the existing wire contract.

```sh
cargo run -p fastrust-posts
curl -s localhost:8000/v1/posts -H 'Content-Type: application/json' \
  -d '{"title":"My first post","author":"Pablo"}'
curl -s 'localhost:8000/v1/posts?limit=5'
curl -s -X POST localhost:8000/v1/posts/1/likes
```

Create the pool once, inject it with `Extension(pool)`, and acquire a
connection inside each async query. HTTP tests use an isolated in-memory
database, including a failed write and a missing post. Real services should
run schema migrations as a deployment step. Reuse this pattern with SQLx's
Postgres pool or your existing database client; SQL, placeholders and migration
files belong to the chosen database.

## Using the watcher in your own project

```sh
cargo install fastrust-cli --version 0.4.0 --locked
fastrust dev --package my-app --bin my-server
```

The watcher is a development tool. Ship the compiled server binary to production.
