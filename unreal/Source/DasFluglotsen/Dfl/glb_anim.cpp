#include "Dfl/glb_anim.h"
#include "Dfl/json.h"
#include <cmath>
#include <cstdlib>
#include <cstring>

namespace dfl {

namespace {
constexpr float kDeg2Rad = 0.017453292519943295f;
float clampf(float x, float lo, float hi) { return x < lo ? lo : (x > hi ? hi : x); }
float sstep(float a, float b, float x) { const float t = clampf((x - a) / (b - a), 0.f, 1.f); return t * t * (3.f - 2.f * t); }
float fractf(float x) { return x - std::floor(x); }
bool starts_with(const std::string& s, const char* p) { return s.compare(0, std::strlen(p), p) == 0; }
} // namespace

// ---------------------------------------------------------------------------------------------------------------------
//  math
// ---------------------------------------------------------------------------------------------------------------------
Mat4 Mat4::translation(float x, float y, float z) { Mat4 r; r.m[12] = x; r.m[13] = y; r.m[14] = z; return r; }
Mat4 Mat4::scaling(float x, float y, float z) { Mat4 r; r.m[0] = x; r.m[5] = y; r.m[10] = z; return r; }

Quat quat_normalized(const Quat& q) {
    const float l = std::sqrt(q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w);
    if (l < 1e-12f) return Quat();
    return Quat{q.x / l, q.y / l, q.z / l, q.w / l};
}
Quat quat_mul(const Quat& a, const Quat& b) {
    return Quat{a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
                a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
                a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
                a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z};
}
Quat quat_axis_angle(const float axis[3], float angle) {
    const float l = std::sqrt(axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]);
    if (l < 1e-12f) return Quat();
    const float s = std::sin(angle * 0.5f) / l;
    return Quat{axis[0] * s, axis[1] * s, axis[2] * s, std::cos(angle * 0.5f)};
}
void quat_rotate(const Quat& q, const float v[3], float out[3]) {
    // v' = v + 2w (u x v) + 2 u x (u x v)
    const float ux = q.x, uy = q.y, uz = q.z;
    const float cx = uy * v[2] - uz * v[1], cy = uz * v[0] - ux * v[2], cz = ux * v[1] - uy * v[0];
    const float dx = uy * cz - uz * cy, dy = uz * cx - ux * cz, dz = ux * cy - uy * cx;
    out[0] = v[0] + 2.f * (q.w * cx + dx);
    out[1] = v[1] + 2.f * (q.w * cy + dy);
    out[2] = v[2] + 2.f * (q.w * cz + dz);
}

Mat4 Mat4::from_quat(const Quat& q) {
    Mat4 r;
    const float x = q.x, y = q.y, z = q.z, w = q.w;
    r.m[0] = 1 - 2 * (y * y + z * z); r.m[1] = 2 * (x * y + z * w);     r.m[2] = 2 * (x * z - y * w);
    r.m[4] = 2 * (x * y - z * w);     r.m[5] = 1 - 2 * (x * x + z * z); r.m[6] = 2 * (y * z + x * w);
    r.m[8] = 2 * (x * z + y * w);     r.m[9] = 2 * (y * z - x * w);     r.m[10] = 1 - 2 * (x * x + y * y);
    return r;
}
Mat4 Mat4::axis_angle(const float axis[3], float angle) { return from_quat(quat_axis_angle(axis, angle)); }

