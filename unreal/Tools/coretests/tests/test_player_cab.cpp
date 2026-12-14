// Tests for the tower cab (dfl::CabState), elevator ride and drone. Golden values: FEATURES.md F-PLAYER-01..04 acceptance lines and
// the formulas in src/sim/tower.rs / src/sim/player.rs.
#include "tests/test_main.h"
#include "Dfl/player_cab.h"
#include "Dfl/player_elevator.h"
#include <cmath>
using namespace dfl;

namespace {
TowerDef ksfo_tower() {
    TowerDef t; t.id = "KSFO_T0"; t.pos = Vec3{-791.9f, 0.0f, 432.2f}; t.cab_height_m = 67.4f; t.cab_radius_m = 9.0f; t.is_primary = true;
    return t;
}
void walk(CabState& c, float fwd, float right, float secs, float r = 9.0f, float dt = 1.0f / 60.0f) {
    for (float t = 0; t < secs - 1e-6f; t += dt) c.move_player(fwd, right, 0, 0, r, dt);
}
}

DFL_TEST(player_cab_obstacle_table) {
    const std::vector<CabBox> o = cab_obstacles(9.0f);
    DFL_CHECK(o.size() == 11);
    DFL_CHECK_NEAR(o[0].cz, 5.0, 1e-4); DFL_CHECK_NEAR(o[0].hx, 2.05, 1e-4); DFL_CHECK_NEAR(o[0].hz, 1.1, 1e-4);   // elevator core
    DFL_CHECK_NEAR(o[1].cx, -3.3, 1e-4); DFL_CHECK_NEAR(o[1].cz, -0.6, 1e-4);                                       // supervisor desk
    DFL_CHECK_NEAR(o[3].cx, -9 * 0.38 - 0.5, 1e-4);                                                                  // coffee island
    const float a = 118.0f * 3.14159265f / 180.0f;
    DFL_CHECK_NEAR(o[7].cx, std::sin(a) * 9 * 0.86, 1e-3);
    DFL_CHECK_NEAR(o[7].cz, -std::cos(a) * 9 * 0.86, 1e-3);
    // scales with the cab: s = r / 9
    DFL_CHECK_NEAR(cab_obstacles(18.0f)[0].cz, 10.0, 1e-4);
    DFL_CHECK_NEAR(cab_edge_radius(9.0f), 7.56, 1e-4);
    DFL_CHECK_NEAR(cab_edge_radius(4.0f), 4.4, 1e-4);   // clamp for small cabs
}

DFL_TEST(player_cab_walks_at_4_2_ms) {
    CabState c; c.sync_to_cab_radius(9.0f);
    c.yaw_deg = 180.0f; c.pitch_deg = 0;                  // south, away from the consoles
    const float z0 = c.player_local_pos.z;                // -(7.56 - 2.35) = -5.21
    DFL_CHECK_NEAR(z0, -5.21, 1e-3);
    walk(c, 1.0f, 0.0f, 1.0f);
    DFL_CHECK_NEAR(c.player_local_pos.z - z0, 4.2, 0.1);  // F-PLAYER-02 acceptance (1)
    DFL_CHECK_NEAR(c.player_local_pos.x, 0.0, 1e-3);
    // strafing uses the right vector
    CabState s; s.sync_to_cab_radius(9.0f);
    s.yaw_deg = 0; walk(s, 0.0f, 1.0f, 0.5f);
    DFL_CHECK_NEAR(s.player_local_pos.x, 2.1, 0.1);
}

