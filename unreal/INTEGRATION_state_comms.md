# INTEGRATION - state-comms package

Plain C++17 in `Source/DasFluglotsen/Dfl/` (namespace `dfl`, no Unreal includes). `make -C unreal/Tools/coretests test` = 67 tests green.
Everything is checked against the real Rust code through golden fixtures (`Tools/coretests/tests/fixtures/*.json`, regenerate with
`Tools/save_fixtures.sh`, needs cargo; `save_codes.json` changes on each regeneration because Rust writes hash sets in random order).

## 1. What was built
| File | Content |
|---|---|
| `comms_rng.h` | `StdRng`: bit-exact rand 0.8 StdRng (ChaCha12, `seed_from_u64`, `gen_range` usize / i32 inclusive, `gen_bool`). Same seed + same call order = same lines as the Rust game (it seeds with `42_1337`, `GAME_RNG_SEED`). |
| `comms_normalise.h/.cpp` | `src/audio/normalise.rs` port (text -> spoken tokens, digits `tree/fower/fife/niner`). Needed for speech-duration estimates; the voice layer can reuse `speech_normalise`. |
| `captions.h/.cpp` | `CaptionQueue` (F-AUDIO-01, §A5): half-duplex RADIO, LOCAL overlap, priorities, gaps, TTL, caps, dedupe, chain (call+readback), `take_started`, `set_spoken_duration`, `estimate_speech_s`, `infer_speaker_kind`, `voice_key_for`. Replays 5 Rust-recorded scenarios (heavy load, ordering, nags, misc) step for step. |
| `chat.h/.cpp` | `ChatEngine` (F-AUDIO-02): inbound/ramp/clearance/emergency/colleague/baggage/handoff generators, `gen_exchange` with wrong readbacks at difficulty >= 0.7 + `tick_corrections`, `fmt_callsign`, `airport_freq`, `atis_word`. ~1500 recorded Rust lines match exactly. |
| `comms.h/.cpp` | `Comms` facade: situation -> text -> queue (see 2). |
| `story.h/.cpp` | 7 chapters (`story_chapters()`, `get_chapter`), `ShiftPeriod`, `weather_name/weather_from_name` (uses the contract `WeatherType`), `shift_period_for_hour`. |
| `upgrades.h/.cpp` | catalogue, `upgrade_cost`, effect multipliers (`upgrade_deice_mult` ...). |
| `state.h/.cpp` | `GameState`, `PlayerProfile`, `rank_for`, difficulty free functions, story progression, `buy_upgrade`, `unlock_or_transfer_airport`, ATIS advance, ATC log (600 cap), `brief_player`, `toggle_swearing`. |
| `save.h/.cpp` | DFL1 codes (base64 + serde-compatible JSON incl. ryu float text), `GameSettings`/`settings.cfg` (`difficulty=%.3f`, `ui_scale=%.3f`), save paths, `AutosaveTimer` (10 s). Rust imports C++-written codes (verified with `save_fixtures --check`), C++ decodes Rust codes. |
| `story_tutorial.h/.cpp` | 15 tutorial steps as data + `Tutorial` progression (start/next/prev/skip/update(computer_open)). UI draws the card. |

## 2. Wiring (game mode)
Own one `dfl::GameState state;` and one `dfl::Comms comms;` (or use `state.captions`/`state.chat_engine`: both exist in `GameState`; **use only one
pair** - the recommended one is `Comms`, then ignore `state.captions`/`state.chat_engine` except `state.profile.swearing_enabled`, or
construct `Comms` and call `comms.set_swearing(...)`). `state.set_airport_catalogue(db.airport_index)` once after loading the Database.

