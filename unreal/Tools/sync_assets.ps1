# Copies the Rust game's raw assets into unreal\Content\Raw (gitignored) so Unreal can stage/import them.
$ErrorActionPreference = "Stop"
$src = Join-Path $PSScriptRoot "..\..\assets"
$dst = Join-Path $PSScriptRoot "..\Content\Raw"
New-Item -ItemType Directory -Force -Path $dst | Out-Null
foreach ($d in "real","audio","models","textures","globe") {
    $target = Join-Path $dst $d
    if (Test-Path $target) { Remove-Item -Recurse -Force $target }
    Copy-Item -Recurse -Force (Join-Path $src $d) $target
}
Write-Host "Synced assets -> $dst" -ForegroundColor Green
