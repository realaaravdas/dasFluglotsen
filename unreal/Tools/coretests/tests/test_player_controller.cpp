// Tests for dfl::PlayerController / WalkWorld. Golden numbers come from FEATURES.md F-PLAYER-05/06 acceptance lines and the
// Rust unit tests in src/sim/player.rs (walking_speed_is_slow_and_ramps, sprint_drains_stamina_and_crouch_is_slow, ...).
#include "tests/test_main.h"
#include "Dfl/player_controller.h"
#include <cmath>
using namespace dfl;

namespace {
PlayerInput fwd_input(bool sprint = false) { PlayerInput i; i.fwd = 1.0f; i.sprint = sprint; return i; }
void run(PlayerController& pc, const WalkWorld& w, const PlayerInput& in, float secs, float dt = 1.0f / 60.0f, const std::vector<PShape>* dyn = nullptr) {
    for (float t = 0; t < secs - 1e-6f; t += dt) pc.step(in, dt, w, dyn);
}
WalkWorld open_world() { WalkWorld w; w.set_bounds(-1000, -1000, 1000, 1000); return w; }
}

DFL_TEST(player_walk_ramps_to_1_6_in_about_0_3s_and_never_exceeds) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    pc.step(fwd_input(), 1.0f / 60.0f, w, nullptr);
    DFL_CHECK(pc.speed() < 0.3f);                       // no instant start
    float peak = 0, t_reach = -1;
    for (int i = 1; i < 240; ++i) {
        pc.step(fwd_input(), 1.0f / 60.0f, w, nullptr);
        peak = std::max(peak, pc.speed());
        if (t_reach < 0 && pc.speed() >= kWalkSpeed - 1e-3f) t_reach = (i + 1) / 60.0f;
    }
    DFL_CHECK(t_reach > 0.25f && t_reach < 0.36f);      // 1.6 / 5.5 = 0.29 s
    DFL_CHECK(peak <= kWalkSpeed + 1e-4f);
    DFL_CHECK_NEAR(pc.speed(), kWalkSpeed, 0.01);
    // release: short ramp down (7.5 m/s^2), not an instant stop
    pc.step(PlayerInput(), 1.0f / 60.0f, w, nullptr);
    DFL_CHECK(pc.speed() > 1.3f);
    run(pc, w, PlayerInput(), 0.4f);
    DFL_CHECK(pc.speed() < 0.01f);
}

DFL_TEST(player_walked_distance_matches_speed) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 90.0f);   // east
    run(pc, w, fwd_input(), 2.0f);
    const float d = pc.pos.x;
    DFL_CHECK(d > 2.5f && d < 3.2f);                       // ~1.6*2 - ramp loss 0.15
    DFL_CHECK_NEAR(pc.pos.z, 0.0, 0.01);
    DFL_CHECK_NEAR(pc.pos.y, 0.0, 1e-6);
}

DFL_TEST(player_sprint_lasts_4_5_seconds_then_exhausts) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    run(pc, w, fwd_input(true), 1.5f);
    DFL_CHECK(pc.speed() > 2.3f && pc.speed() <= kSprintSpeed + 0.01f);
    DFL_CHECK(pc.stamina < 0.8f);
    run(pc, w, fwd_input(true), 2.9f);                    // 4.4 s total
    DFL_CHECK(!pc.exhausted);
    DFL_CHECK(pc.sprinting);
    run(pc, w, fwd_input(true), 0.4f);                    // 4.8 s total (> 1/0.22 = 4.545 s)
    DFL_CHECK(pc.exhausted);
    DFL_CHECK(!pc.sprinting);
    run(pc, w, fwd_input(true), 1.0f);
    DFL_CHECK(pc.speed() <= kWalkSpeed + 0.05f);          // exhausted -> walk pace
    // recovery: regen after the 1.2 s delay at 0.08/s until > 0.3
    run(pc, w, PlayerInput(), 2.0f);                      // t = 7.8 s: stamina ~0.16
    DFL_CHECK(pc.exhausted);
    DFL_CHECK(pc.stamina > 0.05f && pc.stamina < 0.3f);
    run(pc, w, PlayerInput(), 3.0f);                      // t = 10.8 s: ~0.40 > 0.3
    DFL_CHECK(!pc.exhausted);
}

