// Core aircraft-loop tests: spawn rules, clearance gating, go-arounds, nagging, penalties, departure chain.
// Golden values come from FEATURES.md acceptance lines (which cite the Rust code) and the Rust unit tests.
#include "tests/test_sim_fixture.h"
using namespace dfl;
using simfx::run; using simfx::cmd;

namespace {
const Aircraft* get(const Simulation& s, uint32_t id) { return s.find(id); }
// run until pred() is true or `max_s` elapsed; returns the elapsed seconds, or -1 on timeout
template <class F> float run_until(Simulation& s, float max_s, F pred, float dt = 0.1f) {
    for (float t = 0; t < max_s; t += dt) { if (pred()) return t; s.tick(dt); }
    return pred() ? max_s : -1.0f;
}
}

DFL_TEST(sim_difficulty_golden_values) {
    Difficulty d; d.level = 0.4f;
    DFL_CHECK_NEAR(d.traffic(), 0.89, 1e-4);
    DFL_CHECK(d.auto_taxi()); DFL_CHECK(d.crossing_clearance()); DFL_CHECK(!d.hold_short_required()); DFL_CHECK(d.ground_conflicts());
    d.level = 0.44f; DFL_CHECK(d.auto_taxi()); d.level = 0.45f; DFL_CHECK(!d.auto_taxi());
    d.level = 0.5f; DFL_CHECK(d.hold_short_required()); d.level = 0.49f; DFL_CHECK(!d.hold_short_required());
    d.level = 0.24f; DFL_CHECK(!d.crossing_clearance()); d.level = 0.25f; DFL_CHECK(d.crossing_clearance());
    auto s = simfx::make();
    s->set_difficulty(0.0f); DFL_CHECK(s->max_aircraft() == 3);      // round(2.45)=2 -> clamp 3
    s->set_difficulty(0.4f); DFL_CHECK(s->max_aircraft() == 6);      // round(6.23)
    s->set_difficulty(1.0f); DFL_CHECK(s->max_aircraft() == 12);     // round(12.25)
    s->set_difficulty(2.0f); DFL_CHECK_NEAR(s->difficulty().level, 1.0, 1e-6);   // clamped
}

DFL_TEST(sim_difficulty_scales_traffic) {                           // port of Rust difficulty_scales_traffic
    auto easy = simfx::make("KSFO", 3); easy->set_difficulty(0.0f);
    auto hard = simfx::make("KSFO", 3); hard->set_difficulty(1.0f);
    size_t ne = 0, nh = 0;
    for (int i = 0; i < 6000; ++i) { easy->tick(0.1f); hard->tick(0.1f); ne = std::max(ne, easy->aircraft().size()); nh = std::max(nh, hard->aircraft().size()); }
    DFL_CHECK(nh > ne);
}

DFL_TEST(sim_initial_traffic_matches_rust_scene) {
    auto s = simfx::make();
    DFL_CHECK(s->aircraft().size() == 8);                           // 1 final + 1 rollout + 1 inbound + 1 taxi + 1 lineup + 3 parked
    int final_ = 0, roll = 0, inbound = 0, taxi = 0, lineup = 0, parked = 0;
    for (const auto& a : s->aircraft()) {
        switch (a.phase) {
            case FlightPhase::FinalApproach: ++final_; DFL_CHECK(a.cleared_to_land); break;
            case FlightPhase::LandingRollout: ++roll; DFL_CHECK_NEAR(a.speed_kts, 88.0, 1e-3); break;
            case FlightPhase::InboundApproach: ++inbound; break;
            case FlightPhase::TaxiToRunway: ++taxi; DFL_CHECK(a.taxi_cleared && a.taxi_route.size() >= 2 && a.taxi_step == 1); break;
            case FlightPhase::LineUpAndWait: ++lineup; break;
            case FlightPhase::AtGateTurnaround: ++parked; break;
            default: DFL_CHECK(false);
        }
        DFL_CHECK(std::isfinite(a.pos.x) && std::isfinite(a.pos.y) && std::isfinite(a.pos.z));
    }
    DFL_CHECK(final_ == 1 && roll == 1 && inbound == 1 && taxi == 1 && lineup == 1 && parked == 3);
}

