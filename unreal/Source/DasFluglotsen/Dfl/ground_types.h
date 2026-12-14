// Plain data for the ramp-operations simulation (src/sim/ground.rs). Logic lives in ground.h / ground.cpp.
#pragma once
#include "Dfl/types.h"
#include <cstdint>
#include <string>
#include <vector>

namespace dfl {

enum class GroundVehicleKind {
    PushbackTug, StairTruck, PaxBus, BaggageTractor, FuelTruck, CargoLoader, ToiletTruck, DeIceTruck,
    FireTruck, Ambulance, AirportShuttle, CrewBuggy
};
enum class VehJob { Idle, Going, Working, Coupling, Pushing, Releasing, Returning };
enum class BaggageState { Patrolling, StoppedForDroppedBag, WorkerRetrieving };

struct Cart { float x = 0, z = 0, heading_deg = 0; };

struct GroundVehicle {
    uint32_t id = 0;
    GroundVehicleKind kind = GroundVehicleKind::PushbackTug;
    Vec3 pos;                              // x east, y up, z south
    float heading_deg = 0, speed_mps = 0;
    Vec2 target_pos, home_pos;
    uint32_t assigned_aircraft_id = 0;     // 0 = none
    float lift_height_m = 0;
    bool beacon_on = false, active_spray = false;
    BaggageState baggage_state = BaggageState::Patrolling;
    bool has_dropped_bag = false; Vec3 dropped_bag_pos;
    float state_timer_s = 0;
    uint32_t patrol_idx = 0;
    VehJob job = VehJob::Idle;
    std::vector<Vec2> route;
    Vec2 work_pos; float work_hdg = 0;
    uint32_t bags = 0;
    Cart carts[3];                         // trailing baggage carts (baggage tractor only)
    float dwell_s = 0;
    bool unloading = false;
};

struct Jetbridge {
    std::string gate_id; Vec2 base_pos; float heading_deg = 0;
    float extension = 0, target_extension = 0;      // 0 retracted .. 1 docked
};

enum class PersonRole { Passenger, BaggageHandler, RampMarshal, ParkJogger, KiteFlyer, PushbackCrew, Fueler };

struct GroundPerson {
    uint32_t id = 0;
    PersonRole role = PersonRole::Passenger;
    Vec3 pos; Vec2 target;
    float heading_deg = 0, walk_phase = 0;
    Rgb shirt;
    bool active = false;
    uint32_t owner = 0;
    bool carrying = false;
    uint8_t slot = 0;
};

} // namespace dfl
