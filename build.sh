#!/usr/bin/env bash
set -euo pipefail

echo "Building dasFluglotsen WASM (WebGPU Demo)..."
cargo build --lib --target wasm32-unknown-unknown --release

rm -rf dist
mkdir -p dist/pkg

echo "Running wasm-bindgen..."
wasm-bindgen \
  --target web \
  --out-dir dist/pkg \
  --no-typescript \
  target/wasm32-unknown-unknown/release/das_fluglotsen.wasm

echo "Copying static web assets..."
cp -R web/* dist/

echo "Build complete! Output in ./dist/"
