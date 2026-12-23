#!/usr/bin/env bash
# The web client as a folder a static server can hold: dx's bundle, plus what makes
# it installable. web-bundle.sh [output folder], default target/web.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
out=${1:-$root/target/web}

(cd "$root/client" && dx bundle --web --release --no-default-features --features web)

found=$(find "$root/target/dx" -type d -name public -path '*release/web*')
if [ "$(printf '%s\n' "$found" | grep -c .)" -ne 1 ]; then
  echo "expected one bundled web folder, found: ${found:-none}" >&2
  exit 1
fi

mkdir -p "$out"
cp -R "$found/." "$out/"
cp "$root/client/web/manifest.webmanifest" "$root/client/web/icon-192.png" "$root/client/web/icon-512.png" "$out/"

# dx writes index.html; the manifest link is added to what it wrote, not kept as a second copy of it.
head='<link rel="manifest" href="manifest.webmanifest"><meta name="theme-color" content="#1C1220"><link rel="icon" type="image/png" href="icon-192.png"><link rel="apple-touch-icon" href="icon-192.png">'
grep -q '</head>' "$out/index.html" || { echo "index.html has no </head> to add the manifest before" >&2; exit 1; }
grep -q 'rel="manifest"' "$out/index.html" || sed -i.bak "s|</head>|$head</head>|" "$out/index.html"
[ ! -e "$out/index.html.bak" ] || unlink "$out/index.html.bak"

wasm=$(find "$out" -name '*.wasm' | head -1)
echo "page: $out"
echo "wasm: $(wc -c < "$wasm") bytes, $(gzip -9 -c "$wasm" | wc -c) gzipped"
