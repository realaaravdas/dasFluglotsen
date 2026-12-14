// Disasters (F-AIR-06) acceptance tests.
#include "Dfl/env_model.h"
#include "tests/test_sim_fixture.h"
using namespace dfl;
using simfx::run; using simfx::cmd;

DFL_TEST(sim_disaster_engine_fire_sets_squawk_and_mayday) {
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(true, 0);
    DFL_CHECK(s->trigger_disaster(DisasterKind::EngineFire));
    DFL_CHECK(s->find(id)->squawk == 7700); DFL_CHECK(s->find(id)->emergency == EmergencyKind::EngineFire);
    const ActiveDisaster* d = s->active_disaster(); DFL_CHECK(d && d->target_aircraft_id == id && d->remaining_s == 36.0f);
    bool mayday = false; for (const auto& n : s->drain_notices()) if (n.badge == "MAYDAY" && n.category == NoticeCategory::Emergency) mayday = true;
    DFL_CHECK(mayday);
    DFL_CHECK(!s->trigger_disaster(DisasterKind::GearMalfunction));                // one at a time
    // timer is informational: the emergency lasts until the aircraft completes its movement
    s->issue(cmd(CmdKind::ClearLand, id));
    run(*s, 40.0f); DFL_CHECK(s->active_disaster() != nullptr);
    for (int i = 0; i < 3000 && s->active_disaster(); ++i) s->tick(0.1f);
    DFL_CHECK(s->active_disaster() == nullptr); DFL_CHECK(s->totals().emergencies_handled == 1);
    bool safe = false; for (const auto& n : s->drain_notices()) if (n.text.find("safely handled emergency") != std::string::npos) safe = true;
    DFL_CHECK(safe);
}

DFL_TEST(sim_disaster_nordo_squawk_and_light_gun) {
    auto s = simfx::sandbox();
    uint32_t id = s->spawn_now(true, 0);
    s->trigger_disaster(DisasterKind::RadioBlackout);
    DFL_CHECK(s->find(id)->squawk == 7600);
    DFL_CHECK(!s->use_light_gun(false)); DFL_CHECK(s->find(id)->emergency == EmergencyKind::RadioBlackout);
    DFL_CHECK(s->use_light_gun(true));
    DFL_CHECK(s->find(id)->cleared_to_land && s->find(id)->emergency == EmergencyKind::None);
    DFL_CHECK(s->active_disaster() == nullptr); DFL_CHECK(s->totals().emergencies_handled == 1);
}

DFL_TEST(sim_disaster_without_candidate_aircraft_still_created) {
    auto s = simfx::sandbox();
    DFL_CHECK(s->trigger_disaster(DisasterKind::GearMalfunction));
    DFL_CHECK(s->active_disaster() && s->active_disaster()->target_aircraft_id == 0);
    run(*s, 37.0f); DFL_CHECK(s->active_disaster() == nullptr);                   // (deviation) target-less emergencies expire
}

DFL_TEST(sim_disaster_fod_resolves_after_28s) {
    auto s = simfx::sandbox();
    s->trigger_disaster(DisasterKind::DroppedBagRunway);
    const ActiveDisaster* d = s->active_disaster();
    DFL_CHECK(d && d->has_fod); DFL_CHECK_NEAR(d->fod_pos.x, s->airport().runways[0].center.x + 40.0, 1e-3); DFL_CHECK_NEAR(d->fod_pos.y, 0.4, 1e-4);
    run(*s, 27.0f); DFL_CHECK(s->active_disaster() != nullptr); DFL_CHECK(s->totals().bags_rescued == 0);
    run(*s, 2.0f); DFL_CHECK(s->active_disaster() == nullptr); DFL_CHECK(s->totals().bags_rescued == 1);
}

