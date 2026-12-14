// 24 h sun / weather / ATIS model. Port of src/sim/environment.rs and the weather/ATIS tables in src/state/mod.rs.
// Pure functions where possible so the render package can call them without a Simulation.
#pragma once
#include "Dfl/sim_api.h"
#include <vector>

namespace dfl {

constexpr float kTau = 6.283185307179586f;

/** `sun_elev` term of the sun model: sin(day_angle)*0.90 + 0.17, day_angle = ((hour-6)/24)*TAU. */
float env_sun_elev(float hour);
/** 0 = full night .. 1 = full day: clamp((sun_elev + 0.06) / 0.22, 0, 1). */
float env_day_t(float hour);

/** Result of the lighting model (linear HDR values, as in the Rust). */
struct SunSample {
    Vec3 dir; Vec3 color; Vec3 ambient; float night_factor = 1, aurora_strength = 0, sun_elev = 0, day_t = 0;
};
SunSample env_sample(float hour, float latitude_deg, WeatherType weather, bool power_outage);

ShiftPeriod shift_from_hour(float hour);
const char* shift_name(ShiftPeriod p);
float visibility_for_weather(WeatherType w);
float altimeter_for_weather(WeatherType w);
float wind_speed_for_weather(WeatherType w);           // freeform weather cycle values (26/17/14/9 kt)
const char* weather_name(WeatherType w);

/** Lighting + ambient traffic state for one airport. */
class EnvironmentSim {
public:
    void init_for_airport(const AirportDef& ap);
    void update(float hour, float latitude_deg, WeatherType weather, bool power_outage, float dt);

    Vec3 sun_dir, sun_color, ambient_color;
    float night_factor = 1, aurora_strength = 0;
    std::vector<AmbientTraffic> ambient_entities;
};

} // namespace dfl
