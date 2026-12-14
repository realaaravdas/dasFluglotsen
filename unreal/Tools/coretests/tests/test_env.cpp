// Environment: sun model golden values (FEATURES.md F-WORLD-04 acceptance), weather tables, clock, ATIS, shifts.
#include "Dfl/env_model.h"
#include "tests/test_sim_fixture.h"
using namespace dfl;

DFL_TEST(env_sun_elevation_golden_values) {
    struct G { float hour, elev, day_t; };
    const G g[] = {{0.0f, -0.73f, 0.0f}, {5.0f, -0.063f, 0.0f}, {5.2f, -0.017f, 0.195f}, {6.0f, 0.17f, 1.0f}, {12.0f, 1.07f, 1.0f}, {17.25f, 0.346f, 1.0f}, {19.0f, -0.063f, 0.0f}};
    for (const G& x : g) { DFL_CHECK_NEAR(env_sun_elev(x.hour), x.elev, 0.003); DFL_CHECK_NEAR(env_day_t(x.hour), x.day_t, 0.01); }
    SunSample night = env_sample(0.0f, 37.6f, WeatherType::Clear, false);
    DFL_CHECK_NEAR(night.night_factor, 1.0, 1e-6);
    DFL_CHECK_NEAR(night.aurora_strength, 0.0, 1e-6);                        // KSFO latitude
    SunSample esup = env_sample(0.0f, 66.0f, WeatherType::Clear, false);
    DFL_CHECK_NEAR(esup.aurora_strength, 0.95, 1e-5);                        // latitude > 60: night_factor * 0.95
    SunSample noon = env_sample(12.0f, 66.0f, WeatherType::Clear, false);
    DFL_CHECK_NEAR(noon.aurora_strength, 0.0, 1e-6);
}

DFL_TEST(env_sun_direction_and_radiance) {
    SunSample s = env_sample(17.25f, 37.6f, WeatherType::Clear, false);
    float len = std::sqrt(s.dir.x * s.dir.x + s.dir.y * s.dir.y + s.dir.z * s.dir.z);
    DFL_CHECK_NEAR(len, 1.0, 1e-4);
    DFL_CHECK(s.dir.z < 0.0f);                                              // sun stays in the -Z sky
    // golden by hand: hour 17.25 -> day_angle 2.9452, cos -0.9808, sin 0.1951: (sx,sy,sz) = (-0.8435, 0.3456, -0.52), |v| = 1.0495
    DFL_CHECK_NEAR(s.dir.x, -0.8037, 1e-3); DFL_CHECK_NEAR(s.dir.y, 0.3293, 1e-3); DFL_CHECK_NEAR(s.dir.z, -0.4955, 1e-3);
    // fog scales sun radiance by 0.24 (before desaturation: compare at noon where sunset band = 0, grey desaturation applies)
    SunSample clear = env_sample(12.0f, 0.0f, WeatherType::Clear, false), fog = env_sample(12.0f, 0.0f, WeatherType::Fog, false);
    DFL_CHECK_NEAR(clear.color.x, 3.05, 1e-4); DFL_CHECK_NEAR(clear.color.y, 2.88, 1e-4); DFL_CHECK_NEAR(clear.color.z, 2.62, 1e-4);
    float raw[3] = {3.05f * 0.24f, 2.88f * 0.24f, 2.62f * 0.24f};
    float lum = raw[0] * 0.30f + raw[1] * 0.59f + raw[2] * 0.11f;
    DFL_CHECK_NEAR(fog.color.x, raw[0] + (lum - raw[0]) * 0.60, 1e-4);
    // night floor
    SunSample dark = env_sample(0.0f, 0.0f, WeatherType::Thunderstorm, false);
    DFL_CHECK(dark.color.x >= 0.08f && dark.color.y >= 0.10f && dark.color.z >= 0.14f);
    // power outage scales ambient by 0.16
    SunSample a = env_sample(12.0f, 0.0f, WeatherType::Clear, false), b = env_sample(12.0f, 0.0f, WeatherType::Clear, true);
    DFL_CHECK_NEAR(b.ambient.x, a.ambient.x * 0.16, 1e-5);
    DFL_CHECK_NEAR(a.ambient.x, 0.38, 1e-4); DFL_CHECK_NEAR(a.ambient.y, 0.47, 1e-4); DFL_CHECK_NEAR(a.ambient.z, 0.68, 1e-4);
}

