// Comms facade: situation (aircraft + event + airport + state) -> final phraseology -> half-duplex caption/voice queue.
// This is the API the game mode calls. Everything below is plain C++ over ChatEngine (chat.h) and CaptionQueue (captions.h).
//
//   per tick:   comms.ingest(sim.drain_radio(), clock_min);                  // sim RadioEvents -> queue
//               comms.tick(dt);                                              // pacing, expiry, readback-error timers
//               for (auto& tx : comms.take_started()) voice.play(tx);        // everything that just went on the air
//               comms.set_spoken_duration(tx.id, seconds);                   // audio reports the real clip length
//               for (auto& cs : comms.take_expired_corrections()) rep -= 0.5 // uncorrected wrong readbacks (F-AUDIO-02)
//               HUD reads comms.captions.active / comms.captions.history
#pragma once
#include "Dfl/captions.h"
#include "Dfl/chat.h"
#include "Dfl/sim_api.h"
#include "Dfl/state.h"
#include <string>
#include <vector>

namespace dfl {

/** The game's RNG seed constant (Rust: StdRng::seed_from_u64(42_1337)). */
constexpr uint64_t GAME_RNG_SEED = 421337;

/** World state the phraseology needs. Build one per call (cheap) from GameState / Simulation. */
struct CommsWorld {
    const AirportDef* airport = nullptr;
    float wind_dir_deg = 280, wind_speed_kts = 11, altimeter_inhg = 29.98f, visibility_m = 16000, alertness = 100, difficulty = DEFAULT_DIFFICULTY;
    char atis_letter = 'A';
    WeatherType weather = WeatherType::Clear;
    ShiftPeriod shift = ShiftPeriod::Afternoon;
    float clock_min = 0;     // sim clock in minutes (caption timestamps)

    /** From the persistent game state (airport pointer supplied by the caller who owns the loaded AirportDef). */
    static CommsWorld from_state(const GameState& st, const AirportDef* ap) {
        CommsWorld w; w.airport = ap; w.wind_dir_deg = st.wind_dir_deg; w.wind_speed_kts = st.wind_speed_kts; w.altimeter_inhg = st.altimeter_inhg;
        w.visibility_m = st.visibility_m; w.alertness = st.profile.alertness; w.difficulty = st.difficulty.level; w.atis_letter = st.atis_letter;
        w.weather = st.weather; w.shift = st.shift_period; w.clock_min = st.sim_clock_min();
        return w;
    }
};

/** Extra route facts the sim knows when the player issues a taxi-type command. */
struct CommandDetail {
    std::optional<std::string> dest_rwy, to_gate;
    std::vector<std::string> via;                  // taxiway letters in order ("A", "B", ...)
    std::optional<HoldShortPoint> hold_short;
    std::string deice_pad;                         // SendToDeIce: pad name
    std::optional<std::string> crossing_rwy;       // CrossRunway: runway being crossed, when known
    std::string handoff_facility;                  // "ground" | "departure" | "tower" | "approach" (automatic hand-offs)
};

/** Runway label as the Rust game speaks it: designator_a unless `dir_b`. Index wraps like `idx % runways.len()`. */
std::string runway_label(const AirportDef& ap, int runway_idx, bool dir_b = false);

/** Maps a player Command (sim_api.h) to the controller instruction that gets spoken. Returns false for commands with no radio call (ShooRunwayPark). */
bool instr_from_command(const Command& cmd, const Aircraft& ac, const AirportDef& ap, const CommandDetail& detail, Instr& out);

/** Map the simulation's emergency to the phraseology key ("ENGINE_FIRE" / "GEAR" / "MEDICAL" / "NORDO"); empty for None. */
const char* emergency_key(EmergencyKind k);

class Comms {
public:
    explicit Comms(uint64_t seed = GAME_RNG_SEED) : rng(seed) {}

    StdRng rng;               // share this with the sim if you want one deterministic stream like the Rust game
    ChatEngine chat;
    CaptionQueue captions;

    void set_swearing(bool on) { chat.swearing_enabled = on; }

