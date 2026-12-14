#include "Dfl/player_cab.h"
#include <algorithm>
#include <cmath>
#include <cstdio>

namespace dfl {

namespace {
constexpr float kDeg = 0.017453292519943295f;
constexpr float kRad2Deg = 57.29577951308232f;
constexpr float kPi = 3.141592653589793f;
inline float clampf(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }
inline float wrap360(float a) { a = std::fmod(a, 360.0f); if (a < 0) a += 360.0f; return a; }
inline float hypotf2(float a, float b) { return std::sqrt(a * a + b * b); }

bool in_door_corridor(float x, float z) {
    const float d = kBalconyDoorDeg * kDeg;
    const float dx = std::sin(d), dz = -std::cos(d);
    return x * dx + z * dz > 0.0f && std::fabs(x * dz - z * dx) < 0.62f;
}
} // namespace

// ---------------------------------------------------------------------------------------------------------------------
//  geometry
// ---------------------------------------------------------------------------------------------------------------------
float cab_edge_radius(float r) { return std::max(r * 0.84f, 4.4f); }

std::vector<CabBox> cab_obstacles(float r) {
    const float s = r / 9.0f;
    std::vector<CabBox> v = {
        CabBox{0.0f, 5.0f * s, 2.05f * s, 1.1f * s},                       // elevator core on the back wall
        CabBox{-3.3f * s, -0.9f * s + 0.3f, 1.4f, 0.75f},                  // supervisor desk
        CabBox{3.3f * s, -0.9f * s + 0.3f, 1.1f, 0.6f},                    // strip island
        CabBox{-r * 0.38f - 0.5f, r * 0.34f, 1.7f, 0.75f},                 // coffee island
        CabBox{2.05f, r * 0.46f - 1.35f, 0.6f, 0.5f},                      // briefing podium
        CabBox{r * 0.42f, r * 0.32f, 0.35f, 0.35f},                        // utility pillar
        CabBox{-r * 0.84f, r * 0.19f, 0.5f, 1.15f},                        // security (CCTV) desk
    };
    const float angles[4] = {118.0f, 142.0f, 218.0f, 242.0f};              // equipment racks
    for (float a_deg : angles) {
        const float a = a_deg * kDeg;
        v.push_back(CabBox{std::sin(a) * r * 0.86f, -std::cos(a) * r * 0.86f, 0.6f, 0.6f});
    }
    return v;
}

bool balcony_walkable(float cab_radius, float x, float z) {
    const float edge_r = cab_edge_radius(cab_radius);
    const float max_r = std::max(cab_radius - 1.4f, 3.5f);
    const float r = hypotf2(x, z);
    if (r <= max_r) return true;
    const float d = kBalconyDoorDeg * kDeg;
    const float dx = std::sin(d), dz = -std::cos(d);
    const float along = x * dx + z * dz;
    const float across = std::fabs(x * dz - z * dx);
    if (r <= edge_r + 0.15f) return along > 0.0f && across < 0.55f;   // door corridor
    return r <= edge_r + kBalconyOutM - 0.35f;
}

bool cab_blocked(float r, float x, float z, const std::vector<Vec2>& people) {
    for (const CabBox& o : cab_obstacles(r)) {
        if (std::fabs(x - o.cx) < o.hx + kCabPlayerRadius && std::fabs(z - o.cz) < o.hz + kCabPlayerRadius) return true;
    }
    // controller consoles hug the glass on the front arc
    const float edge_r = cab_edge_radius(r);
    if (z < 1.0f && hypotf2(x, z) > edge_r - 1.25f && !in_door_corridor(x, z)) return true;
    for (const Vec2& p : people) if (hypotf2(x - p.x, z - p.z) < kColleagueRadius + kCabPlayerRadius) return true;
    return false;
}

// ---------------------------------------------------------------------------------------------------------------------
//  interactables
// ---------------------------------------------------------------------------------------------------------------------
const char* interactable_prompt(InteractableId id) {
    switch (id) {
    case InteractableId::Elevator: return "[E] Call the Tower Elevator (terminal / apron)";
    case InteractableId::CoffeeMachine: return "[E] Brew Fresh Espresso (+Alertness)";
    case InteractableId::OfficeChair: return "[E] Sit / Stand & Spin Office Chair";
    case InteractableId::AtcComputer: return "[E] Use Yosemite ATC Computer";
    case InteractableId::Binoculars: return "[E] Toggle ATC Binoculars (3.5x Zoom)";
    case InteractableId::LightGun: return "[E] Flash ATC Light Gun (Green/Red/White)";
    case InteractableId::WindowBlinds: return "[E] Adjust Cab Anti-Glare Blinds";
    case InteractableId::EmergencyAlarm: return "[E] Sound ARFF Alarm / Backup Generator";
    case InteractableId::DeskPlant: return "[E] Water Lucky Tower Fern";
    case InteractableId::PaperAirplane: return "[E] Throw Paper Airplane Across Cab!";
    case InteractableId::WallClock: return "[E] Check Zulu Shift Clock";
    case InteractableId::DonutBox: return "[E] Grab a Glazed Donut (+Morale)";
    case InteractableId::StickyNotes: return "[E] Read Runway Sticky Notes";
    case InteractableId::ShuttleCall: return "[E] Board Airside Shuttle to Other Tower";
    case InteractableId::SecurityPc: return "[E] Security cameras (CCTV)";
    }
    return "";
}

const char* interactable_key(InteractableId id) {
    switch (id) {
    case InteractableId::Elevator: return "elevator";
    case InteractableId::CoffeeMachine: return "coffee";
    case InteractableId::OfficeChair: return "chair";
    case InteractableId::AtcComputer: return "computer";
    case InteractableId::Binoculars: return "binoculars";
    case InteractableId::LightGun: return "light_gun";
    case InteractableId::WindowBlinds: return "blinds";
    case InteractableId::EmergencyAlarm: return "alarm";
    case InteractableId::DeskPlant: return "plant";
    case InteractableId::PaperAirplane: return "paper_plane";
    case InteractableId::WallClock: return "clock";
    case InteractableId::DonutBox: return "donuts";
    case InteractableId::StickyNotes: return "notes";
    case InteractableId::ShuttleCall: return "shuttle";
    case InteractableId::SecurityPc: return "security";
    }
    return "";
}

bool interactable_from_key(const std::string& key, InteractableId* out) {
    for (int i = 0; i < kInteractableCount; ++i) {
        const InteractableId id = static_cast<InteractableId>(i);
        if (key == interactable_key(id)) { if (out) *out = id; return true; }
    }
    return false;
}

LightGunColor next_color(LightGunColor c) {
    switch (c) {
    case LightGunColor::Green: return LightGunColor::Red;
    case LightGunColor::Red: return LightGunColor::White;
    case LightGunColor::White: return LightGunColor::Green;
    }
    return LightGunColor::Green;
}

const char* light_gun_label(LightGunColor c) {
    switch (c) {
    case LightGunColor::Green: return "STEADY GREEN (Cleared Land/Takeoff)";
    case LightGunColor::Red: return "STEADY RED (Hold/Give Way)";
    case LightGunColor::White: return "FLASHING WHITE (Return to Ramp)";
    }
    return "";
}

// ---------------------------------------------------------------------------------------------------------------------
//  CabState
// ---------------------------------------------------------------------------------------------------------------------
CabState::CabState() {
    // default table (tower.rs TowerSim::default) - sync_to_cab_radius() rewrites the positions for the real cab
    struct Def { InteractableId id; float x, y, z, r; };
    const Def defs[kInteractableCount] = {
        {InteractableId::AtcComputer, 0.0f, 1.05f, -4.4f, 2.3f}, {InteractableId::OfficeChair, 0.0f, 0.7f, -3.1f, 1.8f},
        {InteractableId::CoffeeMachine, -4.2f, 1.1f, 2.2f, 2.0f}, {InteractableId::DonutBox, -3.3f, 1.05f, 2.5f, 1.8f},
        {InteractableId::Elevator, 0.0f, 1.2f, 5.2f, 2.3f}, {InteractableId::Binoculars, 2.6f, 1.3f, -4.2f, 2.0f},
        {InteractableId::LightGun, -2.4f, 1.25f, -4.1f, 2.0f}, {InteractableId::WindowBlinds, 4.2f, 1.5f, -2.5f, 2.1f},
        {InteractableId::EmergencyAlarm, 4.0f, 1.4f, 2.2f, 2.1f}, {InteractableId::DeskPlant, -1.4f, 1.15f, -4.2f, 1.7f},
        {InteractableId::PaperAirplane, 1.3f, 1.05f, -4.1f, 1.7f}, {InteractableId::WallClock, 2.5f, 2.1f, 4.2f, 2.4f},
        {InteractableId::StickyNotes, -0.8f, 1.2f, -4.45f, 1.6f}, {InteractableId::ShuttleCall, -1.6f, 1.25f, 4.9f, 2.2f},
        {InteractableId::SecurityPc, -7.5f, 1.1f, 1.7f, 2.2f},
    };
    for (const Def& d : defs) interactables.push_back(CabInteractable{d.id, Vec3{d.x, d.y, d.z}, d.r});

    auto col = [](const char* name, const char* role, Vec3 p, float yaw, float phase, Rgb shirt, float callout) {
        Colleague c; c.name = name; c.role = role; c.local_pos = p; c.base_pos = p; c.yaw_deg = yaw; c.anim_phase = phase; c.shirt = shirt; c.callout_timer_s = callout; return c;
    };
    colleagues.push_back(col("Elena", "Ground Controller", Vec3{-3.4f, 0, -2.6f}, -25.0f, 0.4f, Rgb{0.18f, 0.36f, 0.62f}, 16.0f));
    colleagues.push_back(col("Marcus", "Local Controller", Vec3{3.2f, 0, -2.5f}, 22.0f, 2.1f, Rgb{0.22f, 0.48f, 0.38f}, 24.0f));
    colleagues.push_back(col("Chief Weber", "Watch Supervisor", Vec3{2.2f, 0, 1.4f}, -135.0f, 4.0f, Rgb{0.76f, 0.78f, 0.82f}, 34.0f));
}

const CabInteractable* CabState::find(InteractableId id) const {
    for (const CabInteractable& i : interactables) if (i.id == id) return &i;
    return nullptr;
}

void CabState::sync_to_cab_radius(float cab_radius) {
    const float edge_r = cab_edge_radius(cab_radius);
    player_local_pos = Vec3{0.0f, kCabEyeStand, -(edge_r - 2.35f)};
    pitch_deg = -11.5f;
    for (CabInteractable& item : interactables) {
        switch (item.id) {
        case InteractableId::AtcComputer: item.local_pos = Vec3{0.0f, 1.02f, -edge_r}; break;
        case InteractableId::OfficeChair: item.local_pos = Vec3{0.0f, 0.7f, -(edge_r - 1.15f)}; break;
        case InteractableId::Binoculars: item.local_pos = Vec3{edge_r * 0.48f, 1.15f, -edge_r * 0.87f}; break;
        case InteractableId::LightGun: item.local_pos = Vec3{-edge_r * 0.48f, 1.15f, -edge_r * 0.87f}; break;
        case InteractableId::DeskPlant: item.local_pos = Vec3{-1.25f, 1.05f, -edge_r + 0.15f}; break;
        case InteractableId::PaperAirplane: item.local_pos = Vec3{1.25f, 1.02f, -edge_r + 0.15f}; break;
        case InteractableId::StickyNotes: item.local_pos = Vec3{-0.65f, 1.08f, -edge_r - 0.05f}; break;
        case InteractableId::Elevator: item.local_pos = Vec3{0.0f, 1.2f, cab_radius * 0.46f}; break;
        case InteractableId::CoffeeMachine: item.local_pos = Vec3{-cab_radius * 0.42f, 1.1f, cab_radius * 0.34f}; break;
        case InteractableId::DonutBox: item.local_pos = Vec3{-cab_radius * 0.30f, 1.05f, cab_radius * 0.36f}; break;
        case InteractableId::EmergencyAlarm: item.local_pos = Vec3{cab_radius * 0.42f, 1.4f, cab_radius * 0.32f}; break;
        case InteractableId::WindowBlinds: item.local_pos = Vec3{edge_r * 0.82f, 1.5f, -edge_r * 0.45f}; break;
        case InteractableId::WallClock: item.local_pos = Vec3{cab_radius * 0.25f, 2.1f, cab_radius * 0.42f}; break;
        case InteractableId::ShuttleCall: item.local_pos = Vec3{-1.6f, 1.25f, cab_radius * 0.44f}; break;
        case InteractableId::SecurityPc: item.local_pos = Vec3{-cab_radius * 0.835f, 1.1f, cab_radius * 0.19f}; break;
        }
    }

    // Stand each colleague just behind their workstation, clear of every obstacle, facing the glass.
    const float k = cab_radius / std::max(edge_r, 0.1f);
    const float stations[3][2] = {{-0.5f, -0.78f}, {0.5f, -0.78f}, {-0.24f * k, 0.16f * k}};
    for (size_t i = 0; i < 3 && i < colleagues.size(); ++i) {
        const float len = std::max(hypotf2(stations[i][0], stations[i][1]), 0.01f);
        const float dx = stations[i][0] / len, dz = stations[i][1] / len;
        float dist = i < 2 ? edge_r - 1.75f : len * edge_r;
        float px = dx * dist, pz = dz * dist;
        int guard = 0;
        const std::vector<Vec2> nobody;
        while (cab_blocked(cab_radius, px, pz, nobody) && guard < 40) {
            dist -= 0.15f;
            px = dx * dist; pz = dz * dist;
            ++guard;
        }
        Colleague& c = colleagues[i];
        c.base_pos = Vec3{px, 0.0f, pz};
        c.local_pos = c.base_pos;
        if (i < 2) c.yaw_deg = std::atan2(dx, -dz) * kRad2Deg;   // face the console / window (outward from centre)
    }
    paper_plane.local_pos = Vec3{1.25f, 1.08f, -edge_r + 0.15f};
}

void CabState::sync_to_airport(const AirportDef& ap, size_t tower_idx) {
    if (ap.towers.empty()) return;
    const TowerDef& tw = ap.towers[tower_idx % ap.towers.size()];
    sync_to_cab_radius(tw.cab_radius_m);
    float tx = 0, tz = 0, weight = 0;
    if (!ap.runways.empty()) { tx += ap.runways[0].center.x * 0.65f; tz += ap.runways[0].center.z * 0.65f; weight += 0.65f; }
    if (!ap.terminals.empty()) { tx += ap.terminals[0].center.x * 0.35f; tz += ap.terminals[0].center.z * 0.35f; weight += 0.35f; }
    float target_yaw = 0;
    if (weight > 0.1f) {
        const float cx = tx / weight, cz = tz / weight;
        const float dx = cx - tw.pos.x, dz = cz - tw.pos.z;
        if (dx * dx + dz * dz > 1.0f) target_yaw = wrap360(std::atan2(dx, -dz) * kRad2Deg);   // face the airfield exactly
    }
    default_yaw_deg = target_yaw;
    yaw_deg = target_yaw;
    pitch_deg = -10.5f;
}

void CabState::move_player(float fwd, float right, float yaw_delta, float pitch_delta, float cab_radius, float dt) {
    if (cctv_open) return;   // the security monitor owns the screen
    if (drone.active) {
        // the drone steals the controls: mouse looks, WASD flies, Space/Ctrl climb and descend
        drone.yaw_deg = wrap360(drone.yaw_deg + yaw_delta);
        drone.pitch_deg = clampf(drone.pitch_deg + pitch_delta, -85.0f, 85.0f);
        const float sp = (drone.boost ? kDroneBoostSpeed : kDroneSpeed) * dt;
        const float yr = drone.yaw_deg * kDeg, pr = drone.pitch_deg * kDeg;
        const float fx = std::sin(yr), fz = -std::cos(yr);
        drone.pos.x += (fx * std::cos(pr) * fwd + std::cos(yr) * right) * sp;
        drone.pos.z += (fz * std::cos(pr) * fwd + std::sin(yr) * right) * sp;
        drone.pos.y += (std::sin(pr) * fwd + drone.up) * sp;
        drone.pos.y = clampf(drone.pos.y, kDroneMinAlt, kDroneMaxAlt);
        return;
    }
    yaw_deg = wrap360(yaw_deg + yaw_delta);
    pitch_deg = clampf(pitch_deg + pitch_delta, -78.0f, 72.0f);

    if (seated_in_chair) {
        if (std::fabs(fwd) > 0.1f || std::fabs(right) > 0.1f) chair_spin_deg = std::fmod(chair_spin_deg + right * kChairSpinDegPerS * dt, 360.0f);   // A/D spin the chair
        return;
    }
    if (cutscene_active || computer_open || cctv_open) return;

    const float rad = yaw_deg * kDeg;
    const float fx = std::sin(rad), fz = -std::cos(rad), rx = std::cos(rad), rz = std::sin(rad);
    const float speed = kCabWalkSpeed * dt;
    float nx = player_local_pos.x + (fx * fwd + rx * right) * speed;
    float nz = player_local_pos.z + (fz * fwd + rz * right) * speed;

    const float max_r = std::max(cab_radius - 1.4f, 3.5f);
    const float edge_r = cab_edge_radius(cab_radius);
    const float px = player_local_pos.x, pz = player_local_pos.z;
    const bool was_out = hypotf2(px, pz) > max_r - 0.001f;
    if (!balcony_walkable(cab_radius, nx, nz)) {
        if (was_out) {
            // already in the door corridor / on the balcony: slide along the railing instead of snapping back inside
            if (balcony_walkable(cab_radius, nx, pz)) nz = pz;
            else if (balcony_walkable(cab_radius, px, nz)) nx = px;
            else { nx = px; nz = pz; }
        } else {
            const float dist = std::max(hypotf2(nx, nz), 1e-6f);
            nx = nx / dist * max_r;
            nz = nz / dist * max_r;
            if (!balcony_walkable(cab_radius, nx, nz)) { nx = px; nz = pz; }
        }
    }
    const bool outside = hypotf2(nx, nz) > edge_r - 0.3f;
    // solid furniture, the elevator core and the watch team: slide along obstacles instead of walking through
    const float ox = player_local_pos.x, oz = player_local_pos.z;
    std::vector<Vec2> people;
    people.reserve(colleagues.size());
    for (const Colleague& c : colleagues) people.push_back(Vec2{c.local_pos.x, c.local_pos.z});
    if (!outside && cab_blocked(cab_radius, nx, nz, people)) {
        if (!cab_blocked(cab_radius, nx, oz, people)) nz = oz;
        else if (!cab_blocked(cab_radius, ox, nz, people)) nx = ox;
        else { nx = ox; nz = oz; }
    }
    player_local_pos.x = nx;
    player_local_pos.z = nz;
}

void CabState::update_focus(bool has_shuttle) {
    const float rad = yaw_deg * kDeg, prad = pitch_deg * kDeg;
    const float lx = std::sin(rad) * std::cos(prad), ly = std::sin(prad), lz = -std::cos(rad) * std::cos(prad);
    int best = -1; float best_score = 0;
    for (size_t i = 0; i < interactables.size(); ++i) {
        const CabInteractable& item = interactables[i];
        if (item.id == InteractableId::ShuttleCall && !has_shuttle) continue;
        const float dx = item.local_pos.x - player_local_pos.x, dy = item.local_pos.y - player_local_pos.y, dz = item.local_pos.z - player_local_pos.z;
        const float dist = std::sqrt(dx * dx + dy * dy + dz * dz);
        if (dist > item.radius + 1.8f) continue;
        const float dot = (dx * lx + dy * ly + dz * lz) / std::max(dist, 0.01f);
        if (dot > 0.72f) {
            const float score = dist - dot * 1.4f;
            if (best < 0 || score < best_score) { best = static_cast<int>(i); best_score = score; }
        }
    }
    focused = best;
}

void CabState::tick(float dt, bool has_shuttle) {
    if (coffee_brewing_s > 0.0f) coffee_brewing_s = std::max(coffee_brewing_s - dt, 0.0f);
    const float target_zoom = (computer_open && !cutscene_active) ? 1.0f : 0.0f;
    computer_zoom += (target_zoom - computer_zoom) * std::min(dt * 7.5f, 1.0f);
    if (light_gun_flash_s > 0.0f) light_gun_flash_s = std::max(light_gun_flash_s - dt, 0.0f);
    if (alarm_flash_s > 0.0f) alarm_flash_s = std::max(alarm_flash_s - dt, 0.0f);
    if (elevator_riding_s > 0.0f) {
        elevator_riding_s = std::max(elevator_riding_s - dt, 0.0f);
        elevator_door_open = elevator_riding_s < 0.8f ? 1.0f : 0.0f;
    } else {
        elevator_door_open = std::max(elevator_door_open - dt * 0.4f, 0.0f);
    }
    // paper airplane flight inside the cab
    if (paper_plane.active) {
        paper_plane.local_pos.x += paper_plane.vel.x * dt;
        paper_plane.local_pos.y += paper_plane.vel.y * dt;
        paper_plane.local_pos.z += paper_plane.vel.z * dt;
        paper_plane.vel.y -= 0.45f * dt;
        const float r = hypotf2(paper_plane.local_pos.x, paper_plane.local_pos.z);
        if (paper_plane.local_pos.y <= 0.25f || r > 6.5f) {
            paper_plane.active = false;
            paper_plane.local_pos = Vec3{1.3f, 1.08f, -4.1f};
        }
    }
    // colleagues stay planted at the workstation: only a faint weight shift
    for (size_t i = 0; i < colleagues.size(); ++i) {
        Colleague& c = colleagues[i];
        c.anim_phase += dt * (1.2f + static_cast<float>(i) * 0.2f);
        c.local_pos.x = c.base_pos.x + std::sin(c.anim_phase * 0.35f) * 0.02f;
        c.local_pos.z = c.base_pos.z + std::cos(c.anim_phase * 0.28f) * 0.02f;
    }
    update_focus(has_shuttle);
}

static void set_caption(CabInteractResult& r, const char* speaker, const char* badge, const std::string& text, float secs) {
    r.speaker = speaker; r.badge = badge; r.text = text; r.seconds = secs;
}

CabInteractResult CabState::interact(InteractableId id, const CabInteractCtx& ctx) {
    CabInteractResult r;
    r.id = id;
    switch (id) {
    case InteractableId::AtcComputer: {
        if (ctx.away) {
            computer_open = false;
            r.effect = CabEffect::ComputerRefusedAway;
            set_caption(r, "ATC Console", "AWAY", "You are away from the console. Use the handheld radio [R] or get back to the tower.", 3.5f);
            break;
        }
        if (ctx.computer_blocked) break;
        computer_open = !computer_open;
        r.effect = CabEffect::ComputerToggled;
        r.computer_open = computer_open;
        if (computer_open) set_caption(r, "ATC Console", "YOSEMITE", "Opened STARS+ / ASDE-X Workstation.", 2.8f);
        break;
    }
    case InteractableId::OfficeChair: {
        seated_in_chair = !seated_in_chair;
        chair_spin_deg = 0.0f;
        // sit exactly where the chair model is; stand back up at the usual spot
        const float edge_r = cab_edge_radius(ctx.cab_radius);
        player_local_pos.z = seated_in_chair ? -(edge_r - 1.15f) + 0.1f : -(edge_r - 2.35f);
        player_local_pos.x = 0.0f;
        r.effect = seated_in_chair ? CabEffect::SatDown : CabEffect::StoodUp;
        r.seated = seated_in_chair;
        set_caption(r, "Tower Cab", "CHAIR", seated_in_chair ? "Seated in ergonomic controller chair (use A/D to spin!)." : "Stood up from controller chair.", 3.0f);
        break;
    }
    case InteractableId::CoffeeMachine:
        coffee_brewing_s = 3.2f;
        r.effect = CabEffect::Brewed;
        r.alertness_delta = 24.0f + static_cast<float>(ctx.espresso_level) * 12.0f;
        set_caption(r, "Espresso Bar", "COFFEE", "", 3.5f);   // text composed by the sim: "Brewed double espresso! Alertness restored to N%."
        break;
    case InteractableId::Elevator:
        r.effect = CabEffect::OpenElevatorMenu;
        break;
    case InteractableId::Binoculars:
        binoculars_zoom = !binoculars_zoom;
        r.effect = CabEffect::BinocularsToggled;
        r.binoculars = binoculars_zoom;
        set_caption(r, "Optics", "BINOCS", binoculars_zoom ? "Binoculars raised (3.5x visual spotting)." : "Binoculars lowered.", 2.5f);
        break;
    case InteractableId::LightGun:
        light_gun_flash_s = 1.6f;
        r.colour_used = light_gun_color;
        light_gun_color = next_color(light_gun_color);
        r.effect = CabEffect::LightGunFlashed;
        {
            char buf[160];
            std::snprintf(buf, sizeof(buf), "Flashed %s - switched next colour.", light_gun_label(r.colour_used));
            set_caption(r, "Signal Light Gun", "OPTICAL", buf, 4.0f);
        }
        break;
    case InteractableId::WindowBlinds: {
        blinds_tint = blinds_tint > 0.4f ? 0.08f : blinds_tint + 0.18f;
        r.effect = CabEffect::BlindsAdjusted;
        r.blinds_tint = blinds_tint;
        char buf[96];
        std::snprintf(buf, sizeof(buf), "Adjusted solar cab tint to %.0f%%.", blinds_tint * 100.0f);
        set_caption(r, "Cab Glare Blinds", "BLINDS", buf, 2.5f);
        break;
    }
    case InteractableId::EmergencyAlarm:
        alarm_flash_s = 5.0f;
        r.effect = CabEffect::AlarmSounded;
        set_caption(r, "ARFF Station", "ALARM", "Crash alarm sounded - ARFF fire tenders & ambulances rolling on alert!", 5.0f);
        break;
    case InteractableId::DeskPlant: {
        ++plant_watered;
        r.effect = CabEffect::PlantWatered;
        r.plant_level = plant_watered;
        char buf[112];
        std::snprintf(buf, sizeof(buf), "Watered the lucky control tower fern (hydration level %d).", plant_watered);
        set_caption(r, "Lucky Fern", "CAB", buf, 3.0f);
        break;
    }
    case InteractableId::PaperAirplane: {
        const float rad = yaw_deg * kDeg;
        paper_plane.active = true;
        paper_plane.local_pos = Vec3{player_local_pos.x + std::sin(rad) * 0.6f, 1.45f, player_local_pos.z - std::cos(rad) * 0.6f};
        paper_plane.vel = Vec3{std::sin(rad) * 4.5f, 0.7f, -std::cos(rad) * 4.5f};
        paper_plane.yaw_deg = yaw_deg;
        r.effect = CabEffect::PaperAirplaneThrown;
        set_caption(r, "Elena", "GROUND", "Hey! Watch the radar screen with that paper airplane! (Cleared for Cab Visual Approach.)", 4.0f);
        break;
    }
    case InteractableId::WallClock:
        r.effect = CabEffect::ClockQuery;   // sim composes: "Local Time HH:MM | <shift> Shift | N movements logged."
        set_caption(r, "Zulu Clock", "TIME", "", 4.0f);
        break;
    case InteractableId::DonutBox:
        if (donuts_remaining > 0) {
            --donuts_remaining;
            r.effect = CabEffect::Donut;
            r.alertness_delta = 8.0f;
            r.donuts_left = donuts_remaining;
            char buf[96];
            std::snprintf(buf, sizeof(buf), "Enjoyed a glazed donut! (%d left in the pink box.)", donuts_remaining);
            set_caption(r, "Break Counter", "DONUT", buf, 3.5f);
        } else {
            donuts_remaining = 6;
            r.effect = CabEffect::DonutRefilled;
            r.donuts_left = donuts_remaining;
            set_caption(r, "Marcus", "LOCAL", "Box was empty - ordered a fresh half-dozen from the terminal bakery!", 3.5f);
        }
        break;
    case InteractableId::StickyNotes:
        r.effect = CabEffect::StickyNote;
        set_caption(r, "Sticky Note", ctx.airport_icao.c_str(), "Reminder for " + ctx.airport_icao + ": " + ctx.famous_for, 5.5f);
        break;
    case InteractableId::ShuttleCall:
        r.effect = CabEffect::ShuttleCall;   // sim: call_shuttle() -> F-CINE-02, or the "single central tower" caption
        break;
    case InteractableId::SecurityPc:
        cctv_open = true;
        computer_open = false;
        r.effect = CabEffect::OpenSecurityPc;
        break;
    }
    return r;
}

bool CabState::toggle_drone(const TowerDef& tower) {
    if (drone.active) { drone.active = false; return false; }
    if (cutscene_active) return false;
    drone.pos = Vec3{tower.pos.x + player_local_pos.x, tower.cab_height_m + 1.6f, tower.pos.z + player_local_pos.z};
    drone.yaw_deg = yaw_deg;
    drone.pitch_deg = pitch_deg;
    drone.active = true;
    computer_open = false;
    return true;
}

float CabState::current_fov() const {
    if (drone.active) return kDroneFovDeg;
    const float fov = binoculars_zoom ? kBinocularsFovDeg : kCabFovDeg;
    const float z = clampf(computer_zoom, 0.0f, 1.0f);
    const float k = z * z * (3.0f - 2.0f * z);
    return fov + (kComputerFovDeg - fov) * k;
}

Vec3 CabState::view_dir() const {
    const float yaw = (yaw_deg + (seated_in_chair ? chair_spin_deg : 0.0f)) * kDeg;
    const float pr = pitch_deg * kDeg;
    return Vec3{std::sin(yaw) * std::cos(pr), std::sin(pr), -std::cos(yaw) * std::cos(pr)};
}

Vec3 CabState::eye_world(const TowerDef& tower) const {
    float elev_y = 0;
    if (elevator_riding_s > 0.0f) elev_y = -std::sin(elevator_riding_s / 3.0f * kPi) * (tower.cab_height_m * 0.72f);
    const float eye_y = seated_in_chair ? kCabEyeSeated : kCabEyeStand;
    return Vec3{tower.pos.x + player_local_pos.x, tower.cab_height_m + eye_y + elev_y, tower.pos.z + player_local_pos.z};
}

CabCamera CabState::camera_pose(const TowerDef& tower) const {
    CabCamera c;
    if (drone.active) {
        const float yr = drone.yaw_deg * kDeg, pr = drone.pitch_deg * kDeg;
        const Vec3 p = drone.pos;
        c.pos = p;
        c.look = Vec3{p.x + std::sin(yr) * std::cos(pr) * 100.0f, p.y + std::sin(pr) * 100.0f, p.z - std::cos(yr) * std::cos(pr) * 100.0f};
        c.fov = kDroneFovDeg;
        return c;
    }
    const Vec3 pos = eye_world(tower);
    const Vec3 d = view_dir();
    Vec3 look{pos.x + d.x * 100.0f, pos.y + d.y * 100.0f, pos.z + d.z * 100.0f};
    c.fov = binoculars_zoom ? kBinocularsFovDeg : kCabFovDeg;
    c.pos = pos;
    if (computer_zoom > 0.001f) {
        const float z = clampf(computer_zoom, 0.0f, 1.0f);
        const float k = z * z * (3.0f - 2.0f * z);
        const float edge_r = cab_edge_radius(tower.cab_radius_m);
        const Vec3 pc_pos{tower.pos.x, tower.cab_height_m + 1.08f, tower.pos.z - (edge_r - 0.88f)};
        const Vec3 pc_look{tower.pos.x, tower.cab_height_m + 1.02f, tower.pos.z - (edge_r + 0.05f)};
        c.pos = Vec3{pos.x + (pc_pos.x - pos.x) * k, pos.y + (pc_pos.y - pos.y) * k, pos.z + (pc_pos.z - pos.z) * k};
        look = Vec3{look.x + (pc_look.x - look.x) * k, look.y + (pc_look.y - look.y) * k, look.z + (pc_look.z - look.z) * k};
        c.fov = c.fov + (kComputerFovDeg - c.fov) * k;
    }
    c.look = look;
    return c;
}

bool drone_in_the_way(const DroneState& drone, Vec3 a, float length_m) {
    if (!drone.active) return false;
    const float dx = a.x - drone.pos.x, dy = (a.y + 4.0f) - drone.pos.y, dz = a.z - drone.pos.z;
    return std::sqrt(dx * dx + dy * dy + dz * dz) < length_m * 0.5f + kDroneStopMarginM;
}

} // namespace dfl
