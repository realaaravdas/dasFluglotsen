// Internal state of dfl::Simulation (not part of the public contract). Plain C++17.
#pragma once
#include "Dfl/env_model.h"
#include "Dfl/ground.h"
#include "Dfl/sim_api.h"
#include "Dfl/sim_phrases.h"
#include "Dfl/sim_util.h"
#include "Dfl/taxinet.h"
#include <algorithm>
#include <string>
#include <vector>

namespace dfl {

struct Simulation::Impl {
    const Database* db = nullptr;
    Rng rng;
    AirportDef ap;
    TaxiNet net;
    bool loaded = false; bool spawn_enabled = true, random_disasters = true;
    std::vector<const AirlineDef*> airline_pool;

    std::vector<Aircraft> aircraft;
    uint32_t next_ac_id = 1;

    Difficulty diff;
    SimMode mode = SimMode::Freeform;
    float time_scale = 1.0f;

    // clock + atmosphere (GameState defaults)
    float hours = 17.25f; int day_count = 1; ShiftPeriod shift = ShiftPeriod::Afternoon;
    WeatherType weather = WeatherType::Clear; char atis = 'A'; float altimeter = 29.98f;
    float wind_dir = 280.0f, wind_kts = 11.0f, visibility = 16000.0f;
    float alertness = 100.0f;

    Profile profile; ShiftStats stats; Totals totals; UpgradeLevels up;
    std::vector<LogEntry> log;
    std::vector<RadioEvent> radio; std::vector<MovementEvent> movements; std::vector<Notice> notices;

    EnvironmentSim env; GroundOps ground;
    bool has_disaster = false; ActiveDisaster disaster; float alarm_flash = 0;

    float incursion_cd = 0, drone_cd = 0, ground_conflict_cd = 0, spawn_timer = 2.0f, disaster_timer = 55.0f, weather_cycle = 95.0f;
    bool drone_active = false; Vec3 drone_pos;
    std::vector<Hazard> hazards; std::vector<HazardHit> hazard_hits; float hit_cd = 0, rep_cd = 0;

    explicit Impl(const Database* d, uint32_t seed) : db(d), rng(seed) {}

    // ---- helpers ----
    const AircraftTypeDef& ty(const Aircraft& a) const { return type_info(db, a.aircraft_type); }
    const RunwayDef& runway(const Aircraft& a) const { return ap.runways[(size_t)a.assigned_runway % ap.runways.size()]; }
    void runway_endpoints(const RunwayDef& rw, Vec2& a, Vec2& b) const;
    Aircraft* find_ac(uint32_t id) { for (auto& a : aircraft) if (a.id == id) return &a; return nullptr; }
    phr::Wx wx() const { phr::Wx w; w.wind_dir_deg = wind_dir; w.wind_kts = wind_kts; w.altimeter_inhg = altimeter; w.atis = atis; w.weather = weather; return w; }

    void log_event(LogKind kind, const std::string& cs, const std::string& text);
    void say(RadioEvent::From from, const std::string& cs, const std::string& text, bool urgent = false);
    void exchange(const std::string& cs, const phr::Exchange& ex);
    void notice(NoticeCategory c, const std::string& speaker, const std::string& badge, const std::string& text, float dur);
    void adjust_rep(float delta) { profile.reputation = std::min(std::max(profile.reputation + delta, 0.0f), 100.0f); }
    void record_movement(bool is_landing, const std::string& cs);
    void advance_atis();

    // ---- lifecycle (sim.cpp / sim_spawn.cpp) ----
    void rebuild_for_airport();
    void populate_initial();
    std::vector<std::string> usable_gates(const std::vector<std::string>& occupied) const;
    bool gate_fit(const TaxiNet::Node& node, float len, float span) const;
    const AircraftTypeDef& fit_type(const std::string& gate_id, const AircraftTypeDef& want, const std::vector<const AircraftTypeDef*>& fleet) const;
    Aircraft spawn_aircraft(uint32_t id, bool inbound, int runway_idx, const std::string& gate_id);
    void spawn_tick();
    void tick(float raw_dt);
    void tick_clock_and_weather(float dt);

    // ---- aircraft simulation (sim_aircraft.cpp) ----
    void step_aircraft(float dt);
    void handle_hazard_hits(const std::vector<HazardHit>& hits, float dt);
    bool react_to_hazards(Aircraft& ac, float dt, HazardHit& out);

    // ---- commands (sim_commands.cpp) ----
    CommandResult issue(const Command& cmd);
    CommandResult issue_inner(const Command& cmd);

    // ---- disasters (sim_disasters.cpp) ----
    void trigger_disaster(DisasterKind kind);
    void resolve_disaster(DisasterKind kind);
    void tick_disasters(float dt);
};

} // namespace dfl
