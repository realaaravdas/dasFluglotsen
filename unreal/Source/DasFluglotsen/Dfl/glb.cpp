#include "Dfl/glb.h"
#include "Dfl/json.h"
#include <cmath>
#include <cstdio>
#include <cstring>

namespace dfl {

namespace {

constexpr uint32_t kMagic = 0x46546C67u;      // "glTF"
constexpr uint32_t kChunkJson = 0x4E4F534Au;  // "JSON"
constexpr uint32_t kChunkBin = 0x004E4942u;   // "BIN\0"

bool fail(std::string* e, const char* msg) { if (e) { *e = msg; } return false; }

uint32_t rd32(const uint8_t* p) { return static_cast<uint32_t>(p[0]) | (static_cast<uint32_t>(p[1]) << 8) | (static_cast<uint32_t>(p[2]) << 16) | (static_cast<uint32_t>(p[3]) << 24); }

int type_components(const std::string& t) {
    if (t == "SCALAR") return 1;
    if (t == "VEC2") return 2;
    if (t == "VEC3") return 3;
    if (t == "VEC4") return 4;
    if (t == "MAT4") return 16;
    return 0;
}
int component_size(int ct) {
    switch (ct) { case 5120: case 5121: return 1; case 5122: case 5123: return 2; case 5125: case 5126: return 4; default: return 0; }
}

struct Reader {
    const Json* root = nullptr;
    const std::vector<uint8_t>* bin = nullptr;
    std::string* err = nullptr;

    // Reads accessor `ai` into floats (n * ncomp values). Integer types are normalised when `normalized` or `force_norm`.
    bool floats(int ai, std::vector<float>& out, int* ncomp_out, bool force_norm) const {
        const auto& accs = root->arr("accessors");
        if (ai < 0 || static_cast<size_t>(ai) >= accs.size()) return fail(err, "accessor index out of range");
        const Json& a = accs[static_cast<size_t>(ai)];
        const int ct = static_cast<int>(a.num("componentType"));
        const int nc = type_components(a.str("type"));
        const size_t count = static_cast<size_t>(a.num("count"));
        const int cs = component_size(ct);
        if (nc == 0 || cs == 0) return fail(err, "unsupported accessor type");
        if (a.get("sparse")) return fail(err, "sparse accessors are not supported");
        out.assign(count * static_cast<size_t>(nc), 0.f);
        if (ncomp_out) *ncomp_out = nc;
        if (!a.get("bufferView")) return true;   // all zeros per spec
        const auto& views = root->arr("bufferViews");
        const size_t bv = static_cast<size_t>(a.num("bufferView"));
        if (bv >= views.size()) return fail(err, "bufferView index out of range");
        const Json& v = views[bv];
        const size_t voff = static_cast<size_t>(v.num("byteOffset"));
        const size_t vlen = static_cast<size_t>(v.num("byteLength"));
        size_t stride = static_cast<size_t>(v.num("byteStride"));
        const size_t elem = static_cast<size_t>(nc) * static_cast<size_t>(cs);
        if (stride == 0) stride = elem;
        const size_t aoff = static_cast<size_t>(a.num("byteOffset"));
        if (voff + vlen > bin->size()) return fail(err, "bufferView exceeds BIN chunk");
        if (count > 0 && aoff + (count - 1) * stride + elem > vlen) return fail(err, "accessor exceeds bufferView");
        const bool norm = a.boolean("normalized") || force_norm;
        const uint8_t* base = bin->data() + voff + aoff;
        for (size_t i = 0; i < count; ++i) {
            const uint8_t* p = base + i * stride;
            for (int c = 0; c < nc; ++c) {
                const uint8_t* q = p + static_cast<size_t>(c) * static_cast<size_t>(cs);
                float f = 0;
                switch (ct) {
                    case 5126: { uint32_t u = rd32(q); std::memcpy(&f, &u, 4); break; }
                    case 5121: f = norm ? q[0] / 255.f : static_cast<float>(q[0]); break;
                    case 5120: { int8_t s = static_cast<int8_t>(q[0]); f = norm ? std::fmax(s / 127.f, -1.f) : static_cast<float>(s); break; }
                    case 5123: { uint16_t u = static_cast<uint16_t>(q[0] | (q[1] << 8)); f = norm ? u / 65535.f : static_cast<float>(u); break; }
                    case 5122: { int16_t s = static_cast<int16_t>(q[0] | (q[1] << 8)); f = norm ? std::fmax(s / 32767.f, -1.f) : static_cast<float>(s); break; }
                    case 5125: f = static_cast<float>(rd32(q)); break;
                    default: break;
                }
                out[i * static_cast<size_t>(nc) + static_cast<size_t>(c)] = f;
            }
        }
        return true;
    }

