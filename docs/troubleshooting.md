---
description: Find the cause of a Rust handler error, a 422 response or a rejected upload. Check which package and binary the FastRust CLI starts.
---

# Troubleshooting

| Symptom | First check |
| --- | --- |
| Cargo fetched a crate with an unfamiliar API | Run `cargo add fastrust-api@0.4.0 --rename fastrust` in your project. In `Cargo.toml`, check that the `fastrust` dependency includes `package = "fastrust-api"`. See [first steps](tutorial/first-steps.md) for a working example. |
| A derive macro can't find `serde`, `schemars` or `validator` | Add the corresponding dependency to the application manifest, with derives enabled. See [validation](validation.md). |
| The compiler says a function is not a handler | Put the body extractor last. Check that data captured across `.await` is `Send`, especially lock guards. A custom extractor also needs `ApiInput` or an explicitly undocumented argument. |
| Valid JSON gets a 422 | Inspect `detail[].loc`. JSON validity and model validity are different checks. A field of type `u32` won't accept the JSON string `"2"`. |
| An upload returns 413 | Set a route-appropriate body limit on the router and check the ingress or Lambda limit too. A field length constraint does not limit total upload bytes. |
| A JSON request returns 415 | Send `Content-Type: application/json` or a supported JSON media type. `curl -d` alone defaults to a form request. |
| Identity extraction returns 500 | Install the expected verifier type as `Extension(Arc::new(verifier))`. Missing verifier configuration fails closed. |
| Hot reload appears stuck | Read the compiler output. On failure, the watcher keeps the previous binary running. It switches after a successful build. |
| Swagger shows the wrong host or prefix | Align the ingress path and OpenAPI server URL. See [reverse proxy and mounting](advanced.md#a-shared-contract-or-independent-sub-applications). |
| A new field isn't in OpenAPI | Check the **public** input/output type and Serde attributes, then regenerate the contract. Verify whether you are looking at an input or an output component. |
| ReDoc works locally but a WebSocket fails in production | HTTP upgrade support depends on the ingress/runtime. The Lambda sample targets API Gateway HTTP API v2 events, not the separate WebSocket API product. |

For a reproducible issue, include a minimal handler, one request without
credentials, the response and your Rust/framework versions. For a migration
difference, include the result from the Python service too.

## Which application will the CLI start?

In a Cargo project with one binary, run `fastrust dev` to watch it or `fastrust run` to start its release build once. The release command preserves the server's exit code. Arguments after `--` go to the application, for example `fastrust run -- --config ./local.toml` if your application supports that flag.

From a workspace root with more than one matching binary, choose one explicitly:

```sh
fastrust dev --package fastrust-starter --bin starter
fastrust run --package fastrust-starter --bin starter
```

Inside a member the CLI uses that package. At the root it respects Cargo's `workspace.default-members`; `package.default-run` can resolve multiple binaries in a single crate. See the [CLI reference](../crates/fastrust-cli/README.md).
