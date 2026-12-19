#!/usr/bin/env bash
# Build the browser playground into target/site (served by GitHub Pages).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/target/site"
cargo build --manifest-path "$root/web/Cargo.toml" --release --locked --offline \
  --target wasm32-unknown-unknown
rm -rf "$out"
mkdir -p "$out"
cp "$root"/web/site/* "$out/"
cp "$root/web/target/wasm32-unknown-unknown/release/robo_web.wasm" "$out/robo.wasm"
cp -r "$root/examples" "$out/examples"
cp -r "$root/stdlib" "$out/stdlib"
touch "$out/.nojekyll"
echo "site: $out"
