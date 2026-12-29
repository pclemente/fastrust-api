---
description: Connect a Rust API to SQLite with SQLx. Create a post, increment its likes with one SQL statement and read the result back.
---

# Persist a resource with SQLx

The previous example calculates a price without retaining anything. When a
request changes data, return only after the write has completed. This example
uses a posts feed with three operations and a real SQLite database. Stop the
tutorial server first, then run this from the framework checkout:

```sh
cargo run -p fastrust-posts
```

From a second terminal, create a post:

```sh
curl -i localhost:8000/v1/posts -H 'Content-Type: application/json' \
  -d '{"title":"Opening night","author":"Ada"}'
```

Expect `201 Created`. The JSON includes an integer `id` and `likes: 0`.
Copy the returned ID into the next command (here it is `1`):

```sh
curl -s -X POST localhost:8000/v1/posts/1/likes
curl -s 'localhost:8000/v1/posts?limit=1&offset=0'
```

The increment is one SQL statement. A missing post returns 404. Page size is
validated before running the query. The default database is a file in the
working directory; set `DATABASE_URL` to choose another SQLite file.

Open the [connection and handler code](../../examples/posts/src/lib.rs).
`connect` opens the pool once, `Extension(pool)` makes it available to
handlers, and placeholders bind customer data as query parameters. The example
initializes one table on startup for convenience. For a production service,
run versioned schema migrations as a deployment step.

```sh
cargo test --locked -p fastrust-posts
```

The [HTTP test](../../examples/posts/tests/api.rs) uses an isolated in-memory
SQLite database. Its single-connection pool matters: separate SQLite in-memory
connections normally see separate databases. For multiple application
replicas, choose a shared external database. See [deployment](../deployment.md).
