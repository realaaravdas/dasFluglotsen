$ErrorActionPreference = "Stop"

Write-Host "Building dasFluglotsen Native Desktop Distribution (Release Ultra GPU)..." -ForegroundColor Cyan
cargo build --release --bin das_fluglotsen_desktop
if ($LASTEXITCODE -ne 0) { throw "cargo build failed (exit $LASTEXITCODE)" }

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
- Local disk autosave every 10 s (%APPDATA%\dasFluglotsen\save.dfl) + DFL1 save codes

Controls:
  Mouse          Look around (hold Alt for a free cursor)
  Click / E      Use what the crosshair is on
  WASD           Walk the cab (Shift: brisk walk)
  Tab            Open / close the ATC computer
  B              Camera drone      H  Ask a colleague to cover
  M              Mute audio        Esc  Pause menu (settings, save, exit)
  F11            Fullscreen

Settings, saves and crash.log: %APPDATA%\dasFluglotsen\
"@ | Set-Content -Path (Join-Path $outDir "README.txt") -Encoding UTF8

Write-Host "Desktop build complete! Output in .\dist-desktop\das_fluglotsen_desktop.exe" -ForegroundColor Green
