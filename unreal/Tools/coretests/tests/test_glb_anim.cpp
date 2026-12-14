// Tests for Dfl/glb_anim.h: node-name decoder, aircraft pose, transforms (Rust -> Unreal frame), lights, rig, jetbridge plan.
#include "tests/test_main.h"
#include "tests/test_glb_helpers.h"
#include "Dfl/glb.h"
#include "Dfl/glb_anim.h"
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>
using namespace dfl;

namespace {
Aircraft make_ac(FlightPhase ph, float alt, float speed, uint32_t id = 3) {
    Aircraft a; a.id = id; a.phase = ph; a.pos.y = alt; a.speed_kts = speed; return a;
}
const float kEps = 1e-4f;
bool read_file(const std::string& p, std::string& out) {
    std::FILE* f = std::fopen(p.c_str(), "rb"); if (!f) return false;
    char buf[4096]; size_t n; out.clear();
    while ((n = std::fread(buf, 1, sizeof(buf), f)) > 0) out.append(buf, n);
    std::fclose(f); return true;
}
}

DFL_TEST(anim_decoder_parses_aircraft_tag) {
    AnimLink a;
    DFL_CHECK(parse_anim_link("g:flap,0.75,2.4314,2.6407,0.3445,0.99568,0.08711,-0.03218", a));
    DFL_CHECK(a.ch == Ch::Flap);
    DFL_CHECK_NEAR(a.k, 0.75, kEps); DFL_CHECK_NEAR(a.pivot[0], 2.4314, kEps); DFL_CHECK_NEAR(a.pivot[2], 0.3445, kEps);
    DFL_CHECK_NEAR(a.axis[0], 0.99568, kEps); DFL_CHECK_NEAR(a.axis[2], -0.03218, kEps);
    const char* chans[] = {"gear", "gdoor", "flap", "slat", "roll", "pitch", "yaw", "spoiler", "spin"};
    const Ch want[] = {Ch::Gear, Ch::GDoor, Ch::Flap, Ch::Slat, Ch::Roll, Ch::Pitch, Ch::Yaw, Ch::Spoiler, Ch::Spin};
    for (int i = 0; i < 9; ++i) { DFL_CHECK(parse_anim_link(std::string("g:") + chans[i] + ",1,0,0,0,1,0,0", a)); DFL_CHECK(a.ch == want[i]); }
    DFL_CHECK(!parse_anim_link("A320", a));
    DFL_CHECK(!parse_anim_link("g:flap,1,0,0,0,1,0", a));            // 7 fields
    DFL_CHECK(!parse_anim_link("g:wiggle,1,0,0,0,1,0,0", a));        // unknown channel
}

DFL_TEST(anim_decoder_parses_joint_chains) {
    const std::vector<AnimLink> c = parse_anim_chain("g:torso,-1,0.0000,0.9300,0.0000,1.00000,0.00000,0.00000+g:abdl,1,-0.2000,1.4200,0.0000,0.00000,0.00000,-1.00000+g:arml,1,-0.2000,1.4200,0.0000,1.00000,0.00000,0.00000");
    DFL_CHECK(c.size() == 3);
    DFL_CHECK(c[0].ch == Ch::Joint && c[0].joint == J_TORSO && c[0].k == -1.f);
    DFL_CHECK(c[1].joint == J_ABDL && c[1].axis[2] == -1.f);
    DFL_CHECK(c[2].joint == J_ARML && c[2].pivot[1] == 1.42f);
    DFL_CHECK(parse_anim_chain("worker").empty());
    DFL_CHECK(parse_anim_chain("").empty());
    // unparsable pieces are skipped, the rest of the chain survives
    DFL_CHECK(parse_anim_chain("g:head,1,0,1.52,0,0,1,0+junk").size() == 1);
}

