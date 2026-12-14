// Aircraft creation: gate selection, stand fitting, arrival/departure spawn, initial traffic. Port of
// src/sim/aircraft.rs::spawn_aircraft, src/data/airports/mod.rs::{usable_gates, fit_type, gate_fit} and
// Simulation::rebuild_for_current_airport (initial population).
// NOTE: the Rust gate_fit also tests building footprints (src/data/real); those polygons are not part of the exported JSON,
// so only the neighbouring-stand wing-tip test is applied here.
#include "Dfl/sim_impl.h"
#include <algorithm>
#include <cmath>
#include <cstdio>

namespace dfl {

bool Simulation::Impl::gate_fit(const TaxiNet::Node& node, float len, float span) const {
    float r = deg2rad(node.heading_deg);
    float f[2] = {std::sin(r), -std::cos(r)}, rg[2] = {std::cos(r), std::sin(r)};
    float nb_span = std::min(span, 36.0f);
    for (size_t i = 0; i < net.size(); ++i) {
        const TaxiNet::Node& q = net.node((int)i);
        if (!(q.kind == TaxiNodeKind::Gate || q.kind == TaxiNodeKind::RemoteStand) || q.id == node.id) continue;
        float dx = q.pos.x - node.pos.x, dz = q.pos.z - node.pos.z;
        float along = dx * f[0] + dz * f[1], lat = std::fabs(dx * rg[0] + dz * rg[1]);
        float dh = std::fabs(std::fmod(q.heading_deg - node.heading_deg + 540.0f, 360.0f) - 180.0f);
        if (dh < 45.0f && std::fabs(along) < 0.45f * len && lat < span * 0.5f + nb_span * 0.5f + 3.0f) return false;
    }
    return true;
}

std::vector<std::string> Simulation::Impl::usable_gates(const std::vector<std::string>& occupied) const {
    std::vector<Vec2> occ;
    for (const std::string& id : occupied) { int i = net.find(id); if (i >= 0) occ.push_back(net.node(i).pos); }
    auto is_free = [&](const TaxiNet::Node& n) {
        for (const Vec2& p : occ) { float dx = p.x - n.pos.x, dz = p.z - n.pos.z; if (dx * dx + dz * dz < 48.0f * 48.0f) return false; }
        return true;
    };
    const AircraftTypeDef* e190 = db ? db->find_type("E190") : nullptr;
    float e_len = e190 ? e190->length_m : 36.2f, e_span = e190 ? e190->wingspan_m : 28.7f;
    std::vector<std::string> fits, any, all;
    for (const std::string& gid : net.gates) {
        int i = net.find(gid); if (i < 0) continue;
        const TaxiNet::Node& n = net.node(i);
        all.push_back(gid);
        if (!is_free(n)) continue;
        any.push_back(gid);
        if (gate_fit(n, e_len, e_span)) fits.push_back(gid);
    }
    if (!fits.empty()) return fits;
    return any.empty() ? all : any;
}

const AircraftTypeDef& Simulation::Impl::fit_type(const std::string& gate_id, const AircraftTypeDef& want, const std::vector<const AircraftTypeDef*>& fleet) const {
    int gi = net.find(gate_id); if (gi < 0) return want;
    const TaxiNet::Node& node = net.node(gi);
    if (gate_fit(node, want.length_m, want.wingspan_m)) return want;
    std::vector<const AircraftTypeDef*> cands;
    for (const AircraftTypeDef* t : fleet) if (t->wingspan_m < want.wingspan_m) cands.push_back(t);
    std::stable_sort(cands.begin(), cands.end(), [](const AircraftTypeDef* a, const AircraftTypeDef* b) { return a->wingspan_m > b->wingspan_m; });
    for (const AircraftTypeDef* t : cands) if (gate_fit(node, t->length_m, t->wingspan_m)) return *t;
    return cands.empty() ? want : *cands.back();
}

Aircraft Simulation::Impl::spawn_aircraft(uint32_t id, bool inbound, int runway_idx, const std::string& gate_id) {
    const AirlineDef* airline = nullptr;
    if (ap.icao == "EDDI" && rng.chance(0.5f) && db) airline = db->find_airline("NGA");
    if (!airline) airline = airline_pool[rng.index(airline_pool.size())];
    std::vector<const AircraftTypeDef*> fleet;
    for (const std::string& t : airline->fleet) { const AircraftTypeDef* d = db ? db->find_type(t) : nullptr; if (d) fleet.push_back(d); }
    const AircraftTypeDef* chosen = fleet.empty() ? &type_info(db, "A320") : fleet[rng.index(fleet.size())];
    const AircraftTypeDef& ac_type = fit_type(gate_id, *chosen, fleet);
    int flight_num = rng.range_int(101, 2999);
    Aircraft a;
    a.id = id;
    a.callsign = airline->icao + std::to_string(flight_num);
    const char* suffix = ac_type.super_heavy ? " Super" : (ac_type.heavy ? " Heavy" : "");
    a.radio_callsign = airline->callsign + " " + std::to_string(flight_num) + suffix;
    a.airline_icao = airline->icao; a.airline_name = airline->name; a.aircraft_type = ac_type.id; a.is_cargo = airline->is_cargo;
    a.primary = airline->primary; a.secondary = airline->secondary; a.tail = airline->tail;
    int nrw = (int)ap.runways.size();
    a.assigned_runway = ((runway_idx % nrw) + nrw) % nrw;
    const RunwayDef& rw = ap.runways[(size_t)a.assigned_runway];
    Vec2 a_pt, b_pt; runway_endpoints(rw, a_pt, b_pt);
    a.squawk = (uint16_t)(rng.range_int(1, 7) * 1000 + rng.range_int(0, 8) * 100 + rng.range_int(0, 8) * 10 + rng.range_int(0, 8));
    a.assigned_gate_id = gate_id; a.route_final = true; a.runway_dir_b = false;

    if (inbound) {
        float dist_m = 3200.0f + rng.range(0.0f, 1400.0f);
        float approach_hdg = rw.curved_approach ? std::fmod(rw.heading_deg - 47.0f + 360.0f, 360.0f) : rw.heading_deg;
        float app_rad = deg2rad(approach_hdg);
        float px = a_pt.x - std::sin(app_rad) * dist_m, pz = a_pt.z + std::cos(app_rad) * dist_m;
        float py = std::max(dist_m * std::tan(deg2rad(rw.steep_approach_deg)), 160.0f);
        a.phase = FlightPhase::InboundApproach; a.pos = Vec3{px, py, pz}; a.heading_deg = approach_hdg; a.pitch_deg = -rw.steep_approach_deg;
        a.speed_kts = ac_type.approach_speed_kts + 35.0f; a.target_altitude_m = py; a.current_taxiway = "APP";
        a.turnaround_total_s = 28.0f; a.landing_lights = true; a.gear_down = true;
    } else {
        int gi = net.find(gate_id);
        const TaxiNet::Node* gn = gi >= 0 ? &net.node(gi) : (net.size() ? &net.node(0) : nullptr);
        a.phase = FlightPhase::AtGateTurnaround;
        if (gn) {
            Vec2 fw = unit_fwd(gn->heading_deg); float back = ac_type.length_m * 0.34f;
            a.pos = Vec3{gn->pos.x - fw.x * back, 0.0f, gn->pos.z - fw.z * back}; a.heading_deg = gn->heading_deg;
        }
        a.current_taxiway = "GATE"; a.turnaround_timer_s = rng.range(8.0f, 18.0f); a.turnaround_total_s = 24.0f;
        a.landing_lights = false; a.gear_down = true;
    }
    return a;
}

void Simulation::Impl::populate_initial() {
    if (ap.runways.empty() || net.gates.empty() || airline_pool.empty()) return;
    std::vector<std::string> used;
    auto take_gate = [&]() {
        std::vector<std::string> g = usable_gates(used);
        std::string id = g[(used.size() * 7 + 1) % g.size()];
        used.push_back(id); return id;
    };
    int nrw = (int)ap.runways.size();
    // 1. short final, cleared (so there is something on approach right away)
    {
        std::string gid = take_gate();
        int rw_idx = nrw > 2 ? 2 : 0;
        const RunwayDef& rw = ap.runways[(size_t)(rw_idx % nrw)];
        Vec2 a_pt, b_pt; runway_endpoints(rw, a_pt, b_pt);
        Aircraft ac = spawn_aircraft(next_ac_id, true, rw_idx, gid);
        float app_hdg = rw.curved_approach ? std::fmod(rw.heading_deg - 47.0f + 360.0f, 360.0f) : rw.heading_deg;
        float app_rad = deg2rad(app_hdg), dist_m = 680.0f;
        ac.phase = FlightPhase::FinalApproach; ac.heading_deg = app_hdg;
        ac.pos.x = a_pt.x - std::sin(app_rad) * dist_m; ac.pos.z = a_pt.z + std::cos(app_rad) * dist_m;
        ac.pos.y = std::max(dist_m * std::tan(deg2rad(rw.steep_approach_deg)), 62.0f);
        ac.target_altitude_m = ac.pos.y; ac.speed_kts = ty(ac).approach_speed_kts + 6.0f; ac.cleared_to_land = true;
        next_ac_id += 1; aircraft.push_back(ac);
    }
    // 1b. landing rollout in front of the tower
    {
        std::string gid = take_gate();
        const RunwayDef& rw = ap.runways[0];
        Aircraft ac = spawn_aircraft(next_ac_id, true, 0, gid);
        float rad = deg2rad(rw.heading_deg);
        ac.phase = FlightPhase::LandingRollout; ac.heading_deg = rw.heading_deg;
        ac.pos = Vec3{rw.center.x - std::sin(rad) * 260.0f, 0.0f, rw.center.z + std::cos(rad) * 260.0f};
        ac.speed_kts = 88.0f; ac.gear_down = true;
        next_ac_id += 1; aircraft.push_back(ac);
    }
    // 2. mid-distance inbound
    {
        std::string gid = take_gate();
        Aircraft ac = spawn_aircraft(next_ac_id, true, 1 % nrw, gid);
        next_ac_id += 1; aircraft.push_back(ac);
    }
    // 3. departure already taxiing toward runway 0
    {
        std::string gid = take_gate();
        Aircraft ac = spawn_aircraft(next_ac_id, false, 0, gid);
        const RunwayDef& rw = ap.runways[0];
        std::vector<std::string> route = net.find_path(gid, rw.node_a);
        if (route.size() >= 2) {
            ac.phase = FlightPhase::TaxiToRunway; ac.taxi_route = route; ac.taxi_step = 1; ac.speed_kts = 16.0f;
            ac.cleared_for_takeoff = false; ac.taxi_cleared = true; ac.pushback_cleared = true;
            int n1 = net.find(route[1]);
            if (n1 >= 0) {
                ac.heading_deg = heading_to(Vec2{ac.pos.x, ac.pos.z}, net.node(n1).pos);
                ac.current_taxiway = taxiway_label_between(net, route[0], route[1]);
            }
        }
        next_ac_id += 1; aircraft.push_back(ac);
    }
    // 4. departure lined up on runway 1
    if (nrw > 1) {
        std::string gid = take_gate();
        int rw_idx = 1 % nrw;
        const RunwayDef& rw = ap.runways[(size_t)rw_idx];
        Vec2 a_pt, b_pt; runway_endpoints(rw, a_pt, b_pt);
        Aircraft ac = spawn_aircraft(next_ac_id, false, rw_idx, gid);
        float rad = deg2rad(rw.heading_deg);
        ac.phase = FlightPhase::LineUpAndWait; ac.pos = Vec3{a_pt.x + std::sin(rad) * 45.0f, 0.0f, a_pt.z - std::cos(rad) * 45.0f};
        ac.heading_deg = rw.heading_deg; ac.speed_kts = 0.0f; ac.cleared_for_takeoff = false;
        next_ac_id += 1; aircraft.push_back(ac);
    }
    // 5..7. parked airliners
    for (int i = 0; i < 3; ++i) {
        std::string gid = take_gate();
        Aircraft ac = spawn_aircraft(next_ac_id, false, i % nrw, gid);
        ac.turnaround_timer_s = 10.0f + (float)i * 8.0f;
        if (weather == WeatherType::Snow) ac.needs_deice = !net.deice_pads.empty();
        next_ac_id += 1; aircraft.push_back(ac);
    }
}

} // namespace dfl
