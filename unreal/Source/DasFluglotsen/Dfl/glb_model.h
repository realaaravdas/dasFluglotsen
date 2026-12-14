// GlbModel -> render-ready data in the Unreal frame (cm, UE axes, UE winding), grouped for ProceduralMeshComponent sections.
// Plain C++17, std only. This is where the game's material semantics are applied (baked into vertex colours):
//   base colour factor -> vertex colour, `livery_*`/`car_paint`/`vest`/`helm`/`suitcase_a` slots become tintable role sections,
//   `<name>|gear` slots are gear-only, detail slots are dropped at distance, heavy parts get a clustered LOD copy (Rust cluster_decimate).
#pragma once
#include "Dfl/glb.h"
#include "Dfl/glb_anim.h"
#include <cstdint>
#include <string>
#include <vector>

namespace dfl {

/** Distance tiers (render/scene.rs push_model): near < 320 m draws everything, mid < 520 m skips surface-detail parts,
 *  far uses the clustered copies (and skips detail). Distance is camera -> model origin. */
constexpr float kLodNearM = 320.f, kLodFarM = 520.f;
inline int lod_tier_for_distance(float d) { return d > kLodFarM ? 2 : (d > kLodNearM ? 1 : 0); }

/** Surface response bucket. Sections of one look share one engine material (instance): roughness/metallic/emissive switch. */
struct RenderLook { float roughness = 0.5f, metallic = 0.f; bool emissive = false; };

struct RenderSection {
    int part = 0;                       // index into RenderModel::parts
    Role role = Role::None;             // tintable slot
    int look = 0;                       // index into RenderModel::looks
    bool gear = false;                  // material name had the "|gear" suffix: only shown while the gear is down
    bool detail = false;                // surface detail (panel lines, seals, soot ...): near tier only
    bool light = false;                 // light_/beacon_/wand_glow: emissive; vertex colour = emissive colour
    uint8_t tiers = 7;                  // visibility bit mask: 1 = near, 2 = mid, 4 = far
    std::string slot;                   // material slot of the first primitive (before '|')
    // geometry, Unreal frame: pos in cm (x east, y south, z up), indices with the winding Unreal expects
    std::vector<float> pos, nrm, uv;    // 3 / 3 / 2 per vertex
    std::vector<uint8_t> rgba;          // 4 per vertex, baked from the material factors (linear, stored straight like DfMesh::Col)
    std::vector<uint32_t> idx;
    // names of the embedded textures of the first primitive's material (documented TODO: textured materials are not decoded yet)
    std::string base_tex, mr_tex, normal_tex;
    size_t vertex_count() const { return pos.size() / 3; }
    size_t triangle_count() const { return idx.size() / 3; }
    bool visible_in_tier(int tier) const { return (tiers & (1 << tier)) != 0; }
};

struct RenderPart {
    std::string node_name;              // "g:..." tag chain or the model name for the static part
    std::vector<AnimLink> chain;        // empty for the static part (part 0)
    std::vector<int> sections;          // indices into RenderModel::sections
};

struct RenderModel {
    std::string name;
    std::vector<RenderPart> parts;      // parts[0] is always the static part (possibly without sections)
    std::vector<RenderSection> sections;
    std::vector<RenderLook> looks;
    ModelMeta meta;
    float bmin[3] = {0, 0, 0}, bmax[3] = {0, 0, 0};   // Rust-frame metres
    size_t triangles_full = 0, triangles_far = 0;      // before / after distance LOD (excluding detail parts)
    bool has_animation() const { return parts.size() > 1; }
};

/** Builds the render model. `meta` may be null. The GlbModel may have been parsed with load_images = false. */
bool build_render_model(const GlbModel& glb, const std::string& name, const ModelMeta* meta, RenderModel& out, std::string* error = nullptr);

/** Vertex-clustering decimation (Rust `cluster_decimate`): snap vertices to a `cell` grid, average position/normal/uv per cell,
 *  drop collapsed and duplicate triangles. Returns false when the result would not be at least 40 % smaller (or input < 64 vertices). */
bool cluster_decimate(const GlbPrimitive& in, float cell, GlbPrimitive& out);

/** Slots that are sub-pixel decoration far away (Rust `is_detail_slot`). */
bool is_detail_slot(const std::string& slot);

/** Fills a 4-byte-per-vertex colour array with one colour (linear, quantised straight like DfMesh::Col). */
void fill_rgba(std::vector<uint8_t>& rgba, size_t vertex_count, const Rgb& c);
uint8_t color_to_byte(float v);

} // namespace dfl