DFL_TEST(anim_every_tag_in_every_model_decodes) {
    // Every node name beginning with "g:" in all 102 files must decode to as many links as it has '+'-separated pieces,
    // aircraft use aircraft channels only, figures/rigs use joints only.
    int total = 0;
    std::string sdir = dfltest::models_dir();
    const char* names[] = {"A320", "A350", "A380", "B737", "B747F", "B777", "B787", "C172", "E190", "MD11F", "worker", "worker_wand", "civ", "cab_rig", "tug", "person", "stair_truck", "jb_cab"};
    for (const char* n : names) {
        GlbModel m; std::string err;
        DFL_CHECK(glb_load_file(sdir + "/" + n + ".glb", m, &err, GlbParseOptions{false}));
        const bool aircraft = std::string(n).find_first_of("ABCEM") == 0 && std::string(n) != "civ" && std::string(n) != "cab_rig";
        for (const GlbNode& nd : m.nodes) {
            if (nd.name.compare(0, 2, "g:") != 0) continue;
            size_t pieces = 1; for (char c : nd.name) if (c == '+') ++pieces;
            const std::vector<AnimLink> ch = parse_anim_chain(nd.name);
            DFL_CHECK(ch.size() == pieces);
            for (const AnimLink& l : ch) {
                DFL_CHECK(aircraft ? l.ch != Ch::Joint : l.ch == Ch::Joint);
                const float ax = std::sqrt(l.axis[0] * l.axis[0] + l.axis[1] * l.axis[1] + l.axis[2] * l.axis[2]);
                DFL_CHECK(ax > 0.9f && ax < 1.1f);       // authored axes are unit vectors
                DFL_CHECK(std::isfinite(l.k) && l.k != 0.f);
            }
            ++total;
        }
    }
    DFL_CHECK(total > 100);
    std::printf("  decoded %d animated nodes\n", total);
}

DFL_TEST(anim_link_matrix_rotates_about_pivot) {
    AnimLink a; DFL_CHECK(parse_anim_link("g:flap,1,2,3,4,0,0,1", a));
    const Mat4 m = link_matrix(a, 1.2345f);
    const float piv[3] = {2, 3, 4}; float o[3];
    m.transform_point(piv, o);
    DFL_CHECK_NEAR(o[0], 2, 1e-4); DFL_CHECK_NEAR(o[1], 3, 1e-4); DFL_CHECK_NEAR(o[2], 4, 1e-4);   // pivot is a fixed point
    const float p[3] = {3, 3, 4};                                                                    // one metre in +x from the pivot, axis z
    m.transform_point(p, o);
    DFL_CHECK_NEAR(o[0], 2 + std::cos(1.2345), 1e-4); DFL_CHECK_NEAR(o[1], 3 + std::sin(1.2345), 1e-4); DFL_CHECK_NEAR(o[2], 4, 1e-4);
    DFL_CHECK(link_matrix(a, 0.f).is_identity(1e-5f));
}

