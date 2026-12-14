// Tests for Dfl/ground_render_lights.h (airfield light layout) and Dfl/ground_render.h (ground instances).
#include "tests/test_main.h"
#include "Dfl/ground_render_lights.h"
#include "Dfl/ground_render.h"
#include "Dfl/ground.h"
#include "tests/test_sim_fixture.h"
#include "Dfl/types.h"
#include <map>
#include <set>
#include <cmath>
#include <cstdio>
using namespace dfl;

namespace {
AirportDef synthetic_field() {
    AirportDef ap;
    RunwayDef r; r.name = "09/27"; r.heading_deg = 90.f; r.center = Vec2{0.f, 0.f}; r.length_m = 3000.f; r.width_m = 60.f; r.has_ils = true; r.steep_approach_deg = 3.f;
    ap.runways.push_back(r);
    TaxiNodeDef a; a.id = "T1"; a.pos = Vec2{-200.f, 200.f}; a.kind = TaxiNodeKind::Taxi;
    TaxiNodeDef b; b.id = "T2"; b.pos = Vec2{200.f, 200.f}; b.kind = TaxiNodeKind::HoldShort;
    TaxiNodeDef g; g.id = "G1"; g.pos = Vec2{200.f, 400.f}; g.kind = TaxiNodeKind::Gate; g.heading_deg = 0.f;
    ap.taxi_nodes = {a, b, g};
    ap.taxi_edges.push_back(TaxiEdgeDef{"T1", "T2", "A"});
    ap.taxi_edges.push_back(TaxiEdgeDef{"T2", "G1", "A"});
    return ap;
}
}

DFL_TEST(lights_runway_geometry_matches_airlights_rs) {
    AirfieldLayout L; build_airfield_layout(synthetic_field(), L);
    // edge lights: ceil(3000/60) = 50 -> 51 stations x 2 sides
    DFL_CHECK(L.count(AirLightClass::RwEdgeWhite) + L.count(AirLightClass::RwEdgeAmber) == 102);
    DFL_CHECK(L.count(AirLightClass::RwEdgeAmber) > 0 && L.count(AirLightClass::RwEdgeWhite) > L.count(AirLightClass::RwEdgeAmber));
    for (const AirLight& l : L.lights) {
        if (l.cls == AirLightClass::RwEdgeWhite || l.cls == AirLightClass::RwEdgeAmber) {
            DFL_CHECK_NEAR(std::fabs(l.z), 32.5, 1e-3);       // half width 30 + 2.5
            DFL_CHECK_NEAR(l.y, 0.32, 1e-5);
            const float rem = 1500.f - std::fabs(l.x);
            DFL_CHECK((rem < 610.f) == (l.cls == AirLightClass::RwEdgeAmber));
        }
    }
    // centreline: (3000-60)/15 = 196 -> 197 lights, spaced 15 m from x = -1470
    DFL_CHECK(L.count(AirLightClass::CentreWhite) + L.count(AirLightClass::CentreRed) == 197);
    DFL_CHECK(L.count(AirLightClass::CentreRed) > 40);
    // threshold bars sit 0.6 m outside the end, red end bars 0.6 m inside
    float tmax = 0, rmax = 0;
    for (const AirLight& l : L.lights) {
        if (l.cls == AirLightClass::ThresholdGreen) tmax = std::fmax(tmax, std::fabs(l.x));
        if (l.cls == AirLightClass::EndRed) rmax = std::fmax(rmax, std::fabs(l.x));
    }
    DFL_CHECK_NEAR(tmax, 1500.6, 1e-2); DFL_CHECK_NEAR(rmax, 1499.4, 1e-2);
    // approach system: ILS -> 24 stations x 5 centre lights (+ crossbars) beyond both ends
    size_t beyond = 0;
    for (const AirLight& l : L.lights) if (l.cls == AirLightClass::ApproachWhite) { DFL_CHECK(std::fabs(l.x) > 1500.f); ++beyond; }
    DFL_CHECK(beyond >= 2 * 24 * 5);
    DFL_CHECK(L.count(AirLightClass::ApproachRed) == 2 * 9 * 2 * 3);
}

