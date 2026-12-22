#!/usr/bin/env bash
# Runs gromi-rt's browser half under Node: needs wasm-bindgen-test-runner
# (wasm-bindgen-cli at Cargo.lock's wasm-bindgen version) and Node 22 or later.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build -p gromi-rt --example ws_echo
target_dir=$(cargo metadata --format-version 1 --no-deps | sed -E 's/.*"target_directory":"([^"]*)".*/\1/')
"$target_dir/debug/examples/ws_echo" &
echo_pid=$!
trap 'kill "$echo_pid" 2>/dev/null || true' EXIT

CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner \
  cargo test -p gromi-rt --target wasm32-unknown-unknown --test web
