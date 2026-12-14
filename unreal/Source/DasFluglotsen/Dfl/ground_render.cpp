#include "Dfl/ground_render.h"
#include "Dfl/ground.h"
#include "Dfl/taxinet.h"
#include <algorithm>
#include <cmath>
#include <cstring>

namespace dfl {

namespace {
constexpr float kPi = 3.14159265358979f, kTau = 6.28318530717959f;
constexpr float kHip = 0.93f;

float clampf(float x, float lo, float hi) { return x < lo ? lo : (x > hi ? hi : x); }
float smoothstep01(float x) { x = clampf(x, 0.f, 1.f); return x * x * (3.f - 2.f * x); }
float fmod360(float h) { float r = std::fmod(h, 360.f); return r < 0.f ? r + 360.f : r; }
float dist_xz(const Vec3& a, const Vec3& b) { const float dx = a.x - b.x, dz = a.z - b.z; return std::sqrt(dx * dx + dz * dz); }

// "Look" tables of crew.rs that are not exported by glb_anim
const CrewLook kLookFire{"worker", {0.85f, 0.80f, 0.55f}, {0.9f, 0.12f, 0.1f}};
const CrewLook kLookAmbulance{"worker", {0.2f, 0.7f, 0.35f}, {0.95f, 0.95f, 0.95f}};
const CrewLook kLookDriverCiv{"civ", {0.15f, 0.25f, 0.5f}, {0.9f, 0.9f, 0.9f}};

const CrewLook& driver_look(GroundVehicleKind k) {
    switch (k) {
        case GroundVehicleKind::PushbackTug: return kLookPushback;
        case GroundVehicleKind::FuelTruck: return kLookFueler;
        case GroundVehicleKind::BaggageTractor: case GroundVehicleKind::CargoLoader: return kLookLoader;
        case GroundVehicleKind::FireTruck: return kLookFire;
        case GroundVehicleKind::Ambulance: return kLookAmbulance;
        case GroundVehicleKind::PaxBus: case GroundVehicleKind::AirportShuttle: return kLookDriverCiv;
        default: return kLookRamp;
    }
}

CrewLook civ_look(uint32_t seed) {
    static const Rgb shirts[8] = {{0.85f, 0.85f, 0.88f}, {0.20f, 0.30f, 0.55f}, {0.55f, 0.15f, 0.15f}, {0.25f, 0.45f, 0.30f},
                                  {0.75f, 0.70f, 0.55f}, {0.12f, 0.12f, 0.15f}, {0.80f, 0.45f, 0.12f}, {0.45f, 0.45f, 0.50f}};
    return CrewLook{"civ", shirts[seed % 8], {0.9f, 0.9f, 0.9f}};
}

struct Frame { float fx, fz, rx, rz; };
Frame frame_of(float heading_deg) { const float r = heading_deg * 0.017453292519943295f; return Frame{std::sin(r), -std::cos(r), std::cos(r), std::sin(r)}; }

/** Vehicle-local point (x right, y up, z back) -> world (Rust frame). */
Vec3 to_world(const Vec3& origin, float heading_deg, float lx, float ly, float lz) {
    const Frame f = frame_of(heading_deg);
    return Vec3{origin.x + f.rx * lx - f.fx * lz, origin.y + ly, origin.z + f.rz * lx - f.fz * lz};
}
/** World point -> local frame of a figure at `pos` facing `heading_deg` (x right, y up, z back). */
Vec3 to_local(const Vec3& pos, float heading_deg, const Vec3& p) {
    const Frame f = frame_of(heading_deg);
    const float dx = p.x - pos.x, dz = p.z - pos.z;
    return Vec3{dx * f.rx + dz * f.rz, p.y - pos.y, -(dx * f.fx + dz * f.fz)};
}

bool want_figure(const GroundRenderOptions* o, const Vec3& p) { return !o || !o->has_camera || dist_xz(o->camera, p) <= kFigureDrawM; }

ModelInstance figure(const CrewLook& look, uint32_t id, const Vec3& pos, float heading_deg, const Rig& rig) {
    ModelInstance m; m.id = id; m.pos = pos; m.heading_deg = fmod360(heading_deg);
    apply_look(m, look);
    std::memcpy(m.joints, rig.j, sizeof(m.joints));
    m.dy = rig.dy;
    return m;
}

const Aircraft* find_aircraft(const std::vector<Aircraft>& v, uint32_t id) { for (const Aircraft& a : v) if (a.id == id) return &a; return nullptr; }
const GroundVehicle* find_vehicle(const std::vector<GroundVehicle>& v, uint32_t id) { for (const GroundVehicle& g : v) if (g.id == id) return &g; return nullptr; }

struct AcDims { float length = 40.f, span = 36.f; };
AcDims dims_of(const Aircraft& a, const Database* db) {
    AcDims d;
    if (db) if (const AircraftTypeDef* t = db->find_type(a.aircraft_type)) { d.length = t->length_m; d.span = t->wingspan_m; }
    return d;
}

struct Stand {
    Vec3 pos; float hdg, l, span; Frame f;
    Stand(const Vec3& p, float h, float len, float sp) : pos(Vec3{p.x, 0.f, p.z}), hdg(h), l(len), span(sp), f(frame_of(h)) {}
    Vec3 at(float along, float side) const { return Vec3{pos.x + f.fx * along + f.rx * side, 0.f, pos.z + f.fz * along + f.rz * side}; }
    float track() const { return clampf(l * 0.092f, 2.f, 6.2f); }
};
} // namespace

const char* ground_vehicle_kind_name(GroundVehicleKind k) {
    switch (k) {
        case GroundVehicleKind::PushbackTug: return "PushbackTug";
        case GroundVehicleKind::StairTruck: return "StairTruck";
        case GroundVehicleKind::PaxBus: return "PaxBus";
        case GroundVehicleKind::BaggageTractor: return "BaggageTractor";
        case GroundVehicleKind::FuelTruck: return "FuelTruck";
        case GroundVehicleKind::CargoLoader: return "CargoLoader";
        case GroundVehicleKind::ToiletTruck: return "ToiletTruck";
        case GroundVehicleKind::DeIceTruck: return "DeIceTruck";
        case GroundVehicleKind::FireTruck: return "FireTruck";
        case GroundVehicleKind::Ambulance: return "Ambulance";
        case GroundVehicleKind::AirportShuttle: return "AirportShuttle";
        case GroundVehicleKind::CrewBuggy: return "CrewBuggy";
    }
    return "";
}

bool cab_seat_spec(const std::string& model, float& x, float& y, float& z, float& s) {
    struct E { const char* m; float x, y, z, s; };
    static const E tab[] = {
        {"car_sedan", 0.37f, 0.50f, 0.12f, 0.9f}, {"car_taxi", 0.37f, 0.50f, 0.12f, 0.9f}, {"car_suv", 0.38f, 0.62f, 0.22f, 0.9f}, {"car_hatch", 0.37f, 0.46f, 0.10f, 0.9f},
        {"van_delivery", 0.45f, 0.98f, -1.20f, 1.0f}, {"truck_box", 0.5f, 1.41f, -2.6f, 1.0f}, {"bus_city", 0.8f, 1.05f, -5.0f, 1.0f},
        {"airport_shuttle_coach", 0.8f, 1.55f, -5.1f, 1.0f}, {"tug", 0.45f, 1.08f, -1.25f, 1.0f}, {"stair_truck", 0.5f, 1.41f, -2.09f, 1.0f},
        {"pax_bus", 0.8f, 1.1f, -4.9f, 1.0f}, {"bag_tractor", 0.3f, 0.98f, 0.3f, 1.0f}, {"fuel_truck", 0.5f, 1.61f, -3.18f, 1.0f},
        {"cargo_loader", 0.45f, 1.31f, 1.85f, 1.0f}, {"toilet_truck", 0.5f, 1.51f, -1.9f, 1.0f}, {"deice_truck", 0.5f, 1.71f, -3.05f, 1.0f},
        {"fire_truck", 0.55f, 1.86f, -3.25f, 1.0f}, {"ambulance", 0.45f, 1.01f, -1.25f, 1.0f}, {"shuttle_van", 0.45f, 0.98f, -1.6f, 1.0f},
        {"crew_buggy", 0.3f, 0.62f, -0.1f, 1.0f}, {"catering_truck", 0.5f, 1.46f, -2.9f, 1.0f}};
    for (const E& e : tab) if (model == e.m) { x = e.x; y = e.y; z = e.z; s = e.s; return true; }
    return false;
}

Rig marshaller_rig(float dist, float t) {
    Rig r = Rig::stand(t, 0.3f);
    const float osc = std::sin(t * 5.5f);
    if (dist > 14.f) {          // come ahead: arms up and forward, wands beckoning
        const int arm[2] = {J_ARML, J_ARMR}, elb[2] = {J_ELBL, J_ELBR}, abd[2] = {J_ABDL, J_ABDR};
        const float side[2] = {-1.f, 1.f};
        for (int i = 0; i < 2; ++i) { r.j[arm[i]] = 2.1f; r.j[abd[i]] = 0.45f; r.j[elb[i]] = 0.7f + 0.8f * (0.5f + 0.5f * std::fmax(osc * side[i], -1.f)); }
        r.j[J_HEAD] = 0.f;
    } else if (dist > 3.5f) {   // slow down: arms low and out, patting down
        const int arm[2] = {J_ARML, J_ARMR}, elb[2] = {J_ELBL, J_ELBR}, abd[2] = {J_ABDL, J_ABDR};
        for (int i = 0; i < 2; ++i) { r.j[arm[i]] = 0.25f; r.j[abd[i]] = 1.05f; r.j[elb[i]] = 0.5f + 0.45f * osc; }
    } else {                    // stop: wands crossed overhead
        r.j[J_ARML] = 2.9f; r.j[J_ARMR] = 2.9f; r.j[J_ABDL] = -0.35f; r.j[J_ABDR] = -0.35f; r.j[J_ELBL] = 0.1f; r.j[J_ELBR] = 0.1f;
    }
    return r;
}

void build_ground_instances(const Simulation& sim, std::vector<ModelInstance>& out, double time_s, const GroundRenderOptions* opt) {
    out.clear();
    const float t = static_cast<float>(time_s);
    const std::vector<GroundVehicle>& vehicles = sim.ground_vehicles();
    const std::vector<GroundPerson>& people = sim.ground_people();
    const std::vector<Jetbridge>& bridges = sim.jetbridges();
    const std::vector<Aircraft>& aircraft = sim.aircraft();
    const AirportDef& ap = sim.airport();
    const Database* db = opt ? opt->db : nullptr;
    const bool rhd = ap.icao.rfind("EG", 0) == 0 || ap.icao.rfind("VI", 0) == 0 || ap.icao.rfind("VA", 0) == 0 || ap.icao.rfind("VH", 0) == 0;

    // ---------------------------------------------------------------- vehicles
    for (const GroundVehicle& v : vehicles) {
        const std::string model = ground_vehicle_model(ground_vehicle_kind_name(v.kind));
        if (model.empty()) continue;
        const Vec3 pos{v.pos.x, 0.f, v.pos.z};
        ModelInstance m; m.id = v.id; m.model = model; m.pos = pos; m.heading_deg = v.heading_deg;
        m.beacon = v.beacon_on || ((v.kind == GroundVehicleKind::FireTruck || v.kind == GroundVehicleKind::Ambulance) && v.speed_mps > 0.3f);
        out.push_back(m);

        if (v.kind == GroundVehicleKind::BaggageTractor) {
            for (uint32_t i = 0; i < 3; ++i) {
                ModelInstance c; c.id = v.id * 4 + i; c.model = "bag_cart"; c.pos = Vec3{v.carts[i].x, 0.f, v.carts[i].z}; c.heading_deg = v.carts[i].heading_deg;
                out.push_back(c);
            }
            if (v.has_dropped_bag) {
                ModelInstance b; b.id = v.id; b.model = "suitcase"; b.pos = Vec3{v.dropped_bag_pos.x, 0.f, v.dropped_bag_pos.z}; b.heading_deg = 35.f;
                b.roles.put(Role::SuitcaseA, Rgb{0.92f, 0.22f, 0.18f});
                out.push_back(b);
            }
        }
        if (v.kind == GroundVehicleKind::CargoLoader && v.lift_height_m > 0.2f) {
            const Frame f = frame_of(v.heading_deg);
            ModelInstance b; b.id = v.id; b.model = "loader_belt"; b.pos = Vec3{pos.x + f.fx * 1.6f, 1.45f, pos.z + f.fz * 1.6f}; b.heading_deg = v.heading_deg;
            b.pitch_deg = (v.lift_height_m / 2.9f) * 17.f;
            out.push_back(b);
        }
        if (v.kind == GroundVehicleKind::PushbackTug && (v.job == VehJob::Coupling || v.job == VehJob::Pushing || v.job == VehJob::Releasing)) {
            // tow bar: tug end pinned to the hitch 2 m ahead of the tug (toward the aircraft), swinging in while coupling (crew.rs towbar)
            const float c = v.job == VehJob::Coupling ? 1.f - clampf(v.state_timer_s / 4.f, 0.f, 1.f) : (v.job == VehJob::Releasing ? clampf(v.state_timer_s / 3.5f, 0.f, 1.f) : 1.f);
            const float toward = fmod360(v.heading_deg + 180.f);
            const Frame tf = frame_of(toward);
            const Vec3 hitch{pos.x + tf.fx * 2.f, 0.f, pos.z + tf.fz * 2.f};
            const float hdg = fmod360(toward + 180.f + (1.f - smoothstep01(c)) * 32.f);
            const Frame bf = frame_of(hdg);
            ModelInstance b; b.id = v.id; b.model = "towbar"; b.heading_deg = hdg;
            b.pos = Vec3{hitch.x + bf.fx * 3.2f, 0.f, hitch.z + bf.fz * 3.2f};   // model origin is the nose end, the tug end is 3.2 m behind the origin
            out.push_back(b);
        }

        // ---- seated driver
        if (!opt || opt->drivers) {
            const bool in_use = v.assigned_aircraft_id != 0 || v.speed_mps > 0.1f || v.job != VehJob::Idle || v.beacon_on;
            const bool seat_empty = v.kind == GroundVehicleKind::FuelTruck && v.job == VehJob::Working;
            float sx, sy, sz, ss;
            if (in_use && !seat_empty && model != "pax_bus" && cab_seat_spec(model, sx, sy, sz, ss) && (!opt || !opt->has_camera || dist_xz(opt->camera, pos) <= kDriverDrawM)) {
                const bool rev = model == "cargo_loader";   // its cab faces the rear: the driver looks backwards
                const float x = (rhd != rev) ? sx : -sx;
                const Vec3 hip = to_world(pos, v.heading_deg, x, sy, sz);
                const float hdg = rev ? fmod360(v.heading_deg + 180.f) : v.heading_deg;
                float steer = 0.f;
                if (!v.route.empty()) {
                    const float want = heading_to(Vec2{v.pos.x, v.pos.z}, v.route.front());
                    steer = clampf((std::fmod(want - v.heading_deg + 540.f, 360.f) - 180.f) / 45.f, -1.f, 1.f);
                }
                steer = steer * (v.speed_mps > 0.2f ? 1.f : 0.f) + 0.05f * std::sin(t * 0.8f + static_cast<float>(v.id));
                const CrewLook& look = driver_look(v.kind);
                // seat + wheel
                ModelInstance rig_m; rig_m.id = v.id; rig_m.model = "cab_rig"; rig_m.pos = hip; rig_m.heading_deg = hdg; rig_m.scale = Vec3{ss, ss, ss};
                rig_m.roles.put(Role::Vest, look.vest); rig_m.roles.put(Role::Helm, look.helm);
                rig_m.joints[J_STEER] = steer * 1.2f;
                out.push_back(rig_m);
                // figure: hip pivot at the seat point
                Rig rig = Rig::stand(t, static_cast<float>(v.id) * 1.7f);
                rig.sit();
                rig.j[J_TORSO] = 0.04f;
                const float ang = steer * 0.9f;
                auto grip = [&](float side, float out3[3]) {
                    const float a = ang + (side > 0.f ? 0.35f : kPi - 0.35f);
                    out3[0] = 0.f + std::cos(a) * 0.19f; out3[1] = 0.40f + std::sin(a) * 0.19f * 0.76f; out3[2] = -0.52f + std::sin(a) * 0.19f * 0.64f;
                };
                float g[3];
                grip(1.f, g);  rig.reach(1, g[0], g[1] + kHip, g[2]);
                grip(-1.f, g); rig.reach(-1, g[0], g[1] + kHip, g[2]);
                rig.j[J_HEAD] = 0.28f * std::sin(t * 0.5f + static_cast<float>(v.id) * 1.7f) + steer * 0.25f;
                const Vec3 fig_pos = to_world(pos, v.heading_deg, x, sy - kHip * ss, sz);
                ModelInstance d = figure(look, 100000u + v.id, fig_pos, hdg, rig);
                d.scale = Vec3{ss, ss, ss};
                out.push_back(d);
            }
        }
    }

    // ---------------------------------------------------------------- people
    if (!opt || opt->people) {
        for (const GroundPerson& p : people) {
            if (!p.active) continue;
            const Vec3 pos{p.pos.x, 0.f, p.pos.z};
            if (!want_figure(opt, pos)) continue;
            switch (p.role) {
                case PersonRole::BaggageHandler: {
                    const GroundVehicle* tr = find_vehicle(vehicles, p.owner);
                    if (!tr || tr->assigned_aircraft_id == 0) break;       // idle handlers ride / wait with their tractor (not drawn, as Rust: needs a loader)
                    const float u = bag_u(p.walk_phase, p.slot);
                    BagStage stage; float prog; bag_stage(u, stage, prog);
                    Rig rig;
                    if (stage == BagStage::Pick || stage == BagStage::Place) {
                        rig = Rig::stand(t, static_cast<float>(p.id));
                        rig.crouch(0.45f * smoothstep01(stage == BagStage::Pick ? prog : 1.f - prog));
                        rig.reach(1, 0.15f, 0.6f, -0.5f);
                        rig.reach(-1, -0.15f, 0.6f, -0.5f);
                    } else {
                        rig = Rig::walk(p.walk_phase * 2.f, 1.f);
                    }
                    out.push_back(figure(kLookLoader, p.id, pos, p.heading_deg, rig));
                    if (bag_carrying(u)) {
                        const Frame f = frame_of(p.heading_deg);
                        ModelInstance s; s.id = p.id; s.model = "suitcase"; s.pos = Vec3{pos.x + f.fx * 0.5f, 0.55f, pos.z + f.fz * 0.5f}; s.heading_deg = p.heading_deg + 90.f;
                        s.roles.put(Role::SuitcaseA, Rgb{0.16f, 0.26f, 0.48f});
                        out.push_back(s);
                    }
                    break;
                }
                case PersonRole::PushbackCrew: {
                    const GroundVehicle* tug = find_vehicle(vehicles, p.owner);
                    if (!tug) break;
                    Rig rig = tug->speed_mps > 0.15f ? Rig::walk(p.walk_phase, 1.f) : Rig::stand(t, static_cast<float>(p.id));
                    if (tug->job == VehJob::Releasing) {          // wave to the flight deck
                        rig.j[J_ARMR] = 2.5f; rig.j[J_ABDR] = 0.3f; rig.j[J_ELBR] = 0.3f + 0.5f * std::sin(t * 9.f);
                    } else if (tug->job == VehJob::Coupling) {
                        const float k = clampf(1.f - tug->state_timer_s / 4.f, 0.f, 1.f);
                        if (k >= 0.35f && k < 0.85f) { rig.crouch(0.8f); rig.reach(1, 0.15f, 0.3f, -0.5f); }
                    }
                    out.push_back(figure(kLookPushback, p.id, pos, p.heading_deg + 90.f, rig));
                    break;
                }
                case PersonRole::RampMarshal:
                    out.push_back(figure(kLookRamp, p.id, pos, p.heading_deg, Rig::stand(t, static_cast<float>(p.id))));
                    break;
                case PersonRole::KiteFlyer:
                    break;
                default: {
                    const CrewLook look = p.role == PersonRole::Passenger ? civ_look(p.id) : CrewLook{"civ", p.shirt, {0.9f, 0.9f, 0.9f}};
                    out.push_back(figure(look, p.id, pos, p.heading_deg, Rig::walk(p.walk_phase * 2.f, 1.f)));
                    break;
                }
            }
        }
    }

    // ---------------------------------------------------------------- aircraft at the gate: chocks + chock crew, marshaller
    for (const Aircraft& a : aircraft) {
        if (a.pos.y > 3.f) continue;
        const AcDims dm = dims_of(a, db);
        const Stand st(a.pos, a.heading_deg, dm.length, dm.span);
        if (a.phase == FlightPhase::AtGateTurnaround) {
            if (opt && !opt->chocks) continue;
            if (!want_figure(opt, st.pos)) continue;
            const ChockPhase cp = chock_phase(a.turnaround_timer_s);
            for (int si = 0; si < 2; ++si) {
                const float s = si == 0 ? -1.f : 1.f;
                if (cp.chocks_on) {
                    ModelInstance c1; c1.id = a.id * 4 + static_cast<uint32_t>(si) * 2; c1.model = "chock"; c1.pos = st.at(st.l * 0.045f - 0.85f, s * st.track()); c1.heading_deg = st.hdg; c1.scale = Vec3{1.2f, 1.2f, 1.2f};
                    ModelInstance c2 = c1; c2.id = c1.id + 1; c2.pos = st.at(st.l * 0.045f + 0.85f, s * st.track()); c2.heading_deg = fmod360(st.hdg + 180.f);
                    out.push_back(c1); out.push_back(c2);
                }
                const Vec3 standby = st.at(st.l * 0.3f, s * (st.track() + 4.2f));
                const Vec3 work = st.at(st.l * 0.045f - 1.7f, s * (st.track() + 0.2f));
                const float gear_look = s > 0.f ? fmod360(st.hdg + 270.f) : fmod360(st.hdg + 90.f);
                const float u = smoothstep01(cp.progress);
                Vec3 pos = standby; float hdg = st.hdg + 180.f - s * 40.f; Rig rig = Rig::stand(t, s);
                auto lerp3 = [](const Vec3& p, const Vec3& q, float k) { return Vec3{p.x + (q.x - p.x) * k, 0.f, p.z + (q.z - p.z) * k}; };
                auto heading_between = [](const Vec3& p, const Vec3& q) { return heading_to(Vec2{p.x, p.z}, Vec2{q.x, q.z}); };
                switch (cp.stage) {
                    case ChockStage::Idle: break;
                    case ChockStage::Walk:
                        pos = lerp3(standby, work, u); hdg = heading_between(standby, work); rig = Rig::walk(cp.progress * 8.f * kTau * 0.5f, 1.f); break;
                    case ChockStage::Away:
                        pos = lerp3(work, standby, u); hdg = heading_between(work, standby); rig = Rig::walk(cp.progress * 8.f * kTau * 0.5f, 1.f); break;
                    case ChockStage::Work: {
                        pos = work; hdg = gear_look; rig = Rig::stand(t, s);
                        const float pg = cp.progress;
                        const float k = pg < 0.3f ? pg / 0.3f : (pg > 0.8f ? (1.f - pg) / 0.2f : 1.f);
                        rig.crouch(smoothstep01(k));
                        const Vec3 tl = to_local(work, gear_look, Vec3{st.at(st.l * 0.045f - 0.85f, s * st.track()).x, 0.1f, st.at(st.l * 0.045f - 0.85f, s * st.track()).z});
                        rig.reach(1, tl.x, tl.y, tl.z);
                        rig.reach(-1, tl.x - 0.2f, tl.y, tl.z);
                        break;
                    }
                }
                out.push_back(figure(kLookRamp, 300000u + a.id * 2 + static_cast<uint32_t>(si), pos, hdg, rig));
            }
        } else if (a.phase == FlightPhase::TaxiToGate && (!opt || opt->marshallers)) {
            const TaxiNodeDef* gate = nullptr;
            for (const TaxiNodeDef& n : ap.taxi_nodes) if (n.id == a.assigned_gate_id) { gate = &n; break; }
            if (!gate) continue;
            const Vec3 gp{gate->pos.x, 0.f, gate->pos.z};
            const float d = dist2d(Vec2{a.pos.x, a.pos.z}, Vec2{gp.x, gp.z});
            if (d >= 150.f || !want_figure(opt, gp)) continue;
            const Frame gf = frame_of(gate->heading_deg);
            const Vec3 spot{gp.x + gf.fx * (dm.length * 0.5f + 4.f), 0.f, gp.z + gf.fz * (dm.length * 0.5f + 4.f)};
            out.push_back(figure(kLookMarshal, 400000u + a.id, spot, fmod360(gate->heading_deg + 180.f), marshaller_rig(d, t)));
        }
    }

    // ---------------------------------------------------------------- jetbridges
    if (!opt || opt->jetbridges) {
        for (size_t i = 0; i < bridges.size(); ++i) {
            const Jetbridge& jb = bridges[i];
            const float wall[2] = {jb.base_pos.x, jb.base_pos.z};
            const Frame f = frame_of(jb.heading_deg);
            // the aircraft docked at this gate decides where the cab ends up; otherwise the bridge points along its own heading
            float dir[2] = {f.fx, f.fz}, full = 23.f, diam = 3.6f;
            for (const Aircraft& a : aircraft) {
                if (a.assigned_gate_id != jb.gate_id || a.phase != FlightPhase::AtGateTurnaround || a.pos.y > 3.f) continue;
                const AcDims dm = dims_of(a, db);
                const float pxz[2] = {a.pos.x, a.pos.z};
                float door[2];
                aircraft_door_position(pxz, a.heading_deg, dm.length, door);
                const float dx = door[0] - wall[0], dz = door[1] - wall[1];
                const float dl = std::sqrt(dx * dx + dz * dz);
                if (dl > 6.f) { dir[0] = dx / dl; dir[1] = dz / dl; full = dl; diam = aircraft_diameter(dm.length); }
                break;
            }
            const float len = 8.f + (full - 8.f) * clampf(jb.extension, 0.f, 1.f);
            const float end[2] = {wall[0] + dir[0] * len, wall[1] + dir[1] * len};
            const size_t before = out.size();
            plan_jetbridge(wall, end, diam, static_cast<uint32_t>(i + 1) * 8u, out);
            if (out.size() == before) continue;
            // operator at the bridge while it moves or sits docked (crew.rs bridge_operator): beside the cab end
            const bool moving = std::fabs(jb.extension - jb.target_extension) > 0.001f;
            if ((moving || jb.extension >= 0.99f) && (!opt || opt->people)) {
                const float elen = 8.f + jb.extension * 15.f;
                const Frame rf = frame_of(jb.heading_deg);
                const Vec3 spot{jb.base_pos.x + rf.fx * (elen + 1.f) + rf.rx * 3.2f, 0.f, jb.base_pos.z + rf.fz * (elen + 1.f) + rf.rz * 3.2f};
                if (want_figure(opt, spot)) {
                    const Vec3 tgt{jb.base_pos.x + rf.fx * elen, 0.f, jb.base_pos.z + rf.fz * elen};
                    const float hd = heading_to(Vec2{spot.x, spot.z}, Vec2{tgt.x, tgt.z});
                    Rig rig;
                    if (moving) rig = marshaller_rig(20.f, t);
                    else { rig = Rig::stand(t, 3.3f); rig.reach(1, 0.12f, 1.3f, -0.2f); }
                    out.push_back(figure(kLookRamp, 500000u + static_cast<uint32_t>(i), spot, hd, rig));
                }
            }
        }
    }
}

} // namespace dfl