Mat4 Mat4::operator*(const Mat4& o) const {
    Mat4 r;
    for (int c = 0; c < 4; ++c)
        for (int row = 0; row < 4; ++row) {
            float s = 0;
            for (int k = 0; k < 4; ++k) s += m[k * 4 + row] * o.m[c * 4 + k];
            r.m[c * 4 + row] = s;
        }
    return r;
}
void Mat4::transform_point(const float in[3], float out[3]) const {
    const float x = in[0], y = in[1], z = in[2];
    out[0] = m[0] * x + m[4] * y + m[8] * z + m[12];
    out[1] = m[1] * x + m[5] * y + m[9] * z + m[13];
    out[2] = m[2] * x + m[6] * y + m[10] * z + m[14];
}
void Mat4::transform_dir(const float in[3], float out[3]) const {
    const float x = in[0], y = in[1], z = in[2];
    out[0] = m[0] * x + m[4] * y + m[8] * z;
    out[1] = m[1] * x + m[5] * y + m[9] * z;
    out[2] = m[2] * x + m[6] * y + m[10] * z;
}
bool Mat4::is_identity(float eps) const {
    for (int i = 0; i < 16; ++i) if (std::fabs(m[i] - ((i % 5 == 0) ? 1.f : 0.f)) > eps) return false;
    return true;
}
Quat Mat4::to_quat() const {
    // normalise the basis columns so a uniform/non-uniform scale does not leak into the rotation
    float c[3][3];
    for (int i = 0; i < 3; ++i) {
        const float l = std::sqrt(m[i * 4] * m[i * 4] + m[i * 4 + 1] * m[i * 4 + 1] + m[i * 4 + 2] * m[i * 4 + 2]);
        const float s = l > 1e-12f ? 1.f / l : 1.f;
        for (int k = 0; k < 3; ++k) c[i][k] = m[i * 4 + k] * s;
    }
    // r[row][col] = c[col][row]
    const float r00 = c[0][0], r10 = c[0][1], r20 = c[0][2], r01 = c[1][0], r11 = c[1][1], r21 = c[1][2], r02 = c[2][0], r12 = c[2][1], r22 = c[2][2];
    Quat q;
    const float tr = r00 + r11 + r22;
    if (tr > 0) { const float s = std::sqrt(tr + 1.f) * 2.f; q.w = 0.25f * s; q.x = (r21 - r12) / s; q.y = (r02 - r20) / s; q.z = (r10 - r01) / s; }
    else if (r00 > r11 && r00 > r22) { const float s = std::sqrt(1.f + r00 - r11 - r22) * 2.f; q.w = (r21 - r12) / s; q.x = 0.25f * s; q.y = (r01 + r10) / s; q.z = (r02 + r20) / s; }
    else if (r11 > r22) { const float s = std::sqrt(1.f + r11 - r00 - r22) * 2.f; q.w = (r02 - r20) / s; q.x = (r01 + r10) / s; q.y = 0.25f * s; q.z = (r12 + r21) / s; }
    else { const float s = std::sqrt(1.f + r22 - r00 - r11) * 2.f; q.w = (r10 - r01) / s; q.x = (r02 + r20) / s; q.y = (r12 + r21) / s; q.z = 0.25f * s; }
    return quat_normalized(q);
}

Quat make_rotation(float heading_deg, float pitch_deg, float bank_deg) {
    const float ay[3] = {0, 1, 0}, ax[3] = {1, 0, 0}, az[3] = {0, 0, 1};
    return quat_mul(quat_mul(quat_axis_angle(ay, -heading_deg * kDeg2Rad), quat_axis_angle(ax, pitch_deg * kDeg2Rad)), quat_axis_angle(az, -bank_deg * kDeg2Rad));
}
Mat4 make_transform(const Vec3& pos, float heading_deg, float pitch_deg, float bank_deg, const Vec3& scale) {
    Mat4 r = Mat4::from_quat(make_rotation(heading_deg, pitch_deg, bank_deg));
    for (int i = 0; i < 3; ++i) { r.m[i] *= scale.x; r.m[4 + i] *= scale.y; r.m[8 + i] *= scale.z; }
    r.m[12] = pos.x; r.m[13] = pos.y; r.m[14] = pos.z;
    return r;
}

Quat quat_to_unreal(const Quat& q) { return Quat{-q.x, -q.z, -q.y, q.w}; }
UeTransform to_unreal_transform(const Mat4& r) {
    const Quat q = quat_to_unreal(r.to_quat());
    UeTransform t;
    t.qx = q.x; t.qy = q.y; t.qz = q.z; t.qw = q.w;
    t.tx = r.m[12] * 100.f; t.ty = r.m[14] * 100.f; t.tz = r.m[13] * 100.f;
    return t;
}

// ---------------------------------------------------------------------------------------------------------------------
//  animation tags
// ---------------------------------------------------------------------------------------------------------------------
const char* const kJointNames[kJointCount] = {"legl", "legr", "kneel", "kneer", "arml", "armr", "elbl", "elbr", "abdl", "abdr", "head", "torso", "steer"};

