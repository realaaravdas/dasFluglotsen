# dasFluglotsen — Port-Ready Feature Specification

Source of truth for porting the Rust game (wgpu 30 + winit + egui 0.38, repo `realaaravdas/dasFluglotsen`, branch `claude/beautiful-mayer-28v8qu`) to Unreal Engine 5.
Every statement here was read from code (`file:line` references are to the revision that introduced this file) or from work performed in the session that produced it. Where something is half-built the missing half is named.

> **Document state:** first commit is intentionally partial. Sections marked `(DETAIL PENDING)` have a status row but their long-form section is still being written. See `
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

## Feature sections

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

## Changelog` at the bottom for what has been filled in.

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
2026-12-14  F-AIR-01..06, F-WORLD-04/05, F-STORY-01..05  detail sections written (batch 1)