DFL_TEST(sim_disaster_power_outage_persists_until_alarm) {
    auto s = simfx::sandbox();
    s->set_clock_hours(12.0f);
    run(*s, 1.0f); float amb = s->ambient_color().x;
    s->trigger_disaster(DisasterKind::TowerPowerOutage);
    run(*s, 1.0f); DFL_CHECK(s->power_outage()); DFL_CHECK(s->ambient_color().x < amb * 0.5f);
    run(*s, 120.0f); DFL_CHECK(s->power_outage());
    DFL_CHECK(s->press_emergency_alarm());
    DFL_CHECK(!s->power_outage()); DFL_CHECK(s->totals().emergencies_handled == 1); DFL_CHECK(s->alarm_flash_s() > 0.0f);
    run(*s, 1.0f); DFL_CHECK_NEAR(s->ambient_color().x, env_sample(s->clock_hours(), s->airport().latitude_deg, s->weather(), false).ambient.x, 0.01);
    run(*s, 6.0f); DFL_CHECK_NEAR(s->alarm_flash_s(), 0.0, 1e-6);
}

DFL_TEST(sim_disaster_microburst_wind_shear_then_rain) {
    auto s = simfx::sandbox(); s->set_mode(SimMode::Story);
    s->trigger_disaster(DisasterKind::Microburst);
    DFL_CHECK(s->weather() == WeatherType::WindShear); DFL_CHECK_NEAR(s->wind_speed_kts(), 34, 1e-4);
    run(*s, 37.0f); DFL_CHECK(s->weather() == WeatherType::Rain); DFL_CHECK_NEAR(s->wind_speed_kts(), 14, 1e-4);
    DFL_CHECK(s->active_disaster() == nullptr);
}

DFL_TEST(sim_disaster_random_trigger_never_microburst_and_not_in_landing_mode) {
    auto s = simfx::make("KSFO", 9);
    bool saw[7] = {};
    for (int i = 0; i < 60 * 600; ++i) { s->tick(0.1f); if (i % 10 == 0) simfx::ai_step(*s); if (const ActiveDisaster* d = s->active_disaster()) { saw[(int)d->kind] = true; if (d->kind == DisasterKind::TowerPowerOutage) s->press_emergency_alarm(); } }
    DFL_CHECK(!saw[(int)DisasterKind::Microburst]);
    int kinds = 0; for (int i = 0; i < 6; ++i) kinds += saw[i]; DFL_CHECK(kinds >= 3);
    auto l = simfx::make("KSFO", 9); l->set_mode(SimMode::Landing);
    for (int i = 0; i < 20 * 600; ++i) l->tick(0.1f);
    DFL_CHECK(l->active_disaster() == nullptr);
}

DFL_TEST(sim_grant_emergency_priority_clears_everything) {
    auto s = simfx::sandbox(); uint32_t id = s->spawn_now(true, 0);
    CommandResult r = s->issue(cmd(CmdKind::GrantEmergencyPriority, id));
    DFL_CHECK(r.ok && r.message.find("Priority granted") == 0);
    DFL_CHECK(s->find(id)->cleared_to_land && s->find(id)->cleared_for_takeoff); DFL_CHECK_NEAR(s->alarm_flash_s(), 6.0, 1e-6);
}

DFL_TEST(sim_hazards_stop_taxiing_aircraft_and_cost_reputation) {
    auto s = simfx::sandbox(); s->set_difficulty(0.2f);
    uint32_t id = s->spawn_now(false, 0, "G_G10"); s->find_mutable(id)->turnaround_timer_s = 0; s->issue(cmd(CmdKind::TaxiToRunway, id, 0));
    for (int i = 0; i < 6000 && s->find(id)->phase != FlightPhase::TaxiToRunway; ++i) s->tick(0.1f);
    run(*s, 3.0f);
    const Aircraft* a = s->find(id); Vec2 f = unit_fwd(a->heading_deg);
    Hazard h; h.pos = Vec2{a->pos.x + f.x * 40.0f, a->pos.z + f.z * 40.0f}; s->set_hazards({h});
    float rep = s->profile().reputation;
    run(*s, 3.0f);
    DFL_CHECK(s->find(id)->speed_kts < 0.5f); DFL_CHECK(s->profile().reputation < rep);
    auto hits = s->drain_hazard_hits(); DFL_CHECK(!hits.empty() && hits[0].kind == HitKind::Stopped);
}