bool parse_anim_link(const std::string& tag, AnimLink& out) {
    if (!starts_with(tag, "g:")) return false;
    std::vector<std::string> f;
    size_t i = 2;
    while (true) {
        const size_t j = tag.find(',', i);
        if (j == std::string::npos) { f.push_back(tag.substr(i)); break; }
        f.push_back(tag.substr(i, j - i));
        i = j + 1;
    }
    if (f.size() < 8) return false;
    AnimLink a;
    const std::string& c = f[0];
    if (c == "gear") a.ch = Ch::Gear; else if (c == "gdoor") a.ch = Ch::GDoor; else if (c == "flap") a.ch = Ch::Flap;
    else if (c == "slat") a.ch = Ch::Slat; else if (c == "roll") a.ch = Ch::Roll; else if (c == "pitch") a.ch = Ch::Pitch;
    else if (c == "yaw") a.ch = Ch::Yaw; else if (c == "spoiler") a.ch = Ch::Spoiler; else if (c == "spin") a.ch = Ch::Spin;
    else {
        int ji = -1;
        for (int k = 0; k < kJointCount; ++k) if (c == kJointNames[k]) { ji = k; break; }
        if (ji < 0) return false;
        a.ch = Ch::Joint; a.joint = ji;
    }
    auto n = [&](size_t k) { return static_cast<float>(std::atof(f[k].c_str())); };   // Rust: parse failure -> 0
    a.k = n(1);
    for (int k = 0; k < 3; ++k) { a.pivot[k] = n(2 + static_cast<size_t>(k)); a.axis[k] = n(5 + static_cast<size_t>(k)); }
    out = a;
    return true;
}

std::vector<AnimLink> parse_anim_chain(const std::string& name) {
    std::vector<AnimLink> out;
    size_t i = 0;
    while (i <= name.size()) {
        size_t j = name.find('+', i);
        if (j == std::string::npos) j = name.size();
        AnimLink a;
        if (parse_anim_link(name.substr(i, j - i), a)) out.push_back(a);
        i = j + 1;
    }
    return out;
}

Mat4 link_matrix(const AnimLink& a, float angle) {
    return Mat4::translation(a.pivot[0], a.pivot[1], a.pivot[2]) * Mat4::axis_angle(a.axis, angle) * Mat4::translation(-a.pivot[0], -a.pivot[1], -a.pivot[2]);
}

// ---------------------------------------------------------------------------------------------------------------------
//  aircraft pose
// ---------------------------------------------------------------------------------------------------------------------
AircraftPose pose_for_aircraft(const Aircraft& ac, float time_s) {
    const float alt = ac.pos.y;
    const FlightPhase p = ac.phase;
    const bool airborne_up = p == FlightPhase::Climbout || p == FlightPhase::GoAround || p == FlightPhase::Departed || p == FlightPhase::TakeoffRoll;
    AircraftPose o;
    o.gear = ac.gear_down ? 1.f : (airborne_up ? 1.f - sstep(3.f, 45.f, alt) : 0.f);
    float flap = 0;
    switch (p) {
        case FlightPhase::InboundApproach: flap = 0.35f; break;
        case FlightPhase::FinalApproach: flap = 0.9f; break;
        case FlightPhase::LandingRollout: flap = ac.speed_kts > 50.f ? 1.f : 0.f; break;
        case FlightPhase::TakeoffRoll: case FlightPhase::LineUpAndWait: flap = 0.45f; break;
        case FlightPhase::Climbout: case FlightPhase::GoAround: flap = 0.45f * (1.f - sstep(60.f, 320.f, alt)); break;
        default: flap = 0; break;
    }
    o.flap = flap;
    o.spoiler = p == FlightPhase::LandingRollout ? sstep(45.f, 85.f, ac.speed_kts) : 0.f;
    float rate = 38.f;
    switch (p) {
        case FlightPhase::AtGateTurnaround: rate = 0.f; break;
        case FlightPhase::Pushback: rate = 3.f; break;
        case FlightPhase::TaxiToGate: case FlightPhase::TaxiToDeIce: case FlightPhase::TaxiToRunway: case FlightPhase::HoldShort:
        case FlightPhase::DeIcing: case FlightPhase::LineUpAndWait: rate = 9.f; break;
        default: break;
    }
    o.slat = std::fmin(flap * 1.8f, 1.f);
    o.roll = clampf(ac.bank_deg / 30.f, -1.f, 1.f);
    o.pitch = clampf(ac.pitch_deg / 15.f, -1.f, 1.f);
    o.yaw = 0;
    o.spin = time_s * rate + static_cast<float>(ac.id) * 1.7f;
    return o;
}

