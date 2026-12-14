// CONTRACT between the simulation (owner: sim agent) and everything that reads it (UI, rendering, audio).
// Rules: additive changes only (add fields/methods; never rename or remove) so parallel work keeps compiling.
// Plain C++17, no Unreal includes. Frame/units: see types.h. Speeds in knots, altitude pos.y in metres.
#pragma once
#include "Dfl/types.h"
#include "Dfl/ground_types.h"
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
    // additive (sim package): taxi deadlock breaker, see Simulation notes in INTEGRATION_sim.md
    float blocked_s = 0, ignore_sep_s = 0;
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


// ===================================================================================================================
// Additive extensions (sim package). Nothing above this line was changed.
// ===================================================================================================================
class TaxiNet;                                // Dfl/taxinet.h

enum class SimMode { Freeform, Story, Landing };            // Landing = menu showcase: no clearances needed, frozen clock
enum class ShiftPeriod { Morning, Afternoon, Night };
enum class DisasterKind { EngineFire, GearMalfunction, MedicalEmergency, RadioBlackout, DroppedBagRunway, TowerPowerOutage, Microburst };

struct ActiveDisaster {
    DisasterKind kind = DisasterKind::EngineFire;
    uint32_t target_aircraft_id = 0;         // 0 = none
    bool has_fod = false; Vec3 fod_pos;      // DroppedBagRunway: suitcase position
    float remaining_s = 0; bool resolved = false;
};

/** Upgrade levels the sim reads (owned by the state package; push them in with Simulation::set_upgrades). */
struct UpgradeLevels { int cat_iii_ils = 0, extra_ground_crew = 0, express_deice = 0, espresso_bar = 0; };

struct Totals { int landings = 0, takeoffs = 0, emergencies_handled = 0, bags_rescued = 0; };

/** One completed movement (arrival rollout finished / departure airborne). The state package drives story progression off these. */
struct MovementEvent { bool is_landing = false; std::string callsign; };

/** Caption-style message the sim wants shown (the state/comms package owns the caption queue). */
enum class NoticeCategory { Radio, Emergency, System, Environment, GroundCrew };
struct Notice { NoticeCategory category = NoticeCategory::System; std::string speaker, badge, text; float duration_s = 5; };

/** Something on the ground aircraft must react to (people, buggies). Port of player.rs::Hazard. */
struct Hazard { Vec2 pos; float radius = 1; int buggy = -1; bool moving = false; int on_runway = -1; };
enum class HitKind { Stopped, Rejected, WentAround };
struct HazardHit { HitKind kind = HitKind::Stopped; std::string callsign; int buggy = -1; bool on_runway = false; };

/** Highway cars, harbour ships, maglev (environment.rs AmbientTraffic). */
enum class AmbientKind { HighwayCar, HarborShip, MaglevTrain };
struct AmbientTraffic {
    AmbientKind kind = AmbientKind::HighwayCar;
    Vec3 pos; float heading_deg = 0, speed_mps = 0; Rgb color;
    float track_offset = 0, track_len = 0; Vec2 track_center; float track_yaw = 0;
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

    // =============== additive API (sim package) ===============
    // --- configuration (call before/while running; all optional) ---
    void set_mode(SimMode m); SimMode mode() const;           // default Freeform
    void set_time_scale(float s);                             // default 1.0 (45 real s per game hour)
    void set_wind(float dir_deg, float speed_kts);
    void set_upgrades(const UpgradeLevels& u);
    void set_profile(const Profile& p);                       // push reputation/xp/budget in from a loaded save
    void reset_stats();                                       // new shift: zero ShiftStats and the log
    const Difficulty& difficulty() const;

    // --- environment (src/sim/environment.rs): pure functions of clock + weather, refreshed every tick ---
    Vec3 sun_direction() const; Vec3 sun_color() const; Vec3 ambient_color() const;
    float night_factor() const; float aurora_strength() const; float visibility_m() const;
    ShiftPeriod shift_period() const; int day_count() const; float alertness() const;
    char atis_letter() const;
    const std::vector<AmbientTraffic>& ambient_traffic() const;

    // --- disasters (src/sim/disasters.rs + mod.rs trigger_disaster) ---
    bool trigger_disaster(DisasterKind k);                    // false (and nothing happens) if one is already active
    void trigger_disaster_forced(DisasterKind k);             // Rust behaviour: replaces any active disaster (debug buttons / scripted story)
    const ActiveDisaster* active_disaster() const;            // null when none
    bool power_outage() const;                                // TowerPowerOutage active: ambient light is scaled 0.16
    bool use_light_gun(bool green);                           // NORDO aircraft + steady green => cleared; returns true if one was cleared
    bool press_emergency_alarm();                             // ends a power outage, dispatches fire/ambulance; true if an outage ended
    float alarm_flash_s() const;
    const Totals& totals() const;

    // --- ground ops (src/sim/ground.rs) ---
    const std::vector<GroundVehicle>& ground_vehicles() const;
    const std::vector<Jetbridge>& jetbridges() const;
    const std::vector<GroundPerson>& ground_people() const;

    // --- player-world hazards (camera drone, people, buggies) ---
    void set_drone(bool active, Vec3 pos);
    void set_hazards(const std::vector<Hazard>& h);
    std::vector<HazardHit> drain_hazard_hits();

    // --- event streams the state/comms layer consumes ---
    std::vector<MovementEvent> drain_movements();
    std::vector<Notice> drain_notices();

    const TaxiNet& taxinet() const;

    // --- scripted scenarios / tutorials / tests ---
    int max_aircraft() const;                                 // clamp(round(7*traffic), 3, 13); Landing mode: 5
    void set_spawn_enabled(bool on);                          // false stops the random spawn timer (default true)
    void set_random_disasters(bool on);                       // false stops the periodic random disaster timer (default true)
    void clear_traffic();                                     // removes every aircraft (stats untouched)
    /** Spawns one aircraft immediately (see Rust spawn_aircraft). gate_id empty = random free gate. Returns its id (0 on failure). */
    uint32_t spawn_now(bool inbound, int runway_idx, const std::string& gate_id = std::string());
    Aircraft* find_mutable(uint32_t id);                      // direct state access for scripted scenarios

private:
    struct Impl; Impl* impl_;
    Simulation(const Simulation&) = delete; Simulation& operator=(const Simulation&) = delete;
};

} // namespace dfl