DFL_TEST(pose_golden_values_from_rust_formulas) {
    // FinalApproach, gear down: flap 0.9, slat = min(0.9*1.8,1) = 1, spoiler 0, spin = t*38 + id*1.7
    Aircraft a = make_ac(FlightPhase::FinalApproach, 60, 140); a.gear_down = true; a.bank_deg = 15; a.pitch_deg = -3;
    AircraftPose p = pose_for_aircraft(a, 2.f);
    DFL_CHECK_NEAR(p.gear, 1, kEps); DFL_CHECK_NEAR(p.flap, 0.9, kEps); DFL_CHECK_NEAR(p.slat, 1.0, kEps); DFL_CHECK_NEAR(p.spoiler, 0, kEps);
    DFL_CHECK_NEAR(p.roll, 0.5, kEps); DFL_CHECK_NEAR(p.pitch, -0.2, kEps); DFL_CHECK_NEAR(p.spin, 2 * 38 + 3 * 1.7, kEps);
    // Climbout at 24 m: smoothstep(3,45,24) = 0.5 -> gear 0.5; flap 0.45*(1 - smoothstep(60,320,24)=0) = 0.45
    a = make_ac(FlightPhase::Climbout, 24, 160);
    p = pose_for_aircraft(a, 0);
    DFL_CHECK_NEAR(p.gear, 0.5, kEps); DFL_CHECK_NEAR(p.flap, 0.45, kEps); DFL_CHECK_NEAR(p.slat, 0.81, kEps);
    // high climb: gear up, flaps retracted at 320 m
    a = make_ac(FlightPhase::Climbout, 400, 250); p = pose_for_aircraft(a, 0);
    DFL_CHECK_NEAR(p.gear, 0, kEps); DFL_CHECK_NEAR(p.flap, 0, kEps);
    // rollout at 65 kt: flap 1, spoiler smoothstep(45,85,65) = 0.5
    a = make_ac(FlightPhase::LandingRollout, 0, 65); a.gear_down = true; p = pose_for_aircraft(a, 0);
    DFL_CHECK_NEAR(p.flap, 1, kEps); DFL_CHECK_NEAR(p.spoiler, 0.5, kEps);
    a.speed_kts = 30; p = pose_for_aircraft(a, 0); DFL_CHECK_NEAR(p.flap, 0, kEps); DFL_CHECK_NEAR(p.spoiler, 0, kEps);
    // spin rates: gate 0, pushback 3, taxi 9, flying 38 rad/s
    a = make_ac(FlightPhase::AtGateTurnaround, 0, 0, 0); a.gear_down = true;
    DFL_CHECK_NEAR(pose_for_aircraft(a, 10).spin, 0, kEps);
    a.phase = FlightPhase::Pushback; DFL_CHECK_NEAR(pose_for_aircraft(a, 10).spin, 30, kEps);
    a.phase = FlightPhase::TaxiToRunway; DFL_CHECK_NEAR(pose_for_aircraft(a, 10).spin, 90, kEps);
    a.phase = FlightPhase::TakeoffRoll; DFL_CHECK_NEAR(pose_for_aircraft(a, 10).spin, 380, kEps);
    // bank clamp
    a.bank_deg = 80; DFL_CHECK_NEAR(pose_for_aircraft(a, 0).roll, 1, kEps);
    DFL_CHECK_NEAR(AircraftPose::stationary().gear, 1, kEps);
}

DFL_TEST(aircraft_part_matrix_gear_flap_and_hiding) {
    AnimLink gear; DFL_CHECK(parse_anim_link("g:gear,1.5,0,2,0,1,0,0", gear));
    AircraftPose down; down.gear = 1;
    Mat4 m;
    DFL_CHECK(aircraft_part_matrix({gear}, down, m));
    DFL_CHECK(m.is_identity(1e-5f));                                   // angle = k*(1-gear) = 0
    AircraftPose half; half.gear = 0.5f;
    DFL_CHECK(aircraft_part_matrix({gear}, half, m));
    DFL_CHECK_NEAR(aircraft_link_angle(gear, half), 0.75, kEps);       // retracting swings by k*(1-gear)
    AircraftPose up; up.gear = 0.01f;
    DFL_CHECK(!aircraft_part_matrix({gear}, up, m));                   // stowed -> hidden
    AnimLink door; DFL_CHECK(parse_anim_link("g:gdoor,1.2,0,0,0,1,0,0", door));
    DFL_CHECK(!aircraft_part_matrix({door}, down, m));                 // gear fully down: doors closed (g(1-g)*4 = 0)
    DFL_CHECK(aircraft_part_matrix({door}, half, m));                  // mid-travel: open, 0.5*0.5*4 = 1 -> angle = k
    DFL_CHECK_NEAR(aircraft_link_angle(door, half), 1.2, kEps);
    AnimLink flap; DFL_CHECK(parse_anim_link("g:flap,0.75,0,0,0,1,0,0", flap));
    AircraftPose fp; fp.flap = 0.8f;
    DFL_CHECK_NEAR(aircraft_link_angle(flap, fp), 0.6, kEps);
    DFL_CHECK(gear_part_visible(down)); DFL_CHECK(!gear_part_visible(half) || half.gear >= 0.5f);
    AircraftPose g49; g49.gear = 0.49f; DFL_CHECK(!gear_part_visible(g49));
}

