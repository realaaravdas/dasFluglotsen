// Tests for the plain-C++ UI logic in Source/DasFluglotsen/UI/Logic. The .cpp files are included directly because the
// coretests Makefile only globs Dfl/ and tests/ (the Unreal build compiles them as normal translation units).
#include "UI/Logic/UiModel.cpp"
#include "UI/Logic/UiOps.cpp"
#include "UI/Logic/UiRadar.cpp"
#include "tests/test_main.h"
#include <map>

using namespace dfl_ui;

namespace {
// Small fake taxi network:   A --(A)-- B --(A)-- C --(B)-- D
//                                      |(K)
//                                      E ---(RWY 28R)--- F
struct FakeGraph : TaxiGraph {
    std::map<std::string, dfl::Vec2> pos;
    std::map<std::string, std::vector<std::pair<std::string, std::string>>> adj;   // node -> (neighbour, label)
    void edge(const std::string& a, const std::string& b, const std::string& label) { adj[a].push_back({b, label}); adj[b].push_back({a, label}); }
    FakeGraph() {
        pos["A"] = {0, 0}; pos["B"] = {100, 0}; pos["C"] = {200, 0}; pos["D"] = {300, 0}; pos["E"] = {100, 100}; pos["F"] = {100, 400};
        edge("A", "B", "A"); edge("B", "C", "A"); edge("C", "D", "B"); edge("B", "E", "K"); edge("E", "F", "28R");
    }
    std::vector<std::string> neighbors(const std::string& n) const override {
        std::vector<std::string> v; auto it = adj.find(n); if (it != adj.end()) for (auto& p : it->second) v.push_back(p.first); return v;
    }
    bool node_pos(const std::string& n, dfl::Vec2& out) const override { auto it = pos.find(n); if (it == pos.end()) return false; out = it->second; return true; }
    std::string edge_label(const std::string& a, const std::string& b) const override {
        auto it = adj.find(a); if (it != adj.end()) for (auto& p : it->second) if (p.first == b) return p.second; return "";
    }
    std::string validate_route(const std::vector<std::string>&) const override { return ""; }
};
dfl::Aircraft make_ac(uint32_t id, dfl::FlightPhase ph) { dfl::Aircraft a; a.id = id; a.callsign = "DLH" + std::to_string(id); a.phase = ph; return a; }
dfl::AirportDef make_airport() {
    dfl::AirportDef ap; dfl::RunwayDef r; r.name = "28"; r.designator_a = "28R"; r.designator_b = "10L"; r.heading_deg = 90; r.length_m = 3000; ap.runways.push_back(r); return ap;
}
}

DFL_TEST(ui_status_model) {
    dfl::Aircraft a = make_ac(1, dfl::FlightPhase::TaxiToGate); a.taxi_cleared = false;
    Status s = status_of(a); DFL_CHECK(s.short_text == "WAIT TAXI"); DFL_CHECK(s.sev == Sev::Alert); DFL_CHECK(s.waiting);
    a.taxi_cleared = true; a.hold_msg = "holding short, request to cross runway 28R";
    s = status_of(a); DFL_CHECK(s.short_text == "HOLD XING");
    a.hold_msg = "end of route: request further taxi"; DFL_CHECK(status_of(a).short_text == "ROUTE ENDS");
    a.hold_msg = "holding, continue taxi?"; DFL_CHECK(status_of(a).short_text == "HOLD SHORT");
    a.hold_msg.clear(); a.current_taxiway = "B"; s = status_of(a); DFL_CHECK(s.short_text == "TAXI B"); DFL_CHECK(!s.waiting);
    dfl::Aircraft g = make_ac(2, dfl::FlightPhase::AtGateTurnaround); g.turnaround_timer_s = 125;
    DFL_CHECK(status_of(g).short_text == "TURN 2:05"); g.turnaround_timer_s = 0; DFL_CHECK(status_of(g).short_text == "READY PUSH");
    g.pushback_cleared = true; DFL_CHECK(status_of(g).short_text == "PUSH");
    dfl::Aircraft f = make_ac(3, dfl::FlightPhase::FinalApproach); DFL_CHECK(status_of(f).short_text == "REQ LAND");
    f.cleared_to_land = true; DFL_CHECK(status_of(f).short_text == "FINAL");
    DFL_CHECK(status_of(make_ac(4, dfl::FlightPhase::InboundApproach)).short_text == "INBOUND");
    DFL_CHECK(status_of(make_ac(5, dfl::FlightPhase::HoldShort)).short_text == "HOLD DEP");
    DFL_CHECK(status_of(make_ac(6, dfl::FlightPhase::Climbout)).short_text == "CLIMBOUT");
    DFL_CHECK(lane_of(dfl::FlightPhase::GoAround) == Lane::Arrival); DFL_CHECK(lane_of(dfl::FlightPhase::Pushback) == Lane::Ground);
    DFL_CHECK(lane_of(dfl::FlightPhase::TakeoffRoll) == Lane::Departure);
}

