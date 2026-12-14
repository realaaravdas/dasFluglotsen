// Shared helpers for the sim tests: cached Database + airports, quick scenario construction.
#pragma once
#include "Dfl/sim_api.h"
#include "Dfl/taxinet.h"
#include "tests/test_main.h"
#include <map>
#include <memory>
#include <string>

#ifndef DFL_DATA_DIR
#define DFL_DATA_DIR "unreal/Content/Data"
#endif

namespace simfx {

inline const dfl::Database& db() {
    static dfl::Database d; static bool ok = d.load_tables(DFL_DATA_DIR); (void)ok; return d;
}
inline const dfl::AirportDef& airport(const std::string& icao);
inline const dfl::AirportDef& airport(const char* icao) { return airport(std::string(icao)); }
inline const dfl::AirportDef& airport(const std::string& icao) {
    static std::map<std::string, dfl::AirportDef> cache;
    auto it = cache.find(icao);
    if (it == cache.end()) { dfl::AirportDef a; dfl::Database::load_airport(DFL_DATA_DIR, icao, a); it = cache.emplace(icao, a).first; }
    return it->second;
}
/** Freeform sim at `icao` with the default (lively) initial traffic. */
inline std::unique_ptr<dfl::Simulation> make(const std::string& icao = "KSFO", uint32_t seed = 1, float hour = 14.0f, dfl::WeatherType w = dfl::WeatherType::Clear) {
    std::unique_ptr<dfl::Simulation> s(new dfl::Simulation(&db(), seed));
    s->set_mode(dfl::SimMode::Freeform);
    s->set_clock_hours(hour); s->set_weather(w);
    s->load_airport(airport(icao));
    return s;
}
/** A calm sandbox: no initial traffic, no random spawns, no random disasters, no weather cycling side effects within a short run. */
inline std::unique_ptr<dfl::Simulation> sandbox(const std::string& icao = "KSFO", uint32_t seed = 1, float hour = 14.0f) {
    auto s = make(icao, seed, hour);
    s->set_spawn_enabled(false); s->set_random_disasters(false); s->clear_traffic();
    return s;
}
inline void run(dfl::Simulation& s, float seconds, float dt = 0.1f) { int n = (int)(seconds / dt + 0.5f); for (int i = 0; i < n; ++i) s.tick(dt); }
inline dfl::Command cmd(dfl::CmdKind k, uint32_t id, int rwy = -1) { dfl::Command c; c.kind = k; c.aircraft_id = id; c.runway_idx = rwy; return c; }
inline int count_log(const dfl::Simulation& s, const char* needle) {
    int n = 0; for (const auto& e : s.log()) if (e.text.find(needle) != std::string::npos) ++n; return n;
}

} // namespace simfx
