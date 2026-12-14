// Ground ops (F-GROUND-01): choreography golden values, fleet sizes, dispatch, pushback.
#include "Dfl/ground.h"
#include "tests/test_sim_fixture.h"
using namespace dfl;
using simfx::run; using simfx::cmd;

DFL_TEST(sim_ground_push_speed_golden) {
    DFL_CHECK_NEAR(push_speed(0.0f), 0.45, 1e-4); DFL_CHECK_NEAR(push_speed(5.0f), 2.05, 1e-4);
    DFL_CHECK_NEAR(push_speed(15.0f), 2.7, 1e-4); DFL_CHECK_NEAR(push_speed(29.0f), 0.95, 1e-4);
}

DFL_TEST(sim_ground_fuel_sequence_connects_monitors_and_stows) {      // port of Rust test
    std::vector<FuelStage> seen;
    for (float t = 0; t < 56.0f; t += 0.1f) {
        FuelPhase ph = fuel_phase(t, 62.0f - t);
        if (seen.empty() || seen.back() != ph.stage) seen.push_back(ph.stage);
        DFL_CHECK(ph.link >= 0 && ph.link <= 1 && ph.bond >= 0 && ph.bond <= 1);
    }
    using F = FuelStage;
    std::vector<FuelStage> want = {F::Waiting, F::Dismount, F::BondWalk, F::BondClip, F::BondBack, F::HoseWalk, F::Connect, F::Monitor, F::DisWalk, F::Disconnect, F::HoseBack, F::BondOff, F::Remount, F::Done};
    DFL_CHECK(seen == want);
    FuelPhase m = fuel_phase(25.0f, 50.0f); DFL_CHECK(m.stage == F::Monitor && m.link == 1.0f && m.bond == 1.0f);
    FuelPhase d = fuel_phase(60.0f, kFuelReleaseT); DFL_CHECK(d.stage == F::Done && d.link == 0.0f && d.bond == 0.0f);
    FuelPhase late = fuel_phase(3.0f, 20.0f); DFL_CHECK(late.stage == F::Waiting && late.link == 0.0f);
}

DFL_TEST(sim_ground_chocks_and_baggage_helpers) {
    DFL_CHECK(!chock_phase(70.0f).chocks_on); DFL_CHECK(chock_phase(57.0f).chocks_on);
    DFL_CHECK(chock_phase(40.0f).chocks_on && chock_phase(25.0f).chocks_on);
    DFL_CHECK(!chock_phase(12.0f).chocks_on); DFL_CHECK(!chock_phase(2.0f).chocks_on);
    DFL_CHECK(chock_phase(65.0f).stage == ChockStage::Walk); DFL_CHECK(chock_phase(18.0f).stage == ChockStage::Walk);
    bool seen[4] = {false, false, false, false};
    for (int i = 0; i < 100; ++i) { BagStage st; float p; bag_stage((float)i / 100.0f, st, p); seen[(int)st] = true; }
    DFL_CHECK(seen[0] && seen[1] && seen[2] && seen[3]);
    DFL_CHECK(bag_unloading(60.0f) && !bag_unloading(30.0f));
    DFL_CHECK(bag_carrying(0.3f) && !bag_carrying(0.05f) && !bag_carrying(0.8f));
    DFL_CHECK_NEAR(bag_u(kBagCycleS * 1.25f, 0), 0.25, 1e-4);
    DFL_CHECK(bag_cap(73.9f) == 36 && bag_cap(38.5f) == 22);
}

DFL_TEST(sim_ground_ksfo_fleet_composition) {
    auto s = simfx::sandbox();
    int tug = 0, bag = 0, loader = 0, fuel = 0, toilet = 0, stair = 0, bus = 0, buggy = 0, deice = 0, fire = 0, amb = 0;
    for (const auto& v : s->ground_vehicles()) {
        switch (v.kind) {
            case GroundVehicleKind::PushbackTug: ++tug; break; case GroundVehicleKind::BaggageTractor: ++bag; break; case GroundVehicleKind::CargoLoader: ++loader; break;
            case GroundVehicleKind::FuelTruck: ++fuel; break; case GroundVehicleKind::ToiletTruck: ++toilet; break; case GroundVehicleKind::StairTruck: ++stair; break;
            case GroundVehicleKind::PaxBus: ++bus; break; case GroundVehicleKind::CrewBuggy: ++buggy; break; case GroundVehicleKind::DeIceTruck: ++deice; break;
            case GroundVehicleKind::FireTruck: ++fire; break; case GroundVehicleKind::Ambulance: ++amb; break; default: break;
        }
    }
    // 66 gate+remote nodes: tug clamp(66/8=8,2,8)=8, bag/loader clamp(66/6=11,2,10)=10, fuel clamp(6,1,5)=5, buggy clamp(6,2,6)=6
    DFL_CHECK(tug == 8 && bag == 10 && loader == 10 && fuel == 5 && toilet == 2 && stair == 1 && bus == 2 && buggy == 6 && deice == 1 && fire == 1 && amb == 1);
    DFL_CHECK(s->jetbridges().size() == 60);
    int crew = 0, handlers = 0, marshals = 0; for (const auto& p : s->ground_people()) { if (p.role == PersonRole::PushbackCrew) ++crew; if (p.role == PersonRole::BaggageHandler) ++handlers; if (p.role == PersonRole::RampMarshal) ++marshals; }
    DFL_CHECK(crew == 8 && handlers == 20 && marshals == 66);
}