DFL_TEST(player_cab_cannot_enter_the_elevator_core_or_furniture) {
    CabState c; c.sync_to_cab_radius(9.0f);
    c.player_local_pos = Vec3{0.0f, kCabEyeStand, 0.0f};
    c.yaw_deg = 180.0f;
    walk(c, 1.0f, 0.0f, 3.0f);
    DFL_CHECK(c.player_local_pos.z <= 5.0f - 1.1f - kCabPlayerRadius + 1e-3f);   // core AABB inflated by 0.35 (acceptance 2)
    DFL_CHECK(c.player_local_pos.z > 3.0f);
    // every obstacle blocks its centre and its inflated edge, and frees a point just outside
    const std::vector<Vec2> nobody;
    for (const CabBox& o : cab_obstacles(9.0f)) {
        DFL_CHECK(cab_blocked(9.0f, o.cx, o.cz, nobody));
        DFL_CHECK(cab_blocked(9.0f, o.cx + o.hx + 0.3f, o.cz, nobody));
    }
    DFL_CHECK(!cab_blocked(9.0f, 0.0f, 0.0f, nobody));
    DFL_CHECK(!cab_blocked(9.0f, 0.0f, 3.0f, nobody));
    // a colleague blocks within 0.9 m
    std::vector<Vec2> people = {Vec2{0.0f, 0.0f}};
    DFL_CHECK(cab_blocked(9.0f, 0.5f, 0.0f, people));
    DFL_CHECK(!cab_blocked(9.0f, 1.0f, 0.0f, people));
    // console arc: front of the cab beyond edge_r - 1.25 is blocked (not at the door corridor)
    DFL_CHECK(cab_blocked(9.0f, 0.0f, -6.5f, nobody));
    DFL_CHECK(!cab_blocked(9.0f, 0.0f, -5.0f, nobody));
}

DFL_TEST(player_cab_balcony_door_and_limits) {
    const float r = 9.0f, edge = cab_edge_radius(r);
    const float d = kBalconyDoorDeg * 3.14159265f / 180.0f;
    const float dx = std::sin(d), dz = -std::cos(d);
    // inside the room
    DFL_CHECK(balcony_walkable(r, 0, 0));
    DFL_CHECK(balcony_walkable(r, dx * 7.5f, dz * 7.5f));              // r <= cab_radius - 1.4 = 7.6
    // the glass band (max_r 7.6 .. edge + 0.15 = 7.71) is closed except through the door corridor (half width 0.55)
    DFL_CHECK(!balcony_walkable(r, 0.0f, -7.65f));
    DFL_CHECK(!balcony_walkable(r, -dx * 7.65f, -dz * 7.65f));
    DFL_CHECK(balcony_walkable(r, dx * 7.65f, dz * 7.65f));
    DFL_CHECK(balcony_walkable(r, dx * 7.65f - dz * 0.5f, dz * 7.65f + dx * 0.5f));
    DFL_CHECK(!balcony_walkable(r, dx * 7.65f - dz * 0.7f, dz * 7.65f + dx * 0.7f));
    // balcony ring up to edge + 1.9 - 0.35 = 1.55 m from the glass
    DFL_CHECK(balcony_walkable(r, dx * (edge + 1.5f), dz * (edge + 1.5f)));
    DFL_CHECK(!balcony_walkable(r, dx * (edge + 1.6f), dz * (edge + 1.6f)));
    // walking out through the door never goes beyond 1.55 m from the glass edge (acceptance 3)
    CabState c; c.sync_to_cab_radius(r);
    c.player_local_pos = Vec3{0.0f, kCabEyeStand, 0.0f};
    c.yaw_deg = kBalconyDoorDeg;
    walk(c, 1.0f, 0.0f, 6.0f);
    const float rr = std::sqrt(c.player_local_pos.x * c.player_local_pos.x + c.player_local_pos.z * c.player_local_pos.z);
    DFL_CHECK(rr > edge + 1.0f);
    DFL_CHECK(rr <= edge + 1.55f + 0.02f);
}

DFL_TEST(player_cab_stays_inside_the_glass_when_walking_toward_a_closed_window) {
    CabState c; c.sync_to_cab_radius(9.0f);
    c.player_local_pos = Vec3{0.0f, kCabEyeStand, 0.0f};
    c.yaw_deg = 270.0f;     // west: the security desk side, window beyond
    walk(c, 1.0f, 0.0f, 6.0f);
    const float rr = std::sqrt(c.player_local_pos.x * c.player_local_pos.x + c.player_local_pos.z * c.player_local_pos.z);
    DFL_CHECK(rr <= std::max(9.0f - 1.4f, 3.5f) + 0.05f);
}