DFL_TEST(frame_conversion_heading_pitch_bank_and_unreal_quaternion) {
    const float nose[3] = {0, 0, -1}, right[3] = {1, 0, 0};
    float o[3];
    // heading: nose toward compass direction h -> (sin h, 0, -cos h) in the Rust frame (x east, z south)
    for (float h : {0.f, 45.f, 90.f, 180.f, 270.f, 333.f}) {
        const Quat q = make_rotation(h, 0, 0);
        quat_rotate(q, nose, o);
        DFL_CHECK_NEAR(o[0], std::sin(h * 0.017453292519943295), 1e-5); DFL_CHECK_NEAR(o[1], 0, 1e-5); DFL_CHECK_NEAR(o[2], -std::cos(h * 0.017453292519943295), 1e-5);
    }
    // pitch + = nose up
    quat_rotate(make_rotation(0, 10, 0), nose, o); DFL_CHECK(o[1] > 0.17f && o[1] < 0.18f);
    // bank + = right wing down
    quat_rotate(make_rotation(0, 0, 20), right, o); DFL_CHECK(o[1] < -0.3f);
    // make_transform = translation * rotation * scale
    const Mat4 mt = make_transform(Vec3{1, 2, 3}, 90, 0, 0, Vec3{2, 2, 2});
    const float p[3] = {0, 0, -1}; mt.transform_point(p, o);
    DFL_CHECK_NEAR(o[0], 1 + 2, 1e-5); DFL_CHECK_NEAR(o[1], 2, 1e-5); DFL_CHECK_NEAR(o[2], 3, 1e-5);   // nose of a heading-90 aircraft points east
    // The Unreal quaternion rotates the converted vector exactly like the Rust quaternion rotates the original one.
    const float angs[][3] = {{0, 0, 0}, {30, 5, -10}, {117.7f, -3, 25}, {271, 12, 0}, {359, -15, 30}};
    const float vecs[][3] = {{0, 0, -1}, {1, 0, 0}, {0, 1, 0}, {0.3f, -0.7f, 0.2f}};
    for (const auto& a : angs) {
        const Quat q = make_rotation(a[0], a[1], a[2]);
        const Quat qu = quat_to_unreal(q);
        for (const auto& v : vecs) {
            float r[3], vu[3], ru[3], r_ue[3];
            quat_rotate(q, v, r); vec_to_unreal(v, vu); quat_rotate(qu, vu, ru); vec_to_unreal(r, r_ue);
            for (int k = 0; k < 3; ++k) DFL_CHECK_NEAR(ru[k], r_ue[k], 1e-3);
        }
    }
    // a heading-90 aircraft points east = UE +X; nose of the converted model is UE -Y (north) before rotation
    float nose_ue[3]; const float nose_r[3] = {0, 0, -1}; vec_to_unreal(nose_r, nose_ue);
    DFL_CHECK_NEAR(nose_ue[1], -100, 1e-4);
    float r2[3]; quat_rotate(quat_to_unreal(make_rotation(90, 0, 0)), nose_ue, r2);
    DFL_CHECK_NEAR(r2[0], 100, 1e-2); DFL_CHECK_NEAR(r2[1], 0, 1e-2);
}

DFL_TEST(frame_conversion_part_transform_matches_matrix) {
    AnimLink a; DFL_CHECK(parse_anim_link("g:flap,1,2.4314,2.6407,0.3445,0.99568,0.08711,-0.03218", a));
    const Mat4 m = link_matrix(a, 0.6f);
    const UeTransform t = to_unreal_transform(m);
    const Quat q{t.qx, t.qy, t.qz, t.qw};
    const float pts[][3] = {{2.4f, 2.6f, 0.5f}, {5.0f, 2.9f, 1.0f}, {0.f, 0.f, 0.f}};
    for (const auto& p : pts) {
        float r[3], rue[3], pu[3], o[3];
        m.transform_point(p, r); vec_to_unreal(r, rue);
        vec_to_unreal(p, pu); quat_rotate(q, pu, o); o[0] += t.tx; o[1] += t.ty; o[2] += t.tz;
        for (int k = 0; k < 3; ++k) DFL_CHECK_NEAR(o[k], rue[k], 0.05);   // cm
    }
    // quaternion round trip
    const Quat q0 = make_rotation(200, 7, -9);
    const Quat q1 = Mat4::from_quat(q0).to_quat();
    const float dot = q0.x * q1.x + q0.y * q1.y + q0.z * q1.z + q0.w * q1.w;
    DFL_CHECK(std::fabs(dot) > 0.99999f);
}

