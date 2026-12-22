# FastRust CLI

Install the CLI once and check the version from any directory.

```sh
cargo install fastrust-cli --locked
fastrust --version
```

From a Cargo application with one binary, choose a development or release build.

```sh
fastrust dev        # Build in debug mode; rebuild and restart after edits.
fastrust run        # Build in release mode and run once.
```

`dev` watches Rust, manifest, SQL and common web asset files in the workspace. A replacement starts only after a successful build. On a compiler error the last working server stays available. Ctrl+C stops the watcher and its server.

`run` delegates to `cargo run --release` without a watcher. It preserves the server's exit code. On Unix, the release server replaces the launcher and receives signals directly. In a deployment image, you can ship the compiled server on its own; the web framework does not depend on this CLI.

## Which binary runs?

From inside a workspace member, the CLI selects that package. From a workspace root, it uses Cargo's `workspace.default-members`. A single binary is selected automatically; Cargo's `package.default-run` chooses among multiple binaries in one package. If multiple applications still match, the command lists the candidates and exits without building one.

You can supply either selector or both. Everything after `--` is passed to the server as an argument, including flags:

```sh
fastrust dev --package catalog --bin api
fastrust run --package catalog --bin api -- --config ./local.toml
```

The [FastRust API repository](https://github.com/pclemente/fastrust-api) has several runnable examples. Run `cargo dev` at that repository's root to watch its starter service.
