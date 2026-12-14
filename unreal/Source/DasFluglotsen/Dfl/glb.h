// glTF 2.0 binary (.glb) reader for the authored models in assets/models. Plain C++17, std only, no exceptions.
// Parses the container, the JSON chunk (via Dfl/json.h) and the BIN chunk into plain arrays: node tree with world matrices,
// meshes (positions / normals / uv0 / optional vertex colours / triangle indices), PBR material factors + names,
// texture/image tables and the embedded image bytes (kept raw - PNG/JPEG decoding is the engine's job).
// Frame: glTF native (right-handed, +Y up). The game's Rust frame is the same, nose of aircraft toward -Z.
#pragma once
#include <cstddef>
#include <cstdint>
#include <string>
#include <vector>

namespace dfl {

struct GlbMaterial {
    std::string name;                         // carries engine semantics: "livery_body", "steel|gear", "light_cabin", ...
    float base[4] = {1, 1, 1, 1};             // baseColorFactor (linear)
    float roughness = 1.f, metallic = 1.f;    // glTF defaults when absent
    float emissive[3] = {0, 0, 0};
    int base_tex = -1, mr_tex = -1, normal_tex = -1;   // index into GlbModel::textures
    bool double_sided = false, blend = false;
};

struct GlbImage {
    std::string name;                         // e.g. "fuselage_A320_base", "rubber_normal"
    std::string mime;                         // "image/jpeg" / "image/png"
    std::vector<uint8_t> data;                // raw encoded bytes (empty when parsed with load_images = false)
    size_t byte_length = 0;
};

struct GlbTexture { int image = -1; std::string name; };

struct GlbPrimitive {
    int material = -1;
    std::vector<float> pos;                   // 3 per vertex
    std::vector<float> nrm;                   // 3 per vertex (empty if the file has none)
    std::vector<float> uv;                    // 2 per vertex (empty if none)
    std::vector<float> col;                   // 4 per vertex RGBA (empty if none)
    std::vector<uint32_t> idx;                // triangle list, 3 per triangle (generated 0..n-1 when the file has no indices)
    size_t vertex_count() const { return pos.size() / 3; }
    size_t triangle_count() const { return idx.size() / 3; }
};

struct GlbMesh { std::string name; std::vector<GlbPrimitive> prims; };

struct GlbNode {
    std::string name;                         // for animated parts: "g:<channel>,k,px,py,pz,ax,ay,az[+...]"
    int mesh = -1;
    int parent = -1;
    std::vector<int> children;
    float world[16] = {1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1};   // column-major world matrix
    bool identity_world() const;
};

struct GlbModel {
    std::vector<GlbNode> nodes;
    std::vector<int> roots;                   // nodes of the default scene
    std::vector<GlbMesh> meshes;
    std::vector<GlbMaterial> materials;
    std::vector<GlbTexture> textures;
    std::vector<GlbImage> images;
    float bmin[3] = {0, 0, 0}, bmax[3] = {0, 0, 0};   // world-space bounds of all mesh nodes
    bool has_bounds = false;
    size_t total_vertices = 0, total_triangles = 0;
    std::string generator;                    // asset.generator, informational
};

struct GlbParseOptions {
    bool load_images = true;                  // copy the embedded image bytes (large for aircraft: several MB)
};

/** Parses a .glb held in memory. Returns false and fills `error` on malformed input. */
bool glb_parse(const uint8_t* data, size_t size, GlbModel& out, std::string* error = nullptr, const GlbParseOptions& opt = GlbParseOptions());

/** Convenience for tests/tools (std FILE I/O). The Unreal side reads files itself and calls glb_parse. */
bool glb_load_file(const std::string& path, GlbModel& out, std::string* error = nullptr, const GlbParseOptions& opt = GlbParseOptions());

} // namespace dfl
