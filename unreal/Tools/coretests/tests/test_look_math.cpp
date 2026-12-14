// Golden values for the look package (Source/DasFluglotsen/Look/DfLookMath.h), computed from the formulas in FEATURES.md.
#include "Look/DfLookMath.h"
#include "tests/test_main.h"

using namespace dflook;

DFL_TEST(look_sun_elev_and_day_t_golden)
{
    // F-WORLD-04 acceptance: hour -> (sun_elev, day_t)
    struct Row { float h, elev, day_t; };
    const Row rows[] = { {0.f, -0.73f, 0.f}, {5.0f, -0.063f, 0.f}, {5.2f, -0.017f, 0.195f}, {6.f, 0.17f, 1.f}, {12.f, 1.07f, 1.f}, {17.25f, 0.346f, 1.f}, {19.0f, -0.063f, 0.f} };
    for (const Row& r : rows)
    {
        const Lighting L = compute_lighting(r.h, Weather::Clear);
        DFL_CHECK_NEAR(L.sun_elev, r.elev, 0.002);
        DFL_CHECK_NEAR(L.day_t, r.day_t, 0.01);
        DFL_CHECK_NEAR(L.night_factor, 1.f - r.day_t, 0.01);
    }
}

DFL_TEST(look_sun_direction_is_unit_and_in_front_sky)
{
    for (float h = 0.f; h < 24.f; h += 0.5f)
    {
        const Lighting L = compute_lighting(h, Weather::Clear);
        DFL_CHECK_NEAR(L.dir_east * L.dir_east + L.dir_up * L.dir_up + L.dir_south * L.dir_south, 1.0, 1e-4);
        DFL_CHECK(L.dir_south < 0.f);          // sun stays in the -Z (north-ish) sky
        DFL_CHECK(L.dir_up >= -0.32f / 0.6f);  // elevation floored at -0.32 before normalisation
    }
}

DFL_TEST(look_sun_radiance_noon_clear)
{
    const Lighting L = compute_lighting(12.f, Weather::Clear);   // day_t = 1, sunset_band = 0 (sun_elev 1.07)
    DFL_CHECK_NEAR(L.sunset_band, 0.0, 1e-6);
    DFL_CHECK_NEAR(L.sun_rgb.r, 3.05, 1e-4);
    DFL_CHECK_NEAR(L.sun_rgb.g, 2.88, 1e-4);
    DFL_CHECK_NEAR(L.sun_rgb.b, 2.62, 1e-4);
    DFL_CHECK_NEAR(L.ambient_rgb.r, 0.38, 1e-4);   // 0.10 + 0.28
    DFL_CHECK_NEAR(L.ambient_rgb.g, 0.47, 1e-4);   // 0.13 + 0.34
    DFL_CHECK_NEAR(L.ambient_rgb.b, 0.68, 1e-4);   // 0.24 + 0.44
}

DFL_TEST(look_fog_weather_scales_sun_by_0_24)
{
    // Acceptance: "weather Fog at the same hour scales sun radiance by 0.24 before desaturation" -> check via grey = 0 path
    const Lighting C = compute_lighting(12.f, Weather::Clear);
    const Lighting F = compute_lighting(12.f, Weather::Fog);
    DFL_CHECK_NEAR(F.wm.sun_dim, 0.24, 1e-6);
    // desat toward luminance by grey*day_t = 0.6: channel = c + (l - c)*0.6, with c = clear*0.24
    const Rgbf c = { C.sun_rgb.r * 0.24f, C.sun_rgb.g * 0.24f, C.sun_rgb.b * 0.24f };
    const Rgbf e = desat(c, 0.6f);
    DFL_CHECK_NEAR(F.sun_rgb.r, e.r, 1e-4);
    DFL_CHECK_NEAR(F.sun_rgb.g, e.g, 1e-4);
    DFL_CHECK_NEAR(F.sun_rgb.b, e.b, 1e-4);
}

