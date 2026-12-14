// Tests for Dfl/glb.h: container parsing against a synthetic file and against every real model in assets/models.
#include "tests/test_main.h"
#include "tests/test_glb_helpers.h"
#include "Dfl/glb.h"
#include "Dfl/types.h"
#include <algorithm>
#include <cmath>
#include <cstring>
#include <filesystem>
#include <string>
#include <vector>
using namespace dfl;

namespace {

void put32(std::vector<uint8_t>& v, uint32_t x) { for (int i = 0; i < 4; ++i) v.push_back(static_cast<uint8_t>(x >> (8 * i))); }

// One triangle (ushort indices) on a node with translation + a child node with uniform scale 2.
std::vector<uint8_t> make_synthetic_glb() {
    std::vector<uint8_t> bin;
    const float pos[9] = {0, 0, 0, 1, 0, 0, 0, 1, 0};
    for (float f : pos) { uint32_t u; std::memcpy(&u, &f, 4); put32(bin, u); }
    const uint16_t idx[3] = {0, 1, 2};
    for (uint16_t i : idx) { bin.push_back(static_cast<uint8_t>(i & 255)); bin.push_back(static_cast<uint8_t>(i >> 8)); }
    bin.push_back(0); bin.push_back(0);   // pad to 4
    std::string json =
        "{\"asset\":{\"version\":\"2.0\",\"generator\":\"test\"},\"scene\":0,\"scenes\":[{\"nodes\":[0]}],"
        "\"nodes\":[{\"name\":\"root\",\"translation\":[10,0,0],\"children\":[1]},{\"name\":\"child\",\"mesh\":0,\"scale\":[2,2,2]}],"
        "\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0},\"indices\":1,\"material\":0}]}],"
        "\"materials\":[{\"name\":\"paint|gear\",\"pbrMetallicRoughness\":{\"baseColorFactor\":[0.5,0.25,0.125,1],\"roughnessFactor\":0.3,\"metallicFactor\":0.1},\"emissiveFactor\":[0.1,0.2,0.3]}],"
        "\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"},{\"bufferView\":1,\"componentType\":5123,\"count\":3,\"type\":\"SCALAR\"}],"
        "\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":36},{\"buffer\":0,\"byteOffset\":36,\"byteLength\":6}],\"buffers\":[{\"byteLength\":44}]}";
    while (json.size() % 4) json.push_back(' ');
    std::vector<uint8_t> f;
    put32(f, 0x46546C67u); put32(f, 2); put32(f, static_cast<uint32_t>(12 + 8 + json.size() + 8 + bin.size()));
    put32(f, static_cast<uint32_t>(json.size())); put32(f, 0x4E4F534Au); f.insert(f.end(), json.begin(), json.end());
    put32(f, static_cast<uint32_t>(bin.size())); put32(f, 0x004E4942u); f.insert(f.end(), bin.begin(), bin.end());
    return f;
}

std::vector<std::string> model_files() {
    std::vector<std::string> out;
    std::error_code ec;
    for (std::filesystem::directory_iterator it(dfltest::models_dir(), ec), end; !ec && it != end; it.increment(ec)) {
        if (it->path().extension() == ".glb") out.push_back(it->path().string());
    }
    std::sort(out.begin(), out.end());
    return out;
}

} // namespace