DFL_TEST(ui_actions_follow_phase_and_difficulty) {
    dfl::AirportDef ap = make_airport(); dfl::Difficulty easy; easy.level = 0.3f; dfl::Difficulty hard; hard.level = 0.6f;
    dfl::Aircraft f = make_ac(7, dfl::FlightPhase::FinalApproach);
    auto v = actions_for(ap, easy, f);
    DFL_CHECK(v.size() == 2); DFL_CHECK(v[0].label == "Clear to land 28R"); DFL_CHECK(v[0].cmd.kind == dfl::CmdKind::ClearLand); DFL_CHECK(v[0].cmd.aircraft_id == 7);
    DFL_CHECK(v[1].label == "Go around" && v[1].cmd.kind == dfl::CmdKind::GoAround);
    f.cleared_to_land = true; DFL_CHECK(actions_for(ap, easy, f).size() == 1);
    dfl::Aircraft t = make_ac(8, dfl::FlightPhase::TaxiToRunway); t.taxi_cleared = false;
    auto te = actions_for(ap, easy, t); auto th = actions_for(ap, hard, t);
    DFL_CHECK(te.size() == 2 && te[0].is_route && te[1].label == "Auto taxi to runway");      // auto_taxi = level < 0.45
    DFL_CHECK(th.size() == 1 && th[0].is_route);                                                // acceptance test (4)
    dfl::Aircraft h = make_ac(9, dfl::FlightPhase::HoldShort);
    auto hv = actions_for(ap, easy, h); DFL_CHECK(hv.size() == 2 && hv[0].cmd.kind == dfl::CmdKind::LineUpAndWait && hv[1].cmd.kind == dfl::CmdKind::ClearTakeoff);
    h.phase = dfl::FlightPhase::LineUpAndWait; DFL_CHECK(actions_for(ap, easy, h).size() == 1);
    dfl::Aircraft e = make_ac(10, dfl::FlightPhase::Climbout); e.emergency = dfl::EmergencyKind::EngineFire;
    auto ev = actions_for(ap, easy, e); DFL_CHECK(ev.size() == 1 && ev[0].cmd.kind == dfl::CmdKind::GrantEmergencyPriority);
}