DFL_TEST(look_night_sun_is_moonlight_with_floor)
{
    const Lighting L = compute_lighting(0.f, Weather::Clear);
    DFL_CHECK_NEAR(L.day_t, 0.0, 1e-6);
    DFL_CHECK_NEAR(L.sun_rgb.r, 0.22, 1e-4);
    DFL_CHECK_NEAR(L.sun_rgb.g, 0.30, 1e-4);
    DFL_CHECK_NEAR(L.sun_rgb.b, 0.52, 1e-4);
    const Lighting S = compute_lighting(0.f, Weather::Thunderstorm);    // 0.10 dim -> floored to (0.08, 0.10, 0.14)
    DFL_CHECK_NEAR(S.sun_rgb.r, 0.08, 1e-4);
    DFL_CHECK_NEAR(S.sun_rgb.g, 0.10, 1e-4);
    DFL_CHECK_NEAR(S.sun_rgb.b, 0.14, 1e-4);
}

DFL_TEST(look_power_outage_scales_ambient)
{
    const Lighting A = compute_lighting(12.f, Weather::Clear, false);
    const Lighting B = compute_lighting(12.f, Weather::Clear, true);
    DFL_CHECK_NEAR(B.ambient_rgb.g, A.ambient_rgb.g * 0.16, 1e-4);
}

DFL_TEST(look_aurora_only_at_high_latitude)
{
    DFL_CHECK_NEAR(aurora_strength(1.f, 37.6f), 0.0, 1e-6);
    DFL_CHECK_NEAR(aurora_strength(1.f, 67.2f), 0.95, 1e-6);
    DFL_CHECK_NEAR(aurora_strength(0.5f, 67.2f), 0.475, 1e-6);
}

DFL_TEST(look_unreal_mapping_is_monotonic_and_weather_dimmed)
{
    float prev = -1.f;
    for (float h = 4.f; h <= 8.f; h += 0.25f)   // sunrise: sun lux never decreases
    {
        const UeLightParams P = map_to_unreal(compute_lighting(h, Weather::Clear), 10.f, 1.f, 0.08f, 2.f);
        DFL_CHECK(P.sun_lux >= prev - 1e-5f);
        prev = P.sun_lux;
    }
    const UeLightParams Noon = map_to_unreal(compute_lighting(12.f, Weather::Clear), 10.f, 1.f, 0.08f, 2.f);
    const UeLightParams Rain = map_to_unreal(compute_lighting(12.f, Weather::Rain), 10.f, 1.f, 0.08f, 2.f);
    const UeLightParams Night = map_to_unreal(compute_lighting(0.f, Weather::Clear), 10.f, 1.f, 0.08f, 2.f);
    DFL_CHECK_NEAR(Noon.sun_lux, 10.0, 1e-4);
    DFL_CHECK_NEAR(Rain.sun_lux, 2.0, 1e-4);
    DFL_CHECK_NEAR(Night.sun_lux, 0.0, 1e-4);
    DFL_CHECK_NEAR(Night.moon_lux, 1.0, 1e-4);
    DFL_CHECK_NEAR(Night.exposure_bias_ev, -2.0, 1e-4);
    DFL_CHECK_NEAR(Noon.moon_lux, 0.0, 1e-4);
}