DFL_TEST(joint_chain_arm_swings_forward_on_the_real_worker) {
    GlbModel m; std::string err;
    DFL_CHECK(glb_load_file(dfltest::models_dir() + "/worker.glb", m, &err, GlbParseOptions{false}));
    std::vector<AnimLink> left_arm, right_forearm;
    for (const GlbNode& nd : m.nodes) {
        const std::vector<AnimLink> c = parse_anim_chain(nd.name);
        if (c.size() >= 3 && c.back().joint == J_ELBL) left_arm = c;
        if (c.size() >= 3 && c.back().joint == J_ELBR) right_forearm = c;
    }
    DFL_CHECK(left_arm.size() >= 3 && right_forearm.size() >= 3);
    float j[kJointCount] = {0};
    const float hand[3] = {-0.22f, 0.86f, 0.f};                          // Rust crew.rs hand_pos local point for the left glove
    const float high[3] = {-0.22f, 1.6f, 0.f};                           // a point well above the hip pivot
    float o[3];
    joint_chain_matrix(left_arm, j).transform_point(hand, o);
    DFL_CHECK_NEAR(o[2], 0, 1e-5);                                       // neutral pose leaves the hand where it is
    j[J_ARML] = 1.0f;                                                    // shoulder + = arm swings forward (-Z)
    joint_chain_matrix(left_arm, j).transform_point(hand, o);
    DFL_CHECK(o[2] < -0.3f);
    j[J_ARML] = 0; j[J_TORSO] = 0.5f;                                    // torso lean is the outermost joint: the whole arm follows
    joint_chain_matrix(left_arm, j).transform_point(high, o);
    DFL_CHECK(std::fabs(o[2]) > 0.1f);
    // the pivot of the outermost link stays fixed regardless of the angle
    float j2[kJointCount] = {0}; j2[J_TORSO] = 0.7f;
    const float tp[3] = {left_arm[0].pivot[0], left_arm[0].pivot[1], left_arm[0].pivot[2]};
    joint_chain_matrix(left_arm, j2).transform_point(tp, o);
    DFL_CHECK_NEAR(o[1], tp[1], 1e-4);
}

DFL_TEST(rig_golden_values) {
    Rig w = Rig::walk(1.5707963267948966f, 1.f);       // sin = 1, cos = 0
    DFL_CHECK_NEAR(w.j[J_LEGL], 0.52, 1e-5); DFL_CHECK_NEAR(w.j[J_LEGR], -0.52, 1e-5);
    DFL_CHECK_NEAR(w.j[J_KNEEL], 0.08, 1e-5); DFL_CHECK_NEAR(w.j[J_KNEER], 0.08, 1e-5);
    DFL_CHECK_NEAR(w.j[J_ARML], -0.55, 1e-5); DFL_CHECK_NEAR(w.j[J_ARMR], 0.55, 1e-5);
    DFL_CHECK_NEAR(w.j[J_ELBL], 0.25, 1e-5); DFL_CHECK_NEAR(w.j[J_ELBR], 0.6, 1e-5);
    DFL_CHECK_NEAR(w.j[J_TORSO], 0.06, 1e-5);
    DFL_CHECK_NEAR(w.dy, -0.015 - 0.03 * 1.0 + 0.02, 1e-5);        // |cos(pi)| = 1
    Rig s = Rig::stand(0, 0);
    DFL_CHECK_NEAR(s.j[J_ARML], 0.05, 1e-6); DFL_CHECK_NEAR(s.j[J_ELBL], 0.22, 1e-6); DFL_CHECK_NEAR(s.j[J_HEAD], 0, 1e-6);
    Rig c = Rig::stand(0, 0); c.crouch(1.f);
    DFL_CHECK_NEAR(c.j[J_LEGL], 1.25, 1e-6); DFL_CHECK_NEAR(c.j[J_KNEEL], 2.3, 1e-6); DFL_CHECK_NEAR(c.j[J_KNEER], 2.07, 1e-6);
    DFL_CHECK_NEAR(c.dy, 0.10 + 0.43 * std::cos(1.25) + 0.40 * std::cos(1.25 - 2.3) - 0.93, 1e-5);
    Rig q; q.sit(); DFL_CHECK_NEAR(q.j[J_LEGR], 1.46, 1e-6); DFL_CHECK_NEAR(q.j[J_KNEEL], 1.32, 1e-6);
}

