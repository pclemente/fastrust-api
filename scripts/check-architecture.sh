#!/usr/bin/env bash
# Run from the workspace root. Check Cargo's resolved graph, including build
# dependencies and target-specific edges, without unifying unrelated features.
set -euo pipefail

check_graph() {
    local label=$1 forbidden=$2 graph matches
    shift 2
    graph=$(cargo tree --locked --target all --edges normal,build --prefix none --format '{p}' "$@")
    if matches=$(grep -E "^($forbidden) v[0-9]" <<<"$graph" | sort -u); then
        printf '%s pulled in a dependency outside its boundary:\n%s\n' "$label" "$matches" >&2
        return 1
    fi
}

roots=$(cargo tree --locked --depth 0 --prefix none --format '{p}' | awk 'NF {print $1}' | sort -u)
if [[ "$roots" != $'fastrust-api\nfastrust-macros' ]]; then
    printf 'Unexpected default workspace members:\n%s\n' "$roots" >&2
    exit 1
fi

# These applications, adapters, and bindings have no role in the shipping
# crate graphs. Multipart and WebSockets are supported only when requested.
examples='fastrust-(conformance|guide|identity|interop|posts|transports)|sqlx(-[^ ]+)?|jsonwebtoken|async-graphql(-[^ ]+)?|opentelemetry(_sdk|-[^ ]+)?'
bindings='pyo3(-[^ ]+)?|cpython|python[0-9]*-sys|go-sys'
aws='lambda_http|lambda_runtime(_api_client)?'
optional='multer|tungstenite|tokio-tungstenite'
base="$examples|$bindings|$optional"
check_graph 'Framework' "$base|$aws|fastrust-(cli|starter)" -p fastrust-api
check_graph 'HTTP starter' "$base|$aws|fastrust-cli" -p fastrust-starter
check_graph 'Lambda bootstrap' "$base|fastrust-cli" -p fastrust-starter --features lambda
check_graph 'Development CLI' "$base|$aws|fastrust-(api|macros|starter)" -p fastrust-cli

files=$(cargo package --locked --allow-dirty --list -p fastrust-api -p fastrust-macros -p fastrust-cli)
if matches=$(grep -E '\.(go|py)$' <<<"$files"); then
    printf 'Development tools appeared in a distributable crate:\n%s\n' "$matches" >&2
    exit 1
fi
printf '%s\n' 'Default workspace, shipping dependency graphs, and crate file lists verified.'
