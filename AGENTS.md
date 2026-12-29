# Working on FastRust API

Start with a wire example: give the method, URL, body, status, and response JSON
you expect. An agent working on an endpoint should be able to prove that
example with an HTTP test and point to the matching OpenAPI operation.

- Keep extractors, models, and handlers concrete. Use an ordinary async
  function until there is a real reason to introduce a trait. Prefer borrowing
  during computation; own data that crosses a task or request boundary.
- Parse incoming data once. Put field rules on the model and return a public
  response struct. Keep database rows and credentials out of the public type.
- Share a connection pool or client with an Extension. Never hold a synchronous
  lock across an await. Use a bounded channel or queue for expensive work.
- Use English route segments and query names. Document extra status codes at
  the handler. Cover a successful request and at least one rejection together.
- For an MCP tool, start with its name, arguments and structured result.
  Keep HTTP and tool adapters small and share the underlying function.
  Test discovery, a successful call and an invalid argument. HTTP guards
  only protect their routes. See [the inventory example](docs/mcp.md).
- Use Result for runtime failures. A bad application configuration can fail at
  startup with a useful error; an ordinary bad request must never panic.
- Keep optional transports and development tools out of the default server
  dependency tree. Do not introduce a dependency to save a few clear lines
  without explaining the tradeoff.
- Keep executable FastAPI/Pydantic comparisons and fixture generators under
  `conformance/`, and benchmark clients under `benchmarks/`. Core tests may
  replay their recorded data; building and serving an API must not require
  those tools. See [architecture](docs/architecture.md).
- Keep changes local. Do not redesign the macro or add an ORM because a single
  example needs another field. Avoid unsafe code.
- For starter contract changes, run `cargo contract > docs/openapi.json` and
  inspect the diff for renamed fields, new required inputs, and status codes.
  Do not edit the generated JSON by hand.
- For a FastAPI compatibility claim, add a request and expected outcome to
  [the comparison suite](conformance/README.md). If the frameworks disagree
  by design, state which client behavior changes in the migration guide.
- Use a patch version for small releases: documentation, example updates and
  compatible fixes. See [choosing a release version](CONTRIBUTING.md#choosing-a-release-version).

Before handing over a change:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo test -p fastrust-api --no-default-features --locked
cargo test -p fastrust-api --no-default-features --features mcp --test mcp --locked
```
