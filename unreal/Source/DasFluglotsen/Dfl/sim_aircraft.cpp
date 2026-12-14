// Per-aircraft flight/taxi state machine, clearance gating, nagging, separation and penalties.
// Faithful port of Simulation::step_aircraft (src/sim/mod.rs:1331-1900) and player.rs::react_to_hazards.
#include "Dfl/sim_impl.h"
#include <algorithm>
#include <cmath>
#include <cstdarg>
#include <cstdio>

namespace dfl {

namespace {
const float kKt = 0.5144f;
bool is_stand_kind(TaxiNodeKind k) { return k == TaxiNodeKind::Gate || k == TaxiNodeKind::RemoteStand; }
std::string fmt(const char* f, ...) __attribute__((format(printf, 1, 2)));
std::string fmt(const char* f, ...) {
    char b[320]; va_list ap; va_start(ap, f); std::vsnprintf(b, sizeof b, f, ap); va_end(ap); return b;
}
}

bool Simulation::Impl::react_to_hazards(Aircraft& ac, float dt, HazardHit& out) {
    float r = deg2rad(ac.heading_deg);
    float f[2] = {std::sin(r), -std::cos(r)}, rt[2] = {std::cos(r), std::sin(r)};
    const AircraftTypeDef& t = ty(ac);
    float l = t.length_m, half_span = t.wingspan_m * 0.5f;
    for (const Hazard& h : hazards) {
        float rel[2] = {h.pos.x - ac.pos.x, h.pos.z - ac.pos.z};
        float along = rel[0] * f[0] + rel[1] * f[1];
        float lat = std::fabs(rel[0] * rt[0] + rel[1] * rt[1]);
        float dist = std::sqrt(rel[0] * rel[0] + rel[1] * rel[1]);
        switch (ac.phase) {
            case FlightPhase::TaxiToGate: case FlightPhase::TaxiToRunway: case FlightPhase::TaxiToDeIce: case FlightPhase::Pushback: {
                bool pushing = ac.phase == FlightPhase::Pushback;
                float dir_along = pushing ? -along : along;
                float reach = pushing ? l * 0.5f + 45.0f : l * 0.5f + 60.0f;
                bool blocked = (dir_along > -l * 0.1f && dir_along < reach && lat < std::min(half_span, 24.0f) + 3.5f) || dist < l * 0.5f + 6.0f;
                if (blocked) {
                    if (!pushing && ac.speed_kts > 0.0f) {
                        float v = ac.speed_kts * kKt;
                        ac.pos.x += f[0] * v * dt; ac.pos.z += f[1] * v * dt;
                        ac.speed_kts = std::max(ac.speed_kts - 34.0f * dt, 0.0f);
                    } else ac.speed_kts = 0.0f;
                    out.kind = HitKind::Stopped; out.buggy = h.buggy; out.on_runway = h.on_runway >= 0; return true;
                }
                break;
            }
            case FlightPhase::TakeoffRoll: case FlightPhase::LandingRollout:
                if (h.on_runway == ac.assigned_runway && along > -l * 0.5f && along < 1400.0f) {
                    ac.speed_kts = std::max(ac.speed_kts - 75.0f * dt, 0.0f);
                    float v = ac.speed_kts * kKt;
                    ac.pos.x += f[0] * v * dt; ac.pos.z += f[1] * v * dt;
                    if (ac.phase == FlightPhase::TakeoffRoll && ac.speed_kts < 4.0f) { ac.phase = FlightPhase::HoldShort; ac.cleared_for_takeoff = false; ac.cleared_line_up = false; }
                    out.kind = HitKind::Rejected; out.buggy = h.buggy; out.on_runway = true; return true;
                }
                break;
            case FlightPhase::InboundApproach: case FlightPhase::FinalApproach:
                if (h.on_runway == ac.assigned_runway && ac.cleared_to_land && std::fabs(along) < 5200.0f && ac.pos.y < 900.0f) {
                    ac.phase = FlightPhase::GoAround; ac.cleared_to_land = false; ac.go_arounds += 1;
                    out.kind = HitKind::WentAround; out.buggy = h.buggy; out.on_runway = true; return true;
                }
                break;
            default: break;
        }
    }
    return false;
}

void Simulation::Impl::handle_hazard_hits(const std::vector<HazardHit>& hits, float dt) {
    (void)dt;
    if (hits.empty() || hit_cd > 0.0f) return;
    hit_cd = 5.0f;
    const HazardHit& h = hits.front();
    const char* who = h.buggy >= 0 ? "buggy" : "pedestrian";
    hazard_hits.push_back(h);
    if (hazard_hits.size() > 64) hazard_hits.erase(hazard_hits.begin(), hazard_hits.begin() + 16);
    std::string text;
    switch (h.kind) {
        case HitKind::Stopped: text = fmt("%s: Tower, we've stopped - there is a %s directly ahead on the taxiway. Please clear the movement area.", h.callsign.c_str(), who); break;
        case HitKind::Rejected: text = fmt("%s: Rejecting takeoff - there is a %s on the runway! Tower, what is going on?", h.callsign.c_str(), who); break;
        case HitKind::WentAround: text = fmt("%s: Going around - %s on the runway. Tower, please advise.", h.callsign.c_str(), who); break;
    }
    say(RadioEvent::From::Aircraft, h.callsign, text, true);
    switch (h.kind) {
        case HitKind::Stopped:
            if (rep_cd <= 0.0f) { rep_cd = 15.0f; adjust_rep(-1.0f); log_event(LogKind::Warning, h.callsign, fmt("Aircraft braked hard for a %s in its path (-1 reputation).", who)); }
            break;
        case HitKind::Rejected: case HitKind::WentAround:
            stats.incidents += 1;
            if (h.kind == HitKind::WentAround) stats.go_arounds += 1;
            log_event(LogKind::Incident, h.callsign, fmt("Runway incursion by a %s: %s.", who, h.kind == HitKind::Rejected ? "takeoff rejected" : "aircraft went around"));
            break;
    }
}

void Simulation::Impl::step_aircraft(float dt) {
    struct Ev { LogKind kind; std::string cs, text; };
    struct Done { bool landing; std::string cs; EmergencyKind emg; };
    std::vector<Ev> events; std::vector<std::pair<std::string, std::string>> calls; std::vector<std::pair<std::string, std::string>> auto_goarounds;
    std::vector<Done> completed;
    bool auto_mode = mode == SimMode::Landing;
    bool has_cat3 = up.cat_iii_ils > 0;
    float crew_mult = 1.0f + (float)up.extra_ground_crew * 0.25f;
    float rep_delta = 0.0f, delay_acc = 0.0f; int new_go_arounds = 0; bool incursion_call = false;
    bool use_drone = drone_active && !auto_mode;
    std::vector<std::string> drone_hits, ground_blocked; std::vector<HazardHit> player_hits;

    struct GPos { uint32_t id; Vec2 p; };
    struct Occ { uint32_t id; int rwy; };
    std::vector<GPos> ground_pos; std::vector<Occ> occupied;
    for (const Aircraft& a : aircraft) {
        switch (a.phase) {
            case FlightPhase::TaxiToGate: case FlightPhase::TaxiToRunway: case FlightPhase::TaxiToDeIce: case FlightPhase::HoldShort: case FlightPhase::LineUpAndWait: case FlightPhase::DeIcing:
                ground_pos.push_back({a.id, Vec2{a.pos.x, a.pos.z}}); break;
            default: break;
        }
        if (a.phase == FlightPhase::LandingRollout || a.phase == FlightPhase::TakeoffRoll || a.phase == FlightPhase::LineUpAndWait || (a.phase == FlightPhase::TaxiToGate && !a.taxi_cleared && !auto_mode))
            occupied.push_back({a.id, a.assigned_runway});
    }

    for (Aircraft& ac : aircraft) {
        ac.beacon_flash = std::fmod(ac.beacon_flash + dt * 3.0f, 1.0f);
        const RunwayDef& rw = runway(ac);
        Vec2 rw_a, rw_b; runway_endpoints(rw, rw_a, rw_b);
        const AircraftTypeDef& tdef = ty(ac);

        if (use_drone) {
            float ddx = ac.pos.x - drone_pos.x, ddy = ac.pos.y + 4.0f - drone_pos.y, ddz = ac.pos.z - drone_pos.z;
            bool near = std::sqrt(ddx * ddx + ddy * ddy + ddz * ddz) < tdef.length_m * 0.5f + 22.0f;
            if (near) {
                float rad = deg2rad(ac.heading_deg);
                switch (ac.phase) {
                    case FlightPhase::TaxiToGate: case FlightPhase::TaxiToRunway: case FlightPhase::TaxiToDeIce: case FlightPhase::Pushback: case FlightPhase::HoldShort: case FlightPhase::LineUpAndWait:
                        if (ac.speed_kts > 0.5f || ac.phase == FlightPhase::Pushback) drone_hits.push_back(ac.radio_callsign);
                        ac.speed_kts = 0.0f; continue;
                    case FlightPhase::TakeoffRoll: case FlightPhase::LandingRollout: {
                        ac.speed_kts = std::max(ac.speed_kts - 75.0f * dt, 0.0f);
                        float v = ac.speed_kts * kKt;
                        ac.pos.x += std::sin(rad) * v * dt; ac.pos.z -= std::cos(rad) * v * dt;
                        if (ac.phase == FlightPhase::TakeoffRoll && ac.speed_kts < 4.0f) { ac.phase = FlightPhase::HoldShort; ac.cleared_for_takeoff = false; ac.cleared_line_up = false; }
                        drone_hits.push_back(ac.radio_callsign); continue;
                    }
                    case FlightPhase::InboundApproach: case FlightPhase::FinalApproach:
                        ac.phase = FlightPhase::GoAround; ac.cleared_to_land = false; ac.go_arounds += 1; new_go_arounds += 1;
                        drone_hits.push_back(ac.radio_callsign); continue;
                    default: break;
                }
            }
        }
        if (!hazards.empty() && !auto_mode) {
            HazardHit hit;
            if (react_to_hazards(ac, dt, hit)) { hit.callsign = ac.radio_callsign; player_hits.push_back(hit); continue; }
        }

        // a stationary aircraft that is waiting on the tower: escalate while ignored
        bool waiting = false; std::string waiting_msg;
        switch (ac.phase) {
            case FlightPhase::HoldShort: case FlightPhase::LineUpAndWait:
                if (!auto_mode && !ac.cleared_for_takeoff) { waiting = true; waiting_msg = "holding for departure, request takeoff clearance"; }
                break;
            case FlightPhase::TaxiToGate: case FlightPhase::TaxiToRunway: case FlightPhase::TaxiToDeIce:
                if (!auto_mode && (!ac.taxi_cleared || !ac.hold_msg.empty())) {
                    waiting = true;
                    waiting_msg = !ac.hold_msg.empty() ? ac.hold_msg : (ac.phase == FlightPhase::TaxiToGate ? "stopped clear of the runway, request taxi to the gate" : "request taxi");
                }
                break;
            case FlightPhase::AtGateTurnaround:
                if (!auto_mode && ac.turnaround_timer_s <= 0.0f && !ac.pushback_cleared) { waiting = true; waiting_msg = "ready for pushback and start, request taxi clearance"; }
                break;
            case FlightPhase::InboundApproach: case FlightPhase::FinalApproach:
                if (!auto_mode && !ac.cleared_to_land && dist2d(Vec2{ac.pos.x, ac.pos.z}, rw_a) < 7000.0f) { waiting = true; waiting_msg = "on approach, request landing clearance"; }
                break;
            default: break;
        }
        if (waiting) {
            ac.wait_s += dt; ac.nag_s += dt;
            bool airborne = ac.phase == FlightPhase::InboundApproach || ac.phase == FlightPhase::FinalApproach;
            float period = airborne ? 14.0f : 28.0f;
            if (ac.nag_s >= period) {
                ac.nag_s = 0.0f;
                const char* tone = ac.wait_s > 150.0f ? "URGENT \xE2\x80\x94 passengers and crew are getting restless; " : (ac.wait_s > 70.0f ? "again, " : "");
                calls.push_back({ac.radio_callsign, phr::nag(ac.radio_callsign, tone, waiting_msg)});
                events.push_back({LogKind::Request, ac.radio_callsign, fmt("%s (%.0fs unanswered)", waiting_msg.c_str(), ac.wait_s)});
            }
            if (!airborne) {
                delay_acc += dt;
                if (std::fmod(ac.wait_s, 45.0f) < dt && ac.wait_s > 45.0f) {
                    rep_delta -= 1.0f;
                    events.push_back({LogKind::Warning, ac.radio_callsign, fmt("Delay penalty: waited %.0fs without instruction", ac.wait_s)});
                }
            }
        } else {
            ac.nag_s = 0.0f;
            if (!(ac.phase == FlightPhase::InboundApproach || ac.phase == FlightPhase::FinalApproach)) ac.wait_s = 0.0f;
        }

        switch (ac.phase) {
            case FlightPhase::InboundApproach: case FlightPhase::FinalApproach: {
                float speed_mps = ac.speed_kts * kKt;
                Vec2 cur{ac.pos.x, ac.pos.z};
                float dist_to_thresh = dist2d(cur, rw_a);
                float desired_hdg = (rw.curved_approach && dist_to_thresh > 850.0f) ? heading_to(cur, Vec2{rw_a.x - 900.0f, rw_a.z - 180.0f}) : heading_to(cur, rw_a);
                float prev_hdg = ac.heading_deg;
                ac.heading_deg = lerp_angle_deg(ac.heading_deg, desired_hdg, dt * 1.4f);
                float turn_rate = std::fmod(ac.heading_deg - prev_hdg + 540.0f, 360.0f) - 180.0f;
                ac.bank_deg = std::min(std::max(turn_rate * 2.2f, -28.0f), 28.0f);
                float rad = deg2rad(ac.heading_deg);
                ac.pos.x += std::sin(rad) * speed_mps * dt; ac.pos.z -= std::cos(rad) * speed_mps * dt;
                float glide_tan = std::tan(deg2rad(rw.steep_approach_deg));
                float target_y = std::max(std::max(dist_to_thresh - 110.0f, 0.0f) * glide_tan, 0.0f);
                ac.pos.y += (target_y - ac.pos.y) * std::min(dt * 2.0f, 1.0f);
                float fl = 1.0f - std::min(std::max(dist_to_thresh / 420.0f, 0.0f), 1.0f);
                float flare = fl * fl;
                float target_pitch = (-rw.steep_approach_deg + 1.5f) * (1.0f - flare) + 4.0f * flare;
                ac.pitch_deg += (target_pitch - ac.pitch_deg) * std::min(dt * 2.5f, 1.0f);
                if (dist_to_thresh < 2400.0f) {
                    ac.phase = FlightPhase::FinalApproach;
                    ac.speed_kts = std::max(ac.speed_kts - 12.0f * dt, tdef.approach_speed_kts);
                }
                if (dist_to_thresh < 130.0f) {
                    bool fog_ok = weather != WeatherType::Fog || has_cat3 || auto_mode;
                    bool rwy_blocked = false;
                    if (!auto_mode) for (const Occ& o : occupied) if (o.id != ac.id && o.rwy == ac.assigned_runway) { rwy_blocked = true; break; }
                    if (rwy_blocked && ac.cleared_to_land) {
                        events.push_back({LogKind::Warning, ac.radio_callsign, "Runway " + rw.designator_a + " occupied \xE2\x80\x94 forced go-around"});
                        rep_delta -= 3.0f; ac.cleared_to_land = false;
                    }
                    if ((ac.cleared_to_land || auto_mode) && fog_ok && !rwy_blocked) {
                        ac.phase = FlightPhase::LandingRollout; ac.pos.y = 0.0f; ac.bank_deg = 0.0f; ac.smoke_timer = 1.2f;
                    } else {
                        ac.phase = FlightPhase::GoAround; ac.cleared_to_land = false;
                        auto_goarounds.push_back({ac.radio_callsign, rw.designator_a});
                        if (!auto_mode) {
                            ac.go_arounds += 1; new_go_arounds += 1; rep_delta -= 2.0f;
                            events.push_back({LogKind::Warning, ac.radio_callsign, fmt("Going around runway %s (no landing clearance) \xE2\x80\x94 go-around #%u", rw.designator_a.c_str(), ac.go_arounds)});
                            if (ac.go_arounds >= 3) {
                                events.push_back({LogKind::Incident, ac.radio_callsign, "Minimum fuel \xE2\x80\x94 diverting to alternate. Airline complaint filed."});
                                rep_delta -= 8.0f; ac.phase = FlightPhase::Departed;
                            }
                        }
                    }
                }
                break;
            }
            case FlightPhase::LandingRollout: {
                ac.smoke_timer = std::max(ac.smoke_timer - dt, 0.0f);
                ac.speed_kts = std::max(ac.speed_kts - 34.0f * dt, 24.0f);
                float speed_mps = ac.speed_kts * kKt;
                ac.heading_deg = lerp_angle_deg(ac.heading_deg, rw.heading_deg, dt * 4.0f);
                float rad = deg2rad(ac.heading_deg);
                ac.pos.x += std::sin(rad) * speed_mps * dt; ac.pos.z -= std::cos(rad) * speed_mps * dt; ac.pos.y = 0.0f;
                ac.pitch_deg += (0.0f - ac.pitch_deg) * std::min(dt * 2.2f, 1.0f);
                if (ac.speed_kts <= 28.0f || dist2d(Vec2{ac.pos.x, ac.pos.z}, rw_b) < 280.0f) {
                    std::string start_node = net.nearest(Vec2{ac.pos.x, ac.pos.z}, false);
                    ac.taxi_route = net.find_path(start_node, ac.assigned_gate_id);
                    ac.taxi_step = 0; ac.phase = FlightPhase::TaxiToGate; ac.taxi_cleared = false; ac.wait_s = 0.0f; ac.nag_s = 0.0f; ac.landing_lights = false;
                    events.push_back({LogKind::Info, ac.radio_callsign, "Landed runway " + rw.designator_a + ", vacating \xE2\x80\x94 awaiting taxi instructions"});
                    completed.push_back({true, ac.radio_callsign, ac.emergency});
                    ac.emergency = EmergencyKind::None;
                }
                break;
            }
            case FlightPhase::TaxiToGate: case FlightPhase::TaxiToRunway: case FlightPhase::TaxiToDeIce: {
                if (!auto_mode && !ac.taxi_cleared) { ac.speed_kts = 0.0f; continue; }
                ac.speed_kts = 18.0f * crew_mult;
                ac.hold_msg.clear();
                if (!auto_mode && ac.taxi_step < ac.taxi_route.size()) {
                    const std::string& next = ac.taxi_route[ac.taxi_step];
                    int ni = net.find(next);
                    bool is_last = ac.taxi_step + 1 >= ac.taxi_route.size();
                    if (ac.taxi_step > 0) {
                        int pi = net.find(ac.taxi_route[ac.taxi_step - 1]);
                        int bi = ac.taxi_step > 1 ? net.find(ac.taxi_route[ac.taxi_step - 2]) : -1;
                        bool has_bp = ac.taxi_step > 1;
                        bool edge_pn = net.is_runway_edge_idx(pi, ni);
                        bool entering_rwy = edge_pn && (has_bp ? !net.is_runway_edge_idx(bi, pi) : true);
                        bool leaving_rwy = !edge_pn && (has_bp ? net.is_runway_edge_idx(bi, pi) : false);
                        if (leaving_rwy) ac.cross_cleared = false;
                        if (entering_rwy && !is_last && ac.player_route && diff.crossing_clearance() && !ac.cross_cleared) {
                            const std::string* l = net.label_ptr(pi, ni);
                            ac.speed_kts = 0.0f; ac.hold_msg = "holding short of runway " + (l ? *l : std::string("runway")) + ", request to cross"; continue;
                        }
                    }
                    if (!ac.hold_short_node.empty() && ac.hold_short_node == next) {
                        Vec2 hp = ni >= 0 ? net.node(ni).pos : Vec2{ac.pos.x, ac.pos.z};
                        if (dist2d(Vec2{ac.pos.x, ac.pos.z}, hp) < 34.0f) {
                            ac.speed_kts = 0.0f; ac.hold_msg = "holding short at " + ac.hold_short_node + ", request to continue"; continue;
                        }
                    }
                    float rad = deg2rad(ac.heading_deg);
                    float fx = std::sin(rad), fz = -std::cos(rad);
                    bool blocked = false;
                    if (ac.ignore_sep_s > 0.0f) ac.ignore_sep_s = std::max(ac.ignore_sep_s - dt, 0.0f);
                    else for (const GPos& g : ground_pos) {
                        if (g.id == ac.id) continue;
                        float dx = g.p.x - ac.pos.x, dz = g.p.z - ac.pos.z; float d = std::sqrt(dx * dx + dz * dz);
                        if (d < 42.0f && d > 0.1f && (dx * fx + dz * fz) / d > 0.62f) { blocked = true; break; }
                    }
                    if (blocked) {
                        ac.speed_kts = 0.0f; ground_blocked.push_back(ac.radio_callsign);
                        // Deviation from the Rust (head-on traffic there deadlocks until the player intervenes): after a long stand-off the
                        // ground crew sorts it out and the aircraft creeps on through for a while.
                        ac.blocked_s += dt;
                        if (ac.blocked_s > 40.0f + (float)(ac.id % 5) * 4.0f) {
                            ac.blocked_s = 0.0f; ac.ignore_sep_s = 25.0f;
                            events.push_back({LogKind::Info, ac.radio_callsign, "Taxi conflict cleared by ramp control \xE2\x80\x94 proceeding"});
                        }
                        continue;
                    }
                    ac.blocked_s = 0.0f;
                }
                if (ac.taxi_step < ac.taxi_route.size()) {
                    const std::string target_id = ac.taxi_route[ac.taxi_step];
                    int ti = net.find(target_id);
                    if (ti >= 0) {
                        const TaxiNet::Node& node = net.node(ti);
                        if (ac.taxi_step > 0) ac.current_taxiway = taxiway_label_between(net, ac.taxi_route[ac.taxi_step - 1], target_id);
                        Vec2 cur{ac.pos.x, ac.pos.z};
                        bool is_stand = ac.phase == FlightPhase::TaxiToGate && ac.taxi_step + 1 == ac.taxi_route.size() && is_stand_kind(node.kind);
                        Vec2 tgt = node.pos;
                        if (is_stand) { Vec2 fw = unit_fwd(node.heading_deg); float back = tdef.length_m * 0.34f; tgt = Vec2{node.pos.x - fw.x * back, node.pos.z - fw.z * back}; }
                        float d = dist2d(cur, tgt);
                        if (d < (is_stand ? 0.8f : 14.0f)) {
                            if (is_stand) { ac.heading_deg = node.heading_deg; ac.pos.x = tgt.x; ac.pos.z = tgt.z; }
                            ac.taxi_step += 1;
                        } else {
                            if (is_stand) ac.speed_kts = std::min(std::max(d * 0.55f, 2.5f), 18.0f * crew_mult);
                            float h = (is_stand && d < 30.0f) ? node.heading_deg : heading_to(cur, tgt);
                            ac.heading_deg = lerp_angle_deg(ac.heading_deg, h, dt * 3.8f);
                            float spd = ac.speed_kts * kKt;
                            if (is_stand && d < 30.0f) {
                                float step = std::min(spd * dt, d);
                                ac.pos.x += (tgt.x - cur.x) / d * step; ac.pos.z += (tgt.z - cur.z) / d * step;
                            } else {
                                float rad = deg2rad(ac.heading_deg);
                                ac.pos.x += std::sin(rad) * spd * dt; ac.pos.z -= std::cos(rad) * spd * dt;
                            }
                        }
                    } else ac.taxi_step += 1;
                } else if (!auto_mode && !ac.route_final && (ac.phase == FlightPhase::TaxiToGate || ac.phase == FlightPhase::TaxiToRunway)) {
                    ac.speed_kts = 0.0f; ac.taxi_cleared = false;
                    ac.hold_msg = "at the end of the assigned route, request further taxi instructions"; continue;
                } else {
                    ac.speed_kts = 0.0f;
                    switch (ac.phase) {
                        case FlightPhase::TaxiToGate: ac.phase = FlightPhase::AtGateTurnaround; ac.turnaround_timer_s = 70.0f; break;
                        case FlightPhase::TaxiToDeIce: ac.phase = FlightPhase::DeIcing; ac.turnaround_timer_s = 10.0f; break;
                        case FlightPhase::TaxiToRunway:
                            if (ac.cleared_for_takeoff || auto_mode) { ac.phase = FlightPhase::TakeoffRoll; ac.landing_lights = true; }
                            else if (ac.cleared_line_up) ac.phase = FlightPhase::LineUpAndWait;
                            else ac.phase = FlightPhase::HoldShort;
                            break;
                        default: break;
                    }
                }
                break;
            }
            case FlightPhase::AtGateTurnaround:
                ac.turnaround_timer_s = std::max(ac.turnaround_timer_s - dt * crew_mult, 0.0f);
                if (ac.turnaround_timer_s <= 0.0f && (ac.pushback_cleared || auto_mode)) {
                    events.push_back({LogKind::Info, ac.radio_callsign, "Pushback started"});
                    ac.wait_s = 0.0f; ac.phase = FlightPhase::Pushback; ac.turnaround_timer_s = 70.0f;
                }
                break;
            case FlightPhase::Pushback: {
                ac.turnaround_timer_s -= dt;
                const GroundVehicle* tug = nullptr;
                for (const auto& v : ground.vehicles) if (v.assigned_aircraft_id == ac.id && v.job == VehJob::Pushing) { tug = &v; break; }
                bool done = ground.pushback_done.count(ac.id) != 0 || ac.turnaround_timer_s <= 0.0f;
                if (tug) {
                    float rad = deg2rad(ac.heading_deg);
                    ac.pos.x -= std::sin(rad) * tug->speed_mps * dt; ac.pos.z += std::cos(rad) * tug->speed_mps * dt;
                }
                if (done && ac.player_route && !ac.taxi_route.empty()) {
                    ac.taxi_step = std::max<size_t>(ac.taxi_step, 1); ac.phase = FlightPhase::TaxiToRunway;
                } else if (done) {
                    std::string start_node = net.nearest(Vec2{ac.pos.x, ac.pos.z}, false);
                    if (ac.needs_deice && !ac.deiced && !net.deice_pads.empty()) {
                        ac.taxi_route = net.find_path(start_node, net.deice_pads.front());
                        ac.taxi_step = 0; ac.phase = FlightPhase::TaxiToDeIce; continue;
                    }
                    ac.taxi_route = net.find_path(start_node, rw.node_a);
                    ac.taxi_step = 0; ac.phase = FlightPhase::TaxiToRunway;
                }
                break;
            }
            case FlightPhase::DeIcing:
                ac.turnaround_timer_s -= dt;
                if (ac.turnaround_timer_s <= 0.0f) {
                    ac.deiced = true; ac.needs_deice = false;
                    std::string start_node = net.nearest(Vec2{ac.pos.x, ac.pos.z}, false);
                    ac.taxi_route = net.find_path(start_node, rw.node_a); ac.taxi_step = 0; ac.phase = FlightPhase::TaxiToRunway;
                }
                break;
            case FlightPhase::HoldShort:
                if (ac.cleared_for_takeoff || auto_mode) { ac.phase = FlightPhase::TakeoffRoll; ac.landing_lights = true; }
                else if (ac.cleared_line_up) ac.phase = FlightPhase::LineUpAndWait;
                break;
            case FlightPhase::LineUpAndWait:
                ac.heading_deg = lerp_angle_deg(ac.heading_deg, rw.heading_deg, dt * 3.0f);
                if (ac.cleared_for_takeoff || auto_mode) { ac.phase = FlightPhase::TakeoffRoll; ac.landing_lights = true; }
                break;
            case FlightPhase::TakeoffRoll: {
                ac.heading_deg = lerp_angle_deg(ac.heading_deg, rw.heading_deg, dt * 4.5f);
                ac.speed_kts += 24.0f * dt;
                float speed_mps = ac.speed_kts * kKt; float rad = deg2rad(ac.heading_deg);
                ac.pos.x += std::sin(rad) * speed_mps * dt; ac.pos.z -= std::cos(rad) * speed_mps * dt;
                if (ac.speed_kts >= 145.0f) {
                    ac.phase = FlightPhase::Climbout; ac.gear_down = false; ac.pitch_deg = 13.0f;
                    completed.push_back({false, ac.radio_callsign, ac.emergency});
                }
                break;
            }
            case FlightPhase::Climbout: {
                ac.speed_kts = std::min(ac.speed_kts + 16.0f * dt, 250.0f);
                float speed_mps = ac.speed_kts * kKt; float rad = deg2rad(ac.heading_deg);
                ac.pos.x += std::sin(rad) * speed_mps * dt; ac.pos.z -= std::cos(rad) * speed_mps * dt; ac.pos.y += 26.0f * dt;
                if (ac.pos.y > 1400.0f || dist2d(Vec2{ac.pos.x, ac.pos.z}, Vec2{0.0f, 0.0f}) > 8500.0f) ac.phase = FlightPhase::Departed;
                break;
            }
            case FlightPhase::GoAround: {
                ac.speed_kts = 185.0f; ac.pitch_deg = 11.0f;
                float speed_mps = ac.speed_kts * kKt; float rad = deg2rad(ac.heading_deg);
                ac.pos.x += std::sin(rad) * speed_mps * dt; ac.pos.z -= std::cos(rad) * speed_mps * dt; ac.pos.y += 22.0f * dt;
                if (ac.pos.y > 900.0f) {
                    if (!auto_mode && ac.go_arounds > 0 && ac.go_arounds < 3) {
                        float dx = rw_a.x - rw_b.x, dz = rw_a.z - rw_b.z; float l = std::max(std::sqrt(dx * dx + dz * dz), 1.0f);
                        ac.pos.x = rw_a.x + dx / l * 6500.0f; ac.pos.z = rw_a.z + dz / l * 6500.0f;
                        ac.pos.y = 6500.0f * std::tan(deg2rad(rw.steep_approach_deg));
                        ac.speed_kts = tdef.approach_speed_kts + 20.0f;
                        ac.heading_deg = heading_to(Vec2{ac.pos.x, ac.pos.z}, rw_a);
                        ac.phase = FlightPhase::InboundApproach; ac.cleared_to_land = false; ac.wait_s = 0.0f; ac.nag_s = 0.0f;
                        events.push_back({LogKind::Info, ac.radio_callsign, "Re-sequenced for another approach"});
                    } else ac.phase = FlightPhase::Departed;
                }
                break;
            }
            case FlightPhase::Departed: break;
        }
    }

    aircraft.erase(std::remove_if(aircraft.begin(), aircraft.end(), [](const Aircraft& a) { return a.phase == FlightPhase::Departed; }), aircraft.end());

    ground_conflict_cd = std::max(ground_conflict_cd - dt, 0.0f);
    if (!ground_blocked.empty() && ground_conflict_cd <= 0.0f) {
        ground_conflict_cd = 30.0f;
        log_event(LogKind::Warning, ground_blocked.front(), "Holding for traffic ahead on the taxiway \xE2\x80\x94 resolve the conflict (hold or re-route one of them)");
    }
    handle_hazard_hits(player_hits, dt);
    drone_cd = std::max(drone_cd - dt, 0.0f);
    if (!drone_hits.empty() && drone_cd <= 0.0f) {
        drone_cd = 4.5f;
        const std::string cs = drone_hits.front();
        say(RadioEvent::From::Aircraft, cs, "Tower, drone directly ahead \xE2\x80\x94 we are stopping immediately. Remove it from the movement area!", true);
        log_event(LogKind::Incident, cs, "Drone strike hazard \xE2\x80\x94 aircraft stopped / aborted. Reputation penalty.");
        stats.incidents += 1; adjust_rep(-1.5f);
    }

    if (!auto_mode) {
        bool conflict = false;
        for (const Aircraft& a : aircraft) {
            if (a.phase != FlightPhase::TakeoffRoll) continue;
            for (const Aircraft& b : aircraft)
                if (b.id != a.id && b.phase == FlightPhase::LandingRollout && b.assigned_runway == a.assigned_runway && dist2d(Vec2{a.pos.x, a.pos.z}, Vec2{b.pos.x, b.pos.z}) < 900.0f) { conflict = true; break; }
            if (conflict) break;
        }
        incursion_cd = std::max(incursion_cd - dt, 0.0f);
        if (conflict && incursion_cd <= 0.0f) {
            incursion_cd = 40.0f; stats.incidents += 1; rep_delta -= 10.0f;
            events.push_back({LogKind::Incident, "RWY", "RUNWAY INCURSION \xE2\x80\x94 departure and arrival on the same runway. Incident report filed."});
            incursion_call = true;
        }
        if (rep_delta != 0.0f) adjust_rep(rep_delta);
        stats.delays_s += delay_acc; stats.go_arounds += new_go_arounds;
        for (const Ev& e : events) log_event(e.kind, e.cs, e.text);
        for (const auto& c : calls) say(RadioEvent::From::Aircraft, c.first, c.second);
        if (incursion_call) {
            say(RadioEvent::From::Tower, "TOWER", "Runway incursion! Both aircraft reject / go around!", true);
            notice(NoticeCategory::Emergency, "TOWER", "INCIDENT", "Runway incursion! Both aircraft reject / go around!", 5.5f);
        }
    }

    if (mode != SimMode::Landing) {
        for (const auto& g : auto_goarounds) say(RadioEvent::From::Aircraft, g.first, phr::pilot_go_around(g.first, g.second), true);
        for (const Done& d : completed) {
            record_movement(d.landing, d.cs);
            log_event(LogKind::Score, d.cs, d.landing ? "Arrival complete (+movement)" : "Departure airborne \xE2\x80\x94 handed to departure control (+movement)");
            if (d.emg != EmergencyKind::None) {
                totals.emergencies_handled += 1; has_disaster = false;
                notice(NoticeCategory::Emergency, d.cs, "SAFE", d.cs + " safely handled emergency!", 5.0f);
            } else {
                exchange(d.cs, phr::handoff(d.cs, d.landing ? "ground" : "departure"));
            }
        }
    }
}

} // namespace dfl
