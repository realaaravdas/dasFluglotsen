#!/usr/bin/env bash
# Regenerates unreal/Tools/coretests/tests/fixtures/*.json from the real Rust game code (needs the Rust toolchain).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
export DFL_ASSETS="$(cd "$here/../../assets" && pwd)"
cd "$here/save_fixtures" && cargo run --release -- "$here/coretests/tests/fixtures"
