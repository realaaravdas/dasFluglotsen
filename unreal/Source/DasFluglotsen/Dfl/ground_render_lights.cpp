#include "Dfl/ground_render_lights.h"
#include "Dfl/taxinet.h"
#include <algorithm>
#include <cmath>
#include <unordered_map>

namespace dfl {

namespace {
struct Rw {
    float cx, cz, fx, fz, rx, rz, half, hw;
    bool ils; float glide;
    void at(float u, float v, float y, AirLight& l) const { l.x = cx + fx * u + rx * v; l.z = cz + fz * u + rz * v; l.y = y; }
};

void put(AirfieldLayout& out, const Rw& rw, float u, float v, float y, AirLightClass c) {
    AirLight l; rw.at(u, v, y, l); l.cls = c; out.lights.push_back(l);
}

void runway_lights(AirfieldLayout& out, const Rw& rw, int index) {
    const float len = rw.half * 2.0f;
    // edge lights every ~60 m on both sides; amber over the last 610 m of either end
    const int n_edge = std::max(2, static_cast<int>(std::ceil(len / 60.0f)));
    for (int i = 0; i <= n_edge; ++i) {
        const float u = -rw.half + len * static_cast<float>(i) / static_cast<float>(n_edge);
        const float rem = rw.half - std::fabs(u);
        const AirLightClass c = rem < 610.0f ? AirLightClass::RwEdgeAmber : AirLightClass::RwEdgeWhite;
        for (float sg : {-1.0f, 1.0f}) put(out, rw, u, sg * (rw.hw + 2.5f), 0.32f, c);
    }
    // centreline every 15 m
    const int n_cl = static_cast<int>((len - 60.0f) / 15.0f);
    for (int i = 0; i <= n_cl; ++i) {
        const float u = -rw.half + 30.0f + static_cast<float>(i) * 15.0f;
        const float rem = rw.half - std::fabs(u);
        AirLightClass c = AirLightClass::CentreWhite;
        if (rem < 300.0f) c = AirLightClass::CentreRed;
        else if (rem < 900.0f) c = (i % 2 == 0) ? AirLightClass::CentreRed : AirLightClass::CentreWhite;
        put(out, rw, u, 0.0f, 0.05f, c);
    }
    for (int e = 0; e < 2; ++e) {
        const float s = e == 0 ? -1.0f : 1.0f;
        const float end_u = s * rw.half;
        // threshold: green bar across the width just outside the end, wing bars of four, red end bar just inside
        const int n_t = std::max(2, static_cast<int>(std::lround(rw.hw * 2.0f / 3.0f)));
        for (int i = 0; i <= n_t; ++i) {
            const float v = -rw.hw + rw.hw * 2.0f * static_cast<float>(i) / static_cast<float>(n_t);
            put(out, rw, end_u + s * 0.6f, v, 0.18f, AirLightClass::ThresholdGreen);
            put(out, rw, end_u - s * 0.6f, v, 0.18f, AirLightClass::EndRed);
        }
        for (float sg : {-1.0f, 1.0f})
            for (int j = 1; j <= 4; ++j) put(out, rw, end_u + s * 0.6f, sg * (rw.hw + static_cast<float>(j) * 3.0f), 0.18f, AirLightClass::ThresholdGreen);
        // approach lights
        if (rw.ils) {
            for (int i = 1; i <= 24; ++i) {
                const float u = end_u + s * (static_cast<float>(i) * 30.0f + 3.0f);
                const float y = 1.0f + static_cast<float>(i) * 0.02f;
                for (int j = -2; j <= 2; ++j) put(out, rw, u, static_cast<float>(j) * 0.76f, y, AirLightClass::ApproachWhite);
                if (i <= 9)
                    for (float sg : {-1.0f, 1.0f})
                        for (int j = 0; j < 3; ++j) put(out, rw, u, sg * (5.0f + static_cast<float>(j) * 0.76f), y, AirLightClass::ApproachRed);
                if (i == 10 || i == 5) {
                    const float reach = i == 10 ? 15.0f : 9.0f;
                    for (float v = 3.0f; v <= reach; v += 1.5f)
                        for (float sg : {-1.0f, 1.0f}) put(out, rw, u, sg * v, y, AirLightClass::ApproachWhite);
                }
            }
        }
        // PAPI: pilot lands toward -s*f; bank on the left, 300 m past the threshold, 9 m between units
        const float dx = -rw.fx * s, dz = -rw.fz * s;
        const float lx = dz, lz = -dx;
        const float bx = rw.cx + rw.fx * (s * (rw.half - 300.0f)) + lx * (rw.hw + 16.0f);
        const float bz = rw.cz + rw.fz * (s * (rw.half - 300.0f)) + lz * (rw.hw + 16.0f);
        for (int u = 0; u < 4; ++u) {
            PapiUnit p;
            p.x = bx + lx * 9.0f * static_cast<float>(u); p.z = bz + lz * 9.0f * static_cast<float>(u);
            p.base_x = bx; p.base_z = bz; p.ax = -dx; p.az = -dz; p.glide_deg = rw.glide; p.unit = u; p.runway = index; p.end = e;
            out.papi.push_back(p);
        }
    }
}
} // namespace

float papi_view_angle_deg(const PapiUnit& u, float cam_x, float cam_y, float cam_z) {
    float dd = (cam_x - u.base_x) * u.ax + (cam_z - u.base_z) * u.az;
    if (dd < 1.0f) dd = 1.0f;
    return std::atan2(cam_y - 0.8f, dd) * 57.29577951308232f;
}

bool papi_unit_white(const PapiUnit& u, float angle) {
    const float g = u.glide_deg;
    const float trans[4] = {g - 0.5f, g - 0.17f, g + 0.17f, g + 0.5f};
    return angle > trans[3 - std::min(std::max(u.unit, 0), 3)];
}

void build_airfield_layout(const AirportDef& ap, AirfieldLayout& out, size_t max_taxi_lights) {
    out = AirfieldLayout();
    int index = 0;
    for (const RunwayDef& r : ap.runways) {
        const float h = deg2rad(r.heading_deg);
        Rw rw;
        rw.cx = r.center.x; rw.cz = r.center.z;
        rw.fx = std::sin(h); rw.fz = -std::cos(h);
        rw.rx = std::cos(h); rw.rz = std::sin(h);
        rw.half = r.length_m * 0.5f; rw.hw = r.width_m * 0.5f;
        rw.ils = r.has_ils || r.length_m > 2400.0f;
        rw.glide = r.steep_approach_deg > 0.5f ? r.steep_approach_deg : 3.0f;
        if (rw.half > 50.0f) runway_lights(out, rw, index);
        ++index;
    }

    // ---- taxiway lights from the graph: green centreline every 15 m, blue edge lights every 30 m at +-7.5 m. Ramp / runway edges are skipped.
    std::unordered_map<std::string, const TaxiNodeDef*> nodes;
    for (const TaxiNodeDef& n : ap.taxi_nodes) nodes[n.id] = &n;
    auto is_ramp = [](TaxiNodeKind k) { return k == TaxiNodeKind::Gate || k == TaxiNodeKind::RemoteStand || k == TaxiNodeKind::DeIcePad; };
    struct Seg { Vec2 a, b; float len; bool edge; };
    std::vector<Seg> segs;
    double total = 0;
    for (const TaxiEdgeDef& e : ap.taxi_edges) {
        auto ia = nodes.find(e.from), ib = nodes.find(e.to);
        if (ia == nodes.end() || ib == nodes.end()) continue;
        const TaxiNodeDef& a = *ia->second; const TaxiNodeDef& b = *ib->second;
        if (a.kind == TaxiNodeKind::RunwayEnd && b.kind == TaxiNodeKind::RunwayEnd) continue;
        const float dx = b.pos.x - a.pos.x, dz = b.pos.z - a.pos.z;
        const float len = std::sqrt(dx * dx + dz * dz);
        if (len < 4.0f) continue;
        Seg s{a.pos, b.pos, len, !(is_ramp(a.kind) || is_ramp(b.kind))};
        segs.push_back(s);
        total += len;
    }
    // widen the spacing when the network is large so the instance count stays bounded
    float scale = 1.0f;
    const double wanted = total / 15.0 + total / 30.0 * 2.0;
    if (wanted > static_cast<double>(max_taxi_lights)) scale = static_cast<float>(wanted / static_cast<double>(max_taxi_lights));
    const float cstep = 15.0f * scale, estep = 30.0f * scale;
    for (const Seg& s : segs) {
        const float dx = (s.b.x - s.a.x) / s.len, dz = (s.b.z - s.a.z) / s.len;
        for (float d = 0.0f; d <= s.len; d += cstep) {
            AirLight l; l.x = s.a.x + dx * d; l.z = s.a.z + dz * d; l.y = 0.04f; l.cls = AirLightClass::TaxiCentreGreen; out.lights.push_back(l);
        }
        if (!s.edge) continue;
        for (float d = estep * 0.5f; d <= s.len; d += estep)
            for (float sg : {-1.0f, 1.0f}) {
                AirLight l; l.x = s.a.x + dx * d - dz * 7.5f * sg; l.z = s.a.z + dz * d + dx * 7.5f * sg; l.y = 0.2f; l.cls = AirLightClass::TaxiEdgeBlue; out.lights.push_back(l);
            }
    }

    // ---- apron flood poles: one beside every few gates (24 m high), 4 lamp heads each
    for (const TaxiNodeDef& n : ap.taxi_nodes) {
        if (n.kind != TaxiNodeKind::Gate && n.kind != TaxiNodeKind::RemoteStand) continue;
        const Vec2 f = unit_fwd(n.heading_deg), r = unit_rgt(n.heading_deg);
        FloodPole p; p.x = n.pos.x - f.x * 30.0f + r.x * 24.0f; p.z = n.pos.z - f.z * 30.0f + r.z * 24.0f; p.height = 24.0f;
        bool near_other = false;
        for (const FloodPole& q : out.poles) { const float dx = q.x - p.x, dz = q.z - p.z; if (dx * dx + dz * dz < 45.0f * 45.0f) { near_other = true; break; } }
        if (near_other || out.poles.size() >= 120) continue;
        out.poles.push_back(p);
    }
    for (const FloodPole& p : out.poles) {
        for (int k = 0; k < 4; ++k) {
            AirLight l; l.x = p.x + (k % 2 == 0 ? -0.9f : 0.9f); l.z = p.z + (k < 2 ? -0.5f : 0.5f); l.y = p.height; l.cls = AirLightClass::PoleLamp; out.lights.push_back(l);
        }
    }
}

} // namespace dfl
