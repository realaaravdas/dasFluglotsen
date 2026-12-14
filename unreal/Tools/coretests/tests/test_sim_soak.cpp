// Long-run soak: 30 game minutes at KSFO with an auto-clearing AI controller.
#include "tests/test_sim_fixture.h"
using namespace dfl;

namespace {
struct SoakResult { int stuck = 0, nan = 0; int max_aircraft = 0; float worst_stationary_s = 0; };
SoakResult soak(const std::string& icao, uint32_t seed, float minutes, float difficulty) {
    auto s = simfx::make(icao, seed, 12.0f); s->set_difficulty(difficulty);
    s->set_random_disasters(false);
    std::map<uint32_t, std::pair<Vec3, float>> last;        // id -> (last position, stationary time)
    std::map<uint32_t, float> age;
    SoakResult r;
    const float dt = 0.1f; int steps = (int)(minutes * 60.0f / dt);
    for (int i = 0; i < steps; ++i) {
        s->tick(dt);
        if (i % 10 == 0) simfx::ai_step(*s);
        r.max_aircraft = std::max<int>(r.max_aircraft, (int)s->aircraft().size());
        for (const auto& a : s->aircraft()) {
            if (!std::isfinite(a.pos.x) || !std::isfinite(a.pos.y) || !std::isfinite(a.pos.z) || !std::isfinite(a.heading_deg) || !std::isfinite(a.speed_kts)) ++r.nan;
            age[a.id] += dt;
            auto& l = last[a.id];
            float moved = std::hypot(a.pos.x - l.first.x, a.pos.z - l.first.z) + std::fabs(a.pos.y - l.first.y);
            if (moved > 0.5f || a.phase == FlightPhase::AtGateTurnaround) { l.first = a.pos; l.second = 0; } else l.second += dt;
            r.worst_stationary_s = std::max(r.worst_stationary_s, l.second);
        }
    }
    for (const auto& a : s->aircraft()) if (last[a.id].second > 200.0f)
        std::printf("    STILL id=%u phase=%d still=%.0fs step=%zu/%zu cleared=%d hold='%s' pos=(%.0f,%.0f) wait=%.0f\n", a.id, (int)a.phase, last[a.id].second, a.taxi_step, a.taxi_route.size(), (int)a.taxi_cleared, a.hold_msg.c_str(), a.pos.x, a.pos.z, a.wait_s);
    // nothing may be older than 25 game minutes of wall time without having left (everything finishes well within the run)
    for (const auto& kv : age) if (kv.second > 1200.0f) ++r.stuck;
    if (!std::isfinite(s->profile().reputation) || s->profile().reputation < 0 || s->profile().reputation > 100) ++r.nan;
    std::printf("  soak %s seed %u diff %.2f: movements=%d landings=%d takeoffs=%d go_arounds=%d incidents=%d rep=%.1f maxAC=%d worstStill=%.0fs stuck=%d\n",
                icao.c_str(), seed, difficulty, s->stats().movements, s->totals().landings, s->totals().takeoffs, s->stats().go_arounds, s->stats().incidents, s->profile().reputation, r.max_aircraft, r.worst_stationary_s, r.stuck);
    r.stuck += 0;
    return r;
}
}

DFL_TEST(sim_soak_ksfo_30_minutes_auto_controller) {
    SoakResult r = soak("KSFO", 11, 30.0f, 0.4f);
    DFL_CHECK(r.nan == 0); DFL_CHECK(r.stuck == 0);
    DFL_CHECK(r.worst_stationary_s < 240.0f);                        // nobody sits still for 4 game-minutes with a controller answering
    auto s = simfx::make("KSFO", 11, 12.0f); s->set_random_disasters(false);
    for (int i = 0; i < 18000; ++i) { s->tick(0.1f); if (i % 10 == 0) simfx::ai_step(*s); }
    DFL_CHECK(s->stats().movements > 5);
}

DFL_TEST(sim_soak_other_seeds_and_airports) {
    for (uint32_t seed : {3u, 21u}) { SoakResult r = soak("KSFO", seed, 20.0f, 0.4f); DFL_CHECK(r.nan == 0); DFL_CHECK(r.stuck == 0); }
    for (const char* icao : {"EGLL", "KSAN"}) { SoakResult r = soak(icao, 5, 15.0f, 0.3f); DFL_CHECK(r.nan == 0); DFL_CHECK(r.stuck == 0); }
}
