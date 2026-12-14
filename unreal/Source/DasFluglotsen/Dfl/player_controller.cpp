#include "Dfl/player_controller.h"
#include <algorithm>
#include <cmath>

namespace dfl {

namespace {
constexpr float kDeg = 0.017453292519943295f;
constexpr float kTau = 6.283185307179586f;
constexpr float kPi = 3.141592653589793f;
inline float clampf(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }
inline float len2f(float x, float z) { return std::sqrt(x * x + z * z); }
inline float wrap360(float a) { a = std::fmod(a, 360.0f); if (a < 0) a += 360.0f; return a; }
} // namespace

const char* item_name(ItemKind k) { return k == ItemKind::Flashlight ? "flashlight" : "handheld radio"; }

PlayerController::PlayerController() {}

float PlayerController::speed() const { return len2f(vel.x, vel.z); }

std::vector<PlayerAudioEvent> PlayerController::drain_events() { std::vector<PlayerAudioEvent> out; out.swap(events_); return out; }
void PlayerController::push_event(const PlayerAudioEvent& e) { if (events_.size() < 24) events_.push_back(e); }

void PlayerController::place(Vec3 p, float yaw, float pitch) {
    pos = p; yaw_deg = wrap360(yaw); pitch_deg = pitch;
    vel = Vec2{0, 0}; push = Vec2{0, 0};
    pending_yaw_ = pending_pitch_ = 0;
    cam_y_ = p.y;
    seated = false; sit_k = 0;
}

void PlayerController::apply_look(float dyaw, float dpitch, float dt) {
    // Weighty low-passed mouse look: input is accumulated and released over ~55 ms.
    pending_yaw_ += dyaw;
    pending_pitch_ += dpitch;
    const float k = 1.0f - std::exp(-dt / kLookSmoothS);
    const float ry = pending_yaw_ * k, rp = pending_pitch_ * k;
    pending_yaw_ -= ry;
    pending_pitch_ -= rp;
    yaw_deg = wrap360(yaw_deg + ry);
    pitch_deg = clampf(pitch_deg + rp, -kPitchClampDeg, kPitchClampDeg);
}

void PlayerController::tick_timers(float dt) {
    fade = std::max(fade - dt * 1.7f, 0.0f);
    arrive_lock_s = std::max(arrive_lock_s - dt, 0.0f);
    stun_s = std::max(stun_s - dt, 0.0f);
    if (flash_on) {
        battery = std::max(battery - dt / kFlashRuntimeS, 0.0f);
        if (battery <= 0.0f) flash_on = false;
    }
}

Vec2 PlayerController::resolve_foot(Vec2 p, float y, const WalkWorld& w, const std::vector<PShape>* shapes) const {
    for (int i = 0; i < 2; ++i) {
        p = w.resolve(p, kBodyRadius, y, kBodyHeight);
        if (y < 1.0f) {
            if (shapes && !shapes->empty()) p = WalkWorld::push_out_of_shapes(*shapes, p, kBodyRadius);
            float d; Vec2 n;
            if (w.building_hit(p, kBodyRadius, &d, &n)) p = Vec2{p.x + n.x * (kBodyRadius - d), p.z + n.z * (kBodyRadius - d)};
        }
    }
    return p;
}

bool PlayerController::standable(Vec2 p, float y, const WalkWorld& w, float* floor_out) const {
    if (!w.in_bounds(p)) return false;
    float f;
    if (w.floor_ref(p, y, &f)) {
        if (f - y > kStepUp) return false;
        *floor_out = f;
        return true;
    }
    if (y > 1.0f || (y < 1.0f && w.in_terminal(p))) return false;
    *floor_out = 0.0f;
    return true;
}

Surface PlayerController::foot_surface(const WalkWorld& w) const {
    const Vec2 p{pos.x, pos.z};
    const uint32_t id = w.room_id(p, pos.y);
    if (id != kWalkOutside) {
        if (pos.y > 0.45f && pos.y < 3.3f) return Surface::Metal;   // stairs
        return w.surface_in_room(id);
    }
    if (pos.y > 1.0f) return Surface::Metal;                         // boarding-bridge pocket
    return w.is_paved(p) ? Surface::Asphalt : Surface::Grass;
}

void PlayerController::step_look_only(const PlayerInput& input, float dt) {
    dt = clampf(dt, 0.0f, 0.1f);
    if (dt <= 0.0f) return;
    clock += dt;
    tick_timers(dt);
    apply_look(input.yaw_delta, input.pitch_delta, dt);
    vel = Vec2{0, 0};
    update_camera(dt);
}

void PlayerController::step(const PlayerInput& input, float dt, const WalkWorld& world, const std::vector<PShape>* dynamic_obstacles) {
    dt = clampf(dt, 0.0f, 0.1f);
    last_move_m = 0;
    if (dt <= 0.0f) return;
    clock += dt;
    tick_timers(dt);
    apply_look(input.yaw_delta, input.pitch_delta, dt);

    PlayerInput inp = input;
    if (stun_s > 0.0f || arrive_lock_s > 0.0f || seated) { inp.fwd = 0; inp.right = 0; inp.sprint = false; inp.crouch = false; }

    // crouch blend (the camera drops to ~1.1 m)
    const float crouch_target = inp.crouch ? 1.0f : 0.0f;
    crouch_k += clampf(crouch_target - crouch_k, -dt * 6.0f, dt * 6.0f);
    const float eye_target = seated ? kEyeSit : kEyeStand + (kEyeCrouch - kEyeStand) * crouch_k;
    eye_h += (eye_target - eye_h) * std::min(dt * 9.0f, 1.0f);
    sit_k += clampf((seated ? 1.0f : 0.0f) - sit_k, -dt * 3.0f, dt * 3.0f);

    // stamina: a short, limited sprint that drains quickly and recovers slowly
    const bool moving_fwd = inp.fwd > 0.2f;
    const bool want_sprint = inp.sprint && moving_fwd && !exhausted && crouch_k < 0.3f;
    sprinting = want_sprint && stamina > 0.0f;
    if (sprinting) {
        stamina = std::max(stamina - dt * kSprintDrainPerS, 0.0f);
        stamina_delay_ = kSprintDelayS;
        if (stamina <= 0.0f) { exhausted = true; sprinting = false; }
    } else {
        stamina_delay_ = std::max(stamina_delay_ - dt, 0.0f);
        if (stamina_delay_ <= 0.0f) {
            const float rate = exhausted ? kStaminaRegenExhaustedPerS : kStaminaRegenPerS;
            stamina = std::min(stamina + dt * rate, 1.0f);
        }
        if (exhausted && stamina > kExhaustRecover) exhausted = false;
    }
    // laboured breathing when running on empty
    breath_cd_ -= dt;
    if ((exhausted || (sprinting && stamina < 0.45f)) && breath_cd_ <= 0.0f) {
        breath_cd_ = exhausted ? 1.5f : 1.0f;
        PlayerAudioEvent e; e.kind = PlayerAudioEvent::Kind::Breath; e.strength = clampf(1.0f - stamina, 0.2f, 1.0f);
        push_event(e);
    }

    // wish velocity
    const float base = kWalkSpeed + (kCrouchSpeed - kWalkSpeed) * crouch_k;
    const float max_v = sprinting ? kSprintSpeed : base;
    const float yr = yaw_deg * kDeg;
    const float fx = std::sin(yr), fz = -std::cos(yr), rx = std::cos(yr), rz = std::sin(yr);
    float wx = fx * inp.fwd + rx * inp.right, wz = fz * inp.fwd + rz * inp.right;
    const float wl = len2f(wx, wz);
    if (wl > 1.0f) { wx /= wl; wz /= wl; }
    const float back = inp.fwd < -0.1f ? kBackwardFactor : 1.0f;
    const Vec2 target{wx * max_v * back, wz * max_v * back};
    const float dvx = target.x - vel.x, dvz = target.z - vel.z;
    const float dl = len2f(dvx, dvz), tl = len2f(target.x, target.z), vl = len2f(vel.x, vel.z);
    const float rate = (tl > vl ? kAccel : kDecel) * dt;
    if (dl <= rate) vel = target;
    else vel = Vec2{vel.x + dvx / dl * rate, vel.z + dvz / dl * rate};

    // sub-stepped move: never more than ~12 cm per step so nothing is tunnelled at any frame rate
    const Vec2 total{(vel.x + push.x) * dt, (vel.z + push.z) * dt};
    const float dist = len2f(total.x, total.z);
    int n = static_cast<int>(std::ceil(dist / 0.12f));
    n = std::max(1, std::min(n, 24));
    const Vec2 sub{total.x / n, total.z / n};
    const Vec2 start{pos.x, pos.z};
    Vec2 p = start;
    float y = pos.y;
    for (int i = 0; i < n; ++i) {
        const Vec2 try_p{p.x + sub.x, p.z + sub.z};
        const Vec2 cands[3] = {try_p, Vec2{try_p.x, p.z}, Vec2{p.x, try_p.z}};
        bool accepted = false;
        for (const Vec2& cand : cands) {
            const Vec2 q = resolve_foot(cand, y, world, dynamic_obstacles);
            float f;
            if (standable(q, y, world, &f)) { p = q; y = f; accepted = true; break; }
        }
        if (!accepted) vel = Vec2{vel.x * 0.5f, vel.z * 0.5f};   // stuck against a ledge / barrier: shed velocity
    }
    // never end a frame inside something
    {
        const Vec2 fixed = resolve_foot(p, y, world, dynamic_obstacles);
        float f;
        if (standable(fixed, y, world, &f)) p = fixed;
    }
    const float moved = len2f(p.x - start.x, p.z - start.z);
    last_move_m = moved;
    pos = Vec3{p.x, y, p.z};
    const float decay = std::exp(-dt * 2.2f);
    push = Vec2{push.x * decay, push.z * decay};
    {
        // the actual velocity can be lower than requested when sliding along a wall
        const float actual = moved / dt;
        const float want = std::min(std::max(vl, 1e-3f), max_v);
        if (actual < want * 0.35f && tl > 0.1f) vel = Vec2{vel.x * 0.8f, vel.z * 0.8f};
    }

    // footsteps: a step every ~0.78 m walking, 1.0 m sprinting, 0.6 m crouched
    const float stride = sprinting ? 1.0f : (crouch_k > 0.5f ? 0.6f : 0.78f);
    const float before = std::floor(step_phase);
    step_phase += moved / stride;
    if (moved > 1e-4f && std::floor(step_phase) > before) {
        surface = foot_surface(world);
        PlayerAudioEvent e;
        e.kind = PlayerAudioEvent::Kind::Footstep;
        e.surface = surface;
        e.vol = crouch_k > 0.5f ? 0.35f : (sprinting ? 1.0f : 0.62f);
        e.sprint = sprinting;
        push_event(e);
    }
    // smooth vertical eye follow (stairs / kerbs)
    if (cam_y_ == 0.0f && pos.y != 0.0f) cam_y_ = pos.y;
    cam_y_ += (pos.y - cam_y_) * std::min(dt * 11.0f, 1.0f);

    if (seated) { pos.x = seat.pos.x; pos.z = seat.pos.z; }
    room = world.room_id(Vec2{pos.x, pos.z}, pos.y);
    indoors = room != kWalkOutside;
    update_camera(dt);
}

void PlayerController::update_camera(float dt) {
    // Foot camera with heavy-head bob, sway, idle breathing and a small sprint FOV kick (foot_camera in player.rs).
    const float spd = len2f(vel.x, vel.z);
    const float speedf = clampf(spd / kSprintSpeed, 0.0f, 1.0f);
    const float ph = step_phase;
    const float amp = (0.010f + 0.030f * speedf) * (sprinting ? 1.5f : 1.0f);
    const float bob = -amp * (1.0f + std::cos(kTau * ph)) * 0.5f;
    const float sway_roll = 0.55f * std::sin(kPi * ph) * speedf;
    const float sway_x = 0.010f * std::sin(kPi * ph) * speedf;
    const float t = clock;
    const float tired = exhausted ? 2.5f : 1.0f;
    const float breathe = 0.0032f * tired * std::sin(t * 1.7f);
    const float pitch_b = 0.11f * tired * std::sin(t * 1.25f) + 0.25f * speedf * std::cos(kTau * ph);
    float eye_y = cam_y_ + eye_h + bob + breathe;
    float roll = sway_roll;
    if (stun_s > 0.0f) {
        const float k = clampf(stun_s / 1.5f, 0.0f, 1.0f);
        eye_y -= 0.55f * k;
        roll += 16.0f * k * std::sin(t * 6.0f) * 0.4f + 10.0f * k;
    }
    const float yr = yaw_deg * kDeg;
    const float rx = std::cos(yr), rz = std::sin(yr);
    const Vec3 p{pos.x + rx * sway_x, eye_y, pos.z + rz * sway_x};
    const float pitch = clampf(pitch_deg + pitch_b, -85.0f, 85.0f) * kDeg;
    cam.pos = p;
    cam.look = Vec3{p.x + std::sin(yr) * std::cos(pitch) * 50.0f, p.y + std::sin(pitch) * 50.0f, p.z - std::cos(yr) * std::cos(pitch) * 50.0f};
    const float kick = (sprinting && spd > 1.9f) ? 5.0f : 0.0f;
    fov_kick += (kick - fov_kick) * std::min(dt * 4.0f, 1.0f);
    cam.fov = kBaseFovDeg + fov_kick;
    cam.roll = roll;
}

// ---------------------------------------------------------------------------------------------------------------------
//  items / flashlight
// ---------------------------------------------------------------------------------------------------------------------
void PlayerController::reset_items(const TowerDef& tower) {
    items.clear();
    flash_on = false;
    battery = 1.0f;
    const float s = tower.cab_radius_m / 9.0f;
    const float gx = tower.pos.x, gz = tower.pos.z + 3.0f * s;
    items.push_back(WorldItem{ItemKind::Flashlight, Vec3{gx - 0.45f, tower.cab_height_m + 0.08f, gz}, 20.0f, false});
    items.push_back(WorldItem{ItemKind::Radio, Vec3{gx + 0.45f, tower.cab_height_m + 0.08f, gz}, -15.0f, false});
}

bool PlayerController::has(ItemKind k) const {
    for (const WorldItem& it : items) if (it.kind == k && it.held) return true;
    return false;
}

int PlayerController::focused_item() const {
    const float dx = cam.look.x - cam.pos.x, dy = cam.look.y - cam.pos.y, dz = cam.look.z - cam.pos.z;
    const float l = std::max(std::sqrt(dx * dx + dy * dy + dz * dz), 1e-4f);
    const Vec3 dir{dx / l, dy / l, dz / l};
    int best = -1; float best_score = 3.0e38f;
    for (size_t i = 0; i < items.size(); ++i) {
        const WorldItem& it = items[i];
        if (it.held) continue;
        const float d = len2f(pos.x - it.pos.x, pos.z - it.pos.z);
        if (d >= 2.4f || std::fabs(it.pos.y - pos.y) >= 1.5f) continue;
        const float tx = it.pos.x - cam.pos.x, ty = it.pos.y - cam.pos.y, tz = it.pos.z - cam.pos.z;
        const float tl = std::max(std::sqrt(tx * tx + ty * ty + tz * tz), 1e-3f);
        const float dot = (tx * dir.x + ty * dir.y + tz * dir.z) / tl;
        if (dot > 0.9f && d * 0.5f < best_score) { best_score = d * 0.5f; best = static_cast<int>(i); }
    }
    return best;
}

void PlayerController::pick_up(size_t index) {
    if (index >= items.size()) return;
    items[index].held = true;
    PlayerAudioEvent e; e.kind = PlayerAudioEvent::Kind::Pickup; push_event(e);
}

bool PlayerController::drop_held(Vec3 origin, float yaw, float ahead_m, ItemKind* kind_out) {
    for (WorldItem& it : items) {
        if (!it.held) continue;
        const float yr = yaw * kDeg;
        it.held = false;
        it.pos = Vec3{origin.x + std::sin(yr) * ahead_m, origin.y + 0.08f, origin.z - std::cos(yr) * ahead_m};
        it.yaw_deg = yaw;
        if (it.kind == ItemKind::Flashlight) flash_on = false;
        if (kind_out) *kind_out = it.kind;
        PlayerAudioEvent e; e.kind = PlayerAudioEvent::Kind::Pickup; push_event(e);
        return true;
    }
    return false;
}

FlashToggle PlayerController::toggle_flashlight() {
    if (!has(ItemKind::Flashlight)) return FlashToggle::NoItem;
    if (battery <= 0.0f) return FlashToggle::Dead;
    flash_on = !flash_on;
    PlayerAudioEvent e; e.kind = PlayerAudioEvent::Kind::Click; push_event(e);
    return FlashToggle::Toggled;
}

bool PlayerController::flash_beam(bool in_cab, Vec3* src, Vec3* dir, float* intensity) const {
    if (!flash_on || battery <= 0.0f || !has(ItemKind::Flashlight) || in_cab) return false;
    const float dx = cam.look.x - cam.pos.x, dy = cam.look.y - cam.pos.y, dz = cam.look.z - cam.pos.z;
    const float l = std::max(std::sqrt(dx * dx + dy * dy + dz * dz), 1e-4f);
    const Vec3 d{dx / l, dy / l, dz / l};
    float k;
    if (battery < 0.2f) {
        // low battery: slightly flickering lantern look
        const float t = clock;
        const float fl = std::sin(t * 23.0f) * std::cos(t * 7.3f);
        k = 0.62f + 0.3f * (battery / 0.2f) + 0.18f * fl;
        const float fr = t * 1.7f - std::floor(t * 1.7f);
        if (fr > 0.93f) k *= 0.25f;
    } else {
        k = 1.0f - 0.03f * (std::sin(clock * 31.0f) * 0.5f + 0.5f);
    }
    // source: slightly right and below the eye
    float rx = -d.z, rz = d.x;
    const float rl = std::max(len2f(rx, rz), 1e-4f);
    if (src) *src = Vec3{cam.pos.x + rx / rl * 0.18f, cam.pos.y - 0.14f, cam.pos.z + rz / rl * 0.18f};
    if (dir) *dir = d;
    if (intensity) *intensity = clampf(k, 0.0f, 1.2f);
    return true;
}

} // namespace dfl