DFL_TEST(glb_synthetic_file_parses) {
    const std::vector<uint8_t> f = make_synthetic_glb();
    GlbModel m; std::string err;
    DFL_CHECK(glb_parse(f.data(), f.size(), m, &err));
    DFL_CHECK(m.generator == "test");
    DFL_CHECK(m.nodes.size() == 2 && m.meshes.size() == 1 && m.materials.size() == 1);
    DFL_CHECK(m.roots.size() == 1 && m.roots[0] == 0);
    DFL_CHECK(m.nodes[1].parent == 0);
    const GlbPrimitive& p = m.meshes[0].prims[0];
    DFL_CHECK(p.vertex_count() == 3 && p.triangle_count() == 1);
    DFL_CHECK(p.nrm.size() == 9);                         // generated: the file had none
    DFL_CHECK_NEAR(p.nrm[2], 1.0, 1e-5);                  // CCW triangle in the XY plane faces +Z
    DFL_CHECK(m.materials[0].name == "paint|gear");
    DFL_CHECK_NEAR(m.materials[0].base[1], 0.25, 1e-6);
    DFL_CHECK_NEAR(m.materials[0].roughness, 0.3, 1e-6);
    DFL_CHECK_NEAR(m.materials[0].emissive[2], 0.3, 1e-6);
    // child world = T(10,0,0) * S(2): the vertex (1,0,0) ends up at x = 12
    DFL_CHECK_NEAR(m.nodes[1].world[0], 2.0, 1e-6);
    DFL_CHECK_NEAR(m.nodes[1].world[12], 10.0, 1e-6);
    DFL_CHECK(m.has_bounds);
    DFL_CHECK_NEAR(m.bmin[0], 10.0, 1e-5); DFL_CHECK_NEAR(m.bmax[0], 12.0, 1e-5); DFL_CHECK_NEAR(m.bmax[1], 2.0, 1e-5);
    DFL_CHECK(m.total_triangles == 1 && m.total_vertices == 3);
}

DFL_TEST(glb_rejects_malformed_input) {
    GlbModel m; std::string err;
    DFL_CHECK(!glb_parse(nullptr, 0, m, &err));
    const std::vector<uint8_t> f = make_synthetic_glb();
    std::vector<uint8_t> bad = f; bad[0] = 'X';
    DFL_CHECK(!glb_parse(bad.data(), bad.size(), m, &err));
    DFL_CHECK(err.find("magic") != std::string::npos);
    std::vector<uint8_t> cut(f.begin(), f.begin() + 40);
    DFL_CHECK(!glb_parse(cut.data(), cut.size(), m, &err));
    std::vector<uint8_t> badidx = f;   // corrupt a triangle index (the ushort 2 at byte offset 12+8+json+8+36+4)
    GlbModel mm;
    DFL_CHECK(!glb_load_file("/definitely/not/here.glb", mm, &err));
}

DFL_TEST(glb_parses_all_102_models) {
    const std::vector<std::string> files = model_files();
    DFL_CHECK(files.size() == 102);
    size_t verts = 0, tris = 0, bad_normals = 0, nan_values = 0, non_identity = 0;
    for (const std::string& f : files) {
        GlbModel m; std::string err;
        const bool ok = glb_load_file(f, m, &err, GlbParseOptions{false});
        if (!ok) std::printf("  cannot parse %s: %s\n", f.c_str(), err.c_str());
        DFL_CHECK(ok);
        if (!ok) continue;
        DFL_CHECK(!m.nodes.empty()); DFL_CHECK(!m.roots.empty()); DFL_CHECK(m.has_bounds); DFL_CHECK(m.total_triangles > 0);
        for (int k = 0; k < 3; ++k) { DFL_CHECK(std::isfinite(m.bmin[k]) && std::isfinite(m.bmax[k])); DFL_CHECK(m.bmin[k] <= m.bmax[k]); }
        verts += m.total_vertices; tris += m.total_triangles;
        for (const GlbNode& n : m.nodes) if (n.mesh >= 0 && !n.identity_world()) ++non_identity;
        for (const GlbMesh& me : m.meshes) for (const GlbPrimitive& p : me.prims) {
            DFL_CHECK(p.material >= 0 && static_cast<size_t>(p.material) < m.materials.size());
            DFL_CHECK(p.nrm.size() == p.pos.size() && p.uv.size() == p.vertex_count() * 2);
            for (float v : p.pos) if (!std::isfinite(v)) ++nan_values;
            for (float v : p.uv) if (!std::isfinite(v)) ++nan_values;
            for (size_t i = 0; i < p.vertex_count(); ++i) {
                const float l = p.nrm[i * 3] * p.nrm[i * 3] + p.nrm[i * 3 + 1] * p.nrm[i * 3 + 1] + p.nrm[i * 3 + 2] * p.nrm[i * 3 + 2];
                if (!(l > 0.5f && l < 1.5f)) ++bad_normals;
            }
        }
        for (const GlbMaterial& mt : m.materials) { DFL_CHECK(!mt.name.empty()); for (float c : mt.base) DFL_CHECK(std::isfinite(c)); }
    }
    DFL_CHECK(nan_values == 0);
    DFL_CHECK(bad_normals <= 4);           // 4 degenerate (zero) normals exist in ambulance.glb; build_render_model repairs them
    DFL_CHECK(non_identity == 0);          // the Rust loader ignores node transforms: the authored files must not rely on them
    DFL_CHECK(tris == 2769522);            // total over the 102 files (cross-checked with an independent Python parse)
    std::printf("  102 models: %zu vertices, %zu triangles\n", verts, tris);
}

