#include "Dfl/glb_model.h"
#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>
#include <set>
#include <unordered_map>

namespace dfl {

namespace {
bool starts_with(const std::string& s, const char* p) { return s.compare(0, std::strlen(p), p) == 0; }
float clampf(float x, float lo, float hi) { return x < lo ? lo : (x > hi ? hi : x); }

RenderLook bucket_look(float rough, float metal, bool emissive, bool window) {
    RenderLook l;
    l.window = window;
    l.roughness = rough < 0.12f ? 0.05f : (rough < 0.35f ? 0.25f : (rough < 0.65f ? 0.5f : 0.8f));
    l.metallic = metal < 0.12f ? 0.f : (metal < 0.5f ? 0.3f : 0.85f);
    l.emissive = emissive;
    return l;
}
int look_index(std::vector<RenderLook>& looks, const RenderLook& l) {
    for (size_t i = 0; i < looks.size(); ++i)
        if (looks[i].roughness == l.roughness && looks[i].metallic == l.metallic && looks[i].emissive == l.emissive && looks[i].window == l.window) return static_cast<int>(i);
    looks.push_back(l);
    return static_cast<int>(looks.size() - 1);
}

} // namespace

uint8_t color_to_byte(float v) { return static_cast<uint8_t>(clampf(v, 0.f, 1.f) * 255.f + 0.5f); }
void fill_rgba(std::vector<uint8_t>& rgba, size_t n, const Rgb& c) {
    rgba.resize(n * 4);
    const uint8_t r = color_to_byte(c.r), g = color_to_byte(c.g), b = color_to_byte(c.b);
    for (size_t i = 0; i < n; ++i) { rgba[i * 4] = r; rgba[i * 4 + 1] = g; rgba[i * 4 + 2] = b; rgba[i * 4 + 3] = 255; }
}

bool is_detail_slot(const std::string& s) {
    static const char* const d[] = {"panel_line", "dirt", "soot", "rubber_seal", "boot", "hose", "brake", "seat_dark", "seat_fabric", "panel_glow", "plate", "mesh_dark"};
    for (const char* x : d) if (s == x) return true;
    return false;
}

bool cluster_decimate(const GlbPrimitive& m, float cell, GlbPrimitive& out) {
    const size_t nv = m.vertex_count();
    if (nv < 64 || m.uv.size() != nv * 2 || m.nrm.size() != nv * 3) return false;
    float mn[3] = {1e30f, 1e30f, 1e30f};
    for (size_t i = 0; i < nv; ++i) for (int k = 0; k < 3; ++k) if (m.pos[i * 3 + static_cast<size_t>(k)] < mn[k]) mn[k] = m.pos[i * 3 + static_cast<size_t>(k)];
    const float inv = 1.f / cell;
    struct Acc { float p[3] = {0, 0, 0}, n[3] = {0, 0, 0}, uv[2] = {0, 0}, c = 0; };
    std::unordered_map<int64_t, uint32_t> ids;
    ids.reserve(nv / 3);
    std::vector<Acc> acc;
    std::vector<uint32_t> remap(nv);
    for (size_t i = 0; i < nv; ++i) {
        const int64_t kx = static_cast<int64_t>((m.pos[i * 3] - mn[0]) * inv), ky = static_cast<int64_t>((m.pos[i * 3 + 1] - mn[1]) * inv), kz = static_cast<int64_t>((m.pos[i * 3 + 2] - mn[2]) * inv);
        const int64_t key = (kx & 0x1FFFFF) | ((ky & 0x1FFFFF) << 21) | ((kz & 0x1FFFFF) << 42);
        auto it = ids.find(key);
        uint32_t id;
        if (it == ids.end()) { id = static_cast<uint32_t>(acc.size()); acc.emplace_back(); ids.emplace(key, id); }
        else id = it->second;
        Acc& a = acc[id];
        for (int k = 0; k < 3; ++k) { a.p[k] += m.pos[i * 3 + static_cast<size_t>(k)]; a.n[k] += m.nrm[i * 3 + static_cast<size_t>(k)]; }
        a.uv[0] += m.uv[i * 2]; a.uv[1] += m.uv[i * 2 + 1];
        a.c += 1.f;
        remap[i] = id;
    }
    out = GlbPrimitive();
    out.material = m.material;
    out.pos.resize(acc.size() * 3); out.nrm.resize(acc.size() * 3); out.uv.resize(acc.size() * 2);
    for (size_t i = 0; i < acc.size(); ++i) {
        const Acc& a = acc[i];
        float l = std::sqrt(a.n[0] * a.n[0] + a.n[1] * a.n[1] + a.n[2] * a.n[2]);
        if (l < 1e-6f) l = 1e-6f;
        for (int k = 0; k < 3; ++k) { out.pos[i * 3 + static_cast<size_t>(k)] = a.p[k] / a.c; out.nrm[i * 3 + static_cast<size_t>(k)] = a.n[k] / l; }
        out.uv[i * 2] = a.uv[0] / a.c; out.uv[i * 2 + 1] = a.uv[1] / a.c;
    }
    std::set<std::array<uint32_t, 3>> seen;
    for (size_t t = 0; t + 2 < m.idx.size(); t += 3) {
        const uint32_t a = remap[m.idx[t]], b = remap[m.idx[t + 1]], c = remap[m.idx[t + 2]];
        if (a == b || b == c || a == c) continue;
        std::array<uint32_t, 3> key = {a, b, c};
        size_t r = 0;
        for (size_t i = 1; i < 3; ++i) if (key[i] < key[r]) r = i;
        std::rotate(key.begin(), key.begin() + static_cast<std::ptrdiff_t>(r), key.end());
        if (seen.insert(key).second) { out.idx.push_back(a); out.idx.push_back(b); out.idx.push_back(c); }
    }
    return out.idx.size() * 10 < m.idx.size() * 6 && out.idx.size() >= 9;
}


void compute_tangents(const std::vector<float>& pos, const std::vector<float>& nrm, const std::vector<float>& uv, const std::vector<uint32_t>& idx, std::vector<float>& tan_out) {
    const size_t nv = pos.size() / 3;
    tan_out.assign(nv * 4, 0.f);
    if (nrm.size() != nv * 3 || uv.size() != nv * 2) return;
    std::vector<float> ts(nv * 3, 0.f), bs(nv * 3, 0.f);
    for (size_t t = 0; t + 2 < idx.size(); t += 3) {
        const uint32_t a = idx[t], b = idx[t + 1], c = idx[t + 2];
        if (a >= nv || b >= nv || c >= nv) continue;
        float e1[3], e2[3];
        for (int k = 0; k < 3; ++k) { e1[k] = pos[b * 3 + static_cast<size_t>(k)] - pos[a * 3 + static_cast<size_t>(k)]; e2[k] = pos[c * 3 + static_cast<size_t>(k)] - pos[a * 3 + static_cast<size_t>(k)]; }
        const float du1 = uv[b * 2] - uv[a * 2], dv1 = uv[b * 2 + 1] - uv[a * 2 + 1];
        const float du2 = uv[c * 2] - uv[a * 2], dv2 = uv[c * 2 + 1] - uv[a * 2 + 1];
        const float det = du1 * dv2 - du2 * dv1;
        if (std::fabs(det) < 1e-12f) continue;
        const float r = 1.f / det;
        float tv[3], bv[3];
        for (int k = 0; k < 3; ++k) { tv[k] = (e1[k] * dv2 - e2[k] * dv1) * r; bv[k] = (e2[k] * du1 - e1[k] * du2) * r; }
        const float cx = e1[1] * e2[2] - e1[2] * e2[1], cy = e1[2] * e2[0] - e1[0] * e2[2], cz = e1[0] * e2[1] - e1[1] * e2[0];
        const float area = std::sqrt(cx * cx + cy * cy + cz * cz);
        const float tl = std::sqrt(tv[0] * tv[0] + tv[1] * tv[1] + tv[2] * tv[2]), bl = std::sqrt(bv[0] * bv[0] + bv[1] * bv[1] + bv[2] * bv[2]);
        if (tl < 1e-20f || bl < 1e-20f || area < 1e-20f) continue;
        const uint32_t vs[3] = {a, b, c};
        for (uint32_t v : vs)
            for (int k = 0; k < 3; ++k) { ts[v * 3 + static_cast<size_t>(k)] += tv[k] / tl * area; bs[v * 3 + static_cast<size_t>(k)] += bv[k] / bl * area; }
    }
    for (size_t i = 0; i < nv; ++i) {
        const float n[3] = {nrm[i * 3], nrm[i * 3 + 1], nrm[i * 3 + 2]};
        float t[3] = {ts[i * 3], ts[i * 3 + 1], ts[i * 3 + 2]};
        const float d = n[0] * t[0] + n[1] * t[1] + n[2] * t[2];
        for (int k = 0; k < 3; ++k) t[k] -= n[k] * d;
        float l = std::sqrt(t[0] * t[0] + t[1] * t[1] + t[2] * t[2]);
        if (l < 1e-12f) {   // no usable uv gradient: any vector perpendicular to the normal
            const float ax[3] = {std::fabs(n[0]) < 0.9f ? 1.f : 0.f, std::fabs(n[0]) < 0.9f ? 0.f : 1.f, 0.f};
            const float dd = n[0] * ax[0] + n[1] * ax[1] + n[2] * ax[2];
            for (int k = 0; k < 3; ++k) t[k] = ax[k] - n[k] * dd;
            l = std::sqrt(t[0] * t[0] + t[1] * t[1] + t[2] * t[2]);
            if (l < 1e-12f) { t[0] = 1.f; t[1] = t[2] = 0.f; l = 1.f; }
        }
        for (int k = 0; k < 3; ++k) t[k] /= l;
        const float cn[3] = {n[1] * t[2] - n[2] * t[1], n[2] * t[0] - n[0] * t[2], n[0] * t[1] - n[1] * t[0]};
        const float sgn = cn[0] * bs[i * 3] + cn[1] * bs[i * 3 + 1] + cn[2] * bs[i * 3 + 2];
        tan_out[i * 4] = t[0]; tan_out[i * 4 + 1] = t[1]; tan_out[i * 4 + 2] = t[2]; tan_out[i * 4 + 3] = sgn < 0.f ? -1.f : 1.f;
    }
}

namespace {

struct Key {
    int part; Role role; int look; bool gear, detail, light; uint8_t tiers; int ib, im, in;
    bool operator==(const Key& o) const { return part == o.part && role == o.role && look == o.look && gear == o.gear && detail == o.detail && light == o.light && tiers == o.tiers && ib == o.ib && im == o.im && in == o.in; }
};

// Appends a primitive (already in glTF frame, world-transformed) to a section converting to the Unreal frame.
void append_prim(RenderSection& s, const GlbPrimitive& p, const float* world, const Rgb& colour) {
    const size_t nv = p.vertex_count();
    const uint32_t base = static_cast<uint32_t>(s.vertex_count());
    const bool ident = [&] { for (int i = 0; i < 16; ++i) if (std::fabs(world[i] - ((i % 5 == 0) ? 1.f : 0.f)) > 1e-6f) return false; return true; }();
    // normal matrix for a rigid/uniform-scale node transform: the upper 3x3 (then renormalised)
    for (size_t i = 0; i < nv; ++i) {
        float v[3] = {p.pos[i * 3], p.pos[i * 3 + 1], p.pos[i * 3 + 2]};
        float n[3] = {p.nrm.empty() ? 0.f : p.nrm[i * 3], p.nrm.empty() ? 1.f : p.nrm[i * 3 + 1], p.nrm.empty() ? 0.f : p.nrm[i * 3 + 2]};
        if (!ident) {
            const float w[3] = {world[0] * v[0] + world[4] * v[1] + world[8] * v[2] + world[12], world[1] * v[0] + world[5] * v[1] + world[9] * v[2] + world[13], world[2] * v[0] + world[6] * v[1] + world[10] * v[2] + world[14]};
            const float nn[3] = {world[0] * n[0] + world[4] * n[1] + world[8] * n[2], world[1] * n[0] + world[5] * n[1] + world[9] * n[2], world[2] * n[0] + world[6] * n[1] + world[10] * n[2]};
            const float l = std::sqrt(nn[0] * nn[0] + nn[1] * nn[1] + nn[2] * nn[2]);
            for (int k = 0; k < 3; ++k) { v[k] = w[k]; n[k] = l > 1e-12f ? nn[k] / l : n[k]; }
        }
        {   // repair degenerate normals (a handful in ambulance.glb) so the engine never sees a zero vector
            const float nl = std::sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]);
            if (nl < 0.5f) { n[0] = 0.f; n[1] = 1.f; n[2] = 0.f; } else { n[0] /= nl; n[1] /= nl; n[2] /= nl; }
        }
        // glTF/Rust (x, y up, z) -> UE (x*100, z*100, y*100)
        s.pos.push_back(v[0] * 100.f); s.pos.push_back(v[2] * 100.f); s.pos.push_back(v[1] * 100.f);
        s.nrm.push_back(n[0]); s.nrm.push_back(n[2]); s.nrm.push_back(n[1]);
        if (p.uv.empty()) { s.uv.push_back(0.f); s.uv.push_back(0.f); } else { s.uv.push_back(p.uv[i * 2]); s.uv.push_back(p.uv[i * 2 + 1]); }
        s.rgba.push_back(color_to_byte(colour.r)); s.rgba.push_back(color_to_byte(colour.g)); s.rgba.push_back(color_to_byte(colour.b)); s.rgba.push_back(255);
    }
    // The axis swap (y <-> z) mirrors the geometry, which flips the winding Unreal sees: emit (a, c, b).
    for (size_t t = 0; t + 2 < p.idx.size(); t += 3) {
        s.idx.push_back(base + p.idx[t]); s.idx.push_back(base + p.idx[t + 2]); s.idx.push_back(base + p.idx[t + 1]);
    }
}

} // namespace