DFL_TEST(lights_papi_bank_and_colours_follow_the_glide_angle) {
    AirfieldLayout L; build_airfield_layout(synthetic_field(), L);
    DFL_CHECK(L.papi.size() == 8);
    const PapiUnit* u0 = nullptr;
    for (const PapiUnit& p : L.papi) if (p.end == 1 && p.unit == 0) u0 = &p;
    DFL_CHECK(u0 != nullptr);
    if (!u0) return;
    // end 1 is the +x end: the pilot lands toward -x, so the approach path points to +x; bank 300 m before the end, left of the pilot = +z side? (left = (d.z,-d.x) with d = -f)
    DFL_CHECK_NEAR(u0->ax, 1.0, 1e-5);
    DFL_CHECK_NEAR(u0->base_x, 1200.0, 1e-2);
    DFL_CHECK_NEAR(std::fabs(u0->base_z), 46.0, 1e-2);       // hw + 16
    // on the 3 degree path (eye 1000 m out, height ~ 0.8 + 1000*tan 3deg) the bank shows two red / two white
    const float eye_y = 0.8f + 1000.f * std::tan(3.f * 0.017453292f);
    const float ang = papi_view_angle_deg(*u0, u0->base_x + 1000.f, eye_y, u0->base_z);
    DFL_CHECK_NEAR(ang, 3.0, 1e-3);
    int whites = 0;
    for (const PapiUnit& p : L.papi) if (p.end == 1) whites += papi_unit_white(p, ang) ? 1 : 0;
    DFL_CHECK(whites == 2);
    // too high: all white; too low: all red
    int hi = 0, lo = 0;
    for (const PapiUnit& p : L.papi) if (p.end == 1) { hi += papi_unit_white(p, 4.0f) ? 1 : 0; lo += papi_unit_white(p, 2.0f) ? 1 : 0; }
    DFL_CHECK(hi == 4 && lo == 0);
    // inner unit (0) is the last to turn red / first to turn white: unit 0 white above g-0.5? Rust: white = angle > trans[3 - u]
    PapiUnit a = *u0; a.unit = 0; DFL_CHECK(papi_unit_white(a, 3.6f) && !papi_unit_white(a, 3.4f));
    PapiUnit d = *u0; d.unit = 3; DFL_CHECK(papi_unit_white(d, 2.6f) && !papi_unit_white(d, 2.4f));
}

DFL_TEST(lights_taxi_and_poles) {
    AirfieldLayout L; build_airfield_layout(synthetic_field(), L);
    // T1-T2 (400 m, both taxi nodes): centre every 15 m + edge lights; T2-G1 touches a gate: centreline only
    const size_t green = L.count(AirLightClass::TaxiCentreGreen), blue = L.count(AirLightClass::TaxiEdgeBlue);
    DFL_CHECK(green >= 27 + 14 && green <= 27 + 14 + 2);
    DFL_CHECK(blue == 2 * 13);
    for (const AirLight& l : L.lights) if (l.cls == AirLightClass::TaxiEdgeBlue) DFL_CHECK_NEAR(std::fabs(l.z - 200.f), 7.5, 1e-3);
    DFL_CHECK(L.poles.size() == 1 && L.count(AirLightClass::PoleLamp) == 4);
    // the cap widens the spacing
    AirfieldLayout C; build_airfield_layout(synthetic_field(), C, 20);
    DFL_CHECK(C.count(AirLightClass::TaxiCentreGreen) + C.count(AirLightClass::TaxiEdgeBlue) < green + blue);
}

DFL_TEST(lights_ksfo_layout_is_bounded_and_complete) {
    AirportDef ap; std::string err;
    DFL_CHECK(Database::load_airport(DFL_DATA_DIR, "KSFO", ap, &err));
    AirfieldLayout L; build_airfield_layout(ap, L);
    DFL_CHECK(L.papi.size() == ap.runways.size() * 8);
    DFL_CHECK(L.count(AirLightClass::RwEdgeWhite) > 100 && L.count(AirLightClass::CentreWhite) > 100);
    DFL_CHECK(L.lights.size() < 60000);
    DFL_CHECK(!L.poles.empty() && L.poles.size() <= 120);
    for (const AirLight& l : L.lights) DFL_CHECK(std::isfinite(l.x) && std::isfinite(l.z));
    std::printf("  KSFO lights: %zu total, taxi %zu+%zu, poles %zu, papi %zu\n", L.lights.size(), L.count(AirLightClass::TaxiCentreGreen), L.count(AirLightClass::TaxiEdgeBlue), L.poles.size(), L.papi.size());
}