DFL_TEST(sim_ground_service_vehicles_assigned_after_arrival) {   // F-GROUND-01 acceptance (1)
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(true, 0, "G_G10"); s->issue(cmd(CmdKind::ClearLand, id));
    for (int i = 0; i < 6000 && !(s->find(id) && s->find(id)->phase == FlightPhase::TaxiToGate); ++i) s->tick(0.1f);
    s->issue(cmd(CmdKind::TaxiToGate, id));
    for (int i = 0; i < 12000 && !(s->find(id) && s->find(id)->phase == FlightPhase::AtGateTurnaround); ++i) s->tick(0.1f);
    DFL_CHECK(s->find(id) && s->find(id)->phase == FlightPhase::AtGateTurnaround);
    run(*s, 3.0f);
    bool bag = false, loader = false, fuel = false, toilet = false;
    for (const auto& v : s->ground_vehicles()) if (v.assigned_aircraft_id == id) {
        bag |= v.kind == GroundVehicleKind::BaggageTractor; loader |= v.kind == GroundVehicleKind::CargoLoader;
        fuel |= v.kind == GroundVehicleKind::FuelTruck; toilet |= v.kind == GroundVehicleKind::ToiletTruck;
    }
    DFL_CHECK(bag && loader && fuel && toilet);
    for (const auto& jb : s->jetbridges()) if (jb.gate_id == "G_G10") DFL_CHECK(jb.target_extension == 1.0f);
}

DFL_TEST(sim_ground_tug_pushes_back_30m_and_crews_load_bags) {   // port of Rust tug_pushes_back_and_crews_load_bags + F-GROUND-01 (3)
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(false, 0, "G_G10"); s->find_mutable(id)->turnaround_timer_s = 20.0f;
    s->issue(cmd(CmdKind::TaxiToRunway, id, 0));
    bool pushed = false, loaded = false; Vec3 start = s->find(id)->pos; float pushed_m = 0; bool done_by_tug = false;
    for (int i = 0; i < 6000; ++i) {
        s->tick(0.1f);
        for (const auto& v : s->ground_vehicles()) {
            if (v.job == VehJob::Pushing) pushed = true;
            if (v.kind == GroundVehicleKind::BaggageTractor && v.job == VehJob::Working && v.bags > 0) loaded = true;
        }
        const Aircraft* a = s->find(id);
        if (a && a->phase == FlightPhase::Pushback) pushed_m = std::hypot(a->pos.x - start.x, a->pos.z - start.z);
        if (a && a->phase == FlightPhase::TaxiToRunway) { done_by_tug = pushed_m > 25.0f; break; }
    }
    DFL_CHECK(loaded); DFL_CHECK(pushed);
    DFL_CHECK(done_by_tug); DFL_CHECK(pushed_m >= 29.0f && pushed_m < 34.0f);                  // ends once the tug has pushed 30 m
}

DFL_TEST(sim_ground_fuel_truck_released_at_9s) {
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(false, 0, "G_G10"); s->find_mutable(id)->turnaround_timer_s = 60.0f;
    bool had = false;
    for (int i = 0; i < 700; ++i) {
        s->tick(0.1f); const Aircraft* a = s->find(id); if (!a) break;
        bool assigned = false; for (const auto& v : s->ground_vehicles()) if (v.kind == GroundVehicleKind::FuelTruck && v.assigned_aircraft_id == id) assigned = true;
        if (assigned) had = true;
        if (a->turnaround_timer_s < 8.5f) DFL_CHECK(!assigned);
    }
    DFL_CHECK(had);
}

DFL_TEST(sim_ground_fire_trucks_roll_on_emergency) {
    auto s = simfx::sandbox();
    s->trigger_disaster_forced(DisasterKind::MedicalEmergency);
    run(*s, 20.0f);
    bool rolling = false; for (const auto& v : s->ground_vehicles()) if ((v.kind == GroundVehicleKind::FireTruck || v.kind == GroundVehicleKind::Ambulance) && v.beacon_on && v.speed_mps > 1.0f) rolling = true;
    DFL_CHECK(rolling);
}

DFL_TEST(sim_ground_tempelhof_joggers_scatter_on_command) {
    auto s = simfx::sandbox("EDDI");
    int joggers = 0; for (const auto& p : s->ground_people()) if (p.role == PersonRole::ParkJogger || p.role == PersonRole::KiteFlyer) ++joggers;
    DFL_CHECK(joggers == 8);
    Command c; c.kind = CmdKind::ShooRunwayPark; DFL_CHECK(s->issue(c).ok);
    for (const auto& p : s->ground_people()) if (p.role == PersonRole::ParkJogger || p.role == PersonRole::KiteFlyer) DFL_CHECK(std::fabs(p.target.z) == 420.0f);
}
