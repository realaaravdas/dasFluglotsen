# Prompt for the agent that keeps building the Rust game

Paste everything below the line into that agent's session.

---

We are porting this game to Unreal Engine 5. A separate session does the port and cannot see your working
directory, only what you commit and push. I need a **complete, port-ready feature specification** so nothing
that exists (or is being built) in the Rust game gets lost.

**Task: create `FEATURES.md` in the repo root of the current branch (`claude/beautiful-mayer-28v8qu`), commit it, and
push it.** Read the code (`src/`, `web/`, `tools/`, `assets/`, `ROADMAP.md`) and your own in-progress work. Do not
guess: every claim must come from code you read or work you are doing right now. If something is half-built,
say exactly which half.

## Required structure

1. **Status table** at the top: one row per feature -> `ID | Name | Status | Owner files`.
   Status is one of `SHIPPED`, `WIP` (code exists, incomplete), `IN-PROGRESS-UNCOMMITTED` (you are building it now),
   `PLANNED`, `CUT`.
2. **One section per feature**, heading `### F-<AREA>-<NN> <Name>`. AREA is one of: `WORLD` (airports, terrain, buildings),
   `AIR` (aircraft, flight sim, ATC rules), `GROUND` (vehicles, crews, taxiing), `PLAYER` (walking, driving, interaction,
   tower cab), `UI` (HUD, radar, ATC computer, menus, themes), `CCTV`, `AUDIO` (radio, voice, SFX, ambience),
   `STORY` (modes, progression, upgrades, saves, tutorial), `CINE` (cutscenes), `GFX` (rendering, weather, sky, post),
   `TOOLS` (asset pipeline).
   Each section has these fields:
   - **Status** and **what is missing** if not SHIPPED
   - **Behaviour**: what the player sees and can do, step by step
   - **Controls**: every key/mouse binding and gamepad if any
   - **Numbers**: every tunable that defines the feel (speeds, stamina, timers, ranges, FOV, cooldowns, costs, rates)
     with the value and the file/line it lives in
   - **Rules/algorithms**: separation minima, taxi routing, scoring, relief-controller skill/crisis logic, disaster triggers,
     difficulty scaling - precise enough to reimplement in C++ without reading Rust
   - **Data in / out**: structs, JSON/`.geo`/`.bank`/save-code formats, file paths
   - **Assets**: models, textures, audio it needs and the naming/orientation/scale/pivot conventions the code relies on
   - **Depends on**: other feature IDs
   - **Acceptance test**: 2-5 concrete checks that prove the feature works (golden values welcome)
3. **Cross-cutting specs** (short sections): coordinate frame and units, game loop / update order and tick rates,
   save format (`DFL1:`), difficulty model, caption/comms pacing rules, camera rig, input map, performance targets.
4. **Asset pipeline**: how each `assets/` subfolder and each `tools/*.py` script is produced and consumed
   (GLB conventions incl. node names, `.geo` binary layout, DEM/land-cover PNG encoding, voice bank format).
5. **Known problems**: bugs, hacks, placeholders, and visual issues you know about, so we do not port them.
6. **Port notes**: anything you would do differently in an engine with PBR, skeletal animation, navmesh,
   and a proper audio engine.

## Rules

- Include features that are in progress right now, including uncommitted work (walking and driving incl. the horror-game
  style movement: slow pace, stamina, head-bob, flashlight, footsteps; security desk and live CCTV feeds with the CCTV look
  and channel picker; baked-in textures on planes and vehicles and the nose fixes; the three cutscene rewrites; elevator,
  terminal and apron walking; buggies and handover; the voice/radio engine; relief controller; taxi-route gameplay).
- Commit and push `FEATURES.md` now, even if partial, then keep it current.
- **Whenever you add, change, or remove a feature: update `FEATURES.md` in the same commit** (status, numbers, controls) and
  add a line to a `## Changelog` section at the bottom: `YYYY-MM-DD  F-ID  what changed`.
- Push to the same branch so the port session can fetch it.
- Reply with a short summary: feature count per area, anything you could not document and why.
