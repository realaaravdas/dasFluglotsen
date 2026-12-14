// Ramp operations logic (tugs, baggage, fuel, stairs, de-ice, emergency vehicles, people). Port of src/sim/ground.rs.
// Also holds the pure choreography functions (fuel_phase, chock_phase, bag_*) the render package animates from.
#pragma once
#include "Dfl/ground_types.h"
#include "Dfl/sim_api.h"
#include "Dfl/sim_util.h"
#include "Dfl/taxinet.h"
#include <unordered_set>
#include <vector>

namespace dfl {

constexpr float kFuelReleaseT = 9.0f;      // turnaround seconds left at which the fuel truck is released
constexpr float kBagCycleS = 8.0f;
constexpr float kBagSwitchT = 40.0f;
constexpr float kPushDistanceM = 30.0f;
constexpr float kFuelDisconnectT = kFuelReleaseT + 17.5f + 1.0f;

bool bag_unloading(float t_left);                  // arrival bags come off while more than kBagSwitchT remains
uint32_t bag_cap(float aircraft_length_m);         // 36 for > 55 m else 22
enum class BagStage { Pick, Carry, Place, Return };
float bag_u(float walk_phase, uint8_t slot);
void bag_stage(float u, BagStage& stage, float& progress);
bool bag_carrying(float u);
Vec2 bag_foot_at(Vec2 pos, float heading_deg);
float push_speed(float d);                          // m/s, d = metres pushed so far
float fuel_truck_side(float span);

enum class FuelStage { Waiting, Dismount, BondWalk, BondClip, BondBack, HoseWalk, Connect, Monitor, DisWalk, Disconnect, HoseBack, BondOff, Remount, Done };
struct FuelPhase { FuelStage stage = FuelStage::Waiting; float u = 0, bond = 0, link = 0; };
FuelPhase fuel_phase(float dwell_s, float t_left);

enum class ChockStage { Idle, Walk, Work, Away };
struct ChockPhase { ChockStage stage = ChockStage::Idle; float progress = 0; bool chocks_on = false, placing = true; };
ChockPhase chock_phase(float t_left);

/** Route along the real taxi graph from `from` to `to`, finishing with a straight leg to the exact spot. */
std::vector<Vec2> plan_route(const TaxiNet& net, Vec2 from, Vec2 to);

class GroundOps {
public:
    void init_for_airport(const AirportDef& ap, Rng& rng);
    /** `aircraft` is read-only. `db` supplies aircraft lengths/spans. */
    void tick(const AirportDef& ap, const TaxiNet& net, const Database* db, const std::vector<Aircraft>& aircraft, bool emergency_active,
              float deice_speed_mult, float crew_speed_mult, float dt, Rng& rng);

    std::vector<GroundVehicle> vehicles;
    std::vector<Jetbridge> jetbridges;
    std::vector<GroundPerson> people;
    uint32_t bags_rescued_delta = 0;
    std::unordered_set<uint32_t> pushback_done;
};

} // namespace dfl
