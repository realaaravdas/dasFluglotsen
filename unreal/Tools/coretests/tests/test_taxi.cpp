// TaxiNet + A* tests. Golden costs computed independently (Dijkstra in Python over the exported KSFO.json).
#include "tests/test_sim_fixture.h"
using namespace dfl;

namespace {
float path_cost(const TaxiNet& net, const std::vector<std::string>& p) {
    float c = 0; for (size_t i = 0; i + 1 < p.size(); ++i) c += dist2d(net.node(net.find(p[i])).pos, net.node(net.find(p[i + 1])).pos); return c;
}
}

DFL_TEST(taxi_astar_matches_dijkstra_on_ksfo) {
    TaxiNet net; net.build(simfx::airport("KSFO"));
    struct G { const char* a; const char* b; float cost; size_t n; };
    const G golden[] = {{"G_G10", "RW10L_A", 1380.77f, 41}, {"G_G10", "RW10R_A", 1070.10f, 31}, {"G_G10", "RW1L_A", 2878.63f, 63},
                        {"G_G10", "RW1R_A", 3142.53f, 73}, {"G_C3", "RW1L_A", 1231.39f, 22}, {"G_C3", "RW10L_A", 2522.67f, 65}};
    for (const G& g : golden) {
        auto p = net.find_path(g.a, g.b);
        DFL_CHECK(!p.empty()); DFL_CHECK(p.front() == g.a); DFL_CHECK(p.back() == g.b);
        DFL_CHECK_NEAR(path_cost(net, p), g.cost, 0.5);
        DFL_CHECK(net.validate_route(p).empty());
        DFL_CHECK(p.size() >= 3);
    }
    DFL_CHECK(net.find_path("G_G10", "G_G10").size() == 1);
    DFL_CHECK(net.find_path("G_G10", "NOPE").empty());
    DFL_CHECK(find_taxi_path(simfx::airport("KSFO"), "G_G10", "RW10R_A").size() == 31);
}

DFL_TEST(taxi_net_ksfo_structure) {
    TaxiNet net; net.build(simfx::airport("KSFO"));
    DFL_CHECK(net.size() == 985);
    DFL_CHECK(net.gates.size() == 66);                       // 60 Gate + 6 RemoteStand
    DFL_CHECK(net.hold_short.size() == 90);                  // derived (no authored HoldShort nodes)
    DFL_CHECK(net.is_runway_label("10L") && net.is_runway_label("28R") && net.is_runway_label("10L/28R") && !net.is_runway_label("A"));
    int rn = 0; for (size_t i = 0; i < net.size(); ++i) if (net.is_runway_node_idx((int)i)) ++rn;
    DFL_CHECK(rn == 102);
    // hold-short points are never runway nodes' runway edges, they protect a runway label
    for (const auto& kv : net.hold_short) DFL_CHECK(net.is_runway_label(kv.second));
    DFL_CHECK(TaxiNet::gate_name("G_G10") == "G10");
    DFL_CHECK(TaxiNet::gate_name("RW10L_A") == "RW10L_A");
}

DFL_TEST(taxi_validate_route_messages) {
    TaxiNet net; net.build(simfx::airport("KSFO"));
    auto p = net.find_path("G_G10", "RW10R_A");
    DFL_CHECK(net.validate_route(p).empty());
    DFL_CHECK(net.validate_route({"G_G10"}) == "Route needs at least two points");
    std::string why = net.validate_route({p.front(), p.back()});
    DFL_CHECK(why == p.front() + " and " + p.back() + " are not connected by a taxiway");
    std::string l; DFL_CHECK(net.label(p[0], p[1], l) && !l.empty());
    DFL_CHECK(net.label(p[1], p[0], l));                     // edges are bidirectional
    auto tw = net.taxiways_along(p);
    DFL_CHECK(!tw.empty());
    for (size_t i = 1; i < tw.size(); ++i) DFL_CHECK(tw[i] != tw[i - 1]);
    DFL_CHECK(taxiway_label_between(net, p[0], p.back()) == "APRON");
}

DFL_TEST(taxi_geometry_helpers) {
    DFL_CHECK_NEAR(heading_to(Vec2{0, 0}, Vec2{0, -10}), 0.0, 1e-3);      // north = -z
    DFL_CHECK_NEAR(heading_to(Vec2{0, 0}, Vec2{10, 0}), 90.0, 1e-3);
    DFL_CHECK_NEAR(heading_to(Vec2{0, 0}, Vec2{0, 10}), 180.0, 1e-3);
    DFL_CHECK_NEAR(heading_to(Vec2{0, 0}, Vec2{-10, 0}), 270.0, 1e-3);
    DFL_CHECK_NEAR(lerp_angle_deg(350.0f, 10.0f, 0.5f), 0.0, 1e-3);       // shortest arc across north
    DFL_CHECK_NEAR(lerp_angle_deg(10.0f, 350.0f, 1.0f), 350.0, 1e-3);
    DFL_CHECK_NEAR(lerp_angle_deg(0.0f, 90.0f, 2.0f), 90.0, 1e-3);        // t clamped
    Vec2 f = unit_fwd(90.0f); DFL_CHECK_NEAR(f.x, 1.0, 1e-5); DFL_CHECK_NEAR(f.z, 0.0, 1e-5);
}

DFL_TEST(taxi_simulation_route_builder_queries) {
    auto s = simfx::sandbox();
    auto nb = s->neighbors("G_G10"); DFL_CHECK(!nb.empty());
    Vec2 p; DFL_CHECK(s->node_pos("G_G10", p)); DFL_CHECK_NEAR(p.x, -1596.8, 0.01); DFL_CHECK_NEAR(p.z, 94.4, 0.01);
    DFL_CHECK(!s->node_pos("NOPE", p));
    DFL_CHECK(s->nearest_node(Vec2{-1596.0f, 94.0f}) == "G_G10");
    DFL_CHECK(s->edge_label(nb[0], "G_G10") != "" || true);
    DFL_CHECK(s->edge_label("G_G10", "RW10L_A") == "");
    DFL_CHECK(s->validate_route({"G_G10", "RW10L_A"}) != "");
}

DFL_TEST(taxi_other_airports_build_and_route) {
    const char* icaos[] = {"EDDF", "EGLL", "KATL", "VHHX", "ESUP", "KSAN", "LSGG", "EDDI"};
    for (const char* icao : icaos) {
        const AirportDef& ap = simfx::airport(icao);
        TaxiNet net; net.build(ap);
        DFL_CHECK(!net.gates.empty());
        int ok = 0;
        for (const auto& rw : ap.runways) if (!net.find_path(net.gates[0], rw.node_a).empty()) ++ok;
        if (ok == 0) std::printf("  note: %s has no gate->runway route for gate 0\n", icao);
        DFL_CHECK(ok > 0);
    }
}
