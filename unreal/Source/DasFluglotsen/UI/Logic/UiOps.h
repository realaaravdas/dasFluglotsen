// Plain-C++ (no Unreal) controller-facing helpers for the UI: what an aircraft is waiting for, which actions apply in
// each phase, ATC phraseology for taxi routes. Port of src/desktop_ui/ops.rs. Pure functions of dfl:: data.
#pragma once
#include "Dfl/sim_api.h"
#include <string>
#include <vector>

namespace dfl_ui {

enum class Sev { Ok, Info, Wait, Alert };
struct Status {
    std::string short_text;   // 8-10 char tag for the radar data block / chips
    std::string long_text;    // plain sentence: what the aircraft waits for (empty = nothing)
    Sev sev = Sev::Ok;
    bool waiting = false;     // stopped or waiting on the controller
};

const char* phase_name(dfl::FlightPhase p);
enum class Lane { Arrival, Ground, Departure };
Lane lane_of(dfl::FlightPhase p);
bool is_airborne(dfl::FlightPhase p);
bool needs_taxi(const dfl::Aircraft& a);   // stopped and needs taxi instructions
bool can_route(const dfl::Aircraft& a);    // route builder may be used
Status status_of(const dfl::Aircraft& a);
/** Sort key for strips: Alert > Wait > Info > Ok (higher = more urgent). */
int sev_rank(Sev s);

enum class BtnKind { Primary, Go, Danger, Info, Ghost };
struct Action {
    std::string label;
    BtnKind kind = BtnKind::Info;
    bool is_route = false;       // opens the route builder instead of issuing `cmd`
    dfl::Command cmd;
    bool enabled = true;
    std::string tip;
};
/** Context actions for one aircraft in its current phase. */
std::vector<Action> actions_for(const dfl::AirportDef& ap, const dfl::Difficulty& diff, const dfl::Aircraft& a);
/** The runway designator the aircraft is assigned to ("28R"), "" when unknown. */
std::string assigned_designator(const dfl::AirportDef& ap, const dfl::Aircraft& a);

// ---- phraseology
const char* phonetic_char(char c);                      // 'B' -> "Bravo", '9' -> "Niner", nullptr otherwise
std::string phonetic(const std::string& label);         // "B4" -> "Bravo Four"; long names unchanged

/** Read-only view of the taxi network. SimTaxiGraph (below) adapts dfl::Simulation; tests use a fake. */
class TaxiGraph {
public:
    virtual ~TaxiGraph() {}
    virtual std::vector<std::string> neighbors(const std::string& node) const = 0;
    virtual bool node_pos(const std::string& node, dfl::Vec2& out) const = 0;
    virtual std::string edge_label(const std::string& a, const std::string& b) const = 0;
    virtual std::string validate_route(const std::vector<std::string>& nodes) const = 0;   // "" = ok
};
class SimTaxiGraph : public TaxiGraph {
public:
    explicit SimTaxiGraph(const dfl::Simulation& s) : sim_(s) {}
    std::vector<std::string> neighbors(const std::string& n) const override { return sim_.neighbors(n); }
    bool node_pos(const std::string& n, dfl::Vec2& out) const override { return sim_.node_pos(n, out); }
    std::string edge_label(const std::string& a, const std::string& b) const override { return sim_.edge_label(a, b); }
    std::string validate_route(const std::vector<std::string>& n) const override { return sim_.validate_route(n); }
private:
    const dfl::Simulation& sim_;
};

float route_length_m(const TaxiGraph& g, const std::vector<std::string>& nodes);
/** Taxi phraseology for a (partial) route, e.g. "Taxi via Alpha, Bravo". `runway_labels` = designators of the airport's runways. */
std::string route_readout(const TaxiGraph& g, const std::vector<std::string>& nodes, const std::string& hold_node,
                          const std::vector<std::string>& runway_labels, const std::string& dest_prefix = "",
                          const std::string& dest_suffix = "");
std::vector<std::string> runway_labels_of(const dfl::AirportDef& ap);   // every designator_a/b/name

} // namespace dfl_ui
