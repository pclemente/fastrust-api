# Compare a migration on the wire

The suite runs a small print service in [FastRust API](src/main.rs) and [FastAPI 0.170.5](reference.py). The runner builds the Rust binary, opens two loopback listeners on OS-assigned ports, and sends the same [HTTP cases](cases.py) to each. No cloud account, database, fixture server or external HTTP endpoint is needed.

From the repository root, using Rust from the workspace toolchain and Python 3.12:

```sh
python3 -m venv /tmp/fastrust-conformance
/tmp/fastrust-conformance/bin/pip install -r conformance/requirements.txt
/tmp/fastrust-conformance/bin/python conformance/run.py
```

When updating a migration, change the input and expected output in one place. Each scenario asserts the specified status and, where relevant, the full JSON value, authentication challenge, empty body, redirect destination, or validation error location. Redirects are inspected before following them. The runner also reads each live `/openapi.json` and [checks its client-facing contract](contract.py): operation IDs, tags, parameter sources and defaults, bounds, aliased fields, nested schemas, required fields, request and response media types, response codes, and security schemes. It resolves references using each document's own component names.

## The public comparison

[Compare five print jobs](https://pclemente.github.io/fastrust-api/compare/) without starting either server.
The cases marked `example` in [cases.py](cases.py) supply the request body and media type.
After checking the whole suite, the runner compares both servers’ status codes
and JSON values with [the recording](print-jobs.json). The site formats the
responses for display, so whitespace and key order can differ.

When you bump a version or intentionally change a response, run
`/tmp/fastrust-conformance/bin/python conformance/run.py --record-jobs`
with the pinned dependencies. Review the diff and the explanations in
[the page template](../site/compare.html) together. Keep the examples synthetic.

## Decisions demonstrated by these routes

| Upstream pattern | Tested migration |
| --- | --- |
| Bare Python streaming annotations | Two JSON Lines routes return the same decimals as quoted strings or numbers. The SSE route yields two events. Compare every byte, including record separators, and check each media type and item schema. [Stream representations](../docs/recipes.md#port-a-streaming-generator). |
| An `Annotated` iterator with a Pydantic serializer | `GET /v1/item-ids` and `GET /v1/item-events` send `9007199254740993` as a JSON string. Compare the bytes and the decoded item type in both OpenAPI documents. [Why the quotes matter](../docs/recipes.md#keep-large-ids-intact). |
| A stateless MCP tool | A separate Python MCP client discovers `get_stock` on both servers. It checks the required `item` argument, the structured result `{"available":5}` for paper and an error for missing input. `GET /v1/stock/paper` returns the same object. |
| Header-only requests | An implicit `HEAD /v1/worker/42` keeps the GET headers and skips the body. An explicit `HEAD /v1/labels` returns 204 without parsing the GET form. The runner counts individual methods in `Allow`. |
| Resetting a form | `POST /v1/reset` and `POST /v1/reset-if-empty` return 205 with a single `Content-Length: 0` even if the handler supplied a stale length. |
| Strings in path and query parameters | `GET /v1/schedule/2024-01-01T10:11:12?copies=1` selects an integer. Omitting `copies` keeps the string default `"1"`. A bare date reports a validation error at `["path","when"]`. |
| A request-scoped dependency | `GET /v1/dependency` reads `x-tenant` twice and confirms the value is shared. [Rust lifetime tests](../crates/fastrust/tests/dependency_lifetimes.rs) separately cover streaming, cancellation and concurrency. |
| Repeated query parameters with headers and cookies | `/v1/presses/{id}` preserves the order of `tags`, including duplicates and empty values. Both servers document an optional string array, the required `x-trace` header and the `theme` cookie. [Repeated values](../docs/validation.md#preserve-repeated-values). |
| Public response model | `POST /v1/jobs` accepts a wire alias and input-only `internal_note`; both responses and both response schemas contain only `title` and `copies`. An invalid nested copies count identifies the same list index and field. |
| Named request models | `POST /v1/jobs` rejects positional arrays for a job or a sheet. Both servers return 422 at `["body"]` or `["body","sheets",0]` respectively. |
| Pydantic's `model_fields_set` for a partial update | `PATCH /v1/jobs/{id}` uses `PatchField<String>` in Rust. Missing keeps the example's previous name, null clears it, and a string replaces it. |
| Route-level `dependencies=[Depends(revision)]` | `#[get("/preflight", dependencies = [Header<Revision>])]` validates a header even though the handler does not consume its value. The requirement appears in each spec. |
| A FastAPI synchronous `def` | A synchronous Rust `fn` receives already extracted inputs, then runs on Tokio's blocking pool. Both `/v1/worker/{id}` handlers report that their execution thread differs from the event-loop thread. Rust inputs captured by the blocking job must be owned, `Send` and `'static`. Async handlers continue to run directly. |
| URL-encoded form models | `POST /v1/labels` decodes text and checks its length. `GET /v1/labels?name=query` still reads the body: `name=body` returns `{"name":"body"}`; without a body it returns 422 at `["body","name"]`. Both contracts declare the form as a required request body. |
| Deletion, auth and trailing slashes | The cases assert the absence of a body on 204, a Basic challenge, and a 307 preserving the query on a known route. The Basic endpoint demonstrates parsing a credential, not verifying it. |

Tokio cannot forcibly stop a synchronous function already running in the blocking pool when a client disconnects. Bound expensive work or move long jobs to a queue. A panic from a synchronous handler yields a generic 500; [the runtime test](../crates/fastrust/tests/sync_handlers.rs) covers that boundary, typed rejections, and the next request after a panic.

Two cases expect **different HTTP status codes**. For the quoted count, the FastAPI handler returns 201 and the Rust handler returns 422. For a request with `text/plain`, the FastAPI handler returns 422 and the Rust handler returns 415. A shared status can still hide a difference in the response. For example, when a sheet asks for 101 copies, both servers return 422 and identify the field, but only FastAPI returns the rejected value.

These are executable checks for the selected contracts, not a claim of compatibility across the entire FastAPI API surface. They do not require identical prose for validation errors, identical schema component names, or identical framework-generated headers.

## Refresh the recorded Python cases

The Rust input tests replay [checked-in JSON fixtures](../crates/fastrust/tests/fixtures/input-oracle). To refresh the fixtures against the pinned FastAPI and Pydantic versions, use the Python environment from the commands above, from the repository root:

```sh
/tmp/fastrust-conformance/bin/python conformance/oracles/inputs.py
/tmp/fastrust-conformance/bin/python conformance/oracles/coercion.py
git diff -- crates/fastrust/tests/fixtures/input-oracle
```

These scripts record FastAPI's behavior; they do not generate Rust code. Building the framework and running its Rust tests require neither script.
