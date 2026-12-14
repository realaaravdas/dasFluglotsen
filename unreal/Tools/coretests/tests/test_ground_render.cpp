// Tests for Dfl/ground_render_lights.h (airfield light layout) and Dfl/ground_render.h (ground instances).
#include "tests/test_main.h"
#include "Dfl/ground_render_lights.h"
#include "Dfl/types.h"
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