DFL_TEST(sim_spawn_rules_inbound_and_departure) {
    auto s = simfx::sandbox();
    const AirportDef& ap = simfx::airport("KSFO");
    for (int i = 0; i < 30; ++i) {
        uint32_t id = s->spawn_now(true, i % 4);
        const Aircraft* a = get(*s, id); DFL_CHECK(a != nullptr); if (!a) continue;
        DFL_CHECK(a->phase == FlightPhase::InboundApproach);
        const RunwayDef& rw = ap.runways[(size_t)a->assigned_runway];
        float rad = rw.heading_deg * 0.0174532925f;
        float ax = rw.center.x - std::sin(rad) * rw.length_m * 0.5f, az = rw.center.z + std::cos(rad) * rw.length_m * 0.5f;
        float d = std::hypot(a->pos.x - ax, a->pos.z - az);
        DFL_CHECK(d >= 3199.0f && d <= 4601.0f);                                       // 3200 + rand(0..1400)
        DFL_CHECK_NEAR(a->pos.y, std::max(d * std::tan(3.0f * 0.0174532925f), 160.0f), 0.1);
        DFL_CHECK_NEAR(a->pitch_deg, -3.0, 1e-4);
        DFL_CHECK(a->landing_lights && a->gear_down);
        DFL_CHECK(a->squawk >= 1000 && a->squawk <= 6777);
        int d4 = a->squawk % 10, d3 = (a->squawk / 10) % 10, d2 = (a->squawk / 100) % 10; DFL_CHECK(d4 <= 7 && d3 <= 7 && d2 <= 7);
        DFL_CHECK(a->callsign.size() >= 6);
        const AircraftTypeDef* t = simfx::db().find_type(a->aircraft_type); DFL_CHECK(t != nullptr);
        if (t) DFL_CHECK_NEAR(a->speed_kts, t->approach_speed_kts + 35.0, 1e-3);
        if (t && t->super_heavy) DFL_CHECK(a->radio_callsign.find(" Super") != std::string::npos);
        else if (t && t->heavy) DFL_CHECK(a->radio_callsign.find(" Heavy") != std::string::npos);
        else DFL_CHECK(a->radio_callsign.find("Heavy") == std::string::npos);
    }
    for (int i = 0; i < 10; ++i) {
        uint32_t id = s->spawn_now(false, 0);
        const Aircraft* a = get(*s, id); DFL_CHECK(a != nullptr); if (!a) continue;
        DFL_CHECK(a->phase == FlightPhase::AtGateTurnaround); DFL_CHECK_NEAR(a->speed_kts, 0, 1e-6);
        DFL_CHECK(a->turnaround_timer_s >= 8.0f && a->turnaround_timer_s < 18.0f);       // acceptance (3)
        DFL_CHECK_NEAR(a->turnaround_total_s, 24.0, 1e-6);
        Vec2 gp; DFL_CHECK(s->node_pos(a->assigned_gate_id, gp));
        const AircraftTypeDef* t = simfx::db().find_type(a->aircraft_type);
        DFL_CHECK_NEAR(std::hypot(a->pos.x - gp.x, a->pos.z - gp.z), t->length_m * 0.34, 0.05);   // fuselage centre 0.34 L behind the nose-wheel node
    }
}

DFL_TEST(sim_cleared_aircraft_lands_and_waits_for_taxi) {            // F-AIR-02 acceptance (2)
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(true, 0);
    DFL_CHECK(s->issue(cmd(CmdKind::ClearLand, id)).ok);
    float t = run_until(*s, 300, [&] { const Aircraft* a = get(*s, id); return a && a->phase == FlightPhase::TaxiToGate; });
    DFL_CHECK(t > 0);
    const Aircraft* a = get(*s, id); DFL_CHECK(a != nullptr);
    if (a) {
        DFL_CHECK(!a->taxi_cleared); DFL_CHECK(a->taxi_route.size() >= 2); DFL_CHECK(a->taxi_route.back() == a->assigned_gate_id);
        DFL_CHECK(!a->landing_lights); DFL_CHECK_NEAR(a->pos.y, 0.0, 1e-4);
    }
    DFL_CHECK(s->stats().movements == 1); DFL_CHECK(s->totals().landings == 1);
    DFL_CHECK_NEAR(s->profile().reputation, 92.8, 1e-3); DFL_CHECK_NEAR(s->profile().xp, 120, 1e-3); DFL_CHECK_NEAR(s->profile().budget, 220, 1e-3);
    auto mv = s->drain_movements(); DFL_CHECK(mv.size() == 1 && mv[0].is_landing);
    DFL_CHECK(simfx::count_log(*s, "Landed runway") == 1); DFL_CHECK(simfx::count_log(*s, "Arrival complete") == 1);
    // the aircraft sits still until the player gives a taxi instruction, then goes to the gate and starts its turnaround
    run(*s, 20.0f);
    a = get(*s, id); DFL_CHECK(a && a->phase == FlightPhase::TaxiToGate && a->speed_kts == 0.0f);
    DFL_CHECK(s->issue(cmd(CmdKind::TaxiToGate, id)).ok);
    float t2 = run_until(*s, 900, [&] { const Aircraft* x = get(*s, id); return x && x->phase == FlightPhase::AtGateTurnaround; });
    DFL_CHECK(t2 > 0);
    a = get(*s, id);
    if (a) { DFL_CHECK_NEAR(a->turnaround_timer_s, 70.0, 1.0); DFL_CHECK(a->taxi_cleared); }
}

