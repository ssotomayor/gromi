#!/usr/bin/env bash
# The web client, linked and run in jsdom against a local gateway and relay: sign-in
# with a typed passphrase, a guild message, a DM. It finds what no compiler does, a
# call that cannot run in a page; it is not a browser and sees nothing visual.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

version=$(awk '$0=="name = \"wasm-bindgen\""{getline; gsub(/"/,"",$3); print $3}' Cargo.lock)
if ! wasm-bindgen --version 2>/dev/null | grep -q " $version\$"; then
  echo "needs wasm-bindgen-cli $version on PATH: cargo install wasm-bindgen-cli --version $version --locked" >&2
  exit 1
fi

cargo build -p gromi --no-default-features --features web --bin Gromi --target wasm32-unknown-unknown
LIVEKIT_BUNDLE_SKIP=1 cargo build -p gromi-server

work=$(mktemp -d)
wasm-bindgen --target web --no-typescript --out-dir "$work/glue" --out-name gromi \
  target/wasm32-unknown-unknown/debug/Gromi.wasm
(cd scripts/test-web-smoke && npm ci --silent)

port=$((19500 + RANDOM % 400))
# The page jsdom serves is this origin, and a gateway refuses any it was not told of.
GROMI_ADDR=127.0.0.1:$port GROMI_QUIC_PORT=0 GROMI_DATA_DIR="$work/data" GROMI_LIVEKIT_AUTOSPAWN=0 \
  GROMI_WEB_ORIGINS=http://localhost:8080 target/debug/gromi-server > "$work/server.log" 2>&1 &
server=$!
trap 'kill $server 2>/dev/null || true' EXIT
for _ in $(seq 50); do
  grep -q "plaintext gateway listening" "$work/server.log" && break
  sleep 0.2
done

node scripts/test-web-smoke/run.mjs "$work/glue" "ws://127.0.0.1:$port" || {
  echo "--- gateway log" >&2
  tail -20 "$work/server.log" >&2
  exit 1
}
