# Integration note: player package

Nothing in `Player/` has been compiled (no Unreal here). The plain-C++ core under `Dfl/player*` is compiled with
`g++ -Wall -Wextra -fno-exceptions -fno-rtti` and has 45 tests (`make -C Tools/coretests test FILTER=player_`; full suite: 48 tests, 0 failed checks).

## 1. What was built

Plain C++ core (`Source/DasFluglotsen/Dfl/`, no Unreal includes, Rust frame: x east, y up, z south, headings are compass degrees)
- `player_collision.h/.cpp`: `dfl::WalkWorld` (rooms, walls, doors, boxes, ramps, entries, solid buildings, terminal footprints, aprons, roads, tower podium, bounds,
  lazy spatial hash), `PShape` (circle / capsule / OBB), `aircraft_footprint()` (capsule + wing OBB) for the sim to hand over as moving obstacles, `tower_ground_door()`.
- `player_controller.h/.cpp`: `dfl::PlayerController`, the on-foot body. Walk 1.6, sprint 2.6, crouch 0.8 m/s, accel 5.5 / decel 7.5, stamina (4.5 s sprint, regen delay 1.2 s,
  exhaustion), eye height 1.7 / 1.1, smoothed look, head bob, FOV kick, sub-stepped sliding collision (no tunnelling at low fps), step-up 0.55 m, footstep / breath / pickup audio events,
  flashlight (720 s battery, flicker) and item pickup / drop (flashlight, handheld radio at the cab gear station).
- `player_cab.h/.cpp`: `dfl::CabState`, the cab: walking at 4.2 m/s with furniture / console / colleague collision, balcony ring, chair sit + spin, binoculars (18 deg), computer zoom
  (42 deg), blinds, donuts (6, refill), coffee (+24, +12 per espresso level), light gun colour cycle, alarm, plant, paper plane, wall clock, sticky notes, shuttle call, security PC, elevator,
  15 interactables with crosshair focus and prompt strings, camera drone (22 / 70 m/s, 1.5 to 450 m, 74 deg), colleagues layout, `drone_in_the_way()`.
- `player_elevator.h/.cpp`: `dfl::ElevatorSim` (menu, 6.0 s ride, one ding, fade), `level_spot()` (cab, terminal via walk-map entry `tower_elevator_car`, ground outside the lobby door), `arrive_in_cab()`.

Unreal glue (`Source/DasFluglotsen/Player/`)
- `DfPlayerBridge.h`: `DfBridge::ToUE / FromUE / LookRotation`, `ToCore(FDfTower)`, `ToCore(FDfAirport)` (towers, runways, terminals, taxi node positions, names). UE = (x, z, y) * 100 cm.
- `DfTowerCab.h/.cpp`: `ADfTowerCab`, the procedural cab interior (floor, ceiling, catwalk, 20-bay glazing with the balcony door gap, console horseshoe, supervisor and security desks,
  side chairs, coffee station, elevator core, racks, props) built with `DfMesh::FSection` into `UProceduralMeshComponent`s. Separate components: `Chair` (spins), `DoorLeft/DoorRight`,
  `Blinds`, `Donuts`, `PaperPlane`, `LightGunLens`, and `AtcScreen` (a UV 0..1 quad, top-left = 0,0) plus `AtcScreenAnchor` (a scene component at the screen centre). Lights: `CabLight`,
  `LightGunLight`, `AlarmLight`. `ApplyCabState(const dfl::CabState&)` pushes all visuals.
- `DfPlayerCharacter.h/.cpp`: `ADfPlayerCharacter : APawn`, the player. Owns `dfl::CabState`, `PlayerController`, `WalkWorld`, `ElevatorSim`. Modes `Cab / OnFoot / Elevator / FreeFly`.
  First-person camera, flashlight spot light, legacy input, delegates, elevator ride flow, free-fly debug (F1), optional on-screen debug HUD for prompts / captions / stamina.

Keys: WASD / arrows move, mouse look, Shift sprint (drone boost), Ctrl or C crouch (drone down), Space (drone up), E interact / pick up, Tab ATC computer, B drone,
F flashlight, G drop held item, 1 / 2 / 3 elevator menu (Terminal / Ground / Cab), Esc or Backspace cancel menu / leave computer, F1 free-fly.

## 2. How to wire it

1. `ADfGameMode` constructor (integrator-owned): `DefaultPawnClass = ADfPlayerCharacter::StaticClass();` and `#include "Player/DfPlayerCharacter.h"`.
   The pawn reads `ADfGameMode::AirportIcao`, loads the airport itself (`FDfDatabase::LoadAirport(DefaultDataDir())`), finds or spawns `ADfTowerCab` (deferred spawn, builds in its BeginPlay)
   and teleports itself to the cab eye every frame. Ignore the PlayerStart transform for it (or keep it; the pawn overrides its location in Tick).
   To switch airports at runtime call `Pawn->LoadAirport(Icao)`.
2. Tick order: nothing special. The pawn ticks in `TG_PrePhysics`. Cab visuals are updated from inside the pawn tick. If the sim wants aircraft to react to the drone, read
   `Pawn->GetCabState().drone` after the pawn ticked and use `dfl::drone_in_the_way(drone, aircraft_pos, length_m)`.
3. Includes: `#include "Player/DfPlayerCharacter.h"`, `"Player/DfTowerCab.h"`, `"Player/DfPlayerBridge.h"`. Include path `ModuleDirectory` is already in Build.cs.
   Build.cs: no new modules (uses Core, CoreUObject, Engine, InputCore, ProceduralMeshComponent). `bUseUnity = false` is required and already set.
