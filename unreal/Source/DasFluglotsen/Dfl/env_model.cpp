#include "Dfl/env_model.h"
#include "Dfl/taxinet.h"
#include <algorithm>
#include <cmath>

namespace dfl {

namespace {
float clamp01(float v) { return std::min(std::max(v, 0.0f), 1.0f); }
struct Dim { float sun, amb, grey; };
Dim dims_for(WeatherType w) {
    switch (w) {
        case WeatherType::Clear: return {1.0f, 1.0f, 0.0f};
        case WeatherType::Cloudy: return {0.58f, 0.88f, 0.30f};
        case WeatherType::Rain: return {0.20f, 0.80f, 0.62f};
        case WeatherType::WindShear: return {0.46f, 0.84f, 0.40f};
        case WeatherType::Fog: return {0.24f, 0.84f, 0.60f};
        case WeatherType::Snow: return {0.30f, 0.95f, 0.55f};
        case WeatherType::Thunderstorm: return {0.10f, 0.58f, 0.55f};
    }
    return {1.0f, 1.0f, 0.0f};
}
Vec3 desat(Vec3 c, float k) {
    float l = c.x * 0.30f + c.y * 0.59f + c.z * 0.11f;
    Vec3 o; o.x = c.x + (l - c.x) * k; o.y = c.y + (l - c.y) * k; o.z = c.z + (l - c.z) * k; return o;
}
} // namespace

float env_sun_elev(float hour) { float a = ((hour - 6.0f) / 24.0f) * kTau; return std::sin(a) * 0.90f + 0.17f; }
float env_day_t(float hour) { return clamp01((env_sun_elev(hour) + 0.06f) / 0.22f); }

SunSample env_sample(float hour, float latitude_deg, WeatherType weather, bool power_outage) {
    SunSample o;
    float day_angle = ((hour - 6.0f) / 24.0f) * kTau;
    float sun_elev = std::sin(day_angle) * 0.90f + 0.17f;
    float sun_horiz = std::cos(day_angle);
    float sx = sun_horiz * 0.86f, sy = std::max(sun_elev, -0.32f), sz = -0.52f;
    float len = std::max(std::sqrt(sx * sx + sy * sy + sz * sz), 0.001f);
    o.dir.x = sx / len; o.dir.y = sy / len; o.dir.z = sz / len;
    float day_t = clamp01((sun_elev + 0.06f) / 0.22f);
    o.sun_elev = sun_elev; o.day_t = day_t; o.night_factor = 1.0f - day_t;
    float sunset_band = std::max(1.0f - std::min(std::fabs(sun_elev - 0.12f) / 0.26f, 1.0f), 0.0f) * day_t;
    Dim d = dims_for(weather);
    Vec3 day_sun; day_sun.x = 3.05f + 1.15f * sunset_band; day_sun.y = 2.88f - 0.32f * sunset_band; day_sun.z = 2.62f - 1.15f * sunset_band;
    const float moon[3] = {0.22f, 0.30f, 0.52f};
    Vec3 raw;
    raw.x = (day_sun.x * day_t + moon[0] * o.night_factor) * d.sun;
    raw.y = (day_sun.y * day_t + moon[1] * o.night_factor) * d.sun;
    raw.z = (day_sun.z * day_t + moon[2] * o.night_factor) * d.sun;
    Vec3 sun_rgb = desat(raw, d.grey * day_t);
    o.color.x = std::max(sun_rgb.x, 0.08f); o.color.y = std::max(sun_rgb.y, 0.10f); o.color.z = std::max(sun_rgb.z, 0.14f);
    float amb_scale = power_outage ? 0.16f : 1.0f;
    Vec3 amb;
    amb.x = (0.10f + 0.28f * day_t + 0.08f * sunset_band) * d.amb * amb_scale;
    amb.y = (0.13f + 0.34f * day_t + 0.02f * sunset_band) * d.amb * amb_scale;
    amb.z = (0.24f + 0.44f * day_t - 0.05f * sunset_band) * d.amb * amb_scale;
    o.ambient = desat(amb, d.grey * day_t * 0.8f);
    o.aurora_strength = latitude_deg > 60.0f ? o.night_factor * 0.95f : 0.0f;
    return o;
}

ShiftPeriod shift_from_hour(float h) {
    if (h >= 6.0f && h < 14.0f) return ShiftPeriod::Morning;
    if (h >= 14.0f && h < 22.0f) return ShiftPeriod::Afternoon;
    return ShiftPeriod::Night;
}
const char* shift_name(ShiftPeriod p) { return p == ShiftPeriod::Morning ? "Morning" : p == ShiftPeriod::Afternoon ? "Afternoon" : "Night"; }

float visibility_for_weather(WeatherType w) {
    switch (w) {
        case WeatherType::Clear: return 16000.0f; case WeatherType::Cloudy: return 12000.0f; case WeatherType::Rain: return 5800.0f;
        case WeatherType::Snow: return 3400.0f; case WeatherType::Fog: return 1600.0f; case WeatherType::Thunderstorm: return 2800.0f;
        case WeatherType::WindShear: return 6200.0f;
    }
    return 16000.0f;
}
float altimeter_for_weather(WeatherType w) {
    switch (w) {
        case WeatherType::Thunderstorm: return 29.64f; case WeatherType::Rain: case WeatherType::WindShear: return 29.82f;
        case WeatherType::Snow: return 29.89f; case WeatherType::Fog: return 30.04f; case WeatherType::Cloudy: return 30.01f;
        case WeatherType::Clear: return 30.14f;
    }
    return 30.14f;
}
float wind_speed_for_weather(WeatherType w) {
    switch (w) { case WeatherType::Thunderstorm: return 26.0f; case WeatherType::Rain: return 17.0f; case WeatherType::Snow: return 14.0f; default: return 9.0f; }
}
const char* weather_name(WeatherType w) {
    switch (w) {
        case WeatherType::Clear: return "Clear"; case WeatherType::Cloudy: return "Cloudy"; case WeatherType::Rain: return "Rain";
        case WeatherType::Fog: return "Fog"; case WeatherType::Snow: return "Snow"; case WeatherType::Thunderstorm: return "Thunderstorm";
        case WeatherType::WindShear: return "WindShear";
    }
    return "Clear";
}

void EnvironmentSim::init_for_airport(const AirportDef& ap) {
    ambient_entities.clear();
    static const Rgb cols[5] = {{0.85f, 0.22f, 0.22f}, {0.92f, 0.92f, 0.94f}, {0.20f, 0.48f, 0.85f}, {0.94f, 0.78f, 0.20f}, {0.25f, 0.28f, 0.32f}};
    for (const LandmarkDef& lm : ap.landmarks) {
        if (lm.kind == "Highway") {
            float len = std::max(lm.size.x, lm.size.z);
            for (int i = 0; i < 14; ++i) {
                float dir = (i % 2 == 0) ? 1.0f : -1.0f;
                float offset = -len * 0.45f + ((float)i / 14.0f) * len * 0.9f;
                AmbientTraffic t; t.kind = AmbientKind::HighwayCar;
                t.pos.x = lm.center.x; t.pos.y = 0.8f; t.pos.z = lm.center.z;
                t.heading_deg = std::fmod(lm.yaw_deg + (dir > 0.0f ? 0.0f : 180.0f), 360.0f);
                t.speed_mps = (24.0f + (float)(i % 4) * 4.0f) * dir;
                t.color = cols[i % 5]; t.track_offset = offset; t.track_len = len * 0.46f; t.track_center = lm.center; t.track_yaw = lm.yaw_deg;
                ambient_entities.push_back(t);
            }
        } else if (lm.kind == "HarborShips") {
            for (int i = 0; i < 4; ++i) {
                AmbientTraffic t; t.kind = AmbientKind::HarborShip;
                t.pos.x = lm.center.x + (float)i * 180.0f; t.pos.y = 0; t.pos.z = lm.center.z - (float)i * 120.0f;
                t.heading_deg = 65.0f + (float)i * 25.0f; t.speed_mps = 6.5f; t.color = {0.65f, 0.22f, 0.18f};
                t.track_offset = (float)i * 120.0f - 200.0f; t.track_len = 750.0f; t.track_center = lm.center; t.track_yaw = 65.0f;
                ambient_entities.push_back(t);
            }
        } else if (lm.kind == "MaglevTrack") {
            AmbientTraffic t; t.kind = AmbientKind::MaglevTrain;
            t.pos.x = lm.center.x; t.pos.y = 8.5f; t.pos.z = lm.center.z; t.heading_deg = lm.yaw_deg; t.speed_mps = 118.0f;
            t.color = {0.95f, 0.96f, 0.99f}; t.track_offset = -1200.0f; t.track_len = 1350.0f; t.track_center = lm.center; t.track_yaw = lm.yaw_deg;
            ambient_entities.push_back(t);
        }
    }
}

void EnvironmentSim::update(float hour, float latitude_deg, WeatherType weather, bool power_outage, float dt) {
    SunSample s = env_sample(hour, latitude_deg, weather, power_outage);
    sun_dir = s.dir; sun_color = s.color; ambient_color = s.ambient; night_factor = s.night_factor; aurora_strength = s.aurora_strength;
    for (AmbientTraffic& e : ambient_entities) {
        e.track_offset += e.speed_mps * dt;
        if (e.track_offset > e.track_len) e.track_offset = -e.track_len;
        else if (e.track_offset < -e.track_len) e.track_offset = e.track_len;
        float rad = deg2rad(e.track_yaw);
        float lane = e.speed_mps >= 0.0f ? 6.0f : -6.0f;
        e.pos.x = e.track_center.x + std::cos(rad) * e.track_offset - std::sin(rad) * lane;
        e.pos.z = e.track_center.z + std::sin(rad) * e.track_offset + std::cos(rad) * lane;
    }
}

} // namespace dfl