float aircraft_channel_value(Ch ch, const AircraftPose& pose) {
    switch (ch) {
        case Ch::Gear: return pose.gear;
        case Ch::GDoor: return pose.gear * (1.f - pose.gear) * 4.f;
        case Ch::Flap: return pose.flap;
        case Ch::Slat: return pose.slat;
        case Ch::Roll: return pose.roll;
        case Ch::Pitch: return pose.pitch;
        case Ch::Yaw: return pose.yaw;
        case Ch::Spoiler: return pose.spoiler;
        case Ch::Spin: return pose.spin;
        case Ch::Joint: return 0.f;
    }
    return 0.f;
}
float aircraft_link_angle(const AnimLink& a, const AircraftPose& pose) {
    if (a.ch == Ch::Gear) return a.k * (1.f - pose.gear);
    return a.k * aircraft_channel_value(a.ch, pose);
}
bool aircraft_part_matrix(const std::vector<AnimLink>& chain, const AircraftPose& pose, Mat4& out) {
    out = Mat4();
    for (const AnimLink& a : chain) {
        if (a.ch == Ch::Gear && pose.gear < 0.02f) return false;                       // fully stowed
        if (a.ch == Ch::GDoor && aircraft_channel_value(Ch::GDoor, pose) < 0.01f) return false;   // closed doors are flush
        out = out * link_matrix(a, aircraft_link_angle(a, pose));
    }
    return true;
}

Mat4 joint_chain_matrix(const std::vector<AnimLink>& chain, const float j[kJointCount]) {
    Mat4 m;
    for (const AnimLink& a : chain) {
        if (a.ch != Ch::Joint || a.joint < 0) continue;
        const float ang = a.k * j[a.joint];
        if (std::fabs(ang) < 1e-5f) continue;
        m = m * link_matrix(a, ang);
    }
    return m;
}

// ---------------------------------------------------------------------------------------------------------------------
//  figure rig
// ---------------------------------------------------------------------------------------------------------------------
namespace {
constexpr float kHipY = 0.93f, kL1 = 0.27f, kL2 = 0.28f;
}
Rig Rig::stand(float t, float seed) {
    Rig r;
    r.j[J_ARML] = 0.05f + 0.02f * std::sin(t * 1.1f + seed);
    r.j[J_ARMR] = 0.05f + 0.02f * std::sin(t * 1.3f + seed + 1.f);
    r.j[J_ELBL] = 0.22f; r.j[J_ELBR] = 0.22f;
    r.j[J_ABDL] = 0.07f; r.j[J_ABDR] = 0.07f;
    r.j[J_HEAD] = 0.45f * std::sin(t * 0.45f + seed) * std::sin(t * 0.17f + seed * 2.f);
    r.dy = 0.004f * std::sin(t * 1.5f + seed);
    return r;
}
Rig Rig::walk(float phase, float amp) {
    Rig r;
    const float a = std::sin(phase), c = std::cos(phase);
    r.j[J_LEGL] = 0.52f * a * amp;
    r.j[J_LEGR] = -0.52f * a * amp;
    r.j[J_KNEEL] = (0.08f + 0.95f * std::fmax(c, 0.f)) * amp;
    r.j[J_KNEER] = (0.08f + 0.95f * std::fmax(-c, 0.f)) * amp;
    r.j[J_ARML] = -0.55f * a * amp;
    r.j[J_ARMR] = 0.55f * a * amp;
    r.j[J_ELBL] = 0.25f + 0.35f * std::fmax(-a, 0.f) * amp;
    r.j[J_ELBR] = 0.25f + 0.35f * std::fmax(a, 0.f) * amp;
    r.j[J_ABDL] = 0.06f; r.j[J_ABDR] = 0.06f;
    r.j[J_TORSO] = 0.06f * amp;
    r.dy = -0.015f - 0.03f * std::fabs(std::cos(phase * 2.f)) * amp + 0.02f;
    return r;
}
void Rig::crouch(float depth) {
    const float a = 1.25f * depth, b = 2.3f * depth;
    j[J_LEGL] = a; j[J_LEGR] = a * 0.8f; j[J_KNEEL] = b; j[J_KNEER] = b * 0.9f;
    const float hip = 0.10f + 0.43f * std::cos(a) + 0.40f * std::cos(a - b);
    dy = hip - kHipY;
    j[J_TORSO] += 0.35f * depth;
}
void Rig::sit() { j[J_LEGL] = 1.42f; j[J_LEGR] = 1.46f; j[J_KNEEL] = 1.32f; j[J_KNEER] = 1.36f; }
void Rig::reach(int side, float tx, float ty, float tz) {
    const float lean = j[J_TORSO];
    const float shx = static_cast<float>(side) * 0.2f, shy = kHipY + dy + 0.49f * std::cos(lean), shz = -0.49f * std::sin(lean);
    const float rx = tx - shx, ry = ty - shy, rz = tz - shz;
    const float c = std::cos(lean), s = std::sin(lean);
    const float dyy = ry * c - rz * s;
    const float dz = ry * s + rz * c;
    const float dx = rx;
    const float d = clampf(std::sqrt(dyy * dyy + dz * dz), 0.12f, kL1 + kL2 - 0.012f);
    const float phi = std::atan2(-dz, -dyy);
    const float cosg = clampf((kL1 * kL1 + d * d - kL2 * kL2) / (2.f * kL1 * d), -1.f, 1.f);
    const float th_s = phi - std::acos(cosg);
    const float ey = -kL1 * std::cos(th_s), ez = -kL1 * std::sin(th_s);
    const float a2 = std::atan2(-(dz - ez), -(dyy - ey));
    const int ia = side < 0 ? J_ARML : J_ARMR, ie = side < 0 ? J_ELBL : J_ELBR, ib = side < 0 ? J_ABDL : J_ABDR;
    j[ia] = th_s;
    j[ie] = std::fmax(a2 - th_s, 0.f);
    j[ib] = clampf(dx * static_cast<float>(side) / std::fmax(d, 0.2f), -0.5f, 0.9f);
}