    bool indices(int ai, std::vector<uint32_t>& out) const {
        const auto& accs = root->arr("accessors");
        if (ai < 0 || static_cast<size_t>(ai) >= accs.size()) return fail(err, "index accessor out of range");
        const Json& a = accs[static_cast<size_t>(ai)];
        const int ct = static_cast<int>(a.num("componentType"));
        const size_t count = static_cast<size_t>(a.num("count"));
        const int cs = component_size(ct);
        if (cs == 0 || ct == 5126 || a.str("type") != "SCALAR") return fail(err, "bad index accessor type");
        out.assign(count, 0);
        if (!a.get("bufferView")) return true;
        const auto& views = root->arr("bufferViews");
        const size_t bv = static_cast<size_t>(a.num("bufferView"));
        if (bv >= views.size()) return fail(err, "bufferView index out of range");
        const Json& v = views[bv];
        const size_t voff = static_cast<size_t>(v.num("byteOffset"));
        const size_t vlen = static_cast<size_t>(v.num("byteLength"));
        size_t stride = static_cast<size_t>(v.num("byteStride"));
        if (stride == 0) stride = static_cast<size_t>(cs);
        const size_t aoff = static_cast<size_t>(a.num("byteOffset"));
        if (voff + vlen > bin->size()) return fail(err, "bufferView exceeds BIN chunk");
        if (count > 0 && aoff + (count - 1) * stride + static_cast<size_t>(cs) > vlen) return fail(err, "index accessor exceeds bufferView");
        const uint8_t* base = bin->data() + voff + aoff;
        for (size_t i = 0; i < count; ++i) {
            const uint8_t* q = base + i * stride;
            uint32_t u = 0;
            switch (ct) {
                case 5121: case 5120: u = q[0]; break;
                case 5123: case 5122: u = static_cast<uint32_t>(q[0] | (q[1] << 8)); break;
                default: u = rd32(q); break;
            }
            out[i] = u;
        }
        return true;
    }
};

// ---- 4x4 column-major helpers (local, so glb.cpp has no dependency on the animation module) ----
void mat_identity(float* m) { for (int i = 0; i < 16; ++i) m[i] = (i % 5 == 0) ? 1.f : 0.f; }
void mat_mul(const float* a, const float* b, float* o) {
    float r[16];
    for (int c = 0; c < 4; ++c) for (int rr = 0; rr < 4; ++rr) {
        float s = 0; for (int k = 0; k < 4; ++k) s += a[k * 4 + rr] * b[c * 4 + k];
        r[c * 4 + rr] = s;
    }
    std::memcpy(o, r, sizeof(r));
}
void mat_trs(const float* t, const float* q, const float* s, float* m) {
    const float x = q[0], y = q[1], z = q[2], w = q[3];
    m[0] = (1 - 2 * (y * y + z * z)) * s[0]; m[1] = (2 * (x * y + z * w)) * s[0];     m[2] = (2 * (x * z - y * w)) * s[0];     m[3] = 0;
    m[4] = (2 * (x * y - z * w)) * s[1];     m[5] = (1 - 2 * (x * x + z * z)) * s[1]; m[6] = (2 * (y * z + x * w)) * s[1];     m[7] = 0;
    m[8] = (2 * (x * z + y * w)) * s[2];     m[9] = (2 * (y * z - x * w)) * s[2];     m[10] = (1 - 2 * (x * x + y * y)) * s[2]; m[11] = 0;
    m[12] = t[0]; m[13] = t[1]; m[14] = t[2]; m[15] = 1;
}

void read_vec(const Json* j, float* out, int n) {
    if (!j || j->type != Json::Type::Array) return;
    for (int i = 0; i < n && static_cast<size_t>(i) < j->a.size(); ++i) out[i] = static_cast<float>(j->a[static_cast<size_t>(i)].n);
}

void compute_world(GlbModel& m, int ni, const float* parent, int depth) {
    if (depth > 64) return;
    GlbNode& n = m.nodes[static_cast<size_t>(ni)];
    (void)parent;
    for (int c : n.children) {
        if (c < 0 || static_cast<size_t>(c) >= m.nodes.size()) continue;
        GlbNode& ch = m.nodes[static_cast<size_t>(c)];
        float local[16]; std::memcpy(local, ch.world, sizeof(local));   // local stored in world during pass 1
        float w[16]; mat_mul(n.world, local, w);
        std::memcpy(ch.world, w, sizeof(w));
        compute_world(m, c, nullptr, depth + 1);
    }
}

} // namespace

bool GlbNode::identity_world() const {
    for (int i = 0; i < 16; ++i) { const float e = (i % 5 == 0) ? 1.f : 0.f; if (std::fabs(world[i] - e) > 1e-6f) return false; }
    return true;
}

bool glb_parse(const uint8_t* data, size_t size, GlbModel& out, std::string* error, const GlbParseOptions& opt) {
    out = GlbModel();
    if (!data || size < 20) return fail(error, "file too small");
    if (rd32(data) != kMagic) return fail(error, "not a glTF binary (bad magic)");
    if (rd32(data + 4) != 2) return fail(error, "unsupported glTF version");
    size_t total = rd32(data + 8);
    if (total > size) return fail(error, "declared length exceeds file size");
    if (total < 20) return fail(error, "declared length too small");

    std::string json_text;
    std::vector<uint8_t> bin;
    bool have_json = false;
    size_t off = 12;
    while (off + 8 <= total) {
        const size_t clen = rd32(data + off), ctype = rd32(data + off + 4);
        off += 8;
        if (off + clen > total) return fail(error, "chunk exceeds file");
        if (ctype == kChunkJson && !have_json) { json_text.assign(reinterpret_cast<const char*>(data + off), clen); have_json = true; }
        else if (ctype == kChunkBin && bin.empty()) { bin.assign(data + off, data + off + clen); }
        off += (clen + 3) & ~static_cast<size_t>(3);
    }
    if (!have_json) return fail(error, "no JSON chunk");
    Json root;
    if (!JsonParser::parse(json_text, root) || root.type != Json::Type::Object) return fail(error, "JSON chunk does not parse");

    if (const Json* asset = root.get("asset")) out.generator = asset->str("generator");

    Reader rd; rd.root = &root; rd.bin = &bin; rd.err = error;

    // ---- materials ----
    for (const Json& mj : root.arr("materials")) {
        GlbMaterial m;
        m.name = mj.str("name");
        if (const Json* pbr = mj.get("pbrMetallicRoughness")) {
            read_vec(pbr->get("baseColorFactor"), m.base, 4);
            m.roughness = static_cast<float>(pbr->num("roughnessFactor", 1.0));
            m.metallic = static_cast<float>(pbr->num("metallicFactor", 1.0));
            if (const Json* t = pbr->get("baseColorTexture")) m.base_tex = static_cast<int>(t->num("index", -1));
            if (const Json* t = pbr->get("metallicRoughnessTexture")) m.mr_tex = static_cast<int>(t->num("index", -1));
        }
        read_vec(mj.get("emissiveFactor"), m.emissive, 3);
        if (const Json* t = mj.get("normalTexture")) m.normal_tex = static_cast<int>(t->num("index", -1));
        m.double_sided = mj.boolean("doubleSided");
        m.blend = mj.str("alphaMode") == "BLEND";
        out.materials.push_back(m);
    }

    // ---- images / textures ----
    for (const Json& ij : root.arr("images")) {
        GlbImage im;
        im.name = ij.str("name");
        im.mime = ij.str("mimeType");
        if (ij.get("bufferView")) {
            const auto& views = root.arr("bufferViews");
            const size_t bv = static_cast<size_t>(ij.num("bufferView"));
            if (bv >= views.size()) return fail(error, "image bufferView out of range");
            const size_t voff = static_cast<size_t>(views[bv].num("byteOffset")), vlen = static_cast<size_t>(views[bv].num("byteLength"));
            if (voff + vlen > bin.size()) return fail(error, "image exceeds BIN chunk");
            im.byte_length = vlen;
            if (opt.load_images) im.data.assign(bin.begin() + static_cast<std::ptrdiff_t>(voff), bin.begin() + static_cast<std::ptrdiff_t>(voff + vlen));
        }
        out.images.push_back(std::move(im));
    }
    for (const Json& tj : root.arr("textures")) {
        GlbTexture t; t.image = static_cast<int>(tj.num("source", -1)); t.name = tj.str("name");
        out.textures.push_back(t);
    }

    // ---- meshes ----
    for (const Json& mj : root.arr("meshes")) {
        GlbMesh mesh; mesh.name = mj.str("name");
        for (const Json& pj : mj.arr("primitives")) {
            const int mode = static_cast<int>(pj.num("mode", 4));
            if (mode != 4 && mode != 5 && mode != 6) continue;   // points / lines are not used by these assets
            const Json* attrs = pj.get("attributes");
            if (!attrs || !attrs->get("POSITION")) continue;
            GlbPrimitive p;
            p.material = static_cast<int>(pj.num("material", -1));
            int nc = 0;
            if (!rd.floats(static_cast<int>(attrs->num("POSITION")), p.pos, &nc, false)) return false;
            if (nc != 3) return fail(error, "POSITION must be VEC3");
            const size_t nv = p.vertex_count();
            if (attrs->get("NORMAL")) { if (!rd.floats(static_cast<int>(attrs->num("NORMAL")), p.nrm, &nc, false) || nc != 3 || p.nrm.size() != nv * 3) return fail(error, "bad NORMAL accessor"); }
            if (attrs->get("TEXCOORD_0")) { if (!rd.floats(static_cast<int>(attrs->num("TEXCOORD_0")), p.uv, &nc, true) || nc != 2 || p.uv.size() != nv * 2) return fail(error, "bad TEXCOORD_0 accessor"); }
            if (attrs->get("COLOR_0")) {
                std::vector<float> c;
                if (!rd.floats(static_cast<int>(attrs->num("COLOR_0")), c, &nc, true) || (nc != 3 && nc != 4) || c.size() != nv * static_cast<size_t>(nc)) return fail(error, "bad COLOR_0 accessor");
                p.col.resize(nv * 4);
                for (size_t i = 0; i < nv; ++i) { for (int k = 0; k < 3; ++k) p.col[i * 4 + static_cast<size_t>(k)] = c[i * static_cast<size_t>(nc) + static_cast<size_t>(k)]; p.col[i * 4 + 3] = nc == 4 ? c[i * 4 + 3] : 1.f; }
            }
            std::vector<uint32_t> raw;
            if (pj.get("indices")) { if (!rd.indices(static_cast<int>(pj.num("indices")), raw)) return false; }
            else { raw.resize(nv); for (size_t i = 0; i < nv; ++i) raw[i] = static_cast<uint32_t>(i); }
            if (mode == 4) { p.idx = raw; p.idx.resize(p.idx.size() / 3 * 3); }
            else if (mode == 5) { for (size_t i = 2; i < raw.size(); ++i) { if (i & 1) { p.idx.push_back(raw[i - 1]); p.idx.push_back(raw[i - 2]); } else { p.idx.push_back(raw[i - 2]); p.idx.push_back(raw[i - 1]); } p.idx.push_back(raw[i]); } }
            else { for (size_t i = 2; i < raw.size(); ++i) { p.idx.push_back(raw[0]); p.idx.push_back(raw[i - 1]); p.idx.push_back(raw[i]); } }
            for (uint32_t ix : p.idx) if (ix >= nv) return fail(error, "triangle index out of range");
            if (p.nrm.empty() && !p.idx.empty()) {
                // smooth normals from the faces so the renderer always has something sensible
                p.nrm.assign(nv * 3, 0.f);
                for (size_t t = 0; t + 2 < p.idx.size(); t += 3) {
                    const float* a = &p.pos[p.idx[t] * 3]; const float* b = &p.pos[p.idx[t + 1] * 3]; const float* c = &p.pos[p.idx[t + 2] * 3];
                    const float ux = b[0] - a[0], uy = b[1] - a[1], uz = b[2] - a[2], vx = c[0] - a[0], vy = c[1] - a[1], vz = c[2] - a[2];
                    const float nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
                    for (int k = 0; k < 3; ++k) { float* n = &p.nrm[p.idx[t + static_cast<size_t>(k)] * 3]; n[0] += nx; n[1] += ny; n[2] += nz; }
                }
                for (size_t i = 0; i < nv; ++i) { float* n = &p.nrm[i * 3]; const float l = std::sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]); if (l > 1e-12f) { n[0] /= l; n[1] /= l; n[2] /= l; } else { n[0] = 0; n[1] = 1; n[2] = 0; } }
            }
            mesh.prims.push_back(std::move(p));
        }
        out.meshes.push_back(std::move(mesh));
    }

    // ---- nodes (local matrices first, composed to world below) ----
    const auto& njs = root.arr("nodes");
    out.nodes.resize(njs.size());
    for (size_t i = 0; i < njs.size(); ++i) {
        const Json& nj = njs[i];
        GlbNode& n = out.nodes[i];
        n.name = nj.str("name");
        n.mesh = nj.get("mesh") ? static_cast<int>(nj.num("mesh")) : -1;
        if (n.mesh >= static_cast<int>(out.meshes.size())) return fail(error, "node mesh index out of range");
        for (const Json& c : nj.arr("children")) n.children.push_back(static_cast<int>(c.n));
        if (const Json* mj = nj.get("matrix")) { float m[16]; mat_identity(m); read_vec(mj, m, 16); std::memcpy(n.world, m, sizeof(m)); }
        else {
            float t[3] = {0, 0, 0}, q[4] = {0, 0, 0, 1}, s[3] = {1, 1, 1};
            read_vec(nj.get("translation"), t, 3); read_vec(nj.get("rotation"), q, 4); read_vec(nj.get("scale"), s, 3);
            mat_trs(t, q, s, n.world);
        }
    }
    for (size_t i = 0; i < out.nodes.size(); ++i)
        for (int c : out.nodes[i].children)
            if (c >= 0 && static_cast<size_t>(c) < out.nodes.size()) out.nodes[static_cast<size_t>(c)].parent = static_cast<int>(i);

    // scene roots
    {
        const auto& scenes = root.arr("scenes");
        const size_t si = static_cast<size_t>(root.num("scene", 0));
        if (si < scenes.size()) for (const Json& r : scenes[si].arr("nodes")) out.roots.push_back(static_cast<int>(r.n));
        if (out.roots.empty()) for (size_t i = 0; i < out.nodes.size(); ++i) if (out.nodes[i].parent < 0) out.roots.push_back(static_cast<int>(i));
    }
    for (int r : out.roots) if (r >= 0 && static_cast<size_t>(r) < out.nodes.size()) compute_world(out, r, nullptr, 0);

    // ---- bounds over world-space positions of every mesh node ----
    for (const GlbNode& n : out.nodes) {
        if (n.mesh < 0) continue;
        for (const GlbPrimitive& p : out.meshes[static_cast<size_t>(n.mesh)].prims) {
            out.total_vertices += p.vertex_count();
            out.total_triangles += p.triangle_count();
            for (size_t i = 0; i < p.vertex_count(); ++i) {
                const float* v = &p.pos[i * 3];
                const float w[3] = {n.world[0] * v[0] + n.world[4] * v[1] + n.world[8] * v[2] + n.world[12],
                                    n.world[1] * v[0] + n.world[5] * v[1] + n.world[9] * v[2] + n.world[13],
                                    n.world[2] * v[0] + n.world[6] * v[1] + n.world[10] * v[2] + n.world[14]};
                for (int k = 0; k < 3; ++k) {
                    if (!out.has_bounds) { out.bmin[k] = out.bmax[k] = w[k]; }
                    else { if (w[k] < out.bmin[k]) out.bmin[k] = w[k]; if (w[k] > out.bmax[k]) out.bmax[k] = w[k]; }
                }
                out.has_bounds = true;
            }
        }
    }
    return true;
}

bool glb_load_file(const std::string& path, GlbModel& out, std::string* error, const GlbParseOptions& opt) {
    std::FILE* f = std::fopen(path.c_str(), "rb");
    if (!f) return fail(error, "cannot open file");
    std::fseek(f, 0, SEEK_END);
    const long len = std::ftell(f);
    std::fseek(f, 0, SEEK_SET);
    if (len <= 0) { std::fclose(f); return fail(error, "empty file"); }
    std::vector<uint8_t> buf(static_cast<size_t>(len));
    const size_t got = std::fread(buf.data(), 1, buf.size(), f);
    std::fclose(f);
    if (got != buf.size()) return fail(error, "short read");
    return glb_parse(buf.data(), buf.size(), out, error, opt);
}

} // namespace dfl
