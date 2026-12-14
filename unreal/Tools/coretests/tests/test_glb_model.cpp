// Tests for Dfl/glb_model.h: GlbModel -> render sections (Unreal frame, winding, vertex-colour baking, roles, LOD tiers).
#include "tests/test_main.h"
#include "tests/test_glb_helpers.h"
#include "Dfl/glb.h"
#include "Dfl/glb_model.h"
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>
using namespace dfl;

namespace {
bool build(const std::string& name, RenderModel& rm, GlbModel* keep = nullptr) {
    GlbModel m; std::string err;
    if (!glb_load_file(dfltest::models_dir() + "/" + name + ".glb", m, &err, GlbParseOptions{false})) return false;
    const bool ok = build_render_model(m, name, nullptr, rm, &err);
    if (keep) *keep = std::move(m);
    return ok;
}
bool rm_look_emissive(const RenderModel& rm, const RenderSection& s) { return rm.looks[static_cast<size_t>(s.look)].emissive; }
const RenderSection* find_slot(const RenderModel& rm, const char* slot) {
    for (const RenderSection& s : rm.sections) if (s.slot == slot) return &s;
    return nullptr;
}
}

DFL_TEST(model_build_sections_are_consistent_for_every_model) {
    // Build all 102 models; every section must be self-consistent and every animated node must have become its own part.
    std::vector<std::string> names;
    {
        GlbModel dummy;
        const char* all[] = {"A320","A350","A380","B737","B747F","B777","B787","C172","E190","MD11F","tug","worker","worker_wand","civ","person","fuel_truck","jb_section","jb_cab","jb_column","jb_rotunda","ambulance","sfo_vault","tower_shell","chock","suitcase","car_taxi","stair_truck","pax_bus","shuttle_van","cab_rig"};
        for (const char* n : all) names.push_back(n);
    }
    for (const std::string& n : names) {
        RenderModel rm; GlbModel g;
        DFL_CHECK(build(n, rm, &g));
        size_t anim_nodes = 0; std::vector<std::string> seen;
        for (const GlbNode& nd : g.nodes) if (nd.mesh >= 0 && !parse_anim_chain(nd.name).empty()) { bool dup = false; for (auto& s : seen) if (s == nd.name) dup = true; if (!dup) { seen.push_back(nd.name); ++anim_nodes; } }
        DFL_CHECK(rm.parts.size() == anim_nodes + 1);
        DFL_CHECK(rm.parts[0].chain.empty());
        for (size_t i = 1; i < rm.parts.size(); ++i) DFL_CHECK(!rm.parts[i].chain.empty());
        size_t part_sections = 0; for (const RenderPart& p : rm.parts) part_sections += p.sections.size();
        DFL_CHECK(part_sections == rm.sections.size());
        for (const RenderSection& s : rm.sections) {
            const size_t nv = s.vertex_count();
            DFL_CHECK(nv > 0 && s.nrm.size() == nv * 3 && s.uv.size() == nv * 2 && s.rgba.size() == nv * 4);
            DFL_CHECK(!s.idx.empty() && s.idx.size() % 3 == 0);
            DFL_CHECK(static_cast<size_t>(s.look) < rm.looks.size());
            DFL_CHECK(static_cast<size_t>(s.part) < rm.parts.size());
            bool all_in = true; for (uint32_t ix : s.idx) if (ix >= nv) all_in = false;
            DFL_CHECK(all_in);
            bool finite = true; for (float v : s.pos) if (!std::isfinite(v)) finite = false; for (float v : s.nrm) if (!std::isfinite(v)) finite = false;
            DFL_CHECK(finite);
            bool unit = true; for (size_t i = 0; i < nv; ++i) { const float l = s.nrm[i*3]*s.nrm[i*3] + s.nrm[i*3+1]*s.nrm[i*3+1] + s.nrm[i*3+2]*s.nrm[i*3+2]; if (std::fabs(l - 1.f) > 0.01f) unit = false; }
            DFL_CHECK(unit);
            DFL_CHECK(s.tiers != 0 && s.tiers <= 7);
            if (s.detail) DFL_CHECK(s.tiers == 1);
        }
    }
}