// ---------------------------------------------------------------------------------------------------------------------
//  meta + lights
// ---------------------------------------------------------------------------------------------------------------------
namespace {
void jv3(const Json* j, float out[3]) {
    if (!j || j->type != Json::Type::Array) return;
    for (size_t i = 0; i < 3 && i < j->a.size(); ++i) out[i] = static_cast<float>(j->a[i].n);
}
}
bool ModelMetaTable::parse(const std::string& text, std::string* error) {
    entries.clear();
    Json root;
    if (!JsonParser::parse(text, root) || root.type != Json::Type::Object) { if (error) *error = "models.json does not parse"; return false; }
    for (const auto& kv : root.o) {
        if (kv.second.type != Json::Type::Object) continue;
        const Json& j = kv.second;
        ModelMeta m;
        m.present = true;
        jv3(j.get("tip"), m.tip); jv3(j.get("nose"), m.nose); jv3(j.get("tail"), m.tail);
        jv3(j.get("beacon_top"), m.beacon_top); jv3(j.get("beacon_bottom"), m.beacon_bottom);
        m.height = static_cast<float>(j.num("height", 5.0));
        m.axis = static_cast<float>(j.num("axis", 3.0));
        for (const Json& e : j.arr("engines")) { float v[3] = {0, 0, 0}; jv3(&e, v); m.engines.push_back(Vec3{v[0], v[1], v[2]}); }
        entries.emplace_back(kv.first, m);
    }
    return true;
}
const ModelMeta* ModelMetaTable::find(const std::string& model) const {
    for (const auto& e : entries) if (e.first == model) return &e.second;
    return nullptr;
}

