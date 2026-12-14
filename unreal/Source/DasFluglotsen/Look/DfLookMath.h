// Plain C++ (NO Unreal includes): the numbers behind the look package. Everything here is a direct port of the
// Rust renderer tables in FEATURES.md (F-WORLD-04 lighting, F-GFX-01 cloud slabs + fog table, F-GFX-04 grade) plus
// the Unreal-side mapping constants (quality profile tables).  Tested by unreal/Tools/coretests/tests/test_look_math.cpp.
//
// Frame: the Rust frame (x east, y up, z south).  Hours are in-game clock hours 0..24.
#pragma once
#include <algorithm>
#include <cmath>

namespace dflook {

// Same order as dfl::WeatherType (Dfl/sim_api.h) so a plain static_cast works both ways.
enum class Weather : int { Clear = 0, Cloudy, Rain, Fog, Snow, Thunderstorm, WindShear, Count };

struct Rgbf { float r = 0, g = 0, b = 0; };

inline float clamp01(float v) { return v < 0.f ? 0.f : (v > 1.f ? 1.f : v); }
inline float lerpf(float a, float b, float t) { return a + (b - a) * t; }
inline float smoothstepf(float e0, float e1, float x)
{
    const float t = clamp01((x - e0) / (e1 - e0));
    return t * t * (3.f - 2.f * t);
}
inline float luma(const Rgbf& c) { return c.r * 0.30f + c.g * 0.59f + c.b * 0.11f; } // weights from F-WORLD-04
inline Rgbf desat(const Rgbf& c, float k)
{
    const float l = luma(c);
    return { c.r + (l - c.r) * k, c.g + (l - c.g) * k, c.b + (l - c.b) * k };
}

// ---------------------------------------------------------------------------------------------------------
// F-WORLD-04: weather multipliers (sun_dim, amb_dim, grey) and the 24 h sun / ambient model
// ---------------------------------------------------------------------------------------------------------
struct WeatherMul { float sun_dim, amb_dim, grey; };
inline WeatherMul weather_mul(Weather w)
{
    switch (w)
    {
    case Weather::Clear:        return { 1.00f, 1.00f, 0.00f };
    case Weather::Cloudy:       return { 0.58f, 0.88f, 0.30f };
    case Weather::Rain:         return { 0.20f, 0.80f, 0.62f };
    case Weather::WindShear:    return { 0.46f, 0.84f, 0.40f };
    case Weather::Fog:          return { 0.24f, 0.84f, 0.60f };
    case Weather::Snow:         return { 0.30f, 0.95f, 0.55f };
    case Weather::Thunderstorm: return { 0.10f, 0.58f, 0.55f };
    default:                    return { 1.00f, 1.00f, 0.00f };
    }
}

struct Lighting
{
    float sun_elev = 0, sun_horiz = 0;      // raw terms of the Rust formula (sun_elev is NOT an angle)
    float day_t = 0, night_factor = 1, sunset_band = 0;
    Rgbf  sun_rgb;                          // linear HDR "sun radiance" exactly as the Rust game computes it (incl. floor)
    Rgbf  ambient_rgb;
    float dir_east = 0, dir_up = 0, dir_south = 0;   // unit vector TOWARD the sun in the Rust frame
    WeatherMul wm{ 1, 1, 0 };
};

/** F-WORLD-04 sun model.  `power_outage` is the TowerPowerOutage ambient scale (0.16). */
inline Lighting compute_lighting(float hour, Weather weather, bool power_outage = false)
{
    Lighting L;
    const float tau = 6.28318530718f;
    const float day_angle = ((hour - 6.f) / 24.f) * tau;
    L.sun_elev = std::sin(day_angle) * 0.90f + 0.17f;
    L.sun_horiz = std::cos(day_angle);

    const float sx = L.sun_horiz * 0.86f, sy = std::max(L.sun_elev, -0.32f), sz = -0.52f;
    const float len = std::max(std::sqrt(sx * sx + sy * sy + sz * sz), 0.001f);
    L.dir_east = sx / len; L.dir_up = sy / len; L.dir_south = sz / len;

    L.day_t = clamp01((L.sun_elev + 0.06f) / 0.22f);
    L.night_factor = 1.f - L.day_t;
    L.sunset_band = std::max(1.f - std::min(std::fabs(L.sun_elev - 0.12f) / 0.26f, 1.f), 0.f) * L.day_t;

    L.wm = weather_mul(weather);
    const float sb = L.sunset_band, d = L.day_t, n = L.night_factor;
    const Rgbf day_sun = { 3.05f + 1.15f * sb, 2.88f - 0.32f * sb, 2.62f - 1.15f * sb };
    const Rgbf moon = { 0.22f, 0.30f, 0.52f };
    Rgbf s = { (day_sun.r * d + moon.r * n) * L.wm.sun_dim, (day_sun.g * d + moon.g * n) * L.wm.sun_dim, (day_sun.b * d + moon.b * n) * L.wm.sun_dim };
    s = desat(s, L.wm.grey * d);
    L.sun_rgb = { std::max(s.r, 0.08f), std::max(s.g, 0.10f), std::max(s.b, 0.14f) };

    const float amb_scale = power_outage ? 0.16f : 1.f;
    Rgbf a = { (0.10f + 0.28f * d + 0.08f * sb) * L.wm.amb_dim * amb_scale,
               (0.13f + 0.34f * d + 0.02f * sb) * L.wm.amb_dim * amb_scale,
               (0.24f + 0.44f * d - 0.05f * sb) * L.wm.amb_dim * amb_scale };
    L.ambient_rgb = desat(a, L.wm.grey * d * 0.8f);
    return L;
}

/** Aurora strength: night_factor*0.95 above 60 degrees latitude (ESUP), else 0. */
inline float aurora_strength(float night_factor, float latitude_deg) { return latitude_deg > 60.f ? night_factor * 0.95f : 0.f; }

// ---------------------------------------------------------------------------------------------------------
// Unreal mapping of the Rust numbers (this part is OUR choice, tuned by eye in the editor)
// ---------------------------------------------------------------------------------------------------------
struct UeLightParams
{
    float sun_lux = 0;          // atmosphere sun light intensity
    float moon_lux = 0;         // second directional light (night)
    float sky_scale = 1;        // sky light intensity multiplier
    float sun_color_grey = 0;   // 0 = white, 1 = fully desaturated (white anyway; kept for completeness)
    float exposure_bias_ev = 0; // post-process auto exposure bias
    float source_angle_deg = 0.5357f; // sun softness (overcast = soft shadows)
};

/**
 * Maps F-WORLD-04 to Unreal light intensities.
 *  clear_sun_lux : lux of a clear-noon sun (the project's env actor uses 10).
 *  moon_lux_clear: lux of the night light (Rust ratio moon/sun radiance = 0.30/2.9 ~ 0.10).
 *  twilight_extend: shifts the day_t window down so the (physically attenuated) sun keeps lighting the sky after the
 *                   geometric sunset; 0 = exact Rust window.
 */
inline UeLightParams map_to_unreal(const Lighting& L, float clear_sun_lux, float moon_lux_clear, float twilight_extend, float night_exposure_ev)
{
    UeLightParams P;
    const float day_ue = clamp01((L.sun_elev + 0.06f + twilight_extend) / 0.22f);
    P.sun_lux = clear_sun_lux * L.wm.sun_dim * day_ue;
    P.moon_lux = moon_lux_clear * L.night_factor * (0.35f + 0.65f * L.wm.amb_dim);
    P.sky_scale = L.wm.amb_dim;
    P.sun_color_grey = L.wm.grey * L.day_t;
    P.exposure_bias_ev = -night_exposure_ev * L.night_factor;
    P.source_angle_deg = lerpf(0.5357f, 4.0f, clamp01(L.wm.grey * 1.4f));
    return P;
}

// ---------------------------------------------------------------------------------------------------------
// F-GFX-01 Rust-side weather table (fog colour, density per metre, wet) and cloud slab per weather
// ---------------------------------------------------------------------------------------------------------
struct FogRow { Rgbf rgb; float density_per_m; float wet; };
inline FogRow fog_row(Weather w)
{
    switch (w)
    {
    case Weather::Clear:        return { { 0.66f, 0.80f, 0.94f }, 1.8e-5f, 0.0f };
    case Weather::Cloudy:       return { { 0.58f, 0.67f, 0.77f }, 1.4e-4f, 0.1f };
    case Weather::Rain:         return { { 0.36f, 0.45f, 0.56f }, 3.8e-4f, 1.0f };
    case Weather::Fog:          return { { 0.74f, 0.79f, 0.84f }, 1.25e-3f, 0.35f };
    case Weather::Snow:         return { { 0.80f, 0.85f, 0.92f }, 5.2e-4f, 0.2f };
    case Weather::Thunderstorm: return { { 0.24f, 0.28f, 0.36f }, 5.8e-4f, 1.0f };
    case Weather::WindShear:    return { { 0.46f, 0.52f, 0.60f }, 3.2e-4f, 0.6f };
    default:                    return { { 0.66f, 0.80f, 0.94f }, 1.8e-5f, 0.0f };
    }
}
/** Fog colour darkening at night: x(1 - 0.78/0.76/0.68 * night). */
inline Rgbf fog_color_night(const Rgbf& c, float night) { return { c.r * (1.f - 0.78f * night), c.g * (1.f - 0.76f * night), c.b * (1.f - 0.68f * night) }; }

struct CloudSlab { float cover, base_m, thick_m, dark; };
/** F-GFX-01: slab per weather (base/thickness in metres, cover 0..1, dark 0..1). */
inline CloudSlab cloud_slab(Weather w)
{
    switch (w)
    {
    case Weather::Clear:        return { 0.30f, 1700.f, 1800.f, 0.00f };
    case Weather::Cloudy:       return { 0.64f, lerpf(1700.f, 650.f, 0.35f), lerpf(1800.f, 700.f, 0.35f), 0.15f };
    case Weather::WindShear:    return { 0.60f, 1500.f, 1500.f, 0.20f };
    case Weather::Rain:         return { 0.95f, lerpf(1700.f, 650.f, 0.85f), lerpf(1800.f, 700.f, 0.85f), 0.55f };
    case Weather::Snow:         return { 0.97f, lerpf(1700.f, 650.f, 0.90f), lerpf(1800.f, 700.f, 0.90f), 0.35f };
    case Weather::Thunderstorm: return { 1.00f, 950.f, 4200.f, 1.00f };
    case Weather::Fog:          return { 1.00f, 220.f, 520.f, 0.30f };
    default:                    return { 0.30f, 1700.f, 1800.f, 0.f };
    }
}

/** F-WORLD-04 visibility (m) and wind (kt) per weather. */
inline float visibility_m(Weather w)
{
    switch (w)
    {
    case Weather::Clear: return 16000.f; case Weather::Cloudy: return 12000.f; case Weather::Rain: return 5800.f;
    case Weather::Snow: return 3400.f;   case Weather::Fog: return 1600.f;     case Weather::Thunderstorm: return 2800.f;
    case Weather::WindShear: return 6200.f; default: return 16000.f;
    }
}
inline float wind_kts(Weather w)
{
    switch (w) { case Weather::Thunderstorm: return 26.f; case Weather::Rain: return 17.f; case Weather::Snow: return 14.f; default: return 9.f; }
}

// ---------------------------------------------------------------------------------------------------------
// F-GFX-04 final grade (saturation / white balance / contrast)
// ---------------------------------------------------------------------------------------------------------
inline float post_grey(Weather w)
{
    switch (w)
    {
    case Weather::Clear: return 0.00f; case Weather::Cloudy: return 0.10f; case Weather::Rain: return 0.22f; case Weather::Fog: return 0.15f;
    case Weather::Snow: return 0.10f;  case Weather::Thunderstorm: return 0.26f; case Weather::WindShear: return 0.12f; default: return 0.f;
    }
}
struct Grade { float saturation; Rgbf wb; float contrast; };
/** golden = sunset_band, night = night_factor.  contrast is the Rust value (0.28 +- ..); wb is a per-channel multiplier. */
inline Grade compute_grade(float golden, float night, Weather w)
{
    Grade G;
    const float grey = post_grey(w);
    G.saturation = (1.05f + 0.07f * golden - 0.10f * night) * (1.f - grey);
    const Rgbf warm = { lerpf(1.f, 1.045f, golden), 1.f, lerpf(1.f, 0.925f, golden) };
    G.wb = { warm.r * lerpf(1.f, 0.90f, night), warm.g * lerpf(1.f, 0.97f, night), warm.b * lerpf(1.f, 1.12f, night) };
    G.contrast = 0.28f + 0.05f * (1.f - grey) - 0.06f * night;
    return G;
}
/** Rust manual exposure curve (F-GFX-04): 1.18 + 0.85 night - 0.12 max(sun_y,0) (1-night). */
inline float manual_exposure(float night, float sun_y) { return 1.18f + 0.85f * night - 0.12f * std::max(sun_y, 0.f) * (1.f - night); }

// ---------------------------------------------------------------------------------------------------------
// F-GFX-10 quality profiles -> console variables (names are Unreal cvars; a missing one is only logged)
// ---------------------------------------------------------------------------------------------------------
enum class Quality : int { Low = 0, Medium, High, Ultra, Count };

struct CVarEntry { const char* name; float value[4]; };   // value per Quality {Low, Medium, High, Ultra}

// The sg.* scalability groups are applied first (0 low, 1 medium, 2 high, 3 epic); explicit r.* entries then override them.
inline const CVarEntry* quality_cvars(int& count)
{
    static const CVarEntry T[] =
    {
        { "sg.ShadowQuality",                 { 1, 2, 3, 3 } },
        { "sg.GlobalIlluminationQuality",     { 1, 2, 3, 3 } },
        { "sg.ReflectionQuality",             { 1, 2, 3, 3 } },
        { "sg.PostProcessQuality",            { 1, 2, 3, 3 } },
        { "sg.TextureQuality",                { 2, 3, 3, 3 } },
        { "sg.EffectsQuality",                { 1, 2, 3, 3 } },
        { "sg.ViewDistanceQuality",           { 1, 2, 3, 3 } },
        { "sg.AntiAliasingQuality",           { 1, 2, 3, 3 } },
        { "sg.ShadingQuality",                { 1, 2, 3, 3 } },
        { "r.ScreenPercentage",               { 67, 80, 100, 100 } },
        { "r.MaxAnisotropy",                  { 4, 8, 16, 16 } },
        { "r.Tonemapper.Sharpen",             { 0.0f, 0.30f, 0.40f, 0.40f } },
        { "r.BloomQuality",                   { 3, 4, 5, 5 } },
        { "r.MotionBlurQuality",              { 0, 2, 4, 4 } },
        { "r.Shadow.Virtual.MaxPhysicalPages",{ 2048, 3072, 4096, 6144 } },
        { "r.Shadow.Virtual.ResolutionLodBiasDirectional", { 1.0f, 0.5f, 0.0f, -0.5f } },
        { "r.Shadow.Virtual.SMRT.RayCountDirectional",     { 2, 4, 7, 8 } },
        { "r.Shadow.Virtual.SMRT.SamplesPerRayDirectional",{ 3, 5, 8, 10 } },
        { "r.Nanite.MaxPixelsPerEdge",        { 2.0f, 1.5f, 1.0f, 1.0f } },
        { "r.Lumen.DiffuseIndirect.Allow",    { 1, 1, 1, 1 } },
        { "r.Lumen.Reflections.Allow",        { 0, 1, 1, 1 } },
        { "r.Lumen.Reflections.DownsampleFactor", { 2, 1, 1, 1 } },
        { "r.Lumen.ScreenProbeGather.TracingOctahedronResolution", { 6, 8, 8, 10 } },
        { "r.VolumetricFog",                  { 0, 1, 1, 1 } },
        { "r.VolumetricFog.GridPixelSize",    { 16, 16, 12, 8 } },
        { "r.VolumetricCloud.ViewRaySampleMaxCount", { 192, 320, 512, 768 } },
    };
    count = static_cast<int>(sizeof(T) / sizeof(T[0]));
    return T;
}

struct QualityLook
{
    float lumen_scene_lighting_quality, lumen_final_gather_quality, lumen_scene_detail, lumen_scene_view_distance_cm;
    bool  lumen_reflections;     // post-process ReflectionMethod = Lumen, else screen space
    bool  volumetric_fog;
    bool  moon_light;
    bool  stars;
    int   rain_layers;           // camera-attached streak cylinders
    float motion_blur_amount;    // F-GFX-04 uses 0.45 in the Rust game; in first person we keep it lower
    float ao_intensity;
};
inline QualityLook quality_look(Quality q)
{
    switch (q)
    {
    case Quality::Low:    return { 0.50f, 0.50f, 0.60f, 15000.f,  false, false, true, true, 1, 0.00f, 0.50f };
    case Quality::Medium: return { 0.75f, 0.75f, 0.80f, 30000.f,  true,  true,  true, true, 2, 0.15f, 0.55f };
    case Quality::High:   return { 1.00f, 1.00f, 1.00f, 60000.f,  true,  true,  true, true, 3, 0.25f, 0.60f };
    case Quality::Ultra:  return { 1.50f, 2.00f, 1.50f, 100000.f, true,  true,  true, true, 3, 0.30f, 0.65f };
    default:              return { 1.00f, 1.00f, 1.00f, 60000.f,  true,  true,  true, true, 3, 0.25f, 0.60f };
    }
}
inline const char* quality_name(Quality q)
{
    switch (q) { case Quality::Low: return "Low"; case Quality::Medium: return "Medium"; case Quality::High: return "High"; case Quality::Ultra: return "Ultra"; default: return "High"; }
}

// ---------------------------------------------------------------------------------------------------------
// Lightning (F-GFX-01 "lightning(t)" is a shader function; this is our own random flash generator)
// ---------------------------------------------------------------------------------------------------------
/** Flash envelope for time `t` seconds since a strike started: 2-3 quick pulses decaying.  Returns 0..1. */
inline float lightning_envelope(float t, int pulses = 3)
{
    if (t < 0.f) { return 0.f; }
    float v = 0.f;
    for (int i = 0; i < pulses; ++i)
    {
        const float s = t - 0.085f * i;                 // pulses 85 ms apart
        if (s >= 0.f) { v = std::max(v, std::exp(-s * (9.f + 5.f * i)) * (i == 0 ? 1.f : 0.7f / (1.f + i))); }
    }
    return clamp01(v);
}

} // namespace dflook
