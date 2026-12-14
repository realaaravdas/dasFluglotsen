# dasFluglotsen — Port-Ready Feature Specification

Source of truth for porting the Rust game (wgpu 30 + winit + egui 0.38, repo `realaaravdas/dasFluglotsen`, branch `claude/beautiful-mayer-28v8qu`) to Unreal Engine 5.
Every statement here was read from code (`file:line` references are to the revision that introduced this file) or from work performed in the session that produced it. Where something is half-built the missing half is named.


> **Document state:** work in progress, committed in batches. Every feature in the status table has a row; the long-form section for each is under *Feature sections* (a row with no section yet is still `DETAIL PENDING`). `## Changelog` at the bottom records every addition/change.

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

## Feature sections

### F-WORLD-04 Environment: 24 h sun, weather, shift timer
- **Status:** SHIPPED.
- **Behaviour:** Game time advances at `hours_per_sec = (1/45) * time_scale` (i.e. 1 in-game hour = 45 real seconds, 24 h = 18 minutes at `time_scale = 1`), except on the landing/showcase screen where it is frozen (`sim/mod.rs:1066-1073`). `time_scale` default 1.0. Day counter increments at 24 h wrap. Shift period (`environment.rs:189`): Morning 06:00–14:00, Afternoon 14:00–22:00, Night otherwise; at a shift change `advance_atis()` runs and a "Shift Handoff" System caption is posted ("<shift> Shift underway — Information X current, altimeter NN.NN\" Hg.").
- **Weather:** `WeatherType {Clear, Cloudy, Rain, Fog, Snow, Thunderstorm, WindShear}`. In Freeform mode, every `rand(90..150) s` a new random weather (uniform from Clear, Cloudy, Rain, Fog, Snow, Thunderstorm) is chosen; wind speed becomes 26 (Thunderstorm), 17 (Rain), 14 (Snow), else 9 kt; ATIS advances and an Environment caption is posted. Story mode weather is set only by the chapter's `initial_weather`. Visibility (m) from weather (`environment.rs:199`): Clear 16000, Cloudy 12000, Rain 5800, Snow 3400, Fog 1600, Thunderstorm 2800, WindShear 6200.
- **ATIS:** letter cycles A→Z→A (`advance_atis`); altimeter (inHg) by weather: Thunderstorm 29.64, Rain/WindShear 29.82, Snow 29.89, Fog 30.04, Cloudy 30.01, Clear 30.14. Defaults: letter 'A', altimeter 29.98, wind 280°/11 kt, visibility 16000, start time 17.25 h, weather Clear, afternoon.
- **Sun model (`EnvironmentSim::update_lighting_and_traffic`, `environment.rs:98`):** `day_angle = ((hour-6)/24)*TAU`; `sun_elev = sin(day_angle)*0.90 + 0.17`; `sun_horiz = cos(day_angle)`; direction = normalise(`(sun_horiz*0.86, max(sun_elev,-0.32), -0.52)`) — i.e. the sun stays in the −Z (north-ish, "front-west") sky so the cab window frames golden-hour light. `day_t = clamp((sun_elev+0.06)/0.22, 0, 1)`; `night_factor = 1 - day_t`; `sunset_band = max(1 - |sun_elev-0.12|/0.26, 0)*day_t`. Sun radiance (linear HDR) = `(3.05+1.15*sb, 2.88-0.32*sb, 2.62-1.15*sb)*day_t + (0.22,0.30,0.52)*night_factor`, multiplied by `sun_dim`, then desaturated toward luminance by `grey*day_t`; floor `(0.08,0.10,0.14)`. Ambient = `(0.10+0.28*day_t+0.08*sb, 0.13+0.34*day_t+0.02*sb, 0.24+0.44*day_t-0.05*sb)*amb_dim*amb_scale`, desaturated by `grey*day_t*0.8`; `amb_scale = 0.16` during `TowerPowerOutage`. Weather `(sun_dim, amb_dim, grey)`: Clear (1.0,1.0,0), Cloudy (.58,.88,.30), Rain (.20,.80,.62), WindShear (.46,.84,.40), Fog (.24,.84,.60), Snow (.30,.95,.55), Thunderstorm (.10,.58,.55). Aurora strength = `night_factor*0.95` if latitude > 60° (ESUP) else 0. Luminance weights used for desaturation: 0.30/0.59/0.11.
- **Alertness:** player alertness (0–100, floor 15) drains `0.18/s` scaled by `1/(1+0.4*EspressoBar level)`. (Coffee machine restores it; see F-PLAYER-01.)
- **Data:** `GameState.{time_of_day_hours, day_count, time_scale, weather, wind_dir_deg, wind_speed_kts, visibility_m, atis_letter, altimeter_inhg, shift_period}`; renderer receives `sun_dir, sun_color, ambient_color, night_factor, aurora_strength` from `EnvironmentSim`.
- **Depends on:** F-STORY-01.
- **Acceptance (golden values computed from the formulas above):** sun elevation term `sun_elev` / `day_t`: hour 0 → -0.73 / 0 (full night, `night_factor = 1`); hour 5.0 → -0.063 / 0; hour 5.2 → -0.017 / 0.195; hour 6 → 0.17 / 1; hour 12 → 1.07 / 1; hour 17.25 (default start) → 0.346 / 1; hour 19.0 → -0.063 / 0 (night begins ≈19:00); weather Fog at the same hour scales sun radiance by 0.24 before desaturation; `aurora_strength` is 0 at KSFO and `night_factor*0.95` at ESUP (lat > 60).

### F-WORLD-05 Ambient road traffic, boats, surroundings
- **Status:** SHIPPED (two systems: sim `AmbientTraffic` for landmark-driven entities and a renderer-side road-traffic loop).
- **Behaviour (sim side, `environment.rs:36-95`):** per airport landmark: `Highway` → 14 cars (colours: red, white, blue, yellow, dark grey), alternating directions, speed `(24 + (i%4)*4) m/s`, looped along the landmark's length (`track_len = len*0.46`), lane shift ±6 m; `HarborShips` → 4 ships (heading `65+25i`°, 6.5 m/s, loop length 750 m); `MaglevTrack` (Shanghai) → 1 train at 118 m/s (~425 km/h), height 8.5 m, loop 1350 m. Entities wrap when `|track_offset| > track_len`.
- **Renderer side:** ~260 cars/vans/buses/taxis drive looped OSM road centrelines (time-based wrap-around; not simulated, no collision, follow bridge deck heights). *DETAIL PENDING: exact constants live in `src/render/scene.rs` road-traffic function.*
- **Assets:** `car_hatch/car_sedan/car_suv/car_taxi/bus_city/airport_shuttle_coach.glb`.
- **Depends on:** F-WORLD-02.