DFL_TEST(sim_no_clearance_goes_around_and_third_removes_aircraft) { // F-AIR-02 acceptance (1) + (3)
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(true, 0);
    float rep = s->profile().reputation;
    // first go-around: -2 reputation, log mentions the missing clearance
    float t = run_until(*s, 200, [&] { const Aircraft* a = get(*s, id); return a && a->phase == FlightPhase::GoAround; });
    DFL_CHECK(t > 0);
    DFL_CHECK(simfx::count_log(*s, "no landing clearance") == 1); DFL_CHECK(simfx::count_log(*s, "go-around #1") == 1);
    DFL_CHECK_NEAR(s->profile().reputation, rep - 2.0, 1e-3);
    DFL_CHECK(s->stats().go_arounds == 1);
    // nag calls while on approach without clearance (airborne period 14 s)
    int nags = 0; for (const auto& e : s->log()) if (e.kind == LogKind::Request && e.text.find("request landing clearance") != std::string::npos) ++nags;
    DFL_CHECK(nags >= 2);
    // re-sequenced for another approach
    float t2 = run_until(*s, 200, [&] { const Aircraft* a = get(*s, id); return a && a->phase == FlightPhase::InboundApproach; });
    DFL_CHECK(t2 > 0); DFL_CHECK(simfx::count_log(*s, "Re-sequenced") == 1);
    { const Aircraft* a = get(*s, id); if (a) { DFL_CHECK(!a->cleared_to_land); DFL_CHECK(a->go_arounds == 1); } }
    // second go-around, then the third removes the aircraft with the extra -8
    float t3 = run_until(*s, 400, [&] { return get(*s, id) == nullptr || get(*s, id)->go_arounds == 2; });
    DFL_CHECK(t3 > 0);
    DFL_CHECK_NEAR(s->profile().reputation, rep - 4.0, 1e-3);
    float t4 = run_until(*s, 700, [&] { return get(*s, id) == nullptr; });
    DFL_CHECK(t4 > 0);
    DFL_CHECK(simfx::count_log(*s, "Minimum fuel") == 1);
    DFL_CHECK_NEAR(s->profile().reputation, rep - 2.0 - 2.0 - 2.0 - 8.0, 1e-3);
    DFL_CHECK(s->stats().go_arounds == 3);
    DFL_CHECK(s->aircraft().empty());
}

DFL_TEST(sim_cleared_aircraft_with_blocked_runway_is_forced_around) {
    auto s = simfx::sandbox();
    uint32_t dep = s->spawn_now(false, 0);
    Aircraft* d = s->find_mutable(dep);
    d->phase = FlightPhase::LineUpAndWait; d->pos = Vec3{-1300.0f, 0.0f, -800.0f};     // lined up on runway 0
    uint32_t id = s->spawn_now(true, 0);
    DFL_CHECK(s->issue(cmd(CmdKind::ClearLand, id)).ok);
    float rep = s->profile().reputation;
    float t = run_until(*s, 200, [&] { const Aircraft* a = get(*s, id); return a && a->phase == FlightPhase::GoAround; });
    DFL_CHECK(t > 0);
    DFL_CHECK(simfx::count_log(*s, "forced go-around") == 1);
    // -3 (forced) + -2 (go-around) ; the lined-up departure also nags but only ground delays cost reputation (not yet 45 s)
    DFL_CHECK(s->profile().reputation <= rep - 5.0f + 1e-3f && s->profile().reputation >= rep - 6.0f - 1e-3f);
}

DFL_TEST(sim_fog_requires_cat3_for_landing) {
    auto s = simfx::sandbox(); s->set_weather(WeatherType::Fog);
    uint32_t id = s->spawn_now(true, 0); s->issue(cmd(CmdKind::ClearLand, id));
    float t = run_until(*s, 200, [&] { const Aircraft* a = get(*s, id); return a && (a->phase == FlightPhase::GoAround || a->phase == FlightPhase::LandingRollout); });
    DFL_CHECK(t > 0); DFL_CHECK(get(*s, id)->phase == FlightPhase::GoAround);
    auto c = simfx::sandbox(); c->set_weather(WeatherType::Fog);
    UpgradeLevels u; u.cat_iii_ils = 1; c->set_upgrades(u);
    uint32_t id2 = c->spawn_now(true, 0); c->issue(cmd(CmdKind::ClearLand, id2));
    float t2 = run_until(*c, 200, [&] { const Aircraft* a = get(*c, id2); return a && (a->phase == FlightPhase::GoAround || a->phase == FlightPhase::LandingRollout); });
    DFL_CHECK(t2 > 0); DFL_CHECK(get(*c, id2)->phase == FlightPhase::LandingRollout);
}