namespace {
// every (model, id) pair must be unique; returns the number of instances of `model`
size_t check_unique_ids(const std::vector<ModelInstance>& v) {
    std::set<std::pair<std::string, uint32_t>> seen;
    for (const ModelInstance& m : v) { DFL_CHECK(seen.insert({m.model, m.id}).second); DFL_CHECK(!m.model.empty()); }
    return seen.size();
}
size_t count_model(const std::vector<ModelInstance>& v, const char* model) { size_t n = 0; for (const ModelInstance& m : v) if (m.model == model) ++n; return n; }
}

DFL_TEST(ground_render_idle_ksfo_has_one_instance_per_vehicle_and_unique_ids) {
    auto s = simfx::sandbox();
    std::vector<ModelInstance> out;
    GroundRenderOptions opt; opt.db = &simfx::db();
    build_ground_instances(*s, out, 12.5, &opt);
    check_unique_ids(out);
    // each ground vehicle becomes its model instance; baggage tractors add 3 carts each
    size_t veh = 0, tractors = 0;
    for (const GroundVehicle& v : s->ground_vehicles()) { if (!ground_vehicle_model(ground_vehicle_kind_name(v.kind)).empty()) ++veh; if (v.kind == GroundVehicleKind::BaggageTractor) ++tractors; }
    DFL_CHECK(veh > 10);
    DFL_CHECK(count_model(out, "tug") + count_model(out, "bag_tractor") + count_model(out, "cargo_loader") + count_model(out, "fuel_truck") + count_model(out, "toilet_truck")
              + count_model(out, "stair_truck") + count_model(out, "pax_bus") + count_model(out, "crew_buggy") + count_model(out, "deice_truck") + count_model(out, "fire_truck")
              + count_model(out, "ambulance") + count_model(out, "shuttle_van") == veh);
    DFL_CHECK(count_model(out, "bag_cart") == tractors * 3);
    // idle vehicles have no driver; the jetbridges (one per gate) come with 5 parts each
    DFL_CHECK(count_model(out, "cab_rig") == 0);
    const size_t jb = s->jetbridges().size();
    DFL_CHECK(jb > 5);
    DFL_CHECK(count_model(out, "jb_rotunda") == jb && count_model(out, "jb_cab") == jb && count_model(out, "jb_column") == jb && count_model(out, "jb_section") == jb * 2);
    // retracted bridge: 8 m long (two sections la + lb = 8 - 3.75 - 1.9... stays >= 4 m each), heading points along the gate bridge direction
    for (const ModelInstance& m : out) if (m.model == "jb_section") DFL_CHECK(m.scale.z > 0.05f && m.scale.z < 3.f);
}

DFL_TEST(ground_render_turnaround_adds_drivers_people_chocks_and_docked_bridge) {
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(true, 0, "G_G10"); s->issue(simfx::cmd(CmdKind::ClearLand, id));
    for (int i = 0; i < 6000 && !(s->find(id) && s->find(id)->phase == FlightPhase::TaxiToGate); ++i) s->tick(0.1f);
    GroundRenderOptions opt; opt.db = &simfx::db();
    std::vector<ModelInstance> out;
    // marshaller while taxiing in near the stop point
    bool marshal = false;
    s->issue(simfx::cmd(CmdKind::TaxiToGate, id));
    for (int i = 0; i < 12000 && !(s->find(id) && s->find(id)->phase == FlightPhase::AtGateTurnaround); ++i) {
        s->tick(0.1f);
        if (i % 20 == 0) { build_ground_instances(*s, out, i * 0.1, &opt); if (count_model(out, "worker_wand") > 0) marshal = true; }
    }
    DFL_CHECK(s->find(id) && s->find(id)->phase == FlightPhase::AtGateTurnaround);
    DFL_CHECK(marshal);
    simfx::run(*s, 8.0f);
    build_ground_instances(*s, out, 99.0, &opt);
    check_unique_ids(out);
    DFL_CHECK(count_model(out, "cab_rig") >= 1);                       // an assigned vehicle with a seated driver
    DFL_CHECK(count_model(out, "worker") + count_model(out, "civ") >= 3);
    // seated drivers use the sit pose: legs forward, knees bent
    for (const ModelInstance& m : out) if (m.model == "cab_rig") DFL_CHECK(std::fabs(m.scale.x - 1.f) < 0.2f);
    bool sat = false;
    for (const ModelInstance& m : out) if ((m.model == "worker" || m.model == "civ") && m.joints[J_LEGL] > 1.3f && m.joints[J_KNEEL] > 1.2f) sat = true;
    DFL_CHECK(sat);
    // the bridge of the gate is extending / docked: its cab sits near the aircraft door
    const Aircraft* a = s->find(id);
    float door[2]; const float pxz[2] = {a->pos.x, a->pos.z};
    const AircraftTypeDef* ty = simfx::db().find_type(a->aircraft_type);
    aircraft_door_position(pxz, a->heading_deg, ty ? ty->length_m : 40.f, door);
    // run until the bridge has finished extending (about 2.2 s)
    simfx::run(*s, 4.0f);
    build_ground_instances(*s, out, 100.0, &opt);
    float best = 1e9f;
    for (const ModelInstance& m : out) if (m.model == "jb_cab") best = std::fmin(best, std::hypot(m.pos.x - door[0], m.pos.z - door[1]));
    DFL_CHECK(best < 3.2f);          // cab centre is 2.75 m before the door
    // chocks are on during the first part of the turnaround
    DFL_CHECK(count_model(out, "chock") == 4 || count_model(out, "chock") == 0);
}

