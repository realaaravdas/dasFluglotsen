// On-foot first-person controller: port of src/sim/player.rs (step_on_foot, foot_camera, flashlight, carried items).
// FEATURES.md F-PLAYER-05 (movement, stamina, camera), F-PLAYER-06 (flashlight + items). Plain C++17, no Unreal includes.
// Frame: metres, x east, y up, z south; yaw = compass degrees (0 = N = -z, 90 = E); pitch up positive.
//
// Usage per frame:   ctrl.step(input, dt, world, &dynamic_obstacles);   // moves, stamina, footsteps, camera
//                    ctrl.cam                                           // pose to render from
//                    for (auto& e : ctrl.drain_events()) ...            // footsteps / breath / click for the audio layer
#pragma once
#include "Dfl/player_collision.h"
#include <string>
#include <vector>

namespace dfl {

// ---- tuning (src/sim/player.rs:20-36) ----
constexpr float kEyeStand = 1.7f, kEyeCrouch = 1.1f, kEyeSit = 1.15f;
constexpr float kWalkSpeed = 1.6f, kSprintSpeed = 2.6f, kCrouchSpeed = 0.8f;
constexpr float kBodyRadius = 0.30f, kBodyHeight = 1.75f, kStepUp = 0.55f;
constexpr float kAccel = 5.5f, kDecel = 7.5f;
constexpr float kBackwardFactor = 0.75f;
constexpr float kSprintDrainPerS = 0.22f, kSprintDelayS = 1.2f, kStaminaRegenPerS = 0.14f, kStaminaRegenExhaustedPerS = 0.08f, kExhaustRecover = 0.3f;
constexpr float kLookSmoothS = 0.055f, kPitchClampDeg = 80.0f;
constexpr float kFlashRuntimeS = 720.0f;
constexpr float kBaseFovDeg = 62.0f;   // vertical FOV, degrees

/** Raw per-frame input. fwd/right in -1..1; yaw/pitch deltas in degrees (pitch positive = look up). */
struct PlayerInput {
    float fwd = 0, right = 0;
    bool sprint = false, crouch = false;
    float yaw_delta = 0, pitch_delta = 0;
};

/** Camera pose handed to the renderer. look = a point 50 m ahead (Rust WorldCam), fov = vertical degrees, roll degrees. */
struct PlayerCam { Vec3 pos; Vec3 look{0, 0, -1}; float fov = kBaseFovDeg; float roll = 0; };

/** Events for the audio layer (F-AUDIO-05). */
struct PlayerAudioEvent {
    enum class Kind { Footstep, Breath, Click, Pickup, ElevatorDing, Bump, Blast };
    Kind kind = Kind::Footstep;
    Surface surface = Surface::Asphalt;
    float vol = 0;       // footstep volume 0.35 / 0.62 / 1.0
    bool sprint = false;
    float strength = 0;  // breath / bump / blast strength
};

struct Seat { Vec2 pos; float yaw_deg = 0; };

enum class ItemKind { Flashlight, Radio };
struct WorldItem { ItemKind kind = ItemKind::Flashlight; Vec3 pos; float yaw_deg = 0; bool held = false; };
const char* item_name(ItemKind k);   // "flashlight" / "handheld radio"

enum class FlashToggle { Toggled, NoItem, Dead };

class PlayerController {
public:
    PlayerController();

    // ---- state (mirrors PlayerWorld) ----
    Vec3 pos;                       // feet position (y = floor height)
    float yaw_deg = 0, pitch_deg = 0;
    Vec2 vel, push;                 // m/s; push = external shove (jet blast), decays 2.2/s
    float stamina = 1.0f;
    bool exhausted = false, sprinting = false;
    float crouch_k = 0, eye_h = kEyeStand;
    float step_phase = 0, clock = 0, fov_kick = 0;
    float stun_s = 0, arrive_lock_s = 0, fade = 0;
    bool seated = false; Seat seat; float sit_k = 0;
    uint32_t room = kWalkOutside; Surface surface = Surface::Asphalt; bool indoors = false;
    PlayerCam cam;
    bool flash_on = false; float battery = 1.0f;
    std::vector<WorldItem> items;
    float last_move_m = 0;          // distance covered by the last step() (for tests / HUD)

    /** Teleport onto a spot (elevator arrival etc.): clears velocity and look smoothing, snaps the eye follow. */
    void place(Vec3 p, float yaw, float pitch = 0.0f);
    /** Advance one frame: look, crouch blend, stamina, wish velocity, sub-stepped collision, footsteps, timers, camera. */
    void step(const PlayerInput& input, float dt, const WalkWorld& world, const std::vector<PShape>* dynamic_obstacles);
    /** Only the look + camera update (used while a menu freezes the body, e.g. the elevator menu). */
    void step_look_only(const PlayerInput& input, float dt);

    float speed() const;            // current horizontal speed m/s
    std::vector<PlayerAudioEvent> drain_events();
    void push_event(const PlayerAudioEvent& e);

    // ---- items / flashlight (F-PLAYER-06) ----
    /** Spawns the flashlight + radio on the cab gear station of this tower (reset_player_for_airport). */
    void reset_items(const TowerDef& tower);
    bool has(ItemKind k) const;
    /** Index of the item the crosshair is on (<= 2.4 m, |dy| < 1.5, look dot > 0.9), -1 if none. */
    int focused_item() const;
    void pick_up(size_t index);
    /** Drops the first held item `ahead_m` in front of `origin` (feet position; 0.7 m on foot, 0.6 m in the cab) facing yaw;
     *  the flashlight switches off. Returns false when nothing is held. */
    bool drop_held(Vec3 origin, float yaw_deg, float ahead_m, ItemKind* kind_out);
    FlashToggle toggle_flashlight();
    /** Flashlight beam (outside the cab only): source, unit direction, intensity 0..1.2 incl. flicker. */
    bool flash_beam(bool in_cab, Vec3* src, Vec3* dir, float* intensity) const;

private:
    float pending_yaw_ = 0, pending_pitch_ = 0;
    float stamina_delay_ = 0, breath_cd_ = 0, cam_y_ = 0;
    std::vector<PlayerAudioEvent> events_;

    void apply_look(float dyaw, float dpitch, float dt);
    void tick_timers(float dt);
    void update_camera(float dt);
    Vec2 resolve_foot(Vec2 p, float y, const WalkWorld& w, const std::vector<PShape>* shapes) const;
    bool standable(Vec2 p, float y, const WalkWorld& w, float* floor_out) const;
    Surface foot_surface(const WalkWorld& w) const;
};

} // namespace dfl