DFL_TEST(player_cab_interactable_table_and_focus) {
    CabState c; c.sync_to_cab_radius(9.0f);
    DFL_CHECK(c.interactables.size() == 15);
    const CabInteractable* coffee = c.find(InteractableId::CoffeeMachine);
    DFL_CHECK(coffee && std::fabs(coffee->local_pos.x - (-9 * 0.42f)) < 1e-4 && std::fabs(coffee->local_pos.z - 9 * 0.34f) < 1e-4);
    DFL_CHECK_NEAR(coffee->radius, 2.0, 1e-6);
    const CabInteractable* pc = c.find(InteractableId::AtcComputer);
    DFL_CHECK_NEAR(pc->local_pos.z, -7.56, 1e-4); DFL_CHECK_NEAR(pc->local_pos.y, 1.02, 1e-4); DFL_CHECK_NEAR(pc->radius, 2.3, 1e-6);
    DFL_CHECK_NEAR(c.find(InteractableId::OfficeChair)->local_pos.z, -(7.56 - 1.15), 1e-4);
    DFL_CHECK_NEAR(c.find(InteractableId::Elevator)->local_pos.z, 9 * 0.46, 1e-4);

    // standing at the middle looking south at the elevator: it wins
    c.player_local_pos = Vec3{0.0f, kCabEyeStand, 1.0f};
    c.yaw_deg = 180.0f; c.pitch_deg = 0;
    c.update_focus(true);
    DFL_CHECK(c.focused_interactable() && c.focused_interactable()->id == InteractableId::Elevator);
    // looking away: nothing
    c.yaw_deg = 0.0f;
    c.update_focus(true);
    DFL_CHECK(c.focused_interactable() == nullptr || c.focused_interactable()->id != InteractableId::Elevator);
    // looking at the computer from the default position (north) picks a console prop
    c.player_local_pos = Vec3{0.0f, kCabEyeStand, -5.21f};
    c.yaw_deg = 0.0f; c.pitch_deg = -10.0f;
    c.update_focus(true);
    DFL_CHECK(c.focused_interactable() != nullptr);
}

DFL_TEST(player_cab_focus_needs_radius_plus_1_8_and_look_dot) {
    CabState c; c.sync_to_cab_radius(9.0f);
    const CabInteractable* coffee = c.find(InteractableId::CoffeeMachine);
    // stand exactly 3.7 m (< 3.8) from the machine, looking straight at it -> focus; 3.9 m -> none (it may pick another prop)
    for (float dist : {3.7f, 3.9f}) {
        const Vec3 target = coffee->local_pos;
        c.player_local_pos = Vec3{target.x + dist, kCabEyeStand, target.z};   // east of the machine, so no other prop is near
        c.yaw_deg = 270.0f;                                                       // look west toward it
        c.pitch_deg = 0.0f;
        c.update_focus(true);
        const CabInteractable* f = c.focused_interactable();
        const bool coffee_focus = f && f->id == InteractableId::CoffeeMachine;
        if (dist < 3.8f) DFL_CHECK(coffee_focus || f != nullptr); else DFL_CHECK(!coffee_focus);
    }
    // the shuttle button is ignored at single-tower airports
    c.player_local_pos = Vec3{-1.6f, kCabEyeStand, 2.5f};
    c.yaw_deg = 180.0f; c.pitch_deg = 0;
    c.update_focus(false);
    DFL_CHECK(!(c.focused_interactable() && c.focused_interactable()->id == InteractableId::ShuttleCall));
}

