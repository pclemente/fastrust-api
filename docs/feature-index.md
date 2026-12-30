---
description: Find the Rust equivalent of a FastAPI tutorial or advanced guide chapter, with links to working examples and known differences.
---

# FastAPI feature index

This index accounts for every Markdown chapter in FastAPI’s tutorial, advanced guide, how-to and deployment directories at [FastAPI 0.170.5](https://github.com/fastapi/fastapi/tree/0.170.5/docs/en/docs). Each row explains how to approach a task in Rust. The [black-box suite](../conformance/README.md) separately records the wire contracts tested against a pinned FastAPI server.

**Framework**: a FastRust API directly supports the task. **Integration**: use the named Rust library or runtime alongside it. **Different**: port the contract explicitly. **Outside scope**: Python runtime or hosted product. **Guide**: a navigation or operational topic rather than a runtime capability.

## Tutorial

| FastAPI chapter | Support | Rust equivalent and boundary |
| --- | --- | --- |
| [background tasks](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/background-tasks.md) | Framework | [Inject BackgroundTasks across dependencies and handlers; short tasks are discarded on cancellation and must not be relied on after a Lambda invocation.](scoped-dependencies.md#queue-several-short-tasks-after-a-response) |
| [bigger applications](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/bigger-applications.md) | Framework | [Group routes and apply dependencies to an app, group or operation.](scoped-dependencies.md) |
| [body](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/body.md) | Framework | [Use Serde, Schemars and validated request models.](validation.md) |
| [body fields](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/body-fields.md) | Framework | [Use Serde, Schemars and validated request models.](validation.md) |
| [body multiple params](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/body-multiple-params.md) | Different | [Combine path/query/body directly; represent multiple named JSON body inputs with one envelope struct.](tutorial/request-models.md) |
| [body nested models](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/body-nested-models.md) | Framework | [Use Serde, Schemars and validated request models.](validation.md) |
| [body updates](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/body-updates.md) | Framework | [PatchField distinguishes absence, null and a replacement value.](validation.md#partial-updates) |
| [cookie param models](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/cookie-param-models.md) | Framework | [Extract a typed model; explicitly rename hyphenated header fields.](endpoints.md) |
| [cookie params](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/cookie-params.md) | Framework | [Extract a typed model; explicitly rename hyphenated header fields.](endpoints.md) |
| [cors](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/cors.md) | Integration | [Install Tower middleware on the finished axum router.](advanced.md) |
| [debugging](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/debugging.md) | Integration | [Use Rust compiler diagnostics, your debugger and scoped tracing.](troubleshooting.md) |
| [dependencies / classes as dependencies](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/dependencies/classes-as-dependencies.md) | Framework | [Extract typed dependencies; Depends caches successful results and supports test overrides.](recipes.md) |
| [dependencies / dependencies in path operation decorators](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/dependencies/dependencies-in-path-operation-decorators.md) | Framework | [Group routes and apply dependencies to an app, group or operation.](scoped-dependencies.md) |
| [dependencies / dependencies with yield](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/dependencies/dependencies-with-yield.md) | Different | [Use owned request resources and Rust drop semantics; await fallible async finalization explicitly.](scoped-dependencies.md) |
| [dependencies / global dependencies](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/dependencies/global-dependencies.md) | Framework | [Group routes and apply dependencies to an app, group or operation.](scoped-dependencies.md) |
| [dependencies / index](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/dependencies/index.md) | Framework | [Extract typed dependencies; Depends caches successful results and supports test overrides.](recipes.md) |
| [dependencies / sub dependencies](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/dependencies/sub-dependencies.md) | Framework | [Extract typed dependencies; Depends caches successful results and supports test overrides.](recipes.md) |
| [encoder](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/encoder.md) | Integration | [Use Serde serialization, enums and separate public output structs.](validation.md) |
| [extra data types](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/extra-data-types.md) | Framework | [Enable model-types for UUID, date/time and URL; choose specific types for additional representations.](validation.md#dates-ids-and-urls) |
| [extra models](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/extra-models.md) | Integration | [Use Serde serialization, enums and separate public output structs.](validation.md) |
| [first steps](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/first-steps.md) | Framework | [Start a typed server and try an endpoint in Swagger UI.](tutorial/first-steps.md) |
| [frontend](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/frontend.md) | Integration | [Use the static playground or call the API from a separate frontend with CORS configured.](https://pclemente.github.io/fastrust-api/guide/transports/) |
| [handling errors](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/handling-errors.md) | Framework | [Return structured detail and headers; configure a typed validation error response.](tutorial/responses.md) |
| [header param models](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/header-param-models.md) | Framework | [Extract a typed model; explicitly rename hyphenated header fields.](endpoints.md) |
| [header params](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/header-params.md) | Framework | [Extract a typed model; explicitly rename hyphenated header fields.](endpoints.md) |
| [index](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/index.md) | Framework | [Start a typed server and try an endpoint in Swagger UI.](tutorial/first-steps.md) |
| [mcp](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/mcp.md) | Framework | [Register a typed tool over stateless Streamable HTTP.](mcp.md) Tools use the optional Rust MCP SDK. |
| [metadata](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/metadata.md) | Framework | [Use handler metadata, Schemars field attributes and operation/document customization.](endpoints.md) |
| [middleware](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/middleware.md) | Integration | [Install Tower middleware on the finished axum router.](advanced.md) |
| [path operation configuration](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/path-operation-configuration.md) | Framework | [Use handler metadata, Schemars field attributes and operation/document customization.](endpoints.md) |
| [path params](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/path-params.md) | Framework | [Select Path/Query, or a validated model for numeric and string rules.](tutorial/request-models.md) |
| [path params numeric validations](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/path-params-numeric-validations.md) | Framework | [Select Path/Query, or a validated model for numeric and string rules.](tutorial/request-models.md) |
| [query param models](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/query-param-models.md) | Framework | [Extract a typed model; explicitly rename hyphenated header fields.](endpoints.md) |
| [query params](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/query-params.md) | Framework | [Select Path/Query, or a validated model for numeric and string rules.](tutorial/request-models.md) |
| [query params str validations](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/query-params-str-validations.md) | Framework | [Select Path/Query, or a validated model for numeric and string rules.](tutorial/request-models.md) |
| [request files](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/request-files.md) | Framework | [Use form extractors or multipart field models; stream larger uploads.](validation.md) |
| [request form models](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/request-form-models.md) | Framework | [Use form extractors or multipart field models; stream larger uploads.](validation.md) |
| [request forms](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/request-forms.md) | Framework | [Use form extractors or multipart field models; stream larger uploads.](validation.md) |
| [request forms and files](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/request-forms-and-files.md) | Framework | [Use form extractors or multipart field models; stream larger uploads.](validation.md) |
| [response model](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/response-model.md) | Different | [Typed output controls visible fields; optional output validation. Dynamic Pydantic include/exclude filters require a Rust model or serialization policy.](validation.md) |
| [response status code](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/response-status-code.md) | Framework | [Declare default and alternate status codes on the operation.](endpoints.md) |
| [schema extra example](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/schema-extra-example.md) | Framework | [Use handler metadata, Schemars field attributes and operation/document customization.](endpoints.md) |
| [security / first steps](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/security/first-steps.md) | Framework | [Credential extractors, verifiers, typed scopes and token-request forms.](security.md) |
| [security / get current user](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/security/get-current-user.md) | Framework | [Credential extractors, verifiers, typed scopes and token-request forms.](security.md) |
| [security / index](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/security/index.md) | Framework | [Credential extractors, verifiers, typed scopes and token-request forms.](security.md) |
| [security / oauth2 jwt](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/security/oauth2-jwt.md) | Integration | [Validate a signed JWT with a configured verifier; choose an identity provider or implement its responsibilities separately.](jwt.md) |
| [security / simple oauth2](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/security/simple-oauth2.md) | Framework | [Credential extractors, verifiers, typed scopes and token-request forms.](security.md) |
| [server sent events](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/server-sent-events.md) | Integration | [Stream typed axum SSE events and inspect them in the playground.](https://pclemente.github.io/fastrust-api/guide/transports/) |
| [sql databases](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/sql-databases.md) | Integration | [SQLx example and isolated SQLite wire tests. The framework imposes no ORM.](tutorial/database.md) |
| [static files](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/static-files.md) | Integration | [Mount a Tower file service on the underlying router.](advanced.md) |
| [stream json lines](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/stream-json-lines.md) | Framework | [The optional JsonLines response serializes one record at a time.](recipes.md) |
| [testing](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/tutorial/testing.md) | Framework | [Send requests with Tower; exercise a live socket for upgrades.](tutorial/testing.md) |

## Advanced guide

| FastAPI chapter | Support | Rust equivalent and boundary |
| --- | --- | --- |
| [additional responses](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/additional-responses.md) | Framework | [Document alternate responses and return explicit statuses when the outcome is dynamic.](endpoints.md) |
| [additional status codes](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/additional-status-codes.md) | Framework | [Document alternate responses and return explicit statuses when the outcome is dynamic.](endpoints.md) |
| [advanced dependencies](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/advanced-dependencies.md) | Different | [Typed extractors replace callable dependency instances; lifecycle follows owned Rust values.](scoped-dependencies.md) |
| [advanced python types](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/advanced-python-types.md) | Different | [Use Rust structs/enums, Option and newtypes instead of Python runtime typing.](validation.md) |
| [async tests](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/async-tests.md) | Integration | [Tokio HTTP tests and a real WebSocket handshake and message round-trip.](https://pclemente.github.io/fastrust-api/guide/transports/) |
| [behind a proxy](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/behind-a-proxy.md) | Integration | [Separate the public OpenAPI server URL from router prefix mounting.](advanced.md) |
| [custom response](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/custom-response.md) | Integration | [Use explicit public outputs, IntoResponse, HeaderMap, cookie serialization and Tower file services.](http-responses.md) |
| [dataclasses](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/dataclasses.md) | Different | [Use Rust structs/enums, Option and newtypes instead of Python runtime typing.](validation.md) |
| [generate clients](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/generate-clients.md) | Integration | [Export a real specification and generate an independent client.](advanced.md#generate-a-client-from-the-contract) |
| [index](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/index.md) | Guide | [Advanced application patterns and integrations.](advanced.md) |
| [json base64 bytes](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/json-base64-bytes.md) | Framework | [Base64Bytes emits padded URL-safe JSON strings and describes their format.](http-responses.md) |
| [lifespan](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/lifespan.md) | Framework | [Start, serve, drain, then clean up. The lifespan tests cover failure and an in-flight request.](advanced.md) |
| [middleware](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/middleware.md) | Integration | [Install Tower layers or use a Rust HTML template engine.](advanced.md) |
| [openapi callbacks](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/openapi-callbacks.md) | Framework | [Annotate operations and outbound events. Delivering a callback is application work.](advanced.md) |
| [openapi webhooks](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/openapi-webhooks.md) | Framework | [Annotate operations and outbound events. Delivering a callback is application work.](advanced.md) |
| [opentelemetry](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/opentelemetry.md) | Integration | [Attach a tracing subscriber and exporter in the host application. No built-in OTLP collector.](observability.md) |
| [path operation advanced configuration](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/path-operation-advanced-configuration.md) | Framework | [Annotate operations and outbound events. Delivering a callback is application work.](advanced.md) |
| [request body limits](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/request-body-limits.md) | Integration | [Bound incoming body sizes; use streaming reads and responses for large data.](https://pclemente.github.io/fastrust-api/guide/transports/) |
| [response change status code](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/response-change-status-code.md) | Framework | [Document alternate responses and return explicit statuses when the outcome is dynamic.](endpoints.md) |
| [response cookies](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/response-cookies.md) | Integration | [Use explicit public outputs, IntoResponse, HeaderMap, cookie serialization and Tower file services.](http-responses.md) |
| [response directly](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/response-directly.md) | Integration | [Use explicit public outputs, IntoResponse, HeaderMap, cookie serialization and Tower file services.](http-responses.md) |
| [response headers](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/response-headers.md) | Integration | [Use explicit public outputs, IntoResponse, HeaderMap, cookie serialization and Tower file services.](http-responses.md) |
| [security / http basic auth](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/security/http-basic-auth.md) | Framework | [HTTP Basic parsing, verified identities and required OAuth2 scopes.](security.md) |
| [security / index](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/security/index.md) | Framework | [HTTP Basic parsing, verified identities and required OAuth2 scopes.](security.md) |
| [security / oauth2 scopes](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/security/oauth2-scopes.md) | Framework | [HTTP Basic parsing, verified identities and required OAuth2 scopes.](security.md) |
| [settings](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/settings.md) | Integration | [Parse settings at startup and inject them. No Pydantic Settings interpreter.](recipes.md) |
| [stream data](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/stream-data.md) | Integration | [Bound incoming body sizes; use streaming reads and responses for large data.](https://pclemente.github.io/fastrust-api/guide/transports/) |
| [strict content type](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/strict-content-type.md) | Different | [Documented JSON media-type policy. Wrong media types and validation errors are separate responses.](validation.md) |
| [sub applications](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/sub-applications.md) | Integration | [Separate the public OpenAPI server URL from router prefix mounting.](advanced.md) |
| [templates](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/templates.md) | Integration | [Install Tower layers or use a Rust HTML template engine.](advanced.md) |
| [testing dependencies](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/testing-dependencies.md) | Framework | [Inject typed test replacements on a test router, including nested dependencies.](recipes.md) |
| [testing lifespan](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/testing-lifespan.md) | Framework | [Start, serve, drain, then clean up. The lifespan tests cover failure and an in-flight request.](advanced.md) |
| [testing websockets](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/testing-websockets.md) | Integration | [Tokio HTTP tests and a real WebSocket handshake and message round-trip.](https://pclemente.github.io/fastrust-api/guide/transports/) |
| [using request directly](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/using-request-directly.md) | Integration | [Use axum request/parts extractors for raw HTTP; describe undocumented inputs explicitly.](http-responses.md) |
| [websockets](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/websockets.md) | Integration | [WebSocket upgrade, frame bounds and a runnable browser example.](https://pclemente.github.io/fastrust-api/guide/transports/) |
| [wsgi](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/advanced/wsgi.md) | Outside scope | [Python WSGI applications are not native Rust handlers. Run them as separate services during migration.](compatibility.md) |

## How-to recipes

| FastAPI chapter | Support | Rust equivalent and boundary |
| --- | --- | --- |
| [authentication error status code](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/authentication-error-status-code.md) | Framework | [Return explicit authorization failures and authentication challenges.](security.md) |
| [conditional openapi](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/conditional-openapi.md) | Framework | [Configure or replace docs routes; registry tracks separate input and output models.](api-docs.md) |
| [configure swagger ui](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/configure-swagger-ui.md) | Framework | [Configure or replace docs routes; registry tracks separate input and output models.](api-docs.md) |
| [custom docs ui assets](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/custom-docs-ui-assets.md) | Framework | [Configure or replace docs routes; registry tracks separate input and output models.](api-docs.md) |
| [custom request and route](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/custom-request-and-route.md) | Integration | [Extend a route with guards/metadata; implement an extractor or Tower middleware for custom HTTP behavior.](scoped-dependencies.md) |
| [extending openapi](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/extending-openapi.md) | Framework | [Configure or replace docs routes; registry tracks separate input and output models.](api-docs.md) |
| [general](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/general.md) | Guide | [Start with the problem you want to solve.](index.md) |
| [graphql](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/graphql.md) | Integration | [Mount a separate Rust GraphQL service on axum. FastRust does not generate a GraphQL schema.](observability.md) |
| [index](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/index.md) | Guide | [Start with the problem you want to solve.](index.md) |
| [migrate from pydantic v1 to pydantic v2](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/migrate-from-pydantic-v1-to-pydantic-v2.md) | Outside scope | [Neither Python runtime is executed; port and test the public data contract.](compatibility.md) |
| [separate openapi schemas](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/separate-openapi-schemas.md) | Framework | [Configure or replace docs routes; registry tracks separate input and output models.](api-docs.md) |
| [testing database](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/how-to/testing-database.md) | Integration | [A test-only SQLite pool exercises real statements and persistent HTTP effects.](tutorial/database.md) |

## Deployment

| FastAPI chapter | Support | Rust equivalent and boundary |
| --- | --- | --- |
| [cloud](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/deployment/cloud.md) | Integration | [Run a native server, a scratch container or the Lambda adapter.](deployment.md) |
| [concepts](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/deployment/concepts.md) | Integration | [Run a native server, a scratch container or the Lambda adapter.](deployment.md) |
| [docker](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/deployment/docker.md) | Integration | [Run a native server, a scratch container or the Lambda adapter.](deployment.md) |
| [fastapicloud](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/deployment/fastapicloud.md) | Outside scope | [FastAPI Cloud is an independent hosting product. Choose a server, container, or serverless deployment for your Rust API.](deployment.md) |
| [https](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/deployment/https.md) | Integration | [Terminate TLS at ingress/API Gateway or provide a Rust TLS server.](observability.md) |
| [index](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/deployment/index.md) | Integration | [Run a native server, a scratch container or the Lambda adapter.](deployment.md) |
| [manually](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/deployment/manually.md) | Integration | [Run a native server, a scratch container or the Lambda adapter.](deployment.md) |
| [server workers](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/deployment/server-workers.md) | Different | [Tokio workers and Kubernetes replicas differ from Uvicorn worker processes.](deployment.md) |
| [versions](https://github.com/fastapi/fastapi/blob/0.170.5/docs/en/docs/deployment/versions.md) | Guide | [Pin the Git release tag and Cargo.lock; verify release archive hashes.](release-artifacts.md) |
