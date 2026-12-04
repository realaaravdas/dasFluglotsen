$ErrorActionPreference = "Stop"

Write-Host "Building dasFluglotsen WASM..." -ForegroundColor Cyan
cargo build --target wasm32-unknown-unknown --release

if (Test-Path "dist") {
    Remove-Item -Recurse -Force "dist"
}
New-Item -ItemType Directory -Force -Path "dist\pkg" | Out-Null

Write-Host "Running wasm-bindgen..." -ForegroundColor Cyan
wasm-bindgen `
    --target web `
    --out-dir "dist\pkg" `
    --no-typescript `
    "target\wasm32-unknown-unknown\release\das_fluglotsen.wasm"

Write-Host "Copying static web assets..." -ForegroundColor Cyan
Copy-Item -Recurse -Force "web\*" "dist\"

Write-Host "Build complete! Output in .\dist\" -ForegroundColor Green