std::vector<AcLightPoint> aircraft_light_points(const ModelMeta* meta, float len, float span) {
    std::vector<AcLightPoint> v;
    const float diam = aircraft_diameter(len);
    auto add = [&](AcLight k, float x, float y, float z) { AcLightPoint p; p.kind = k; p.pos[0] = x; p.pos[1] = y; p.pos[2] = z; v.push_back(p); };
    if (meta && meta->present) {
        add(AcLight::NavLeft, -meta->tip[0], meta->tip[1], meta->tip[2]);
        add(AcLight::NavRight, meta->tip[0], meta->tip[1], meta->tip[2]);
        add(AcLight::Tail, meta->tail[0], meta->tail[1], meta->tail[2]);
        add(AcLight::BeaconTop, meta->beacon_top[0], meta->beacon_top[1], meta->beacon_top[2]);
        add(AcLight::BeaconBottom, meta->beacon_bottom[0], meta->beacon_bottom[1], meta->beacon_bottom[2]);
        // forward = -Z, right = +X; Rust: nose - f*(len*0.04) + r*(side*span*0.05) + (0,-diam*0.35,0)
        add(AcLight::LandingLeft, meta->nose[0] - span * 0.05f, meta->nose[1] - diam * 0.35f, meta->nose[2] + len * 0.04f);
        add(AcLight::LandingRight, meta->nose[0] + span * 0.05f, meta->nose[1] - diam * 0.35f, meta->nose[2] + len * 0.04f);
        add(AcLight::Taxi, meta->nose[0], meta->nose[1] - 0.9f, meta->nose[2]);
    } else {
        const float axis = 3.f;   // no metadata: build around a nominal fuselage axis height (Rust has no model in this case)
        add(AcLight::NavLeft, -span * 0.5f, axis + diam * 0.25f, len * 0.11f);
        add(AcLight::NavRight, span * 0.5f, axis + diam * 0.25f, len * 0.11f);
        add(AcLight::Tail, 0, axis + diam * 0.7f, len * 0.5f);
        add(AcLight::BeaconTop, 0, axis + diam * 0.68f, 0);
        add(AcLight::BeaconBottom, 0, axis - diam * 0.54f, 0);
        add(AcLight::LandingLeft, -span * 0.05f, axis - 0.3f - diam * 0.35f, -len * 0.48f + len * 0.04f);
        add(AcLight::LandingRight, span * 0.05f, axis - 0.3f - diam * 0.35f, -len * 0.48f + len * 0.04f);
        add(AcLight::Taxi, 0, axis - 0.3f - 0.9f, -len * 0.48f);
    }
    return v;
}

AircraftLightState aircraft_light_state(const Aircraft& ac, float time_s) {
    AircraftLightState s;
    s.powered = ac.phase != FlightPhase::AtGateTurnaround || ac.beacon_flash > 0.f;
    s.rolling = ac.pos.y > 1.f || ac.speed_kts > 30.f;
    if (s.rolling) {
        const float ph = fractf(time_s / 1.24f + static_cast<float>(ac.id) * 0.371f);
        s.strobe_flash = ph < 0.035f || (ph >= 0.115f && ph < 0.15f);
    }
    s.beacon = ac.beacon_flash > 0.65f;
    s.landing = ac.landing_lights;
    return s;
}

AircraftPlacement aircraft_placement(const Aircraft& ac, const ModelMeta* meta) {
    AircraftPlacement p;
    p.axis = (meta && meta->present) ? meta->axis : 0.f;
    p.root = Vec3{ac.pos.x, ac.pos.y + p.axis, ac.pos.z};
    p.rot = make_rotation(ac.heading_deg, ac.pitch_deg, ac.bank_deg);
    return p;
}

// ---------------------------------------------------------------------------------------------------------------------
//  roles, instances, looks, jetbridge
// ---------------------------------------------------------------------------------------------------------------------
Role role_for_slot(const std::string& s) {
    if (s == "livery_body") return Role::LiveryBody;
    if (s == "livery_tail") return Role::LiveryTail;
    if (s == "livery_trim") return Role::LiveryTrim;
    if (s == "car_paint") return Role::CarPaint;
    if (s == "vest") return Role::Vest;
    if (s == "helm") return Role::Helm;
    if (s == "suitcase_a") return Role::SuitcaseA;
    return Role::None;
}
RoleColors livery_roles(const Rgb& primary, const Rgb& secondary, const Rgb& tail) {
    RoleColors r;
    r.put(Role::LiveryBody, primary); r.put(Role::LiveryTail, tail); r.put(Role::LiveryTrim, secondary); r.put(Role::CarPaint, primary);
    return r;
}

std::string ground_vehicle_model(const std::string& k) {
    static const char* const map[][2] = {
        {"PushbackTug", "tug"}, {"StairTruck", "stair_truck"}, {"PaxBus", "pax_bus"}, {"BaggageTractor", "bag_tractor"},
        {"FuelTruck", "fuel_truck"}, {"CargoLoader", "cargo_loader"}, {"ToiletTruck", "toilet_truck"}, {"DeIceTruck", "deice_truck"},
        {"FireTruck", "fire_truck"}, {"Ambulance", "ambulance"}, {"AirportShuttle", "shuttle_van"}, {"CrewBuggy", "crew_buggy"}};
    for (const auto& e : map) if (k == e[0]) return e[1];
    return std::string();
}

