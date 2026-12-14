#include "Dfl/player_collision.h"
#include <algorithm>
#include <cmath>

namespace dfl {

namespace {
constexpr float kDegToRad = 0.017453292519943295f;
inline float len2(Vec2 v) { return std::sqrt(v.x * v.x + v.z * v.z); }
inline float sgn(float v) { return v < 0 ? -1.0f : 1.0f; }   // like Rust f32::signum (+1 for +0)

void bb_of(const std::vector<Vec2>& pts, float bb[4]) {
    bb[0] = bb[1] = 3.0e38f; bb[2] = bb[3] = -3.0e38f;
    for (const Vec2& q : pts) {
        bb[0] = std::min(bb[0], q.x); bb[1] = std::min(bb[1], q.z);
        bb[2] = std::max(bb[2], q.x); bb[3] = std::max(bb[3], q.z);
    }
}
} // namespace

// ---------------------------------------------------------------------------------------------------------------------
//  shapes
// ---------------------------------------------------------------------------------------------------------------------
PShape PShape::circle(Vec2 c, float r) { PShape s; s.kind = Kind::Circle; s.a = c; s.r = r; return s; }
PShape PShape::capsule(Vec2 a, Vec2 b, float r) { PShape s; s.kind = Kind::Capsule; s.a = a; s.b = b; s.r = r; return s; }
PShape PShape::obb_heading(Vec2 c, float heading_deg, float half_w, float half_l) {
    PShape s; s.kind = Kind::Obb; s.a = c;
    const float r = heading_deg * kDegToRad;
    s.rt = Vec2{std::cos(r), std::sin(r)};
    s.fw = Vec2{std::sin(r), -std::cos(r)};
    s.half = Vec2{half_w, half_l};
    return s;
}

Vec2 closest_on_seg(Vec2 a, Vec2 b, Vec2 p) {
    const float dx = b.x - a.x, dz = b.z - a.z;
    const float l2 = dx * dx + dz * dz;
    if (l2 < 1e-9f) return a;
    float t = ((p.x - a.x) * dx + (p.z - a.z) * dz) / l2;
    t = std::min(1.0f, std::max(0.0f, t));
    return Vec2{a.x + dx * t, a.z + dz * t};
}

float PShape::sdf(Vec2 p, Vec2* normal) const {
    Vec2 n{1, 0};
    float d = 0;
    switch (kind) {
    case Kind::Circle: {
        const Vec2 v{p.x - a.x, p.z - a.z};
        const float l = len2(v);
        if (l < 1e-5f) { d = -r; n = Vec2{1, 0}; }
        else { d = l - r; n = Vec2{v.x / l, v.z / l}; }
        break;
    }
    case Kind::Capsule: {
        const Vec2 q = closest_on_seg(a, b, p);
        const Vec2 v{p.x - q.x, p.z - q.z};
        const float l = len2(v);
        if (l < 1e-5f) {
            const float sx = b.x - a.x, sz = b.z - a.z;
            const float sl = std::max(len2(Vec2{sx, sz}), 1e-4f);
            d = -r; n = Vec2{-sz / sl, sx / sl};
        } else { d = l - r; n = Vec2{v.x / l, v.z / l}; }
        break;
    }
    case Kind::Obb: {
        const Vec2 v{p.x - a.x, p.z - a.z};
        const float qx = v.x * rt.x + v.z * rt.z, qz = v.x * fw.x + v.z * fw.z;
        const float dx = std::fabs(qx) - half.x, dz = std::fabs(qz) - half.z;
        const float ox = std::max(dx, 0.0f), oz = std::max(dz, 0.0f);
        const float out = std::sqrt(ox * ox + oz * oz);
        if (out > 1e-5f) {
            const float gx = sgn(qx) * ox / out, gz = sgn(qz) * oz / out;
            d = out; n = Vec2{rt.x * gx + fw.x * gz, rt.z * gx + fw.z * gz};
        } else if (dx > dz) {
            d = dx; n = Vec2{rt.x * sgn(qx), rt.z * sgn(qx)};
        } else {
            d = dz; n = Vec2{fw.x * sgn(qz), fw.z * sgn(qz)};
        }
        break;
    }
    }
    if (normal) *normal = n;
    return d;
}

void PShape::bbox(float out[4]) const {
    switch (kind) {
    case Kind::Circle:
        out[0] = a.x - r; out[1] = a.z - r; out[2] = a.x + r; out[3] = a.z + r; break;
    case Kind::Capsule:
        out[0] = std::min(a.x, b.x) - r; out[1] = std::min(a.z, b.z) - r;
        out[2] = std::max(a.x, b.x) + r; out[3] = std::max(a.z, b.z) + r; break;
    case Kind::Obb: {
        const float ex = std::fabs(rt.x) * half.x + std::fabs(fw.x) * half.z;
        const float ez = std::fabs(rt.z) * half.x + std::fabs(fw.z) * half.z;
        out[0] = a.x - ex; out[1] = a.z - ez; out[2] = a.x + ex; out[3] = a.z + ez; break;
    }
    }
}

bool point_in_poly(Vec2 p, const std::vector<Vec2>& pts) {
    const size_t n = pts.size();
    if (n < 3) return false;
    bool inside = false;
    size_t j = n - 1;
    for (size_t i = 0; i < n; ++i) {
        const Vec2 a = pts[i], b = pts[j];
        if ((a.z > p.z) != (b.z > p.z) && p.x < (b.x - a.x) * (p.z - a.z) / (b.z - a.z) + a.x) inside = !inside;
        j = i;
    }
    return inside;
}

float poly_sdf(const std::vector<Vec2>& pts, Vec2 p, Vec2* normal) {
    const size_t n = pts.size();
    float best = 3.0e38f; Vec2 bn{0, 0};
    for (size_t i = 0; i < n; ++i) {
        const Vec2 q = closest_on_seg(pts[i], pts[(i + 1) % n], p);
        const Vec2 d{p.x - q.x, p.z - q.z};
        const float l = len2(d);
        if (l < best) { best = l; bn = (l < 1e-5f) ? Vec2{0, 0} : Vec2{d.x / l, d.z / l}; }
    }
    if (point_in_poly(p, pts)) {
        if (normal) *normal = Vec2{-bn.x, -bn.z};
        return -best;
    }
    if (normal) *normal = bn;
    return best;
}

void aircraft_footprint(const Aircraft& ac, float length_m, float wingspan_m, std::vector<PShape>& out) {
    if (ac.pos.y > 6.0f) return;
    const float l = length_m, span = wingspan_m;
    const float r = ac.heading_deg * kDegToRad;
    const Vec2 f{std::sin(r), -std::cos(r)};
    const float fr = std::max(l * 0.05f, 1.2f);
    const Vec2 c{ac.pos.x, ac.pos.z};
    out.push_back(PShape::capsule(Vec2{c.x + f.x * (l * 0.5f - fr), c.z + f.z * (l * 0.5f - fr)},
                                  Vec2{c.x - f.x * (l * 0.5f - fr), c.z - f.z * (l * 0.5f - fr)}, fr));
    PShape wing;
    wing.kind = PShape::Kind::Obb;
    wing.a = Vec2{c.x + f.x * l * 0.02f, c.z + f.z * l * 0.02f};
    wing.rt = Vec2{std::cos(r), std::sin(r)};
    wing.fw = f;
    wing.half = Vec2{span * 0.5f, l * 0.065f};
    out.push_back(wing);
}

PShape tower_podium(const TowerDef& tw) {
    const float base_w = tw.cab_radius_m * 2.35f;
    PShape s;
    s.kind = PShape::Kind::Obb;
    s.a = Vec2{tw.pos.x, tw.pos.z};
    s.rt = Vec2{1, 0}; s.fw = Vec2{0, -1};
    s.half = Vec2{base_w * 0.5f + 0.25f, base_w * 0.85f * 0.5f + 0.25f};
    return s;
}

void tower_ground_door(const TowerDef& tw, Vec2* door, Vec2* spot) {
    const float base_w = tw.cab_radius_m * 2.35f;
    const float zf = tw.pos.z - base_w * 0.85f * 0.5f;
    if (door) *door = Vec2{tw.pos.x, zf - 0.9f};
    if (spot) *spot = Vec2{tw.pos.x, zf - 3.4f};
}

// ---------------------------------------------------------------------------------------------------------------------
//  spatial grid
// ---------------------------------------------------------------------------------------------------------------------
namespace {
inline int64_t cell_key(int32_t cx, int32_t cz) { return (static_cast<int64_t>(cx) << 32) ^ static_cast<int64_t>(static_cast<uint32_t>(cz)); }
}

void WalkWorld::Grid::insert(const float bb[4], uint32_t id) {
    const int32_t x0 = static_cast<int32_t>(std::floor(bb[0] / cell)), x1 = static_cast<int32_t>(std::floor(bb[2] / cell));
    const int32_t z0 = static_cast<int32_t>(std::floor(bb[1] / cell)), z1 = static_cast<int32_t>(std::floor(bb[3] / cell));
    if (static_cast<int64_t>(x1 - x0 + 1) * static_cast<int64_t>(z1 - z0 + 1) > 4000) return;   // enormous polygon: never an obstacle
    for (int32_t cx = x0; cx <= x1; ++cx)
        for (int32_t cz = z0; cz <= z1; ++cz) map[cell_key(cx, cz)].push_back(id);
}

void WalkWorld::Grid::query(Vec2 p, float r, std::vector<uint32_t>& out) const {
    out.clear();
    const int32_t x0 = static_cast<int32_t>(std::floor((p.x - r) / cell)), x1 = static_cast<int32_t>(std::floor((p.x + r) / cell));
    const int32_t z0 = static_cast<int32_t>(std::floor((p.z - r) / cell)), z1 = static_cast<int32_t>(std::floor((p.z + r) / cell));
    for (int32_t cx = x0; cx <= x1; ++cx)
        for (int32_t cz = z0; cz <= z1; ++cz) {
            auto it = map.find(cell_key(cx, cz));
            if (it != map.end()) out.insert(out.end(), it->second.begin(), it->second.end());
        }
    std::sort(out.begin(), out.end());
    out.erase(std::unique(out.begin(), out.end()), out.end());
}

// ---------------------------------------------------------------------------------------------------------------------
//  WalkWorld: building
// ---------------------------------------------------------------------------------------------------------------------
WalkWorld::WalkWorld() { bounds_[0] = bounds_[1] = -1e9f; bounds_[2] = bounds_[3] = 1e9f; }

void WalkWorld::clear() {
    rooms_.clear(); walls_.clear(); doors_.clear(); boxes_.clear(); ramps_.clear(); entries_.clear();
    buildings_.clear(); terminals_.clear(); aprons_.clear(); roads_.clear(); podiums_.clear(); pockets_.clear();
    bounds_[0] = bounds_[1] = -1e9f; bounds_[2] = bounds_[3] = 1e9f;
    dirty_ = true;
}
void WalkWorld::add_room(const WalkRoom& r) { rooms_.push_back(r); dirty_ = true; }
void WalkWorld::add_wall(const WalkWall& w) { walls_.push_back(w); dirty_ = true; }
void WalkWorld::add_box(const WalkBox& b) { boxes_.push_back(b); dirty_ = true; }
void WalkWorld::add_ramp(const WalkRamp& r) { ramps_.push_back(r); }
void WalkWorld::add_entry(const WalkEntry& e) { entries_.push_back(e); }
void WalkWorld::add_door(const WalkDoor& d) {
    doors_.push_back(d);
    if (d.kind == "jetbridge") pockets_.push_back(Pocket{d.pos, d.dir, d.floor_y});
}
void WalkWorld::add_podium(const PShape& s) { podiums_.push_back(s); }
void WalkWorld::set_bounds(float min_x, float min_z, float max_x, float max_z) {
    bounds_[0] = min_x; bounds_[1] = min_z; bounds_[2] = max_x; bounds_[3] = max_z;
}

void WalkWorld::add_building(const std::vector<Vec2>& pts, float height_m) {
    if (pts.size() < 3) return;
    Footprint f; f.pts = pts; f.h = height_m; bb_of(pts, f.bb);
    if ((f.bb[2] - f.bb[0]) * (f.bb[3] - f.bb[1]) > 4.0e6f) return;
    buildings_.push_back(std::move(f)); dirty_ = true;
}
void WalkWorld::add_terminal_footprint(const std::vector<Vec2>& pts) {
    if (pts.size() < 3) return;
    Footprint f; f.pts = pts; bb_of(pts, f.bb);
    if ((f.bb[2] - f.bb[0]) * (f.bb[3] - f.bb[1]) > 4.0e6f) return;
    terminals_.push_back(std::move(f)); dirty_ = true;
}
void WalkWorld::add_apron(const std::vector<Vec2>& pts) {
    if (pts.size() < 3) return;
    Footprint f; f.pts = pts; bb_of(pts, f.bb);
    if ((f.bb[2] - f.bb[0]) * (f.bb[3] - f.bb[1]) > 4.0e6f) return;
    aprons_.push_back(std::move(f)); dirty_ = true;
}
void WalkWorld::add_road(Vec2 a, Vec2 b, float half_width, bool fast) {
    roads_.push_back(Road{a, b, half_width, fast}); dirty_ = true;
}

void WalkWorld::build_from_airport(const AirportDef& ap, bool include_terminal_boxes) {
    podiums_.clear();
    for (const TowerDef& t : ap.towers) podiums_.push_back(tower_podium(t));
    if (include_terminal_boxes) {
        for (const TerminalDef& tm : ap.terminals) {
            const float r = tm.yaw_deg * kDegToRad;
            const Vec2 u{std::cos(r), std::sin(r)}, n{-std::sin(r), std::cos(r)};
            const float hl = tm.size.x * 0.5f, hd = tm.size.z * 0.5f;
            std::vector<Vec2> pts;
            const float sg[4][2] = {{-1, -1}, {1, -1}, {1, 1}, {-1, 1}};
            for (const auto& s : sg)
                pts.push_back(Vec2{tm.center.x + u.x * hl * s[0] + n.x * hd * s[1], tm.center.z + u.z * hl * s[0] + n.z * hd * s[1]});
            add_building(pts, tm.size.y);
        }
    }
    float bb[4] = {3.0e38f, 3.0e38f, -3.0e38f, -3.0e38f};
    auto add = [&](Vec2 p, float m) {
        bb[0] = std::min(bb[0], p.x - m); bb[1] = std::min(bb[1], p.z - m);
        bb[2] = std::max(bb[2], p.x + m); bb[3] = std::max(bb[3], p.z + m);
    };
    for (const RunwayDef& r : ap.runways) {
        const float h = r.heading_deg * kDegToRad;
        const float dx = std::sin(h), dz = -std::cos(h), half = r.length_m * 0.5f;
        add(Vec2{r.center.x - dx * half, r.center.z - dz * half}, 120.0f);
        add(Vec2{r.center.x + dx * half, r.center.z + dz * half}, 120.0f);
    }
    for (const TaxiNodeDef& n : ap.taxi_nodes) add(n.pos, 200.0f);
    for (const TerminalDef& t : ap.terminals) add(t.center, 250.0f);
    for (const TowerDef& t : ap.towers) add(Vec2{t.pos.x, t.pos.z}, 300.0f);
    if (bb[0] < bb[2]) set_bounds(bb[0], bb[1], bb[2], bb[3]);
    dirty_ = true;
}

// ---------------------------------------------------------------------------------------------------------------------
//  WalkWorld: index
// ---------------------------------------------------------------------------------------------------------------------
void WalkWorld::ensure_index() const {
    if (!dirty_) return;
    wall_grid_.init(16.0f); box_grid_.init(16.0f); bld_grid_.init(64.0f); term_grid_.init(64.0f); apron_grid_.init(128.0f); road_grid_.init(96.0f);
    for (size_t i = 0; i < walls_.size(); ++i) {
        const WalkWall& w = walls_[i];
        const float m = w.thickness * 0.5f + 0.6f;
        const float bb[4] = {std::min(w.a.x, w.b.x) - m, std::min(w.a.z, w.b.z) - m, std::max(w.a.x, w.b.x) + m, std::max(w.a.z, w.b.z) + m};
        wall_grid_.insert(bb, static_cast<uint32_t>(i));
    }
    for (size_t i = 0; i < boxes_.size(); ++i) {
        const WalkBox& b = boxes_[i];
        const float m = std::max(b.half.x, b.half.z) * 1.45f + 0.6f;
        const float bb[4] = {b.c.x - m, b.c.z - m, b.c.x + m, b.c.z + m};
        box_grid_.insert(bb, static_cast<uint32_t>(i));
    }
    for (size_t i = 0; i < buildings_.size(); ++i) bld_grid_.insert(buildings_[i].bb, static_cast<uint32_t>(i));
    for (size_t i = 0; i < terminals_.size(); ++i) term_grid_.insert(terminals_[i].bb, static_cast<uint32_t>(i));
    for (size_t i = 0; i < aprons_.size(); ++i) apron_grid_.insert(aprons_[i].bb, static_cast<uint32_t>(i));
    for (size_t i = 0; i < roads_.size(); ++i) {
        const Road& s = roads_[i];
        const float m = s.hw + 2.0f;
        const float bb[4] = {std::min(s.a.x, s.b.x) - m, std::min(s.a.z, s.b.z) - m, std::max(s.a.x, s.b.x) + m, std::max(s.a.z, s.b.z) + m};
        road_grid_.insert(bb, static_cast<uint32_t>(i));
    }
    room_bb_.assign(rooms_.size(), std::vector<float>());
    for (size_t i = 0; i < rooms_.size(); ++i) {
        for (const auto& poly : rooms_[i].polys) {
            float bb[4]; bb_of(poly, bb);
            room_bb_[i].insert(room_bb_[i].end(), bb, bb + 4);
        }
    }
    dirty_ = false;
}

const WalkEntry* WalkWorld::find_entry(const std::string& name) const {
    for (const WalkEntry& e : entries_) if (e.name == name) return &e;
    return nullptr;
}
const WalkRoom* WalkWorld::find_room(uint32_t id) const {
    for (const WalkRoom& r : rooms_) if (r.id == id) return &r;
    return nullptr;
}

// ---------------------------------------------------------------------------------------------------------------------
//  WalkWorld: queries
// ---------------------------------------------------------------------------------------------------------------------
bool WalkWorld::floor_ref(Vec2 p, float y_ref, float* floor_out) const {
    ensure_index();
    for (const WalkRamp& r : ramps_) {
        const float dx = r.b.x - r.a.x, dz = r.b.z - r.a.z;
        const float l2 = dx * dx + dz * dz;
        if (l2 < 1e-6f) continue;
        const float u = ((p.x - r.a.x) * dx + (p.z - r.a.z) * dz) / l2;
        const float l = std::sqrt(l2);
        const float across = ((p.x - r.a.x) * dz - (p.z - r.a.z) * dx) / l;
        if (u >= 0.0f && u <= 1.0f && std::fabs(across) <= r.width * 0.5f) {
            const float y = r.y_a + (r.y_b - r.y_a) * u;
            if (std::fabs(y - y_ref) < 0.9f) { if (floor_out) *floor_out = y; return true; }
        }
    }
    bool have = false; float best = 0;
    for (size_t ri = 0; ri < rooms_.size(); ++ri) {
        const WalkRoom& r = rooms_[ri];
        const std::vector<float>& bbs = room_bb_[ri];
        bool hit = false;
        for (size_t k = 0; k < r.polys.size() && !hit; ++k) {
            const float* bb = &bbs[k * 4];
            hit = p.x >= bb[0] && p.x <= bb[2] && p.z >= bb[1] && p.z <= bb[3] && point_in_poly(p, r.polys[k]);
        }
        if (hit && std::fabs(r.floor_y - y_ref) <= kRoomReach && (!have || std::fabs(r.floor_y - y_ref) < std::fabs(best - y_ref))) {
            best = r.floor_y; have = true;
        }
    }
    if (!have && y_ref > 1.0f) {
        for (const Pocket& pk : pockets_) {
            const float dx = p.x - pk.pos.x, dz = p.z - pk.pos.z;
            const float s = dx * pk.dir.x + dz * pk.dir.z;
            const float l = std::fabs(dx * pk.dir.z - dz * pk.dir.x);
            if (s > -0.3f && s < kPocketLen && l < kPocketHalfW) { if (floor_out) *floor_out = pk.floor_y; return true; }
        }
        return false;
    }
    if (have && floor_out) *floor_out = best;
    return have;
}

uint32_t WalkWorld::room_id(Vec2 p, float y_ref) const {
    ensure_index();
    uint32_t best = kWalkOutside; float best_floor = 0; bool have = false;
    for (size_t ri = 0; ri < rooms_.size(); ++ri) {
        const WalkRoom& r = rooms_[ri];
        const std::vector<float>& bbs = room_bb_[ri];
        bool hit = false;
        for (size_t k = 0; k < r.polys.size() && !hit; ++k) {
            const float* bb = &bbs[k * 4];
            hit = p.x >= bb[0] && p.x <= bb[2] && p.z >= bb[1] && p.z <= bb[3] && point_in_poly(p, r.polys[k]);
        }
        if (hit && std::fabs(r.floor_y - y_ref) <= kRoomReach && (!have || std::fabs(r.floor_y - y_ref) < std::fabs(best_floor - y_ref))) {
            best = r.id; best_floor = r.floor_y; have = true;
        }
    }
    return best;
}

static PShape box_shape(const WalkBox& b) {
    const float rad = b.yaw_deg * kDegToRad;
    const float s = std::sin(rad), c = std::cos(rad);
    PShape sh; sh.kind = PShape::Kind::Obb; sh.a = b.c; sh.rt = Vec2{c, s}; sh.fw = Vec2{s, -c}; sh.half = b.half;
    return sh;
}

Vec2 WalkWorld::resolve(Vec2 p, float r, float y, float h) const {
    ensure_index();
    std::vector<uint32_t> ids;
    for (int iter = 0; iter < 3; ++iter) {
        bool moved = false;
        if (!walls_.empty()) {
            wall_grid_.query(p, r + 0.3f, ids);
            for (uint32_t i : ids) {
                const WalkWall& w = walls_[i];
                if (!(w.y0 < y + h && w.y1 > y + 0.3f)) continue;
                const Vec2 q = closest_on_seg(w.a, w.b, p);
                const Vec2 d{p.x - q.x, p.z - q.z};
                const float l = len2(d);
                const float lim = r + w.thickness * 0.5f;
                if (l < lim) {
                    Vec2 n;
                    if (l < 1e-5f) {
                        const float sx = w.b.x - w.a.x, sz = w.b.z - w.a.z;
                        const float sl = std::max(len2(Vec2{sx, sz}), 1e-4f);
                        n = Vec2{-sz / sl, sx / sl};
                    } else n = Vec2{d.x / l, d.z / l};
                    p = Vec2{p.x + n.x * (lim - l), p.z + n.z * (lim - l)};
                    moved = true;
                }
            }
        }
        if (!boxes_.empty()) {
            box_grid_.query(p, r + 0.3f, ids);
            for (uint32_t i : ids) {
                const WalkBox& b = boxes_[i];
                if (!(b.y0 < y + h && b.y1 > y + 0.3f)) continue;
                Vec2 n;
                const float d = box_shape(b).sdf(p, &n);
                if (d < r) { p = Vec2{p.x + n.x * (r - d), p.z + n.z * (r - d)}; moved = true; }
            }
        }
        if (!moved) break;
    }
    return p;
}

float WalkWorld::clearance(Vec2 p, float r, float y, float h) const {
    ensure_index();
    std::vector<uint32_t> ids;
    float best = 3.0e38f;
    wall_grid_.query(p, r + 0.5f, ids);
    for (uint32_t i : ids) {
        const WalkWall& w = walls_[i];
        if (!(w.y0 < y + h && w.y1 > y + 0.3f)) continue;
        const Vec2 q = closest_on_seg(w.a, w.b, p);
        best = std::min(best, len2(Vec2{p.x - q.x, p.z - q.z}) - w.thickness * 0.5f - r);
    }
    box_grid_.query(p, r + 0.5f, ids);
    for (uint32_t i : ids) {
        const WalkBox& b = boxes_[i];
        if (!(b.y0 < y + h && b.y1 > y + 0.3f)) continue;
        best = std::min(best, box_shape(b).sdf(p, nullptr) - r);
    }
    return best;
}

void WalkWorld::boxes_near(Vec2 p, float r, std::vector<uint32_t>& out) const {
    ensure_index();
    box_grid_.query(p, r, out);
}

Surface WalkWorld::surface_in_room(uint32_t room) const {
    const WalkRoom* r = find_room(room);
    if (!r) return Surface::Asphalt;
    if (r->floor_y > 1.0f && r->name.compare(0, 9, "concourse") == 0) return Surface::Terrazzo;
    if (r->name.compare(0, 10, "departures") == 0) return Surface::Terrazzo;
    return Surface::Carpet;
}

bool WalkWorld::building_hit(Vec2 p, float r, float* dist, Vec2* normal) const {
    ensure_index();
    bool have = false; float best = 0; Vec2 bn{0, 0};
    std::vector<uint32_t> ids;
    bld_grid_.query(p, r + 1.0f, ids);
    for (uint32_t id : ids) {
        const Footprint& f = buildings_[id];
        if (p.x < f.bb[0] - r || p.x > f.bb[2] + r || p.z < f.bb[1] - r || p.z > f.bb[3] + r) continue;
        Vec2 n;
        const float d = poly_sdf(f.pts, p, &n);
        if (d < r && (!have || d < best)) { have = true; best = d; bn = n; }
    }
    for (const PShape& s : podiums_) {
        Vec2 n;
        const float d = s.sdf(p, &n);
        if (d < r && (!have || d < best)) { have = true; best = d; bn = n; }
    }
    if (have) { if (dist) *dist = best; if (normal) *normal = bn; }
    return have;
}

bool WalkWorld::in_terminal(Vec2 p) const {
    ensure_index();
    for (const PShape& pod : podiums_) {
        if (pod.kind == PShape::Kind::Obb) {
            const float dx = p.x - pod.a.x, dz = p.z - pod.a.z;
            if (dx * dx + dz * dz < kPlazaR * kPlazaR) return false;
        }
    }
    std::vector<uint32_t> ids;
    term_grid_.query(p, 0.5f, ids);
    for (uint32_t i : ids) {
        const Footprint& f = terminals_[i];
        if (p.x >= f.bb[0] && p.x <= f.bb[2] && p.z >= f.bb[1] && p.z <= f.bb[3] && point_in_poly(p, f.pts)) return true;
    }
    return false;
}

bool WalkWorld::on_apron(Vec2 p) const {
    ensure_index();
    std::vector<uint32_t> ids;
    apron_grid_.query(p, 0.5f, ids);
    for (uint32_t i : ids) {
        const Footprint& f = aprons_[i];
        if (p.x >= f.bb[0] && p.x <= f.bb[2] && p.z >= f.bb[1] && p.z <= f.bb[3] && point_in_poly(p, f.pts)) return true;
    }
    return false;
}

bool WalkWorld::is_paved(Vec2 p) const {
    if (on_apron(p)) return true;
    ensure_index();
    std::vector<uint32_t> ids;
    road_grid_.query(p, 0.5f, ids);
    for (uint32_t i : ids) {
        const Road& s = roads_[i];
        const Vec2 q = closest_on_seg(s.a, s.b, p);
        if (len2(Vec2{p.x - q.x, p.z - q.z}) <= s.hw + 1.5f) return true;
    }
    return false;
}

bool WalkWorld::in_bounds(Vec2 p) const {
    return !(p.x < bounds_[0] || p.x > bounds_[2] || p.z < bounds_[1] || p.z > bounds_[3]);
}

Vec2 WalkWorld::push_out_of_shapes(const std::vector<PShape>& shapes, Vec2 p, float r) {
    for (const PShape& s : shapes) {
        float bb[4]; s.bbox(bb);
        if (p.x < bb[0] - r || p.x > bb[2] + r || p.z < bb[1] - r || p.z > bb[3] + r) continue;
        Vec2 n;
        const float d = s.sdf(p, &n);
        if (d < r) p = Vec2{p.x + n.x * (r - d), p.z + n.z * (r - d)};
    }
    return p;
}

} // namespace dfl