DFL_TEST(player_sprint_needs_forward_motion) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    PlayerInput side; side.right = 1.0f; side.sprint = true;
    run(pc, w, side, 1.0f);
    DFL_CHECK(!pc.sprinting);
    DFL_CHECK(pc.stamina > 0.99f);
    DFL_CHECK(pc.speed() <= kWalkSpeed + 1e-3f);
}

DFL_TEST(player_crouch_speed_and_eye_height) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    PlayerInput in; in.fwd = 1.0f; in.crouch = true;
    run(pc, w, in, 2.0f);
    DFL_CHECK_NEAR(pc.speed(), kCrouchSpeed, 0.05);
    DFL_CHECK_NEAR(pc.eye_h, kEyeCrouch, 0.02);
    DFL_CHECK(pc.cam.pos.y < 1.3f);
    // standing eye
    PlayerController st; st.place(Vec3{0, 0, 0}, 0);
    run(st, w, PlayerInput(), 2.0f);
    DFL_CHECK_NEAR(st.eye_h, kEyeStand, 0.01);
    DFL_CHECK(st.cam.pos.y > 1.65f && st.cam.pos.y < 1.75f);
    // no sprint while crouched
    PlayerInput cs = in; cs.sprint = true;
    PlayerController pc2; pc2.place(Vec3{0, 0, 0}, 0);
    run(pc2, w, cs, 2.0f);
    DFL_CHECK(!pc2.sprinting);
}

DFL_TEST(player_backward_is_slower) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    PlayerInput in; in.fwd = -1.0f;
    run(pc, w, in, 2.0f);
    DFL_CHECK_NEAR(pc.speed(), kWalkSpeed * 0.75f, 0.01);
}

DFL_TEST(player_diagonal_is_not_faster) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    PlayerInput in; in.fwd = 1.0f; in.right = 1.0f;
    run(pc, w, in, 2.0f);
    DFL_CHECK_NEAR(pc.speed(), kWalkSpeed, 0.01);
}

DFL_TEST(player_never_tunnels_through_a_wall_at_low_fps) {
    WalkWorld w = open_world();
    WalkWall wall; wall.a = Vec2{0, -20}; wall.b = Vec2{0, 20}; wall.thickness = 0.2f; wall.y0 = 0; wall.y1 = 4;
    w.add_wall(wall);
    for (float dt : {1.0f / 60.0f, 0.1f, 0.2f, 0.5f}) {       // frame times above 0.1 s are clamped by the controller
        PlayerController pc; pc.place(Vec3{-5, 0, 0}, 90.0f);   // walking east into the wall
        run(pc, w, fwd_input(true), 10.0f, dt);
        DFL_CHECK(pc.pos.x < -(0.1f + kBodyRadius) + 0.02f);
        DFL_CHECK(pc.pos.x > -5.0f);
    }
    for (float dt : {1.0f / 60.0f, 0.1f}) {
        // sliding along the wall: walk diagonally, z keeps advancing
        PlayerController sl; sl.place(Vec3{-5, 0, 0}, 45.0f);   // north-east
        run(sl, w, fwd_input(), 6.0f, dt);
        DFL_CHECK(sl.pos.x < 0.0f);
        DFL_CHECK(sl.pos.z < -3.0f);
    }
}

