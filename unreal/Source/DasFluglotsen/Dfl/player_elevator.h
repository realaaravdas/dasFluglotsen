// Tower elevator ride (cab <-> terminal <-> ground): port of open_elevator_menu / elevator_choose / step_elevator / arrive_at
// from src/sim/player.rs (FEATURES.md F-PLAYER-04). Plain C++17, no Unreal includes. The sim owns captions/log side effects
// (Chief Weber warning when leaving without a handover, "Back at the console after ..."); this file owns the state machine and camera.
#pragma once
#include "Dfl/player_cab.h"
#include "Dfl/player_collision.h"
#include <string>

namespace dfl {

constexpr float kElevatorRideS = 6.0f;
constexpr float kTerminalLevelY = 3.4f;     // concourse floor (CON_FY)

enum class Level { Cab, Terminal, Ground };
const char* level_label(Level l);           // "Back up to tower cab" / "Terminal concourse" / "Ground level / apron"
/** Menu keys 1..3 -> Terminal, Ground, Cab. */
bool level_from_menu_key(int n, Level* out);

/** Where a level's arrival spot is: Cab = tower centre at cab height; Terminal = walk-map entry "tower_elevator_car" (primary tower
 *  only, needs a walk map); Ground = 3.4 m outside the lobby door. Returns false when the level does not exist here. */
bool level_spot(const AirportDef& ap, size_t tower_idx, Level level, const WalkWorld& world, Vec3* pos, float* heading_deg);

enum class RidePhase { Menu, Moving };
struct Ride { RidePhase phase = RidePhase::Menu; float t = 0; Level from = Level::Cab, to = Level::Cab; };

struct ElevatorFrame {
    bool in_ride = false;
    bool moving = false;
    Vec3 eye, look;                // cabin camera while Moving
    float fov = 66.0f;
    float fade = 0;                // 0 clear .. 1 black
    bool ding = false;             // play one ElevatorDing this frame
    bool arrived = false;          // ride finished this frame: call arrive_*()
    Level arrive_level = Level::Cab;
};

class ElevatorSim {
public:
    bool active() const { return has_ride_; }
    const Ride& ride() const { return ride_; }
    bool in_menu() const { return has_ride_ && ride_.phase == RidePhase::Menu; }
    bool moving() const { return has_ride_ && ride_.phase == RidePhase::Moving; }

    /** Opens the destination menu at `from`. Refused during a ride or in Landing mode. */
    bool open_menu(Level from, bool landing_mode);
    void cancel();
    /** Picks a destination. Returns "" on success, else the refusal ("You are already on this level" / "No terminal is modelled at this airport" / ...). */
    std::string choose(Level to, bool destination_exists);
    /** `leaving_cab_without_relief` is true when the ride started at the cab and no colleague covers: the sim posts the warning. */
    bool leaving_cab() const { return has_ride_ && ride_.from == Level::Cab; }
    void force_end() { has_ride_ = false; ding_done_ = false; }

    /** Advances a Moving ride. Level heights: Cab = tower.cab_height_m, Terminal 3.4, Ground 0. */
    ElevatorFrame step(float dt, const TowerDef& tower);

private:
    bool has_ride_ = false;
    Ride ride_;
    bool ding_done_ = false;
};

/** Cab arrival: player at local (0, 1.68, 2.9 s) stepped back by 0.15 until not blocked, yaw 0, pitch -6, elevator door open. */
void arrive_in_cab(CabState& cab, float cab_radius);

} // namespace dfl
