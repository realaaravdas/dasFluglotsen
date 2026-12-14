# dasFluglotsen - Unreal Engine port

First-person air traffic controller game. This folder is the Unreal Engine 5 project; the original Rust/`wgpu`
game stays in the repo root as the reference implementation while the port catches up.

Status: **scaffold + data layer only** (no map, no gameplay yet). See `PORTING.md` for the plan.

## One-time setup (Windows)

1. Unreal Engine 5.9 (Epic Games Launcher) and Visual Studio 2022 with *Game development with C++*.
   In the VS Installer make sure these components are ticked: MSVC v143 (latest), Windows 11 SDK, .NET Framework 4.8 SDK.
2. Git LFS: run `git lfs install` once. (Already installed? That's all.)
3. Get the branch:
   ```powershell
   git fetch origin
   git checkout claude/ecstatic-darwin-jjkzxu
   git lfs pull
   ```
4. Copy the raw assets in (gitignored, ~400 MB): `powershell -File unreal\Tools\sync_assets.ps1`
5. Right-click `unreal\DasFluglotsen.uproject` -> **Generate Visual Studio project files**.
   If it asks which engine, pick 5.9. (If the engine isn't listed, right-click -> *Switch Unreal Engine version*.)
6. Open `DasFluglotsen.sln`, set configuration **Development Editor**, platform **Win64**, build, then run.
   First build is slow (shaders). Send me any compile errors verbatim - this code was written without compiling.

## Check that the data layer works

Editor: *Tools -> Session Frontend -> Automation -> DasFluglotsen.Data*, run `LoadTablesAndAirports`.
Expected: 28 airports, 64 airlines, 10 aircraft types, every airport has a taxi graph.

Or headless:
```powershell
& "C:\Program Files\Epic Games\UE_5.9\Engine\Binaries\Win64\UnrealEditor-Cmd.exe" "$PWD\unreal\DasFluglotsen.uproject" `
  -ExecCmds="Automation RunTests DasFluglotsen.Data; Quit" -unattended -nullrhi
```

## Regenerating the data

`Content/Data/*.json` is generated from the Rust data modules (needs Rust): `unreal\Tools\export_data.ps1`.
Re-run it whenever the Rust airport/airline data changes.
