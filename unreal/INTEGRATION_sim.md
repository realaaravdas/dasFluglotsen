# INTEGRATION - sim package

Plain C++17 in `Source/DasFluglotsen/Dfl/` (no Unreal includes). Tests: `make -C unreal/Tools/coretests test` (60+ tests, all green; includes a 30 game-minute KSFO soak).

## 1. What was built
| File | Content |
|---|---|
| `sim_api.h` | Contract + **additive** extensions (all after the original `Simulation` members; `Aircraft` gained `blocked_s`, `ignore_sep_s`). |
| `ground_types.h` | `GroundVehicle`, `Jetbridge`, `GroundPerson` (+ enums) - data for the renderer. |
| `taxinet.h/.cpp` | `TaxiNet` (adjacency+labels, runway edges, derived hold-short nodes, nearest, validate_route, taxiways_along), A* `find_path`, geometry helpers (`dist2d`, `heading_to`, `lerp_angle_deg`, `unit_fwd/rgt`). |
| `env_model.h/.cpp` | Sun model/weather/ATIS/shift pure functions (`env_sample`, `env_sun_elev`, `visibility_for_weather`, `altimeter_for_weather`, ...) + `EnvironmentSim` (ambient highway/ship/maglev traffic). |
| `ground.h/.cpp` | `GroundOps`: fleet, dispatch, tug pushback, baggage, fuel, de-ice, fire/ambulance, people, jetbridges + pure choreography (`fuel_phase`, `chock_phase`, `bag_*`, `push_speed`, `plan_route`). |
| `sim.cpp` | `Simulation` public API, clock, weather cycle, ATIS, spawn timer, tick order. |
| `sim_spawn.cpp` | `spawn_aircraft`, `usable_gates`, `fit_type`, initial traffic (8 aircraft like the Rust scene). |
| `sim_aircraft.cpp` | `step_aircraft` port: approach/flare/landing/rollout, taxi following, crossing/hold-short, separation, turnaround, pushback, takeoff, climbout, go-around, nagging, penalties, incursion, drone/hazards. |
| `sim_commands.cpp` | `issue()` for every `CmdKind`. |
| `sim_disasters.cpp` | 7 disaster kinds, light gun, emergency alarm. |
| `sim_phrases.h/.cpp` | **All radio text lives here** (swap/replace with the ChatEngine). |
| `sim_impl.h`, `sim_util.h` | internal state, PCG32 `Rng`, `type_info()`. |
Tests: `tests/test_taxi.cpp, test_env.cpp, test_sim_core.cpp, test_sim_ground.cpp, test_sim_disasters.cpp, test_sim_soak.cpp, test_sim_fixture.h`.

## 2. How the integrator wires it
```cpp
#include "Dfl/sim_api.h"   // plus "Dfl/taxinet.h" if you need TaxiNet, "Dfl/env_model.h" for pure sun functions
dfl::Database Db; Db.load_tables(DataDir);
dfl::AirportDef Ap; dfl::Database::load_airport(DataDir, "KSFO", Ap);
auto Sim = std::make_unique<dfl::Simulation>(&Db, Seed);   // Db and the Simulation must outlive each other's use; Db is only read
Sim->set_mode(dfl::SimMode::Freeform);                      // default Freeform; Story = no weather cycling; Landing = menu showcase
Sim->set_clock_hours(h); Sim->set_weather(w); Sim->set_difficulty(level);
Sim->load_airport(Ap);                                      // copies Ap; rebuilds net/ground/env and spawns the initial scene
// every frame (before UI/render read it):
Sim->tick(DeltaSeconds);                                    // internally clamps dt to 0.1 s (like the Rust)
for (auto& E : Sim->drain_radio())     -> comms/TTS         // RadioEvent{from, callsign, text, urgent}
for (auto& M : Sim->drain_movements()) -> story progression // MovementEvent{is_landing}
for (auto& N : Sim->drain_notices())   -> caption queue     // shift handoff, ATIS update, MAYDAY, FOD, power out, ...
```
* Commands: `Sim->issue({CmdKind, aircraft_id, runway_idx(-1=keep), nodes, hold_short})`, result `.ok/.message` (readback or refusal reason). Route builder: `neighbors, node_pos, nearest_node, edge_label, validate_route`.
* State the sim owns and the state package must mirror/push: `profile()` (reputation/xp/budget; `set_profile` to restore a save), `stats()` (go_arounds, incidents, clearances, movements, delays_s), `totals()` (landings, takeoffs, emergencies, bags), `log()` (capped 600), `clock_hours()`, weather, ATIS letter/altimeter, `alertness()`.
* Push in each frame/when changed: `set_upgrades({cat_iii_ils, extra_ground_crew, express_deice, espresso_bar})`, `set_time_scale`, `set_wind`.
* Environment for the renderer: `sun_direction() sun_color() ambient_color() night_factor() aurora_strength() visibility_m() power_outage()`; `ambient_traffic()` for cars/ships/maglev. Ground ops: `ground_vehicles() jetbridges() ground_people()` and `dfl::fuel_phase/chock_phase/bag_stage/push_speed` from `ground.h`.
* Player-side hooks: `set_drone(active, pos)`, `set_hazards({...})` + `drain_hazard_hits()`, `use_light_gun(green)`, `press_emergency_alarm()`, `trigger_disaster(kind)` / `trigger_disaster_forced(kind)` (story KATL: `Microburst`).
* Scripted scenes/tutorial: `set_spawn_enabled`, `set_random_disasters`, `clear_traffic`, `spawn_now`, `find_mutable`.
* Tick order recommendation: player/world input -> `Sim->tick` -> drain events -> UI/render. Build.cs: nothing (no new modules); all files are plain C++ under `Dfl/` (UBT globs them; `-fno-exceptions/rtti` clean).
* Unit conventions: Rust frame (x east, y up, z south), compass headings; convert to UE as per TEAM.md.