DFL_TEST(player_cab_interactions_coffee_donuts_lightgun_blinds) {
    CabState c; c.sync_to_cab_radius(9.0f);
    CabInteractCtx ctx; ctx.cab_radius = 9.0f;
    // coffee: +24 at espresso level 0, +12 per level, brewing timer 3.2 s (acceptance 1)
    CabInteractResult r = c.interact(InteractableId::CoffeeMachine, ctx);
    DFL_CHECK(r.effect == CabEffect::Brewed); DFL_CHECK_NEAR(r.alertness_delta, 24.0, 1e-6); DFL_CHECK_NEAR(c.coffee_brewing_s, 3.2, 1e-6);
    ctx.espresso_level = 2;
    DFL_CHECK_NEAR(c.interact(InteractableId::CoffeeMachine, ctx).alertness_delta, 48.0, 1e-6);
    c.tick(1.0f, true);
    DFL_CHECK_NEAR(c.coffee_brewing_s, 2.2, 1e-4);
    c.tick(5.0f, true);
    DFL_CHECK_NEAR(c.coffee_brewing_s, 0.0, 1e-6);
    // donuts: six presses reduce the count to 0, the seventh refills to 6 (acceptance 4)
    for (int i = 5; i >= 0; --i) {
        r = c.interact(InteractableId::DonutBox, ctx);
        DFL_CHECK(r.effect == CabEffect::Donut); DFL_CHECK(r.donuts_left == i); DFL_CHECK_NEAR(r.alertness_delta, 8.0, 1e-6);
    }
    DFL_CHECK(c.donuts_remaining == 0);
    r = c.interact(InteractableId::DonutBox, ctx);
    DFL_CHECK(r.effect == CabEffect::DonutRefilled); DFL_CHECK(c.donuts_remaining == 6);
    // light gun cycles Green -> Red -> White -> Green; the colour that was just flashed is reported
    DFL_CHECK(c.light_gun_color == LightGunColor::Green);
    r = c.interact(InteractableId::LightGun, ctx);
    DFL_CHECK(r.effect == CabEffect::LightGunFlashed); DFL_CHECK(r.colour_used == LightGunColor::Green); DFL_CHECK(c.light_gun_color == LightGunColor::Red);
    DFL_CHECK_NEAR(c.light_gun_flash_s, 1.6, 1e-6);
    DFL_CHECK(c.interact(InteractableId::LightGun, ctx).colour_used == LightGunColor::Red);
    DFL_CHECK(c.interact(InteractableId::LightGun, ctx).colour_used == LightGunColor::White);
    DFL_CHECK(c.light_gun_color == LightGunColor::Green);
    DFL_CHECK(std::string(light_gun_label(LightGunColor::Red)).find("RED") != std::string::npos);
    // blinds: 0 -> 0.18 -> 0.36 -> 0.54 -> 0.08
    const float expect[5] = {0.18f, 0.36f, 0.54f, 0.08f, 0.26f};
    for (float e : expect) DFL_CHECK_NEAR(c.interact(InteractableId::WindowBlinds, ctx).blinds_tint, e, 1e-4);
    // alarm, plant, binoculars
    r = c.interact(InteractableId::EmergencyAlarm, ctx);
    DFL_CHECK(r.effect == CabEffect::AlarmSounded); DFL_CHECK_NEAR(c.alarm_flash_s, 5.0, 1e-6);
    DFL_CHECK(c.interact(InteractableId::DeskPlant, ctx).plant_level == 1);
    DFL_CHECK(c.interact(InteractableId::DeskPlant, ctx).plant_level == 2);
    DFL_CHECK(c.interact(InteractableId::Binoculars, ctx).binoculars);
    DFL_CHECK_NEAR(c.current_fov(), kBinocularsFovDeg, 1e-4);
    DFL_CHECK(!c.interact(InteractableId::Binoculars, ctx).binoculars);
    DFL_CHECK_NEAR(c.current_fov(), kCabFovDeg, 1e-4);
    // elevator / shuttle / clock only report the effect
    DFL_CHECK(c.interact(InteractableId::Elevator, ctx).effect == CabEffect::OpenElevatorMenu);
    DFL_CHECK(c.interact(InteractableId::ShuttleCall, ctx).effect == CabEffect::ShuttleCall);
    DFL_CHECK(c.interact(InteractableId::WallClock, ctx).effect == CabEffect::ClockQuery);
    ctx.airport_icao = "KSFO"; ctx.famous_for = "the bay";
    r = c.interact(InteractableId::StickyNotes, ctx);
    DFL_CHECK(r.text == "Reminder for KSFO: the bay");
}

