// Comms facade: situation -> text -> queue, per-tick flow the game mode uses.
#include "tests/test_main.h"
#include "Dfl/comms.h"
using namespace dfl;

namespace {
AirportDef ksfo() { AirportDef a; std::string err; Database::load_airport(DFL_DATA_DIR, "KSFO", a, &err); return a; }
Aircraft heavy_ac() { Aircraft a; a.id = 7; a.radio_callsign = "UNITED 889 Heavy"; a.aircraft_type = "B777"; a.assigned_runway = 0; a.squawk = 4312; a.assigned_gate_id = "G10"; return a; }
bool has(const std::string& s, const std::string& t) { return s.find(t) != std::string::npos; }
}

DFL_TEST(comms_command_to_exchange_and_queue) {
    AirportDef ap = ksfo(); Comms c; CommsWorld w; w.airport = &ap; w.clock_min = 1020;
    Aircraft ac = heavy_ac(); Command cmd; cmd.kind = CmdKind::ClearLand; cmd.aircraft_id = ac.id; cmd.runway_idx = 0;
    Exchange ex; CommandDetail d;
    DFL_CHECK(c.say_command(cmd, ac, d, w, &ex));
    DFL_CHECK(has(ex.call, "cleared to land") && has(ex.call, ap.runways[0].designator_a) && ex.speaker == "Tower" && ex.badge == "CLEARANCE");
    DFL_CHECK(c.captions.pending.size() == 2);                       // call + chained readback
    cmd.kind = CmdKind::ShooRunwayPark; DFL_CHECK(!c.say_command(cmd, ac, d, w));
    std::vector<std::string> order;
    for (int i = 0; i < 400; ++i) { c.tick(0.05f); for (auto& tx : c.take_started()) { order.push_back(tx.speaker); DFL_CHECK(tx.channel == "RADIO"); c.set_spoken_duration(tx.id, 2.0f); } }
    DFL_CHECK(order.size() == 2 && order[0] == "Tower" && order[1] == ac.radio_callsign);
}

DFL_TEST(comms_taxi_command_uses_route_detail) {
    AirportDef ap = ksfo(); Comms c; CommsWorld w; w.airport = &ap;
    Aircraft ac = heavy_ac(); Command cmd; cmd.kind = CmdKind::TaxiRoute;
    CommandDetail d; d.to_gate = "G10"; d.via = {"A", "B"}; HoldShortPoint hs; hs.rwy = "28L"; hs.node = "N1"; d.hold_short = hs;
    Exchange ex; DFL_CHECK(c.say_command(cmd, ac, d, w, &ex));
    DFL_CHECK(ex.speaker == "Ground" && has(ex.call, "taxi to gate G10 via A, B, hold short of runway 28L"));
}

DFL_TEST(comms_new_aircraft_emergency_and_ingest) {
    AirportDef ap = ksfo(); Comms c; CommsWorld w; w.airport = &ap; Aircraft ac = heavy_ac();
    c.say_new_aircraft(ac, true, w); c.tick(0.05f);
    DFL_CHECK(c.captions.active.size() == 1 && c.captions.active[0].badge == "APPROACH" && has(c.captions.active[0].text, ac.radio_callsign));
    ac.emergency = EmergencyKind::EngineFire; c.set_swearing(false); c.say_emergency(ac, w);
    DFL_CHECK(!c.captions.pending.empty() && c.captions.pending.back().priority == TxPriority::Emergency && has(c.captions.pending.back().text, "MAYDAY"));
    std::vector<RadioEvent> evs(2);
    evs[0].from = RadioEvent::From::Aircraft; evs[0].callsign = "DELTA 12"; evs[0].text = "Tower, Delta twelve holding short"; evs[0].urgent = false;
    evs[1].from = RadioEvent::From::Tower; evs[1].text = "Delta twelve, hold position"; evs[1].urgent = true;
    c.ingest(evs, 1000);
    bool pilot = false, tower = false;
    for (auto& p : c.captions.pending) { if (p.speaker == "DELTA 12") pilot = p.kind == SpeakerKind::Pilot && p.priority == TxPriority::Routine; if (p.speaker == "Tower") tower = p.kind == SpeakerKind::Controller && p.priority == TxPriority::Instruction; }
    DFL_CHECK(pilot && tower);
}

DFL_TEST(comms_uncorrected_readback_flows_to_expired_list) {
    AirportDef ap = ksfo(); Comms c; CommsWorld w; w.airport = &ap; w.difficulty = 1.0f;
    for (int i = 0; i < 60; ++i) c.exchange_text("UNITED " + std::to_string(i), Instr::clear_land(ap.runways[0].designator_a), w);
    for (int i = 0; i < 20; ++i) c.tick(1.0f);
    DFL_CHECK(c.take_expired_corrections().empty());
    for (int i = 0; i < 10; ++i) c.tick(1.0f);
    DFL_CHECK(c.take_expired_corrections().size() >= 5); DFL_CHECK(c.take_expired_corrections().empty());
}

DFL_TEST(comms_text_helpers) {
    DFL_CHECK(Comms::atis_update_text('C', WeatherType::Rain, 270.4f, 11.9f, 29.82f) == "Information C \xE2\x80\x94 Weather Rain, wind 270@11kt, altimeter 29.82\" Hg.");
    DFL_CHECK(Comms::shift_handoff_text(ShiftPeriod::Night, 'B', 30.01f) == "Night Shift underway \xE2\x80\x94 Information B current, altimeter 30.01\" Hg.");
    AirportDef ap = ksfo(); DFL_CHECK(runway_label(ap, 1, true) == ap.runways[1].designator_b && runway_label(ap, 1000) == runway_label(ap, 1000 % static_cast<int>(ap.runways.size())));
    DFL_CHECK(std::string(emergency_key(EmergencyKind::RadioBlackout)) == "NORDO" && std::string(emergency_key(EmergencyKind::None)).empty());
    Comms c; CommsWorld w; w.airport = &ap; Aircraft ac = heavy_ac();
    c.say_emergency_resolved(ac.radio_callsign, w); c.tick(0.05f);
    DFL_CHECK(c.captions.active.size() == 1 && !c.captions.active[0].spoken && c.take_started().empty());
}