4. Input: nothing to add. `DefaultInput.ini` already makes Enhanced Input the default classes; legacy `BindKey` / `BindAxisKey` / `IsInputKeyDown` still work with them (same as `DfFlyPawn`).
   The pawn sets `FInputModeGameOnly` and hides the cursor. If the UI package needs the mouse, call `Pawn->SetLookInputBlocked(true)` and switch the input mode itself.
5. UI package: bind `OnAtcComputerToggled(bool)` to show / hide the radar widget (the core already blocks movement and zooms the camera to 42 deg while it is open).
   To put it on the in-world monitor, render the widget to a `UTextureRenderTarget2D` and call `ADfTowerCab::SetAtcScreenRenderTarget(BaseMaterial, RT, "Texture")`; `GetAtcScreenSizeM()`
   gives the physical size (0.77 x 0.43 m) for the aspect ratio. Also bind `OnPromptChanged(FString)` (crosshair prompt), `OnCaption(Speaker, Badge, Text, Seconds)`, `OnCctvToggled(bool)`,
   and read `GetFade()` (0..1 black, elevator ride) and `GetStamina()` / `GetFlashlightBattery()`. Set `bShowDebugHud = false` once real widgets exist.
6. Audio package: bind `OnFootstep(Surface, Volume, bSprint)`, `OnBreath(Strength)`, `OnPlayerSound(Click / Pickup / ElevatorDing / Bump / Blast)`. Listener position: `Pawn->GetEyeCore()` or the camera.
7. Sim / state package:
   - Feed moving obstacles each frame (or 10 Hz): `Pawn->SetObstacles(std::vector<dfl::PShape>)` built with `dfl::aircraft_footprint(aircraft, length, span, shapes)`. Taxiing vehicles: `PShape` circles.
   - Push the espresso upgrade level into `Pawn->EspressoLevel`.
   - Apply interaction results through `Pawn->OnCabInteractNative` (`const dfl::CabInteractResult&`): `Brewed` / `Donut` -> `alertness_delta` (cap 100), `LightGunFlashed` -> `colour_used`
     (Green clears NORDO), `AlarmSounded` -> dispatch vehicles, `ShuttleCall` -> move to the other tower, `OpenSecurityPc` -> CCTV. `OnInteractableUsed(Key)` fires with the same event for Blueprint.
   - Away-from-cab handling: `Pawn->GetMode()` is `OnFoot` or `Elevator` while the player has left the console. The relief / handover / unattended-cab warning (F-PLAYER-08) is not implemented; the sim
     should key it off `GetMode()` and `dfl::ElevatorSim::leaving_cab()` (reachable through `GetCabState()` only; the elevator state is private, add an accessor if needed).
8. Terrain: on-foot Y is 0 outdoors (field datum). If terrain is not flat at the tower base, add a Z offset in `ADfPlayerCharacter::ApplyCamera` (one place).

## 3. Untested or at risk

- Everything in `Player/` is uncompiled. I re-read every file for missing includes, signatures and shadowing, but expect a few compile errors on first build (most likely: UHT parsing of the
  `DECLARE_DYNAMIC_MULTICAST_DELEGATE_*` lines, `TObjectPtr` with forward-declared component types, `FVector` int / double constructor overloads).
- Mouse sensitivity: `MouseSensitivity = 2.5` assumes the engine's default mouse axis scale (0.07 per pixel). Tune by feel; Rust uses 0.18 deg / pixel.
- FOV: Rust FOV is vertical; the pawn converts to horizontal using the viewport aspect each frame. Check on ultrawide.
- Cab geometry is written blind: face winding comes from `DfMesh::FSection::Tri` normals (should be fine), but dimensions, heading of the consoles, and the ATC screen UV orientation were
  never looked at. Glass is only created when `GlassMaterial` is set (no translucent material asset exists); without it the cab is open glazing. Blinds are opaque dark strips.
- Materials: uses `/Game/Materials/M_DfVertexColor`, else two engine debug vertex-colour materials. If none loads the sections render with the default grey material.
- Light intensities (cab 300, flashlight 8000 cd, alarm 8000) are guesses.
- On-foot collision outdoors uses only what `.geo` gives (buildings / hangars >= 2.5 m, terminals, aprons, roads) plus the tower podium and bounds. No terminal interior (see 4).
- `ADfTowerCab::Find` returns the first cab in the world; if the level already contains one for another airport the pawn rebuilds it.

## 4. Left undone (FEATURES.md)

- F-PLAYER-02 partial: walk map (rooms / walls / furniture / ramps / entries for KSFO terminal interiors) is not exported from Rust. `WalkWorld` has the full API but is empty, so the terminal level
  of the elevator reports "No terminal is modelled at this airport". Needs an exporter (`render/walkmap.rs` to JSON) and a loader that calls `add_*`.
- F-PLAYER-07 buggies / vehicles to drive, F-PLAYER-08 relief colleague handover, F-PLAYER-09 handheld radio menu (the item exists and can be picked up), F-PLAYER-10 terminal interactions
  (coffee, benches, boards, talking NPCs, jet bridge).
- F-CCTV viewer (only the `OnCctvToggled` event), F-CINE-01..03 cutscenes (only `CabState::cutscene_active` freezing movement; tower entry is the plain elevator ride).
- GLB tower parts and colleague models (procedural boxes only); colleagues are laid out in the core state but nothing renders them.
- Elevator ride "dip" visuals beyond the camera path; terrain-height snapping on foot.