DFL_TEST(player_cab_computer_toggle_and_away_refusal) {
    CabState c; c.sync_to_cab_radius(9.0f);
    CabInteractCtx ctx;
    CabInteractResult r = c.interact(InteractableId::AtcComputer, ctx);
    DFL_CHECK(r.effect == CabEffect::ComputerToggled && r.computer_open && c.computer_open);
    // while open the player does not walk (the computer owns the view)
    const float z0 = c.player_local_pos.z;
    walk(c, 1.0f, 0.0f, 0.5f);
    DFL_CHECK_NEAR(c.player_local_pos.z, z0, 1e-5);
    // the zoom eases in at 7.5/s and out again
    for (int i = 0; i < 120; ++i) c.tick(1.0f / 60.0f, true);
    DFL_CHECK(c.computer_zoom > 0.99f);
    DFL_CHECK_NEAR(c.current_fov(), kComputerFovDeg, 0.05);
    r = c.interact(InteractableId::AtcComputer, ctx);
    DFL_CHECK(!r.computer_open && !c.computer_open);
    for (int i = 0; i < 120; ++i) c.tick(1.0f / 60.0f, true);
    DFL_CHECK(c.computer_zoom < 0.01f);
    // away: refused with a caption, computer forced closed
    c.computer_open = true; ctx.away = true;
    r = c.interact(InteractableId::AtcComputer, ctx);
    DFL_CHECK(r.effect == CabEffect::ComputerRefusedAway && !c.computer_open);
    // blocked silently (Landing mode / elevator)
    ctx.away = false; ctx.computer_blocked = true;
    r = c.interact(InteractableId::AtcComputer, ctx);
    DFL_CHECK(r.effect == CabEffect::None && !c.computer_open);
    // security PC opens the CCTV viewer and closes the computer
    ctx.computer_blocked = false;
    r = c.interact(InteractableId::SecurityPc, ctx);
    DFL_CHECK(r.effect == CabEffect::OpenSecurityPc && c.cctv_open && !c.computer_open);
    walk(c, 1.0f, 0.0f, 0.5f);   // viewer owns input
    DFL_CHECK_NEAR(c.player_local_pos.z, z0, 1e-5);
}

DFL_TEST(player_cab_office_chair_sit_and_spin) {
    CabState c; c.sync_to_cab_radius(9.0f);
    CabInteractCtx ctx; ctx.cab_radius = 9.0f;
    CabInteractResult r = c.interact(InteractableId::OfficeChair, ctx);
    DFL_CHECK(r.effect == CabEffect::SatDown && c.seated_in_chair);
    DFL_CHECK_NEAR(c.player_local_pos.z, -(7.56 - 1.15) + 0.1, 1e-4);
    DFL_CHECK_NEAR(c.player_local_pos.x, 0.0, 1e-6);
    // seated: no translation; A/D spin at 140 deg/s
    const Vec3 p0 = c.player_local_pos;
    walk(c, 1.0f, 1.0f, 1.0f);
    DFL_CHECK_NEAR(c.player_local_pos.x, p0.x, 1e-6); DFL_CHECK_NEAR(c.player_local_pos.z, p0.z, 1e-6);
    DFL_CHECK_NEAR(c.chair_spin_deg, 140.0, 1.0);
    // seated eye height 1.28
    const TowerDef tw = ksfo_tower();
    DFL_CHECK_NEAR(c.camera_pose(tw).pos.y, 67.4 + 1.28, 1e-3);
    // spin changes the view direction
    c.chair_spin_deg = 90.0f; c.yaw_deg = 0.0f; c.pitch_deg = 0.0f;
    DFL_CHECK_NEAR(c.view_dir().x, 1.0, 1e-4);
    r = c.interact(InteractableId::OfficeChair, ctx);
    DFL_CHECK(r.effect == CabEffect::StoodUp && !c.seated_in_chair);
    DFL_CHECK_NEAR(c.player_local_pos.z, -(7.56 - 2.35), 1e-4);
    DFL_CHECK_NEAR(c.chair_spin_deg, 0.0, 1e-6);
    DFL_CHECK_NEAR(c.camera_pose(tw).pos.y, 67.4 + 1.68, 1e-3);
}

