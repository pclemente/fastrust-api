# FastRust development command

Run `fastrust dev --package <cargo-package> --bin <binary>` from a Cargo
workspace. It builds the binary, starts it, and watches the workspace. Successful
builds replace the server. On a compiler error the last working process stays
available. Pass server arguments after `--`. Ctrl+C stops the watcher and server.

For the [FastRust starter](https://github.com/pclemente/fastrust-api), run
`cargo dev` from the checkout. The watcher is a development dependency and is
not part of the production web server.
