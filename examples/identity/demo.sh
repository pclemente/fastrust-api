#!/bin/sh
# Single-machine smoke test. Only ephemeral, loopback demo credentials are used.
set -eu
cd "$(dirname "$0")/../.."
umask 077
work=$(mktemp -d)
pid=
cleanup() {
  if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; fi
  rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

# Build the server before the readiness timeout starts. Let Cargo resolve both
# executables so the demo respects custom target directories.
cargo build --locked -p fastrust-identity --bin fastrust-identity
cargo run --quiet --locked -p fastrust-identity --example demo_issuer -- "$work"
JWT_ISSUER=https://issuer.example.invalid JWT_AUDIENCE=reports-api \
JWT_PUBLIC_KEY_FILE="$work/public.pem" LISTEN_ADDR=127.0.0.1:0 \
  cargo run --quiet --locked -p fastrust-identity --bin fastrust-identity 2>"$work/server.log" &
pid=$!
tries=0
while :; do
  base=$(awk '/^Reports API: / { print $3; exit }' "$work/server.log")
  [ -z "$base" ] || break
  if ! kill -0 "$pid" 2>/dev/null || [ "$tries" -ge 100 ]; then cat "$work/server.log" >&2; exit 1; fi
  tries=$((tries + 1))
  sleep 0.1
done

probe() {
  expected=$1 method=$2 path=$3
  shift 3
  status=$(curl -sS --max-time 5 -o "$work/response" -w '%{http_code}' -X "$method" "$@" "$base$path")
  printf '%s %s -> %s ' "$method" "$path" "$status"
  cat "$work/response"; printf '\n'
  [ "$status" = "$expected" ]
}
probe 200 GET /session
probe 401 GET /reports/count
probe 403 POST /reports -H "@$work/read.header"
probe 201 POST /reports -H "@$work/write.header"
probe 200 GET /reports/count -H "@$work/read.header"
