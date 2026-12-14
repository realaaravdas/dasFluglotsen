#!/usr/bin/env bash
# Regenerates Content/Data/*.json from the Rust game data (needs the Rust toolchain).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
export DFL_ASSETS="$(cd "$here/../../assets" && pwd)"
cd "$here/export_data" && cargo run --release -- ../../Content/Data
