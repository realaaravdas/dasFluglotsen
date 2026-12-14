// 2D collision world for the walking player (port of src/sim/walk.rs + the data model of src/render/walkmap.rs).
// Plain C++17, no Unreal includes. Frame: metres, x = east, z = south, y = up; headings compass degrees (0 = N = -z).
//
// What it holds:
//   * signed-distance shapes (circle / capsule / oriented box) - used for aircraft, vehicles, podiums, buggies;
//   * terminal walk map: rooms (floor heights), wall segments with thickness, furniture boxes, stair ramps, jetbridge
//     pockets and named entry points (F-WORLD-09). Empty for airports without a walk map (everything but KSFO in Rust);
//   * outdoor world: building footprints, terminal footprints, aprons, road segments, tower podiums, roam bounds.
// Everything is data pushed in with add_*(); the exporter / Unreal glue fills it. Nothing here loads files.
#pragma once
#include "Dfl/sim_api.h"
#include <cstdint>
#include <string>
#include <unordered_map>
#include <vector>

namespace dfl {

/** What the player stands on (footstep sounds, F-AUDIO-05). */
enum class Surface { Terrazzo, Carpet, Asphalt, Grass, Metal };

// ---------------------------------------------------------------------------------------------------------------------
//  shapes
// ---------------------------------------------------------------------------------------------------------------------
struct PShape {
    enum class Kind { Circle, Capsule, Obb };
    Kind kind = Kind::Circle;
    Vec2 a, b;          // Circle: centre in a. Capsule: segment a-b. Obb: centre in a.
    float r = 0;        // Circle / Capsule radius
    Vec2 rt{1, 0}, fw{0, -1}; // Obb unit axes (right, forward)
    Vec2 half;          // Obb half extents along (rt, fw)

    /** Signed distance (negative inside) and outward unit normal at p. */
    float sdf(Vec2 p, Vec2* normal) const;
    /** min x, min z, max x, max z */
    void bbox(float out[4]) const;

    static PShape circle(Vec2 c, float r);
    static PShape capsule(Vec2 a, Vec2 b, float r);
    /** Oriented box from a compass heading: half_w across, half_l along. */
    static PShape obb_heading(Vec2 c, float heading_deg, float half_w, float half_l);
};

Vec2 closest_on_seg(Vec2 a, Vec2 b, Vec2 p);
bool point_in_poly(Vec2 p, const std::vector<Vec2>& pts);
/** Signed distance to a polygon outline (negative inside) + outward normal. */
float poly_sdf(const std::vector<Vec2>& pts, Vec2 p, Vec2* normal);

/** Collision footprint of a grounded aircraft: fuselage capsule + wing box. Appends nothing when pos.y > 6 m (airborne). */
void aircraft_footprint(const Aircraft& ac, float length_m, float wingspan_m, std::vector<PShape>& out);

// ---------------------------------------------------------------------------------------------------------------------
//  walk map data (mirrors render/walkmap.rs)
// ---------------------------------------------------------------------------------------------------------------------
constexpr uint32_t kWalkOutside = 0xFFFFFFFFu;   // "no room": open ground / boarding bridge

struct WalkRoom { uint32_t id = 0; std::string name; std::vector<std::vector<Vec2>> polys; float floor_y = 0, ceil_y = 4; };
struct WalkWall { Vec2 a, b; float thickness = 0.2f, y0 = 0, y1 = 4; };
struct WalkDoor { std::string kind; Vec2 pos, dir; float width = 1.8f, floor_y = 0; uint32_t rooms[2] = {kWalkOutside, kWalkOutside}; };
struct WalkBox  { std::string kind; Vec2 c, half; float yaw_deg = 0, y0 = 0, y1 = 1; };
struct WalkRamp { Vec2 a, b; float width = 2, y_a = 0, y_b = 0; uint32_t rooms[2] = {kWalkOutside, kWalkOutside}; };
struct WalkEntry { std::string name; Vec3 pos; float heading_deg = 0; uint32_t room = kWalkOutside; };

constexpr float kPocketLen = 6.0f, kPocketHalfW = 1.2f;   // jetbridge door pockets
constexpr float kRoomReach = 1.5f;                        // rooms only count for feet within this height of their floor
constexpr float kPlazaR = 44.0f;                          // open plaza around a tower podium

/** Tower podium collision box (axis aligned): base_w = 2.35 * cab_radius. */
PShape tower_podium(const TowerDef& tw);
/** Lobby door position (north face of the podium) and a standing spot just outside it. */
void tower_ground_door(const TowerDef& tw, Vec2* door, Vec2* spot);

class WalkWorld {
public:
    WalkWorld();