DFL_TEST(sim_waiting_aircraft_nag_schedule_and_delay_penalty) {    // F-AIR-03 acceptance (1) + (2)
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(false, 0);
    s->find_mutable(id)->turnaround_timer_s = 0.0f;                   // ready for pushback, nobody answers
    float rep = s->profile().reputation;
    std::vector<std::pair<float, std::string>> calls; float t = 0;
    const float dt = 0.05f;
    while (t < 175.0f) {
        s->tick(dt); t += dt;
        for (const auto& e : s->drain_radio()) calls.push_back({t, e.text});
        if (std::fabs(t - 91.0f) < dt * 0.6f) DFL_CHECK_NEAR(s->profile().reputation, rep - 2.0, 1e-3);   // 91 s wait costs 2 reputation
    }
    DFL_CHECK(calls.size() == 6);                                     // 28, 56, 84, 112, 140, 168 s
    if (calls.size() >= 6) {
        const float want[6] = {28, 56, 84, 112, 140, 168};
        for (int i = 0; i < 6; ++i) DFL_CHECK_NEAR(calls[(size_t)i].first, want[i], 0.5);
        DFL_CHECK(calls[0].second.find("again") == std::string::npos && calls[0].second.find("ready for pushback") != std::string::npos);
        DFL_CHECK(calls[1].second.find("again") == std::string::npos);
        DFL_CHECK(calls[2].second.find("again, ") != std::string::npos);         // wait_s > 70
        DFL_CHECK(calls[4].second.find("again, ") != std::string::npos && calls[4].second.find("URGENT") == std::string::npos);
        DFL_CHECK(calls[5].second.find("URGENT") != std::string::npos);          // wait_s > 150
    }
    DFL_CHECK(simfx::count_log(*s, "Delay penalty") == 3);                       // at 45, 90, 135 s (175 s: 135 included)
    DFL_CHECK_NEAR(s->profile().reputation, rep - 3.0, 1e-3);
    DFL_CHECK(s->stats().delays_s > 170.0f);
    // answering resets the clock
    DFL_CHECK(s->issue(cmd(CmdKind::TaxiToRunway, id, 0)).ok);
    DFL_CHECK_NEAR(get(*s, id)->wait_s, 0.0, 1e-6);
}

DFL_TEST(sim_issue_command_logs_instruction_and_counts_clearances) {    // F-AIR-03 acceptance (3)
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(true, 1);
    CommandResult r = s->issue(cmd(CmdKind::ClearLand, id));
    DFL_CHECK(r.ok); DFL_CHECK(r.message.find("cleared to land 10R") != std::string::npos);
    DFL_CHECK(s->stats().clearances == 1);
    DFL_CHECK(!s->log().empty() && s->log().back().kind == LogKind::Instruction && s->log().back().text == "TWR: " + r.message);
    DFL_CHECK(s->log().back().clock.size() == 9 && s->log().back().clock.back() == 'Z');
    auto radio = s->drain_radio();
    DFL_CHECK(radio.size() >= 2 && radio[0].from == RadioEvent::From::Tower && radio[1].from == RadioEvent::From::Aircraft);
    DFL_CHECK(radio[0].text.find("cleared to land") != std::string::npos && radio[1].text.find("Cleared to land runway 10R") != std::string::npos);
    CommandResult bad = s->issue(cmd(CmdKind::ClearLand, 9999));
    DFL_CHECK(!bad.ok && bad.message == "Aircraft not found");
    DFL_CHECK(s->stats().clearances == 1);
    DFL_CHECK(s->log().back().kind == LogKind::Warning && s->log().back().text == "Command rejected: Aircraft not found");
    // runway override
    DFL_CHECK(s->issue(cmd(CmdKind::ClearLand, id, 2)).ok); DFL_CHECK(get(*s, id)->assigned_runway == 2);
}