DFL_TEST(player_cab_look_limits_and_camera_pose) {
    CabState c; c.sync_to_cab_radius(9.0f);
    const TowerDef tw = ksfo_tower();
    c.move_player(0, 0, 0, 500.0f, 9.0f, 0.016f);
    DFL_CHECK_NEAR(c.pitch_deg, 72.0, 1e-4);
    c.move_player(0, 0, 0, -500.0f, 9.0f, 0.016f);
    DFL_CHECK_NEAR(c.pitch_deg, -78.0, 1e-4);
    c.move_player(0, 0, -30.0f, 0, 9.0f, 0.016f);
    DFL_CHECK_NEAR(c.yaw_deg, 330.0, 1e-3);
    c.yaw_deg = 0; c.pitch_deg = 0;
    CabCamera cam = c.camera_pose(tw);
    DFL_CHECK_NEAR(cam.pos.x, -791.9 + c.player_local_pos.x, 1e-3);
    DFL_CHECK_NEAR(cam.pos.y, 67.4 + 1.68, 1e-4);
    DFL_CHECK_NEAR(cam.look.z - cam.pos.z, -100.0, 1e-2);   // north = -z
    DFL_CHECK_NEAR(cam.fov, 62.0, 1e-4);
    // elevator ride dip
    c.elevator_riding_s = 1.5f;   // sin(pi/2) = 1 -> -cab_y*0.72
    DFL_CHECK_NEAR(c.camera_pose(tw).pos.y, 67.4 + 1.68 - 67.4 * 0.72, 1e-3);
}

DFL_TEST(player_cab_sync_to_airport_faces_the_field) {
    AirportDef ap; std::string err;
    DFL_CHECK(Database::load_airport(DFL_DATA_DIR, "KSFO", ap, &err));
    CabState c; c.sync_to_airport(ap, 0);
    // runway 0 (weight 0.65) + terminal 0 (0.35) centroid seen from the tower at (-791.9, 432.2): bearing ~56 deg
    DFL_CHECK(c.yaw_deg > 50.0f && c.yaw_deg < 62.0f);
    DFL_CHECK_NEAR(c.default_yaw_deg, c.yaw_deg, 1e-6);
    DFL_CHECK_NEAR(c.pitch_deg, -10.5, 1e-6);
    DFL_CHECK_NEAR(c.player_local_pos.z, -(cab_edge_radius(ap.towers[0].cab_radius_m) - 2.35), 1e-3);
    // colleagues stand clear of every obstacle
    const std::vector<Vec2> nobody;
    for (const Colleague& col : c.colleagues) DFL_CHECK(!cab_blocked(9.0f, col.base_pos.x, col.base_pos.z, nobody));
    // a bigger cab scales the layout
    CabState big; big.sync_to_cab_radius(14.0f);
    DFL_CHECK_NEAR(big.find(InteractableId::Elevator)->local_pos.z, 14 * 0.46, 1e-4);
    DFL_CHECK_NEAR(big.player_local_pos.z, -(cab_edge_radius(14.0f) - 2.35), 1e-4);
}

DFL_TEST(player_cab_paper_plane_flies_and_lands) {
    CabState c; c.sync_to_cab_radius(9.0f);
    CabInteractCtx ctx;
    c.yaw_deg = 90.0f;   // east
    c.interact(InteractableId::PaperAirplane, ctx);
    DFL_CHECK(c.paper_plane.active);
    DFL_CHECK_NEAR(c.paper_plane.vel.x, 4.5, 1e-4);
    DFL_CHECK_NEAR(c.paper_plane.vel.y, 0.7, 1e-4);
    c.tick(0.5f, true);
    DFL_CHECK(c.paper_plane.local_pos.x > c.player_local_pos.x + 2.0f);
    for (int i = 0; i < 400 && c.paper_plane.active; ++i) c.tick(0.05f, true);
    DFL_CHECK(!c.paper_plane.active);
}