### F-AIR-01 Aircraft lifecycle + spawning
- **Status:** SHIPPED.
- **Behaviour:** Aircraft exist in one of 15 `FlightPhase`s (`src/sim/aircraft.rs:9`): `InboundApproach, FinalApproach, LandingRollout, TaxiToGate, AtGateTurnaround, Pushback, TaxiToDeIce, DeIcing, TaxiToRunway, HoldShort, LineUpAndWait, TakeoffRoll, Climbout, GoAround, Departed`. Arrival cycle: `Inbound → Final → LandingRollout → TaxiToGate → AtGateTurnaround`. Departure cycle: `AtGateTurnaround → Pushback → [TaxiToDeIce → DeIcing] → TaxiToRunway → HoldShort → [LineUpAndWait] → TakeoffRoll → Climbout → Departed`. `Departed` aircraft are removed each tick (`retain`, `sim/mod.rs:1818`). Movements are counted when a rollout ends (arrival) or when takeoff speed is reached (departure).
- **Spawn rules (`Simulation::tick`, `sim/mod.rs:1273-1308`):** a spawn timer counts down; when `<= 0` and `aircraft.len() < max_ac` a new aircraft is created and the timer is reset to `rand(10..18) s / traffic` (landing-screen showcase mode divides by 1). `max_ac = clamp(round(7 * traffic), 3, 13)` (showcase mode `Landing`: fixed 5), `traffic = Difficulty::traffic_mult() = 0.35 + 1.35 * level`. Gate = random free gate from `usable_gates(ap, used)`; runway = random index; `inbound = gen_bool(0.55)`. In snow, a departure gets `needs_deice = true`.
- **Inbound spawn (`aircraft.rs:257-323`):** distance back on final = `3200 + rand(0..1400)` m along the runway heading (Kai Tak `curved_approach` runway: approach heading = `hdg - 47°`); altitude `max(dist * tan(steep_approach_deg), 160)` m; speed `approach_speed_kts + 35`; pitch `-steep_approach_deg`; landing lights on, gear down. Squawk = octal-looking 4 digits: `d1∈1..6, d2∈0..7, d3∈0..7, d4∈0..7`. Flight number `101..2999`; callsign `ICAO+number`; radio callsign `"<Callsign> <number>"` plus `" Heavy"` for heavy types or `" Super"` for A380.
- **Departure spawn:** phase `AtGateTurnaround`, parked with the fuselage centre `0.34 * length` behind the gate node (nose wheel on the node), `turnaround_timer_s = rand(8..18)`, `turnaround_total_s = 24`.
- **Per-type numbers (`src/data/airlines.rs:49-94`):** approach speed kts: C172 68, E190 126, A320/B737 136, B787/A350 142, B777/A380 146, B747F/MD11F 154. Wingspan m: C172 11, E190 28.7, A320/B737 35.8, B787 60.1, B777/A350 64.8, B747F 68.4, MD11F 51.7, A380 79.8. Length m: C172 8.3, E190 36.2, A320/B737 38.5, B787 62.8, A350 66.8, B777 73.9, B747F 76.3, MD11F 61.2, A380 72.7. Heavy = B777,B787,A350,A380,B747F,MD11F; Super = A380.
- **Controls:** none direct (player issues commands, see F-AIR-03/04).
- **Data in/out:** `struct Aircraft` (`aircraft.rs`) is `serde` serialisable, new gameplay fields have `#[serde(default)]`: `taxi_cleared, pushback_cleared, wait_s, nag_s, go_arounds, route_final, player_route, cross_cleared, hold_short_node, hold_msg`. `AircraftSnapshot`/`UiSnapshot` (`sim/mod.rs:51-150`) are the per-frame view the UI reads (screen_pos, dist_m, needs_action…).
- **Assets:** one GLB per `AircraftType` (see F-GFX-06).
- **Depends on:** F-WORLD-01, F-AIR-08, F-STORY-02.
- **Acceptance:** (1) With difficulty 0.4 (traffic 0.89) `max_ac = round(6.23) = 6`; at 0.0 → `round(2.45)=2→clamp 3`; at 1.0 → `round(12.25)=12`. (2) Test `difficulty_scales_traffic` (`sim/mod.rs:2297`). (3) Every departure spawn is stationary at its gate with `turnaround_timer_s ∈ [8,18)`.

### F-AIR-02 Approach, flare, landing, takeoff, go-around
- **Status:** SHIPPED.
- **Behaviour/algorithm (all in `step_aircraft`, `sim/mod.rs:1331-1816`; speeds in knots, 1 kt = 0.5144 m/s):**
  - **Approach/Final:** heading lerps toward the threshold at rate `1.4/s`; `bank = clamp(turn_rate*2.2, ±28°)`. Kai Tak (`curved_approach`) heads to a waypoint `(thr.x-900, thr.z-180)` while `dist > 850 m`. Altitude eases to `target_y = max((dist-110)*tan(glide), 0)` with factor `min(2dt,1)`. Flare: `flare = (1 - clamp(dist/420,0,1))^2`; pitch target `(-glide+1.5)*(1-flare) + 4*flare`, eased `min(2.5dt,1)`. `Inbound→Final` at `dist < 2400 m`; in Final speed decays `12 kt/s` to the type's approach speed.
  - **Threshold decision at `dist < 130 m`:** land if `(cleared_to_land || showcase) && fog_ok && !rwy_blocked`, else go around. `fog_ok = weather != Fog || has CAT-III upgrade || showcase`. `rwy_blocked` = another aircraft on the same runway is in `LandingRollout | TakeoffRoll | LineUpAndWait` (or a `TaxiToGate` aircraft not yet taxi-cleared). Blocked while cleared → log Warning "forced go-around", `rep -= 3`, clearance revoked.
  - **No clearance → go-around:** `go_arounds += 1`, `rep -= 2`, `stats.go_arounds += 1`; at the 3rd go-around: Incident log "Minimum fuel — diverting…", `rep -= 8`, aircraft removed (`Departed`).
  - **Rollout:** speed decays `34 kt/s` down to a floor of `24`; heading eases to the runway heading (`4/s`); pitch→0 (`2.2/s`); `smoke_timer = 1.2 s` at touchdown. Rollout ends when `speed <= 28 kt` or `dist to far end < 280 m`; then the aircraft gets a path to its gate (`find_taxi_path`), phase `TaxiToGate`, `taxi_cleared = false` (it waits for the player), a Score event is logged and a hand-off exchange is queued (`"ground"` facility).
  - **Takeoff roll:** heading eases to runway heading (`4.5/s`), `+24 kt/s`; at `>= 145 kt` phase `Climbout`, gear up, pitch 13°, movement counted.
  - **Climbout:** speed `+16 kt/s` up to 250, climb `26 m/s`; removed when `y > 1400 m` or `> 8500 m` from origin.
  - **Go-around:** speed fixed 185 kt, pitch 11°, climb `22 m/s`; at `y > 900 m`: if `0 < go_arounds < 3` (and not showcase) the aircraft is re-sequenced to `6500 m` back on final (altitude `6500*tan(glide)`, speed `approach+20`), `cleared_to_land = false`; otherwise it leaves.
  - **LineUpAndWait:** heading eases to runway heading `3/s`.
- **Controls:** player gives `AtcCommand::ClearLand/ClearTakeoff/LineUpAndWait/HoldShort/GoAround` (F-UI-03 buttons, `[1]/[2]` hotkeys in the out-the-window bar).
- **Numbers:** see above. Takeoff rotation speed 145 kt for every type (not per type).
- **Data:** `RunwayDef.{heading_deg, steep_approach_deg, curved_approach, node_a, designator_a}`.
- **Depends on:** F-AIR-01, F-AIR-03, F-WORLD-01.
- **Acceptance:** (1) Aircraft without clearance at 130 m go around and the log shows "no landing clearance" with `rep -= 2`. (2) A cleared aircraft in clear weather ends its rollout and enters `TaxiToGate` with `taxi_cleared == false`. (3) Third go-around removes the aircraft and costs 8 further reputation.