DFL_TEST(env_weather_tables) {
    DFL_CHECK_NEAR(visibility_for_weather(WeatherType::Clear), 16000, 0); DFL_CHECK_NEAR(visibility_for_weather(WeatherType::Cloudy), 12000, 0);
    DFL_CHECK_NEAR(visibility_for_weather(WeatherType::Rain), 5800, 0); DFL_CHECK_NEAR(visibility_for_weather(WeatherType::Snow), 3400, 0);
    DFL_CHECK_NEAR(visibility_for_weather(WeatherType::Fog), 1600, 0); DFL_CHECK_NEAR(visibility_for_weather(WeatherType::Thunderstorm), 2800, 0);
    DFL_CHECK_NEAR(visibility_for_weather(WeatherType::WindShear), 6200, 0);
    DFL_CHECK_NEAR(altimeter_for_weather(WeatherType::Thunderstorm), 29.64, 1e-4); DFL_CHECK_NEAR(altimeter_for_weather(WeatherType::Rain), 29.82, 1e-4);
    DFL_CHECK_NEAR(altimeter_for_weather(WeatherType::WindShear), 29.82, 1e-4); DFL_CHECK_NEAR(altimeter_for_weather(WeatherType::Snow), 29.89, 1e-4);
    DFL_CHECK_NEAR(altimeter_for_weather(WeatherType::Fog), 30.04, 1e-4); DFL_CHECK_NEAR(altimeter_for_weather(WeatherType::Cloudy), 30.01, 1e-4);
    DFL_CHECK_NEAR(altimeter_for_weather(WeatherType::Clear), 30.14, 1e-4);
    DFL_CHECK_NEAR(wind_speed_for_weather(WeatherType::Thunderstorm), 26, 0); DFL_CHECK_NEAR(wind_speed_for_weather(WeatherType::Rain), 17, 0);
    DFL_CHECK_NEAR(wind_speed_for_weather(WeatherType::Snow), 14, 0); DFL_CHECK_NEAR(wind_speed_for_weather(WeatherType::Clear), 9, 0);
    DFL_CHECK(shift_from_hour(5.99f) == ShiftPeriod::Night); DFL_CHECK(shift_from_hour(6.0f) == ShiftPeriod::Morning);
    DFL_CHECK(shift_from_hour(13.99f) == ShiftPeriod::Morning); DFL_CHECK(shift_from_hour(14.0f) == ShiftPeriod::Afternoon);
    DFL_CHECK(shift_from_hour(22.0f) == ShiftPeriod::Night); DFL_CHECK(shift_from_hour(0.0f) == ShiftPeriod::Night);
}

DFL_TEST(env_sim_defaults_and_clock_rate) {
    auto s = simfx::make("KSFO", 1, 17.25f);
    DFL_CHECK(s->atis_letter_index() == 0); DFL_CHECK_NEAR(s->altimeter_inhg(), 29.98, 1e-4);
    DFL_CHECK_NEAR(s->wind_dir_deg(), 280, 0); DFL_CHECK_NEAR(s->wind_speed_kts(), 11, 0);
    DFL_CHECK(s->weather() == WeatherType::Clear); DFL_CHECK(s->shift_period() == ShiftPeriod::Afternoon);
    s->set_spawn_enabled(false); s->set_random_disasters(false);
    float h0 = s->clock_hours();
    simfx::run(*s, 45.0f, 0.05f);                                            // 45 real seconds = 1 game hour
    DFL_CHECK_NEAR(s->clock_hours() - h0, 1.0, 0.01);
    DFL_CHECK_NEAR(s->visibility_m(), 16000, 0);
    DFL_CHECK(s->night_factor() < 0.5f);
    s->set_time_scale(2.0f); h0 = s->clock_hours(); simfx::run(*s, 45.0f, 0.05f);
    DFL_CHECK_NEAR(s->clock_hours() - h0, 2.0, 0.02);
}

