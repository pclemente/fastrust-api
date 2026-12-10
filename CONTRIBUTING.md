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

To edit the developer manual, update the Markdown in `docs/`. Tutorial examples
are checked against their compiled Rust sources; use
`python3 scripts/guide-snippets.py --write` after editing the source. Build locally
with Python 3.12 and Rust on your PATH:

```sh
python3 -m venv /tmp/fastrust-manual
/tmp/fastrust-manual/bin/pip install -r docs-site/requirements.txt
/tmp/fastrust-manual/bin/python scripts/build-site.py _site
/tmp/fastrust-manual/bin/python scripts/test-manual.py _site --serve 8080
```

Open `http://127.0.0.1:8080/fastrust-api/guide/`. The published site includes the searchable
manual, Rust API reference, sample HTTP reference and downloadable contract.
[Verification guide](docs/verification.md).
