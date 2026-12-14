// Tower cab: geometry, movement, seated camera, interactables, drone (port of src/sim/tower.rs; FEATURES.md F-PLAYER-01/02/03).
// Plain C++17, no Unreal includes. Cab-local coordinates: origin on the cab floor centre, x east, z south (runway side = -z),
// y up; yaw = compass degrees (0 = N = -z). All layout numbers scale with s = cab_radius / 9.
#pragma once
#include "Dfl/types.h"
#include <string>
#include <vector>

namespace dfl {

// ---- constants (tower.rs) ----
constexpr float kCabWalkSpeed = 4.2f;          // m/s, "in the look direction"
constexpr float kCabEyeStand = 1.68f, kCabEyeSeated = 1.28f;
constexpr float kCabPlayerRadius = 0.35f, kColleagueRadius = 0.55f;
constexpr float kCabFovDeg = 62.0f, kBinocularsFovDeg = 18.0f, kComputerFovDeg = 42.0f, kDroneFovDeg = 74.0f;
constexpr float kBalconyDoorDeg = 105.0f;      // BALCONY_DOOR_DEG
constexpr float kBalconyOutM = 1.9f;           // BALCONY_OUT_M
constexpr float kChairSpinDegPerS = 140.0f;
constexpr float kDroneSpeed = 22.0f, kDroneBoostSpeed = 70.0f, kDroneMinAlt = 1.5f, kDroneMaxAlt = 450.0f;
constexpr float kDroneStopMarginM = 22.0f;     // aircraft within length/2 + 22 m of the drone react (sim package)

/** Axis-aligned solid footprint in the cab: centre x/z, half extents. */
struct CabBox { float cx = 0, cz = 0, hx = 0, hz = 0; };

/** Radius of the console arc / glass line: max(0.84 r, 4.4). */
float cab_edge_radius(float cab_radius);
std::vector<CabBox> cab_obstacles(float cab_radius);
bool balcony_walkable(float cab_radius, float x, float z);
/** True when the player (radius 0.35) at cab-local (x, z) would overlap furniture, a console bay or a colleague. */
bool cab_blocked(float cab_radius, float x, float z, const std::vector<Vec2>& people);

enum class InteractableId {
    Elevator, CoffeeMachine, OfficeChair, AtcComputer, Binoculars, LightGun, WindowBlinds, EmergencyAlarm,
    DeskPlant, PaperAirplane, WallClock, DonutBox, StickyNotes, ShuttleCall, SecurityPc
};
constexpr int kInteractableCount = 15;
const char* interactable_prompt(InteractableId id);    // "[E] Brew Fresh Espresso (+Alertness)" etc.
const char* interactable_key(InteractableId id);       // "coffee", "chair", ... (UiReq::Interact ids)
bool interactable_from_key(const std::string& key, InteractableId* out);

enum class LightGunColor { Green, Red, White };
LightGunColor next_color(LightGunColor c);
const char* light_gun_label(LightGunColor c);          // "STEADY GREEN (Cleared Land/Takeoff)" etc.

struct CabInteractable { InteractableId id = InteractableId::AtcComputer; Vec3 local_pos; float radius = 1.0f; };

struct Colleague {
    std::string name, role;
    Vec3 local_pos, base_pos;
    float yaw_deg = 0, anim_phase = 0, callout_timer_s = 20;
    Rgb shirt;
};

struct DroneState {
    bool active = false;
    Vec3 pos;                       // world metres (x east, y up, z south)
    float yaw_deg = 0, pitch_deg = 0;
    bool boost = false;
    float up = 0;                   // +1 Space, -1 Ctrl/C
};

struct PaperPlane { bool active = false; Vec3 local_pos{1.3f, 1.15f, -4.1f}; Vec3 vel; float yaw_deg = 0; };

/** Camera pose in world metres. look = point 100 m ahead (Rust convention); fov = vertical degrees. */
struct CabCamera { Vec3 pos; Vec3 look; float fov = kCabFovDeg; float roll = 0; };

/** Inputs the interaction effects depend on (the sim owns these values). */
struct CabInteractCtx {
    float cab_radius = 9.0f;
    int espresso_level = 0;         // UpgradeId::EspressoBar level
    bool away = false;              // player.is_away(): computer refused
    bool computer_blocked = false;  // Landing mode / elevator ride: computer refused silently
    bool has_shuttle = false;       // airport has more than one tower
    std::string airport_icao, famous_for;
};

/** What the sim/UI has to do after an interaction; the cab-local state was already updated. */
enum class CabEffect {
    None, ComputerToggled, ComputerRefusedAway, SatDown, StoodUp, Brewed, Donut, DonutRefilled, OpenElevatorMenu,
    BinocularsToggled, LightGunFlashed, BlindsAdjusted, AlarmSounded, PlantWatered, PaperAirplaneThrown, ClockQuery,
    StickyNote, ShuttleCall, OpenSecurityPc
};
struct CabInteractResult {
    CabEffect effect = CabEffect::None;
    InteractableId id = InteractableId::AtcComputer;
    // generic caption (speaker / badge / text / seconds); text is empty when the sim composes it (clock, nordo)
    std::string speaker, badge, text; float seconds = 3.0f;
    float alertness_delta = 0;                       // Brewed: 24 + 12*level (cap 100 applied by the state owner), Donut: 8
    LightGunColor colour_used = LightGunColor::Green; // LightGunFlashed: colour that was just flashed (Green clears NORDO)
    bool computer_open = false;                      // ComputerToggled: new state
    bool seated = false;                             // SatDown / StoodUp
    bool binoculars = false;
    float blinds_tint = 0;
    int donuts_left = 0;
    int plant_level = 0;
};

class CabState {
public:
    CabState();

