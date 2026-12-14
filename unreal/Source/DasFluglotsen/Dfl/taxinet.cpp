#include "Dfl/taxinet.h"
#include <algorithm>
#include <cmath>
#include <limits>
#include <queue>

namespace dfl {

float dist2d(Vec2 a, Vec2 b) { float dx = b.x - a.x, dz = b.z - a.z; return std::sqrt(dx * dx + dz * dz); }

float heading_to(Vec2 from, Vec2 to) {
    float dx = to.x - from.x, dz = to.z - from.z;
    float deg = rad2deg(std::atan2(dx, -dz));
    return std::fmod(deg + 360.0f, 360.0f);
}

float lerp_angle_deg(float a, float b, float t) {
    float diff = std::fmod(b - a + 540.0f, 360.0f) - 180.0f;
    diff *= std::min(std::max(t, 0.0f), 1.0f);
    return std::fmod(a + diff + 360.0f, 360.0f);
}

Vec2 unit_fwd(float h) { float r = deg2rad(h); Vec2 v; v.x = std::sin(r); v.z = -std::cos(r); return v; }
Vec2 unit_rgt(float h) { float r = deg2rad(h); Vec2 v; v.x = std::cos(r); v.z = std::sin(r); return v; }

void TaxiNet::build(const AirportDef& ap) {
    nodes_.clear(); index_.clear(); adj_.clear(); runway_labels.clear(); hold_short.clear(); gates.clear(); deice_pads.clear(); runway_node_.clear();
    for (const RunwayDef& r : ap.runways) {
        runway_labels.insert(r.designator_a);
        runway_labels.insert(r.designator_b);
        runway_labels.insert(r.name);
        size_t start = 0;
        for (size_t i = 0; i <= r.name.size(); ++i) {
            if (i == r.name.size() || r.name[i] == '/') { runway_labels.insert(r.name.substr(start, i - start)); start = i + 1; }
        }
    }
    nodes_.reserve(ap.taxi_nodes.size());
    for (const TaxiNodeDef& n : ap.taxi_nodes) {
        Node nd; nd.id = n.id; nd.pos = n.pos; nd.kind = n.kind; nd.heading_deg = n.heading_deg; nd.is_cargo = n.is_cargo;
        nodes_.push_back(nd);
        index_[n.id] = (int)nodes_.size() - 1;     // a duplicate id resolves to the last one (HashMap::insert semantics)
        if (n.kind == TaxiNodeKind::Gate || n.kind == TaxiNodeKind::RemoteStand) gates.push_back(n.id);
        if (n.kind == TaxiNodeKind::DeIcePad) deice_pads.push_back(n.id);
    }
    adj_.assign(nodes_.size(), {});
    for (const TaxiEdgeDef& e : ap.taxi_edges) {
        auto f = index_.find(e.from), t = index_.find(e.to);
        if (f == index_.end() || t == index_.end()) continue;
        adj_[(size_t)f->second].push_back({t->second, e.taxiway});
        adj_[(size_t)t->second].push_back({f->second, e.taxiway});
    }
    for (const TaxiEdgeDef& e : ap.taxi_edges) {
        if (!runway_labels.count(e.taxiway)) continue;
        for (const std::string* endp : {&e.from, &e.to}) {
            auto it = index_.find(*endp);
            if (it == index_.end()) continue;
            for (const Nbr& nb : adj_[(size_t)it->second]) {
                if (!runway_labels.count(nb.label)) hold_short[nodes_[(size_t)nb.to].id] = e.taxiway;
            }
        }
    }
    runway_node_.assign(nodes_.size(), 0);
    for (size_t i = 0; i < nodes_.size(); ++i)
        for (const Nbr& nb : adj_[i]) if (runway_labels.count(nb.label)) { runway_node_[i] = 1; break; }
}

int TaxiNet::find(const std::string& id) const { auto it = index_.find(id); return it == index_.end() ? -1 : it->second; }

std::vector<std::string> TaxiNet::neighbor_ids(const std::string& id) const {
    std::vector<std::string> out; int i = find(id); if (i < 0) return out;
    for (const Nbr& n : adj_[(size_t)i]) out.push_back(nodes_[(size_t)n.to].id);
    return out;
}
const std::string* TaxiNet::label_ptr(int a, int b) const {
    if (a < 0 || b < 0) return nullptr;
    for (const Nbr& n : adj_[(size_t)a]) if (n.to == b) return &n.label;
    return nullptr;
}
bool TaxiNet::label(const std::string& a, const std::string& b, std::string& out) const {
    const std::string* l = label_ptr(find(a), find(b)); if (!l) return false; out = *l; return true;
}
bool TaxiNet::is_runway_edge_idx(int a, int b) const { const std::string* l = label_ptr(a, b); return l && runway_labels.count(*l) != 0; }
bool TaxiNet::is_runway_edge(const std::string& a, const std::string& b) const { return is_runway_edge_idx(find(a), find(b)); }
bool TaxiNet::is_runway_node(const std::string& id) const { int i = find(id); return i >= 0 && runway_node_[(size_t)i] != 0; }

int TaxiNet::nearest_idx(Vec2 p, bool skip_runway) const {
    int best = -1; float bd = std::numeric_limits<float>::infinity();
    for (size_t i = 0; i < nodes_.size(); ++i) {
        if (skip_runway && runway_node_[i]) continue;
        float dx = nodes_[i].pos.x - p.x, dz = nodes_[i].pos.z - p.z; float d = dx * dx + dz * dz;
        if (d < bd) { bd = d; best = (int)i; }
    }
    return best;
}
std::string TaxiNet::nearest(Vec2 p, bool skip_runway) const { int i = nearest_idx(p, skip_runway); return i < 0 ? std::string() : nodes_[(size_t)i].id; }

std::string TaxiNet::validate_route(const std::vector<std::string>& nodes) const {
    if (nodes.size() < 2) return "Route needs at least two points";
    for (size_t i = 0; i + 1 < nodes.size(); ++i) {
        if (!label_ptr(find(nodes[i]), find(nodes[i + 1]))) return nodes[i] + " and " + nodes[i + 1] + " are not connected by a taxiway";
    }
    return std::string();
}

std::vector<std::string> TaxiNet::taxiways_along(const std::vector<std::string>& nodes) const {
    std::vector<std::string> out;
    for (size_t i = 0; i + 1 < nodes.size(); ++i) {
        const std::string* l = label_ptr(find(nodes[i]), find(nodes[i + 1]));
        if (l && (out.empty() || out.back() != *l)) out.push_back(*l);
    }
    return out;
}

std::string TaxiNet::gate_name(const std::string& id) { return id.compare(0, 2, "G_") == 0 ? id.substr(2) : id; }

std::vector<std::string> TaxiNet::find_path(const std::string& start_id, const std::string& goal_id) const {
    if (start_id == goal_id) return {start_id};
    int s = find(start_id), g = find(goal_id);
    if (s < 0 || g < 0) return {};
    struct Open { float cost, est; int id; };
    struct Cmp { bool operator()(const Open& a, const Open& b) const { return a.est > b.est; } };   // min-heap on est_total
    std::priority_queue<Open, std::vector<Open>, Cmp> open;
    const float inf = std::numeric_limits<float>::infinity();
    std::vector<float> gs(nodes_.size(), inf); std::vector<int> came(nodes_.size(), -1);
    gs[(size_t)s] = 0.0f;
    open.push({0.0f, dist2d(nodes_[(size_t)s].pos, nodes_[(size_t)g].pos), s});
    while (!open.empty()) {
        Open cur = open.top(); open.pop();
        if (cur.id == g) {
            std::vector<std::string> path; int c = g; path.push_back(nodes_[(size_t)c].id);
            while (came[(size_t)c] >= 0) { c = came[(size_t)c]; path.push_back(nodes_[(size_t)c].id); }
            std::reverse(path.begin(), path.end());
            return path;
        }
        if (gs[(size_t)cur.id] < inf && cur.cost > gs[(size_t)cur.id] + 0.01f) continue;
        for (const Nbr& nb : adj_[(size_t)cur.id]) {
            float len = dist2d(nodes_[(size_t)cur.id].pos, nodes_[(size_t)nb.to].pos);
            float tent = cur.cost + len;
            if (tent < gs[(size_t)nb.to]) {
                gs[(size_t)nb.to] = tent; came[(size_t)nb.to] = cur.id;
                open.push({tent, tent + dist2d(nodes_[(size_t)nb.to].pos, nodes_[(size_t)g].pos), nb.to});
            }
        }
    }
    return {};
}

std::vector<std::string> find_taxi_path(const AirportDef& ap, const std::string& start, const std::string& goal) {
    TaxiNet n; n.build(ap); return n.find_path(start, goal);
}

std::string taxiway_label_between(const TaxiNet& net, const std::string& a, const std::string& b) {
    std::string l; if (net.label(a, b, l)) return l; return "APRON";
}

} // namespace dfl