DFL_TEST(sim_full_departure_chain_gate_to_climbout) {
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(false, 1, "G_G10");
    s->find_mutable(id)->turnaround_timer_s = 0.0f;
    run(*s, 1.0f);
    DFL_CHECK(get(*s, id)->phase == FlightPhase::AtGateTurnaround);                // no pushback without clearance
    CommandResult r = s->issue(cmd(CmdKind::TaxiToRunway, id, 1));
    DFL_CHECK(r.ok); DFL_CHECK(get(*s, id)->pushback_cleared && get(*s, id)->taxi_cleared);
    float t = run_until(*s, 200, [&] { return get(*s, id)->phase == FlightPhase::Pushback; }); DFL_CHECK(t >= 0);
    DFL_CHECK(simfx::count_log(*s, "Pushback started") == 1);
    float t2 = run_until(*s, 120, [&] { return get(*s, id)->phase == FlightPhase::TaxiToRunway; }); DFL_CHECK(t2 >= 0);
    // a tug pushed it back about 30 m (or the 70 s fallback timer ran out)
    float t3 = run_until(*s, 900, [&] { return get(*s, id)->phase == FlightPhase::HoldShort; }); DFL_CHECK(t3 >= 0);
    Vec2 rwA; DFL_CHECK(s->node_pos(s->airport().runways[1].node_a, rwA));
    DFL_CHECK(std::hypot(get(*s, id)->pos.x - rwA.x, get(*s, id)->pos.z - rwA.z) < 20.0f);
    // holds there nagging until cleared
    run(*s, 30.0f);
    DFL_CHECK(get(*s, id)->phase == FlightPhase::HoldShort); DFL_CHECK(simfx::count_log(*s, "holding for departure") >= 1);
    DFL_CHECK(s->issue(cmd(CmdKind::LineUpAndWait, id)).ok);
    run(*s, 1.0f); DFL_CHECK(get(*s, id)->phase == FlightPhase::LineUpAndWait);
    DFL_CHECK(s->issue(cmd(CmdKind::ClearTakeoff, id)).ok);
    run(*s, 0.5f); DFL_CHECK(get(*s, id)->phase == FlightPhase::TakeoffRoll);
    float t4 = run_until(*s, 60, [&] { return get(*s, id)->phase == FlightPhase::Climbout; }); DFL_CHECK(t4 > 0);
    DFL_CHECK(s->stats().movements == 1); DFL_CHECK(s->totals().takeoffs == 1); DFL_CHECK(!get(*s, id)->gear_down);
    DFL_CHECK(simfx::count_log(*s, "Departure airborne") == 1);
    float t5 = run_until(*s, 200, [&] { return get(*s, id) == nullptr; }); DFL_CHECK(t5 > 0);     // y > 1400 m or > 8500 m away
}

DFL_TEST(sim_auto_taxi_refused_at_high_difficulty_and_route_validation) {   // F-AIR-04 acceptance (1) + (2)
    auto s = simfx::sandbox(); s->set_difficulty(0.85f);
    uint32_t id = s->spawn_now(false, 0, "G_G10");
    CommandResult r = s->issue(cmd(CmdKind::TaxiToRunway, id, 0));
    DFL_CHECK(!r.ok && r.message.find("At this difficulty you must route the aircraft yourself") == 0);
    uint32_t in = s->spawn_now(true, 0);
    DFL_CHECK(!s->issue(cmd(CmdKind::TaxiToGate, in)).ok);
    s->set_difficulty(0.449f); DFL_CHECK(s->issue(cmd(CmdKind::TaxiToRunway, id, 0)).ok);
    s->set_difficulty(0.85f);
    auto path = s->taxinet().find_path("G_G10", s->airport().runways[0].node_a);
    DFL_CHECK(path.size() > 3);
    Command c = cmd(CmdKind::TaxiRoute, id); c.nodes = {path[0], path.back()};
    CommandResult bad = s->issue(c); DFL_CHECK(!bad.ok && bad.message.find("not connected by a taxiway") != std::string::npos);
    c.nodes = {path[0]}; DFL_CHECK(s->issue(c).message == "Route needs at least two points");
    // route that does not start where the aircraft is
    std::vector<std::string> far = s->taxinet().find_path("G_C3", s->airport().runways[0].node_a);
    c.nodes = far; CommandResult far_r = s->issue(c);
    DFL_CHECK(!far_r.ok && far_r.message.find("Route must start at the aircraft's position (") == 0);
    c.nodes = path; CommandResult good = s->issue(c);
    DFL_CHECK(good.ok); DFL_CHECK(good.message.find("taxi via") != std::string::npos); DFL_CHECK(good.message.find("to the runway") != std::string::npos);
    const Aircraft* a = get(*s, id); DFL_CHECK(a->player_route && a->route_final && a->taxi_step == 1 && a->pushback_cleared);
    DFL_CHECK(a->taxi_route == path);
}

DFL_TEST(sim_hard_difficulty_follows_player_route) {              // port of Rust hard_difficulty_requires_player_chosen_taxi_route
    auto s = simfx::make("KSFO", 4, 14.0f); s->set_difficulty(0.85f);
    s->set_random_disasters(false);
    DFL_CHECK(!s->taxinet().hold_short.empty()); DFL_CHECK(s->taxinet().gates.size() > 20);
    uint32_t id = 0; for (const auto& a : s->aircraft()) if (a.phase == FlightPhase::AtGateTurnaround) { id = a.id; break; }
    DFL_CHECK(id != 0);
    DFL_CHECK(!s->issue(cmd(CmdKind::TaxiToRunway, id, 0)).ok);
    const Aircraft* a0 = get(*s, id);
    Vec2 gate_pos{a0->pos.x, a0->pos.z};
    std::string start = s->taxinet().nearest(gate_pos, true);
    auto path = s->taxinet().find_path(start, s->airport().runways[(size_t)a0->assigned_runway].node_a);
    DFL_CHECK(path.size() > 3);
    Command c = cmd(CmdKind::TaxiRoute, id); c.nodes = path;
    CommandResult ok = s->issue(c); DFL_CHECK(ok.ok); DFL_CHECK(ok.message.find("taxi via") != std::string::npos);
    Vec3 p0 = get(*s, id)->pos;
    for (int i = 0; i < 4000; ++i) {
        s->tick(0.1f);
        std::vector<uint32_t> ids; for (const auto& a : s->aircraft()) if (a.hold_msg.find("cross") != std::string::npos) ids.push_back(a.id);
        for (uint32_t x : ids) s->issue(cmd(CmdKind::CrossRunway, x));
    }
    const Aircraft* a = get(*s, id);
    bool moved = !a || std::hypot(a->pos.x - p0.x, a->pos.z - p0.z) > 60.0f;
    DFL_CHECK(moved);
}

