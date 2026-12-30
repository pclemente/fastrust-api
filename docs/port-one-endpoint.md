---
description: Port one FastAPI endpoint to Rust, replay a successful request and a rejection, and see what changed for the client in FastRust API v0.4.0.
---

# Bring one FastAPI endpoint to Rust

The first thing I want to know about a port is whether the old client still
works. I built FastRust API around that question: declare what the route reads
and returns, then use those Rust types to validate requests and generate its
OpenAPI contract. The inspiration is [FastAPI](https://fastapi.tiangolo.com/),
created by [Sebastián Ramírez](https://github.com/tiangolo).

To start without installing anything, [compare five recorded requests](https://pclemente.github.io/fastrust-api/compare/).
Switch between `"5"` and `5` and check which server returns a receipt.

## Try the print shop

With Rust 1.95 or later, start the [v0.4.0 starter](https://github.com/pclemente/fastrust-api/releases/tag/v0.4.0).

```sh
git clone --branch v0.4.0 https://github.com/pclemente/fastrust-api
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

## What happens if a client sends an array?

Try one more request with the same number of copies.

```sh
curl -i localhost:8000/quotes -H 'Content-Type: application/json' -d '[3]'
```

In FastRust v0.2.3 this returned a quote. Serde can deserialize a named
struct from a sequence by assigning each value to a field in order. The
OpenAPI schema says the body must be an object, and a client should be
able to rely on that.

Since v0.3.0 the response is **422** at `["body"]`. If you intend to accept an
array, declare a vector or tuple. A list of objects can still report exactly
which entry failed. For example, the [comparison suite](../conformance/cases.py)
sends these two requests to `POST /v1/jobs` on separate Rust and FastAPI servers.

| JSON body | Result on both servers |
| --- | --- |
| `{"displayName":"Issue 4","sheets":[{"copies":2},{"copies":3}],"internal_note":"draft"}` | 201 with `{"title":"Issue 4","copies":5}` |
| `{"displayName":"Issue 4","sheets":[[3]],"internal_note":"draft"}` | 422 at `["body","sheets",0]` |

## Bring a route of your own

I'd like to see that same exercise with a route I didn't write. Take one
endpoint from a service you know, save a success and a rejection, and send
both to the port. Did your existing client work? [Share your endpoint result](https://github.com/pclemente/fastrust-api/issues/new?template=endpoint-port.yml).
An unchanged client is as useful to hear about as a mismatch. A redacted
request and the two responses are enough. Keep application code and credentials private.
