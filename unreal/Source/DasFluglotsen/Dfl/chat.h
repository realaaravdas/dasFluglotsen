// Procedural ATC phraseology (F-AUDIO-02). Port of src/state/chat_engine.rs.
// Every generator takes the game's `StdRng` (Dfl/comms_rng.h) so that, with the same seed and call sequence, the output is
// identical to the Rust game's (tests/test_comms_chat.cpp replays fixtures/chat.json generated from the real Rust code).
#pragma once
#include "Dfl/comms_rng.h"
#include "Dfl/story.h"
#include "Dfl/types.h"
#include <deque>
#include <optional>
#include <string>
#include <unordered_set>
#include <vector>

namespace dfl {

/** NATO word for an ATIS letter ("Alpha".."Zulu", "X-ray"); unknown input gives "Alpha". */
std::string atis_word(char letter);
/** "UNITED 456 Heavy" -> "United 456 Heavy"; short words (KLM) and registrations stay upper case. */
std::string fmt_callsign(const std::string& cs);
/** Deterministic, plausible frequency per airport and facility ("tower" 118.x, "ground" 121.6-121.9, "approach", else departure). */
std::string airport_freq(const AirportDef& ap, const std::string& facility);

/** Where a taxi route must stop. */
struct HoldShortPoint {
    std::optional<std::string> rwy;   // runway label the hold-short point protects, when known
    std::string node;                 // taxi node id (spoken only when the runway is unknown)
};

/** What the player (controller) tells an aircraft. Use the factory functions. */
struct Instr {
    enum class Kind { ClearLand, ClearTakeoff, LineUp, HoldShort, Taxi, CrossRunway, ContinueTaxi, GoAround, Handoff, DeIce, EmergencyPriority } kind = Kind::ContinueTaxi;
    std::optional<std::string> rwy;          // runway (Taxi: destination runway; CrossRunway: optional)
    std::optional<std::string> to_gate;      // Taxi
    std::vector<std::string> via;            // Taxi: taxiway letters
    std::optional<HoldShortPoint> hold_short; // Taxi
    std::string facility;                    // Handoff: "tower" | "ground" | "departure" | "approach"
    std::string pad;                         // DeIce

    static Instr clear_land(std::string rwy) { Instr i; i.kind = Kind::ClearLand; i.rwy = std::move(rwy); return i; }
    static Instr clear_takeoff(std::string rwy) { Instr i; i.kind = Kind::ClearTakeoff; i.rwy = std::move(rwy); return i; }
    static Instr line_up(std::string rwy) { Instr i; i.kind = Kind::LineUp; i.rwy = std::move(rwy); return i; }
    static Instr hold_short_of(std::string rwy) { Instr i; i.kind = Kind::HoldShort; i.rwy = std::move(rwy); return i; }
    static Instr taxi(std::optional<std::string> dest_rwy, std::optional<std::string> to_gate, std::vector<std::string> via, std::optional<HoldShortPoint> hs) {
        Instr i; i.kind = Kind::Taxi; i.rwy = std::move(dest_rwy); i.to_gate = std::move(to_gate); i.via = std::move(via); i.hold_short = std::move(hs); return i;
    }
    static Instr cross_runway(std::optional<std::string> rwy) { Instr i; i.kind = Kind::CrossRunway; i.rwy = std::move(rwy); return i; }
    static Instr continue_taxi() { Instr i; i.kind = Kind::ContinueTaxi; return i; }
    static Instr go_around(std::string rwy) { Instr i; i.kind = Kind::GoAround; i.rwy = std::move(rwy); return i; }
    static Instr handoff(std::string facility) { Instr i; i.kind = Kind::Handoff; i.facility = std::move(facility); return i; }
    static Instr de_ice(std::string pad) { Instr i; i.kind = Kind::DeIce; i.pad = std::move(pad); return i; }
    static Instr emergency_priority(std::string rwy) { Instr i; i.kind = Kind::EmergencyPriority; i.rwy = std::move(rwy); return i; }
};

struct ExchangeCtx {
    const AirportDef* ap = nullptr;
    std::string callsign;        // radio callsign as the aircraft carries it, e.g. "UNITED 456 Heavy"
    float wind_dir_deg = 0, wind_kts = 0, altimeter = 29.92f;
    char atis = 'A';
    float difficulty = 0.4f;     // >= 0.7 allows wrong readbacks (25 % per exchange)
};

/** A controller call and the pilot's readback, to be queued in this order. */
struct Exchange {
    std::string speaker;         // "Tower" or "Ground"
    std::string badge;
    std::string call, readback;
    bool wrong = false;          // the pilot read something back wrongly (the player has to repeat the instruction)
    bool corrected = false;      // this exchange corrected an earlier wrong readback
};

class ChatEngine {
public:
    bool swearing_enabled = true;

    std::string gen_inbound_checkin(StdRng& rng, const AirportDef& ap, const std::string& callsign, const std::string& rwy, char atis,
                                    float altimeter, WeatherType weather, uint16_t squawk);
    std::string gen_ramp_ready(StdRng& rng, const AirportDef& ap, const std::string& callsign, const std::string& gate, char atis, bool needs_deice);
    /** kind: LAND TAKEOFF LINEUP HOLD TAXIRWY TAXIGATE GOAROUND (anything else: "Wilco, <detail>, <callsign>."). */
    std::string gen_clearance_readback(StdRng& rng, const std::string& kind, const std::string& callsign, const std::string& rwy,
                                       const std::string& detail, float altimeter);
    /** kind: ENGINE_FIRE GEAR MEDICAL NORDO FOD POWER (anything else: microburst). */
    std::string gen_emergency_callout(StdRng& rng, const std::string& kind, const std::string& callsign, const std::string& rwy);
    std::string gen_colleague_chatter(StdRng& rng, const std::string& colleague_name, const std::string& role, const AirportDef& ap,
                                      const std::string& ac_callsign, const std::string& taxiway, bool is_heavy, WeatherType weather,
                                      ShiftPeriod shift, int visibility_m, float alertness);
    std::string gen_ground_baggage_drop(StdRng& rng, bool rescued);
    std::string gen_handoff_or_landed(StdRng& rng, bool is_landing, const std::string& callsign, const std::string& rwy);

    /** Controller call + pilot readback for one player instruction (FAA/ICAO style). May produce a wrong readback at high difficulty. */
    Exchange gen_exchange(StdRng& rng, const ExchangeCtx& ctx, const Instr& instr);
    /** Advance the "uncorrected wrong readback" timers; returns callsigns whose error was never corrected within 25 s. */
    std::vector<std::string> tick_corrections(float dt);

private:
    struct Correction { std::string callsign, key; float age_s; };
    std::deque<uint32_t> recent_templates_;
    std::unordered_set<std::string> contacted_;
    std::vector<Correction> corrections_;

    size_t pick_unique(StdRng& rng, uint32_t domain, size_t count);
    static std::string wrong_runway(StdRng& rng, const AirportDef& ap, const std::string& rwy);
};

} // namespace dfl
