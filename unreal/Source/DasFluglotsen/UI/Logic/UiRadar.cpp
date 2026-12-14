#include "UI/Logic/UiRadar.h"
#include <algorithm>
#include <cmath>
#include <limits>
#include <map>
#include <set>

namespace dfl_ui {

Pt RadarView::world_to_screen(const dfl::Vec2& w) const {
    Pt p; p.x = width_px * 0.5f + (w.x - centre.x) * zoom; p.y = height_px * 0.5f + (w.z - centre.z) * zoom; return p;
}
dfl::Vec2 RadarView::screen_to_world(const Pt& p) const {
    dfl::Vec2 w; w.x = centre.x + (p.x - width_px * 0.5f) / zoom; w.z = centre.z + (p.y - height_px * 0.5f) / zoom; return w;
}
float RadarView::min_zoom() const { return std::max(0.08f * fit_zoom, 0.004f); }

void RadarView::zoom_about(const Pt& c, float notches) {
    const dfl::Vec2 before = screen_to_world(c);
    float z = std::min(std::max(zoom * std::exp(notches * 0.11f), min_zoom()), max_zoom());
    zoom = z;
    // keep `before` under the cursor: centre = before - (c - size/2) / zoom
    centre.x = before.x - (c.x - width_px * 0.5f) / zoom;
    centre.z = before.z - (c.y - height_px * 0.5f) / zoom;
}
void RadarView::zoom_factor(float f) { zoom = std::min(std::max(zoom * f, min_zoom()), max_zoom()); }
void RadarView::pan_pixels(float dx, float dy) { centre.x -= dx / zoom; centre.z -= dy / zoom; }
void RadarView::fit_to(const dfl::Vec2& mn, const dfl::Vec2& mx, float margin) {
    const float w = std::max(mx.x - mn.x, 50.0f), h = std::max(mx.z - mn.z, 50.0f);
    centre.x = (mn.x + mx.x) * 0.5f; centre.z = (mn.z + mx.z) * 0.5f;
    float z = std::min(width_px / w, height_px / h) * margin;
    z = std::min(std::max(z, 0.0005f), 8.0f);
    zoom = z; fit_zoom = z; need_fit = false;
}

void runway_ends(const dfl::RunwayDef& r, dfl::Vec2& a, dfl::Vec2& b) {
    const float rad = r.heading_deg * 3.14159265f / 180.0f;
    const float dx = std::sin(rad), dz = -std::cos(rad);     // compass heading: 0 = north (-z), 90 = east (+x)
    const float h = r.length_m * 0.5f;
    // heading is the direction of travel toward designator_a, so end A is ahead, end B behind
    a.x = r.center.x + dx * h; a.z = r.center.z + dz * h;
    b.x = r.center.x - dx * h; b.z = r.center.z - dz * h;
}

bool airport_bounds(const dfl::AirportDef& ap, dfl::Vec2& mn, dfl::Vec2& mx) {
    bool any = false;
    auto add = [&](float x, float z) {
        if (!any) { mn.x = mx.x = x; mn.z = mx.z = z; any = true; return; }
        mn.x = std::min(mn.x, x); mx.x = std::max(mx.x, x); mn.z = std::min(mn.z, z); mx.z = std::max(mx.z, z);
    };
    for (const dfl::RunwayDef& r : ap.runways) { dfl::Vec2 a, b; runway_ends(r, a, b); add(a.x, a.z); add(b.x, b.z); }
    for (const dfl::TaxiNodeDef& n : ap.taxi_nodes) add(n.pos.x, n.pos.z);
    return any;
}
bool aircraft_bounds(const std::vector<dfl::Aircraft>& ac, dfl::Vec2& mn, dfl::Vec2& mx) {
    bool any = false;
    for (const dfl::Aircraft& a : ac) {
        if (!any) { mn.x = mx.x = a.pos.x; mn.z = mx.z = a.pos.z; any = true; continue; }
        mn.x = std::min(mn.x, a.pos.x); mx.x = std::max(mx.x, a.pos.x); mn.z = std::min(mn.z, a.pos.z); mx.z = std::max(mx.z, a.pos.z);
    }
    return any;
}

uint32_t pick_aircraft(const RadarView& v, const std::vector<dfl::Aircraft>& ac, const Pt& p, float radius_px) {
    uint32_t best = 0; float bd = radius_px * radius_px;
    for (const dfl::Aircraft& a : ac) {
        dfl::Vec2 w; w.x = a.pos.x; w.z = a.pos.z;
        Pt s = v.world_to_screen(w);
        float d = (s.x - p.x) * (s.x - p.x) + (s.y - p.y) * (s.y - p.y);
        if (d <= bd) { bd = d; best = a.id; }
    }
    return best;
}
std::string pick_node(const RadarView& v, const dfl::AirportDef& ap, const Pt& p, float radius_px) {
    std::string best; float bd = radius_px * radius_px;
    for (const dfl::TaxiNodeDef& n : ap.taxi_nodes) {
        Pt s = v.world_to_screen(n.pos);
        float d = (s.x - p.x) * (s.x - p.x) + (s.y - p.y) * (s.y - p.y);
        if (d <= bd) { bd = d; best = n.id; }
    }
    return best;
}

std::vector<std::string> shortest_path(const TaxiGraph& g, const std::string& from, const std::string& to) {
    std::vector<std::string> out;
    if (from == to) { out.push_back(from); return out; }
    std::map<std::string, float> dist; std::map<std::string, std::string> prev;
    std::set<std::pair<float, std::string>> open;
    dist[from] = 0; open.insert({0.0f, from});
    while (!open.empty()) {
        auto top = *open.begin(); open.erase(open.begin());
        const std::string& u = top.second;
        if (u == to) break;
        dfl::Vec2 pu; if (!g.node_pos(u, pu)) continue;
        for (const std::string& n : g.neighbors(u)) {
            dfl::Vec2 pn; if (!g.node_pos(n, pn)) continue;
            float nd = top.first + std::sqrt((pu.x - pn.x) * (pu.x - pn.x) + (pu.z - pn.z) * (pu.z - pn.z));
            auto it = dist.find(n);
            if (it == dist.end() || nd < it->second) {
                if (it != dist.end()) open.erase({it->second, n});
                dist[n] = nd; prev[n] = u; open.insert({nd, n});
            }
        }
    }
    if (!dist.count(to)) return out;
    for (std::string c = to; ; c = prev[c]) { out.push_back(c); if (c == from) break; }
    std::reverse(out.begin(), out.end());
    return out;
}

void RouteDraft::begin(uint32_t aircraft_id, const std::string& start_node) {
    active = true; ac_id = aircraft_id; nodes.clear(); if (!start_node.empty()) nodes.push_back(start_node);
    hold_short.clear(); placing_hold = false; preview.clear(); preview_target.clear();
}
void RouteDraft::cancel() { active = false; ac_id = 0; nodes.clear(); hold_short.clear(); placing_hold = false; preview.clear(); preview_target.clear(); }

static bool in_route(const std::vector<std::string>& nodes, const std::string& n) { return std::find(nodes.begin(), nodes.end(), n) != nodes.end(); }

void RouteDraft::hover(const TaxiGraph& g, const std::string& node) {
    if (!active || nodes.empty() || node.empty() || in_route(nodes, node)) { preview.clear(); preview_target.clear(); return; }
    if (node == preview_target && !preview.empty()) return;          // cached
    preview_target = node;
    preview = shortest_path(g, nodes.back(), node);
    if (preview.size() <= 2) preview.clear();                        // adjacent (or unreachable): nothing to preview
}

bool RouteDraft::click_node(const TaxiGraph& g, const std::string& node) {
    if (!active || node.empty()) return false;
    if (placing_hold) {
        if (in_route(nodes, node) && node != nodes.front()) { hold_short = node; placing_hold = false; return true; }
        return false;
    }
    if (nodes.empty()) { nodes.push_back(node); return true; }
    auto it = std::find(nodes.begin(), nodes.end(), node);
    if (it != nodes.end()) {                                          // truncate back to it (no loops / U-turns)
        nodes.erase(it + 1, nodes.end());
        if (!in_route(nodes, hold_short)) hold_short.clear();
        preview.clear(); preview_target.clear();
        return true;
    }
    std::vector<std::string> path = shortest_path(g, nodes.back(), node);
    if (path.size() < 2) return false;
    for (size_t i = 1; i < path.size(); ++i) {
        if (in_route(nodes, path[i])) continue;                       // never loop back through the route
        nodes.push_back(path[i]);
    }
    preview.clear(); preview_target.clear();
    return true;
}

bool RouteDraft::undo() {
    if (!active || nodes.size() <= 1) return false;
    nodes.pop_back();
    if (!in_route(nodes, hold_short)) hold_short.clear();
    preview.clear(); preview_target.clear();
    return true;
}
void RouteDraft::clear_keep_start() {
    if (nodes.size() > 1) nodes.resize(1);
    hold_short.clear(); placing_hold = false; preview.clear(); preview_target.clear();
}
dfl::Command RouteDraft::build_command() const {
    dfl::Command c; c.kind = dfl::CmdKind::TaxiRoute; c.aircraft_id = ac_id; c.nodes = nodes; c.hold_short = hold_short; return c;
}

} // namespace dfl_ui