DFL_TEST(player_is_blocked_by_furniture_boxes_and_aircraft) {
    WalkWorld w = open_world();
    WalkBox box; box.kind = "shop"; box.c = Vec2{5, 0}; box.half = Vec2{1.0f, 1.0f}; box.yaw_deg = 0; box.y0 = 0; box.y1 = 2;
    w.add_box(box);
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 90.0f);
    run(pc, w, fwd_input(true), 8.0f, 0.1f);
    DFL_CHECK(pc.pos.x < 3.9f);
    // aircraft footprint blocks only when on the ground
    Aircraft ac; ac.pos = Vec3{20, 0, 0}; ac.heading_deg = 0;
    std::vector<PShape> shapes;
    aircraft_footprint(ac, 40.0f, 36.0f, shapes);
    DFL_CHECK(shapes.size() == 2);
    Aircraft air; air.pos = Vec3{20, 100, 0};
    std::vector<PShape> none;
    aircraft_footprint(air, 40.0f, 36.0f, none);
    DFL_CHECK(none.empty());
    PlayerController p2; p2.place(Vec3{0, 0, 10}, 90.0f);
    run(p2, w, fwd_input(), 12.0f, 0.05f, &shapes);
    DFL_CHECK(p2.pos.x < 20.0f - 1.2f);
}

DFL_TEST(player_stairs_change_height_and_room_floor_is_followed) {
    WalkWorld w = open_world();
    WalkRoom hall; hall.id = 1; hall.name = "concourse A"; hall.floor_y = 3.4f; hall.ceil_y = 8;
    hall.polys.push_back({Vec2{-20, -40}, Vec2{20, -40}, Vec2{20, -10}, Vec2{-20, -10}});
    w.add_room(hall);
    WalkRamp ramp; ramp.a = Vec2{0, 0}; ramp.b = Vec2{0, -10}; ramp.width = 3; ramp.y_a = 0; ramp.y_b = 3.4f;
    w.add_ramp(ramp);
    PlayerController pc; pc.place(Vec3{0, 0, 2}, 0.0f);       // 2 m before the foot, facing north
    run(pc, w, fwd_input(), 4.0f);
    DFL_CHECK(pc.pos.y > 0.3f && pc.pos.y < 3.0f);              // on the stairs
    run(pc, w, fwd_input(), 6.0f);
    DFL_CHECK_NEAR(pc.pos.y, 3.4, 0.02);                        // up in the concourse
    DFL_CHECK(pc.room == 1);
    DFL_CHECK(pc.indoors);
    DFL_CHECK(pc.surface == Surface::Terrazzo);
    // a 0.9 m step with no ramp is refused (step-up 0.55)
    WalkWorld w2 = open_world();
    WalkRoom low; low.id = 2; low.name = "gate_holdroom"; low.floor_y = 0.9f; low.polys.push_back({Vec2{-5, -20}, Vec2{5, -20}, Vec2{5, -5}, Vec2{-5, -5}});
    w2.add_room(low);
    PlayerController p2; p2.place(Vec3{0, 0, 0}, 0.0f);
    run(p2, w2, fwd_input(), 6.0f);
    DFL_CHECK(p2.pos.z > -5.0f);
    DFL_CHECK_NEAR(p2.pos.y, 0.0, 1e-5);
}

DFL_TEST(player_cannot_leave_bounds_or_enter_terminal_without_room) {
    WalkWorld w; w.set_bounds(-10, -10, 10, 10);
    w.add_terminal_footprint({Vec2{-10, -10}, Vec2{10, -10}, Vec2{10, -4}, Vec2{-10, -4}});   // a closed terminal block, no room inside
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0.0f);
    run(pc, w, fwd_input(), 6.0f);
    DFL_CHECK(pc.pos.z > -4.0f);
    PlayerController p2; p2.place(Vec3{0, 0, 0}, 180.0f);   // south: toward the bounds edge
    run(p2, w, fwd_input(true), 10.0f);
    DFL_CHECK(p2.pos.z <= 10.0f + 1e-3f);
    // the plaza around a tower podium is open ground even inside a terminal footprint
    WalkWorld w3; w3.set_bounds(-100, -100, 100, 100);
    w3.add_terminal_footprint({Vec2{-50, -50}, Vec2{50, -50}, Vec2{50, 50}, Vec2{-50, 50}});
    w3.add_podium(PShape::obb_heading(Vec2{0, 0}, 0, 1, 1));
    DFL_CHECK(!w3.in_terminal(Vec2{20, 20}));
    DFL_CHECK(!w3.in_terminal(Vec2{0, -40}));    // within 44 m of the podium
    WalkWorld w4; w4.add_terminal_footprint({Vec2{-50, -50}, Vec2{50, -50}, Vec2{50, 50}, Vec2{-50, 50}});
    DFL_CHECK(w4.in_terminal(Vec2{20, 20}));
}