    // ---- building the world ----
    void clear();
    void add_room(const WalkRoom& r);
    void add_wall(const WalkWall& w);
    void add_door(const WalkDoor& d);              // doors of kind "jetbridge" also create a pocket
    void add_box(const WalkBox& b);
    void add_ramp(const WalkRamp& r);
    void add_entry(const WalkEntry& e);
    void add_building(const std::vector<Vec2>& pts, float height_m);   // solid footprints (height >= 2.5 m in Rust)
    void add_terminal_footprint(const std::vector<Vec2>& pts);         // "inside a terminal without a room = not standable"
    void add_apron(const std::vector<Vec2>& pts);                      // paved (footstep surface)
    void add_road(Vec2 a, Vec2 b, float half_width, bool fast);
    void add_podium(const PShape& s);
    void set_bounds(float min_x, float min_z, float max_x, float max_z);
    /** Fallback used by Rust when no baked geometry exists: podiums, bounds from runways / nodes / terminals / towers, and
     *  terminal boxes as buildings. Call add_building() for baked geometry yourself and pass include_terminal_boxes=false. */
    void build_from_airport(const AirportDef& ap, bool include_terminal_boxes);

    // ---- queries (all const; the spatial index is (re)built lazily) ----
    bool has_walk_map() const { return !rooms_.empty(); }
    const std::vector<WalkRoom>& rooms() const { return rooms_; }
    const std::vector<WalkWall>& walls() const { return walls_; }
    const std::vector<WalkDoor>& doors() const { return doors_; }
    const std::vector<WalkBox>& boxes() const { return boxes_; }
    const std::vector<WalkRamp>& ramps() const { return ramps_; }
    const std::vector<WalkEntry>& entries() const { return entries_; }
    const WalkEntry* find_entry(const std::string& name) const;
    const WalkRoom* find_room(uint32_t id) const;
    const float* bounds() const { return bounds_; }   // min x, min z, max x, max z

    /** Walkable floor height at p for a body whose feet are at y_ref (false = open ground / no room). */
    bool floor_ref(Vec2 p, float y_ref, float* floor_out) const;
    /** Room containing p closest in height to y_ref (kWalkOutside when none). */
    uint32_t room_id(Vec2 p, float y_ref) const;
    /** Depenetrate a circle (radius r, feet at y, h tall) from walls and furniture. */
    Vec2 resolve(Vec2 p, float r, float y, float h) const;
    /** Smallest clearance of a circle against walls / furniture (negative = overlapping). */
    float clearance(Vec2 p, float r, float y, float h) const;
    Surface surface_in_room(uint32_t room) const;
    /** Furniture / entry lookups for focus prompts. */
    void boxes_near(Vec2 p, float r, std::vector<uint32_t>& out) const;

    /** Solid outdoor building / podium at p with a circle of radius r? Returns penetration test + normal. */
    bool building_hit(Vec2 p, float r, float* dist, Vec2* normal) const;
    bool in_terminal(Vec2 p) const;
    bool on_apron(Vec2 p) const;
    bool is_paved(Vec2 p) const;
    /** Is p inside the roam area? */
    bool in_bounds(Vec2 p) const;

    /** Resolve against shapes (aircraft, vehicles, ...) only. */
    static Vec2 push_out_of_shapes(const std::vector<PShape>& shapes, Vec2 p, float r);

private:
    struct Grid {
        float cell = 16;
        std::unordered_map<int64_t, std::vector<uint32_t>> map;
        void init(float c) { cell = c; map.clear(); }
        void insert(const float bb[4], uint32_t id);
        void query(Vec2 p, float r, std::vector<uint32_t>& out) const;   // sorted, de-duplicated ids
    };
    struct Footprint { std::vector<Vec2> pts; float bb[4]; float h = 0; };
    struct Road { Vec2 a, b; float hw = 1; bool fast = false; };

    void ensure_index() const;
    void query_footprints(const Grid& g, const std::vector<Footprint>& list, Vec2 p, float r, std::vector<uint32_t>& out) const;

    std::vector<WalkRoom> rooms_;
    std::vector<WalkWall> walls_;
    std::vector<WalkDoor> doors_;
    std::vector<WalkBox> boxes_;
    std::vector<WalkRamp> ramps_;
    std::vector<WalkEntry> entries_;
    std::vector<Footprint> buildings_, terminals_, aprons_;
    std::vector<Road> roads_;
    std::vector<PShape> podiums_;
    struct Pocket { Vec2 pos, dir; float floor_y = 0; };
    std::vector<Pocket> pockets_;
    float bounds_[4] = {-1e9f, -1e9f, 1e9f, 1e9f};

    // lazily built index
    mutable bool dirty_ = true;
    mutable Grid wall_grid_, box_grid_, bld_grid_, term_grid_, apron_grid_, road_grid_;
    mutable std::vector<std::vector<float>> room_bb_;   // per room, per poly: 4 floats flattened
};

} // namespace dfl
