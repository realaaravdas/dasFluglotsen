// Controller commands. Port of Simulation::issue_command / issue_command_inner (src/sim/mod.rs:753-1050).
#include "Dfl/sim_impl.h"
#include <algorithm>
#include <cmath>

namespace dfl {

namespace {
CommandResult ok(const std::string& m) { CommandResult r; r.ok = true; r.message = m; return r; }
CommandResult err(const std::string& m) { CommandResult r; r.ok = false; r.message = m; return r; }
bool departure_side(FlightPhase p) {
    return p == FlightPhase::AtGateTurnaround || p == FlightPhase::Pushback || p == FlightPhase::TaxiToRunway || p == FlightPhase::TaxiToDeIce || p == FlightPhase::HoldShort;
}
}

CommandResult Simulation::Impl::issue(const Command& cmd) {
    CommandResult r = issue_inner(cmd);
    Aircraft* ac = find_ac(cmd.aircraft_id);
    const std::string cs = ac ? ac->radio_callsign : std::string();
    if (r.ok) { stats.clearances += 1; log_event(LogKind::Instruction, cs, "TWR: " + r.message); }
    else log_event(LogKind::Warning, "", "Command rejected: " + r.message);
    return r;
}

CommandResult Simulation::Impl::issue_inner(const Command& cmd) {
    if (!loaded || ap.runways.empty()) return err("No airport loaded");
    const int nrw = (int)ap.runways.size();
    auto rwname = [&](const Aircraft& a) -> const std::string& { return ap.runways[(size_t)a.assigned_runway % (size_t)nrw].designator_a; };

    if ((cmd.kind == CmdKind::TaxiToRunway || cmd.kind == CmdKind::TaxiToGate) && mode != SimMode::Landing && !diff.auto_taxi())
        return err("At this difficulty you must route the aircraft yourself: pick the taxiways on the radar (Taxi Route).");

    if (cmd.kind == CmdKind::ShooRunwayPark) {
        for (GroundPerson& p : ground.people)
            if (p.role == PersonRole::ParkJogger || p.role == PersonRole::KiteFlyer) p.target = Vec2{p.pos.x, p.pos.z >= 0.0f ? 420.0f : -420.0f};
        notice(NoticeCategory::Environment, "Tower PA", "EDDI", "\"Achtung! Clear Runway 27R \xE2\x80\x94 vintage flight inbound!\" Joggers & kites scattering!", 5.5f);
        return ok("Park visitors cleared from runway");
    }
    if (cmd.kind == CmdKind::TaxiRoute) {
        std::string why = net.validate_route(cmd.nodes);
        if (!why.empty()) return err(why);
    }
    Aircraft* acp = find_ac(cmd.aircraft_id);
    if (cmd.kind == CmdKind::SendToDeIce && !acp) return err("Aircraft not found");
    if (!acp) return err("Aircraft not found");
    Aircraft& ac = *acp;
    const std::string cs = ac.radio_callsign;

    switch (cmd.kind) {
        case CmdKind::ClearLand:
            if (cmd.runway_idx >= 0) ac.assigned_runway = cmd.runway_idx % nrw;
            ac.cleared_to_land = true;
            exchange(cs, phr::clear_land(cs, rwname(ac), wx()));
            return ok(cs + " cleared to land " + rwname(ac));
        case CmdKind::ClearTakeoff:
            ac.cleared_for_takeoff = true; ac.hold_short = false;
            exchange(cs, phr::clear_takeoff(cs, rwname(ac), wx()));
            return ok(cs + " cleared for takeoff");
        case CmdKind::LineUpAndWait:
            ac.cleared_line_up = true; ac.hold_short = false;
            exchange(cs, phr::line_up(cs, rwname(ac)));
            return ok(cs + " lining up");
        case CmdKind::HoldShort:
            ac.hold_short = true; ac.cleared_for_takeoff = false; ac.cleared_line_up = false;
            exchange(cs, phr::hold_short_rwy(cs, rwname(ac)));
            return ok(cs + " holding short");
        case CmdKind::TaxiRoute: {
            bool arrival = ac.phase == FlightPhase::TaxiToGate || ac.phase == FlightPhase::LandingRollout;
            if (!arrival && !departure_side(ac.phase)) return err("That aircraft cannot taxi right now");
            Vec2 cur{ac.pos.x, ac.pos.z};
            std::string here = net.nearest(cur, false);
            const std::string& start = cmd.nodes[0];
            int si = net.find(start);
            bool near_start = si >= 0 && dist2d(net.node(si).pos, cur) < 90.0f;
            if (start != here && !near_start) return err("Route must start at the aircraft's position (" + here + ")");
            std::string dest = arrival ? ac.assigned_gate_id : ap.runways[(size_t)ac.assigned_runway % (size_t)nrw].node_a;
            const std::string& last = cmd.nodes.back();
            ac.player_route = true;
            ac.route_final = last == dest || (arrival && last == ac.assigned_gate_id);
            ac.taxi_route = cmd.nodes; ac.taxi_step = 1; ac.cross_cleared = false; ac.taxi_cleared = true; ac.pushback_cleared = true;
            ac.wait_s = 0.0f; ac.hold_msg.clear();
            ac.hold_short_node = diff.hold_short_required() ? cmd.hold_short : std::string();
            if (arrival) ac.phase = FlightPhase::TaxiToGate;
            else if (ac.phase != FlightPhase::AtGateTurnaround && ac.phase != FlightPhase::Pushback) ac.phase = FlightPhase::TaxiToRunway;
            std::vector<std::string> along = net.taxiways_along(cmd.nodes);
            std::string via; for (size_t i = 0; i < along.size(); ++i) { if (i) via += ", "; via += along[i]; }
            std::string text = cs + " taxi via " + (via.empty() ? std::string("the ramp") : via);
            if (!ac.hold_short_node.empty()) text += ", hold short at " + ac.hold_short_node;
            if (ac.route_final) text += arrival ? " to the gate" : " to the runway";
            std::vector<std::string> via_l; for (const auto& l : along) if (!net.is_runway_label(l)) via_l.push_back(l);
            std::string dest_rwy = (!arrival && ac.route_final) ? ap.runways[(size_t)ac.assigned_runway % (size_t)nrw].designator_a : std::string();
            std::string to_gate = (arrival && ac.route_final) ? TaxiNet::gate_name(ac.assigned_gate_id) : std::string();
            exchange(cs, phr::taxi(cs, dest_rwy, to_gate, via_l, ac.hold_short_node));
            return ok(text);
        }
        case CmdKind::CrossRunway: {
            ac.cross_cleared = true; ac.wait_s = 0.0f; ac.hold_msg.clear();
            std::string rwy;
            for (size_t i = (ac.taxi_step > 0 ? ac.taxi_step - 1 : 0); i + 1 < ac.taxi_route.size(); ++i) {
                int a = net.find(ac.taxi_route[i]), b = net.find(ac.taxi_route[i + 1]);
                if (net.is_runway_edge_idx(a, b)) { const std::string* l = net.label_ptr(a, b); if (l) rwy = *l; break; }
            }
            exchange(cs, phr::cross_runway(cs, rwy));
            return ok(cs + " cleared to cross the runway");
        }
        case CmdKind::ContinueTaxi:
            ac.hold_short_node.clear(); ac.wait_s = 0.0f; ac.hold_msg.clear();
            exchange(cs, phr::continue_taxi(cs));
            return ok(cs + " continuing taxi");
        case CmdKind::TaxiToRunway: {
            if (!departure_side(ac.phase)) return err("That aircraft cannot taxi right now");
            if (cmd.runway_idx >= 0) ac.assigned_runway = cmd.runway_idx % nrw;
            const std::string& target = ap.runways[(size_t)ac.assigned_runway].node_a;
            std::string start_node = net.nearest(Vec2{ac.pos.x, ac.pos.z}, false);
            ac.taxi_route = net.find_path(start_node, target); ac.taxi_step = 0; ac.route_final = true; ac.player_route = false;
            ac.hold_short_node.clear(); ac.taxi_cleared = true; ac.pushback_cleared = true; ac.wait_s = 0.0f;
            if (ac.phase != FlightPhase::AtGateTurnaround && ac.phase != FlightPhase::Pushback) ac.phase = FlightPhase::TaxiToRunway;
            std::vector<std::string> via_l; for (const auto& l : net.taxiways_along(ac.taxi_route)) if (!net.is_runway_label(l)) via_l.push_back(l);
            exchange(cs, phr::taxi(cs, rwname(ac), "", via_l, ""));
            return ok(cs + " taxiing to " + rwname(ac));
        }
        case CmdKind::TaxiToGate: {
            if (ac.phase != FlightPhase::TaxiToGate && ac.phase != FlightPhase::LandingRollout) return err("That aircraft cannot taxi right now");
            std::string start_node = net.nearest(Vec2{ac.pos.x, ac.pos.z}, false);
            const std::string gate_id = ac.assigned_gate_id;
            ac.taxi_route = net.find_path(start_node, gate_id); ac.taxi_step = 0; ac.route_final = true; ac.player_route = false;
            ac.hold_short_node.clear(); ac.taxi_cleared = true; ac.wait_s = 0.0f; ac.phase = FlightPhase::TaxiToGate;
            std::vector<std::string> via_l; for (const auto& l : net.taxiways_along(ac.taxi_route)) if (!net.is_runway_label(l)) via_l.push_back(l);
            exchange(cs, phr::taxi(cs, "", TaxiNet::gate_name(gate_id), via_l, ""));
            return ok(cs + " taxiing to gate " + gate_id);
        }
        case CmdKind::GoAround:
            if (ac.phase != FlightPhase::InboundApproach && ac.phase != FlightPhase::FinalApproach) return err("That aircraft is not on approach");
            ac.phase = FlightPhase::GoAround; ac.cleared_to_land = false;
            exchange(cs, phr::go_around(cs, rwname(ac)));
            return ok(cs + " executing go-around");
        case CmdKind::SendToDeIce: {
            if (!departure_side(ac.phase)) return err("That aircraft cannot taxi right now");
            if (!net.deice_pads.empty()) {
                const std::string& did = net.deice_pads.front();
                std::string start_node = net.nearest(Vec2{ac.pos.x, ac.pos.z}, false);
                ac.taxi_route = net.find_path(start_node, did); ac.taxi_step = 0; ac.phase = FlightPhase::TaxiToDeIce;
                exchange(cs, phr::deice(cs, TaxiNet::gate_name(did)));
            } else {
                ac.phase = FlightPhase::DeIcing; ac.turnaround_timer_s = 8.0f;
                notice(NoticeCategory::Radio, cs, "DE-ICE", "Mobile de-ice trucks inbound to " + cs + ", " + cs + ".", 5.0f);
            }
            return ok(cs + " routed for de-icing");
        }
        case CmdKind::GrantEmergencyPriority:
            ac.cleared_to_land = true; ac.cleared_for_takeoff = true; alarm_flash = 6.0f;
            exchange(cs, phr::emergency_priority(cs, rwname(ac)));
            notice(NoticeCategory::Emergency, cs, "PRIORITY", "Emergency priority granted for " + cs + " \xE2\x80\x94 ARFF fire & medical crews rolling!", 5.0f);
            return ok("Priority granted to " + cs);
        case CmdKind::ShooRunwayPark: break;
    }
    return err("Unknown command");
}

} // namespace dfl