```cpp
#include "Dfl/comms.h"   // brings state.h, chat.h, captions.h
// start:  state.start_story_chapter(state.profile.story_chapter) | state.start_freeform("KSFO", 14.f, WeatherType::Clear);
//         state.brief_player(icao);  sim.set_difficulty(state.difficulty.level);
// each tick (dt = real sim dt, clamp to 0.1 like Rust):
CommsWorld w = CommsWorld::from_state(state, &airport);          // airport = loaded dfl::AirportDef
comms.ingest(sim.drain_radio(), w.clock_min);                    // sim RadioEvents (final text) -> queue
comms.tick(dt);                                                  // queue pacing + readback-error timers
for (const StartedTx& tx : comms.take_started()) voice.Play(tx); // tx.text/speaker_kind/voice_key/signal; audio then calls
                                                                 //   comms.set_spoken_duration(tx.id, clipSeconds)
for (const std::string& cs : comms.take_expired_corrections()) { rep -= 0.5f; state.log_event(LogKind::Warning, cs, "Readback error never corrected (-0.5 reputation)"); }
// HUD: comms.captions.active (<=6, newest last), comms.captions.history (80, newest first); ATC log: state.log
// player commands:  CommandResult r = sim.issue(cmd);  if (r.ok) comms.say_command(cmd, *sim.find(cmd.aircraft_id), detail, w);
// new aircraft / events the sim reports: comms.say_new_aircraft(ac, inbound, w); say_go_around; say_emergency; say_ambient_emergency("FOD"|"POWER"|"MICROBURST", ...); say_baggage;
//   say_colleague (every 22-38 s per colleague); say_emergency_resolved; Comms::atis_update_text / shift_handoff_text for System captions
// completed movement:  state.record_movement(is_landing); state.log_event(LogKind::Score, cs, ...);  then comms.say_instruction(cs, Instr::handoff("ground"|"departure"), w, /*ambient*/true)
// day clock: state.time_of_day_hours += dt/45*state.time_scale; state.shift_period = shift_period_for_hour(...); on change state.advance_atis()
```
`CommandDetail` carries what only the sim knows (taxiway letters, gate/runway destination, hold-short, crossing runway, de-ice pad). Alertness drain uses
`upgrade_alertness_drain_mult(state.profile.upgrade_level(UpgradeId::EspressoBar))`; de-ice/crew speed: `upgrade_deice_mult`, `upgrade_ground_crew_mult`.
Save/load: `state.export_save_code()`, `state.import_save_code(text)` (then rebuild the world), `settings_to_text/settings_parse`, `save_paths_for_base(FPaths::ProjectSavedDir())`,
call `AutosaveTimer::tick(realDt, state.mode)` every frame. File I/O is the caller's (FFileHelper), this package only builds/parses strings.
Profile sync: `state.profile.to_sim_profile()` is the slim contract view; reputation penalties applied by the sim must be copied back into `state.profile.reputation`
(clamp 0..100) before saving - the Rust game kept a single profile, the port has two.

## 3. Risks / untested
- No Unreal glue in this package; nothing here touches the engine. MSVC: non-ASCII text uses explicit UTF-8 byte escapes (em dash, degree sign), no `__int128`, no exceptions/RTTI.
- Contract `Difficulty::traffic()` is declared in `sim_api.h` but defined by the sim package: it must equal `difficulty_traffic_mult` (0.35 + 1.35*level).
- Rust's colleague "heavy" test never matches type labels (B77W/A388/B74F) so only cargo counts; ported as-is (`Comms::colleague_text`).
- `Json` parser (shared) does not reject trailing garbage after the value; serde would. Parse error texts are approximations of serde's (prefix `Corrupt save data:` exact).
- UI-visible strings (captions, tutorial text) are the Rust texts; the Rust voice banks only cover vocabulary extracted from that text.

## 4. Not done / notes from FEATURES.md
- `GameState` holds `weather_timer_s`, `visibility_m` etc. as data only; the freeform weather cycle, disaster timer, day/night advance live in the sim/lead (formulas in section 2 comments, F-WORLD-04).
- Rust bug-compatible items kept: UI text claims about penalties (display only), ground conflicts cost nothing.
- Tutorial drawing/key handling (UI) and voice synthesis (F-AUDIO-03) are other packages.