## 3. Deviations from the Rust (all deliberate)
1. **RNG** is PCG32; Rust `StdRng` stream is not reproducible (distributions/ranges are identical).
2. **Gate fit** ignores building footprints (not in the exported JSON); only the neighbouring-stand wing-tip test is applied.
3. **Taxi deadlock breaker**: Rust head-on/cyclic ground conflicts stall forever until the player intervenes. After 40-56 s blocked the aircraft ignores separation for 25 s and logs "Taxi conflict cleared by ramp control". (Found by the soak test: KSFO jammed at ~(-520,500) otherwise.)
4. **Command phase guards**: `TaxiToRunway`/`SendToDeIce` only for departure-side phases, `TaxiToGate` only for `TaxiToGate/LandingRollout`, `GoAround` only on approach (Rust let any aircraft be teleported into a taxi/go-around phase). Rejections return `ok=false`.
5. **Aircraft emergencies end** also when the target aircraft vanishes (3 go-arounds) or, with no target, after the informational 36 s (Rust could block all later disasters forever).
6. Log `callsign` field = radio callsign everywhere (Rust used the first word of the message for Instruction entries). Default mode is `Freeform` (Rust default `Landing`).
7. Drone/hazard captions use the clean (non-swearing) text; swearing variants belong to the comms layer. The abandoned-buggy tow logic in `player.rs::handle_player_hits` is NOT ported (player package).
8. `Landing` showcase mode: no radio events for movements/captions, as in Rust.

## 4. Untested / at risk
* No Unreal compile is possible here; this package has no Unreal code. Everything compiles with `g++ -std=c++17 -Wall -Wextra -fno-exceptions -fno-rtti`.
* Per-frame cost: `step_aircraft` is O(n^2) in aircraft only for ~12 aircraft; `GroundOps::tick` copies the vehicle vector once per tick (~60 vehicles). A* runs on events only (dispatch/landing end), about 1-3 ms on KSFO.
* Phraseology in `sim_phrases.cpp` is intentionally basic (digits, not spoken numbers).
* Soak verified on KSFO/EGLL/KSAN with the test AI only; story-mode scripted flows (chapter weather, KATL Microburst) are exercised by unit tests, not played.

## 5. Not ported / left to others
* `AirportShuttle` vehicle is inert (as in Rust); dropped-bag mini-game vehicle states (`BaggageState`) are data only (the Rust tick never used them either).
* Tower/camera/player-world logic, colleague/relief, CCTV (other packages). Captions/ChatEngine (state-comms): consume `drain_radio()/drain_notices()`.
* Wrong-readback / correction timers (F-AUDIO-02) live in the ChatEngine; the sim exposes `profile` mutation only via `set_profile` (push a -0.5 by reading `profile()` and calling `set_profile`).
