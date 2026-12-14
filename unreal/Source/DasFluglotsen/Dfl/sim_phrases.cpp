#include "Dfl/sim_phrases.h"
#include <cstdio>

namespace dfl {
namespace phr {

namespace {
std::string join(const std::vector<std::string>& v, const char* sep) { std::string o; for (size_t i = 0; i < v.size(); ++i) { if (i) o += sep; o += v[i]; } return o; }
std::string cap_first(std::string s) { if (!s.empty() && s[0] >= 'a' && s[0] <= 'z') s[0] = (char)(s[0] - 32); return s; }
}

std::string wind(const Wx& w) {
    char b[48]; std::snprintf(b, sizeof b, "wind %03d at %d", (int)w.wind_dir_deg, (int)w.wind_kts); return b;
}

std::string inbound_checkin(const std::string& cs, const std::string& rwy, const Wx& w, uint16_t squawk) {
    char b[320];
    std::snprintf(b, sizeof b, "Tower, %s, inbound for runway %s, information %c, altimeter %.2f, squawk %04u.", cs.c_str(), rwy.c_str(), w.atis, w.altimeter_inhg, (unsigned)squawk);
    return b;
}
std::string ramp_ready(const std::string& cs, const std::string& gate, char atis, bool needs_deice) {
    char b[320];
    std::snprintf(b, sizeof b, "Tower, %s at gate %s, information %c, ready for pushback%s, request taxi.", cs.c_str(), gate.c_str(), atis, needs_deice ? " and de-icing" : "");
    return b;
}
std::string nag(const std::string& cs, const std::string& tone, const std::string& msg) { return "Tower, " + cs + " " + tone + msg; }
std::string pilot_go_around(const std::string& cs, const std::string& rwy) { return cs + ", going around runway " + rwy + "."; }

std::string emergency_callout(DisasterKind kind, const std::string& cs, const std::string& rwy) {
    switch (kind) {
        case DisasterKind::EngineFire: return "MAYDAY MAYDAY MAYDAY, " + cs + ", engine fire, request immediate landing runway " + rwy + ", fire services required.";
        case DisasterKind::GearMalfunction: return "MAYDAY, " + cs + ", landing gear unsafe, request priority landing runway " + rwy + ".";
        case DisasterKind::MedicalEmergency: return "PAN PAN PAN PAN PAN PAN, " + cs + ", medical emergency on board, request priority handling and ambulance on runway " + rwy + ".";
        case DisasterKind::RadioBlackout: return cs + " (no radio contact - squawking 7600). Use the light gun.";
        default: return cs + ", emergency.";
    }
}

Exchange clear_land(const std::string& cs, const std::string& rwy, const Wx& w) {
    return {cs + ", " + wind(w) + ", runway " + rwy + ", cleared to land.", "Cleared to land runway " + rwy + ", " + cs + "."};
}
Exchange clear_takeoff(const std::string& cs, const std::string& rwy, const Wx& w) {
    return {cs + ", " + wind(w) + ", runway " + rwy + ", cleared for takeoff.", "Cleared for takeoff runway " + rwy + ", " + cs + "."};
}
Exchange line_up(const std::string& cs, const std::string& rwy) {
    return {cs + ", runway " + rwy + ", line up and wait.", "Line up and wait runway " + rwy + ", " + cs + "."};
}
Exchange hold_short_rwy(const std::string& cs, const std::string& rwy) {
    return {cs + ", hold short of runway " + rwy + ".", "Holding short runway " + rwy + ", " + cs + "."};
}
Exchange taxi(const std::string& cs, const std::string& dest_rwy, const std::string& to_gate, const std::vector<std::string>& via, const std::string& hold_short_node) {
    std::string route = via.empty() ? std::string("via the ramp") : "via " + join(via, ", ");
    std::string dest = !dest_rwy.empty() ? "runway " + dest_rwy : (!to_gate.empty() ? "gate " + to_gate : std::string("the destination"));
    std::string hold = hold_short_node.empty() ? std::string() : ", hold short at " + hold_short_node;
    std::string body = "taxi to " + dest + " " + route + hold;
    return {cs + ", " + body + ".", cap_first(body) + ", " + cs + "."};
}
Exchange cross_runway(const std::string& cs, const std::string& rwy) {
    std::string r = rwy.empty() ? std::string("the runway") : "runway " + rwy;
    return {cs + ", cross " + r + ".", "Crossing " + r + ", " + cs + "."};
}
Exchange continue_taxi(const std::string& cs) { return {cs + ", continue taxi.", "Continuing taxi, " + cs + "."}; }
Exchange go_around(const std::string& cs, const std::string& rwy) {
    return {cs + ", go around.", "Going around runway " + rwy + ", " + cs + "."};
}
Exchange deice(const std::string& cs, const std::string& pad) {
    return {cs + ", taxi to de-ice pad " + pad + ".", "Taxi to de-ice pad " + pad + ", " + cs + "."};
}
Exchange emergency_priority(const std::string& cs, const std::string& rwy) {
    return {cs + ", you have priority, runway " + rwy + " is yours, fire and rescue are rolling.", "Priority runway " + rwy + ", " + cs + ", thank you."};
}
Exchange handoff(const std::string& cs, const std::string& facility) {
    std::string f = facility == "departure" ? "departure" : "ground";
    return {cs + ", contact " + f + ", good day.", "Contact " + f + ", " + cs + ", good day."};
}

} // namespace phr
} // namespace dfl
