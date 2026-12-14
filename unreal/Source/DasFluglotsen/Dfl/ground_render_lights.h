// Night airfield lighting layout (port of the geometry in src/render/airlights.rs runway_lights / approach_lights / papi, plus taxiway lights
// from the taxi graph and apron flood poles from the gate nodes). Plain C++17, std only. Rust frame: x east, y up, z south, metres.
// The Unreal side (Render/DfAirfieldLights) turns the point lists into instanced emissive meshes and a small pool of real spot lights.
#pragma once
#include "Dfl/types.h"
#include <cstdint>
#include <vector>

namespace dfl {

enum class AirLightClass : uint8_t {
    RwEdgeWhite, RwEdgeAmber,          // runway edge lights, amber over the last 610 m of each end
    CentreWhite, CentreRed,            // runway centreline, red in the last 300 m, alternating red/white 300..900 m
    ThresholdGreen, EndRed,            // threshold bar (+ wing bars) and runway end bar
    ApproachWhite, ApproachRed,        // ALSF-2 style approach system (runways with ILS or longer than 2400 m)
    TaxiCentreGreen, TaxiEdgeBlue,
    PoleLamp,                          // flood-light heads on apron poles
    Count
};
constexpr int kAirLightClassCount = static_cast<int>(AirLightClass::Count);

struct AirLight { float x = 0, y = 0, z = 0; AirLightClass cls = AirLightClass::RwEdgeWhite; };

/** One PAPI lamp unit. White when the pilot is above that unit's transition angle (see papi_unit_white). */
struct PapiUnit {
    float x = 0, y = 0.55f, z = 0;     // lamp position
    float base_x = 0, base_z = 0;      // unit 0 of the bank (angle is measured from here)
    float ax = 0, az = 0;              // unit vector along the approach path, pointing away from the runway end (toward the pilot)
    float glide_deg = 3;
    int unit = 0;                      // 0 = innermost
    int runway = 0, end = 0;           // runway index, end 0/1 (-1/+1 along the runway forward axis)
};

struct FloodPole { float x = 0, z = 0, height = 24; };

struct AirfieldLayout {
    std::vector<AirLight> lights;
    std::vector<PapiUnit> papi;
    std::vector<FloodPole> poles;
    size_t count(AirLightClass c) const { size_t n = 0; for (const AirLight& l : lights) if (l.cls == c) ++n; return n; }
};

/** Builds all static light positions for an airport. `max_taxi_lights` caps the taxiway lights (spacing is widened to fit). */
void build_airfield_layout(const AirportDef& ap, AirfieldLayout& out, size_t max_taxi_lights = 12000);

/** Elevation angle of the eye above the PAPI bank (airlights.rs papi: atan2(eye_y - 0.8, distance along the approach path)). Degrees. */
float papi_view_angle_deg(const PapiUnit& u, float cam_x, float cam_y, float cam_z);
/** Lamp colour: white when the angle is above the transition of this unit (g-0.5, g-0.17, g+0.17, g+0.5 for units 3,2,1,0). */
bool papi_unit_white(const PapiUnit& u, float view_angle_deg);

} // namespace dfl
