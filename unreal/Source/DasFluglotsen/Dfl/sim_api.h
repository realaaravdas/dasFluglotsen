// CONTRACT between the simulation (owner: sim agent) and everything that reads it (UI, rendering, audio).
// Rules: additive changes only (add fields/methods; never rename or remove) so parallel work keeps compiling.
// Plain C++17, no Unreal includes. Frame/units: see types.h. Speeds in knots, altitude pos.y in metres.
#pragma once
#include "Dfl/types.h"
#include <cstdint>
#include <string>
#include <vector>

namespace dfl {

enum class FlightPhase {
    InboundApproach, FinalApproach, LandingRollout, TaxiToGate, AtGateTurnaround, Pushback, TaxiToDeIce,
    DeIcing, TaxiToRunway, HoldShort, LineUpAndWait, TakeoffRoll, Climbout, GoAround, Departed
};
enum class EmergencyKind { None, EngineFire, GearMalfunction, MedicalEmergency, RadioBlackout };
enum class WeatherType { Clear, Cloudy, Rain, Fog, Snow, Thunderstorm, WindShear };

/** One aircraft. Mirrors src/sim/aircraft.rs::Aircraft. */
struct Aircraft {
    uint32_t id = 0;
    std::string callsign, radio_callsign, airline_icao, airline_name;
    std::string aircraft_type;               // AircraftTypeDef::id
    bool is_cargo = false;
    Rgb primary, secondary, tail;

    FlightPhase phase = FlightPhase::InboundApproach;
    Vec3 pos;                                // x east, y up (m above field datum), z south
    float heading_deg = 0, pitch_deg = 0, bank_deg = 0, speed_kts = 0, target_altitude_m = 0;

    int assigned_runway = 0; bool runway_dir_b = false;
    std::string assigned_gate_id, current_taxiway;
    std::vector<std::string> taxi_route; size_t taxi_step = 0;

    bool cleared_to_land = false, cleared_for_takeoff = false, cleared_line_up = false, hold_short = false;
    bool deiced = false, needs_deice = false;
    float turnaround_timer_s = 0, turnaround_total_s = 24;
    bool taxi_cleared = false, pushback_cleared = false;
    float wait_s = 0, nag_s = 0; uint32_t go_arounds = 0;
    bool route_final = false, player_route = false, cross_cleared = false;
    std::string hold_short_node, hold_msg;
    EmergencyKind emergency = EmergencyKind::None;
    uint16_t squawk = 0; float beacon_flash = 0; bool landing_lights = false, gear_down = false; float smoke_timer = 0;
};

enum class CmdKind {
    ClearLand, ClearTakeoff, LineUpAndWait, HoldShort, TaxiToRunway, TaxiToGate, TaxiRoute, CrossRunway,
    ContinueTaxi, GoAround, SendToDeIce, GrantEmergencyPriority, ShooRunwayPark
};
struct Command {
    CmdKind kind = CmdKind::ClearLand;
    uint32_t aircraft_id = 0;
    int runway_idx = -1;                     // -1 = none/auto
    std::vector<std::string> nodes;          // TaxiRoute
    std::string hold_short;                  // TaxiRoute, optional
};
struct CommandResult { bool ok = false; std::string message; };   // message = readback or the refusal reason

enum class LogKind { Info, Instruction, Request, Warning, Incident, Score };
struct LogEntry { std::string clock; LogKind kind = LogKind::Info; std::string callsign, text; };

/** A radio transmission the comms/audio layer should speak/caption. Produced by the sim, consumed by comms. */
struct RadioEvent {
    enum class From { Aircraft, Tower } from = From::Aircraft;
    std::string callsign;                    // radio callsign
    std::string text;                        // final phraseology text
    bool urgent = false;
};

struct ShiftStats { int go_arounds = 0, incidents = 0, clearances = 0, movements = 0; float delays_s = 0; };
struct Profile { float reputation = 92, xp = 0, budget = 0; };

/** Difficulty level in 0..1 (F-STORY-02). */
struct Difficulty {
    float level = 0.4f;
    bool auto_taxi() const { return level < 0.45f; }
    bool crossing_clearance() const { return level >= 0.25f; }
    bool hold_short_required() const { return level >= 0.5f; }
    bool ground_conflicts() const { return level >= 0.3f; }
    float traffic() const;                   // spawn-rate multiplier, see FEATURES.md F-AIR-01
};

class Simulation {
public:
    Simulation(const Database* db, uint32_t seed);
    ~Simulation();

    void load_airport(const AirportDef& airport);           // resets traffic, rebuilds taxi network
    void set_difficulty(float level);
    void set_clock_hours(float hours); void set_weather(WeatherType w);
    void tick(float dt_seconds);                              // advances everything

    const AirportDef& airport() const;
    const std::vector<Aircraft>& aircraft() const;
    const Aircraft* find(uint32_t id) const;

    CommandResult issue(const Command& cmd);

    // --- outputs ---
    const std::vector<LogEntry>& log() const;
    std::vector<RadioEvent> drain_radio();                   // calls queued since last drain
    const Profile& profile() const; const ShiftStats& stats() const;
    float clock_hours() const; WeatherType weather() const;
    int atis_letter_index() const;                           // 0 = 'A'
    float altimeter_inhg() const; float wind_dir_deg() const; float wind_speed_kts() const;

    // --- taxi network queries for the route-builder UI ---
    std::vector<std::string> neighbors(const std::string& node_id) const;
    bool node_pos(const std::string& node_id, Vec2& out) const;
    std::string nearest_node(Vec2 p) const;
    std::string edge_label(const std::string& a, const std::string& b) const;   // taxiway letter / runway designator
    std::string validate_route(const std::vector<std::string>& nodes) const;    // "" = ok, else reason

private:
    struct Impl; Impl* impl_;
    Simulation(const Simulation&) = delete; Simulation& operator=(const Simulation&) = delete;
};

} // namespace dfl