    // ---- state (mirrors TowerSim) ----
    Vec3 player_local_pos{0, kCabEyeStand, -2.0f};   // y = standing eye height above the cab floor
    float yaw_deg = 0, default_yaw_deg = 0, pitch_deg = -11.5f;
    bool seated_in_chair = false;
    float chair_spin_deg = 0;
    bool binoculars_zoom = false;
    bool computer_open = false;
    float computer_zoom = 0;                         // 0 = normal view .. 1 = zoomed into the centre monitor (smoothed 7.5/s)
    bool cctv_open = false;
    float blinds_tint = 0;                           // 0 clear .. 0.65 tinted
    float coffee_brewing_s = 0;
    float elevator_door_open = 0;                    // 0..1
    float elevator_riding_s = 0;
    LightGunColor light_gun_color = LightGunColor::Green;
    float light_gun_flash_s = 0, alarm_flash_s = 0;
    int plant_watered = 0;
    int donuts_remaining = 6;
    PaperPlane paper_plane;
    DroneState drone;
    bool cutscene_active = false;                    // freezes cab movement (set by whoever plays F-CINE)
    int focused = -1;                                // index into interactables, -1 = none
    std::vector<CabInteractable> interactables;
    std::vector<Colleague> colleagues;

    // ---- layout ----
    /** Re-lays out interactables, colleagues, player start for a cab radius (sync_to_cab_radius). */
    void sync_to_cab_radius(float cab_radius);
    /** Also faces the airfield (runway weighted 0.65 + terminal centroid 0.35) and sets pitch -10.5. */
    void sync_to_airport(const AirportDef& ap, size_t tower_idx);

    // ---- per frame ----
    /** fwd/right in -1..1, yaw/pitch deltas in degrees. Walks (4.2 m/s, sliding collision, balcony), spins the chair when seated,
     *  or flies the drone while it is active. */
    void move_player(float fwd, float right, float yaw_delta, float pitch_delta, float cab_radius, float dt);
    /** Crosshair focus: dist <= radius + 1.8, look dot > 0.72, lowest (dist - dot*1.4) wins. Sets `focused`. */
    void update_focus(bool has_shuttle);
    /** Timers: coffee, light gun, alarm, elevator door, paper plane flight, colleague idle, computer zoom smoothing, focus. */
    void tick(float dt, bool has_shuttle);
    const CabInteractable* focused_interactable() const { return (focused >= 0 && focused < static_cast<int>(interactables.size())) ? &interactables[focused] : nullptr; }
    const CabInteractable* find(InteractableId id) const;

    /** Applies the cab-local effect of pressing E on `id`. */
    CabInteractResult interact(InteractableId id, const CabInteractCtx& ctx);

    /** Launch (or recall when active) the camera drone from the player's eye. Returns the new active state. */
    bool toggle_drone(const TowerDef& tower);

    /** Final cab / drone camera pose in world metres (CCTV, world camera and cutscenes are layered on top by the caller). */
    CabCamera camera_pose(const TowerDef& tower) const;
    /** Vertical field of view for the current mode (binoculars 18, computer eases to 42, drone 74). */
    float current_fov() const;

    /** Player eye in world metres (for the interaction ray / listener). */
    Vec3 eye_world(const TowerDef& tower) const;
    /** Unit view direction (includes chair spin while seated). */
    Vec3 view_dir() const;
};

/** Aircraft react to a drone: point 4 m above the aircraft within length/2 + 22 m of the drone (F-PLAYER-03). */
bool drone_in_the_way(const DroneState& drone, Vec3 aircraft_pos, float aircraft_length_m);

} // namespace dfl
