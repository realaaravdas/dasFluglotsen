#include "Dfl/player_elevator.h"
#include <algorithm>
#include <cmath>

namespace dfl {

const char* level_label(Level l) {
    switch (l) {
    case Level::Cab: return "Back up to tower cab";
    case Level::Terminal: return "Terminal concourse";
    case Level::Ground: return "Ground level / apron";
    }
    return "";
}

bool level_from_menu_key(int n, Level* out) {
    static const Level order[3] = {Level::Terminal, Level::Ground, Level::Cab};
    if (n < 1 || n > 3) return false;
    if (out) *out = order[n - 1];
    return true;
}

bool level_spot(const AirportDef& ap, size_t tower_idx, Level level, const WalkWorld& world, Vec3* pos, float* heading_deg) {
    if (ap.towers.empty()) return false;
    const TowerDef& tw = ap.towers[tower_idx % ap.towers.size()];
    switch (level) {
    case Level::Cab:
        if (pos) *pos = Vec3{tw.pos.x, tw.cab_height_m, tw.pos.z};
        if (heading_deg) *heading_deg = 0.0f;
        return true;
    case Level::Terminal: {
        if (tower_idx != 0) return false;
        const WalkEntry* e = world.find_entry("tower_elevator_car");
        if (!e) return false;
        if (pos) *pos = e->pos;
        if (heading_deg) *heading_deg = e->heading_deg;
        return true;
    }
    case Level::Ground: {
        Vec2 door, spot;
        tower_ground_door(tw, &door, &spot);
        if (pos) *pos = Vec3{spot.x, 0.0f, spot.z};
        if (heading_deg) *heading_deg = 0.0f;
        return true;
    }
    }
    return false;
}

bool ElevatorSim::open_menu(Level from, bool landing_mode) {
    if (has_ride_ || landing_mode) return false;
    has_ride_ = true;
    ride_ = Ride{RidePhase::Menu, 0.0f, from, from};
    ding_done_ = false;
    return true;
}

void ElevatorSim::cancel() {
    if (has_ride_ && ride_.phase == RidePhase::Menu) has_ride_ = false;
}

std::string ElevatorSim::choose(Level to, bool destination_exists) {
    if (!has_ride_) return "Not in the elevator";
    if (ride_.phase != RidePhase::Menu) return "Already moving";
    if (to == ride_.from) return "You are already on this level";
    if (!destination_exists) return "No terminal is modelled at this airport";
    ride_.phase = RidePhase::Moving;
    ride_.to = to;
    ride_.t = 0.0f;
    ding_done_ = false;
    return "";
}

ElevatorFrame ElevatorSim::step(float dt, const TowerDef& tw) {
    ElevatorFrame f;
    if (!has_ride_) return f;
    f.in_ride = true;
    if (ride_.phase == RidePhase::Menu) return f;
    ride_.t += dt;
    auto y_of = [&](Level l) { return l == Level::Cab ? tw.cab_height_m : (l == Level::Terminal ? kTerminalLevelY : 0.0f); };
    const float u = std::min(std::max((ride_.t - 0.9f) / 4.3f, 0.0f), 1.0f);
    const float e = u * u * u * (u * (u * 6.0f - 15.0f) + 10.0f);   // smootherstep
    const float y = y_of(ride_.from) + (y_of(ride_.to) - y_of(ride_.from)) * e;
    const float moving = (ride_.t > 0.9f && ride_.t < 5.2f) ? 1.0f : 0.0f;
    const float shake = 0.0045f * moving * (std::sin(ride_.t * 37.0f) + std::cos(ride_.t * 23.0f) * 0.6f);
    f.moving = true;
    f.eye = Vec3{tw.pos.x, y + 1.62f + shake, tw.pos.z};
    f.look = Vec3{f.eye.x, f.eye.y - 0.15f, f.eye.z - 10.0f};
    f.fov = 66.0f;
    if (ride_.t < 0.45f) f.fade = 1.0f - ride_.t / 0.45f;
    else if (ride_.t > kElevatorRideS - 0.55f) f.fade = std::min(std::max((ride_.t - (kElevatorRideS - 0.55f)) / 0.55f, 0.0f), 1.0f);
    else f.fade = 0.0f;
    if (!ding_done_ && ride_.t > kElevatorRideS - 1.0f) { ding_done_ = true; f.ding = true; }
    if (ride_.t >= kElevatorRideS) {
        f.arrived = true;
        f.arrive_level = ride_.to;
        has_ride_ = false;
        ding_done_ = false;
    }
    return f;
}

void arrive_in_cab(CabState& cab, float cab_radius) {
    const float s = cab_radius / 9.0f;
    float z = 2.9f * s;
    int guard = 0;
    const std::vector<Vec2> nobody;
    while (cab_blocked(cab_radius, 0.0f, z, nobody) && guard < 40) { z -= 0.15f; ++guard; }
    cab.player_local_pos = Vec3{0.0f, kCabEyeStand, z};
    cab.yaw_deg = 0.0f;
    cab.pitch_deg = -6.0f;
    cab.seated_in_chair = false;
    cab.elevator_door_open = 1.0f;
}

} // namespace dfl