bool build_render_model(const GlbModel& glb, const std::string& name, const ModelMeta* meta, RenderModel& out, std::string* error) {
    out = RenderModel();
    out.name = name;
    if (meta) out.meta = *meta;
    if (glb.has_bounds) { for (int k = 0; k < 3; ++k) { out.bmin[k] = glb.bmin[k]; out.bmax[k] = glb.bmax[k]; } }

    RenderPart stat; stat.node_name = name;
    out.parts.push_back(stat);
    std::vector<Key> keys;

    auto find_part = [&](const std::string& node_name) -> int {
        for (size_t i = 1; i < out.parts.size(); ++i) if (out.parts[i].node_name == node_name) return static_cast<int>(i);
        RenderPart p; p.node_name = node_name; p.chain = parse_anim_chain(node_name);
        out.parts.push_back(p);
        return static_cast<int>(out.parts.size() - 1);
    };
    auto img_name = [&](int im) -> std::string { return (im >= 0 && static_cast<size_t>(im) < glb.images.size()) ? glb.images[static_cast<size_t>(im)].name : std::string(); };
    auto get_section = [&](const Key& k, const std::string& slot) -> RenderSection& {
        for (size_t i = 0; i < keys.size(); ++i) if (keys[i] == k) return out.sections[i];
        keys.push_back(k);
        out.sections.emplace_back();
        RenderSection& s = out.sections.back();
        s.part = k.part; s.role = k.role; s.look = k.look; s.gear = k.gear; s.detail = k.detail; s.light = k.light; s.tiers = k.tiers; s.slot = slot;
        s.img_base = k.ib; s.img_mr = k.im; s.img_nrm = k.in;
        s.base_tex = img_name(k.ib); s.mr_tex = img_name(k.im); s.normal_tex = img_name(k.in);
        out.parts[static_cast<size_t>(k.part)].sections.push_back(static_cast<int>(out.sections.size() - 1));
        return s;
    };
    // glTF texture index -> image index (valid image only)
    auto tex_image = [&](int ti) -> int {
        if (ti < 0 || static_cast<size_t>(ti) >= glb.textures.size()) return -1;
        const int im = glb.textures[static_cast<size_t>(ti)].image;
        return (im >= 0 && static_cast<size_t>(im) < glb.images.size()) ? im : -1;
    };

    for (const GlbNode& node : glb.nodes) {
        if (node.mesh < 0) continue;
        const bool animated = !parse_anim_chain(node.name).empty();
        const int part = animated ? find_part(node.name) : 0;
        for (const GlbPrimitive& prim : glb.meshes[static_cast<size_t>(node.mesh)].prims) {
            if (prim.idx.empty()) continue;
            static const GlbMaterial kDefault = [] { GlbMaterial m; m.name = "steel"; m.base[0] = m.base[1] = m.base[2] = 0.5f; m.roughness = 0.5f; m.metallic = 0.f; return m; }();
            const GlbMaterial& mat = (prim.material >= 0 && static_cast<size_t>(prim.material) < glb.materials.size()) ? glb.materials[static_cast<size_t>(prim.material)] : kDefault;
            const std::string full = mat.name.empty() ? std::string("steel") : mat.name;
            const size_t bar = full.find('|');
            const std::string slot = bar == std::string::npos ? full : full.substr(0, bar);
            const bool gear = bar != std::string::npos && full.substr(bar + 1) == "gear";
            const Role role = role_for_slot(slot);
            const bool light = starts_with(slot, "light_") || starts_with(slot, "beacon_") || slot == "wand_glow";
            const bool detail = is_detail_slot(slot);
            Rgb colour{mat.base[0], mat.base[1], mat.base[2]};
            float rough = mat.roughness, metal = mat.metallic;
            if (light && (mat.emissive[0] + mat.emissive[1] + mat.emissive[2]) > 1e-4f) colour = Rgb{mat.emissive[0], mat.emissive[1], mat.emissive[2]};
            if (slot == "glass") {
                rough = 0.03f; metal = 0.9f;
                colour = Rgb{std::fmax(colour.r, 0.075f), std::fmax(colour.g, 0.09f), std::fmax(colour.b, 0.105f)};   // coated glass reflects ~10 % of the sky
            }
            const bool window = slot == "light_cabin";
            if (window) colour = Rgb{0.95f, 0.78f, 0.50f};   // warm cabin lighting (the authored factor is a very dim emissive)
            const int look = look_index(out.looks, bucket_look(rough, metal, light || window, window));
            // textured: the base-colour image decides; mr / normal images only count together with it. Lamps and glass never carry textures.
            int ib = light || window ? -1 : tex_image(mat.base_tex), im = -1, in = -1;
            if (ib >= 0) { im = tex_image(mat.mr_tex); in = tex_image(mat.normal_tex); }

            const size_t tris = prim.triangle_count();
            // full-detail copy
            GlbPrimitive lod;
            const bool has_lod = !detail && !light && tris >= 600 && cluster_decimate(prim, 0.42f, lod);
            Key k{part, role, look, gear, detail, light, 0, ib, im, in};
            k.tiers = detail ? 1 : (has_lod ? 3 : 7);
            append_prim(get_section(k, slot), prim, node.world, colour);
            out.triangles_full += tris;
            if (!detail) {
                if (has_lod) {
                    Key kl = k; kl.tiers = 4;
                    append_prim(get_section(kl, slot), lod, node.world, colour);
                    out.triangles_far += lod.triangle_count();
                } else {
                    out.triangles_far += tris;
                }
            }
        }
    }
    if (out.sections.empty()) { if (error) *error = "model has no geometry"; return false; }
    for (RenderSection& s : out.sections) {
        if (s.img_nrm >= 0) compute_tangents(s.pos, s.nrm, s.uv, s.idx, s.tan);
        for (int im : {s.img_base, s.img_mr, s.img_nrm}) {
            if (im < 0) continue;
            if (std::find(out.used_images.begin(), out.used_images.end(), im) == out.used_images.end()) out.used_images.push_back(im);
        }
    }
    std::sort(out.used_images.begin(), out.used_images.end());
    return true;
}

} // namespace dfl
