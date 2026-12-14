# dasFluglotsen — Port-Ready Feature Specification

Source of truth for porting the Rust game (wgpu 30 + winit + egui 0.38, repo `realaaravdas/dasFluglotsen`, branch `claude/beautiful-mayer-28v8qu`) to Unreal Engine 5.
Every statement here was read from code (`file:line` references are to the revision that introduced this file) or from work performed in the session that produced it. Where something is half-built the missing half is named.

> **Document state:** first commit is intentionally partial. Sections marked `(DETAIL PENDING)` have a status row but their long-form section is still being written. See `## Changelog` at the bottom for what has been filled in.

Status vocabulary: `SHIPPED` (code exists, works as far as it was verified), `WIP` (code exists, incomplete — missing part named), `IN-PROGRESS-UNCOMMITTED` (being written right now, not in git), `PLANNED` (not started), `CUT` (dropped/abandoned).
As of the commit that created this file the working tree had **no uncommitted changes**; every feature below that is "being built" is already in git and is marked `WIP` with the missing half stated.

## 0. Status table

| ID | Name | Status | Owner files |
|---|---|---|---|
| F-WORLD-01 | Airport data model + 28 airports | SHIPPED | `src/data/airports/*.rs`, `src/data/real/*.rs`, `src/data/mod.rs` |
| F-WORLD-02 | Baked real-data pipeline consumption (.geo / DEM / land cover) | SHIPPED (KSFO re-baked with extras; others older bake) | `src/render/geomesh.rs`, `assets/real/*`, `src/data/real/geo.rs` |
| F-WORLD-03 | Terrain, land cover, shoreline | SHIPPED | `src/render/geomesh.rs`, `src/render/shader.wgsl` (`shade_ground`) |
| F-WORLD-04 | Environment: 24 h sun, weather, shift timer | SHIPPED | `src/sim/environment.rs`, `src/sim/mod.rs` |
| F-WORLD-05 | Ambient road traffic, boats, surroundings | SHIPPED | `src/render/scene.rs`, `src/sim/environment.rs` |
| F-WORLD-06 | KSFO landmark architecture / iconic buildings | SHIPPED (KSFO only) | `src/render/iconic.rs`, `src/render/landmarks.rs`, `assets/models/sfo_*.glb` |
| F-WORLD-07 | Vegetation, trees, building dressing | SHIPPED | `src/render/dress.rs`, `src/render/geomesh.rs`, `src/render/shader.wgsl` |
| F-WORLD-08 | Terminal interiors (SFO) | WIP (see section) | `src/render/interior.rs` |
| F-WORLD-09 | Terminal walk map / collision export | SHIPPED (KSFO only) | `src/render/walkmap.rs`, `src/sim/walk.rs` |
| F-WORLD-10 | Control-tower exterior, balcony, door | SHIPPED | `tools/tower_models.py`, `assets/models/tower_shell.glb`, `src/render/scene.rs` |
| F-AIR-01 | Aircraft lifecycle + spawning | SHIPPED | `src/sim/aircraft.rs`, `src/sim/mod.rs` |
| F-AIR-02 | Approach, flare, landing, takeoff, go-around | SHIPPED | `src/sim/mod.rs` |
| F-AIR-03 | Clearance-gated gameplay + nagging + reputation | SHIPPED | `src/sim/mod.rs`, `src/state/mod.rs` |
| F-AIR-04 | Taxi network + player-built routes | SHIPPED | `src/sim/taxinet.rs`, `src/sim/mod.rs`, `src/desktop_ui/radar.rs` |
| F-AIR-05 | Ground separation, hold-short, runway incursion | SHIPPED | `src/sim/mod.rs` |
| F-AIR-06 | Disasters / emergencies | SHIPPED | `src/sim/disasters.rs` |
| F-AIR-07 | Aircraft pose animation (gear, flaps, fans) | SHIPPED | `src/render/models.rs`, `src/render/scene.rs` |
| F-AIR-08 | Airlines, aircraft types, stand fitting | SHIPPED | `src/data/airlines.rs`, `src/data/airports/mod.rs` |
| F-GROUND-01 | Ramp operations (tugs, baggage, fuel, stairs…) | SHIPPED | `src/sim/ground.rs`, `src/render/crew.rs` |
| F-GROUND-02 | Jetbridges | SHIPPED | `src/render/scene.rs`, `tools/make_jetbridge.py` (if present, else `tools/make_models.py`) |
| F-GROUND-03 | People, passengers, crew animation | SHIPPED | `src/render/crew.rs`, `src/render/interior.rs` |
| F-PLAYER-01 | Tower cab + interactables | SHIPPED | `src/sim/tower.rs` |
| F-PLAYER-02 | Cab movement, collision, seated camera, balcony | SHIPPED | `src/sim/tower.rs` |
| F-PLAYER-03 | Camera drone | SHIPPED | `src/sim/mod.rs`, `src/sim/tower.rs` |
| F-PLAYER-04 | Elevator (cab ⇄ terminal ⇄ ground) | WIP (verify in section) | `src/sim/player.rs`, `src/render/worldplay.rs`, `src/sim/tower.rs` |
| F-PLAYER-05 | On-foot movement, horror-style | WIP (never played interactively) | `src/sim/player.rs`, `src/sim/walk.rs` |
| F-PLAYER-06 | Flashlight + carried items | WIP | `src/sim/player.rs`, `src/render/worldplay.rs`, `src/render/shader.wgsl` |
| F-PLAYER-07 | Buggies | WIP | `src/sim/player.rs`, `src/render/worldplay.rs` |
| F-PLAYER-08 | Relief controller / colleague handover | WIP | `src/sim/colleague.rs`, `src/sim/player.rs`, `src/desktop_ui/world.rs` |
| F-PLAYER-09 | Handheld radio quick-menu | WIP | `src/sim/player.rs`, `src/desktop_ui/world.rs` |
| F-PLAYER-10 | Terminal interactions (coffee, benches, board…) | WIP (logic only, not screenshot-verified) | `src/sim/player.rs` |
| F-UI-01 | Main menu, mode/airport/difficulty, globe | SHIPPED | `src/desktop_ui.rs`, `src/render/globe.rs` |
| F-UI-02 | In-game HUD, prompts, captions, drone HUD | SHIPPED | `src/desktop_ui/hud.rs`, `src/desktop_ui.rs` |
| F-UI-03 | ATC computer (radar, strips, ATIS, upgrades, log) | SHIPPED | `src/desktop_ui/computer.rs`, `radar.rs`, `ops.rs` |
| F-UI-04 | Radar zoom/pan + taxi route builder | SHIPPED (live issue of route not screenshot-verified) | `src/desktop_ui/radar.rs` |
| F-UI-05 | Pause menu, settings, saves | SHIPPED | `src/desktop_ui.rs`, `src/bin/desktop.rs` |
| F-UI-06 | Tutorial | SHIPPED | `src/tutorial.rs` |
| F-UI-07 | World-mode HUD (on-foot / buggy / elevator) | WIP | `src/desktop_ui/world.rs` |
| F-UI-08 | Web (WASM/WebGPU) build + Yosemite UI | CUT (code still in repo) | `web/`, `src/lib.rs` (`wasm_api`) |
| F-CCTV-01 | Camera network definitions | SHIPPED | `src/sim/cctv.rs` |
| F-CCTV-02 | Security desk + viewer + channel picker | WIP | `src/desktop_ui/cctv.rs`, `src/sim/tower.rs`, `src/render/scene.rs` |
| F-CCTV-03 | CCTV post filter | SHIPPED | `src/render/post.wgsl` (`cctv_final`) |
| F-CCTV-04 | Living terminal scenes for cameras | WIP | `src/render/interior.rs`, `src/render/crew.rs` |
| F-AUDIO-01 | Half-duplex radio queue + captions | SHIPPED | `src/state/captions.rs` |
| F-AUDIO-02 | Procedural ATC phraseology (chat engine) | SHIPPED | `src/state/chat_engine.rs` |
| F-AUDIO-03 | Voice engine (bank stitching, normaliser, radio FX) | WIP (never heard on a device) | `src/audio/{mod,bank,normalise,synth,fx}.rs` |
| F-AUDIO-04 | Spatial/proximity audio + ambience | WIP (never heard) | `src/audio/{spatial,ambience}.rs` |
| F-AUDIO-05 | Player foley (footsteps, breath…) | WIP (never heard) | `src/audio/foley.rs` |
| F-AUDIO-06 | Voice bank generation pipeline | SHIPPED | `tools/voice/*`, `assets/audio/*` |
| F-STORY-01 | Story mode (7 chapters + ending), Freeform | SHIPPED | `src/state/story.rs`, `src/state/mod.rs` |
| F-STORY-02 | Difficulty slider + scaling | SHIPPED | `src/state/mod.rs` |
| F-STORY-03 | Reputation, scoring, shift stats, ATC log | SHIPPED | `src/state/mod.rs`, `src/sim/mod.rs` |
| F-STORY-04 | Save codes, disk saves, settings.cfg | SHIPPED | `src/state/mod.rs`, `src/bin/desktop.rs` |
| F-STORY-05 | Upgrades and airport transfers | SHIPPED | `src/state/upgrades.rs` |
| F-CINE-01 | Tower entry cutscene | SHIPPED | `src/sim/tower.rs` |
| F-CINE-02 | Multi-tower shuttle cutscene | SHIPPED | `src/sim/tower.rs` |
| F-CINE-03 | Story ending cutscene | SHIPPED | `src/sim/tower.rs` |
| F-GFX-01 | Sky, atmosphere, volumetric clouds | SHIPPED | `src/render/shader.wgsl` |
| F-GFX-02 | Weather rendering (rain, snow, storm, fog) | SHIPPED | `src/render/shader.wgsl`, `src/render/scene.rs` |
| F-GFX-03 | Water / ocean | SHIPPED | `src/render/shader.wgsl` (`water_surface`) |
| F-GFX-04 | Post-processing stack | SHIPPED | `src/render/post.wgsl`, `src/render/mod.rs` |
| F-GFX-05 | Ground/pavement/facade materials | SHIPPED | `src/render/shader.wgsl`, `src/render/textures.rs` |
| F-GFX-06 | Aircraft/vehicle models + embedded PBR textures + LOD | SHIPPED (verified on software Vulkan only) | `src/render/models.rs`, `tools/*.py` |
| F-GFX-07 | Night airfield lighting | SHIPPED | `src/render/airlights.rs` |
| F-GFX-08 | Glass (interior mapping, reflections) | SHIPPED | `src/render/shader.wgsl` |
| F-GFX-09 | Globe renderer | SHIPPED | `src/render/globe.rs`, `src/render/globe.wgsl` |
| F-GFX-10 | Quality profiles, shadows, instancing | SHIPPED | `src/render/mod.rs` |
| F-TOOLS-01 | `bake_airport.py` real-data baker | SHIPPED | `tools/bake_airport.py` |
| F-TOOLS-02 | Model generators (aircraft/vehicles/tower/jetbridge/people) | SHIPPED | `tools/make_models.py`, `aircraft_hd.py`, `aircraft_skin.py`, `aircraft_nose.py`, `vehicles.py`, `tower_models.py`, `texgen.py` |
| F-TOOLS-03 | Voice pipeline | SHIPPED | `tools/voice/*` |
| F-TOOLS-04 | Debug/shoot harness (`--shoot`, `DFL_*`) | SHIPPED | `src/bin/desktop.rs` |

(Table is refined as sections are written; rows may be re-statused when a section proves the status wrong. Changelog at the bottom records every refinement.)

## Changelog
2026-12-14  ALL  FEATURES.md created: status table only (partial commit); detail sections follow in subsequent commits.
