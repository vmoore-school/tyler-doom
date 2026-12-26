#!/bin/sh
# Build the browser version into dist/ (a static site).
#   tools/build_web.sh           build
#   tools/build_web.sh --serve   build, then serve it at http://localhost:8000
set -e
cd "$(dirname "$0")/.."
target=wasm32-unknown-unknown
cargo build --release -p tylerdoom-web --target $target
mkdir -p dist
cp web/index.html web/main.js dist/
cp "${CARGO_TARGET_DIR:-target}/$target/release/tylerdoom_web.wasm" dist/tylerdoom.wasm
if command -v wasm-opt >/dev/null; then # optional: a bit smaller and faster
    wasm-opt -O3 --all-features dist/tylerdoom.wasm -o dist/tylerdoom.wasm
fi
echo "built dist/ ($(du -h dist/tylerdoom.wasm | cut -f1) of wasm)"
if [ "$1" = --serve ]; then
    echo "http://localhost:8000"
    exec python3 -m http.server -d dist 8000
fi