DFL_TEST(ui_radar_zoom_keeps_cursor_point_fixed) {
    RadarView v; v.width_px = 1000; v.height_px = 700; v.centre = {123, -45}; v.zoom = 0.2f; v.fit_zoom = 0.2f;
    Pt cur{730, 210}; dfl::Vec2 before = v.screen_to_world(cur);
    v.zoom_about(cur, 3.0f); Pt after = v.world_to_screen(before);
    DFL_CHECK_NEAR(after.x, cur.x, 0.5); DFL_CHECK_NEAR(after.y, cur.y, 0.5); DFL_CHECK(v.zoom > 0.2f);
    v.zoom_about(cur, -100.0f); DFL_CHECK_NEAR(v.zoom, v.min_zoom(), 1e-6);
    v.zoom_about(cur, 100.0f); DFL_CHECK_NEAR(v.zoom, 6.0, 1e-6);
    Pt c0 = v.world_to_screen(v.centre); DFL_CHECK_NEAR(c0.x, 500, 1e-3); DFL_CHECK_NEAR(c0.y, 350, 1e-3);
}
DFL_TEST(ui_radar_pan_and_fit) {
    RadarView v; v.width_px = 800; v.height_px = 400; v.zoom = 0.5f; v.centre = {0, 0};
    v.pan_pixels(50, -20); DFL_CHECK_NEAR(v.centre.x, -100, 1e-3); DFL_CHECK_NEAR(v.centre.z, 40, 1e-3);
    v.fit_to({-1000, -500}, {1000, 500}); DFL_CHECK_NEAR(v.zoom, std::min(800 / 2000.0, 400 / 1000.0) * 0.88, 1e-4);
    DFL_CHECK(!v.need_fit); DFL_CHECK_NEAR(v.centre.x, 0, 1e-3);
    dfl::AirportDef ap = make_airport(); dfl::Vec2 mn, mx; DFL_CHECK(airport_bounds(ap, mn, mx)); DFL_CHECK_NEAR(mx.x - mn.x, 3000, 1.0);
    dfl::Vec2 a, b; runway_ends(ap.runways[0], a, b); DFL_CHECK(a.x > b.x);                 // heading 90 = east: end A is east
}
DFL_TEST(ui_pick_aircraft_and_node) {
    RadarView v; v.width_px = 400; v.height_px = 400; v.zoom = 1; v.centre = {0, 0};
    std::vector<dfl::Aircraft> ac = {make_ac(1, dfl::FlightPhase::TaxiToGate), make_ac(2, dfl::FlightPhase::TaxiToGate)};
    ac[0].pos = {10, 0, 10}; ac[1].pos = {50, 0, 50};
    DFL_CHECK(pick_aircraft(v, ac, {200 + 12, 200 + 12}, 24) == 1); DFL_CHECK(pick_aircraft(v, ac, {200 + 52, 200 + 49}, 24) == 2);
    DFL_CHECK(pick_aircraft(v, ac, {5, 5}, 24) == 0);
    dfl::AirportDef ap; dfl::TaxiNodeDef n; n.id = "N1"; n.pos = {30, 30}; ap.taxi_nodes.push_back(n);
    DFL_CHECK(pick_node(v, ap, {231, 229}, 14) == "N1"); DFL_CHECK(pick_node(v, ap, {300, 300}, 14).empty());
}
DFL_TEST(ui_shortest_path_and_route_builder) {
    FakeGraph g;
    auto p = shortest_path(g, "A", "D"); DFL_CHECK(p.size() == 4 && p[0] == "A" && p[3] == "D");
    DFL_CHECK(shortest_path(g, "A", "Z").empty());
    RouteDraft r; r.begin(42, "A"); DFL_CHECK(r.active && r.nodes.size() == 1 && !r.can_issue());
    DFL_CHECK(r.click_node(g, "B")); DFL_CHECK(r.nodes.size() == 2 && r.can_issue());          // adjacent -> append
    r.hover(g, "D"); DFL_CHECK(r.preview.size() == 3 && r.preview[0] == "B" && r.preview.back() == "D");   // far -> preview from route end
    r.hover(g, "C"); DFL_CHECK(r.preview.empty());                                              // adjacent -> no preview
    DFL_CHECK(r.click_node(g, "D")); DFL_CHECK(r.nodes.size() == 4 && r.nodes[2] == "C");       // far click appends shortest path
    DFL_CHECK(r.click_node(g, "B")); DFL_CHECK(r.nodes.size() == 2);                            // click node in route truncates
    DFL_CHECK(r.undo()); DFL_CHECK(r.nodes.size() == 1); DFL_CHECK(!r.undo()); DFL_CHECK(!r.can_issue());   // acceptance (3)
    r.click_node(g, "D"); dfl::Command c = r.build_command();
    DFL_CHECK(c.kind == dfl::CmdKind::TaxiRoute && c.aircraft_id == 42 && c.nodes.size() == 4);
    // hold short marker
    dfl::Difficulty d; d.level = 0.4f; DFL_CHECK(!r.can_place_hold(d)); d.level = 0.6f; DFL_CHECK(r.can_place_hold(d));
    r.placing_hold = true; DFL_CHECK(!r.click_node(g, "A"));                                    // start node cannot hold
    DFL_CHECK(r.click_node(g, "C")); DFL_CHECK(r.hold_short == "C" && !r.placing_hold);
    r.undo(); DFL_CHECK(r.hold_short == "C"); r.undo(); DFL_CHECK(r.hold_short.empty());
    r.clear_keep_start(); DFL_CHECK(r.nodes.size() == 1); r.cancel(); DFL_CHECK(!r.active);
}
DFL_TEST(ui_route_phraseology) {
    FakeGraph g; std::vector<std::string> rw = {"28R", "10L", "28"};
    DFL_CHECK(route_readout(g, {"A"}, "", rw) == "Select the first taxiway segment on the radar");
    DFL_CHECK(route_readout(g, {"A", "B", "C", "D"}, "", rw) == "Taxi via Alpha, Bravo");
    DFL_CHECK(route_readout(g, {"A", "B", "C", "D"}, "", rw, "", ", to gate G10") == "Taxi via Alpha, Bravo, to gate G10");
    DFL_CHECK(route_readout(g, {"A", "B", "E", "F"}, "", rw) == "Taxi via Alpha, Kilo, backtrack runway 28R");
    DFL_CHECK(route_readout(g, {"B", "E", "F"}, "", rw).find("cross runway") == std::string::npos);   // 300 m > 260 -> backtrack
    DFL_CHECK(route_readout(g, {"A", "B", "C", "D"}, "C", rw).find("hold short") != std::string::npos);
    DFL_CHECK_NEAR(route_length_m(g, {"A", "B", "C"}), 200, 1e-3);
    DFL_CHECK(phonetic("B4") == "Bravo Four"); DFL_CHECK(phonetic("ALPHA1") == "ALPHA1"); DFL_CHECK(phonetic("9") == "Niner");
    std::vector<std::string> rl = runway_labels_of(make_airport()); DFL_CHECK(rl.size() == 3);
}
DFL_TEST(ui_formatting) {
    DFL_CHECK(time_str(14.25f) == "14:15"); DFL_CHECK(time_str(23.99f) == "23:59"); DFL_CHECK(time_str(-1.0f) == "23:00");
    DFL_CHECK(atis_letter(0) == "A"); DFL_CHECK(atis_letter(27) == "B"); DFL_CHECK(heading3(90) == "090"); DFL_CHECK(heading3(0) == "360");
    DFL_CHECK(wind_str(280, 12) == "280/12 kt");
    DFL_CHECK(atis_text("KSFO", 2, dfl::WeatherType::Fog, 280, 8, 29.92f) ==
              "KSFO ATIS information C.  Fog.  Wind 280 at 8 kt.  Visibility 1600 m.  Altimeter 29.92 inHg.");
    DFL_CHECK(altitude_ft_str(100.0f) == "330");
    DFL_CHECK(std::string(difficulty_name(0.19f)) == "Trainee"); DFL_CHECK(std::string(difficulty_name(0.2f)) == "Controller");
    DFL_CHECK(std::string(difficulty_name(0.45f)) == "Senior Controller"); DFL_CHECK(std::string(difficulty_name(0.7f)) == "Supervisor");
    DFL_CHECK(std::string(difficulty_name(0.95f)) == "Realistic Hell");
    DFL_CHECK_NEAR(traffic_mult(0.4f), 0.89, 1e-5);
    dfl::Rgb c0 = tier_color(0), c1 = tier_color(1); DFL_CHECK_NEAR(c0.g, 222 / 255.0, 1e-4); DFL_CHECK_NEAR(c1.r, 250 / 255.0, 1e-4);
    DFL_CHECK(reputation_class(92) == 2 && reputation_class(70) == 1 && reputation_class(40) == 0);
    std::string k, t; DFL_CHECK(parse_prompt("[E] Yosemite Open door", k, t) && k == "E" && t == "Open door"); DFL_CHECK(!parse_prompt("hello", k, t));
    DFL_CHECK(looks_like_save_code("  DFL1:abcd\n")); DFL_CHECK(!looks_like_save_code("DFL1:")); DFL_CHECK(!looks_like_save_code("xyz"));
}
DFL_TEST(ui_captions) {
    CaptionLog log; DFL_CHECK(log.active().empty());
    log.push(CaptionChannel::Radio, "TWR", "Tower", "Lufthansa one two three, cleared to land runway two eight right"); unsigned v0 = log.version();
    DFL_CHECK(log.active().size() == 1); DFL_CHECK(log.active()[0].ttl >= 2.5f);
    log.tick(1.0f); DFL_CHECK(log.version() == v0); log.tick(20.0f); DFL_CHECK(log.active().empty()); DFL_CHECK(log.version() != v0);
    for (int i = 0; i < 6; ++i) log.push(CaptionChannel::Local, "", "Colleague", "hi");
    DFL_CHECK(log.active().size() == CaptionLog::kMaxActive); DFL_CHECK(log.history().size() == 7);
    for (int i = 0; i < 100; ++i) { log.push(CaptionChannel::Local, "", "x", "y"); }
    DFL_CHECK(log.history().size() == CaptionLog::kMaxHistory);
    dfl::RadioEvent e; e.from = dfl::RadioEvent::From::Aircraft; e.callsign = "Speedbird 12"; e.text = "Tower, ready"; e.urgent = true; log.push_radio(e);
    DFL_CHECK(log.active().back().speaker == "Speedbird 12" && log.active().back().emergency);
}
DFL_TEST(ui_selection_and_waiting_lists) {
    std::vector<dfl::Aircraft> ac = {make_ac(1, dfl::FlightPhase::Climbout), make_ac(2, dfl::FlightPhase::TaxiToGate), make_ac(3, dfl::FlightPhase::FinalApproach)};
    ac[1].taxi_cleared = false; ac[1].wait_s = 10; ac[2].wait_s = 50;
    DFL_CHECK(choose_selected(ac, 0) == 3);                       // longest waiting
    DFL_CHECK(choose_selected(ac, 1) == 1);                       // current kept
    ac[0].phase = dfl::FlightPhase::Departed; DFL_CHECK(choose_selected(ac, 1) == 3);
    auto rows = waiting_rows(ac); DFL_CHECK(rows.size() == 2 && rows[0].id == 3); DFL_CHECK(waiting_urgency(rows) == 1);
    ac[2].wait_s = 121; DFL_CHECK(waiting_urgency(waiting_rows(ac)) == 2);
    DFL_CHECK(count_waiting(ac) == 2);
    std::vector<uint32_t> arr = lane_ids(ac, Lane::Arrival); DFL_CHECK(arr.size() == 1 && arr[0] == 3);
    DFL_CHECK(cycle_selected(ac, 3, 1) == 1); DFL_CHECK(cycle_selected(ac, 1, -1) == 3);
    // aircraft with Alert but short wait still listed
    ac[1].wait_s = 0; DFL_CHECK(waiting_rows(ac).size() == 2);
}
DFL_TEST(ui_menu_filters) {
    std::vector<dfl::AirportSummary> idx(3);
    idx[0].icao = "KSFO"; idx[0].iata = "SFO"; idx[0].city = "San Francisco"; idx[0].country = "USA"; idx[0].region = dfl::RegionTag::US; idx[0].runways = 4;
    idx[1].icao = "EGLL"; idx[1].iata = "LHR"; idx[1].city = "London"; idx[1].country = "UK"; idx[1].region = dfl::RegionTag::UK; idx[1].runways = 2;
    idx[2].icao = "ESSA"; idx[2].region = dfl::RegionTag::Sweden;
    auto all = filter_airports(idx, -1); DFL_CHECK(all.size() == 3 && idx[all[0].index].icao == "EGLL");
    DFL_CHECK(all[0].label == "EGLL (LHR)  London, UK   2 RWY");
    auto sw = filter_airports(idx, (int)dfl::RegionTag::Sweden); DFL_CHECK(sw.size() == 1 && idx[sw[0].index].icao == "ESSA");   // acceptance (3)
}
DFL_TEST(ui_tutorial_state_machine) {
    Tutorial t; DFL_CHECK(!t.active()); t.start(); DFL_CHECK(t.step == 0 && t.current() != nullptr);
    DFL_CHECK(Tutorial::step_count() == 15);
    t.next(); t.next(); t.next(); t.next(); DFL_CHECK(t.step == 4 && t.current()->wait_computer_open);
    DFL_CHECK(t.waiting_for_computer(false)); t.on_computer_state(false); DFL_CHECK(t.step == 4);
    t.on_computer_state(true); DFL_CHECK(t.step == 5);                                          // acceptance (2)
    t.prev(); DFL_CHECK(t.step == 3);                                                           // skips the wait step going back
    t.step = 14; t.next(); DFL_CHECK(!t.active());
    t.start(); t.skip(); DFL_CHECK(!t.active());                                                // acceptance (3)
}
DFL_TEST(ui_hotkey_routing) {
    UiFlags f; f.in_game = true;
    DFL_CHECK(route_key(UiKey::Tab, f) == UiAct::ToggleComputer); DFL_CHECK(route_key(UiKey::Escape, f) == UiAct::TogglePause);
    DFL_CHECK(route_key(UiKey::Num1, f) == UiAct::HudAction1); DFL_CHECK(route_key(UiKey::Num2, f) == UiAct::HudAction2);
    f.computer_open = true; f.radar_tab = true; DFL_CHECK(route_key(UiKey::Tab, f) == UiAct::CloseComputer);
    DFL_CHECK(route_key(UiKey::Escape, f) == UiAct::CloseComputer); DFL_CHECK(route_key(UiKey::Backspace, f) == UiAct::None);
    f.route_active = true; DFL_CHECK(route_key(UiKey::Backspace, f) == UiAct::RouteUndo); DFL_CHECK(route_key(UiKey::Escape, f) == UiAct::CloseRouteBuilder);
    f.route_placing_hold = true; DFL_CHECK(route_key(UiKey::Escape, f) == UiAct::CancelRouteHold);
    f.text_focused = true; DFL_CHECK(route_key(UiKey::Num1, f) == UiAct::None); DFL_CHECK(route_key(UiKey::Escape, f) == UiAct::CancelRouteHold);
    f.text_focused = false; f.pause_open = true; DFL_CHECK(route_key(UiKey::Escape, f) == UiAct::ClosePause); DFL_CHECK(route_key(UiKey::Tab, f) == UiAct::None);
    UiFlags m; m.in_game = false; DFL_CHECK(route_key(UiKey::Tab, m) == UiAct::None); DFL_CHECK(route_key(UiKey::Escape, m) == UiAct::None);
}