DFL_TEST(rig_reach_hand_lands_on_target) {
    // forward kinematics of the 2-link arm in the torso-leaning plane (same model as Rig::reach inverts)
    const float tgt[3] = {0.25f, 1.15f, -0.35f};
    Rig r; r.reach(1, tgt[0], tgt[1], tgt[2]);
    const float lean = r.j[J_TORSO];
    const float shy = 0.93f + r.dy + 0.49f * std::cos(lean), shz = -0.49f * std::sin(lean);
    const float th = r.j[J_ARMR], el = th + r.j[J_ELBR];
    // upper arm hangs down (-y) and swings forward (-z) by th; forearm continues by el
    const float ey = -0.27f * std::cos(th), ez = -0.27f * std::sin(th);
    const float hy = ey - 0.28f * std::cos(el), hz = ez - 0.28f * std::sin(el);
    const float c = std::cos(lean), s = std::sin(lean);
    // target in the lean frame: rel rotated by -lean about x
    const float ry = tgt[1] - shy, rz = tgt[2] - shz;
    const float ty = ry * c - rz * s, tz = ry * s + rz * c;
    DFL_CHECK_NEAR(hy, ty, 2e-3); DFL_CHECK_NEAR(hz, tz, 2e-3);
    DFL_CHECK(r.j[J_ABDR] >= -0.5f && r.j[J_ABDR] <= 0.9f);
}

DFL_TEST(model_meta_table_from_real_models_json) {
    std::string text, err;
    DFL_CHECK(read_file(dfltest::models_dir() + "/models.json", text));
    ModelMetaTable t;
    DFL_CHECK(t.parse(text, &err));
    int n = 0; const char* const* names = dfltest::aircraft_models(n);
    for (int i = 0; i < n; ++i) { const ModelMeta* m = t.find(names[i]); DFL_CHECK(m != nullptr && m->present && m->axis > 1.f && m->nose[2] < -3.f && m->tail[2] > 0.f && m->tip[0] > 5.f); }
    const ModelMeta* b = t.find("B787");
    DFL_CHECK(b != nullptr);
    if (b) {
        DFL_CHECK_NEAR(b->axis, 4.9, 1e-4); DFL_CHECK_NEAR(b->tip[0], 32.45, 1e-3); DFL_CHECK_NEAR(b->nose[2], -30.9, 1e-3);
        DFL_CHECK_NEAR(b->beacon_top[1], 8.035, 1e-3); DFL_CHECK(b->engines.size() == 1);
    }
    DFL_CHECK(t.find("nope") == nullptr);
}