DFL_TEST(look_fog_and_cloud_tables)
{
    DFL_CHECK_NEAR(fog_row(Weather::Fog).density_per_m, 1.25e-3, 1e-9);
    DFL_CHECK_NEAR(fog_row(Weather::Clear).density_per_m, 1.8e-5, 1e-10);
    DFL_CHECK_NEAR(fog_row(Weather::Thunderstorm).wet, 1.0, 1e-6);
    const Rgbf n = fog_color_night({ 1.f, 1.f, 1.f }, 1.f);
    DFL_CHECK_NEAR(n.r, 0.22, 1e-5); DFL_CHECK_NEAR(n.g, 0.24, 1e-5); DFL_CHECK_NEAR(n.b, 0.32, 1e-5);
    const CloudSlab R = cloud_slab(Weather::Rain);
    DFL_CHECK_NEAR(R.base_m, 1700.0 + (650.0 - 1700.0) * 0.85, 1e-3);   // mix(1700, 650, strat=0.85)
    DFL_CHECK_NEAR(R.thick_m, 1800.0 + (700.0 - 1800.0) * 0.85, 1e-3);
    DFL_CHECK_NEAR(cloud_slab(Weather::Thunderstorm).thick_m, 4200.0, 1e-3);
    DFL_CHECK_NEAR(cloud_slab(Weather::Fog).base_m, 220.0, 1e-3);
    DFL_CHECK_NEAR(visibility_m(Weather::Fog), 1600.0, 1e-3);
    DFL_CHECK_NEAR(wind_kts(Weather::Thunderstorm), 26.0, 1e-6);
}

DFL_TEST(look_grade_table)
{
    const Grade Clear = compute_grade(0.f, 0.f, Weather::Clear);
    DFL_CHECK_NEAR(Clear.saturation, 1.05, 1e-5);
    DFL_CHECK_NEAR(Clear.contrast, 0.33, 1e-5);
    const Grade Storm = compute_grade(0.f, 0.f, Weather::Thunderstorm);
    DFL_CHECK_NEAR(Storm.saturation, 1.05 * (1.0 - 0.26), 1e-5);
    const Grade Golden = compute_grade(1.f, 0.f, Weather::Clear);
    DFL_CHECK_NEAR(Golden.wb.r, 1.045, 1e-5); DFL_CHECK_NEAR(Golden.wb.b, 0.925, 1e-5);
    DFL_CHECK_NEAR(Golden.saturation, 1.12, 1e-5);
    const Grade Night = compute_grade(0.f, 1.f, Weather::Clear);
    DFL_CHECK_NEAR(Night.wb.r, 0.90, 1e-5); DFL_CHECK_NEAR(Night.wb.b, 1.12, 1e-5);
    DFL_CHECK_NEAR(Night.saturation, 0.95, 1e-5);
    DFL_CHECK_NEAR(manual_exposure(0.f, 1.f), 1.06, 1e-5);
    DFL_CHECK_NEAR(manual_exposure(1.f, 0.f), 2.03, 1e-5);
}

DFL_TEST(look_quality_tables_are_complete)
{
    int n = 0;
    const CVarEntry* T = quality_cvars(n);
    DFL_CHECK(n > 10);
    for (int i = 0; i < n; ++i)
    {
        DFL_CHECK(T[i].name != nullptr && T[i].name[0] != 0);
        // quality never goes down going Low -> Ultra for the "more is better" cvars (resolution, anisotropy, shadow pages)
        const std::string name = T[i].name;
        if (name == "r.ScreenPercentage" || name == "r.MaxAnisotropy" || name == "r.Shadow.Virtual.MaxPhysicalPages")
        {
            for (int q = 1; q < 4; ++q) { DFL_CHECK(T[i].value[q] >= T[i].value[q - 1]); }
        }
    }
    for (int q = 0; q < 4; ++q) { DFL_CHECK(quality_name(static_cast<Quality>(q))[0] != 0); }
    DFL_CHECK(quality_look(Quality::Ultra).lumen_final_gather_quality > quality_look(Quality::Low).lumen_final_gather_quality);
}

DFL_TEST(look_lightning_envelope)
{
    DFL_CHECK_NEAR(lightning_envelope(-1.f), 0.0, 1e-9);
    DFL_CHECK_NEAR(lightning_envelope(0.f), 1.0, 1e-6);
    DFL_CHECK(lightning_envelope(0.5f) < 0.1f);
    DFL_CHECK(lightning_envelope(0.09f) > lightning_envelope(0.4f));
}
