#!/usr/bin/env bash
# Builds the web viewer into dist/web (or the folder given): put that folder on any web server.
# Needs: rustup target add wasm32-unknown-unknown; cargo install wasm-bindgen-cli --version <the one in Cargo.lock>;
# and, to make the download smaller, wasm-opt (npm i -g binaryen, or WASM_OPT=/path/to/it).
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT="${1:-dist/web}"
cargo build --profile web --target wasm32-unknown-unknown -p cubify --bin cubify
rm -rf "$OUT"; mkdir -p "$OUT"
cp -r tools/web/page/. "$OUT/"
wasm-bindgen --target web --no-typescript --out-dir "$OUT" target/wasm32-unknown-unknown/web/cubify.wasm
OPT="${WASM_OPT:-$(command -v wasm-opt || true)}"
if [ -n "$OPT" ]; then
  # only what every current browser has (--all-features writes files today's browsers refuse)
  "$OPT" -O2 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue "$OUT/cubify_bg.wasm" -o "$OUT/small.wasm" && mv "$OUT/small.wasm" "$OUT/cubify_bg.wasm"
fi
ls -l "$OUT"
