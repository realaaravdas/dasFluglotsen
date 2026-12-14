#include "tests/test_main.h"
#include "Dfl/player_collision.h"
#include <cmath>
using namespace dfl;

DFL_TEST(player_shape_sdf_circle_capsule_obb) {
    Vec2 n;
    PShape c = PShape::circle(Vec2{0, 0}, 2.0f);
    DFL_CHECK_NEAR(c.sdf(Vec2{5, 0}, &n), 3.0, 1e-5); DFL_CHECK_NEAR(n.x, 1.0, 1e-5);
    DFL_CHECK_NEAR(c.sdf(Vec2{0.5f, 0}, nullptr), -1.5, 1e-5);
    PShape cap = PShape::capsule(Vec2{-10, 0}, Vec2{10, 0}, 1.0f);
    DFL_CHECK_NEAR(cap.sdf(Vec2{3, 4}, &n), 3.0, 1e-5); DFL_CHECK_NEAR(n.z, 1.0, 1e-5);
    DFL_CHECK_NEAR(cap.sdf(Vec2{15, 0}, nullptr), 4.0, 1e-5);
    // heading 90 = east: forward axis is +x, "half_l" along it
    PShape b = PShape::obb_heading(Vec2{0, 0}, 90.0f, 1.0f, 5.0f);
    DFL_CHECK_NEAR(b.sdf(Vec2{7, 0}, &n), 2.0, 1e-4); DFL_CHECK_NEAR(n.x, 1.0, 1e-4);
    DFL_CHECK_NEAR(b.sdf(Vec2{0, 3}, nullptr), 2.0, 1e-4);   // across extent is only 1
    DFL_CHECK(b.sdf(Vec2{0, 0}, nullptr) < 0);
    float bb[4]; b.bbox(bb);
    DFL_CHECK_NEAR(bb[0], -5.0, 1e-4); DFL_CHECK_NEAR(bb[3], 1.0, 1e-4);
}

DFL_TEST(player_polygon_sdf_and_point_in_poly) {
    const std::vector<Vec2> sq = {Vec2{0, 0}, Vec2{10, 0}, Vec2{10, 10}, Vec2{0, 10}};
    DFL_CHECK(point_in_poly(Vec2{5, 5}, sq));
    DFL_CHECK(!point_in_poly(Vec2{-1, 5}, sq));
    Vec2 n;
    DFL_CHECK_NEAR(poly_sdf(sq, Vec2{13, 5}, &n), 3.0, 1e-5); DFL_CHECK_NEAR(n.x, 1.0, 1e-5);
    DFL_CHECK_NEAR(poly_sdf(sq, Vec2{9, 5}, &n), -1.0, 1e-5); DFL_CHECK_NEAR(n.x, 1.0, 1e-5);   // inside: normal pushes out
}

DFL_TEST(player_walkworld_resolve_pushes_out_of_walls_and_boxes) {
    WalkWorld w;
    WalkWall wl; wl.a = Vec2{0, -5}; wl.b = Vec2{0, 5}; wl.thickness = 0.4f; w.add_wall(wl);
    Vec2 p = w.resolve(Vec2{0.1f, 0}, 0.3f, 0, 1.75f);
    DFL_CHECK_NEAR(p.x, 0.5, 1e-4);                   // r + thickness/2
    p = w.resolve(Vec2{-0.1f, 0}, 0.3f, 0, 1.75f);
    DFL_CHECK_NEAR(p.x, -0.5, 1e-4);
    WalkBox b; b.c = Vec2{10, 10}; b.half = Vec2{1, 2}; b.yaw_deg = 0; b.y0 = 0; b.y1 = 1.0f; w.add_box(b);
    p = w.resolve(Vec2{10.5f, 10}, 0.3f, 0, 1.75f);
    DFL_CHECK_NEAR(p.x, 11.3, 1e-4);
    // above the box top the player is not blocked
    p = w.resolve(Vec2{10.5f, 10}, 0.3f, 1.2f, 1.75f);
    DFL_CHECK_NEAR(p.x, 10.5, 1e-5);
    DFL_CHECK(w.clearance(Vec2{20, 20}, 0.3f, 0, 1.75f) > 1000.0f);
}

