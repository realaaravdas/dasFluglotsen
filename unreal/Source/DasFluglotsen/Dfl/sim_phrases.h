// Radio phraseology for every call the simulation makes. Deliberately small and self-contained so the richer
// ChatEngine (state/comms package) can replace it: either swap the bodies in sim_phrases.cpp or consume the structured
// RadioEvents the sim emits. Plain C++17.
#pragma once
#include "Dfl/sim_api.h"
#include <string>
#include <vector>

namespace dfl {
namespace phr {

struct Wx { float wind_dir_deg = 280, wind_kts = 11, altimeter_inhg = 29.98f; char atis = 'A'; WeatherType weather = WeatherType::Clear; };

struct Exchange { std::string tower, readback; };   // controller transmission + pilot readback

std::string wind(const Wx& w);                                                                  // "wind 280 at 11"
std::string inbound_checkin(const std::string& cs, const std::string& rwy, const Wx& w, uint16_t squawk);
std::string ramp_ready(const std::string& cs, const std::string& gate_name, char atis, bool needs_deice);
std::string nag(const std::string& cs, const std::string& tone, const std::string& msg);      // "Tower, <cs> <tone><msg>"
std::string pilot_go_around(const std::string& cs, const std::string& rwy);
std::string emergency_callout(DisasterKind kind, const std::string& cs, const std::string& rwy);

Exchange clear_land(const std::string& cs, const std::string& rwy, const Wx& w);
Exchange clear_takeoff(const std::string& cs, const std::string& rwy, const Wx& w);
Exchange line_up(const std::string& cs, const std::string& rwy);
Exchange hold_short_rwy(const std::string& cs, const std::string& rwy);
/** dest_rwy/to_gate may be empty; via = taxiway letters (non-runway). hold_short = node name or empty. */
Exchange taxi(const std::string& cs, const std::string& dest_rwy, const std::string& to_gate, const std::vector<std::string>& via, const std::string& hold_short_node);
Exchange cross_runway(const std::string& cs, const std::string& rwy);
Exchange continue_taxi(const std::string& cs);
Exchange go_around(const std::string& cs, const std::string& rwy);
Exchange deice(const std::string& cs, const std::string& pad);
Exchange emergency_priority(const std::string& cs, const std::string& rwy);
Exchange handoff(const std::string& cs, const std::string& facility);   // "ground" | "departure"

} // namespace phr
} // namespace dfl