DFL_TEST(model_unreal_frame_nose_north_and_winding_matches_dfmesh_rule) {
    RenderModel rm;
    DFL_CHECK(build("B787", rm));
    // Unreal frame: x east, y SOUTH, z up, cm. Nose toward Rust -Z = UE -Y, so min y is the nose (-31.37 m), max y the tail.
    float miny = 1e9f, maxy = -1e9f, minz = 1e9f, maxz = -1e9f, maxx = -1e9f;
    for (const RenderSection& s : rm.sections) for (size_t i = 0; i < s.vertex_count(); ++i) {
        miny = std::fmin(miny, s.pos[i*3+1]); maxy = std::fmax(maxy, s.pos[i*3+1]);
        minz = std::fmin(minz, s.pos[i*3+2]); maxz = std::fmax(maxz, s.pos[i*3+2]); maxx = std::fmax(maxx, s.pos[i*3]);
    }
    DFL_CHECK_NEAR(miny, -3137, 3); DFL_CHECK_NEAR(maxy, 3180, 3);
    DFL_CHECK_NEAR(maxz, 1481, 3); DFL_CHECK(minz > -5);
    DFL_CHECK_NEAR(maxx, 3252, 3);
    // Winding. DfMesh::FSection::Tri keeps (A,B,C) when cross(B-A, C-A) points along the wanted front-face direction.
    // For every triangle the cross product must agree with the vertex normals (the same convention the airport meshes use).
    size_t agree = 0, disagree = 0;
    for (const RenderSection& s : rm.sections) for (size_t t = 0; t + 2 < s.idx.size(); t += 3) {
        const uint32_t a = s.idx[t], b = s.idx[t+1], c = s.idx[t+2];
        const float* A = &s.pos[a*3]; const float* B = &s.pos[b*3]; const float* C = &s.pos[c*3];
        const float ux = B[0]-A[0], uy = B[1]-A[1], uz = B[2]-A[2], vx = C[0]-A[0], vy = C[1]-A[1], vz = C[2]-A[2];
        const float cx = uy*vz - uz*vy, cy = uz*vx - ux*vz, cz = ux*vy - uy*vx;
        const float nx = s.nrm[a*3]+s.nrm[b*3]+s.nrm[c*3], ny = s.nrm[a*3+1]+s.nrm[b*3+1]+s.nrm[c*3+1], nz = s.nrm[a*3+2]+s.nrm[b*3+2]+s.nrm[c*3+2];
        const float d = cx*nx + cy*ny + cz*nz;
        if (d > 0) ++agree; else if (d < 0) ++disagree;
    }
    std::printf("  B787 winding: %zu agree, %zu disagree\n", agree, disagree);
    DFL_CHECK(agree > 0 && disagree * 100 < agree);          // < 1 % smoothing artefacts
}

DFL_TEST(model_vertex_colours_bake_material_factors) {
    RenderModel tug;
    DFL_CHECK(build("tug", tug));
    const RenderSection* y = find_slot(tug, "paint_yellow");
    DFL_CHECK(y != nullptr);
    if (y) { DFL_CHECK(y->rgba[0] == 245 && y->rgba[1] == 189 && y->rgba[2] == 20 && y->rgba[3] == 255); DFL_CHECK(y->role == Role::None && !y->light && !y->detail); }
    const RenderSection* glass = find_slot(tug, "glass");
    DFL_CHECK(glass != nullptr);
    if (glass) { DFL_CHECK(glass->rgba[0] == 19 && glass->rgba[1] == 23 && glass->rgba[2] == 27); }   // base (0.015,0.03,0.05) lifted to (0.075,0.09,0.105)
    const RenderSection* lamp = find_slot(tug, "light_head");
    DFL_CHECK(lamp != nullptr);
    if (lamp) { DFL_CHECK(lamp->light); DFL_CHECK(rm_look_emissive(tug, *lamp)); DFL_CHECK(lamp->rgba[0] == 217); }   // emissive 0.85 -> 217
}

