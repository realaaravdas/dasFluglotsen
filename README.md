# dasFluglotsen

A first-person air traffic control game. You are the local controller in the San Francisco (KSFO) tower cab: clear
landings and takeoffs, build taxi routes on the radar, handle emergencies, and keep the shift score and your
reputation up. Twenty-seven other airports are playable with a tower and apron, all built from real map, runway and
terrain data (the closed Berlin Tempelhof and Hong Kong Kai Tak sit in their real cities with approximate airfields);
KSFO is the fully detailed one.

Status: **alpha**. See `FEATURES.md` for what is shipped, what is still in progress and the known problems.

## Running

**Windows:** run `dasFluglotsen.exe` from the folder that contains the `assets` folder.

**Linux / from source:** install a current stable Rust toolchain, then

```bash
cargo run --release --bin das_fluglotsen_desktop
```

The game needs a GPU with Vulkan, DirectX 12 or Metal. **Settings** (main menu or pause menu) has the graphics card,
a Low / Medium / High quality preset and a render-scale slider: if the game runs slowly, try Medium or Low and a
render scale of 75 %. Settings also has the subtitle size and whether the game pauses when you switch to another
window (on by default). The first-shift tutorial gives you small tasks to try and moves on by itself once you have
done each one.

## Controls

| Key | Action |
|---|---|
| Mouse | look around (the cursor is released while a menu or the computer is open; hold **Alt** for a free cursor) |
| Left click / **E** | use whatever the crosshair is on; clicks aircraft tags and panels |
| **W A S D** | walk the cab (**Shift** brisk walk) |
| **Tab** | open / close the ATC computer (radar, flight strips, ATIS, upgrades, log) |
| **B** | launch / recall the camera drone (Space up, Ctrl down, Shift boost) |
| **H** | ask a colleague to cover the console, or take it back |
| **X** | stop tracking an aircraft |
| **M** | mute all audio |
| **Esc** | close the top menu, otherwise open the pause menu (settings, save, exit) |
| **F11** | fullscreen |
| **F3** | performance overlay (fps, frame-time percentiles, CPU timings) |
| Radar | mouse wheel zooms at the cursor, drag pans, right click or Backspace removes the last route node |

Every key except Esc, Enter, Alt and 1-5 can be changed in the pause menu under **Controls**.

**Gamepad (Windows and macOS):** left stick moves, right stick looks (or moves a pointer while a menu or the computer
is open), **A** clicks / uses, **B** goes back, **Y** opens the computer, **X** asks for cover, **RB** stops tracking,
**View** launches the drone, **Menu** pauses, **LB** walks briskly, **RT / LT** fly the drone up / down, the D-pad picks
menu entries 1-4. Linux builds have no gamepad input.

During a shift, watch for **rush hour** (a wave of arrivals or departures: handle enough movements before the timer runs
out for a bonus) and **minimum fuel** arrivals (shown as `MIN FUEL m:ss`: clear them to land first or they divert). After a Heavy
departs, lighter aircraft on that runway must wait for the **wake** to settle (the takeoff button counts down). The **wind**
shifts with the weather: when a runway gets too much tailwind or crosswind, crews ask for another one (the ATIS tab lists
the wind on each runway). Two arrivals too close together for one runway show **SPACING**: slow the second one
down or give it a **360** before final, and land it without a go-around for a bonus. Some departures have a **slot**:
get them airborne inside the window (30 s before to 60 s after the slot time) for a bonus.

The in-game tutorial (main menu, or **Replay tutorial** in the pause menu) walks through all of it.

## Settings, saves and crash logs

Everything lives in one folder:

- Windows: `%APPDATA%\dasFluglotsen\`
- Linux: `~/.local/share/dasFluglotsen/`

| File | What |
|---|---|
| `save.dfl` | your career, autosaved every 10 seconds and on exit (a `DFL1:` save code you can also copy from the Save tab) |
| `save.bak` | the previous autosave, loaded automatically if `save.dfl` is damaged |
| `settings.cfg` | difficulty, UI scale, mouse sensitivity, invert Y, graphics card, audio volumes, mute, developer tools, graphics quality, render scale, vsync, fullscreen, performance overlay, subtitle size, pause on focus loss, key bindings |
| `benchmark.txt` | the result of the last `--benchmark` run |
| `crash.log` | written if the game crashes: please attach it to a bug report |

Developer tools (pause menu, Gameplay) unlock the time-of-day, weather and emergency trigger controls in the ATIS tab.

## Building

| Script | Output |
|---|---|
| `build_desktop.ps1` (Windows, PowerShell) | `dist-desktop\` with the exe, `assets` and a README |
| `cargo build --release --target x86_64-pc-windows-gnu --bin das_fluglotsen_desktop` | Windows exe cross-built from Linux (needs `mingw-w64`) |

Tests: `cargo test --lib`.

## Benchmark

```bash
cargo run --release --bin das_fluglotsen_desktop -- --benchmark 60
```

On Windows: `dasFluglotsen.exe --benchmark 60`. It starts a free shift at KSFO, lets traffic build up, turns vsync
off, pans once around the cab for the given number of seconds and writes average fps, 1 % low and frame-time
percentiles to `benchmark.txt` in the settings folder. Your save and settings are not touched.

## Known limitations

- Real-GPU frame times have not been measured yet; development ran on a software Vulkan renderer. Running the
  benchmark above on your machine and sharing `benchmark.txt` helps.
- Gamepad input is untested on a real pad and not available on Linux.
- Only KSFO has the detailed tower interior, terrain, trees and security cameras.
- The web (WASM) build is no longer maintained.