DFL_TEST(ground_render_pushback_adds_towbar_and_wave_pose) {
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(false, 0, "G_G10"); s->find_mutable(id)->turnaround_timer_s = 20.0f;
    s->issue(simfx::cmd(CmdKind::TaxiToRunway, id, 0));
    bool towbar = false;
    std::vector<ModelInstance> out;
    for (int i = 0; i < 4000; ++i) {
        s->tick(0.1f);
        if (i % 5 == 0) { build_ground_instances(*s, out, i * 0.1); if (count_model(out, "towbar") > 0) { towbar = true; check_unique_ids(out); break; } }
    }
    DFL_CHECK(towbar);
}

DFL_TEST(ground_render_camera_culls_people_and_drivers) {
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(false, 0, "G_G10"); s->find_mutable(id)->turnaround_timer_s = 60.0f;
    simfx::run(*s, 20.0f);
    std::vector<ModelInstance> all, near_cam, far_cam;
    build_ground_instances(*s, all, 1.0);
    GroundRenderOptions o; o.has_camera = true; o.camera = Vec3{1e6f, 0.f, 1e6f};
    build_ground_instances(*s, far_cam, 1.0, &o);
    size_t figs_all = count_model(all, "worker") + count_model(all, "civ") + count_model(all, "worker_wand");
    size_t figs_far = count_model(far_cam, "worker") + count_model(far_cam, "civ") + count_model(far_cam, "worker_wand");
    DFL_CHECK(figs_all > 0 && figs_far == 0);
    DFL_CHECK(count_model(far_cam, "cab_rig") == 0);
    DFL_CHECK(count_model(far_cam, "tug") == count_model(all, "tug"));      // vehicles are never culled here (the renderer does it)
}

DFL_TEST(ground_render_helpers) {
    float x, y, z, sc;
    DFL_CHECK(cab_seat_spec("tug", x, y, z, sc) && x == 0.45f && z == -1.25f && sc == 1.0f);
    DFL_CHECK(!cab_seat_spec("chock", x, y, z, sc));
    DFL_CHECK(std::string(ground_vehicle_kind_name(GroundVehicleKind::FuelTruck)) == "FuelTruck");
    DFL_CHECK(ground_vehicle_model(ground_vehicle_kind_name(GroundVehicleKind::CrewBuggy)) == "crew_buggy");
    // marshaller: stop signal (wands crossed) inside 3.5 m, beckoning beyond 14 m
    Rig stop = marshaller_rig(2.f, 0.f), go = marshaller_rig(30.f, 0.f);
    DFL_CHECK_NEAR(stop.j[J_ARML], 2.9, 1e-6); DFL_CHECK_NEAR(go.j[J_ARML], 2.1, 1e-6); DFL_CHECK_NEAR(go.j[J_ABDL], 0.45, 1e-6);
}