### F-AIR-03 Clearance-gated gameplay, nagging, reputation
- **Status:** SHIPPED.
- **Behaviour:** In every mode except the showcase (`GameMode::Landing`) aircraft do nothing without clearance: taxi-in needs a taxi command, pushback needs `pushback_cleared` (set by any taxi command), takeoff needs `cleared_for_takeoff`, landing needs `cleared_to_land`. A "waiting" aircraft (conditions below) accumulates `wait_s` and `nag_s`; every `nag_s >= period` a radio call is queued and the log gets a `Request` entry.
- **Waiting conditions (`sim/mod.rs:1418-1437`):** HoldShort/LineUpAndWait not cleared for takeoff → "holding for departure, request takeoff clearance"; Taxi* and (`!taxi_cleared` or `hold_msg` non-empty) → hold_msg, else "stopped clear of the runway, request taxi to the gate" (TaxiToGate) / "request taxi"; AtGate with turnaround done and `!pushback_cleared` → "ready for pushback and start, request taxi clearance"; Inbound/Final with `!cleared_to_land` and `dist < 7000 m` → "on approach, request landing clearance".
- **Numbers:** nag period `14 s` airborne, `28 s` on the ground. Tone prefix: `wait_s > 150` → "URGENT — passengers and crew are getting restless; ", `> 70` → "again, ". Ground delay: every `45 s` of `wait_s` (crossing a multiple of 45) → `rep -= 1.0`, Warning log "Delay penalty: waited Ns without instruction"; `stats.delays_s += dt` while waiting on the ground. Reputation is clamped `[0, 100]`; start 92; `record_movement` gives `+0.8` rep, `+120 xp`, `+220 budget`.
- **Other penalties:** runway incursion (departure rolling while an arrival rolls out on the same runway within 900 m): `rep -= 10`, incident count +1, cooldown 40 s, "Runway incursion!" Emergency caption. Drone strike: `rep -= 1.5`, incident +1 (F-PLAYER-03). Readback error left uncorrected 25 s: `rep -= 0.5` (F-AUDIO-02).
- **Rank thresholds (`state/mod.rs:76`):** xp `>=700` Certified Local Controller, `>=1800` Lead Approach Controller, `>=3500` Senior Tower Supervisor, `>=6000` or story completed → Chief Air Traffic Controller; otherwise Trainee Controller.
- **Data:** `GameState.profile.reputation/xp/budget/rank`, `stats: ShiftStats{go_arounds, incidents, delays_s, clearances}`; log `Vec<LogEntry{clock,kind,callsign,text}>` capped at 600 (drains 100 oldest when exceeded) with `LogKind{Info,Instruction,Request,Warning,Incident,Score}`.
- **Depends on:** F-AIR-02, F-AUDIO-01.
- **Acceptance:** (1) A held aircraft first speaks at ~28 s, again at ~56 s with "again, " after 70 s total, "URGENT" after 150 s. (2) Aircraft waiting 91 s on the ground cost 2 reputation. (3) `issue_command` increments `stats.clearances` and logs `Instruction "TWR: <callsign …>"`.