DFL_TEST(sim_crossing_clearance_and_hold_short) {                 // F-AIR-04 acceptance (3) + crossing stop
    auto s = simfx::sandbox(); s->set_difficulty(0.85f);
    uint32_t id = s->spawn_now(false, 0, "G_G10");
    // a route to runway 1L end (G10 is west; the path crosses 10R / 10L area?) -- find any route that enters a runway edge and goes on
    const TaxiNet& net = s->taxinet();
    std::vector<std::string> path = net.find_path("G_G10", "RW1R_A");
    DFL_CHECK(!path.empty());
    int enter = -1;
    for (size_t i = 1; i + 1 < path.size(); ++i) if (net.is_runway_edge(path[i], path[i + 1]) && !net.is_runway_edge(path[i - 1], path[i])) { enter = (int)i; break; }
    DFL_CHECK(enter > 0);
    // hold short at the node before the runway
    Command c = cmd(CmdKind::TaxiRoute, id); c.nodes = path; c.hold_short = path[(size_t)enter - 2 > 0 ? (size_t)enter - 2 : 1];
    std::string hold = c.hold_short;
    CommandResult r = s->issue(c); DFL_CHECK(r.ok);
    DFL_CHECK(r.message.find("hold short at " + hold) != std::string::npos);
    DFL_CHECK(get(*s, id)->hold_short_node == hold);
    s->find_mutable(id)->turnaround_timer_s = 0.0f;
    float t = run_until(*s, 600, [&] { return !get(*s, id)->hold_msg.empty(); }); DFL_CHECK(t >= 0);
    const Aircraft* a = get(*s, id);
    DFL_CHECK(a->hold_msg.find("holding short at " + hold) == 0);
    Vec2 hp; s->node_pos(hold, hp);
    DFL_CHECK(std::hypot(a->pos.x - hp.x, a->pos.z - hp.z) < 34.5f);
    DFL_CHECK_NEAR(a->speed_kts, 0.0, 1e-3);
    // it nags until released
    run(*s, 60.0f); DFL_CHECK(simfx::count_log(*s, "holding short at") >= 1);
    DFL_CHECK(s->issue(cmd(CmdKind::ContinueTaxi, id)).ok);
    DFL_CHECK(get(*s, id)->hold_short_node.empty());
    // next stop: the runway entry needs an explicit crossing clearance
    bool crossed = false; bool saw_cross_hold = false;
    for (int i = 0; i < 9000 && !crossed; ++i) {
        s->tick(0.1f);
        const Aircraft* b = get(*s, id); if (!b) break;
        if (b->hold_msg.find("request to cross") != std::string::npos) {
            saw_cross_hold = true; DFL_CHECK_NEAR(b->speed_kts, 0.0, 1e-3);
            DFL_CHECK(s->issue(cmd(CmdKind::CrossRunway, id)).ok); DFL_CHECK(get(*s, id)->cross_cleared);
            crossed = true;
        }
    }
    DFL_CHECK(saw_cross_hold);
    run(*s, 10.0f); DFL_CHECK(get(*s, id)->speed_kts > 1.0f);
    // low difficulty: no crossing stop
    auto e = simfx::sandbox(); e->set_difficulty(0.2f);
    uint32_t id2 = e->spawn_now(false, 0, "G_G10"); e->find_mutable(id2)->turnaround_timer_s = 0.0f;
    Command c2 = cmd(CmdKind::TaxiRoute, id2); c2.nodes = path; c2.hold_short = hold; e->issue(c2);
    DFL_CHECK(get(*e, id2)->hold_short_node.empty());                          // hold short only honoured when hold_short_required()
    for (int i = 0; i < 6000; ++i) { e->tick(0.1f); const Aircraft* b = get(*e, id2); if (b) DFL_CHECK(b->hold_msg.find("cross") == std::string::npos); }
}

