# Regenerates Content\Data\*.json from the Rust game data (needs the Rust toolchain: https://rustup.rs).
$ErrorActionPreference = "Stop"
$env:DFL_ASSETS = (Resolve-Path (Join-Path $PSScriptRoot "..\..\assets")).Path
Push-Location (Join-Path $PSScriptRoot "export_data")
try { cargo run --release -- ..\..\Content\Data } finally { Pop-Location }