const CrewLook kLookRamp{"worker", {0.96f, 0.78f, 0.06f}, {0.96f, 0.96f, 0.94f}};
const CrewLook kLookFueler{"worker", {0.98f, 0.40f, 0.04f}, {0.78f, 0.10f, 0.08f}};
const CrewLook kLookLoader{"worker", {0.95f, 0.82f, 0.08f}, {0.12f, 0.32f, 0.72f}};
const CrewLook kLookMarshal{"worker_wand", {0.98f, 0.50f, 0.05f}, {0.97f, 0.97f, 0.96f}};
const CrewLook kLookPushback{"worker", {0.62f, 0.80f, 0.10f}, {0.96f, 0.96f, 0.94f}};
const CrewLook kLookCatering{"worker", {0.20f, 0.45f, 0.82f}, {0.92f, 0.92f, 0.95f}};
const CrewLook kLookCleaner{"civ", {0.08f, 0.52f, 0.62f}, {0.9f, 0.9f, 0.9f}};

void apply_look(ModelInstance& inst, const CrewLook& look) {
    inst.model = look.model;
    inst.roles.put(Role::Vest, look.vest);
    inst.roles.put(Role::Helm, look.helm);
}

void aircraft_door_position(const float pos[2], float heading_deg, float l, float out[2]) {
    const float diam = aircraft_diameter(l);
    const float r = heading_deg * kDeg2Rad;
    const float fx = std::sin(r), fz = -std::cos(r), rx = std::cos(r), rz = std::sin(r);
    out[0] = pos[0] + fx * l * 0.27f - rx * (diam * 0.5f + 0.35f);
    out[1] = pos[1] + fz * l * 0.27f - rz * (diam * 0.5f + 0.35f);
}

bool plan_jetbridge(const float w[2], const float door[2], float diam, uint32_t id_base, std::vector<ModelInstance>& out) {
    const float dx = door[0] - w[0], dz = door[1] - w[1];
    const float d = std::sqrt(dx * dx + dz * dz);
    if (d < 5.f) return false;
    const float hdg = std::atan2(dx, -dz) / kDeg2Rad;
    const float sill = clampf(diam * 0.62f + 0.9f, 2.6f, 5.4f);
    const float cy = sill + 1.f;
    const float ux = dx / d, uz = dz / d;
    const float rot_c[3] = {w[0] + ux * 1.9f, cy, w[1] + uz * 1.9f};
    const float cab_c[3] = {door[0] - ux * 2.75f, cy, door[1] - uz * 2.75f};
    const float t0[3] = {rot_c[0], rot_c[1], rot_c[2]};
    const float t1[3] = {cab_c[0] - ux * 1.55f, cab_c[1], cab_c[2] - uz * 1.55f};
    const float lt = std::fmax((t1[0] - t0[0]) * ux + (t1[2] - t0[2]) * uz, 4.f);
    const float la = lt * 0.58f, lb = lt - la + 1.2f;
    auto push = [&](uint32_t k, const char* model, float x, float y, float z, Vec3 scale) {
        ModelInstance m; m.id = id_base + k; m.model = model; m.pos = Vec3{x, y, z}; m.heading_deg = hdg; m.scale = scale; out.push_back(m);
    };
    push(0, "jb_rotunda", rot_c[0], rot_c[1], rot_c[2], Vec3{1, 1, 1});
    push(1, "jb_section", t0[0] + ux * la * 0.5f, t0[1], t0[2] + uz * la * 0.5f, Vec3{1, 1, la / 8.f});
    push(2, "jb_section", t1[0] - ux * lb * 0.5f, t1[1], t1[2] - uz * lb * 0.5f, Vec3{0.92f, 0.95f, lb / 8.f});
    push(3, "jb_cab", cab_c[0], cab_c[1], cab_c[2], Vec3{1, 1, 1});
    const float top = cy - 1.4f;
    // column origin is at its TOP (tools/make_jetbridge.py); the Rust code adds `top` to cab_c.y (= cy), which would lift the
    // column above the cab, so the intended height `top` is used here.
    push(4, "jb_column", cab_c[0] - ux * 0.3f, top, cab_c[2] - uz * 0.3f, Vec3{1, top / 4.25f, 1});
    return true;
}

} // namespace dfl