DFL_TEST(sim_runway_incursion_penalty_and_cooldown) {            // F-AIR-05
    auto s = simfx::sandbox();
    uint32_t dep = s->spawn_now(false, 0), arr = s->spawn_now(true, 0);
    Aircraft* d = s->find_mutable(dep); d->phase = FlightPhase::TakeoffRoll; d->speed_kts = 60; d->cleared_for_takeoff = true; d->pos = Vec3{-1500.0f, 0.0f, -900.0f}; d->heading_deg = 117.74f;
    Aircraft* a = s->find_mutable(arr); a->phase = FlightPhase::LandingRollout; a->speed_kts = 120; a->pos = Vec3{-1000.0f, 0.0f, -700.0f}; a->heading_deg = 117.74f;
    float rep = s->profile().reputation;
    s->tick(0.1f);
    DFL_CHECK_NEAR(s->profile().reputation, rep - 10.0, 1e-3); DFL_CHECK(s->stats().incidents == 1);
    DFL_CHECK(simfx::count_log(*s, "RUNWAY INCURSION") == 1);
    s->tick(0.1f); DFL_CHECK(s->stats().incidents == 1);                       // 40 s cooldown
    auto notes = s->drain_notices(); bool saw = false; for (const auto& n : notes) if (n.category == NoticeCategory::Emergency && n.text.find("Runway incursion") != std::string::npos) saw = true;
    DFL_CHECK(saw);
}

DFL_TEST(sim_drone_in_the_way_stops_a_taxiing_aircraft) {         // port of Rust drone_in_the_way_stops_a_taxiing_aircraft
    auto s = simfx::make("KSFO", 2, 14.0f); s->set_random_disasters(false);
    uint32_t id = 0; for (const auto& a : s->aircraft()) if (a.phase == FlightPhase::TaxiToRunway) { id = a.id; break; }
    DFL_CHECK(id != 0);
    Vec3 before = get(*s, id)->pos;
    for (int i = 0; i < 60; ++i) {
        const Aircraft* a = get(*s, id); s->set_drone(true, Vec3{a->pos.x, a->pos.y + 6.0f, a->pos.z});
        s->tick(0.05f);
    }
    const Aircraft* a = get(*s, id);
    DFL_CHECK(a->speed_kts < 0.5f); DFL_CHECK(std::hypot(a->pos.x - before.x, a->pos.z - before.z) < 3.0f);
    DFL_CHECK(simfx::count_log(*s, "Drone") >= 1); DFL_CHECK(s->stats().incidents >= 1);
}

DFL_TEST(sim_ground_separation_holds_follower) {                  // F-AIR-04(c) / F-AIR-05: 42 m ahead, cos > 0.62
    auto s = simfx::sandbox();
    auto path = s->taxinet().find_path("G_G10", s->airport().runways[1].node_a);
    uint32_t lead = s->spawn_now(false, 1, "G_G10"), foll = s->spawn_now(false, 1, "G_G9");
    // place both on the route: follower 30 m behind the leader
    Aircraft* l = s->find_mutable(lead); Aircraft* f = s->find_mutable(foll);
    Vec2 p1, p2; s->node_pos(path[5], p1); s->node_pos(path[6], p2);
    float hdg = heading_to(p1, p2); Vec2 fw = unit_fwd(hdg);
    l->phase = FlightPhase::TaxiToRunway; f->phase = FlightPhase::TaxiToRunway;
    l->taxi_route = path; l->taxi_step = 7; l->taxi_cleared = true; l->pushback_cleared = true; l->pos = Vec3{p2.x, 0, p2.z}; l->heading_deg = hdg; l->speed_kts = 0;
    f->taxi_route = path; f->taxi_step = 7; f->taxi_cleared = true; f->pushback_cleared = true; f->pos = Vec3{p2.x - fw.x * 30.0f, 0, p2.z - fw.z * 30.0f}; f->heading_deg = hdg;
    l->taxi_cleared = false;                                                    // leader is held (waiting for instructions) so it stays put
    float rep = s->profile().reputation; (void)rep;
    Vec3 fp = f->pos;
    run(*s, 5.0f, 0.05f);
    DFL_CHECK_NEAR(get(*s, foll)->speed_kts, 0.0, 1e-3);
    DFL_CHECK(std::hypot(get(*s, foll)->pos.x - fp.x, get(*s, foll)->pos.z - fp.z) < 0.5f);
    DFL_CHECK(simfx::count_log(*s, "Holding for traffic ahead") == 1);        // Warning log with 30 s cooldown
    run(*s, 31.0f, 0.05f); DFL_CHECK(simfx::count_log(*s, "Holding for traffic ahead") == 2);
    // a ground conflict costs no reputation by itself (only the leader's waiting delay penalty may apply)
    DFL_CHECK(s->profile().reputation > 80.0f);
}