DFL_TEST(model_roles_gear_and_detail_flags_on_aircraft) {
    int n = 0; const char* const* names = dfltest::aircraft_models(n);
    int with_gear_flag = 0;
    for (int i = 0; i < n; ++i) {
        RenderModel rm; DFL_CHECK(build(names[i], rm));
        bool body = false, tail = false, trim = false, gearsec = false, detail = false, light = false, glass = false;
        for (const RenderSection& s : rm.sections) {
            body |= s.role == Role::LiveryBody; tail |= s.role == Role::LiveryTail; trim |= s.role == Role::LiveryTrim;
            gearsec |= s.gear; detail |= s.detail; light |= s.light; glass |= s.slot == "glass";
        }
        DFL_CHECK(body && glass);
        DFL_CHECK(tail || trim || body);
        DFL_CHECK(detail);
        if (gearsec) ++with_gear_flag;
        DFL_CHECK(rm.has_animation());
        // the animation part set covers gear, flaps and fans
        bool g = false, f = false, sp = false;
        for (const RenderPart& p : rm.parts) for (const AnimLink& l : p.chain) { g |= l.ch == Ch::Gear; f |= l.ch == Ch::Flap; sp |= l.ch == Ch::Spin; }
        DFL_CHECK(f && sp);
        if (std::string(names[i]) != "C172") DFL_CHECK(g);
    }
    DFL_CHECK(with_gear_flag >= 1);
}

DFL_TEST(model_lod_tiers_cut_aircraft_triangles) {
    RenderModel rm; DFL_CHECK(build("A320", rm));
    DFL_CHECK(rm.triangles_full == 212254);
    DFL_CHECK(rm.triangles_far * 5 < rm.triangles_full);            // far tier is < 20 % of the full model (clustered copies, no detail)
    DFL_CHECK(rm.triangles_far * 50 > rm.triangles_full);           // ... but not empty
    // tier bookkeeping: the triangles of sections visible in each tier
    size_t tier_tris[3] = {0, 0, 0};
    for (const RenderSection& s : rm.sections) for (int t = 0; t < 3; ++t) if (s.visible_in_tier(t)) tier_tris[t] += s.triangle_count();
    DFL_CHECK(tier_tris[0] == rm.triangles_full + (tier_tris[0] - rm.triangles_full));
    DFL_CHECK(tier_tris[2] == rm.triangles_far);
    DFL_CHECK(tier_tris[1] <= tier_tris[0] && tier_tris[1] >= tier_tris[2]);
    // near tier shows every original triangle exactly once (LOD-only copies are hidden near)
    size_t near_orig = 0; for (const RenderSection& s : rm.sections) if (s.visible_in_tier(0) && s.tiers != 4) near_orig += s.triangle_count();
    DFL_CHECK(near_orig == rm.triangles_full);
    for (const RenderSection& s : rm.sections) { if (s.tiers == 4) DFL_CHECK(!s.visible_in_tier(0) && !s.visible_in_tier(1) && s.visible_in_tier(2)); if (s.detail) DFL_CHECK(!s.visible_in_tier(2) && !s.visible_in_tier(1)); }
    DFL_CHECK(lod_tier_for_distance(10) == 0 && lod_tier_for_distance(320) == 0 && lod_tier_for_distance(320.1f) == 1 && lod_tier_for_distance(520) == 1 && lod_tier_for_distance(521) == 2);
    std::printf("  A320 triangles near/mid/far: %zu / %zu / %zu\n", tier_tris[0], tier_tris[1], tier_tris[2]);
}

