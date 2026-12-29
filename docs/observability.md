---
description: Serve GraphQL and a typed HTTP route on one Rust listener. Trace requests to both with OpenTelemetry and keep their API contracts separate.
---

# Mount GraphQL and export HTTP spans

The [library service](../examples/interop/src/lib.rs) serves two separate contracts on one listener: `GET /edition/{id}` is a FastRust route described in OpenAPI, and `POST /graphql` executes an async-graphql schema. An outer axum middleware traces requests to both. The GraphQL and OpenTelemetry crates are dependencies of the example only.

## Run a query

From the repository root:

```sh
cargo run --locked --manifest-path examples/interop/Cargo.toml
```

From a second terminal:

```sh
curl -fsS http://127.0.0.1:3010/graphql \
  -H 'Content-Type: application/json' \
  -H 'traceparent: 00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01' \
  -d '{"query":"{ book { title } }"}'
# {"data":{"book":{"title":"The Left Hand of Darkness"}}}

curl -fsS http://127.0.0.1:3010/edition/12
# 12
```

The first terminal prints a server span for each request using the OpenTelemetry SDK's stdout exporter. The GraphQL span inherits the trace ID from `traceparent`. The REST span uses the route name `GET /edition/{id}`, so requests for different IDs can be grouped in the same chart.

## Decide which limits belong where

The [schema builder](../examples/interop/src/lib.rs) limits a GraphQL operation to depth 4 and complexity 32. The GraphQL route also enforces a 16 KiB HTTP body limit. The service accepts one JSON operation per POST. An overly deep or expensive operation returns GraphQL `errors` with HTTP 200; an oversized body receives HTTP 413 before a resolver runs. When implementing application metrics, count GraphQL errors separately from HTTP failures. Set field-level complexity costs and authorization in your own schema for expensive database lookups or private fields.

`/openapi.json` documents the typed REST routes, not the executable GraphQL schema. Merging the two routers shares the listener and middleware; it does not automatically share authentication between the REST handlers and GraphQL resolvers.

## Trace a service

The [entry point](../examples/interop/src/main.rs) builds a tracer provider with the service name `library` and installs a `tracing-opentelemetry` subscriber. The middleware extracts W3C trace context, starts a server span and records the HTTP method, route template and response status. It does not record arbitrary headers, raw paths, GraphQL documents or bodies. The span covers the request until the handler returns its response; measuring the duration of a streamed body needs an additional body wrapper.

The simple stdout exporter is useful when developing locally. For an application fleet, use an [OTLP exporter](https://docs.rs/opentelemetry-otlp/) pointed at your collector and a batch processor; avoid blocking each request on exporter I/O. Set a service name and deployment environment, sample for the traffic volume, and shut down the provider after draining accepted requests. Choose an ingress policy for untrusted `traceparent` and `tracestate`: remote tracing headers are correlation data, never proof of identity or authorization.

## HTTPS and forwarded headers

The demo binds plain HTTP to loopback. In Kubernetes, terminate TLS at a configured ingress or gateway and forward requests to the private Service. Restrict which workloads can reach the backend directly. Configure TLS and certificate validation on the upstream hop too if the deployment requires encrypted pod traffic.

An ingress should validate the public host and replace client-supplied forwarded headers with values it controls. Trust `Forwarded` or `X-Forwarded-*` only from known proxy hops. In particular, do not build password-reset URLs, redirect targets, authorization decisions or client-IP throttles from unchecked headers. This service does not interpret those headers. Use FastRust's explicit public server URL for OpenAPI and the [mount/prefix recipe](advanced.md) when routing through an ingress.

## Verify the integration

```sh
cargo test --locked --manifest-path examples/interop/Cargo.toml --target-dir target
```

The [test](../examples/interop/tests/http_trace.rs) starts a real TCP listener, sends REST and GraphQL requests, checks the size/depth/complexity limits and inspects spans delivered to the SDK's in-memory exporter, including the parent span ID, trace ID, route and response status. It runs without a cluster, collector, or external identity provider.
