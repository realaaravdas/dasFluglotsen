$ErrorActionPreference = "Stop"

Write-Host "Building dasFluglotsen Native Desktop Distribution (Release Ultra GPU)..." -ForegroundColor Cyan
cargo build --release --bin das_fluglotsen_desktop

$outDir = Join-Path $PSScriptRoot "dist-desktop"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$exeSrc = Join-Path $PSScriptRoot "target\release\das_fluglotsen_desktop.exe"
$exeDst = Join-Path $outDir "das_fluglotsen_desktop.exe"
Copy-Item -Force $exeSrc $exeDst
Copy-Item -Recurse -Force (Join-Path $PSScriptRoot "assets") (Join-Path $outDir "assets")

@"
dasFluglotsen — Native Desktop Distribution (Ultra GPU Edition)
===============================================================
- Native DX12 / Vulkan / Metal GPU acceleration via wgpu
- 4x MSAA hardware multisampling & 4096x4096 PCF sun shadow maps
- 16x anisotropic filtering & 65,536-instance GPU capacity
- Full Story Mode (7 chapters + Grand Finale) & 28 Freeform Airports
- Local disk autosave (%APPDATA%\dasFluglotsen\save.dfl) + DFL1 save codes

Controls:
  WASD / Arrows  Move inside tower cab
  Left-Drag      Look around
  E              Interact with focused cab object
  Tab            Open / Close STARS+ ATC Computer
  F11            Toggle Borderless Fullscreen
"@ | Set-Content -Path (Join-Path $outDir "README.txt") -Encoding UTF8

Write-Host "Desktop build complete! Output in .\dist-desktop\das_fluglotsen_desktop.exe" -ForegroundColor Green
