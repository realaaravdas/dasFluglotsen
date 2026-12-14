// Animation / pose logic for the authored GLB models (port of src/render/models.rs + the pose parts of render/scene.rs,
// render/crew.rs and render/airlights.rs). Plain C++17, std only, no exceptions.
//
// Frame: the game's Rust frame (x east, y up, z SOUTH, metres, right-handed). Models: aircraft nose toward -Z, origin at mid-length;
// figures face -Z, +X right. The Unreal side converts with UE = (x*100, z*100, y*100) cm (see to_unreal_*).
#pragma once
#include "Dfl/sim_api.h"
#include "Dfl/types.h"
#include <cstdint>
#include <string>
#include <utility>
#include <vector>

namespace dfl {

// ---------------------------------------------------------------------------------------------------------------------
//  small math (column-major 4x4, quaternion xyzw)
// ---------------------------------------------------------------------------------------------------------------------
struct Quat { float x = 0, y = 0, z = 0, w = 1; };

struct Mat4 {
    float m[16] = {1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1};
    static Mat4 identity() { return Mat4(); }
    static Mat4 translation(float x, float y, float z);
    static Mat4 scaling(float x, float y, float z);
    static Mat4 axis_angle(const float axis[3], float angle_rad);   // axis need not be normalised (zero axis -> identity)
    static Mat4 from_quat(const Quat& q);
    Mat4 operator*(const Mat4& o) const;
    void transform_point(const float in[3], float out[3]) const;
    void transform_dir(const float in[3], float out[3]) const;
    Quat to_quat() const;                                            // rotation part; columns are normalised first (scale is ignored)
    bool is_identity(float eps = 1e-6f) const;
};

Quat quat_mul(const Quat& a, const Quat& b);
Quat quat_axis_angle(const float axis[3], float angle_rad);
void quat_rotate(const Quat& q, const float v[3], float out[3]);
Quat quat_normalized(const Quat& q);

/** glam `Quat::from_euler(YXZ, -yaw, pitch, -bank)` used by `make_transform` in the Rust game (heading/pitch/bank in degrees). */
Quat make_rotation(float heading_deg, float pitch_deg, float bank_deg);
/** `make_transform(pos, heading, pitch, bank, scale)` of the Rust game. */
Mat4 make_transform(const Vec3& pos, float heading_deg, float pitch_deg, float bank_deg, const Vec3& scale);

// ---- Rust frame -> Unreal frame (UE = (x*100, z*100, y*100) cm) ----
inline void vec_to_unreal(const float r[3], float ue[3]) { ue[0] = r[0] * 100.f; ue[1] = r[2] * 100.f; ue[2] = r[1] * 100.f; }
/** Rotation quaternion expressed in the Unreal axes (the axis swap is a reflection: axis components are swapped AND negated). */
Quat quat_to_unreal(const Quat& q);
struct UeTransform { float qx = 0, qy = 0, qz = 0, qw = 1; float tx = 0, ty = 0, tz = 0; };   // translation in cm
/** Rigid transform (no scale) in Rust frame metres -> Unreal quaternion + cm translation. */
UeTransform to_unreal_transform(const Mat4& rust_rigid);

// ---------------------------------------------------------------------------------------------------------------------
//  node-name animation tags  "g:<channel>,k,px,py,pz,ax,ay,az"  joined with '+' (outermost first)
// ---------------------------------------------------------------------------------------------------------------------
enum class Ch : uint8_t { Gear, GDoor, Flap, Slat, Roll, Pitch, Yaw, Spoiler, Spin, Joint };

constexpr int kJointCount = 13;
extern const char* const kJointNames[kJointCount];   // legl legr kneel kneer arml armr elbl elbr abdl abdr head torso steer
enum JointIndex { J_LEGL = 0, J_LEGR, J_KNEEL, J_KNEER, J_ARML, J_ARMR, J_ELBL, J_ELBR, J_ABDL, J_ABDR, J_HEAD, J_TORSO, J_STEER };

struct AnimLink {
    Ch ch = Ch::Gear;
    int joint = -1;                // JointIndex when ch == Joint
    float k = 0;                   // channel value -> radians (sign baked in)
    float pivot[3] = {0, 0, 0};    // model space
    float axis[3] = {0, 0, 0};
};

/** Parses one tag ("g:flap,0.75,..."). Returns false for names that are not animation tags (or have < 8 fields / unknown channel). */
bool parse_anim_link(const std::string& tag, AnimLink& out);
/** Parses a node name: tags joined with '+'; non-tag pieces are skipped. Empty for ordinary nodes ("A320"). */
std::vector<AnimLink> parse_anim_chain(const std::string& node_name);

/** Rotation of a part about pivot/axis: T(p) * R(axis, angle) * T(-p). */
Mat4 link_matrix(const AnimLink& a, float angle_rad);

// ---- aircraft pose (render/scene.rs Pose) ----
struct AircraftPose {
    float gear = 1, flap = 0, slat = 0, spoiler = 0, roll = 0, pitch = 0, yaw = 0, spin = 0;   // 0..1, control inputs -1..1, spin in radians
    static AircraftPose stationary() { return AircraftPose(); }   // gear down, everything else neutral (Pose::STATIC)
};
AircraftPose pose_for_aircraft(const Aircraft& ac, float time_s);

/** Channel value of a link for an aircraft pose (before multiplying by k). Gear uses (1 - gear) in the angle, see aircraft_link_angle. */
float aircraft_channel_value(Ch ch, const AircraftPose& pose);
float aircraft_link_angle(const AnimLink& a, const AircraftPose& pose);
/** Local transform of an animated aircraft part. Returns false when the part must not be drawn (gear stowed < 0.02, closed gear doors). */
bool aircraft_part_matrix(const std::vector<AnimLink>& chain, const AircraftPose& pose, Mat4& out);
/** `<slot>|gear` materials are hidden while the gear is not (mostly) down. */
inline bool gear_part_visible(const AircraftPose& pose) { return pose.gear >= 0.5f; }

/** Chain transform of an articulated figure for joint angles `j[kJointCount]` (radians); links with |angle| < 1e-5 are skipped. */
Mat4 joint_chain_matrix(const std::vector<AnimLink>& chain, const float j[kJointCount]);

// ---------------------------------------------------------------------------------------------------------------------
//  articulated figure rig (render/crew.rs Rig)
// ---------------------------------------------------------------------------------------------------------------------
struct Rig {
    float j[kJointCount] = {0};
    float dy = 0;
    static Rig stand(float t, float seed);
    static Rig walk(float phase, float amp);            // phase in radians, one leg cycle = 2 pi
    void crouch(float depth);                            // 0 standing .. 1 deep kneel
    void sit();                                          // seated at a steering wheel
    void reach(int side, float tx, float ty, float tz); // point a hand at a worker-local target; side -1 left, +1 right
};

// ---------------------------------------------------------------------------------------------------------------------
//  per-model metadata (assets/models/models.json) and aircraft lights
// ---------------------------------------------------------------------------------------------------------------------
struct ModelMeta {
    float tip[3] = {0, 0, 0};              // right wing tip (mirror x for the left)
    std::vector<Vec3> engines;
    float nose[3] = {0, 0, 0}, tail[3] = {0, 0, 0};
    float height = 5.f;
    float axis = 3.f;                      // height of the fuselage axis above the ground: pose rotations pivot about it
    float beacon_top[3] = {0, 0, 0}, beacon_bottom[3] = {0, 0, 0};
    bool present = false;                  // false = defaults (model not listed in models.json)
};

/** models.json = { "B787": {tip:[x,y,z], engines:[[..]], nose, tail, height, axis, beacon_top, beacon_bottom, ...}, ... } */
struct ModelMetaTable {
    std::vector<std::pair<std::string, ModelMeta>> entries;
    bool parse(const std::string& json_text, std::string* error = nullptr);
    const ModelMeta* find(const std::string& model) const;
};

/** Lights of an aircraft in the model frame (metres, origin = model origin). */
enum class AcLight : uint8_t { NavLeft, NavRight, Tail, BeaconTop, BeaconBottom, LandingLeft, LandingRight, Taxi };
struct AcLightPoint { AcLight kind; float pos[3]; };
inline float aircraft_diameter(float length_m) { float d = length_m * 0.095f; return d < 1.6f ? 1.6f : (d > 7.2f ? 7.2f : d); }
/** All eight light positions (nav L/R at the wing tips, tail, beacon top/belly, two landing lights under the nose, taxi light). */
std::vector<AcLightPoint> aircraft_light_points(const ModelMeta* meta, float length_m, float wingspan_m);

/** Which lights are lit right now (render/airlights.rs aircraft_lights). Intensity scaling by night/distance is the renderer's job. */
struct AircraftLightState { bool powered = false, strobe_flash = false, rolling = false, beacon = false, landing = false; };
AircraftLightState aircraft_light_state(const Aircraft& ac, float time_s);

/** World placement of an aircraft model: root = pos + (0, axis, 0) (the model rotates about its fuselage axis), rotation from heading/pitch/bank.
 *  The model itself is then offset by (0, -axis, 0) in the rotated frame. */
struct AircraftPlacement { Vec3 root; Quat rot; float axis = 0; };
AircraftPlacement aircraft_placement(const Aircraft& ac, const ModelMeta* meta);

// ---------------------------------------------------------------------------------------------------------------------
//  role colours (material slots that the game tints at runtime)
// ---------------------------------------------------------------------------------------------------------------------
enum class Role : uint8_t { None = 0, LiveryBody, LiveryTail, LiveryTrim, CarPaint, Vest, Helm, SuitcaseA };
constexpr int kRoleCount = 8;
/** Material slot name ("livery_body", "vest", ...) -> role. The name is the part before '|'. */
Role role_for_slot(const std::string& slot);

struct RoleColors {
    bool set[kRoleCount] = {false};
    Rgb c[kRoleCount];
    void put(Role r, const Rgb& col) { set[static_cast<int>(r)] = true; c[static_cast<int>(r)] = col; }
};
/** Airline colours -> roles (livery_body = primary, livery_tail = tail, livery_trim = secondary, car_paint = primary). */
RoleColors livery_roles(const Rgb& primary, const Rgb& secondary, const Rgb& tail);

// ---------------------------------------------------------------------------------------------------------------------
//  generic model instance (ground vehicles, people, jetbridge parts, props) - what the Unreal side renders
// ---------------------------------------------------------------------------------------------------------------------
struct ModelInstance {
    uint32_t id = 0;                // stable id; the renderer keeps one actor per (model, id)
    std::string model;              // glb name, e.g. "tug", "worker", "jb_section"
    Vec3 pos;                       // Rust frame, metres (ground level for vehicles/people)
    float heading_deg = 0, pitch_deg = 0, bank_deg = 0;
    Vec3 scale = Vec3{1, 1, 1};
    AircraftPose pose;              // only used by models with aircraft channels
    float joints[kJointCount] = {0};   // articulated figures (radians)
    float dy = 0;                   // figure vertical offset (Rig::dy), metres
    RoleColors roles;
    bool beacon = false;            // emergency / ground-vehicle roof beacon (flashing is done by the renderer)
};

/** Rust `GroundVehicleKind` name ("PushbackTug", "StairTruck", ...) -> glb model name ("tug", ...); empty when unknown. */
std::string ground_vehicle_model(const std::string& kind_name);

/** Figure looks (render/crew.rs): model + vest/helmet colours. */
struct CrewLook { const char* model; Rgb vest, helm; };
extern const CrewLook kLookRamp, kLookFueler, kLookLoader, kLookMarshal, kLookPushback, kLookCatering, kLookCleaner;
void apply_look(ModelInstance& inst, const CrewLook& look);

/** Passenger boarding bridge (render/scene.rs push_dock_bridge, authored-model branch). `wall` = docking point on the terminal,
 *  `door` = aircraft door position (both x,z metres), `fuselage_diam` from aircraft_diameter(). Appends 5 instances
 *  (rotunda, two tunnel sections, cab, column) with ids id_base .. id_base+4. Returns false if the bridge would be < 5 m long. */
bool plan_jetbridge(const float wall[2], const float door[2], float fuselage_diam, uint32_t id_base, std::vector<ModelInstance>& out);
/** Door position of the forward-left door for an aircraft at pos (x,z) with heading, length (render/scene.rs push_dock_bridge). */
void aircraft_door_position(const float pos_xz[2], float heading_deg, float length_m, float out_door_xz[2]);

} // namespace dfl