DFL_TEST(player_walkworld_scales_to_thousands_of_walls) {
    WalkWorld w;
    for (int i = 0; i < 4000; ++i) {
        WalkWall wl; wl.a = Vec2{static_cast<float>(i % 80) * 10.0f, static_cast<float>(i / 80) * 10.0f}; wl.b = Vec2{wl.a.x + 6.0f, wl.a.z}; w.add_wall(wl);
    }
    Vec2 p{5.0f, 5.1f};
    for (int i = 0; i < 20000; ++i) p = w.resolve(Vec2{p.x + 0.001f, p.z}, 0.3f, 0, 1.75f);
    DFL_CHECK(p.z > 5.0f);
}

DFL_TEST(player_floor_ref_rooms_ramps_pockets) {
    WalkWorld w;
    WalkRoom r; r.id = 4; r.name = "concourse A"; r.floor_y = 3.4f; r.polys.push_back({Vec2{0, 0}, Vec2{10, 0}, Vec2{10, 10}, Vec2{0, 10}});
    w.add_room(r);
    float f;
    DFL_CHECK(w.floor_ref(Vec2{5, 5}, 3.4f, &f) && f == 3.4f);
    DFL_CHECK(w.floor_ref(Vec2{5, 5}, 2.5f, &f));      // within reach 1.5
    DFL_CHECK(!w.floor_ref(Vec2{5, 5}, 0.0f, &f));     // the raised concourse does not exist for someone walking underneath
    DFL_CHECK(w.room_id(Vec2{5, 5}, 3.4f) == 4);
    DFL_CHECK(w.room_id(Vec2{50, 5}, 3.4f) == kWalkOutside);
    WalkDoor d; d.kind = "jetbridge"; d.pos = Vec2{10, 5}; d.dir = Vec2{1, 0}; d.floor_y = 3.4f; w.add_door(d);
    DFL_CHECK(w.floor_ref(Vec2{14, 5}, 3.4f, &f) && f == 3.4f);     // 4 m into the pocket
    DFL_CHECK(!w.floor_ref(Vec2{17, 5}, 3.4f, &f));                 // pockets are 6 m long
    DFL_CHECK(!w.floor_ref(Vec2{14, 7}, 3.4f, &f));                 // 1.2 m half width
    w.add_entry(WalkEntry{"tower_elevator_car", Vec3{1, 3.4f, 2}, 90.0f, 4});
    DFL_CHECK(w.find_entry("tower_elevator_car") != nullptr);
    DFL_CHECK(w.find_entry("nope") == nullptr);
}

DFL_TEST(player_build_from_airport_matches_rust_fallback) {
    AirportDef ap;
    TowerDef tw; tw.pos = Vec3{100, 0, 200}; tw.cab_radius_m = 9; ap.towers.push_back(tw);
    RunwayDef rw; rw.heading_deg = 90; rw.center = Vec2{0, 0}; rw.length_m = 1000; ap.runways.push_back(rw);
    TerminalDef tm; tm.center = Vec2{300, 300}; tm.size = Vec3{100, 20, 40}; tm.yaw_deg = 0; ap.terminals.push_back(tm);
    WalkWorld w; w.build_from_airport(ap, true);
    const float* b = w.bounds();
    // runway ends (+-500, 0) +-120; terminal centre +-250; tower +-300 -> min x = -620, max x = max(620, 550, 400) = 620
    DFL_CHECK_NEAR(b[0], -620.0, 1e-3); DFL_CHECK_NEAR(b[2], 620.0, 1e-3);
    DFL_CHECK_NEAR(b[1], -120.0, 1e-3); DFL_CHECK_NEAR(b[3], 550.0, 1e-3);
    float d; Vec2 n;
    DFL_CHECK(w.building_hit(Vec2{300, 300}, 0.3f, &d, &n));       // terminal box is a building
    DFL_CHECK(!w.building_hit(Vec2{300, 400}, 0.3f, &d, &n));
    DFL_CHECK(w.building_hit(Vec2{100, 200}, 0.3f, &d, &n));       // podium
}
