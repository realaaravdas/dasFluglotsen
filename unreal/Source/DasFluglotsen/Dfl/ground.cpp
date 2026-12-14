#include "Dfl/ground.h"
#include <algorithm>
#include <cmath>

namespace dfl {

namespace {
float clampf(float v, float lo, float hi) { return std::min(std::max(v, lo), hi); }
float fract(float v) { return v - std::floor(v); }
float ease(float x) { x = clampf(x, 0.0f, 1.0f); return x * x * (3.0f - 2.0f * x); }

bool is_ground_stand(TaxiNodeKind k) { return k == TaxiNodeKind::Gate || k == TaxiNodeKind::RemoteStand; }

const GroundVehicle* find_vehicle(const std::vector<GroundVehicle>& vs, uint32_t id) { for (const auto& v : vs) if (v.id == id) return &v; return nullptr; }
const Aircraft* find_aircraft(const std::vector<Aircraft>& as, uint32_t id) { if (id == 0) return nullptr; for (const auto& a : as) if (a.id == id) return &a; return nullptr; }

void drive_vehicle_towards(GroundVehicle& v, float max_speed, float dt) {
    Vec2 cur{v.pos.x, v.pos.z};
    float d = dist2d(cur, v.target_pos);
    if (d < 1.5f) { v.speed_mps = 0.0f; return; }
    float desired = heading_to(cur, v.target_pos);
    v.heading_deg = lerp_angle_deg(v.heading_deg, desired, dt * 4.5f);
    float spd = std::min(max_speed, d * 1.5f);
    v.speed_mps = spd;
    float rad = deg2rad(v.heading_deg);
    v.pos.x += std::sin(rad) * spd * dt;
    v.pos.z -= std::cos(rad) * spd * dt;
}

void step_person(GroundPerson& p, float speed, float dt, Rng& rng) {
    Vec2 cur{p.pos.x, p.pos.z};
    float d = dist2d(cur, p.target);
    if (d < 2.0f) { p.target.x += rng.range(-24.0f, 24.0f); p.target.z += rng.range(-24.0f, 24.0f); return; }
    float desired = heading_to(cur, p.target);
    p.heading_deg = lerp_angle_deg(p.heading_deg, desired, dt * 5.0f);
    float rad = deg2rad(p.heading_deg);
    p.pos.x += std::sin(rad) * speed * dt;
    p.pos.z -= std::cos(rad) * speed * dt;
    p.walk_phase += dt * speed * 2.8f;
}

/** Advance along the planned route; returns true on arrival at the final point. */
bool follow_route(GroundVehicle& v, float max_speed, float dt) {
    Vec2 cur{v.pos.x, v.pos.z};
    if (v.route.empty()) { v.speed_mps = 0.0f; return true; }
    Vec2 wp = v.route.front();
    bool last = v.route.size() == 1;
    float d = dist2d(cur, wp);
    if ((last && d < 0.8f) || (!last && d < 7.0f)) {
        if (last) { v.route.clear(); v.speed_mps = 0.0f; return true; }
        v.route.erase(v.route.begin());
        return false;
    }
    float desired = heading_to(cur, wp);
    float diff = std::fabs(std::fmod(desired - v.heading_deg + 540.0f, 360.0f) - 180.0f);
    v.heading_deg = lerp_angle_deg(v.heading_deg, desired, dt * 3.2f);
    float spd = max_speed;
    if (last) spd = std::min(spd, 0.8f + d * 0.9f);
    spd *= clampf(1.0f - diff / 140.0f, 0.25f, 1.0f);
    v.speed_mps = spd;
    float r = deg2rad(v.heading_deg);
    v.pos.x += std::sin(r) * spd * dt;
    v.pos.z -= std::cos(r) * spd * dt;
    return false;
}

/** Where a service vehicle parks relative to a stationary aircraft (world x/z + heading). */
void work_spot(const Aircraft& ac, const AircraftTypeDef& ty, GroundVehicleKind kind, Vec2& spot, float& hdg) {
    Vec2 f = unit_fwd(ac.heading_deg), r = unit_rgt(ac.heading_deg);
    float l = ty.length_m, span = ty.wingspan_m, h = ac.heading_deg;
    auto at = [&](float along, float side) { Vec2 p; p.x = ac.pos.x + f.x * along + r.x * side; p.z = ac.pos.z + f.z * along + r.z * side; return p; };
    switch (kind) {
        case GroundVehicleKind::CargoLoader: spot = at(-l * 0.16f, l * 0.048f + 5.4f); hdg = std::fmod(h + 270.0f, 360.0f); break;
        case GroundVehicleKind::BaggageTractor: spot = at(-l * 0.16f + 9.5f, l * 0.048f + 16.5f); hdg = h; break;
        case GroundVehicleKind::FuelTruck: spot = at(-l * 0.02f, fuel_truck_side(span)); hdg = std::fmod(h + 180.0f, 360.0f); break;
        case GroundVehicleKind::ToiletTruck: spot = at(-l * 0.36f, -(l * 0.05f + 4.8f)); hdg = std::fmod(h + 90.0f, 360.0f); break;
        case GroundVehicleKind::StairTruck: spot = at(l * 0.2f, -(l * 0.048f + 3.6f)); hdg = std::fmod(h + 90.0f, 360.0f); break;
        case GroundVehicleKind::PaxBus: spot = at(l * 0.04f, -(l * 0.05f + 12.0f)); hdg = h; break;
        default: spot = at(l * 0.5f + 3.6f, 0.0f); hdg = std::fmod(h + 180.0f, 360.0f); break;
    }
}
} // namespace

bool bag_unloading(float t_left) { return t_left > kBagSwitchT; }
uint32_t bag_cap(float length_m) { return length_m > 55.0f ? 36u : 22u; }
float bag_u(float walk_phase, uint8_t slot) { return fract((walk_phase / kBagCycleS) + (float)slot * 0.5f); }
void bag_stage(float u, BagStage& stage, float& progress) {
    if (u < 0.12f) { stage = BagStage::Pick; progress = u / 0.12f; }
    else if (u < 0.52f) { stage = BagStage::Carry; progress = (u - 0.12f) / 0.40f; }
    else if (u < 0.62f) { stage = BagStage::Place; progress = (u - 0.52f) / 0.10f; }
    else { stage = BagStage::Return; progress = (u - 0.62f) / 0.38f; }
}
bool bag_carrying(float u) { return u >= 0.12f && u < 0.58f; }
Vec2 bag_foot_at(Vec2 pos, float heading_deg) {
    Vec2 f = unit_fwd(heading_deg), r = unit_rgt(heading_deg);
    Vec2 o; o.x = pos.x + f.x * 2.0f + r.x * 1.9f; o.z = pos.z + f.z * 2.0f + r.z * 1.9f; return o;
}
float push_speed(float d) {
    float v = std::min(0.45f + d * 0.32f, (kPushDistanceM - d) * 0.6f + 0.35f);
    return clampf(v, 0.35f, 2.7f);
}
float fuel_truck_side(float span) { return std::max(span * 0.27f + 4.2f, 13.5f); }

namespace {
struct Seg { FuelStage st; float d; };
const Seg kFuelSeq[7] = {{FuelStage::Dismount, 1.5f}, {FuelStage::BondWalk, 2.5f}, {FuelStage::BondClip, 1.2f}, {FuelStage::BondBack, 2.5f},
                         {FuelStage::HoseWalk, 4.5f}, {FuelStage::Connect, 2.0f}, {FuelStage::Monitor, 0.0f}};
const Seg kFuelEnd[6] = {{FuelStage::DisWalk, 3.0f}, {FuelStage::Disconnect, 2.0f}, {FuelStage::HoseBack, 4.5f}, {FuelStage::BondOff, 6.0f},
                         {FuelStage::Remount, 1.5f}, {FuelStage::Done, 0.0f}};
}

FuelPhase fuel_phase(float dwell_s, float t_left) {
    FuelPhase waiting; waiting.stage = FuelStage::Waiting;
    FuelPhase done; done.stage = FuelStage::Done;
    float dwell = dwell_s - 1.0f;
    float connect_total = 0; for (const Seg& s : kFuelSeq) connect_total += s.d;
    if (t_left <= kFuelDisconnectT) {
        if (dwell < connect_total) return t_left <= kFuelReleaseT ? done : waiting;
        float t = kFuelDisconnectT - t_left;
        for (const Seg& s : kFuelEnd) {
            if (t < s.d || s.d == 0.0f) {
                float u = s.d > 0.0f ? t / s.d : 0.0f; float link = 0, bond = 0;
                switch (s.st) {
                    case FuelStage::DisWalk: link = 1; bond = 1; break;
                    case FuelStage::Disconnect: link = 1.0f - ease(u * 1.6f - 0.3f); bond = 1; break;
                    case FuelStage::HoseBack: link = 0; bond = 1; break;
                    case FuelStage::BondOff: link = 0; bond = 1.0f - ease(u * 2.0f - 0.8f); break;
                    default: break;
                }
                FuelPhase p; p.stage = s.st; p.u = u; p.bond = bond; p.link = link; return p;
            }
            t -= s.d;
        }
        return done;
    }
    if (dwell < 0.0f) return waiting;
    float t = dwell;
    for (const Seg& s : kFuelSeq) {
        if (t < s.d || s.d == 0.0f) {
            float u = s.d > 0.0f ? t / s.d : 0.0f; float link = 0, bond = 0;
            switch (s.st) {
                case FuelStage::BondClip: bond = ease(u * 2.0f - 0.6f); break;
                case FuelStage::BondBack: case FuelStage::HoseWalk: bond = 1; break;
                case FuelStage::Connect: link = ease(u * 1.6f - 0.5f); bond = 1; break;
                case FuelStage::Monitor: link = 1; bond = 1; break;
                default: break;
            }
            FuelPhase p; p.stage = s.st; p.u = u; p.bond = bond; p.link = link; return p;
        }
        t -= s.d;
    }
    FuelPhase p; p.stage = FuelStage::Monitor; p.bond = 1; p.link = 1; return p;
}

ChockPhase chock_phase(float t_left) {
    auto seg = [&](float a, float b) { return clampf((a - t_left) / (a - b), 0.0f, 1.0f); };
    ChockPhase c;
    if (t_left > 69.0f) { c.stage = ChockStage::Idle; c.progress = 0; c.chocks_on = false; c.placing = true; }
    else if (t_left > 61.0f) { c.stage = ChockStage::Walk; c.progress = seg(69, 61); c.chocks_on = false; c.placing = true; }
    else if (t_left > 58.0f) { c.stage = ChockStage::Work; c.progress = seg(61, 58); c.chocks_on = c.progress > 0.5f; c.placing = true; }
    else if (t_left > 54.0f) { c.stage = ChockStage::Away; c.progress = seg(58, 54); c.chocks_on = true; c.placing = true; }
    else if (t_left > 22.0f) { c.stage = ChockStage::Idle; c.progress = 0; c.chocks_on = true; c.placing = false; }
    else if (t_left > 14.0f) { c.stage = ChockStage::Walk; c.progress = seg(22, 14); c.chocks_on = true; c.placing = false; }
    else if (t_left > 11.0f) { c.stage = ChockStage::Work; c.progress = seg(14, 11); c.chocks_on = c.progress < 0.5f; c.placing = false; }
    else if (t_left > 7.0f) { c.stage = ChockStage::Away; c.progress = seg(11, 7); c.chocks_on = false; c.placing = false; }
    else { c.stage = ChockStage::Idle; c.progress = 0; c.chocks_on = false; c.placing = false; }
    return c;
}

std::vector<Vec2> plan_route(const TaxiNet& net, Vec2 from, Vec2 to) {
    if (dist2d(from, to) < 60.0f) return {to};
    int ia = net.nearest_idx(from, false), ib = net.nearest_idx(to, false);
    std::vector<Vec2> out;
    if (ia >= 0 && ib >= 0) {
        std::vector<std::string> path = net.find_path(net.node(ia).id, net.node(ib).id);
        out.reserve(path.size() + 1);
        for (const std::string& id : path) {
            int i = net.find(id); if (i < 0) continue;
            Vec2 p = net.node(i).pos;
            if (out.empty() || dist2d(out.back(), p) > 10.0f) out.push_back(p);
        }
    }
    while (out.size() > 1 && dist2d(from, out[1]) < dist2d(out[0], out[1])) out.erase(out.begin());
    if (out.size() > 80) out.erase(out.begin(), out.end() - 80);
    out.push_back(to);
    return out;
}

void GroundOps::init_for_airport(const AirportDef& ap, Rng& rng) {
    vehicles.clear(); jetbridges.clear(); people.clear(); bags_rescued_delta = 0; pushback_done.clear();
    uint32_t vid = 1;
    std::vector<const TaxiNodeDef*> gates;
    for (const TaxiNodeDef& n : ap.taxi_nodes) if (is_ground_stand(n.kind)) gates.push_back(&n);

    for (const TaxiNodeDef* g : gates) {
        if (g->kind == TaxiNodeKind::Gate) {
            Jetbridge jb; jb.gate_id = g->id;
            jb.base_pos.x = g->pos.x + std::cos(deg2rad(g->heading_deg)) * 24.0f;
            jb.base_pos.z = g->pos.z + std::sin(deg2rad(g->heading_deg)) * 24.0f;
            jb.heading_deg = std::fmod(g->heading_deg + 270.0f, 360.0f);
            jetbridges.push_back(jb);
        }
    }
    size_t n_gates = std::max<size_t>(gates.size(), 1);
    auto scale = [&](size_t div, size_t lo, size_t hi) { return std::min(std::max(n_gates / div, lo), hi); };
    std::vector<GroundVehicleKind> fleet;
    for (size_t i = 0; i < scale(8, 2, 8); ++i) fleet.push_back(GroundVehicleKind::PushbackTug);
    for (size_t i = 0; i < scale(6, 2, 10); ++i) { fleet.push_back(GroundVehicleKind::BaggageTractor); fleet.push_back(GroundVehicleKind::CargoLoader); }
    for (size_t i = 0; i < scale(10, 1, 5); ++i) fleet.push_back(GroundVehicleKind::FuelTruck);
    fleet.push_back(GroundVehicleKind::ToiletTruck); fleet.push_back(GroundVehicleKind::ToiletTruck); fleet.push_back(GroundVehicleKind::StairTruck);
    fleet.push_back(GroundVehicleKind::PaxBus); fleet.push_back(GroundVehicleKind::PaxBus);
    for (size_t i = 0; i < scale(10, 2, 6); ++i) fleet.push_back(GroundVehicleKind::CrewBuggy);
    fleet.push_back(GroundVehicleKind::DeIceTruck); fleet.push_back(GroundVehicleKind::FireTruck); fleet.push_back(GroundVehicleKind::Ambulance);

    uint32_t pid = 1;
    std::vector<std::pair<uint32_t, int>> hand_slots;
    for (size_t i = 0; i < fleet.size(); ++i) {
        GroundVehicleKind kind = fleet[i];
        const TaxiNodeDef* g = gates.empty() ? nullptr : gates[((i * 7 + i / 3) * n_gates / (fleet.size() * 7 / 2 + 1)) % n_gates];
        Vec2 gp = g ? g->pos : Vec2(); float gh = g ? g->heading_deg : 0.0f;
        float hr = deg2rad(gh); float slot = (float)(i % 5) - 2.0f;
        Vec2 hp; hp.x = gp.x - std::sin(hr) * 62.0f + std::cos(hr) * slot * 5.5f; hp.z = gp.z + std::cos(hr) * 62.0f + std::sin(hr) * slot * 5.5f;
        GroundVehicle v; v.id = vid; v.kind = kind; v.pos.x = hp.x; v.pos.y = 0; v.pos.z = hp.z;
        v.heading_deg = std::fmod(gh + 180.0f + rng.range(-6.0f, 6.0f), 360.0f);
        v.target_pos = hp; v.home_pos = hp; v.state_timer_s = rng.range(2.0f, 9.0f); v.patrol_idx = (uint32_t)(i % n_gates);
        v.work_pos = hp;
        for (Cart& c : v.carts) { c.x = hp.x; c.z = hp.z; c.heading_deg = 0; }
        vehicles.push_back(v);
        if (kind == GroundVehicleKind::BaggageTractor) hand_slots.push_back({vid, 2});
        if (kind == GroundVehicleKind::PushbackTug) hand_slots.push_back({vid, 1});
        ++vid;
    }
    for (const auto& hs : hand_slots) {
        bool is_tug = false;
        for (const auto& v : vehicles) if (v.id == hs.first) is_tug = v.kind == GroundVehicleKind::PushbackTug;
        for (int k = 0; k < hs.second; ++k) {
            GroundPerson p; p.id = pid; p.role = is_tug ? PersonRole::PushbackCrew : PersonRole::BaggageHandler;
            p.walk_phase = (float)k * 3.5f; p.shirt = is_tug ? Rgb{0.95f, 0.45f, 0.08f} : Rgb{0.96f, 0.82f, 0.12f};
            p.owner = hs.first; p.slot = (uint8_t)k; people.push_back(p); ++pid;
        }
    }
    for (size_t i = 0; i < gates.size(); ++i) {
        const TaxiNodeDef* g = gates[i];
        GroundPerson m; m.id = pid; m.role = PersonRole::RampMarshal; m.pos.x = g->pos.x + 18.0f; m.pos.y = 0; m.pos.z = g->pos.z - 12.0f;
        m.target.x = g->pos.x + 22.0f; m.target.z = g->pos.z + 12.0f; m.heading_deg = g->heading_deg; m.walk_phase = (float)i * 0.9f;
        m.shirt = {0.95f, 0.85f, 0.10f}; m.owner = (uint32_t)i + 1; people.push_back(m); ++pid;
        if (g->kind == TaxiNodeKind::RemoteStand) {
            for (int j = 0; j < 4; ++j) {
                GroundPerson p; p.id = pid; p.role = PersonRole::Passenger; p.pos.x = g->pos.x - 25.0f + (float)j * 4.0f; p.pos.y = 0; p.pos.z = g->pos.z + 22.0f;
                p.target.x = g->pos.x - 10.0f; p.target.z = g->pos.z + 6.0f; p.walk_phase = (float)j; p.shirt = {0.22f + (float)j * 0.15f, 0.35f, 0.72f};
                people.push_back(p); ++pid;
            }
        }
    }
    if (ap.icao == "EDDI") {
        for (int i = 0; i < 8; ++i) {
            float rx = -650.0f + (float)i * 180.0f; float rz = (i % 2 == 0) ? -80.0f : 120.0f;
            GroundPerson p; p.id = pid; p.role = (i % 3 == 0) ? PersonRole::KiteFlyer : PersonRole::ParkJogger;
            p.pos.x = rx; p.pos.y = 0; p.pos.z = rz; p.target.x = rx + 180.0f; p.target.z = rz + ((i % 2 == 0) ? 30.0f : -30.0f);
            p.heading_deg = 90.0f; p.walk_phase = (float)i; p.shirt = {0.92f, 0.32f, 0.24f}; p.active = true;
            people.push_back(p); ++pid;
        }
    }
}

void GroundOps::tick(const AirportDef& ap, const TaxiNet& net, const Database* db, const std::vector<Aircraft>& aircraft, bool emergency_active,
                     float deice_speed_mult, float crew_speed_mult, float dt, Rng& rng) {
    std::vector<const TaxiNodeDef*> gates;
    for (const TaxiNodeDef& n : ap.taxi_nodes) if (is_ground_stand(n.kind)) gates.push_back(&n);
    auto tyof = [&](const Aircraft& a) -> const AircraftTypeDef& { return type_info(db, a.aircraft_type); };

    for (Jetbridge& jb : jetbridges) {
        bool occupied = false;
        for (const Aircraft& ac : aircraft)
            if (ac.assigned_gate_id == jb.gate_id && ac.phase == FlightPhase::AtGateTurnaround && ac.turnaround_timer_s > 2.0f) { occupied = true; break; }
        jb.target_extension = occupied ? 1.0f : 0.0f;
        float rate = 0.45f * crew_speed_mult * dt;
        if (jb.extension < jb.target_extension) jb.extension = std::min(jb.extension + rate, jb.target_extension);
        else if (jb.extension > jb.target_extension) jb.extension = std::max(jb.extension - rate, jb.target_extension);
    }

    std::vector<const Aircraft*> parked_ac, deicing_ac; const Aircraft* emergency_ac = nullptr;
    for (const Aircraft& a : aircraft) {
        if (a.phase == FlightPhase::AtGateTurnaround) parked_ac.push_back(&a);
        if (a.phase == FlightPhase::DeIcing) deicing_ac.push_back(&a);
        if (!emergency_ac && a.emergency != EmergencyKind::None && a.pos.y < 60.0f) emergency_ac = &a;
    }

    // ---- dispatch ----
    float crew_v = 9.0f * crew_speed_mult;
    for (GroundVehicle& v : vehicles) {
        if (v.assigned_aircraft_id == 0) continue;
        const Aircraft* a = find_aircraft(aircraft, v.assigned_aircraft_id);
        bool keep;
        if (!a) keep = false;
        else if (v.kind == GroundVehicleKind::PushbackTug)
            keep = a->phase == FlightPhase::Pushback || (a->phase == FlightPhase::AtGateTurnaround && a->turnaround_timer_s < 34.0f);
        else if (v.kind == GroundVehicleKind::FuelTruck) keep = a->phase == FlightPhase::AtGateTurnaround && a->turnaround_timer_s > kFuelReleaseT;
        else keep = a->phase == FlightPhase::AtGateTurnaround;
        bool tug_busy = v.job == VehJob::Coupling || v.job == VehJob::Pushing || v.job == VehJob::Releasing;
        if (!keep && !tug_busy) {
            v.assigned_aircraft_id = 0; v.job = VehJob::Returning;
            v.route = plan_route(net, Vec2{v.pos.x, v.pos.z}, v.home_pos); v.bags = 0;
        }
    }
    for (const Aircraft& ac : aircraft) {
        bool at_gate = ac.phase == FlightPhase::AtGateTurnaround, pushing = ac.phase == FlightPhase::Pushback;
        if (!at_gate && !pushing) continue;
        bool remote = false;
        { int gi = net.find(ac.assigned_gate_id); remote = gi >= 0 && net.node(gi).kind == TaxiNodeKind::RemoteStand; }
        std::vector<GroundVehicleKind> needs;
        if (at_gate) {
            needs.push_back(GroundVehicleKind::BaggageTractor); needs.push_back(GroundVehicleKind::CargoLoader);
            if (ac.turnaround_timer_s > kFuelReleaseT + 6.0f) needs.push_back(GroundVehicleKind::FuelTruck);
            if (ac.turnaround_timer_s > 14.0f) needs.push_back(GroundVehicleKind::ToiletTruck);
            if (remote) { needs.push_back(GroundVehicleKind::StairTruck); needs.push_back(GroundVehicleKind::PaxBus); }
        }
        if (pushing || (at_gate && ac.turnaround_timer_s < 30.0f)) needs.push_back(GroundVehicleKind::PushbackTug);
        for (GroundVehicleKind kind : needs) {
            bool have = false;
            for (const auto& v : vehicles) if (v.kind == kind && v.assigned_aircraft_id == ac.id) { have = true; break; }
            if (have) continue;
            Vec2 spot; float hdg = 0; work_spot(ac, tyof(ac), kind, spot, hdg);
            GroundVehicle* best = nullptr; float bd = 0;
            for (auto& v : vehicles) {
                if (v.kind != kind || v.assigned_aircraft_id != 0 || !(v.job == VehJob::Idle || v.job == VehJob::Returning)) continue;
                float d = dist2d(Vec2{v.pos.x, v.pos.z}, spot);
                if (!best || d < bd) { best = &v; bd = d; }
            }
            if (best) {
                GroundVehicle& v = *best;
                v.assigned_aircraft_id = ac.id; v.work_pos = spot; v.work_hdg = hdg;
                v.route = plan_route(net, Vec2{v.pos.x, v.pos.z}, spot);
                v.job = VehJob::Going; v.beacon_on = true; v.state_timer_s = 0; v.dwell_s = 0;
                if (kind == GroundVehicleKind::BaggageTractor) { v.unloading = bag_unloading(ac.turnaround_timer_s); v.bags = v.unloading ? 0 : bag_cap(tyof(ac).length_m); }
            }
        }
    }
    for (auto it = pushback_done.begin(); it != pushback_done.end();) {
        if (!find_aircraft(aircraft, *it)) it = pushback_done.erase(it); else ++it;
    }

    for (GroundVehicle& v : vehicles) {
        v.active_spray = false;
        const Aircraft* asg = find_aircraft(aircraft, v.assigned_aircraft_id);
        switch (v.kind) {
            case GroundVehicleKind::DeIceTruck:
                if (!deicing_ac.empty()) {
                    const Aircraft* ac = deicing_ac.front();
                    v.target_pos = Vec2{ac->pos.x + 18.0f, ac->pos.z + 12.0f}; v.beacon_on = true;
                    drive_vehicle_towards(v, 11.0f * deice_speed_mult, dt);
                    if (dist2d(Vec2{v.pos.x, v.pos.z}, v.target_pos) < 28.0f) { v.active_spray = true; v.lift_height_m = std::min(v.lift_height_m + 3.0f * dt, 8.5f); }
                } else {
                    v.lift_height_m = std::max(v.lift_height_m - 3.0f * dt, 0.0f); v.target_pos = v.home_pos; drive_vehicle_towards(v, 8.0f, dt);
                }
                break;
            case GroundVehicleKind::FireTruck: case GroundVehicleKind::Ambulance:
                if (emergency_active || emergency_ac) {
                    v.beacon_on = true;
                    if (emergency_ac) v.target_pos = Vec2{emergency_ac->pos.x + 35.0f, emergency_ac->pos.z + 35.0f};
                    else if (!ap.runways.empty()) v.target_pos = Vec2{ap.runways[0].center.x + 50.0f, ap.runways[0].center.z + 50.0f};
                    drive_vehicle_towards(v, 22.0f, dt);
                } else { v.beacon_on = false; v.target_pos = v.home_pos; drive_vehicle_towards(v, 10.0f, dt); }
                break;
            case GroundVehicleKind::AirportShuttle: break;
            case GroundVehicleKind::CrewBuggy:
                if (v.job == VehJob::Idle || v.job == VehJob::Returning) {
                    v.state_timer_s -= dt; v.speed_mps = 0;
                    if (v.state_timer_s <= 0.0f && !gates.empty()) {
                        const TaxiNodeDef* g = gates[rng.index(gates.size())];
                        float hr = deg2rad(g->heading_deg);
                        Vec2 tgt{g->pos.x - std::sin(hr) * 26.0f + std::cos(hr) * 9.0f, g->pos.z + std::cos(hr) * 26.0f + std::sin(hr) * 9.0f};
                        v.route = plan_route(net, Vec2{v.pos.x, v.pos.z}, tgt); v.work_pos = tgt; v.job = VehJob::Going; v.beacon_on = false;
                    }
                } else if (v.job == VehJob::Going) {
                    if (follow_route(v, 6.5f * crew_speed_mult, dt)) { v.job = VehJob::Working; v.state_timer_s = rng.range(5.0f, 13.0f); }
                } else {
                    v.speed_mps = 0; v.state_timer_s -= dt;
                    if (v.state_timer_s <= 0.0f) { v.job = VehJob::Idle; v.state_timer_s = rng.range(0.5f, 4.0f); }
                }
                break;
            case GroundVehicleKind::PushbackTug: {
                auto nose_of = [&](const Aircraft& a) { Vec2 f = unit_fwd(a.heading_deg); float d = tyof(a).length_m * 0.5f + 3.6f; return Vec2{a.pos.x + f.x * d, a.pos.z + f.z * d}; };
                if (v.job == VehJob::Going && asg) {
                    v.work_pos = nose_of(*asg); v.work_hdg = std::fmod(asg->heading_deg + 180.0f, 360.0f);
                    if (follow_route(v, crew_v, dt)) v.job = VehJob::Working;
                } else if (v.job == VehJob::Working && asg) {
                    v.heading_deg = lerp_angle_deg(v.heading_deg, v.work_hdg, dt * 3.0f); v.speed_mps = 0;
                    if (asg->phase == FlightPhase::Pushback && dist2d(Vec2{v.pos.x, v.pos.z}, nose_of(*asg)) < 5.0f) { v.job = VehJob::Coupling; v.state_timer_s = 4.0f; }
                } else if (v.job == VehJob::Coupling && asg) {
                    Vec2 n = nose_of(*asg);
                    float k = std::min(dt * 1.5f, 1.0f);
                    v.pos.x += (n.x - v.pos.x) * k; v.pos.z += (n.z - v.pos.z) * k;
                    v.heading_deg = lerp_angle_deg(v.heading_deg, std::fmod(asg->heading_deg + 180.0f, 360.0f), dt * 4.0f);
                    v.state_timer_s -= dt * crew_speed_mult;
                    if (v.state_timer_s <= 0.0f) { v.job = VehJob::Pushing; v.work_pos = Vec2{asg->pos.x, asg->pos.z}; }
                } else if (v.job == VehJob::Pushing && asg) {
                    Vec2 n = nose_of(*asg); v.pos.x = n.x; v.pos.z = n.z; v.heading_deg = std::fmod(asg->heading_deg + 180.0f, 360.0f);
                    float d = dist2d(Vec2{asg->pos.x, asg->pos.z}, v.work_pos);
                    v.speed_mps = push_speed(d);
                    if (d >= kPushDistanceM) { v.job = VehJob::Releasing; v.state_timer_s = 3.5f; v.speed_mps = 0; }
                } else if (v.job == VehJob::Releasing) {
                    v.speed_mps = 0; v.state_timer_s -= dt * crew_speed_mult;
                    if (v.state_timer_s <= 0.0f) {
                        if (v.assigned_aircraft_id != 0) pushback_done.insert(v.assigned_aircraft_id);
                        v.assigned_aircraft_id = 0; v.job = VehJob::Returning;
                        v.route = plan_route(net, Vec2{v.pos.x, v.pos.z}, v.home_pos);
                    }
                } else if (v.job == VehJob::Returning) {
                    if (follow_route(v, 8.5f, dt)) { v.job = VehJob::Idle; v.beacon_on = false; }
                } else if (v.job == VehJob::Going || v.job == VehJob::Working || v.job == VehJob::Coupling || v.job == VehJob::Pushing) {
                    v.job = VehJob::Returning; v.assigned_aircraft_id = 0; v.route = plan_route(net, Vec2{v.pos.x, v.pos.z}, v.home_pos);
                } else v.speed_mps = 0;
                break;
            }
            default: {
                if (v.job == VehJob::Going) {
                    if (follow_route(v, crew_v, dt)) { v.job = VehJob::Working; v.dwell_s = 0; }
                } else if (v.job == VehJob::Working) {
                    v.speed_mps = 0; v.dwell_s += dt * crew_speed_mult;
                    if (v.kind == GroundVehicleKind::BaggageTractor && asg) {
                        if (v.unloading && !bag_unloading(asg->turnaround_timer_s)) { v.unloading = false; v.bags = bag_cap(tyof(*asg).length_m); }
                    }
                    v.heading_deg = lerp_angle_deg(v.heading_deg, v.work_hdg, dt * 2.5f);
                    if (v.kind == GroundVehicleKind::CargoLoader || v.kind == GroundVehicleKind::StairTruck) {
                        float mx = v.kind == GroundVehicleKind::CargoLoader ? 2.9f : 3.2f;
                        v.lift_height_m = std::min(v.lift_height_m + 1.4f * dt, mx);
                    }
                    if (v.kind == GroundVehicleKind::BaggageTractor && v.bags == 0 && !v.unloading) v.state_timer_s += dt;
                } else if (v.job == VehJob::Returning) {
                    v.lift_height_m = std::max(v.lift_height_m - 1.6f * dt, 0.0f);
                    if (follow_route(v, 7.5f, dt)) { v.job = VehJob::Idle; v.beacon_on = false; }
                } else { v.speed_mps = 0; v.lift_height_m = std::max(v.lift_height_m - 1.6f * dt, 0.0f); }
                if (v.kind == GroundVehicleKind::BaggageTractor) {
                    Vec2 lead{v.pos.x, v.pos.z};
                    for (Cart& c : v.carts) {
                        float dx = lead.x - c.x, dz = lead.z - c.z; float d = std::max(std::sqrt(dx * dx + dz * dz), 0.001f);
                        const float hitch = 3.9f;
                        c.x = lead.x - dx / d * hitch; c.z = lead.z - dz / d * hitch;
                        c.heading_deg = rad2deg(std::atan2(dx, -dz));
                        lead = Vec2{c.x, c.z};
                    }
                }
                break;
            }
        }
    }

    // ---- people ----
    std::vector<GroundVehicle> snapshot = vehicles;
    auto snap_find = [&](uint32_t id) -> const GroundVehicle* { return find_vehicle(snapshot, id); };
    for (GroundPerson& p : people) {
        if (p.role == PersonRole::BaggageHandler) {
            const GroundVehicle* tr = snap_find(p.owner); if (!tr) continue;
            const GroundVehicle* loader = nullptr;
            if (tr->assigned_aircraft_id != 0)
                for (const auto& v : snapshot) if (v.kind == GroundVehicleKind::CargoLoader && v.assigned_aircraft_id == tr->assigned_aircraft_id && v.job == VehJob::Working) { loader = &v; break; }
            const Aircraft* ac = find_aircraft(aircraft, tr->assigned_aircraft_id);
            bool unl = tr->unloading;
            uint32_t cap = ac ? bag_cap(tyof(*ac).length_m) : 22u;
            bool working = tr->job == VehJob::Working && loader && (unl ? tr->bags < cap : tr->bags > 0);
            p.active = working;
            if (!working) { p.carrying = false; continue; }
            const GroundVehicle& l = *loader;
            p.walk_phase += dt * crew_speed_mult;
            float u = bag_u(p.walk_phase, p.slot);
            Vec2 foot = bag_foot_at(Vec2{l.pos.x, l.pos.z}, l.heading_deg);
            const Cart& cart = tr->carts[0];
            Vec2 rg = unit_rgt(tr->heading_deg);
            Vec2 cart_pt{cart.x + rg.x * -1.6f, cart.z + rg.z * -1.6f};
            Vec2 a = unl ? foot : cart_pt, b = unl ? cart_pt : foot;
            BagStage stage; float sub; bag_stage(u, stage, sub);
            Vec2 from, to; float s;
            switch (stage) {
                case BagStage::Pick: from = a; to = a; s = 0; break;
                case BagStage::Carry: from = a; to = b; s = sub; break;
                case BagStage::Place: from = b; to = b; s = 1; break;
                default: from = b; to = a; s = sub; break;
            }
            float se = s * s * (3.0f - 2.0f * s);
            p.pos.x = from.x + (to.x - from.x) * se; p.pos.z = from.z + (to.z - from.z) * se;
            p.carrying = bag_carrying(u);
            bool moving = stage == BagStage::Carry || stage == BagStage::Return;
            if (moving) p.heading_deg = heading_to(from, to);
            else {
                Vec2 face = stage == BagStage::Place ? b : a;
                Vec2 tgt = (std::fabs(face.x - foot.x) < 0.01f && std::fabs(face.z - foot.z) < 0.01f) ? Vec2{l.pos.x, l.pos.z} : Vec2{tr->carts[0].x, tr->carts[0].z};
                p.heading_deg = heading_to(Vec2{p.pos.x, p.pos.z}, tgt);
            }
            p.target = to;
            if (u > 0.58f && u < 0.58f + dt * crew_speed_mult / kBagCycleS * 1.5f + 0.0001f) {
                for (auto& tv : vehicles) if (tv.id == p.owner) { tv.bags = unl ? std::min(tv.bags + 1, cap) : (tv.bags > 0 ? tv.bags - 1 : 0); break; }
            }
        } else if (p.role == PersonRole::PushbackCrew) {
            const GroundVehicle* tug = snap_find(p.owner); if (!tug) continue;
            bool on = tug->job == VehJob::Coupling || tug->job == VehJob::Pushing || tug->job == VehJob::Releasing;
            p.active = on;
            if (on) {
                Vec2 r = unit_rgt(tug->heading_deg), f = unit_fwd(tug->heading_deg);
                p.pos.x = tug->pos.x + r.x * 3.4f + f.x * 1.5f; p.pos.z = tug->pos.z + r.z * 3.4f + f.z * 1.5f;
                p.heading_deg = tug->heading_deg; p.walk_phase += std::max(tug->speed_mps, 0.3f) * dt * 2.8f;
            }
        }
    }
    bool remote_busy = false;
    for (const Aircraft* a : parked_ac) { int gi = net.find(a->assigned_gate_id); if (gi >= 0 && net.node(gi).kind == TaxiNodeKind::RemoteStand) { remote_busy = true; break; } }
    for (GroundPerson& p : people) {
        switch (p.role) {
            case PersonRole::Passenger: p.active = remote_busy; if (p.active) step_person(p, 2.2f, dt, rng); break;
            case PersonRole::RampMarshal: {
                const TaxiNodeDef* g = (p.owner >= 1 && p.owner - 1 < gates.size()) ? gates[p.owner - 1] : nullptr;
                p.active = false;
                if (g) for (const Aircraft* a : parked_ac) if (a->assigned_gate_id == g->id) { p.active = true; break; }
                p.walk_phase += dt * 4.5f; break;
            }
            case PersonRole::ParkJogger: case PersonRole::KiteFlyer: {
                bool danger = false;
                for (const Aircraft& ac : aircraft) if (dist2d(Vec2{ac.pos.x, ac.pos.z}, Vec2{p.pos.x, p.pos.z}) < 380.0f && ac.pos.y < 80.0f) { danger = true; break; }
                float speed = danger ? 6.5f : (p.role == PersonRole::ParkJogger ? 3.2f : 1.1f);
                if (danger) { p.target = Vec2{p.pos.x, p.pos.z >= 0.0f ? 420.0f : -420.0f}; }
                step_person(p, speed, dt, rng);
                if (dist2d(Vec2{p.pos.x, p.pos.z}, p.target) < 8.0f) p.target = Vec2{rng.range(-850.0f, 850.0f), rng.range(-160.0f, 180.0f)};
                break;
            }
            default: break;
        }
    }
}

} // namespace dfl
