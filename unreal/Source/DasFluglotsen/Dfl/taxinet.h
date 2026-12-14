// Taxiway network + A* routing + the small geometry helpers every sim file uses.
// Port of src/sim/taxinet.rs (TaxiNet) and src/sim/aircraft.rs (find_taxi_path, dist2d, heading_to, lerp_angle_deg).
// Plain C++17, no Unreal includes. Coordinates: x east, z south, headings are compass degrees.
#pragma once
#include "Dfl/types.h"
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace dfl {

// ---- geometry helpers (aircraft.rs) ----
float dist2d(Vec2 a, Vec2 b);
float heading_to(Vec2 from, Vec2 to);                       // compass degrees 0..360, 0 = north (-z)
float lerp_angle_deg(float a, float b, float t);            // shortest-arc lerp, t clamped to 0..1
Vec2 unit_fwd(float heading_deg);                           // (sin h, -cos h)
Vec2 unit_rgt(float heading_deg);                           // (cos h,  sin h)
inline float deg2rad(float d) { return d * 0.017453292519943295f; }
inline float rad2deg(float r) { return r * 57.29577951308232f; }

/** Adjacency graph with taxiway labels. Built once per airport. */
class TaxiNet {
public:
    struct Node { std::string id; Vec2 pos; TaxiNodeKind kind = TaxiNodeKind::Taxi; float heading_deg = 0; bool is_cargo = false; };
    struct Nbr { int to = 0; std::string label; };

    void build(const AirportDef& ap);

    int find(const std::string& id) const;                              // node index or -1
    const Node& node(int i) const { return nodes_[(size_t)i]; }
    size_t size() const { return nodes_.size(); }
    const std::vector<Nbr>& nbrs(int i) const { return adj_[(size_t)i]; }

    /** ids of the nodes directly connected to `id` (empty if unknown). */
    std::vector<std::string> neighbor_ids(const std::string& id) const;
    bool label(const std::string& a, const std::string& b, std::string& out) const;
    const std::string* label_ptr(int a, int b) const;                   // null if not connected
    bool is_runway_label(const std::string& l) const { return runway_labels.count(l) != 0; }
    bool is_runway_edge(const std::string& a, const std::string& b) const;
    bool is_runway_edge_idx(int a, int b) const;
    bool is_runway_node(const std::string& id) const;
    bool is_runway_node_idx(int i) const { return runway_node_[(size_t)i] != 0; }

    /** Closest node to (x,z); empty id when the network is empty. */
    std::string nearest(Vec2 p, bool skip_runway) const;
    int nearest_idx(Vec2 p, bool skip_runway) const;
    /** "" = ok, else the reason (same texts as the Rust). */
    std::string validate_route(const std::vector<std::string>& nodes) const;
    /** Distinct taxiway labels along a route, in order ("A", "T", ...). */
    std::vector<std::string> taxiways_along(const std::vector<std::string>& nodes) const;
    static std::string gate_name(const std::string& id);                // "G_G10" -> "G10"

    /** A* over edge lengths. Same algorithm/tie handling as aircraft.rs::find_taxi_path. Empty = no path. */
    std::vector<std::string> find_path(const std::string& start, const std::string& goal) const;

    std::unordered_set<std::string> runway_labels;
    std::unordered_map<std::string, std::string> hold_short;            // taxiway node -> runway label it protects
    std::vector<std::string> gates;                                      // Gate + RemoteStand ids
    std::vector<std::string> deice_pads;

private:
    std::vector<Node> nodes_;
    std::unordered_map<std::string, int> index_;
    std::vector<std::vector<Nbr>> adj_;
    std::vector<char> runway_node_;
};

/** Convenience wrappers that build a TaxiNet on the fly (tests, one-off queries). */
std::vector<std::string> find_taxi_path(const AirportDef& ap, const std::string& start, const std::string& goal);
/** Taxiway label of the edge a-b, or "APRON" when there is none (aircraft.rs::taxiway_label_between). */
std::string taxiway_label_between(const TaxiNet& net, const std::string& a, const std::string& b);

} // namespace dfl
