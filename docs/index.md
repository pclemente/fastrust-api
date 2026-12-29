---
description: Build a Rust API from an empty Cargo project. Write a handler, validate a request and try it in the generated OpenAPI docs.
---

# Build an API in Rust

A handler defines an HTTP route. Its argument types tell FastRust API where to
find the inputs; its return type tells clients what comes back. The framework
uses these same types to validate requests and publish OpenAPI 3.1.

**New to the framework?** [Write your first endpoint](tutorial/first-steps.md).
You'll start from an empty project, run it, and send a real request. The next
chapters build a print-order API with validation, documented errors and an HTTP test.

**Migrating from Python?** [Port one FastAPI route](migration.md), then check
the [feature index](feature-index.md) against the parts your clients rely on.

| If the next task is… | Read |
| --- | --- |
| Accept path, query and body parameters together | [Model a request](tutorial/request-models.md) |
| Work out why a client got a 422 | [Return useful errors](tutorial/responses.md) |
| Give an MCP client a stock lookup | [Expose one function as a tool](mcp.md) |
| Save and read data | [Persist a resource with SQLx](tutorial/database.md) |
| Authenticate a caller or require a scope | [Security](security.md) |
| Handle a file upload, stream events or open a WebSocket | [Transport playground](https://github.com/pclemente/fastrust-api/tree/main/examples/transports) |
| Run on a server, in a container, or in a serverless function | [Deploy your API](deployment.md) |
| Look up an attribute, method or type | [Endpoint reference](endpoints.md) or [Rust API reference](https://pclemente.github.io/fastrust-api/rust/fastrust/) |

The [sample HTTP reference](https://pclemente.github.io/fastrust-api/reference.html)
describes calls a client can make. The [Rust reference](https://pclemente.github.io/fastrust-api/rust/fastrust/)
describes what an application can import. The guides below explain how to put them together.

FastRust API is independent. The development experience is inspired by
[FastAPI](https://fastapi.tiangolo.com/), created by [Sebastián Ramírez](https://github.com/tiangolo).
