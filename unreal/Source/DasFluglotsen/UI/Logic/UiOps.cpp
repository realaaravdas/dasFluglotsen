#include "UI/Logic/UiOps.h"
#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstdio>

namespace dfl_ui {
using dfl::FlightPhase;

const char* phase_name(FlightPhase p) {
    switch (p) {
        case FlightPhase::InboundApproach: return "Inbound";
        case FlightPhase::FinalApproach: return "Final";
        case FlightPhase::LandingRollout: return "Rollout";
        case FlightPhase::TaxiToGate: return "Taxi to gate";
        case FlightPhase::AtGateTurnaround: return "At gate";
        case FlightPhase::Pushback: return "Pushback";
        case FlightPhase::TaxiToDeIce: return "Taxi to de-ice";
        case FlightPhase::DeIcing: return "De-icing";
        case FlightPhase::TaxiToRunway: return "Taxi to runway";
        case FlightPhase::HoldShort: return "Holding short";
        case FlightPhase::LineUpAndWait: return "Line up and wait";
        case FlightPhase::TakeoffRoll: return "Takeoff roll";
        case FlightPhase::Climbout: return "Climbout";
        case FlightPhase::GoAround: return "Go-around";
        case FlightPhase::Departed: return "Departed";
    }
    return "";
}

Lane lane_of(FlightPhase p) {
    switch (p) {
        case FlightPhase::InboundApproach: case FlightPhase::FinalApproach: case FlightPhase::LandingRollout: case FlightPhase::GoAround:
            return Lane::Arrival;
        case FlightPhase::TaxiToGate: case FlightPhase::AtGateTurnaround: case FlightPhase::Pushback: case FlightPhase::TaxiToDeIce:
        case FlightPhase::DeIcing: case FlightPhase::TaxiToRunway:
            return Lane::Ground;
        default: return Lane::Departure;
    }
}

bool is_airborne(FlightPhase p) {
    return p == FlightPhase::InboundApproach || p == FlightPhase::FinalApproach || p == FlightPhase::GoAround ||
           p == FlightPhase::Climbout || p == FlightPhase::Departed;
}

bool needs_taxi(const dfl::Aircraft& a) {
    switch (a.phase) {
        case FlightPhase::TaxiToGate: case FlightPhase::TaxiToRunway: case FlightPhase::TaxiToDeIce: return !a.taxi_cleared;
        case FlightPhase::AtGateTurnaround: return a.turnaround_timer_s <= 0.0f && !a.pushback_cleared;
        default: return false;
    }
}

bool can_route(const dfl::Aircraft& a) {
    return a.phase == FlightPhase::TaxiToGate || a.phase == FlightPhase::TaxiToRunway || a.phase == FlightPhase::AtGateTurnaround ||
           a.phase == FlightPhase::Pushback;
}

static bool contains(const std::string& s, const char* sub) { return s.find(sub) != std::string::npos; }
static Status mk(const char* sh, const std::string& lg, Sev sev, bool waiting) { Status s; s.short_text = sh; s.long_text = lg; s.sev = sev; s.waiting = waiting; return s; }

Status status_of(const dfl::Aircraft& a) {
    switch (a.phase) {
        case FlightPhase::TaxiToGate: case FlightPhase::TaxiToRunway: case FlightPhase::TaxiToDeIce: {
            const std::string& hm = a.hold_msg;
            if (contains(hm, "cross")) return mk("HOLD XING", hm, Sev::Alert, true);
            if (contains(hm, "further taxi")) return mk("ROUTE ENDS", hm, Sev::Alert, true);
            if (contains(hm, "continue")) return mk("HOLD SHORT", hm, Sev::Wait, true);
            if (!a.taxi_cleared) {
                if (a.phase == FlightPhase::TaxiToGate) return mk("WAIT TAXI", "stopped clear of the runway, request taxi to the gate", Sev::Alert, true);
                return mk("WAIT TAXI", "request taxi", Sev::Alert, true);
            }
            if (!hm.empty()) return mk("HOLD", hm, Sev::Wait, true);
            Status s; s.short_text = a.current_taxiway.empty() ? "TAXI" : "TAXI " + a.current_taxiway; s.sev = Sev::Ok; return s;
        }
        case FlightPhase::AtGateTurnaround: {
            if (a.turnaround_timer_s <= 0.0f && !a.pushback_cleared) return mk("READY PUSH", "ready for pushback and start, request taxi clearance", Sev::Alert, true);
            if (a.pushback_cleared) return mk("PUSH", "", Sev::Ok, false);
            unsigned s = (unsigned)std::max(0.0f, a.turnaround_timer_s);
            char buf[32]; std::snprintf(buf, sizeof buf, "TURN %u:%02u", s / 60, s % 60);
            return mk(buf, "", Sev::Info, false);
        }
        case FlightPhase::HoldShort: case FlightPhase::LineUpAndWait:
            if (!a.cleared_for_takeoff) return mk("HOLD DEP", "holding for departure, request takeoff clearance", Sev::Alert, true);
            break;
        case FlightPhase::FinalApproach:
            if (!a.cleared_to_land) return mk("REQ LAND", "on final, requesting landing clearance", Sev::Alert, true);
            break;
        case FlightPhase::InboundApproach:
            if (!a.cleared_to_land) return mk("INBOUND", "", Sev::Info, false);
            break;
        default: break;
    }
    std::string up = phase_name(a.phase);
    for (char& c : up) c = (char)std::toupper((unsigned char)c);
    return mk(up.c_str(), "", Sev::Ok, false);
}

int sev_rank(Sev s) { return (int)s; }

std::string assigned_designator(const dfl::AirportDef& ap, const dfl::Aircraft& a) {
    if (ap.runways.empty()) return "";
    const dfl::RunwayDef& r = ap.runways[(size_t)a.assigned_runway % ap.runways.size()];
    return a.runway_dir_b ? r.designator_b : r.designator_a;
}

static Action act(const std::string& label, BtnKind k, const dfl::Command& cmd, const char* tip) {
    Action x; x.label = label; x.kind = k; x.cmd = cmd; x.tip = tip; return x;
}
static Action route_action(uint32_t id, BtnKind k) {
    Action x; x.label = "Route taxi"; x.kind = k; x.is_route = true; x.cmd.aircraft_id = id;
    x.tip = "Open the route builder on the radar and pick the taxiways"; return x;
}
static dfl::Command cmd_of(dfl::CmdKind k, uint32_t id, int rwy = -1) {
    dfl::Command c; c.kind = k; c.aircraft_id = id; c.runway_idx = rwy; return c;
}

std::vector<Action> actions_for(const dfl::AirportDef& ap, const dfl::Difficulty& diff, const dfl::Aircraft& a) {
    std::vector<Action> v;
    const std::string rw = assigned_designator(ap, a);
    const uint32_t id = a.id;
    const std::string& hm = a.hold_msg;
    switch (a.phase) {
        case FlightPhase::InboundApproach: case FlightPhase::FinalApproach:
            if (!a.cleared_to_land) v.push_back(act("Clear to land " + rw, BtnKind::Go, cmd_of(dfl::CmdKind::ClearLand, id), "Cleared to land on the assigned runway"));
            v.push_back(act("Go around", BtnKind::Danger, cmd_of(dfl::CmdKind::GoAround, id), "Send the aircraft around"));
            break;
        case FlightPhase::TaxiToGate: case FlightPhase::TaxiToRunway: case FlightPhase::TaxiToDeIce:
            if (contains(hm, "cross")) v.push_back(act("Cross runway", BtnKind::Go, cmd_of(dfl::CmdKind::CrossRunway, id), "Clear the aircraft to cross the runway ahead (check it is clear first)"));
            if (contains(hm, "continue")) v.push_back(act("Continue taxi", BtnKind::Go, cmd_of(dfl::CmdKind::ContinueTaxi, id), "Release the aircraft from its hold-short point"));
            if (needs_taxi(a) || contains(hm, "further taxi") || a.phase != FlightPhase::TaxiToDeIce)
                v.push_back(route_action(id, needs_taxi(a) ? BtnKind::Primary : BtnKind::Info));
            if (diff.auto_taxi() && (needs_taxi(a) || contains(hm, "further taxi"))) {
                if (a.phase == FlightPhase::TaxiToGate)
                    v.push_back(act("Auto taxi to gate", BtnKind::Ghost, cmd_of(dfl::CmdKind::TaxiToGate, id), "One-click shortest route to the gate"));
                else
                    v.push_back(act("Auto taxi to runway", BtnKind::Ghost, cmd_of(dfl::CmdKind::TaxiToRunway, id, a.assigned_runway), "One-click shortest route to the runway"));
            }
            break;
        case FlightPhase::AtGateTurnaround:
            if (needs_taxi(a)) {
                v.push_back(route_action(id, BtnKind::Primary));
                if (diff.auto_taxi())
                    v.push_back(act("Auto taxi to runway", BtnKind::Ghost, cmd_of(dfl::CmdKind::TaxiToRunway, id, a.assigned_runway), "One-click shortest route to the runway"));
            }
            break;
        case FlightPhase::HoldShort:
            if (!a.cleared_line_up && !a.cleared_for_takeoff)
                v.push_back(act("Line up and wait", BtnKind::Ghost, cmd_of(dfl::CmdKind::LineUpAndWait, id), "Enter the runway and hold position"));
            if (!a.cleared_for_takeoff)
                v.push_back(act("Cleared for takeoff " + rw, BtnKind::Go, cmd_of(dfl::CmdKind::ClearTakeoff, id), "Cleared for takeoff (runway must be clear)"));
            break;
        case FlightPhase::LineUpAndWait:
            if (!a.cleared_for_takeoff)
                v.push_back(act("Cleared for takeoff " + rw, BtnKind::Go, cmd_of(dfl::CmdKind::ClearTakeoff, id), "Cleared for takeoff (runway must be clear)"));
            break;
        default: break;
    }
    if (a.needs_deice && !a.deiced &&
        (a.phase == FlightPhase::AtGateTurnaround || a.phase == FlightPhase::TaxiToRunway || a.phase == FlightPhase::HoldShort))
        v.push_back(act("De-ice", BtnKind::Info, cmd_of(dfl::CmdKind::SendToDeIce, id), "Send to the de-icing pad"));
    if (a.emergency != dfl::EmergencyKind::None)
        v.push_back(act("Emergency priority", BtnKind::Danger, cmd_of(dfl::CmdKind::GrantEmergencyPriority, id), "Grant priority and clear the runway"));
    return v;
}

// ------------------------------------------------------------------ phraseology
const char* phonetic_char(char c) {
    switch (std::toupper((unsigned char)c)) {
        case 'A': return "Alpha"; case 'B': return "Bravo"; case 'C': return "Charlie"; case 'D': return "Delta"; case 'E': return "Echo";
        case 'F': return "Foxtrot"; case 'G': return "Golf"; case 'H': return "Hotel"; case 'I': return "India"; case 'J': return "Juliet";
        case 'K': return "Kilo"; case 'L': return "Lima"; case 'M': return "Mike"; case 'N': return "November"; case 'O': return "Oscar";
        case 'P': return "Papa"; case 'Q': return "Quebec"; case 'R': return "Romeo"; case 'S': return "Sierra"; case 'T': return "Tango";
        case 'U': return "Uniform"; case 'V': return "Victor"; case 'W': return "Whiskey"; case 'X': return "X-ray"; case 'Y': return "Yankee";
        case 'Z': return "Zulu"; case '0': return "Zero"; case '1': return "One"; case '2': return "Two"; case '3': return "Three";
        case '4': return "Four"; case '5': return "Five"; case '6': return "Six"; case '7': return "Seven"; case '8': return "Eight";
        case '9': return "Niner";
        default: return nullptr;
    }
}

std::string phonetic(const std::string& label) {
    if (label.size() > 3 || label.empty()) return label;
    for (char c : label) if (!std::isalnum((unsigned char)c)) return label;
    std::string out;
    for (char c : label) { const char* p = phonetic_char(c); if (!p) continue; if (!out.empty()) out += ' '; out += p; }
    return out;
}

static float dist2d(const dfl::Vec2& a, const dfl::Vec2& b) { return std::sqrt((a.x - b.x) * (a.x - b.x) + (a.z - b.z) * (a.z - b.z)); }

float route_length_m(const TaxiGraph& g, const std::vector<std::string>& nodes) {
    float total = 0;
    for (size_t i = 1; i < nodes.size(); ++i) {
        dfl::Vec2 p, q;
        if (g.node_pos(nodes[i - 1], p) && g.node_pos(nodes[i], q)) total += dist2d(p, q);
    }
    return total;
}

std::vector<std::string> runway_labels_of(const dfl::AirportDef& ap) {
    std::vector<std::string> v;
    for (const dfl::RunwayDef& r : ap.runways) {
        for (const std::string* s : {&r.designator_a, &r.designator_b, &r.name})
            if (!s->empty() && std::find(v.begin(), v.end(), *s) == v.end()) v.push_back(*s);
    }
    return v;
}

namespace {
struct Seg { std::string label; bool rwy = false; float len = 0; size_t end_idx = 0; };
}

std::string route_readout(const TaxiGraph& g, const std::vector<std::string>& nodes, const std::string& hold_node,
                          const std::vector<std::string>& runway_labels, const std::string& dest_prefix, const std::string& dest_suffix) {
    if (nodes.size() < 2) return "Select the first taxiway segment on the radar";
    auto is_rwy = [&](const std::string& l) { return std::find(runway_labels.begin(), runway_labels.end(), l) != runway_labels.end(); };
    std::vector<Seg> segs;
    for (size_t i = 0; i + 1 < nodes.size(); ++i) {
        std::string label = g.edge_label(nodes[i], nodes[i + 1]);
        dfl::Vec2 p, q; float len = 0;
        if (g.node_pos(nodes[i], p) && g.node_pos(nodes[i + 1], q)) len = dist2d(p, q);
        if (!segs.empty() && segs.back().label == label) { segs.back().len += len; segs.back().end_idx = i + 1; }
        else { Seg s; s.label = label; s.rwy = is_rwy(label); s.len = len; s.end_idx = i + 1; segs.push_back(s); }
    }
    long hold_idx = -1;
    if (!hold_node.empty()) {
        auto it = std::find(nodes.begin(), nodes.end(), hold_node);
        if (it != nodes.end()) hold_idx = (long)(it - nodes.begin());
    }
    auto speak = [&](const Seg& s) -> std::string {
        if (s.rwy) return (s.len > 260.0f ? "backtrack runway " : "cross runway ") + s.label;
        return phonetic(s.label);
    };
    std::vector<std::string> before, after;
    for (const Seg& s : segs) {
        std::string t = speak(s);
        if (hold_idx >= 0 && (long)s.end_idx > hold_idx) {
            bool dup = after.empty() && !before.empty() && before.back() == t;
            if (!dup && (after.empty() || after.back() != t)) after.push_back(t);
        } else if (before.empty() || before.back() != t) before.push_back(t);
    }
    auto join = [](const std::vector<std::string>& v) { std::string o; for (size_t i = 0; i < v.size(); ++i) { if (i) o += ", "; o += v[i]; } return o; };
    std::string out = dest_prefix + "Taxi via " + join(before);
    if (hold_idx >= 0) {
        std::string what = "at the marked point";
        for (const Seg& s : segs) {
            if ((long)s.end_idx > hold_idx) {
                if (is_rwy(s.label)) what = "runway " + s.label;
                else if (before.empty() || phonetic(s.label) != before.back()) what = "of " + phonetic(s.label);
                break;
            }
        }
        out += ", hold short " + what;
        if (!after.empty()) out += " (then " + join(after) + ")";
    }
    out += dest_suffix;
    return out;
}

} // namespace dfl_ui