DFL_TEST(sim_player_route_end_short_of_destination_waits) {
    auto s = simfx::sandbox(); s->set_difficulty(0.85f);
    uint32_t id = s->spawn_now(false, 0, "G_G10"); s->find_mutable(id)->turnaround_timer_s = 0.0f;
    auto path = s->taxinet().find_path("G_G10", s->airport().runways[0].node_a);
    Command c = cmd(CmdKind::TaxiRoute, id); c.nodes.assign(path.begin(), path.begin() + 6);
    CommandResult r = s->issue(c); DFL_CHECK(r.ok); DFL_CHECK(!get(*s, id)->route_final);
    DFL_CHECK(r.message.find("to the runway") == std::string::npos);
    float t = run_until(*s, 600, [&] { return get(*s, id)->hold_msg.find("end of the assigned route") != std::string::npos; });
    DFL_CHECK(t >= 0);
    DFL_CHECK(!get(*s, id)->taxi_cleared); DFL_CHECK_NEAR(get(*s, id)->speed_kts, 0.0, 1e-3);
}

DFL_TEST(sim_sandbox_commands_on_wrong_phase_are_rejected) {
    auto s = simfx::sandbox();
    uint32_t in = s->spawn_now(true, 0), dep = s->spawn_now(false, 0);
    DFL_CHECK(!s->issue(cmd(CmdKind::TaxiToRunway, in, 0)).ok);               // airborne aircraft cannot taxi
    DFL_CHECK(!s->issue(cmd(CmdKind::TaxiToGate, dep)).ok);
    DFL_CHECK(!s->issue(cmd(CmdKind::GoAround, dep)).ok);
    DFL_CHECK(s->issue(cmd(CmdKind::GoAround, in)).ok); DFL_CHECK(get(*s, in)->phase == FlightPhase::GoAround);
    DFL_CHECK(s->issue(cmd(CmdKind::HoldShort, dep)).ok);
}

DFL_TEST(sim_snow_departures_are_deiced_when_pad_exists) {
    // KSFO has no de-ice pad: needs_deice departures use the mobile trucks only via SendToDeIce
    auto s = simfx::sandbox(); s->set_weather(WeatherType::Snow);
    uint32_t dep = s->spawn_now(false, 0, "G_G10");
    DFL_CHECK(s->issue(cmd(CmdKind::SendToDeIce, dep)).ok);
    DFL_CHECK(get(*s, dep)->phase == FlightPhase::DeIcing); DFL_CHECK_NEAR(get(*s, dep)->turnaround_timer_s, 8.0, 1e-6);
    float t = run_until(*s, 30, [&] { return get(*s, dep)->phase == FlightPhase::TaxiToRunway; }); DFL_CHECK(t >= 0);
    DFL_CHECK(get(*s, dep)->deiced);
}

DFL_TEST(sim_log_is_capped_at_600) {
    auto s = simfx::sandbox();
    for (int i = 0; i < 700; ++i) s->issue(cmd(CmdKind::ClearLand, 12345));
    DFL_CHECK(s->log().size() <= 600); DFL_CHECK(s->log().size() >= 500);
}

DFL_TEST(sim_load_airport_switches_network) {
    auto s = simfx::make("KSFO");
    DFL_CHECK(s->taxinet().size() == 985);
    s->load_airport(simfx::airport("EGLL"));
    DFL_CHECK(s->airport().icao == "EGLL"); DFL_CHECK(s->taxinet().size() == simfx::airport("EGLL").taxi_nodes.size());
    DFL_CHECK(!s->aircraft().empty());
    run(*s, 30.0f);
}

DFL_TEST(sim_head_on_taxi_standoff_is_broken_by_ramp_control) {   // deviation from the Rust (which deadlocks): documented in INTEGRATION_sim.md
    auto s = simfx::sandbox();
    auto path = s->taxinet().find_path("G_G10", s->airport().runways[1].node_a);
    uint32_t a = s->spawn_now(false, 1, "G_G10"), b = s->spawn_now(false, 1, "G_G9");
    Vec2 p1, p2; s->node_pos(path[8], p1); s->node_pos(path[9], p2);
    float hdg = heading_to(p1, p2);
    Aircraft* x = s->find_mutable(a); Aircraft* y = s->find_mutable(b);
    x->phase = y->phase = FlightPhase::TaxiToRunway; x->taxi_cleared = y->taxi_cleared = true; x->pushback_cleared = y->pushback_cleared = true;
    x->taxi_route = path; x->taxi_step = 9; x->pos = Vec3{p1.x, 0, p1.z}; x->heading_deg = hdg;
    std::vector<std::string> rev(path.rbegin(), path.rend());
    y->taxi_route = rev; y->taxi_step = (path.size() - 9); y->pos = Vec3{p2.x, 0, p2.z}; y->heading_deg = std::fmod(hdg + 180.0f, 360.0f);
    run(*s, 10.0f); DFL_CHECK(get(*s, a)->speed_kts == 0.0f && get(*s, b)->speed_kts == 0.0f);     // stand-off
    run(*s, 60.0f); DFL_CHECK(simfx::count_log(*s, "Taxi conflict cleared") >= 1);
    DFL_CHECK(get(*s, a)->speed_kts > 1.0f || get(*s, b)->speed_kts > 1.0f);
}
