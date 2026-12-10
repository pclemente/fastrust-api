# Contributing

Clone the repository and run `cargo test --workspace --all-features --locked`.
The toolchain is pinned in `rust-toolchain.toml`. `cargo dev` starts the local
print shop example and rebuilds it as you edit.

For an API change, start with one HTTP request. Include what happens today,
what should happen, and which part of the OpenAPI document changes. A failing
test or a short curl command is a useful place to start a discussion. For a
performance change, include the workload, build profile and measurements.

The framework lives in `crates/fastrust`. Endpoint syntax lives in
`crates/fastrust-macros`. The development server lives in `crates/fastrust-cli`.
Applications in `examples/` consume the same public API as a downstream crate.
See [AGENTS.md](AGENTS.md) for Rust conventions and pre-commit checks.