DFL_TEST(light_points_and_state) {
    std::string text; read_file(dfltest::models_dir() + "/models.json", text);
    ModelMetaTable t; t.parse(text);
    const ModelMeta* b = t.find("B787");
    const std::vector<AcLightPoint> pts = aircraft_light_points(b, 62.8f, 60.1f);
    DFL_CHECK(pts.size() == 8);
    DFL_CHECK(pts[0].kind == AcLight::NavLeft && pts[1].kind == AcLight::NavRight);
    DFL_CHECK_NEAR(pts[0].pos[0], -32.45, 1e-3); DFL_CHECK_NEAR(pts[1].pos[0], 32.45, 1e-3);          // red left (-x), green right (+x)
    DFL_CHECK_NEAR(pts[5].pos[2], -30.9 + 62.8 * 0.04, 1e-3); DFL_CHECK_NEAR(pts[5].pos[0], -60.1 * 0.05, 1e-3);
    DFL_CHECK_NEAR(pts[5].pos[1], 4.6 - aircraft_diameter(62.8f) * 0.35, 1e-3);
    DFL_CHECK_NEAR(aircraft_diameter(62.8f), 62.8 * 0.095, 1e-5);
    DFL_CHECK_NEAR(aircraft_diameter(10.f), 1.6, 1e-6); DFL_CHECK_NEAR(aircraft_diameter(200.f), 7.2, 1e-6);
    // state
    Aircraft a = make_ac(FlightPhase::AtGateTurnaround, 0, 0, 7);
    AircraftLightState s = aircraft_light_state(a, 1.f);
    DFL_CHECK(!s.powered && !s.rolling && !s.beacon && !s.landing);
    a.beacon_flash = 0.7f; s = aircraft_light_state(a, 1.f); DFL_CHECK(s.powered && s.beacon);
    a.beacon_flash = 0.65f; s = aircraft_light_state(a, 1.f); DFL_CHECK(!s.beacon);
    a = make_ac(FlightPhase::FinalApproach, 100, 140, 0); a.landing_lights = true;
    s = aircraft_light_state(a, 0.f); DFL_CHECK(s.powered && s.rolling && s.landing && s.strobe_flash);   // phase 0 < 0.035
    s = aircraft_light_state(a, 1.24f * 0.1f); DFL_CHECK(!s.strobe_flash);                                // between the two flashes
    s = aircraft_light_state(a, 1.24f * 0.13f); DFL_CHECK(s.strobe_flash);                                // second flash 0.115..0.15
    s = aircraft_light_state(a, 1.24f * 0.5f); DFL_CHECK(!s.strobe_flash);
    a = make_ac(FlightPhase::TaxiToGate, 0, 10, 0); s = aircraft_light_state(a, 0.f); DFL_CHECK(!s.rolling && !s.strobe_flash);
    a.speed_kts = 31; s = aircraft_light_state(a, 0.f); DFL_CHECK(s.rolling);
}

DFL_TEST(aircraft_placement_pivots_about_fuselage_axis) {
    ModelMeta m; m.present = true; m.axis = 4.9f;
    Aircraft a = make_ac(FlightPhase::FinalApproach, 100, 140); a.pos.x = 10; a.pos.z = -20; a.heading_deg = 90; a.bank_deg = 10;
    const AircraftPlacement p = aircraft_placement(a, &m);
    DFL_CHECK_NEAR(p.root.x, 10, 1e-6); DFL_CHECK_NEAR(p.root.y, 104.9, 1e-4); DFL_CHECK_NEAR(p.root.z, -20, 1e-6);
    // model origin (0,0,0) of a banked aircraft: root + R * (0, -axis, 0); a banked aircraft shifts sideways, ground-level stays under axis
    const float off[3] = {0, -4.9f, 0}; float o[3];
    quat_rotate(p.rot, off, o);
    DFL_CHECK(std::fabs(o[1]) < 4.9f && std::fabs(o[1]) > 4.8f);
    const AircraftPlacement q = aircraft_placement(a, nullptr);
    DFL_CHECK_NEAR(q.root.y, 100, 1e-5);
}

DFL_TEST(roles_looks_and_vehicle_models) {
    DFL_CHECK(role_for_slot("livery_body") == Role::LiveryBody && role_for_slot("livery_tail") == Role::LiveryTail && role_for_slot("livery_trim") == Role::LiveryTrim);
    DFL_CHECK(role_for_slot("car_paint") == Role::CarPaint && role_for_slot("vest") == Role::Vest && role_for_slot("helm") == Role::Helm && role_for_slot("suitcase_a") == Role::SuitcaseA);
    DFL_CHECK(role_for_slot("steel") == Role::None);
    const RoleColors rc = livery_roles(Rgb{1, 0, 0}, Rgb{0, 1, 0}, Rgb{0, 0, 1});
    DFL_CHECK(rc.set[static_cast<int>(Role::LiveryBody)] && rc.c[static_cast<int>(Role::LiveryBody)].r == 1.f);
    DFL_CHECK(rc.c[static_cast<int>(Role::LiveryTrim)].g == 1.f && rc.c[static_cast<int>(Role::LiveryTail)].b == 1.f && rc.c[static_cast<int>(Role::CarPaint)].r == 1.f);
    DFL_CHECK(!rc.set[static_cast<int>(Role::Vest)]);
    DFL_CHECK(ground_vehicle_model("PushbackTug") == "tug" && ground_vehicle_model("AirportShuttle") == "shuttle_van" && ground_vehicle_model("CrewBuggy") == "crew_buggy");
    DFL_CHECK(ground_vehicle_model("Hovercraft").empty());
    ModelInstance mi; apply_look(mi, kLookMarshal);
    DFL_CHECK(mi.model == "worker_wand" && mi.roles.set[static_cast<int>(Role::Vest)] && mi.roles.c[static_cast<int>(Role::Vest)].r == 0.98f);
    apply_look(mi, kLookCleaner); DFL_CHECK(mi.model == "civ");
}

