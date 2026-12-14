# dasFluglotsen - Unreal Engine port

First-person air traffic controller game. This folder is the Unreal Engine 5 project; the original Rust/`wgpu`
game stays in the repo root as the reference implementation while the port catches up.
What must be built is specified in `/FEATURES.md`; how it maps to Unreal is in `PORTING.md`.

**Status: Phase 1 slice** - pick an airport, get real terrain (DEM + land cover), runways, taxiways, aprons, roads and
buildings from the baked OpenStreetMap data, a physically-based sky with the Rust game's sun path, and a free-fly
camera starting in the control tower. No aircraft, UI or sound yet.

---------------------------------------------------------------------------------------------------

## Never used Unreal before? Start here

### A. One-time setup (about 30-60 minutes, mostly waiting)
1. **Unreal Engine 5.9** via the Epic Games Launcher (you have this).
2. **Visual Studio 2022**, workload *Game development with C++*. In the Visual Studio Installer -> Modify, also tick:
   *MSVC v143 (latest)*, *Windows 11 SDK*, *.NET Framework 4.8 SDK*. Unreal compiles our C++ with this.
3. **Git LFS**: `git lfs install` (once).
4. **Get the code** (PowerShell, in the folder where you keep projects):
   ```powershell
   git clone https://github.com/realaaravdas/dasFluglotsen.git      # skip if you already have the repo
   cd dasFluglotsen
   git fetch origin
   git checkout claude/ecstatic-darwin-jjkzxu
   git pull
   git lfs pull
   ```
5. **Copy the airport data into the Unreal project** (about 400 MB, one time, and again whenever `assets/` changes):
   ```powershell
   powershell -ExecutionPolicy Bypass -File unreal\Tools\sync_assets.ps1
   ```

### B. Open the project
1. In File Explorer open the `unreal` folder and **double-click `DasFluglotsen.uproject`**.
2. A box says *"Missing DasFluglotsen Modules ... rebuild now?"* -> **Yes**. This compiles the C++ (first time: 5-15 min).
   - If it says *"could not be compiled"*: right-click the `.uproject` -> **Generate Visual Studio project files**,
     open the generated `DasFluglotsen.sln`, set the top bar to **Development Editor / Win64**, press **Ctrl+Shift+B**,
     and copy the red error lines (the *Error List* / *Output* window) to me.
   - If asked "which engine version", pick **5.9**. If it isn't listed: right-click the `.uproject` -> *Switch Unreal Engine version*.
3. The editor opens. The first start compiles shaders (a progress bar bottom-right; a few minutes, only once).

### C. One-time editor setup (30 seconds)
Top menu **Tools -> Execute Python Script...** -> choose `unreal\Tools\setup_editor.py`.
It creates the material that colours the ground/buildings. (If you skip it or it errors, the game still runs, but unlit.)

### D. Run the game
1. Press the green **Play** button in the toolbar (or **Alt+P**). Click inside the game window once so it captures the mouse.
2. After 5-30 seconds of loading you are floating in the KSFO control tower. Controls:

   | Key | Action |
   |---|---|
   | **W A S D** | fly | 
   | **Mouse** | look |
   | **E / Q** (or **Space / Ctrl**) | up / down |
   | **Mouse wheel** | faster / slower (default 40 m/s) |
   | **Esc** | release the mouse; press **Stop** (red square) to end |

3. The log line `Built KSFO: ... vertices ... in X s` appears in *Window -> Output Log* (filter `LogDfl`).

### E. Pick a different airport or time
- Easiest: close Play, then in the *Place Actors* panel (left) search **Df Airport Actor**, drag it into the level, and in the
  *Details* panel set **Icao** (for example `KJFK`, `EGLL`, `VHHH` - all 28 codes are in `Content/Data/airports_index.json`).
  Do the same with **Df Environment Actor** to set **Time Of Day Hours** (0-24) and **Time Scale** (0 = frozen).
  Press Play. When these actors exist in the level the game mode does not spawn its own.
- Quality knobs on the airport actor: **Terrain Grid** (lower = faster), **Building Radius M**, **Road Radius M**.
- Which airports have real-world geometry: 26 of 28. `EDDI` (Tempelhof) and `VHHX` (Kai Tak) fall back to runways + boxes.

### F. What to send me
Anything red: compile errors, a black/empty screen, the editor crashing, or a screenshot of what you see.
Also useful: the lines containing `LogDfl` from *Window -> Output Log*.

---------------------------------------------------------------------------------------------------

## Check that the data layer works
Editor: *Tools -> Session Frontend -> Automation tab -> DasFluglotsen.Data*, tick it, **Start Tests**.
Expected: 28 airports, 64 airlines, 10 aircraft types, every airport has a taxi graph.

Headless:
```powershell
& "C:\Program Files\Epic Games\UE_5.9\Engine\Binaries\Win64\UnrealEditor-Cmd.exe" "$PWD\unreal\DasFluglotsen.uproject" `
  -ExecCmds="Automation RunTests DasFluglotsen.Data; Quit" -unattended -nullrhi
```

## Regenerating the data
`Content/Data/*.json` is generated from the Rust data modules (needs Rust): `unreal\Tools\export_data.ps1`.
Re-run it whenever the Rust airport/airline data changes.

## Shipping a standalone game later
*Platforms -> Windows -> Package Project* produces an `.exe` you can run without the editor. We'll do that once there is
something worth shipping; until then, **Play in the editor is how you run the game.**