DFL_TEST(env_day_wrap_shift_change_and_atis) {
    auto s = simfx::make("KSFO", 1, 13.99f);
    s->set_spawn_enabled(false); s->set_random_disasters(false);
    DFL_CHECK(s->shift_period() == ShiftPeriod::Morning);
    simfx::run(*s, 2.0f, 0.05f);                                             // crosses 14:00
    DFL_CHECK(s->shift_period() == ShiftPeriod::Afternoon);
    DFL_CHECK(s->atis_letter_index() == 1);                                  // advance_atis ran: A -> B
    DFL_CHECK_NEAR(s->altimeter_inhg(), 30.14, 1e-4);                        // Clear weather altimeter
    auto notes = s->drain_notices(); bool saw = false;
    for (const auto& n : notes) if (n.badge == "ROSTER" && n.text.find("Afternoon Shift underway") != std::string::npos && n.text.find("Information B") != std::string::npos) saw = true;
    DFL_CHECK(saw);
    s->set_clock_hours(23.99f); int day0 = s->day_count();
    simfx::run(*s, 2.0f, 0.05f);
    DFL_CHECK(s->day_count() == day0 + 1); DFL_CHECK(s->clock_hours() < 1.0f);
    // wraps A..Z..A
    auto t = simfx::make("KSFO", 1, 5.99f); t->set_spawn_enabled(false); t->set_random_disasters(false);
    for (int i = 0; i < 26; ++i) { t->set_clock_hours(5.99f); simfx::run(*t, 1.0f, 0.05f); t->set_clock_hours(13.99f); simfx::run(*t, 1.0f, 0.05f); }
    DFL_CHECK(t->atis_letter_index() >= 0 && t->atis_letter_index() < 26);
}

DFL_TEST(env_freeform_weather_cycles_story_does_not) {
    auto f = simfx::make("KSFO", 5, 12.0f); f->set_spawn_enabled(false); f->set_random_disasters(false);
    int changes = 0; WeatherType last = f->weather(); int atis0 = f->atis_letter_index();
    for (int i = 0; i < 20 * 600; ++i) { f->tick(0.1f); if (f->weather() != last) { ++changes; last = f->weather(); } }   // 20 min
    DFL_CHECK(changes >= 2);                                                 // new weather every 90..150 s
    DFL_CHECK(f->atis_letter_index() != atis0);
    auto st = simfx::make("KSFO", 5, 12.0f, WeatherType::Fog); st->set_mode(SimMode::Story); st->set_spawn_enabled(false); st->set_random_disasters(false);
    simfx::run(*st, 600.0f);
    DFL_CHECK(st->weather() == WeatherType::Fog);
    DFL_CHECK_NEAR(st->visibility_m(), 1600, 0);
}

DFL_TEST(env_landing_mode_freezes_clock) {
    auto s = simfx::make("KSFO", 1, 12.0f); s->set_mode(SimMode::Landing);
    simfx::run(*s, 120.0f);
    DFL_CHECK_NEAR(s->clock_hours(), 12.0, 1e-4);
    DFL_CHECK(s->max_aircraft() == 5);
}

DFL_TEST(env_alertness_drains_with_espresso_bar) {
    auto a = simfx::make(); a->set_spawn_enabled(false); a->set_random_disasters(false);
    simfx::run(*a, 100.0f);
    DFL_CHECK_NEAR(a->alertness(), 100.0 - 0.18 * 100.0, 0.2);
    auto b = simfx::make(); b->set_spawn_enabled(false); b->set_random_disasters(false);
    UpgradeLevels u; u.espresso_bar = 2; b->set_upgrades(u);
    simfx::run(*b, 100.0f);
    DFL_CHECK_NEAR(b->alertness(), 100.0 - 0.18 * 100.0 / 1.8, 0.2);
}

DFL_TEST(env_esup_aurora_and_ambient_traffic) {
    auto s = simfx::make("ESUP", 1, 0.5f);
    simfx::run(*s, 1.0f);
    DFL_CHECK(s->aurora_strength() > 0.8f);
    auto k = simfx::make("KSFO", 1, 0.5f); simfx::run(*k, 1.0f);
    DFL_CHECK_NEAR(k->aurora_strength(), 0.0, 1e-6);
    // ambient traffic loops: every airport that has a HarborShips landmark gets 4 ships
    for (const char* icao : {"VHHX", "KSAN", "ZSPD"}) {
        auto a = simfx::make(icao);
        for (const auto& l : simfx::airport(icao).landmarks) if (l.kind == "HarborShips") DFL_CHECK(a->ambient_traffic().size() >= 4);
    }
}