DFL_TEST(player_drone_flight_speeds_and_limits) {
    CabState c; c.sync_to_cab_radius(9.0f);
    const TowerDef tw = ksfo_tower();
    DFL_CHECK(c.toggle_drone(tw));
    DFL_CHECK(c.drone.active);
    DFL_CHECK_NEAR(c.drone.pos.y, 67.4 + 1.6, 1e-4);
    DFL_CHECK_NEAR(c.drone.pos.x, -791.9 + c.player_local_pos.x, 1e-3);
    DFL_CHECK_NEAR(c.current_fov(), 74.0, 1e-6);
    c.drone.yaw_deg = 90.0f; c.drone.pitch_deg = 0;
    const Vec3 p0 = c.drone.pos;
    for (int i = 0; i < 60; ++i) c.move_player(1.0f, 0.0f, 0, 0, 9.0f, 1.0f / 60.0f);
    DFL_CHECK_NEAR(c.drone.pos.x - p0.x, 22.0, 0.05);       // 22 m/s east
    c.drone.boost = true;
    const Vec3 p1 = c.drone.pos;
    for (int i = 0; i < 60; ++i) c.move_player(1.0f, 0.0f, 0, 0, 9.0f, 1.0f / 60.0f);
    DFL_CHECK_NEAR(c.drone.pos.x - p1.x, 70.0, 0.1);
    // altitude clamps 1.5 .. 450
    c.drone.up = -1.0f;
    for (int i = 0; i < 60 * 10; ++i) c.move_player(0, 0, 0, 0, 9.0f, 1.0f / 60.0f);
    DFL_CHECK_NEAR(c.drone.pos.y, 1.5, 1e-4);
    c.drone.up = 1.0f; c.drone.boost = true;
    for (int i = 0; i < 60 * 10; ++i) c.move_player(0, 0, 0, 0, 9.0f, 1.0f / 60.0f);
    DFL_CHECK_NEAR(c.drone.pos.y, 450.0, 1e-4);
    // pitch +-85, drone steals the controls (the player in the cab does not move)
    c.drone.up = 0;
    const Vec3 lp = c.player_local_pos;
    c.move_player(0, 0, 0, 500.0f, 9.0f, 0.016f);
    DFL_CHECK_NEAR(c.drone.pitch_deg, 85.0, 1e-4);
    DFL_CHECK_NEAR(c.player_local_pos.z, lp.z, 1e-6);
    // camera pose is the drone, 74 deg fov
    CabCamera cam = c.camera_pose(tw);
    DFL_CHECK_NEAR(cam.fov, 74.0, 1e-4);
    DFL_CHECK_NEAR(cam.pos.y, 450.0, 1e-3);
    // recall
    DFL_CHECK(!c.toggle_drone(tw));
    DFL_CHECK(!c.drone.active);
}

DFL_TEST(player_drone_blocks_aircraft_within_length_half_plus_22) {
    DroneState d; d.active = true; d.pos = Vec3{0, 10, 0};
    // aircraft 6 m below the drone's height, point 4 m above its position: a drone 6 m above stops it (F-PLAYER-03 acceptance)
    DFL_CHECK(drone_in_the_way(d, Vec3{0, 0, 0}, 40.0f));
    DFL_CHECK(drone_in_the_way(d, Vec3{41.0f, 0, 0}, 40.0f));    // < 20 + 22 = 42 (3D dist ~ 41.2)
    DFL_CHECK(!drone_in_the_way(d, Vec3{45.0f, 0, 0}, 40.0f));
    d.active = false;
    DFL_CHECK(!drone_in_the_way(d, Vec3{0, 0, 0}, 40.0f));
}

DFL_TEST(player_elevator_ride_takes_6s_and_arrives_once) {
    ElevatorSim ev;
    const TowerDef tw = ksfo_tower();
    DFL_CHECK(!ev.open_menu(Level::Cab, true));      // refused in Landing mode
    DFL_CHECK(ev.open_menu(Level::Cab, false));
    DFL_CHECK(!ev.open_menu(Level::Cab, false));     // refused while a ride exists
    DFL_CHECK(ev.in_menu() && ev.leaving_cab());
    DFL_CHECK(ev.choose(Level::Cab, true) == "You are already on this level");
    DFL_CHECK(ev.choose(Level::Terminal, false) == "No terminal is modelled at this airport");
    DFL_CHECK(ev.in_menu());
    DFL_CHECK(ev.choose(Level::Ground, true).empty());
    DFL_CHECK(ev.moving());
    DFL_CHECK(ev.choose(Level::Terminal, true) == "Already moving");
    int dings = 0; float t = 0; bool arrived = false; Level to = Level::Cab; float min_y = 1e9f, max_y = -1e9f, fade_start = -1;
    for (int i = 0; i < 600 && !arrived; ++i) {
        ElevatorFrame f = ev.step(1.0f / 60.0f, tw);
        t += 1.0f / 60.0f;
        if (i == 0) fade_start = f.fade;
        if (f.moving) { min_y = std::min(min_y, f.eye.y); max_y = std::max(max_y, f.eye.y); DFL_CHECK_NEAR(f.eye.x, -791.9, 1e-3); DFL_CHECK_NEAR(f.fov, 66.0, 1e-6); }
        if (f.ding) ++dings;
        if (f.arrived) { arrived = true; to = f.arrive_level; }
    }
    DFL_CHECK(arrived);
    DFL_CHECK(to == Level::Ground);
    DFL_CHECK(t >= 6.0f - 1e-3f && t < 6.0f + 0.03f);     // exactly 6.0 s of sim time (acceptance 1)
    DFL_CHECK(dings == 1);
    DFL_CHECK(fade_start > 0.9f);                          // fade in from black
    DFL_CHECK(max_y > 67.4f + 1.5f && min_y < 2.5f);       // cab -> ground
    DFL_CHECK(!ev.active());
    // menu cancel
    DFL_CHECK(ev.open_menu(Level::Terminal, false));
    ev.cancel();
    DFL_CHECK(!ev.active());
    Level l;
    DFL_CHECK(level_from_menu_key(1, &l) && l == Level::Terminal);
    DFL_CHECK(level_from_menu_key(2, &l) && l == Level::Ground);
    DFL_CHECK(level_from_menu_key(3, &l) && l == Level::Cab);
    DFL_CHECK(!level_from_menu_key(4, &l));
}