    // ---------- situation -> text (pure generation, nothing queued) -------------------------------------------------------
    std::string inbound_checkin_text(const Aircraft& ac, const CommsWorld& w);
    std::string ramp_ready_text(const Aircraft& ac, const CommsWorld& w);
    std::string go_around_text(const Aircraft& ac, const CommsWorld& w);                     // pilot's own call on an automatic go-around
    std::string emergency_text(const Aircraft& ac, const CommsWorld& w);                     // MAYDAY / PAN-PAN / NORDO line for ac.emergency
    std::string emergency_text(const char* key, const std::string& callsign, const CommsWorld& w);   // FOD / POWER / MICROBURST / ... generic
    std::string landed_or_handoff_text(bool is_landing, const Aircraft& ac, const CommsWorld& w);
    std::string colleague_text(const std::string& colleague_name, const std::string& role, const Aircraft* about, const CommsWorld& w);
    std::string baggage_text(bool rescued);
    Exchange exchange_text(const std::string& radio_callsign, const Instr& instr, const CommsWorld& w);

    /** "Information C — Weather Rain, wind 270@11kt, altimeter 29.82\" Hg." (freeform weather cycle caption) */
    static std::string atis_update_text(char letter, WeatherType wx, float wind_dir_deg, float wind_kts, float altimeter);
    /** "Afternoon Shift underway — Information B current, altimeter 30.01\" Hg." */
    static std::string shift_handoff_text(ShiftPeriod shift, char letter, float altimeter);

    // ---------- situation -> text -> queue ---------------------------------------------------------------------------------
    /** Pilot first call when an aircraft appears (arrival on approach / departure ready at the gate). Not in Landing showcase mode. */
    void say_new_aircraft(const Aircraft& ac, bool inbound, const CommsWorld& w);
    /** Player instruction: controller call, then the pilot's readback (chained). `ambient` = automatic hand-off (Routine/20 s) vs player (Instruction/60 s). */
    Exchange say_instruction(const std::string& radio_callsign, const Instr& instr, const CommsWorld& w, bool ambient = false);
    /** Convenience: command -> instruction -> exchange. Returns false if the command has no radio call. */
    bool say_command(const Command& cmd, const Aircraft& ac, const CommandDetail& detail, const CommsWorld& w, Exchange* out = nullptr);
    void say_go_around(const Aircraft& ac, const CommsWorld& w);
    void say_emergency(const Aircraft& ac, const CommsWorld& w);                             // MAYDAY from the aircraft (Emergency tier)
    void say_ambient_emergency(const char* key, const std::string& speaker, const std::string& badge, const CommsWorld& w, float duration_s = 7.5f);
    void say_emergency_resolved(const std::string& callsign, const CommsWorld& w);           // silent "X safely handled emergency!" narration
    void say_colleague(const std::string& name, const std::string& role, const Aircraft* about, const CommsWorld& w);
    void say_baggage(bool rescued, const CommsWorld& w);
    /** Free text from a person in the cab / system. System captions are shown at once and never voiced. */
    void say_local(const std::string& speaker, const std::string& badge, CaptionCategory cat, const std::string& text, float duration_s, const CommsWorld& w);

    /** Sim RadioEvents (final text already) -> queue. Aircraft -> pilot voice, Tower -> controller voice; urgent MAYDAY/PAN-PAN/NORDO text -> Emergency tier. */
    void ingest(const std::vector<RadioEvent>& events, float clock_min);

    // ---------- per tick ---------------------------------------------------------------------------------------------------
    /** Advances the queue and the readback-error timers (call once per sim tick, before anything else queues). */
    void tick(float dt);
    std::vector<StartedTx> take_started() { return captions.take_started(); }
    void set_spoken_duration(uint64_t id, float seconds) { captions.set_spoken_duration(id, seconds); }
    /** Callsigns whose wrong readback was not corrected within 25 s since the last call (apply -0.5 reputation + Warning log each). */
    std::vector<std::string> take_expired_corrections() { std::vector<std::string> v; v.swap(expired_); return v; }

private:
    std::vector<std::string> expired_;
};

} // namespace dfl