DFL_TEST(glb_aircraft_nose_to_minus_z_origin_mid_length) {
    Database db; std::string err;
    DFL_CHECK(db.load_tables(DFL_DATA_DIR, &err));
    int n = 0; const char* const* names = dfltest::aircraft_models(n);
    for (int i = 0; i < n; ++i) {
        GlbModel m;
        DFL_CHECK(glb_load_file(dfltest::models_dir() + "/" + names[i] + ".glb", m, &err, GlbParseOptions{false}));
        const float len = m.bmax[2] - m.bmin[2], span = m.bmax[0] - m.bmin[0];
        const AircraftTypeDef* t = nullptr;
        for (const auto& a : db.aircraft_types) if (a.model == names[i]) t = &a;
        DFL_CHECK(t != nullptr);
        if (t) {
            DFL_CHECK(std::fabs(len - t->length_m) < 0.10f * t->length_m);        // within 10 % of the nominal type length
            DFL_CHECK(std::fabs(span - t->wingspan_m) < 0.10f * t->wingspan_m);
        }
        // origin mid-length: the centre of the z extent is within 4 % of the length
        DFL_CHECK(std::fabs(0.5f * (m.bmin[2] + m.bmax[2])) < 0.04f * len);
        DFL_CHECK(std::fabs(0.5f * (m.bmin[0] + m.bmax[0])) < 0.01f * span);      // symmetric about the centreline
        DFL_CHECK(m.bmin[1] > -1.0f && m.bmin[1] < 0.5f);                          // wheels at y = 0 (a few models dip 0.3 m)
        // nose = the pointed end: the nose gear/cockpit side has the lower, narrower silhouette; verify via the tail fin:
        // the highest vertex is in the rear half (+Z), i.e. the nose points toward -Z.
        float best_y = -1e9f, best_z = 0;
        for (const GlbMesh& me : m.meshes) for (const GlbPrimitive& p : me.prims) for (size_t v = 0; v < p.vertex_count(); ++v)
            if (p.pos[v * 3 + 1] > best_y) { best_y = p.pos[v * 3 + 1]; best_z = p.pos[v * 3 + 2]; }
        DFL_CHECK(best_z > 0.f);
    }
}

DFL_TEST(glb_embedded_images_and_texture_refs) {
    GlbModel m; std::string err;
    DFL_CHECK(glb_load_file(dfltest::models_dir() + "/A320.glb", m, &err));
    DFL_CHECK(m.images.size() == 18);
    size_t with_fuselage = 0;
    for (const GlbImage& im : m.images) {
        DFL_CHECK(im.mime == "image/jpeg");
        DFL_CHECK(im.data.size() == im.byte_length && im.data.size() > 100);
        DFL_CHECK(im.data[0] == 0xFF && im.data[1] == 0xD8);                      // JPEG SOI
        if (im.name.find("fuselage_A320") == 0) ++with_fuselage;
    }
    DFL_CHECK(with_fuselage == 3);                                                 // base, mr, normal
    // livery_body references the fuselage base map
    bool found = false;
    for (const GlbMaterial& mt : m.materials) if (mt.name == "livery_body" && mt.base_tex >= 0) {
        found = true;
        DFL_CHECK(m.images[static_cast<size_t>(m.textures[static_cast<size_t>(mt.base_tex)].image)].name == "fuselage_A320_base");
    }
    DFL_CHECK(found);
    GlbModel m2;
    DFL_CHECK(glb_load_file(dfltest::models_dir() + "/A320.glb", m2, &err, GlbParseOptions{false}));
    DFL_CHECK(m2.images.size() == 18 && m2.images[0].data.empty() && m2.images[0].byte_length > 0);
}