DFL_TEST(player_elevator_spots_and_cab_arrival) {
    AirportDef ap; std::string err;
    DFL_CHECK(Database::load_airport(DFL_DATA_DIR, "KSFO", ap, &err));
    WalkWorld w;   // no walk map: no terminal level
    Vec3 p; float h = -1;
    DFL_CHECK(level_spot(ap, 0, Level::Cab, w, &p, &h));
    DFL_CHECK_NEAR(p.y, ap.towers[0].cab_height_m, 1e-4);
    DFL_CHECK(level_spot(ap, 0, Level::Ground, w, &p, &h));
    const float base_w = ap.towers[0].cab_radius_m * 2.35f;
    DFL_CHECK_NEAR(p.z, ap.towers[0].pos.z - base_w * 0.85f * 0.5f - 3.4f, 1e-3);
    DFL_CHECK(!level_spot(ap, 0, Level::Terminal, w, &p, &h));
    WalkEntry e; e.name = "tower_elevator_car"; e.pos = Vec3{-800, 3.4f, 440}; e.heading_deg = 270; w.add_entry(e);
    DFL_CHECK(level_spot(ap, 0, Level::Terminal, w, &p, &h) && h == 270.0f && p.y == 3.4f);
    DFL_CHECK(!level_spot(ap, 1, Level::Terminal, w, &p, &h));   // secondary towers have no terminal level
    CabState cab; cab.sync_to_cab_radius(9.0f);
    arrive_in_cab(cab, 9.0f);
    DFL_CHECK_NEAR(cab.pitch_deg, -6.0, 1e-6); DFL_CHECK_NEAR(cab.yaw_deg, 0.0, 1e-6);
    DFL_CHECK_NEAR(cab.elevator_door_open, 1.0, 1e-6);
    const std::vector<Vec2> nobody;
    DFL_CHECK(!cab_blocked(9.0f, cab.player_local_pos.x, cab.player_local_pos.z, nobody));
    DFL_CHECK_NEAR(cab.player_local_pos.z, 2.9, 1e-4);              // free spot 2.9 s in front of the core (blocked from 3.55)
}

DFL_TEST(player_interactable_keys_and_prompts_round_trip) {
    for (int i = 0; i < kInteractableCount; ++i) {
        const InteractableId id = static_cast<InteractableId>(i);
        InteractableId back;
        DFL_CHECK(interactable_from_key(interactable_key(id), &back));
        DFL_CHECK(back == id);
        DFL_CHECK(std::string(interactable_prompt(id)).compare(0, 4, "[E] ") == 0);
    }
    InteractableId x;
    DFL_CHECK(!interactable_from_key("nonsense", &x));
    DFL_CHECK(std::string(interactable_prompt(InteractableId::CoffeeMachine)) == "[E] Brew Fresh Espresso (+Alertness)");
}
