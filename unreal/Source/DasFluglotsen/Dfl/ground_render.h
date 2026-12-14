// Ground operations -> renderable model instances (port of the visual rules of src/render/crew.rs `sim_crew` and src/render/scene.rs
// ground vehicles / jetbridges). Plain C++17, std only. The Unreal side (UDfTrafficRenderer::SyncInstances) draws the result.
//
// Instance ids are unique per model (the renderer keys actors by (model, id)):
//   vehicles: GroundVehicle::id            bag_cart: id*4 + cart (0..2)           cab_rig: vehicle id        loader_belt / towbar: vehicle id
//   people: GroundPerson::id (worker / worker_wand / civ share the namespace: seated drivers use 100000 + vehicle id, chock crew 300000 + ..., marshallers 400000 + ...)
//   jetbridge parts: (gate index + 1) * 8 + 0..4 for jb_rotunda / jb_section / jb_cab / jb_column
#pragma once
#include "Dfl/glb_anim.h"
#include "Dfl/sim_api.h"
#include <vector>

namespace dfl {

struct GroundRenderOptions {
    const Database* db = nullptr;          // aircraft lengths (jetbridge docking, chocks, marshaller); null = 40 m / 36 m defaults
    bool has_camera = false;               // with a camera, people beyond kFigureDrawM and seated drivers beyond kDriverDrawM are not emitted
    Vec3 camera;                           // Rust frame, metres
    bool drivers = true, people = true, jetbridges = true, chocks = true, marshallers = true;
};

constexpr float kFigureDrawM = 520.f;      // crew.rs R_DRAW
constexpr float kDriverDrawM = 117.f;      // crew.rs R_GLASS * 1.3

/** Clears `out` and fills it with the vehicles, baggage carts, loader belts, tow bars, seated drivers, ramp people, chocks, marshallers and jetbridges
 *  of the current ground simulation state. `time_s` drives the idle / steering animation (any monotonic clock). */
void build_ground_instances(const Simulation& sim, std::vector<ModelInstance>& out, double time_s, const GroundRenderOptions* opt = nullptr);

/** Rust `GroundVehicleKind` -> the name string `ground_vehicle_model` expects ("PushbackTug", ...). */
const char* ground_vehicle_kind_name(GroundVehicleKind k);

/** Seated driver placement: (|x|, hip y, hip z, scale) of the seat per vehicle model (crew.rs cab_spec); false for models without a cab. */
bool cab_seat_spec(const std::string& model, float& x, float& y, float& z, float& scale);

/** Wand marshaller pose by distance of the aircraft to its stop point (crew.rs marshaller). */
Rig marshaller_rig(float dist_m, float t);

} // namespace dfl
