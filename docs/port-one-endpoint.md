---
description: Port one FastAPI endpoint to Rust, replay a successful request and a rejection, and see what changed for the client in FastRust API v0.2.3.
---

# Bring one FastAPI endpoint to Rust

The first thing I want to know about a port is whether the old client still
works. I built FastRust API around that question: declare what the route reads
and returns, then use those Rust types to validate requests and generate its
OpenAPI contract. The inspiration is [FastAPI](https://fastapi.tiangolo.com/),
created by [Sebastián Ramírez](https://github.com/tiangolo).

## Try the print shop

With Rust 1.95 or later, start the [v0.2.3 starter](https://github.com/pclemente/fastrust-api/releases/tag/v0.2.3):

```sh
git clone --branch v0.2.3 https://github.com/pclemente/fastrust-api
cd fastrust-api
cargo dev
```

Open another terminal and ask for three copies, then for zero:

```sh
curl -i localhost:8000/quotes -H 'Content-Type: application/json' -d '{"copies":3}'
curl -i localhost:8000/quotes -H 'Content-Type: application/json' -d '{"copies":0}'
```

Three copies return **200** and `{"total_cents":1350,"currency":"EUR"}`.
Zero returns **422** with `["body","copies"]` in the error. Open `/docs` on the
running server and the same field has a minimum of one. The [migration guide](migration.md)
shows the Python handler beside its Rust equivalent.

## A case the patch caught

In the comparison suite, `GET /v1/labels` declares a form body. Give the query
string and the form a different `name` and you can see which one the handler
reads. FastAPI reads the form. FastRust v0.2.2 read the query even though its
own OpenAPI document described a body. In v0.2.3 both servers use the body's
value, and both return 422 if you send the field only in the query.
The [two requests are in the comparison suite](../conformance/cases.py).
This is a compatibility test for an existing client; for a new search API,
use a query parameter.

I'd like to see that same exercise with a route I didn't write. Take one
endpoint from a service you know, save a success and a rejection, and send
both to the port. Did your existing client work? [Share your endpoint result](https://github.com/pclemente/fastrust-api/issues/new?template=endpoint-port.yml).
An unchanged client is as useful to hear about as a mismatch. A redacted
request and the two responses are enough; you don't need to publish the application.
