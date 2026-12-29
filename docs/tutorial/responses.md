---
description: Return a typed 404 for an unknown print, handle invalid input with a 422 and document both responses for API clients.
---

# Return useful errors

The [quote handler](request-models.md) has three public outcomes:

| Request | Status | Body or error location |
| --- | --- | --- |
| Two copies of print 1, rush delivery | 200 | `{"print_id":1,"total_cents":1100}` |
| Two copies of unknown print 99 | 404 | `{"detail":{"print_id":99}}` |
| Zero copies of a known print | 422 | `detail[0].loc == ["body","copies"]` |

A missing print is a domain decision. The handler returns
`HttpError::with_detail(StatusCode::NOT_FOUND, UnknownPrint { print_id: id })`.
Declare that response with `responses = [(404, HttpError<UnknownPrint>)]` so an
SDK can discover the **shape** of the error, including the ID. To return a
simple string detail, use `HttpError::new(status, "Print not found")`.

Try the two failures against the running tutorial:

```sh
curl -i localhost:8000/prints/99/quote -H 'Content-Type: application/json' -d '{"copies":2}'
curl -i localhost:8000/prints/1/quote -H 'Content-Type: application/json' -d '{"copies":0}'
```

The second error occurs before the handler runs. Read the error location from
left to right: `body` means the JSON body; `copies` names the field. Clients
should use status and field locations rather than parsing English messages.

Validation of a **response** is a separate choice. `Json<T>` serializes the
declared output; `ValidatedJson<T>` runs its field rules too. A broken server
response is a server fault (500), not a client fault (422).
See [model validation](../validation.md) for optional bodies and partial updates.

Continue to [Test the HTTP contract](testing.md).