### F-AIR-04 Taxi network + player-built routes
- **Status:** SHIPPED. (Live issue of a route in a running game was only verified by unit test `hard_difficulty_requires_player_chosen_taxi_route`, not played; builder UI was screenshot-verified.)
- **Behaviour:** `TaxiNet::build(ap)` (`src/sim/taxinet.rs`) is rebuilt on airport change (`rebuild_for_current_airport`). SFO: ~985 nodes, 1309 edges, 60 `Gate` nodes (ids like `G_G10`), 6 `RemoteStand`, no authored `HoldShort` nodes (derived at runtime). Public API: `neighbors, label, is_runway_edge, is_runway_node, nearest, validate_route, taxiways_along, gate_name`, plus maps `adj, pos, runway_labels, hold_short, gates`. Edge labels are taxiway letters ("A", "T", …) or runway designators ("10L", "1R").
- **Difficulty gating (`state/mod.rs:116-153`):** `auto_taxi()` = level `< 0.45` (one-click `TaxiToRunway/TaxiToGate` allowed; otherwise the command returns `Err("At this difficulty you must route the aircraft yourself…")`); `crossing_clearance()` = level `>= 0.25`; `hold_short_required()` = level `>= 0.5`; `ground_conflicts()` = level `>= 0.3`.
- **`AtcCommand::TaxiRoute {aircraft_id, nodes, hold_short}` (`sim/mod.rs:848`):** `validate_route(nodes)` must pass; aircraft phase must be arrival (`TaxiToGate`/`LandingRollout`) or departure-side (`AtGateTurnaround, Pushback, TaxiToRunway, TaxiToDeIce, HoldShort`). `nodes[0]` must be the aircraft's nearest node or within 90 m of it. Destination = assigned gate (arrival) or runway `node_a` (departure). Sets `player_route = true`, `route_final = (last == dest)`, `taxi_route = nodes`, `taxi_step = 1`, `taxi_cleared = true`, `pushback_cleared = true`, `hold_short_node = hold_short` only if `hold_short_required()`. Readback text: "taxi via <taxiways>[, hold short at X][ to the gate|to the runway]".
- **Following a route (`sim/mod.rs:1554-1687`):** ground speed fixed `18 kt * crew_mult`; the aircraft steers to the next node (`heading` lerp `3.8/s`, node reached within `14 m`; stand node within `0.8 m`, stand approach: speed `clamp(d*0.55, 2.5, 18*crew)`, final 30 m creeps straight with heading eased to the node's heading). Stops: (a) `entering_rwy` (edge `prev→next` is a runway edge and `before_prev→prev` is not) with `player_route && crossing_clearance && !cross_cleared` → `hold_msg = "holding short of runway X, request to cross"`; `CrossRunway` sets `cross_cleared = true` (reset on leaving the runway); (b) `hold_short_node == next` and distance to that node `< 34 m` → waits until `ContinueTaxi`; (c) ground separation: any other ground aircraft within `42 m` ahead with `cos(angle) > 0.62` → speed 0 and a Warning log (cooldown 30 s) "Holding for traffic ahead on the taxiway"; (d) route ended short of destination (`!route_final`) → waits with "at the end of the assigned route, request further taxi instructions".
- **End states:** `TaxiToGate` complete → `AtGateTurnaround`, `turnaround_timer_s = 70`; `TaxiToDeIce` → `DeIcing`, 10 s then `deiced = true` and re-route to `rw.node_a`; `TaxiToRunway` complete → `TakeoffRoll` if cleared (or showcase), `LineUpAndWait` if line-up cleared else `HoldShort`.
- **Pushback phase:** moves the aircraft backwards at the pushing tug's `speed_mps` (default 1.5) while a `VehJob::Pushing` vehicle is assigned; ends when `ground.pushback_done` contains it or the 70 s timer expires; then follows the player's route (if `player_route`) or auto-paths (A*, `find_taxi_path`) to de-ice (if needed) or the runway.
- **Controls:** radar route builder (F-UI-04).
- **Depends on:** F-WORLD-01, F-STORY-02.
- **Acceptance:** (1) At difficulty ≥ 0.45 the command `TaxiToGate` returns Err. (2) A route not starting at the aircraft's node is rejected with "Route must start at the aircraft's position (<node>)". (3) With `hold_short_node` set and difficulty ≥ 0.5, the aircraft stops within 34 m of it and nags until `ContinueTaxi`.

### F-AIR-05 Ground separation, hold-short, runway incursion
- **Status:** SHIPPED. Numbers and rules are inside F-AIR-02/03/04; collected here for the port: ground following gap `42 m`/`cos>0.62`; runway incursion = a `TakeoffRoll` aircraft and a `LandingRollout` aircraft on the same assigned runway within `900 m`, 40 s cooldown, `rep -10`; hold-short capture radius `34 m`; a `TaxiToGate` aircraft not yet taxi-cleared counts as occupying the runway for the "rwy_blocked" test.
- **Acceptance:** test `drone_in_the_way_stops_a_taxiing_aircraft` (`sim/mod.rs:2239`).

### F-AIR-06 Disasters / emergencies
- **Status:** SHIPPED (details in `src/sim/disasters.rs`, *DETAIL PENDING*: per-kind numbers).
- **Rules read so far (`sim/mod.rs:1235-1271`):** a random disaster fires every `rand(70..125) s` while none is active and mode is not showcase; kinds drawn uniformly from `DroppedBagRunway, MedicalEmergency, EngineFire, RadioBlackout, GearMalfunction, TowerPowerOutage`. `DroppedBagRunway` ends after its timer (+1 `total_bags_rescued`, caption "Ops Jeep retrieved…"); `Microburst` ends after its timer and sets weather Rain, wind 14 kt. Emergency aircraft handled → `total_emergencies_handled += 1`, caption "SAFE". `GrantEmergencyPriority` sets `cleared_to_land = cleared_for_takeoff = true`, tower alarm flash `6 s`, emits an `EmergencyPriority` exchange.

### F-STORY-01 Story mode (7 chapters + ending), Freeform, showcase
- **Status:** SHIPPED.
- **Game modes:** `GameMode::{Landing, Story, Freeform}`. `Landing` is the menu-background showcase (frozen clock, 5 auto-flowing aircraft, no clearances needed, no disasters, no captions). Story and Freeform are the playable modes.
- **Story chapters (`src/state/story.rs`):** ch | airport | start hour | initial weather | movements to finish | reward budget:
  1 ESUP "Arctic Dawn" 5.4 Clear 4 $650; 2 KSAN "Bayfront Squeeze" 10.5 Cloudy 6 $900; 3 LSGG "Alpine Crosswinds" 15.8 Snow 6 $1200; 4 KSFO "Dual Approaches" 17.5 Fog 8 $1500; 5 VHHX "Checkerboard Heartbeat" 19.2 Rain 8 $1850; 6 EGLL "Imperial Rush" 7.5 Cloudy 9 $2300; 7 KATL "The Golden Shift (Finale)" 18.0 Thunderstorm 10 $5000. Each chapter also has a `briefing` and `intro_captions` (speaker, badge, text) and a `completion_caption`.
- **Progression (`GameState::record_movement`, `state/mod.rs:337`):** each completed arrival/departure: `shift_movements += 1`, `profile.total_landings/total_takeoffs += 1`, `xp += 120`, `budget += 220`, `reputation = min(rep+0.8, 100)`, rank updated. When `shift_movements >= chapter.target_movements` in Story mode: `budget += reward_budget`, `xp += 350`, "PROMOTION" caption; chapters 1–6 start the next chapter (`start_story_chapter(n+1)`: sets airport/hour/weather, clears active captions, resets `shift_movements`, posts briefing (8 s) + intro captions (6.5 s each)); chapter 7 sets `story_completed` and `story_ending_triggered` (starts the StoryEnding cutscene, F-CINE-03) and unlocks all 28 airports.
- **Freeform (`start_freeform`):** player picks airport/hour/weather; weather auto-cycles (F-WORLD-04); the airport is added to `unlocked_airports`.
- **Starting profile (`PlayerProfile::default`):** callsign "FLUGLOTSE-01", rank "Trainee Controller", xp 0, budget 1500, reputation 92, alertness 100, unlocked: ESUP, KSAN, EGSS, EDDI, LSGG; swearing enabled.
- **Depends on:** F-AIR-01/02, F-WORLD-01.
- **Acceptance:** test `story_progression_to_ending` (`state/mod.rs:502`): driving every chapter's movement target in order completes the story, sets ending flag and unlocks 28 airports.

### F-STORY-02 Difficulty slider + scaling
- **Status:** SHIPPED. `Difficulty{level: f32}` 0.0..1.0, default **0.4** (`state/mod.rs:106`). Tier names: `<0.2` Trainee, `<0.45` Controller, `<0.7` Senior Controller, `<0.9` Supervisor, else Realistic Hell.
- **Derived values:** `traffic_mult = 0.35 + 1.35*level`; `auto_taxi = level < 0.45`; `crossing_clearance = level >= 0.25`; `hold_short_required = level >= 0.5`; `ground_conflicts = level >= 0.3`; `impatience = 0.6 + 1.1*level`; `penalty_mult = 0.5 + 1.2*level`. **Only `traffic_mult`, `auto_taxi`, `crossing_clearance` and `hold_short_required` change simulation behaviour.** `ground_conflicts()`, `impatience()` and `penalty_mult()` are read only by the difficulty description text in `src/desktop_ui/theme.rs:507-509`; the sim uses fixed constants for nagging and penalties (see F-AIR-03) and a ground-conflict (aircraft held behind another) costs **no** reputation in code (only a Warning log). The UI text "COST REPUTATION" / "Penalties x…" is therefore currently wrong — see Known Problems. Wrong-readback probability uses its own `level >= 0.7` test (F-AUDIO-02).
- **UI:** slider on the main menu (Story and Freeform tabs) and in the pause panel with the tier name and a list of what changes; persisted in `settings.cfg` next to the save file (not in the DFL1 save code — `SaveSnapshot` has no difficulty field).
- **Acceptance:** (1) 0.0 → Trainee, 0.44 → Controller, 0.45 → Senior Controller (auto_taxi false), 0.5 → hold-short enabled. (2) traffic_mult(0.4)=0.89.

### F-STORY-03 Reputation, scoring, shift stats, ATC log
- **Status:** SHIPPED. See F-AIR-03 for all penalty values. `ShiftStats {go_arounds, incidents, delays_s, clearances}` is accumulated and shown in the log tab. The ATC Log (`state.log`) holds `LogEntry` with the clock string `HH:MM:SSZ` (derived from `time_of_day_hours`), `LogKind`, callsign and text; kept to 600 entries. `brief_player()` (`sim/mod.rs:337`) posts a shift briefing at start. *DETAIL PENDING: briefing text.*

### F-STORY-04 Save codes, disk saves, settings.cfg
- **Status:** SHIPPED.
- **Save code format:** `"DFL1:" + base64_standard(JSON(SaveSnapshot))` (`state/mod.rs:427`). `SaveSnapshot {version: 1, mode, current_airport (ICAO string), time_of_day_hours, weather, shift_period, shift_movements, profile}`. `PlayerProfile` JSON fields: `callsign, rank, xp, budget, reputation, alertness, unlocked_airports (set of ICAO), upgrades (map UpgradeId → level), story_chapter, story_completed, total_landings, total_takeoffs, total_emergencies_handled, total_bags_rescued, swearing_enabled (default true)`. Import: prefix must be `DFL1:`; `Landing` mode loads as Freeform; resets tower idx to 0; sets `first_tower_entry_seen = true` (skips the entry cutscene); caption "Welcome back, <callsign> (<rank>)! Resumed at <ICAO>."
- **Disk save:** `save.dfl` in `%APPDATA%/dasFluglotsen/` (Windows) or `~/.local/share/dasFluglotsen/` (Linux) containing the save code; `settings.cfg` beside it holds difficulty and UI scale (`src/bin/desktop.rs`). *DETAIL PENDING: exact settings.cfg key names.*
- **Acceptance:** test `save_code_roundtrip` (`state/mod.rs:485`).

### F-STORY-05 Upgrades and airport transfers
- **Status:** SHIPPED. Seven upgrades (`src/state/upgrades.rs`), cost of next level = `base_cost * (current_level + 1)`, level cap `max_level`: AdvancedRadar "STARS+ Predictive Radar" 600/3; CatIiiIls "CAT-III Autoland Array" 800/3 (lets aircraft land in Fog); ExpressDeIce "Express De-Icing Fleet" 550/3 (`deice_mult = 1 + 0.35*lvl`); ExtraGroundCrew "Extra Ramp & Ground Crew" 500/3 (`crew_mult = 1 + 0.3*lvl` to ground ops, `1 + 0.25*lvl` to aircraft taxi speed/turnaround); EspressoBar "Barista Espresso Machine" 350/3 (alertness drain `/(1+0.4*lvl)`); HighSpeedShuttle "Airside Express Shuttle" 450/2; ArffRapidResponse "ARFF Rapid Crash Tender" 700/3.
- **Transfers (`unlock_or_transfer_airport`):** locked airport in Freeform costs `ap.unlock_cost` budget; in Story the player must progress. Transfer resets `current_tower_idx`, `shift_movements`, `shift_elapsed_s`, posts "Transfer Complete — Transferred to <name> (<city>) — <famous_for>".

### F-PLAYER-01 Tower cab + interactables
- **Status:** SHIPPED. All 15 interactables work in code (`sim/mod.rs:392-633`); none of the colleague/chat props has any gameplay effect beyond the effects listed.
- **Behaviour:** The player stands/sits in a circular glass cab (radius `tw.cab_radius_m`, KSFO tower ≈ 9 m class; all layout numbers scale with `s = cab_radius/9`). A crosshair focus picks the best interactable: candidate if `dist ≤ item.radius + 1.8` and look-dot `> 0.72`; score `= dist − dot·1.4`, lowest wins (`tower.rs` focus update). `E` = `Simulation::interact_focused()` (`sim/mod.rs:383`): first `world_interact()` (colleague relief in cab, see F-PLAYER-08), otherwise `interact_with(focused)`.
- **Interactables (cab-local x,y,z from cab centre, radius m) and effects:**
  | id | pos | r | effect |
  |---|---|---|---|
  | AtcComputer | 0,1.05,−4.4 | 2.3 | toggle computer UI (F-UI-03); refused while `player.is_away()` with caption "You are away from the console…" |
  | OfficeChair | 0,0.7,−3.1 | 1.8 | toggle seated; seated z = `−(edge_r−1.15)+0.1`, standing z = `−(edge_r−2.35)`, x=0; A/D spin chair 140°/s while seated (eye 1.28) |
  | CoffeeMachine | −4.2,1.1,2.2 | 2.0 | `coffee_brewing_s=3.2`; alertness `+24 + 12·EspressoBar_level` (cap 100) |
  | DonutBox | −3.3,1.05,2.5 | 1.8 | 6 donuts; each +8 alertness; at 0 left refills to 6 ("Marcus" caption) |
  | Elevator | 0,1.2,5.2 | 2.3 | opens elevator menu at Cab level (F-PLAYER-04) |
  | Binoculars | 2.6,1.3,−4.2 | 2.0 | toggle `binoculars_zoom`; FOV 62 → 18 ("3.5x") |
  | LightGun | −2.4,1.25,−4.1 | 2.0 | `light_gun_flash_s=1.6`; cycles colour `LightGunColor::next()`. If the *current* colour is Green and an aircraft has `EmergencyKind::RadioBlackout`: sets `cleared_to_land` (inbound/final) or `cleared_for_takeoff`, clears the emergency, `total_emergencies_handled += 1`, resolves the RadioBlackout disaster |
  | WindowBlinds | 4.2,1.5,−2.5 | 2.1 | `blinds_tint = 0.08 if tint>0.4 else tint+0.18` (cab glare tint; shader uniform) |
  | EmergencyAlarm | 4.0,1.4,2.2 | 2.1 | `alarm_flash_s=5`; every `FireTruck`/`Ambulance` ground vehicle gets `target_pos` = first emergency aircraft (else first runway centre), `beacon_on`, `speed_mps=24`; if active disaster is `TowerPowerOutage` → resolves it ("BACKUP GEN") |
  | DeskPlant | −1.4,1.15,−4.2 | 1.7 | `plant_watered += 1` (cosmetic) |
  | PaperAirplane | 1.3,1.05,−4.1 | 1.7 | spawns a projectile at eye height 1.45 m, 0.6 m ahead, velocity `(sin yaw·4.5, 0.7, −cos yaw·4.5)` m/s (cosmetic) |
  | WallClock | 2.5,2.1,4.2 | 2.4 | caption with local time, shift period, movements |
  | StickyNotes | −0.8,1.2,−4.45 | 1.6 | caption with `ap.famous_for` fact |
  | ShuttleCall | −1.6,1.25,4.9 | 2.2 | `call_shuttle()` → F-CINE-02 (single-tower airports: caption "single central tower"); `HighSpeedShuttle` upgrade halves cutscene duration |
  | SecurityPc | −7.5,1.1,1.7 | 2.2 | opens CCTV viewer (`cctv_open=true`, computer closed) → F-CCTV-02 |
  Per-radius sync of positions: `tower.rs:431-448`; default list `tower.rs:324-340`. Three colleagues: Elena (Ground Controller), Marcus (Local Controller), Chief Weber (Watch Supervisor) — they stand at fixed cab positions with idle chatter every `rand(22..38) s` each.
- **Cab geometry (collision) `cab_obstacles(r)`, `s = r/9`:** AABB list `[cx, cz, hx, hz]`: elevator core `[0, 5s, 2.05s, 1.1s]`; supervisor desk `[−3.3s, −0.9s+0.3, 1.4, 0.75]`; strip island `[3.3s, −0.9s+0.3, 1.1, 0.6]`; coffee island `[−0.38r−0.5, 0.34r, 1.7, 0.75]`; podium `[2.05, 0.46r−1.35, 0.6, 0.5]`; pillar `[0.42r, 0.32r, 0.35, 0.35]`; security desk `[−0.84r, 0.19r, 0.5, 1.15]`; four equipment racks at bearings 118/142/218/242° at radius `0.86r`, half-size 0.6. Player radius 0.35, colleague radius 0.55. Console arc: `z < 1 && hypot(x,z) > edge_r − 1.25` is blocked except in the door corridor (`edge_r = max(0.84 r, 4.4)`).
- **Controls:** `E` interact, `B` drone, `Tab` computer, mouse drag (LMB held) look, WASD/arrows move (see F-PLAYER-02), `H` relief hand-over (F-PLAYER-08), `X` stop tracking an aircraft.
- **Data:** `struct TowerSim` (`tower.rs`), `CabInteractable {id, local_pos, radius}`, `InteractableId` (15 variants above), `LightGunColor {Green, Red, White…}` with `.next()` and `.label()`.
- **Assets:** `tower_shell.glb` + procedural interior props in `scene.rs`; see F-WORLD-10.
- **Depends on:** F-STORY-05 (EspressoBar, HighSpeedShuttle levels), F-AIR-06 (RadioBlackout, TowerPowerOutage), F-GROUND-01 (emergency vehicles).
- **Acceptance:** (1) Looking at the coffee machine within 3.8 m shows prompt and pressing E sets alertness to `min(100, a+24)` (Espresso level 0). (2) With a NORDO aircraft and the light-gun colour at Green, E clears the emergency and the aircraft becomes cleared. (3) Walking into the elevator core AABB is impossible (collision test in `tower.rs`). (4) Donut box: 6 presses reduce count to 0, 7th press refills to 6.

### F-PLAYER-02 Cab movement, collision, seated camera, balcony
- **Status:** SHIPPED.
- **Behaviour:** `TowerSim::move_player(fwd, right, yaw_delta, pitch_delta, cab_radius, dt)` (called every frame while `player.cab_camera_active()`): mouse yaw/pitch (pitch clamp −78°..72°), movement at **4.2 m/s** in the look direction, per-axis sliding collision against `cab_blocked` and, once the player passes through the balcony door, `balcony_walkable`. Seated in the chair: no translation; A/D spin the chair at 140°/s. Eye height 1.68 (seated 1.28). Default FOV 62°; binoculars 18°; opening the computer eases FOV to 42° (`computer_zoom` smoothing 7.5/s). Default view pitch −11.5° (airport sync −10.5°); default yaw faces the airfield (runway-weighted 0.65 + terminal centroid 0.35).
- **Balcony:** door at `BALCONY_DOOR_DEG = 105°` bearing; balcony projects `BALCONY_OUT_M = 1.9 m`; `balcony_walkable`: inside the cab `r ≤ max(r_cab−1.4, 3.5)`; door corridor half-width 0.55; balcony ring from `edge_r` to `edge_r+1.9−0.35`. (Weather does not enter the cab: rain/snow particles are suppressed under the roof — see F-GFX-02.)
- **Elevator ride dip:** camera y offset `−sin(riding_s/3·π)·cab_y·0.72` during the cab-elevator animation; elevator door open while `riding_s < 0.8`.
- **Camera priority (final camera pose, `TowerSim::camera_world_pose`):** CCTV pose → `world_cam` (on-foot/buggy/elevator-terminal) → drone → cutscene → cab.
- **Controls:** W/A/S/D or arrow keys; LMB-drag look (`0.18°` per pixel, `bin/desktop.rs:710-714`); `E`; chair spin A/D.
- **Acceptance:** (1) 4.2 m/s forward for 1 s from open floor moves the player 4.2 m. (2) Player cannot enter any `cab_obstacles` AABB (inflated by 0.35). (3) Standing in the door corridor lets the player exit onto the balcony ring but not beyond 1.55 m from the glass edge.

### F-PLAYER-03 Camera drone
- **Status:** SHIPPED.
- **Behaviour:** `B` (when not away) → `toggle_drone()` (`sim/mod.rs:1903`): spawns at the player's eye `[tw.pos + local_pos, cab_height+1.6]` with the cab yaw/pitch; computer closes; refused in `Landing` mode and during cutscenes. While active the drone replaces the camera; mouse look (pitch ±85°); WASD flies along view direction (strafe horizontal), Space up / Ctrl or C down. Speed **22 m/s**, **70 m/s** with Shift; altitude clamped 1.5..450 m (`tower.rs:750-761`). FOV 74°. No collision with anything.
- **Aircraft reaction (`sim/mod.rs:1343-1404`, only when the drone is active and not auto mode):** if the distance from an aircraft (point 4 m above its position) to the drone is `< length/2 + 22 m`: taxiing/pushback/hold/line-up → speed set to 0 every tick; if it was moving the callsign is queued for a complaint; takeoff roll/rollout → brakes `−75 kt/s`, aborted takeoff ends in `HoldShort` (clearances reset); inbound/final → `GoAround`, `go_arounds += 1`. Complaint caption (`drone_cd` 4.5 s), swearing variants depend on `chat_engine.swearing_enabled`; `rep −= 1.5`, `incidents += 1` per complaint (`sim/mod.rs:1829-1850`).
- **Controls:** `B` launch/recall, WASD, Space/Ctrl(C), Shift boost.
- **Acceptance:** test `drone_in_the_way_stops_a_taxiing_aircraft` (`sim/mod.rs:2239`): a drone 6 m above a taxiing aircraft stops it; moving it away lets the aircraft continue.

### F-PLAYER-04 Elevator (cab ⇄ terminal ⇄ ground)
- **Status:** WIP — logic + camera + menu implemented and unit-tested (`elevator_ride_round_trip`, `player.rs:2527`); never played interactively. Terminal level exists **only at KSFO** (`level_spot` returns `None` for other airports / secondary towers).
- **Behaviour:** `open_elevator_menu(from)` (E on the cab elevator, E at the terminal-level elevator door when within 3.6 m and |Δy|<1, or at the tower-lobby door within 4.5 m): refused during an existing ride or in `Landing` mode; computer closes; player enters `PlayerLocation::Elevator`, `Ride{phase: Menu}`, ding sound. Menu keys: `1` Terminal concourse, `2` Ground/apron, `3` Cab (`order = [Terminal, Ground, Cab]`), `Esc` cancels. Choosing the current level errors "You are already on this level"; a level that does not exist errors "No terminal is modelled at this airport". On choose: `phase = Moving`, `fade = 1`, caption "Doors closing — going to: …"; if leaving the cab without an active relief: Chief Weber caption + Warning log "Left the cab without handing over the position…".
- **Ride animation (`step_elevator`, `player.rs:1896`):** total `ELEVATOR_RIDE_S = 6.0 s`; movement window `u = clamp((t−0.9)/4.3)`, smootherstep `e = u³(6u²−15u+10)`; `y = y_from + (y_to − y_from)·e`; level heights: Cab = `tw.cab_height_m`, Terminal = 3.4 m, Ground = 0; eye `[tw.x, y+1.62+shake, tw.z]` looking along −Z (pitch −0.15/10); shake `0.0045·((sin 37t)+0.6·cos 23t)` while `0.9<t<5.2`; FOV 66°; fade-in 0.45 s, fade-out last 0.55 s; ding at `t > 5.0`. At 6 s → `arrive_at(to)`.
- **Arrival (`arrive_at`, `player.rs:1157`):** Cab: place at local `(0, 1.68, 2.9·s)` stepping z by −0.15 until not blocked, yaw 0, pitch −6, elevator door open, if relief active → `take_back()`, if away > 20 s a "Back at the console after XmYYs — N aircraft waiting" caption (N = wait_s > 10). Terminal/Ground: `OnFoot` at the level spot (`tower_elevator_car` entry for Terminal; `tower_ground_door` spot for Ground), `arrive_lock_s = 0.9`, fade ≥ 1.
- **Data:** `PlayerLocation{Cab,Elevator,OnFoot,InBuggy}`, `Level{Cab,Terminal,Ground}`, `Ride{phase,t,from,to}`; walk map entries `tower_elevator_car`, `tower_elevator_exit` (F-WORLD-09).
- **Acceptance:** (1) Ride cab→ground ends after exactly 6.0 s of sim time in `OnFoot` at the ground door spot. (2) Leaving the cab with `relief.active == false` logs a Warning. (3) At a non-KSFO airport choosing Terminal returns the error string above.

### F-PLAYER-05 On-foot movement (horror-game style)
- **Status:** WIP — implemented and unit-tested (`walking_speed_is_slow_and_ramps`, `sprint_drains_stamina_and_crouch_is_slow`, `walking_into_a_wall_stops_and_never_tunnels`, `stairs_change_height_and_the_door_passes`, `aircraft_are_solid_and_buggy_stops`); never played interactively on a real GPU. KSFO has the full walk map; other airports only have the outdoor part (no terminal).
- **Numbers (`player.rs:20-36`):** walk **1.6 m/s**, sprint **2.6 m/s**, crouch **0.8 m/s**, backward ×0.75, body radius 0.30, height 1.75, step-up 0.55 m; eye stand 1.7, crouch 1.1, sit 1.15; acceleration 5.5 m/s², deceleration 7.5 m/s²; crouch blend 6/s; eye-height smoothing `9/s`; stairs eye follow `11/s`; sit blend 3/s; look smoothing: input accumulated and released with `k = 1−exp(−dt/0.055)` (≈55 ms weighty feel), pitch clamp ±80°. Elevator arrival input lock 0.9 s; stun (jet blast) input lock.
- **Stamina:** 1.0 full; sprint requires moving forward (`fwd > 0.2`), not exhausted, crouch < 0.3; drains `0.22/s`; after sprinting a 1.2 s delay then regen `0.14/s` (`0.08/s` while exhausted); reaching 0 → `exhausted` (no sprint) until stamina > 0.3. Breath sound events every 1.0 s (sprinting with stamina < 0.45) / 1.5 s (exhausted), strength `clamp(1−stamina, 0.2, 1)`.
- **Movement & collision:** wish vector normalised; velocity ramps toward target with the above accel/decel; move substepped ≤ 0.12 cm… precisely `n = clamp(ceil(dist/0.12), 1, 24)` sub-steps per frame; each sub-step tries the full move, then x-only, then z-only; depenetration via `Walk::resolve` (terminal rooms/walls/boxes), grounded aircraft shapes (fuselage capsule radius `max(0.05·L, 1.2)` + wing OBB half `[span/2, 0.065 L]`; only when aircraft y ≤ 6 m), ground vehicles (OBBs 1.5×5.0 for bus/fire/de-ice, 1.4×4.2 for fuel/loader/stairs, 0.8×1.6 crew buggy, 1.2×2.6 other), parked buggies, and outdoor buildings (`StaticWorld::building_hit`); `standable()` rejects moves where floor step > 0.55 or outside map bounds, and (when y < 1) steps into terminal footprints without a room. A blocked sub-step halves velocity; if actual speed < 35 % of intended velocity is multiplied by 0.8.
- **Footsteps:** stride 0.78 m walking, 1.0 m sprint, 0.6 m crouched (`step_phase += moved/stride`); event per integer phase; volume 0.62 / 1.0 / 0.35; surface from room (`Walk::surface_in`), stairs/bridge → Metal, else paved → Asphalt, else Grass.
- **Camera (`foot_camera`):** head-bob `amp = (0.010+0.030·speedf)·(1.5 if sprinting)`, `bob = −amp·(1+cos 2π·phase)/2`; roll sway `0.55°·sin(π·phase)·speedf`; lateral sway 0.010 m; idle breathing `0.0032·tired·sin(1.7t)` (tired ×2.5 if exhausted); pitch bob `0.11·sin(1.25t)·tired + 0.25·speedf·cos(2π·phase)`; sprint FOV kick +5° (smoothed 4/s, only when speed > 1.9 m/s); base FOV 62°; stun pulls eye down 0.55 m and rolls up to ~26°.
- **Controls:** W/A/S/D, mouse (LMB-drag look), Shift sprint, Ctrl/C crouch, Space brake (buggy), E interact, F flashlight, G drop item, R radio menu, H relief (cab only), 1–5 menu picks, Esc closes menus.
- **Hazards from the player:** an on-foot player outdoors on the ground is a `Hazard{r=0.6, moving}`; jet-blast/incursion rules in F-PLAYER-07.
- **Acceptance:** (1) Holding W from standstill reaches 1.6 m/s after ≈0.3 s and never exceeds it. (2) Sprinting from full stamina lasts `1/0.22 ≈ 4.5 s` then forces exhaustion. (3) Walking 10 s into a wall never crosses it (no tunnelling at 5 fps). (4) Crouch speed is 0.8 m/s and eye 1.1 m.

### F-PLAYER-06 Flashlight + carried items
- **Status:** WIP.
- **Behaviour:** Two world items spawn at the cab gear station: Flashlight at `(tower.x−0.45, cab_h+0.08, tower.z+3·s)` yaw 20°, handheld Radio at `(+0.45, …)` yaw −15° (`reset_player_for_airport`, `player.rs:1090-1094`). `E` on a focused item (≤2.4 m, |Δy|<1.5, look-dot>0.9) picks it up. `F` toggles the flashlight (needs item held; dead battery → "The batteries are dead"); `G` drops the first held item 0.7 m ahead (0.6 m ahead in cab) and turns the flashlight off. Battery 1.0 drains `dt/720 s` while on (12 min); at 0 the light goes off.
- **Beam (`flash_beam`):** only outside the cab; source = eye + 0.18 m right, −0.14 m; direction = look; intensity `k`: normal `1 − 0.03·(0.5+0.5 sin 31t)`; battery < 0.2 → `0.62 + 0.3·(b/0.2) + 0.18·sin(23t)cos(7.3t)` plus a dropout ×0.25 when `fract(1.7 t) > 0.93`. Renderer consumes it as a spot light with cookie/cone (see F-GFX-07/F-GFX-01 shader uniform `flash`).
- **Acceptance:** (1) Flashlight on for 720 s empties the battery and switches off. (2) `F` without the item shows the "not carrying a flashlight" caption only when away from the cab.

### F-PLAYER-07 Buggies, jet blast, incursions
- **Status:** WIP — physics unit-tested (`buggy_has_a_speed_cap_and_turns_in_a_small_circle`, `aircraft_are_solid_and_buggy_stops`, `jet_blast_is_behind_an_accelerating_aircraft`, `aircraft_stop_for_a_person_ahead`); not driven interactively. Driver figure and some first-person geometry issues in Known Problems.
- **Spawn:** up to 4 buggies per airport: two at the tower base (`spot` ∓6 m x, −3 m z; headings 90°/270°), plus buggies behind the stands 46 m from the 1st and 5th gate farther than 90 m from the tower (offset 7 m sideways); each placed by a free-spot ring search (2.5 m steps, 12 angles, 10 rings) avoiding buildings/terminal; paints `[0.95,0.95,0.96] [0.98,0.78,0.08] [0.15,0.45,0.80] [0.90,0.30,0.10]`.
- **Driving (`step_buggy`):** wheelbase 1.9 m, body circles r 0.82 at −0.95/0/+0.95 m, OBB half 0.82×1.55 for obstacle tests; eye at `pos + 0.18 fwd − 0.36 right`, height 1.28. Speed cap from `StaticWorld::speed_cap(pos)` (**25 km/h = 6.94 m/s on taxiway, 40 km/h = 11.1 m/s service road** per feature text; hard clamp 11.1 forward, 2.5 reverse). Accel: throttle `2.6·thr·(1 − v/cap)`; over the cap −3.0; coming from reverse +5; reverse throttle −1.9; braking while moving forward −5.5 (throttle) or −8.0·sign(v) (Space); coast `−0.9·sign(v) − 0.12 v`. Steering: wheel smoothing 3.2/s; lock `0.56 → 0.17 rad` over 0..8 m/s; yaw rate `v/WB·tan(δ)`; (≈3 m radius from standstill). Collision: if the new pose's clearance < −0.02 and not better than old: stop dead with rebound `−0.12 v`; `Bump` event when |v| > 1.5 (caption + sound, cooldown 1.2 s). Camera: first person, FOV `68 + 3·|v|/11`, head turn ±115° relative to the body (re-centres at `0.5·min(|v|/5,1)` per s), pitch −60..+40, rumble `0.006·min(|v|/7,1)·(sin 31t + 0.5 sin 47t)`, pitch dip `−0.35·accel`, roll `−steer·min(|v|/8,1)·1.6°`.
- **Enter/exit:** E near (≤3.6 m, look-dot > 0.55) → `enter_buggy` (caption with controls); E → `exit_buggy` steps to driver's side 1.6 m (fallbacks right, ±2.4 m front/back) where no building/terminal is.
- **Aircraft reactions (`react_to_hazards`):** hazards = on-foot player (r 0.6) and every occupied or >10 m-from-home buggy (r 1.6). Taxiing/pushback aircraft: blocked if the hazard is ahead (in direction of travel) within `L/2+60 m` (pushback `L/2+45`), laterally within `min(span/2, 24)+3.5 m`, or closer than `L/2+6`; they brake `−34 kt/s` and stop; caption by `chat_engine` (swearing variant) at most every 5 s, `rep −1` per 15 s. Takeoff roll/rollout with a hazard on the same runway up to 1400 m ahead → hard brake `−75 kt/s`, takeoff becomes `HoldShort` (rejected). Inbound/final cleared to land with a hazard on its runway within 5200 m and y<900 → `GoAround`. Abandoned buggy blocking an aircraft for >18 s is towed back to `home` (`rep −1`, "Ramp Control" caption).
- **Jet blast (`blast_params`/`jet_blast_at`):** applies only to aircraft with y ≤ 5: takeoff roll thrust `0.55 + min(speed/110, 0.45)`; moving taxi 0.14; holding/line-up 0.09; length `14 + 150·t²` m; cone behind `0.3 L` with half-width `5 + 0.22·behind + 0.08·span`; intensity `t·(1−behind/len)·(1−0.5·lat/half)`. When > 0.04: shove `= intensity·11` m/s·4/s (on foot: `push` capped 9 m/s, decays `exp(−2.2 dt)`; buggy: shifted 0.7×, slowed, heading noise ±30°/s·intensity); `blast += intensity·1.6 dt`; intensity > 0.3 (cooldown 6 s): sound, stun 1.6 s on foot, `rep −2`, incident, caption; `blast > 2.4` on foot → `rep −5`, "medics" caption, teleported to ground door.
- **Runway incursion by player:** standing on a runway (rectangle half-length `L/2+15`, half-width `w/2+6`) that has an active aircraft (rolling, or cleared-to-land within 5200 m) → once per 30 s per runway: `rep −8`, incident + log + caption.
- **Controls:** W/S throttle/reverse, A/D steer, Space brake, mouse look, E exit, F/R/G still work.
- **Acceptance:** (1) Buggy on a service road tops out at 11.1 m/s (≈40 km/h); on taxiway 6.9 m/s. (2) Driving into an aircraft/building stops it (`speed ≈ −0.12·v`). (3) Parking a buggy ≥ 10 m from home on a taxiway an aircraft needs for > 18 s tows it and costs 1 reputation. (4) Standing 30 m behind a rolling aircraft at 100 kt produces a shove and a −2 reputation incident.

### F-PLAYER-08 Relief controller / colleague handover
- **Status:** WIP — fully implemented (`sim/colleague.rs`) and unit-tested (`handover_then_return_takes_the_position_back`, `leaving_without_handover_costs_reputation`); the crisis/blunder tuning has not been playtested.
- **Hand over:** in the cab, look at a colleague (≤3.8 m, look-dot > 0.9; `compute_cab_focus`) and `E`, or `H` (nearest colleague). `hand_over(idx)`: refused in Landing or if already active. Colleague `skill = clamp(0.28 + 0.7·r^0.8, 0.25, 0.98)` with `r = rand(0..1)`; `blunder_s = 70 + skill·260 + rand(0..60)`. Captions + Info log "Anything that goes wrong now is on your record".
- **Colleague work loop (`step_relief`, runs first in `tick`):** `think_s = 5.2 − 3.2·skill + rand(0..1.5)` between decisions. Each decision (`relief_decide`): `miss = rand > 0.55+0.45·skill`; `careless = rand > 0.3+0.7·skill` (skips safety checks). Aircraft order: final-approach first, then longest waiting. Per aircraft: inbound uncleared and `< 5200 m` → ClearLand if `careless || !runway_busy`; stationary `TaxiToGate` without taxi clearance → `TaxiRoute` along `find_taxi_path`; gate turnaround ended → `TaxiRoute` to `rw.node_a`; `hold_msg` contains "cross" → CrossRunway if `careless || !runway_busy`; TaxiToRunway uncleared → route; `HoldShort` → ClearTakeoff if `careless || (!runway_busy && !arrival_close<3200 m)`; `LineUpAndWait` → ClearTakeoff if `careless || !arrival_close`. If `miss` the command is skipped with 50 % chance. `handled += 1` per issued command. `runway_busy` = another aircraft on that runway in TakeoffRoll/LineUpAndWait/LandingRollout or uncleared stationary TaxiToGate.
- **Crisis:** `waiting = aircraft with wait_s > 25`; `capacity = 1.5 + 3.5·skill`; if `waiting > capacity` → `overwhelmed_s += dt` else decays `0.5·dt`; trouble when `overwhelmed_s > 14` or `blunder_s <= 0`; then `crisis_s = 35 + 55·skill + rand(0..20)` s. While a crisis runs the colleague phones every 16 s with 3 escalating lines (thresholds at 60 % and 30 % of the total). At 0: `relief_blunder()`: clears an uncleared hold-short aircraft onto a busy runway (if any), `incidents += 1`, `rep −= 15`, `relief.disasters += 1`, Incident log "(-15 reputation)"; then `crisis_s = None`, `blunder_s = 80 + 200·skill`, `overwhelmed_s = 0`.
- **Take back:** `E` on the colleague again, `H`, returning via the elevator (auto `take_back`). If a crisis was active (saved): Score log + `rep +1 (cap 100)`; else Info log.
- **While away without handover** (`player_consequences`, `player.rs:2119`): unattended time `unattended_s` accumulates only if `!relief.active`; supervisor phone call at `unattended_s > 45` (cooldown 45 s, 28 s after 150 s) with 3 text tiers (<100 s, <200 s, else) and `rep −= (0.5 + min(t/120, 2)·0.5)·min(max(waiting,1),4)·0.5`; at `> 240 s` once: write-up `rep −6`, incident.
- **Data:** `ReliefState {active, colleague, skill, on_duty_s, crisis_s, crisis_total_s, handled, disasters, …}` on `Simulation.relief` (not persisted in saves).
- **Acceptance:** (1) After `hand_over`, `relief.active` is true and within ≈5 s the colleague issues a clearance for a waiting final-approach aircraft. (2) `take_back` clears `active`. (3) Leaving without handover for > 45 s costs reputation and logs "Position unattended…". (4) Forcing `skill=0.25` yields `crisis_s ≈ 49–69 s`.

### F-PLAYER-09 Handheld radio quick-menu
- **Status:** WIP (logic tested by `portable_radio_clears_the_longest_waiting`; UI overlay in F-UI-07).
- **Behaviour:** `R` (only when away from the console, requires holding the Radio item) toggles a menu of up to 5 entries from `radio_options()`; `1–5` (digit keys) call `radio_issue(n)` → `issue_command` and caption "Transmitted: …". Entries sorted by `wait_s` descending: `ClearLand` (final/inbound, uncleared, < 7000 m from threshold), `CrossRunway` (hold_msg contains "cross"), `ContinueTaxi` ("continue"), `TaxiRoute` along `find_taxi_path` to gate (arrivals) / `rw.node_a` (departures or end of turnaround; "push and taxi"), `ClearTakeoff` (HoldShort/LineUp not cleared). Does not clear flights through `TaxiToRunway`→line-up.
- **Acceptance:** with 3 aircraft needing clearance, entry 1 is the one with the largest `wait_s`; pressing `1` clears it.

### F-PLAYER-10 Terminal interactions (coffee, benches, flight boards, talk, jetbridge door)
- **Status:** WIP — logic only; not screenshot-verified in play.
- **Behaviour (`compute_focus`/`world_interact`, `player.rs:1642-1790`, 1483-1565):** boxes of the walk map within 3.2 m, same floor (|y0−y| ≤ 1.2) and within 1.7 m surface distance: kind `gate_seating|seating|bench` (look-dot > 0.5) → "Sit down" (seat snapped to the bench, yaw = bench yaw; any move key or `E` stands); `shop|shop_counter|kiosk|food_court` (look-dot > 0.6) → "Buy a coffee" (+10 alertness, cycles 3 barista lines, counts `coffees`); `flight_board` (> 0.6) → opens FIDS overlay (`departures_board()`: flight, destination-ish, gate, runway, status text by phase: BOARDING mm:ss / GATE CLOSED / PUSHBACK / TAXIING / READY - AWAITING CLEARANCE / DEPARTING / DEPARTED / LANDING / ARRIVED); talk points (props of kind `K_TALK`, within 3 m, look-dot > 0.8) → random of 14 `TALK_LINES` (friendly or "Grumpy passenger"); `jetbridge_door_<gate>` entries (< 3.6 m, look-dot > 0.7) → caption about the boarding bridge (docked if a jetbridge for that gate has `extension > 0.9`).
- **Acceptance:** each interaction shows the prompt text above when the player is within range and looking at it; the FIDS closes with `E` or `Esc`.

<!-- SECTIONS-END -->

## Changelog
2026-12-14  ALL  FEATURES.md created: status table only (partial commit); detail sections follow in subsequent commits.
2026-12-14  F-AIR-01..06, F-WORLD-04/05, F-STORY-01..05  detail sections written (batch 1)
2026-12-14  F-PLAYER-01..10  detail sections written (batch 2)