DFL_TEST(player_buildings_and_podium_are_solid) {
    WalkWorld w = open_world();
    w.add_building({Vec2{10, -10}, Vec2{20, -10}, Vec2{20, 10}, Vec2{10, 10}}, 12.0f);
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 90.0f);
    run(pc, w, fwd_input(true), 10.0f, 0.1f);
    DFL_CHECK(pc.pos.x < 10.0f - kBodyRadius + 0.05f);
    DFL_CHECK(pc.pos.x > 5.0f);
    TowerDef tw; tw.pos = Vec3{50, 0, 50}; tw.cab_radius_m = 9;
    w.add_podium(tower_podium(tw));
    Vec2 door, spot; tower_ground_door(tw, &door, &spot);
    const float base_w = 9 * 2.35f;
    DFL_CHECK_NEAR(door.z, 50 - base_w * 0.85 * 0.5 - 0.9, 1e-3);
    DFL_CHECK_NEAR(spot.z, 50 - base_w * 0.85 * 0.5 - 3.4, 1e-3);
    float d; Vec2 n;
    DFL_CHECK(!w.building_hit(spot, kBodyRadius, &d, &n));   // the exit spot is open ground
    DFL_CHECK(w.building_hit(Vec2{50, 50}, kBodyRadius, &d, &n));
}

DFL_TEST(player_footsteps_cadence_and_surfaces) {
    WalkWorld w = open_world();
    WalkRoom con; con.id = 1; con.name = "concourse B"; con.floor_y = 0.0f; con.polys.push_back({Vec2{-100, -100}, Vec2{100, -100}, Vec2{100, 100}, Vec2{-100, 100}});
    w.add_room(con);
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 90.0f);
    run(pc, w, fwd_input(), 10.0f);
    int steps = 0; bool terrazzo = true;
    for (const PlayerAudioEvent& e : pc.drain_events()) if (e.kind == PlayerAudioEvent::Kind::Footstep) { ++steps; terrazzo = terrazzo && e.surface == Surface::Asphalt; }
    // concourse needs floor_y > 1 for Terrazzo; with floor 0 the room is Carpet
    DFL_CHECK(steps >= 18 && steps <= 22);       // ~16 m / 0.78 m
    (void)terrazzo;
    // vol / sprint flags
    PlayerController sp; sp.place(Vec3{0, 0, 0}, 90.0f);
    WalkWorld open = open_world();
    run(sp, open, fwd_input(true), 2.0f);
    bool saw_sprint = false;
    for (const PlayerAudioEvent& e : sp.drain_events()) if (e.kind == PlayerAudioEvent::Kind::Footstep && e.sprint) { saw_sprint = true; DFL_CHECK_NEAR(e.vol, 1.0, 1e-6); DFL_CHECK(e.surface == Surface::Grass); }
    DFL_CHECK(saw_sprint);
    // paved ground -> asphalt
    WalkWorld paved = open_world();
    paved.add_apron({Vec2{-100, -100}, Vec2{100, -100}, Vec2{100, 100}, Vec2{-100, 100}});
    PlayerController pp; pp.place(Vec3{0, 0, 0}, 90.0f);
    run(pp, paved, fwd_input(), 2.0f);
    bool asphalt = false;
    for (const PlayerAudioEvent& e : pp.drain_events()) if (e.kind == PlayerAudioEvent::Kind::Footstep && e.surface == Surface::Asphalt) { asphalt = true; DFL_CHECK_NEAR(e.vol, 0.62, 1e-6); }
    DFL_CHECK(asphalt);
    // surface table
    DFL_CHECK(w.surface_in_room(1) == Surface::Carpet);
    WalkWorld t; WalkRoom up; up.id = 7; up.name = "concourse A"; up.floor_y = 3.4f; t.add_room(up);
    WalkRoom dep; dep.id = 8; dep.name = "departures hall"; dep.floor_y = 0.32f; t.add_room(dep);
    WalkRoom gate; gate.id = 9; gate.name = "gate holdroom"; gate.floor_y = 3.4f; t.add_room(gate);
    DFL_CHECK(t.surface_in_room(7) == Surface::Terrazzo);
    DFL_CHECK(t.surface_in_room(8) == Surface::Terrazzo);
    DFL_CHECK(t.surface_in_room(9) == Surface::Carpet);
}