DFL_TEST(jetbridge_plan_geometry) {
    const float wall[2] = {0, 0}, door[2] = {0, -30};          // door due north of the wall
    std::vector<ModelInstance> v;
    DFL_CHECK(plan_jetbridge(wall, door, aircraft_diameter(38.5f), 100, v));
    DFL_CHECK(v.size() == 5);
    const float diam = aircraft_diameter(38.5f);
    const float cy = std::fmin(std::fmax(diam * 0.62f + 0.9f, 2.6f), 5.4f) + 1.f;
    DFL_CHECK_NEAR(v[0].pos.y, cy, 1e-5); DFL_CHECK_NEAR(v[0].pos.z, -1.9, 1e-5); DFL_CHECK_NEAR(v[0].heading_deg, 0, 1e-4);
    DFL_CHECK(v[0].model == "jb_rotunda" && v[3].model == "jb_cab" && v[4].model == "jb_column" && v[1].model == "jb_section" && v[2].model == "jb_section");
    DFL_CHECK_NEAR(v[3].pos.z, -27.25, 1e-5);                       // cab 2.75 m before the door
    const float t1z = -27.25f + 1.55f; const float lt = (t1z - (-1.9f)) * -1.f;   // t1 sits 1.55 m wall-side of the cab
    const float la = lt * 0.58f, lb = lt - la + 1.2f;
    DFL_CHECK_NEAR(v[1].scale.z, la / 8, 1e-5); DFL_CHECK_NEAR(v[1].pos.z, -1.9 - la * 0.5, 1e-4);
    DFL_CHECK_NEAR(v[2].scale.z, lb / 8, 1e-5); DFL_CHECK_NEAR(v[2].scale.x, 0.92, 1e-6); DFL_CHECK_NEAR(v[2].pos.z, t1z + lb * 0.5, 1e-4);
    // the two tunnels overlap by 1.2 m and together span rotunda -> cab
    DFL_CHECK_NEAR((v[2].pos.z + lb * 0.5) - (v[1].pos.z - la * 0.5), 1.2, 1e-3);
    // column: origin at its top, scaled to reach the ground (authored length 4.25 m)
    DFL_CHECK_NEAR(v[4].pos.y, cy - 1.4, 1e-5); DFL_CHECK_NEAR(v[4].scale.y * 4.25, cy - 1.4, 1e-4);
    // heading for a bridge pointing east
    const float door_e[2] = {30, 0}; std::vector<ModelInstance> e;
    DFL_CHECK(plan_jetbridge(wall, door_e, diam, 0, e)); DFL_CHECK_NEAR(e[0].heading_deg, 90, 1e-3);
    // too short
    const float near_door[2] = {3, 0}; std::vector<ModelInstance> s;
    DFL_CHECK(!plan_jetbridge(wall, near_door, diam, 0, s)); DFL_CHECK(s.empty());
    // door position of an aircraft heading north: 0.27*L ahead, (diam/2 + 0.35) to the left
    const float pos[2] = {0, 0}; float d[2];
    aircraft_door_position(pos, 0.f, 38.5f, d);
    DFL_CHECK_NEAR(d[0], -(diam * 0.5 + 0.35), 1e-4); DFL_CHECK_NEAR(d[1], -38.5 * 0.27, 1e-4);
}
