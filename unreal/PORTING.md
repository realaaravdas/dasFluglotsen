# Porting plan: Rust/wgpu -> Unreal Engine 5

Source of truth for *what* to build: `/FEATURES.md` (maintained by the agent still building the Rust game).
This file is *how* it maps to Unreal. Rust stays in the repo as the executable reference.

## Decisions
| Area | Choice | Why |
|---|---|---|
| Simulation (aircraft, ATC rules, taxi A*, ground ops, disasters, comms, story, saves) | **C++** module `DasFluglotsen` | Hot, deterministic, unit-testable, close to the Rust code |
| UI (HUD, menus, ATC computer, CCTV desk, Yosemite Aqua theme) | **UMG/Blueprint widgets** with C++ base classes; radar as a custom Slate/UMG widget | Fast iteration on layout/skin; logic stays in C++ |
| World building (airports) | **Runtime/editor generation from data** (Geometry Script + PCG + Nanite meshes) + hand-authored hero landmarks | 28 airports cannot be hand-built; `.geo` + DEM + land cover already exist |
| Vehicles/aircraft | Import existing `.glb` (Interchange), then replace with higher-fidelity assets over time | 102 models already exist |
| Rendering | Stock UE5: Nanite, Lumen, VSM, Sky Atmosphere, Volumetric Clouds, Niagara weather, post-process | Replaces ~10k lines of custom wgpu/WGSL |
| Audio | MetaSounds/Sound Cues + the Piper voice banks; spatialisation via UE audio | Replaces `src/audio` |
| Web demo | **Dropped** | UE5 has no HTML5 target |

## Coordinates
Rust: x east, y up, z south, metres, right-handed. Unreal: cm, left-handed.
**UE = (east*100, south*100, up*100); yaw = compass heading - 90.** Helpers: `UDfCoordinates`. Airport origin = airport reference point.

## Rust -> Unreal module map
| Rust | Unreal |
|---|---|
| `src/data/**`, `assets/real/*.geo` | `Content/Data/*.json` (done), `.geo` reader (next) |
| `src/state/{mod,story,upgrades}.rs` | `UDfGameStateSubsystem`, `USaveGame`, keep `DFL1:` save code |
| `src/state/{captions,chat_engine}.rs` | `UDfCommsSubsystem` (text) + `UDfCaptionWidget` |
| `src/sim/{aircraft,taxinet}.rs` | `ADfAircraft`, `UDfTaxiNetwork` (A*) - keep own graph, do not use NavMesh |
| `src/sim/{ground,colleague,walk,player}.rs` | `ADfGroundVehicle`, `ADfCrewMember`, `ADfPlayerCharacter` (CharacterMovement) |
| `src/sim/{tower,disasters,environment}.rs` | `ADfTowerCab`, `UDfDisasterDirector`, `ADfWeatherDirector` |
| `src/sim/cctv.rs` + `desktop_ui/cctv.rs` | `ADfCctvCamera` (SceneCapture2D -> render target -> UMG) |
| `src/audio/**`, `tools/voice/**` | `UDfVoiceSubsystem`, MetaSounds, import `.bank` via custom reader |
| `src/render/**`, `*.wgsl` | Replaced by engine features; only the *look* targets carry over |
| `src/desktop_ui/**`, `web/**` | UMG widgets + materials |

## Phases (each ends with something you can run)
0. **Scaffold + data layer** - this commit. JSON export, C++ loaders, automation test.
1. **Empty airport**: `.geo` + DEM + land-cover reader, KSFO terrain/runways/taxiways/buildings from data, day sky, tower cab walk-in.
2. **Traffic**: taxi graph A*, aircraft spawn/land/taxi/depart for KSFO, radar + flight strips UI.
3. **Ground world**: vehicles, crews, jetbridges, buggies, walkable terminal/apron, elevator.
4. **Systems**: weather, day/night, disasters, relief controller, comms + voice, CCTV, story/upgrades/saves.
5. **All 28 airports**, cutscenes, polish, performance profile for the RTX 5080 laptop.
Anything the Rust side adds meanwhile is picked up from `FEATURES.md`.

## Conventions
- Prefix all project C++ types `Df`. Log category `LogDfl`.
- No gameplay logic in Blueprints beyond glue; data tables stay in JSON until designers need editor-side editing.
- Every ported rule gets an automation test that reproduces a golden value from the Rust code.