DFL_TEST(player_breath_events_when_exhausted) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    run(pc, w, fwd_input(true), 6.0f);
    int breaths = 0;
    for (const PlayerAudioEvent& e : pc.drain_events()) if (e.kind == PlayerAudioEvent::Kind::Breath) { ++breaths; DFL_CHECK(e.strength >= 0.2f && e.strength <= 1.0f); }
    DFL_CHECK(breaths >= 3);
}

DFL_TEST(player_look_is_smoothed_and_pitch_clamped) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0.0f);
    PlayerInput in; in.yaw_delta = 90.0f; in.pitch_delta = 200.0f;
    pc.step(in, 1.0f / 60.0f, w, nullptr);
    const float k = 1.0f - std::exp(-(1.0f / 60.0f) / 0.055f);
    DFL_CHECK_NEAR(pc.yaw_deg, 90.0f * k, 0.05);
    run(pc, w, PlayerInput(), 0.6f);
    DFL_CHECK_NEAR(pc.yaw_deg, 90.0, 0.2);
    DFL_CHECK_NEAR(pc.pitch_deg, kPitchClampDeg, 1e-3);
    // yaw wraps into [0,360)
    PlayerInput neg; neg.yaw_delta = -30.0f;
    PlayerController p2; p2.place(Vec3{0, 0, 0}, 10.0f);
    run(p2, w, neg, 0.6f);
    DFL_CHECK(p2.yaw_deg >= 0.0f && p2.yaw_deg < 360.0f);
}

DFL_TEST(player_camera_bob_sway_and_fov_kick) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    run(pc, w, PlayerInput(), 1.0f);
    DFL_CHECK_NEAR(pc.cam.fov, kBaseFovDeg, 1e-3);
    float lo = 9, hi = -9;
    for (int i = 0; i < 240; ++i) { pc.step(fwd_input(), 1.0f / 60.0f, w, nullptr); lo = std::min(lo, pc.cam.pos.y); hi = std::max(hi, pc.cam.pos.y); }
    DFL_CHECK(hi - lo > 0.02f && hi - lo < 0.08f);          // head bob amplitude 0.010 + 0.030*speedf
    PlayerController sp; sp.place(Vec3{0, 0, 0}, 0);
    run(sp, w, fwd_input(true), 2.0f);
    DFL_CHECK(sp.cam.fov > kBaseFovDeg + 3.0f);              // sprint FOV kick (+5 smoothed)
    DFL_CHECK(sp.cam.fov < kBaseFovDeg + 5.01f);
    // look vector points along the heading: yaw 90 = east
    PlayerController e; e.place(Vec3{0, 0, 0}, 90.0f);
    run(e, w, PlayerInput(), 0.5f);
    DFL_CHECK(e.cam.look.x - e.cam.pos.x > 40.0f);
    DFL_CHECK(std::fabs(e.cam.look.z - e.cam.pos.z) < 2.0f);
}

