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

Open `http://127.0.0.1:8080/fastrust-api/guide/` for the manual and
`http://127.0.0.1:8080/fastrust-api/compare/` for the side-by-side responses.
The site also includes the Rust API reference, sample HTTP reference and downloadable contract.
[Verification guide](docs/verification.md).

## Choosing a release version

Use the smallest version change that describes what people using the framework
will see. Publish one GitHub release per version. The framework, macros, CLI
and deployment artifacts share the same tag across every environment. Use
platform and architecture names only to identify files within that release.

| Change since the last release | Version to bump |
| --- | --- |
| Documentation, an example, or a fix that preserves the public Rust and HTTP contracts | Patch, e.g. `0.2.0 → 0.2.1` |
| A new public feature, such as an extractor or a CLI command | Minor, e.g. `0.2.1 → 0.3.0` |
| A breaking change to a public Rust interface, CLI behavior, or wire contract | Before 1.0, bump the minor version and include migration notes. From 1.0 onward, bump the major version. |

For a release, update the workspace version, the framework's macro dependency,
both Cargo lockfiles and the Git tags in the install instructions. Refresh
[the recorded print jobs](conformance/README.md#the-public-comparison) against
both servers and review the version numbers and responses. Leave the
starter's OpenAPI `info.version` alone unless its own API changes. Once CI passes
on the release commit, create a new annotated `vX.Y.Z` tag there and publish a
GitHub release with the starter's `docs/openapi.json`. Publishing starts the
[workflow](.github/workflows/release.yml) that tests and attaches the Linux
binaries and Lambda packages. Never move an existing release tag.

The three public Cargo packages use the same version as the GitHub release.
From the clean, tagged checkout, verify the actual archives together:

```sh
cargo publish --dry-run --locked -p fastrust-macros -p fastrust-api -p fastrust-cli
```

To publish that version to crates.io, a maintainer with a verified crates.io
email can run the same command without `--dry-run`. Cargo publishes workspace
dependencies in order. Verify that all three version pages are live before
updating the registry install commands in the README, website and guide.
Try the commands in an empty Cargo project outside the workspace.