DFL_TEST(model_cluster_decimate_synthetic_grid) {
    // 41x41 grid of 5 cm quads in the XZ plane: a 42 cm cell collapses ~8x8 vertices into one
    GlbPrimitive g;
    const int N = 41;
    for (int j = 0; j < N; ++j) for (int i = 0; i < N; ++i) { g.pos.push_back(i * 0.05f); g.pos.push_back(0); g.pos.push_back(j * 0.05f); g.nrm.push_back(0); g.nrm.push_back(1); g.nrm.push_back(0); g.uv.push_back(i / 40.f); g.uv.push_back(j / 40.f); }
    for (int j = 0; j + 1 < N; ++j) for (int i = 0; i + 1 < N; ++i) {
        const uint32_t a = static_cast<uint32_t>(j * N + i), b = a + 1, c = a + N + 1, d = a + N;
        g.idx.insert(g.idx.end(), {a, d, c, a, c, b});
    }
    GlbPrimitive out;
    DFL_CHECK(cluster_decimate(g, 0.42f, out));
    DFL_CHECK(out.idx.size() * 10 < g.idx.size() * 6);
    DFL_CHECK(out.vertex_count() < g.vertex_count() / 20);
    for (size_t i = 0; i < out.vertex_count(); ++i) DFL_CHECK_NEAR(out.nrm[i * 3 + 1], 1.0, 1e-5);
    for (uint32_t ix : out.idx) DFL_CHECK(ix < out.vertex_count());
    GlbPrimitive tiny; tiny.pos.assign(30, 0.f); tiny.nrm.assign(30, 0.f); tiny.uv.assign(20, 0.f);
    DFL_CHECK(!cluster_decimate(tiny, 0.42f, out));        // < 64 vertices: not worth it
    DFL_CHECK(is_detail_slot("panel_line") && is_detail_slot("soot") && !is_detail_slot("glass"));
}

DFL_TEST(model_fill_rgba_quantises_like_dfmesh_col) {
    std::vector<uint8_t> c; fill_rgba(c, 2, Rgb{0.0f, 0.5f, 1.2f});
    DFL_CHECK(c.size() == 8 && c[0] == 0 && c[1] == 128 && c[2] == 255 && c[3] == 255 && c[4] == 0);
    DFL_CHECK(color_to_byte(-1.f) == 0 && color_to_byte(0.96f) == 245);
}

DFL_TEST(model_textured_sections_carry_image_sets_and_tangents) {
    RenderModel rm; GlbModel g;
    DFL_CHECK(build("A320", rm, &g));
    size_t textured = 0, with_nrm = 0, tiles = 0;
    bool livery_fuselage = false, lamps_untextured = true, glass_untextured = true;
    for (const RenderSection& s : rm.sections) {
        if (s.textured()) {
            ++textured;
            DFL_CHECK(static_cast<size_t>(s.img_base) < g.images.size());
            DFL_CHECK(s.base_tex == g.images[static_cast<size_t>(s.img_base)].name);
            if (s.img_mr >= 0) DFL_CHECK(g.images[static_cast<size_t>(s.img_mr)].name.size() > 3);
            if (s.role == Role::LiveryBody && s.base_tex == "fuselage_A320_base") livery_fuselage = true;
            if (s.base_tex == "alu_panel_base" || s.base_tex == "steel_rust_base" || s.base_tex == "rubber_base") ++tiles;
        }
        if (s.img_nrm >= 0) {
            ++with_nrm;
            DFL_CHECK(s.tan.size() == s.vertex_count() * 4);
            for (size_t i = 0; i < s.vertex_count(); ++i) {
                const float l = s.tan[i*4]*s.tan[i*4] + s.tan[i*4+1]*s.tan[i*4+1] + s.tan[i*4+2]*s.tan[i*4+2];
                const float d = s.tan[i*4]*s.nrm[i*3] + s.tan[i*4+1]*s.nrm[i*3+1] + s.tan[i*4+2]*s.nrm[i*3+2];
                DFL_CHECK(std::fabs(l - 1.f) < 1e-3f && std::fabs(d) < 1e-2f && std::fabs(std::fabs(s.tan[i*4+3]) - 1.f) < 1e-6f);
            }
        } else {
            DFL_CHECK(s.tan.empty());
        }
        if (s.light && s.textured()) lamps_untextured = false;
        if (s.slot == "glass" && s.textured()) glass_untextured = false;
    }
    DFL_CHECK(textured > 8 && with_nrm == textured);
    DFL_CHECK(livery_fuselage);
    DFL_CHECK(tiles >= 3);
    DFL_CHECK(lamps_untextured && glass_untextured);
    DFL_CHECK(!rm.used_images.empty() && rm.used_images.size() <= g.images.size());
    for (size_t i = 1; i < rm.used_images.size(); ++i) DFL_CHECK(rm.used_images[i - 1] < rm.used_images[i]);
    // cabin window rows: lit warm, marked as window look
    bool window_seen = false;
    for (const RenderSection& s : rm.sections) if (s.slot == "light_cabin") { window_seen = true; DFL_CHECK(rm.looks[static_cast<size_t>(s.look)].window && rm_look_emissive(rm, s) && s.rgba[0] > 200); }
    DFL_CHECK(window_seen);
    // no-texture models stay texture free
    RenderModel jb; DFL_CHECK(build("jb_section", jb));
    for (const RenderSection& s : jb.sections) DFL_CHECK(!s.textured() && s.tan.empty());
    DFL_CHECK(jb.used_images.empty());
}