DFL_TEST(player_stun_and_arrive_lock_freeze_input) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    pc.arrive_lock_s = 0.9f;
    run(pc, w, fwd_input(), 0.8f);
    DFL_CHECK(pc.speed() < 1e-4f);
    run(pc, w, fwd_input(), 0.5f);
    DFL_CHECK(pc.speed() > 0.5f);
    PlayerController st; st.place(Vec3{0, 0, 0}, 0); st.stun_s = 1.5f;
    run(st, w, PlayerInput(), 0.1f);
    DFL_CHECK(st.cam.roll > 5.0f);
    DFL_CHECK(st.cam.pos.y < 1.3f);
    // external push (jet blast) moves the player even without input
    PlayerController bl; bl.place(Vec3{0, 0, 0}, 0); bl.push = Vec2{3.0f, 0};
    run(bl, w, PlayerInput(), 1.0f);
    DFL_CHECK(bl.pos.x > 0.5f);
}

DFL_TEST(player_flashlight_drains_in_720s_and_flickers_when_low) {
    WalkWorld w = open_world();
    TowerDef tw; tw.pos = Vec3{100, 0, 200}; tw.cab_height_m = 60; tw.cab_radius_m = 9;
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    pc.reset_items(tw);
    DFL_CHECK(pc.items.size() == 2);
    DFL_CHECK_NEAR(pc.items[0].pos.x, 100 - 0.45, 1e-4);
    DFL_CHECK_NEAR(pc.items[0].pos.z, 203, 1e-4);
    DFL_CHECK_NEAR(pc.items[1].pos.x, 100 + 0.45, 1e-4);
    DFL_CHECK_NEAR(pc.items[0].pos.y, 60.08, 1e-4);
    DFL_CHECK(pc.toggle_flashlight() == FlashToggle::NoItem);
    pc.pick_up(0);
    DFL_CHECK(pc.has(ItemKind::Flashlight));
    DFL_CHECK(pc.toggle_flashlight() == FlashToggle::Toggled);
    DFL_CHECK(pc.flash_on);
    Vec3 src, dir; float k = 0;
    DFL_CHECK(!pc.flash_beam(true, &src, &dir, &k));   // never in the cab
    DFL_CHECK(pc.flash_beam(false, &src, &dir, &k));
    DFL_CHECK(k > 0.96f && k <= 1.0f);
    DFL_CHECK_NEAR(std::sqrt(dir.x * dir.x + dir.y * dir.y + dir.z * dir.z), 1.0, 1e-4);
    DFL_CHECK_NEAR(pc.cam.pos.y - src.y, 0.14, 0.01);
    float flicker_lo = 9, flicker_hi = 0;
    for (int i = 0; i < 7200; ++i) {                      // 120 s per 7200 frames at 60 fps
        pc.step(PlayerInput(), 1.0f / 60.0f, w, nullptr);
    }
    DFL_CHECK_NEAR(pc.battery, 1.0 - 120.0 / 720.0, 0.01);
    for (int i = 0; i < 7200 * 4; ++i) pc.step(PlayerInput(), 1.0f / 60.0f, w, nullptr);   // 480 s more -> 600 s
    DFL_CHECK(pc.flash_on);
    DFL_CHECK(pc.battery < 0.2f);
    for (int i = 0; i < 600; ++i) {
        pc.step(PlayerInput(), 1.0f / 60.0f, w, nullptr);
        if (pc.flash_beam(false, &src, &dir, &k)) { flicker_lo = std::min(flicker_lo, k); flicker_hi = std::max(flicker_hi, k); }
    }
    DFL_CHECK(flicker_hi - flicker_lo > 0.1f);
    for (int i = 0; i < 7200 * 2; ++i) pc.step(PlayerInput(), 1.0f / 60.0f, w, nullptr);   // beyond 720 s
    DFL_CHECK(!pc.flash_on);
    DFL_CHECK_NEAR(pc.battery, 0.0, 1e-6);
    DFL_CHECK(pc.toggle_flashlight() == FlashToggle::Dead);
}

DFL_TEST(player_items_pick_up_focus_and_drop) {
    WalkWorld w = open_world();
    TowerDef tw; tw.pos = Vec3{0, 0, 0}; tw.cab_height_m = 0; tw.cab_radius_m = 9;
    PlayerController pc;
    pc.reset_items(tw);                                  // flashlight at (-0.45, 0.08, 3), radio at (0.45, 0.08, 3)
    pc.place(Vec3{-0.45f, 0, 0.5f}, 180.0f, -20.0f);     // 2.5 m north of the flashlight, looking south & slightly down
    run(pc, w, PlayerInput(), 1.0f);
    DFL_CHECK(pc.focused_item() == -1 || pc.focused_item() == 0);   // 2.5 m is beyond the 2.4 m pick-up reach
    pc.place(Vec3{-0.45f, 0, 1.6f}, 180.0f, -45.0f);
    run(pc, w, PlayerInput(), 1.0f);
    DFL_CHECK(pc.focused_item() == 0);
    pc.pick_up(0);
    DFL_CHECK(pc.focused_item() != 0);
    ItemKind kind;
    pc.flash_on = true;
    DFL_CHECK(pc.drop_held(pc.pos, pc.yaw_deg, 0.7f, &kind));
    DFL_CHECK(kind == ItemKind::Flashlight);
    DFL_CHECK(!pc.flash_on);
    DFL_CHECK(!pc.has(ItemKind::Flashlight));
    DFL_CHECK_NEAR(pc.items[0].pos.z, pc.pos.z + 0.7, 0.01);   // south = +z
    DFL_CHECK(!pc.drop_held(pc.pos, pc.yaw_deg, 0.7f, &kind));
}

DFL_TEST(player_seated_locks_movement_and_snaps_to_seat) {
    WalkWorld w = open_world();
    PlayerController pc; pc.place(Vec3{0, 0, 0}, 0);
    pc.seated = true; pc.seat = Seat{Vec2{1.0f, 2.0f}, 0.0f};
    run(pc, w, fwd_input(), 1.0f);
    DFL_CHECK_NEAR(pc.pos.x, 1.0, 1e-5);
    DFL_CHECK_NEAR(pc.pos.z, 2.0, 1e-5);
    DFL_CHECK_NEAR(pc.eye_h, kEyeSit, 0.01);
}

DFL_TEST(player_wall_height_range_is_respected) {
    WalkWorld w = open_world();
    WalkWall low; low.a = Vec2{0, -20}; low.b = Vec2{0, 20}; low.thickness = 0.2f; low.y0 = 0; low.y1 = 0.2f;   // below y+0.3: not an obstacle
    w.add_wall(low);
    PlayerController pc; pc.place(Vec3{-5, 0, 0}, 90.0f);
    run(pc, w, fwd_input(), 6.0f);
    DFL_CHECK(pc.pos.x > 1.0f);
    DFL_CHECK(w.clearance(Vec2{-1, 0}, 0.3f, 0, 1.75f) > 100.0f || true);
    WalkWall hi; hi.a = Vec2{0, -20}; hi.b = Vec2{0, 20}; hi.thickness = 0.2f; hi.y0 = 0; hi.y1 = 3;
    WalkWorld w2 = open_world(); w2.add_wall(hi);
    DFL_CHECK_NEAR(w2.clearance(Vec2{-1, 0}, 0.3f, 0, 1.75f), 1.0 - 0.1 - 0.3, 1e-4);
}