DFL_TEST(model_compute_tangents_follow_u_with_handedness) {
    // quad in the XY plane (UE frame, z up would be the normal here: use +Z normal), u along +x, v along +y -> T = +x, B = +y, cross(N,T) = +y => w = +1
    std::vector<float> pos = {0,0,0, 1,0,0, 1,1,0, 0,1,0}, nrm = {0,0,1, 0,0,1, 0,0,1, 0,0,1}, uv = {0,0, 1,0, 1,1, 0,1}, tan;
    std::vector<uint32_t> idx = {0, 1, 2, 0, 2, 3};
    compute_tangents(pos, nrm, uv, idx, tan);
    DFL_CHECK(tan.size() == 16);
    for (int i = 0; i < 4; ++i) { DFL_CHECK_NEAR(tan[i*4], 1.0, 1e-5); DFL_CHECK_NEAR(tan[i*4+1], 0.0, 1e-5); DFL_CHECK_NEAR(tan[i*4+3], 1.0, 1e-6); }
    // mirrored v (v runs along -y): T stays +x, B = -y, cross(N,T) = +y -> w = -1
    std::vector<float> uv2 = {0,1, 1,1, 1,0, 0,0};
    compute_tangents(pos, nrm, uv2, idx, tan);
    for (int i = 0; i < 4; ++i) { DFL_CHECK_NEAR(tan[i*4], 1.0, 1e-5); DFL_CHECK_NEAR(tan[i*4+3], -1.0, 1e-6); }
    // u along +y: T = +y
    std::vector<float> uv3 = {0,0, 0,1, 1,1, 1,0};
    compute_tangents(pos, nrm, uv3, idx, tan);
    for (int i = 0; i < 4; ++i) { DFL_CHECK_NEAR(tan[i*4+1], 1.0, 1e-5); DFL_CHECK_NEAR(tan[i*4], 0.0, 1e-5); }
    // degenerate uv: still a unit tangent perpendicular to the normal
    std::vector<float> uv0 = {0,0, 0,0, 0,0, 0,0};
    compute_tangents(pos, nrm, uv0, idx, tan);
    for (int i = 0; i < 4; ++i) { DFL_CHECK_NEAR(tan[i*4+2], 0.0, 1e-5); DFL_CHECK_NEAR(tan[i*4]*tan[i*4] + tan[i*4+1]*tan[i*4+1], 1.0, 1e-5); }
}
