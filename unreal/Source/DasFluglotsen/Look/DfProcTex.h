// Plain C++ (NO Unreal includes): tileable procedural texture generators for the runtime material library.
// Tested by unreal/Tools/coretests/tests/test_look_tex.cpp.
//
// Every texture family produces TWO images of the same size:
//   albedo : BGRA8, sRGB-encoded colour (alpha 255).  Linear mean colour is reported in Field::mean so materials can use
//            detail = albedo / mean (a ~1.0 multiplier) on top of the vertex colour.
//   data   : BGRA8, linear.  R = tangent-space normal x (0.5 = flat), G = normal y, B = roughness, A = height (0..1).
// Bytes are stored in B,G,R,A memory order (what Unreal's PF_B8G8R8A8 / TSF_BGRA8 expect).
//
// All noise is periodic in u and v with period 1 (hash lattices wrap), so the textures tile seamlessly.
#pragma once
#include <cmath>
#include <cstdint>
#include <vector>

namespace dflook {
namespace tex {

// ------------------------------------------------------------------------------------------------ small math
inline float sat01(float v) { return v < 0.f ? 0.f : (v > 1.f ? 1.f : v); }
inline float mixf(float a, float b, float t) { return a + (b - a) * t; }
inline float ramp(float x, float a, float b) { return sat01((x - a) / (b - a)); }
inline float contrastf(float x, float k) { return 0.5f + (x - 0.5f) * k; }

inline uint32_t hash_u32(uint32_t x)
{
    x ^= x >> 16; x *= 0x7feb352dU; x ^= x >> 15; x *= 0x846ca68bU; x ^= x >> 16;
    return x;
}
inline uint32_t hash_cell(int ix, int iy, uint32_t seed)
{
    return hash_u32(static_cast<uint32_t>(ix) * 0x9E3779B1U ^ hash_u32(static_cast<uint32_t>(iy) + seed * 0x85EBCA6BU + 0x1234567U));
}
inline float hash01(int ix, int iy, uint32_t seed) { return static_cast<float>(hash_cell(ix, iy, seed) & 0xFFFFFFu) / 16777216.f; }
inline int wrapi(int i, int n) { const int m = i % n; return m < 0 ? m + n : m; }
inline float fade5(float t) { return t * t * t * (t * (t * 6.f - 15.f) + 10.f); }

/** Periodic value noise, result in [0,1]. u,v in [0,1) wrap with period 1; cx,cy = lattice cells per tile. */
inline float vnoise(float u, float v, int cx, int cy, uint32_t seed)
{
    const float x = u * static_cast<float>(cx), y = v * static_cast<float>(cy);
    const float fxl = std::floor(x), fyl = std::floor(y);
    const int xi = static_cast<int>(fxl), yi = static_cast<int>(fyl);
    const float fx = fade5(x - fxl), fy = fade5(y - fyl);
    const int x0 = wrapi(xi, cx), x1 = wrapi(xi + 1, cx), y0 = wrapi(yi, cy), y1 = wrapi(yi + 1, cy);
    const float a = hash01(x0, y0, seed), b = hash01(x1, y0, seed), c = hash01(x0, y1, seed), d = hash01(x1, y1, seed);
    return mixf(mixf(a, b, fx), mixf(c, d, fx), fy);
}

/** Fractal sum of vnoise (lacunarity 2), normalised to [0,1]. */
inline float fbm(float u, float v, int cx, int cy, int octaves, uint32_t seed, float gain = 0.5f)
{
    float sum = 0.f, amp = 1.f, norm = 0.f;
    for (int o = 0; o < octaves; ++o)
    {
        sum += amp * vnoise(u, v, cx, cy, seed + static_cast<uint32_t>(o) * 131u);
        norm += amp;
        amp *= gain;
        cx *= 2; cy *= 2;
    }
    return sum / norm;
}

struct Worley { float f1, f2; float id; };   // distances in cell units; id = hash01 of the nearest cell

/** Periodic cellular noise with c cells per tile. */
inline Worley worley(float u, float v, int c, uint32_t seed)
{
    const float x = u * static_cast<float>(c), y = v * static_cast<float>(c);
    const int xi = static_cast<int>(std::floor(x)), yi = static_cast<int>(std::floor(y));
    float f1 = 8.f, f2 = 8.f, id = 0.f;
    for (int dy = -1; dy <= 1; ++dy)
    {
        for (int dx = -1; dx <= 1; ++dx)
        {
            const int cxi = xi + dx, cyi = yi + dy;
            const int wx = wrapi(cxi, c), wy = wrapi(cyi, c);
            const float px = static_cast<float>(cxi) + 0.12f + 0.76f * hash01(wx, wy, seed);
            const float py = static_cast<float>(cyi) + 0.12f + 0.76f * hash01(wx, wy, seed + 7919u);
            const float ddx = px - x, ddy = py - y;
            const float d = std::sqrt(ddx * ddx + ddy * ddy);
            if (d < f1) { f2 = f1; f1 = d; id = hash01(wx, wy, seed + 104729u); }
            else if (d < f2) { f2 = d; }
        }
    }
    return { f1, f2, id };
}

// ------------------------------------------------------------------------------------------------ texture families
enum class Kind : int { Asphalt = 0, Concrete, Grass, Dirt, Rock, Roof, Facade, Water, Stars, Count };

inline const char* kind_name(Kind k)
{
    switch (k)
    {
    case Kind::Asphalt: return "Asphalt"; case Kind::Concrete: return "Concrete"; case Kind::Grass: return "Grass";
    case Kind::Dirt: return "Dirt";       case Kind::Rock: return "Rock";         case Kind::Roof: return "Roof";
    case Kind::Facade: return "Facade";   case Kind::Water: return "Water";       case Kind::Stars: return "Stars";
    default: return "?";
    }
}

/** Strength used when turning the height field into the normal map (water is smooth and wavy, rock is deep). */
inline float kind_normal_k(Kind k)
{
    switch (k)
    {
    case Kind::Asphalt: return 5.f; case Kind::Concrete: return 4.f; case Kind::Grass: return 4.f; case Kind::Dirt: return 6.f;
    case Kind::Rock: return 7.f;    case Kind::Roof: return 6.f;     case Kind::Facade: return 4.f; case Kind::Water: return 9.f;
    default: return 4.f;
    }
}

struct Field
{
    int n = 0;
    std::vector<float> r, g, b, rough, h;   // linear albedo, roughness 0..1, height 0..1
    double mean[3] = { 0.5, 0.5, 0.5 };      // linear mean albedo (set by finish())

    void init(int size)
    {
        n = size;
        const size_t count = static_cast<size_t>(size) * static_cast<size_t>(size);
        r.assign(count, 0.f); g.assign(count, 0.f); b.assign(count, 0.f); rough.assign(count, 0.8f); h.assign(count, 0.5f);
    }
};

namespace detail {

struct Px { float r, g, b, rough, h; };

inline Px asphalt(float u, float v)
{
    const float grain = fbm(u, v, 128, 128, 2, 11u);
    const float grain2 = fbm(u, v, 256, 256, 1, 12u);
    const float meso = fbm(u, v, 24, 24, 3, 13u);
    const float macro = fbm(u, v, 4, 4, 4, 14u);
    const Worley w = worley(u, v, 5, 21u);
    const float gate = ramp(fbm(u, v, 3, 3, 3, 22u), 0.45f, 0.62f);
    const float crack = (1.f - ramp(w.f2 - w.f1, 0.f, 0.05f)) * gate;
    const Worley w2 = worley(u, v, 19, 31u);
    const float hair = (1.f - ramp(w2.f2 - w2.f1, 0.f, 0.03f)) * ramp(fbm(u, v, 4, 4, 3, 32u), 0.52f, 0.7f);
    const float stain = ramp(fbm(u, v, 3, 3, 4, 23u), 0.56f, 0.7f);
    const float cr = crack > hair ? crack : hair;

    float hgt = 0.45f * grain + 0.25f * grain2 + 0.20f * meso + 0.10f * macro;
    hgt = sat01(contrastf(hgt, 2.4f) - cr * 0.45f);
    float base = 0.10f * (0.70f + 0.60f * grain) * (0.84f + 0.32f * macro);
    base *= (1.f - 0.45f * stain);
    base *= (1.f - 0.62f * cr);
    const float sparkle = std::pow(grain2, 6.f) * 0.05f;
    base += sparkle;
    Px p;
    p.r = base * 0.99f; p.g = base; p.b = base * 1.04f;
    p.rough = sat01(0.86f - 0.18f * stain + 0.08f * cr + (0.5f - grain) * 0.14f);
    p.h = hgt;
    return p;
}

inline Px concrete(float u, float v)
{
    const float mott = fbm(u, v, 5, 5, 5, 41u);
    const float fine = fbm(u, v, 64, 64, 3, 42u);
    const float pore = ramp(fbm(u, v, 200, 200, 1, 43u), 0.74f, 0.88f);
    const Worley w = worley(u, v, 4, 44u);
    const float crack = (1.f - ramp(w.f2 - w.f1, 0.f, 0.02f)) * ramp(fbm(u, v, 3, 3, 3, 45u), 0.5f, 0.66f);
    const float streak = fbm(u, v, 3, 14, 3, 46u);
    float base = 0.34f * (0.82f + 0.36f * mott) * (0.92f + 0.16f * fine);
    base *= (1.f - 0.35f * pore) * (1.f - 0.5f * crack);
    base *= (0.9f + 0.2f * streak);
    Px p;
    p.r = base * 1.00f; p.g = base * 0.99f; p.b = base * 0.96f;
    p.rough = sat01(0.72f + 0.14f * fine - 0.12f * ramp(streak, 0.6f, 0.8f) + 0.08f * crack);
    p.h = sat01(0.5f * fine + 0.25f * mott + 0.25f - 0.3f * pore - 0.4f * crack);
    return p;
}

inline Px grass(float u, float v)
{
    const float clump = fbm(u, v, 24, 24, 3, 51u);
    const float blade = fbm(u, v, 200, 200, 2, 52u);
    const float blade2 = fbm(u, v, 256, 128, 1, 53u);
    const float dry = ramp(fbm(u, v, 4, 4, 4, 54u), 0.55f, 0.75f);
    const float bl = 0.6f * blade + 0.4f * blade2;
    const float shade = 0.55f + 0.9f * clump * (0.5f + 0.7f * bl);
    const float gr = 0.05f * shade, gg = 0.11f * shade, gb = 0.03f * shade;
    const float dr = 0.16f * (0.7f + 0.6f * bl), dg = 0.14f * (0.7f + 0.6f * bl), db = 0.06f * (0.7f + 0.6f * bl);
    const float k = dry * 0.6f;
    Px p;
    p.r = mixf(gr, dr, k); p.g = mixf(gg, dg, k); p.b = mixf(gb, db, k);
    p.rough = sat01(0.86f + 0.10f * bl);
    p.h = sat01(0.6f * bl + 0.4f * clump);
    return p;
}

inline Px dirt(float u, float v)
{
    const float broad = fbm(u, v, 6, 6, 4, 61u);
    const float fine = fbm(u, v, 80, 80, 2, 62u);
    const Worley w = worley(u, v, 36, 63u);
    const float bump = sat01(1.f - w.f1 / 0.5f);
    const Worley wc = worley(u, v, 5, 64u);
    const float crack = (1.f - ramp(wc.f2 - wc.f1, 0.f, 0.035f)) * ramp(fbm(u, v, 3, 3, 3, 65u), 0.5f, 0.68f);
    const float peb = 0.75f + 0.5f * w.id;
    float s = (0.7f + 0.6f * broad) * (0.85f + 0.3f * fine);
    s *= mixf(1.f, peb, bump * 0.7f);
    s *= (1.f - 0.5f * crack);
    Px p;
    p.r = 0.20f * s; p.g = 0.14f * s; p.b = 0.085f * s;
    p.rough = sat01(0.90f + 0.06f * fine - 0.10f * bump);
    p.h = sat01(0.3f * broad + 0.2f * fine + 0.5f * bump - 0.4f * crack);
    return p;
}

inline Px rock(float u, float v)
{
    const float warp = fbm(u, v, 3, 3, 3, 71u);
    const float strata = 0.5f + 0.5f * std::sin(6.2831853f * (6.f * v + 2.f * warp));
    const Worley w = worley(u, v, 6, 72u);
    const float crack = 1.f - ramp(w.f2 - w.f1, 0.f, 0.05f);
    const float speck = fbm(u, v, 150, 150, 2, 73u);
    const float broad = fbm(u, v, 9, 9, 4, 74u);
    float s = (0.7f + 0.5f * broad) * (0.85f + 0.3f * strata) * (0.9f + 0.2f * speck);
    s *= (1.f - 0.55f * crack);
    Px p;
    p.r = 0.20f * s; p.g = 0.19f * s; p.b = 0.18f * s;
    p.rough = sat01(0.78f + 0.14f * speck - 0.05f * strata);
    p.h = sat01(0.4f * strata + 0.3f * fbm(u, v, 20, 20, 4, 75u) + 0.3f * speck - 0.6f * crack + 0.2f);
    return p;
}

inline Px roof(float u, float v)
{
    const Worley w = worley(u, v, 70, 81u);
    const float bump = sat01(1.f - w.f1 / 0.5f);
    const float fu = u * 4.f - std::floor(u * 4.f);
    const float du = fu < 1.f - fu ? fu : 1.f - fu;
    const float seam = 1.f - ramp(du, 0.f, 0.012f);
    const float stain = fbm(u, v, 5, 5, 4, 82u);
    const float s = (0.7f + 0.6f * w.id) * (0.85f + 0.3f * stain) * (1.f - 0.45f * seam);
    Px p;
    p.r = 0.17f * s * 1.02f; p.g = 0.17f * s; p.b = 0.17f * s * 0.97f;
    p.rough = sat01(0.85f - 0.1f * bump);
    p.h = sat01(0.7f * bump + 0.25f * stain - 0.5f * seam);
    return p;
}

inline Px facade(float u, float v)
{
    const float fine = fbm(u, v, 40, 40, 3, 91u);
    const float mott = fbm(u, v, 5, 2, 3, 92u);
    const float streak = fbm(u, v, 14, 3, 3, 93u);
    const float fu = u * 4.f - std::floor(u * 4.f), fv = v * 4.f - std::floor(v * 4.f);
    const float du = fu < 1.f - fu ? fu : 1.f - fu, dv = fv < 1.f - fv ? fv : 1.f - fv;
    const float joint = 1.f - ramp(du < dv ? du : dv, 0.f, 0.008f);
    const float s = 0.5f * (0.88f + 0.24f * fine) * (0.9f + 0.2f * mott) * (0.9f + 0.2f * streak) * (1.f - 0.3f * joint);
    Px p;
    p.r = s; p.g = s * 0.99f; p.b = s * 0.97f;
    p.rough = sat01(0.80f + 0.08f * fine + 0.06f * joint);
    p.h = sat01(0.5f * fine + 0.3f * mott + 0.2f - 0.5f * joint);
    return p;
}

inline Px water(float u, float v)
{
    const float hgt = 0.5f * fbm(u, v, 6, 6, 3, 101u) + 0.3f * fbm(u, v, 16, 16, 3, 102u) + 0.2f * fbm(u, v, 40, 40, 2, 103u);
    Px p;
    p.r = 0.02f; p.g = 0.05f; p.b = 0.06f;
    p.rough = 0.04f;
    p.h = sat01(contrastf(hgt, 1.8f));
    return p;
}

inline Px stars(float u, float v)
{
    Px p;
    const Worley w = worley(u, v, 72, 111u);
    const float present = w.id > 0.72f ? 1.f : 0.f;
    const float mag = 0.25f + 0.75f * std::pow(sat01((w.id - 0.72f) / 0.28f), 3.f);
    const float core = 1.f - ramp(w.f1, 0.f, 0.17f);
    const float star = present * mag * core * core;
    const float milky = ramp(fbm(u, v, 3, 3, 5, 112u), 0.45f, 0.75f) * 0.035f;
    const float tint = hash01(static_cast<int>(w.id * 9973.f), 3, 113u);
    p.r = star * (0.85f + 0.3f * tint) + milky * 0.9f;
    p.g = star * 0.95f + milky;
    p.b = star * (1.15f - 0.3f * tint) + milky * 1.1f;
    p.rough = 1.f;
    p.h = 0.5f;
    return p;
}

} // namespace detail

/** Generates rows [y0,y1) of a texture family (thread-safe over disjoint rows once Field::init was called). */
inline void fill_rows(Kind kind, Field& f, int y0, int y1)
{
    const float inv = 1.f / static_cast<float>(f.n);
    for (int y = y0; y < y1; ++y)
    {
        const float v = (static_cast<float>(y) + 0.5f) * inv;
        for (int x = 0; x < f.n; ++x)
        {
            const float u = (static_cast<float>(x) + 0.5f) * inv;
            detail::Px p;
            switch (kind)
            {
            case Kind::Asphalt:  p = detail::asphalt(u, v); break;
            case Kind::Concrete: p = detail::concrete(u, v); break;
            case Kind::Grass:    p = detail::grass(u, v); break;
            case Kind::Dirt:     p = detail::dirt(u, v); break;
            case Kind::Rock:     p = detail::rock(u, v); break;
            case Kind::Roof:     p = detail::roof(u, v); break;
            case Kind::Facade:   p = detail::facade(u, v); break;
            case Kind::Water:    p = detail::water(u, v); break;
            default:             p = detail::stars(u, v); break;
            }
            const size_t i = static_cast<size_t>(y) * static_cast<size_t>(f.n) + static_cast<size_t>(x);
            f.r[i] = p.r; f.g[i] = p.g; f.b[i] = p.b; f.rough[i] = p.rough; f.h[i] = p.h;
        }
    }
}

inline uint8_t to_byte(float v) { return static_cast<uint8_t>(sat01(v) * 255.f + 0.5f); }
inline float srgb_encode(float c)
{
    c = sat01(c);
    return c <= 0.0031308f ? 12.92f * c : 1.055f * std::pow(c, 1.f / 2.4f) - 0.055f;
}

/**
 * Packs the generated field into the two BGRA8 buffers (size n*n*4 each) and computes the linear mean albedo.
 * Normals come from the height field with wrap-around differences.
 */
inline void finish(Kind kind, Field& f, std::vector<uint8_t>& albedo_bgra, std::vector<uint8_t>& data_bgra)
{
    const int n = f.n;
    const size_t count = static_cast<size_t>(n) * static_cast<size_t>(n);
    albedo_bgra.assign(count * 4u, 255);
    data_bgra.assign(count * 4u, 255);
    const float k = kind_normal_k(kind);
    double sum[3] = { 0, 0, 0 };
    for (int y = 0; y < n; ++y)
    {
        const int ym = wrapi(y - 1, n), yp = wrapi(y + 1, n);
        for (int x = 0; x < n; ++x)
        {
            const int xm = wrapi(x - 1, n), xp = wrapi(x + 1, n);
            const size_t i = static_cast<size_t>(y) * static_cast<size_t>(n) + static_cast<size_t>(x);
            const size_t il = static_cast<size_t>(y) * static_cast<size_t>(n) + static_cast<size_t>(xm);
            const size_t ir = static_cast<size_t>(y) * static_cast<size_t>(n) + static_cast<size_t>(xp);
            const size_t iu = static_cast<size_t>(ym) * static_cast<size_t>(n) + static_cast<size_t>(x);
            const size_t id = static_cast<size_t>(yp) * static_cast<size_t>(n) + static_cast<size_t>(x);
            const float gx = (f.h[ir] - f.h[il]) * k;
            const float gy = (f.h[id] - f.h[iu]) * k;
            const float nx = -gx, ny = -gy;
            const float lr = sat01(f.r[i]), lg = sat01(f.g[i]), lb = sat01(f.b[i]);
            sum[0] += lr; sum[1] += lg; sum[2] += lb;
            uint8_t* a = &albedo_bgra[i * 4u];
            a[0] = to_byte(srgb_encode(lb)); a[1] = to_byte(srgb_encode(lg)); a[2] = to_byte(srgb_encode(lr)); a[3] = 255;
            uint8_t* d = &data_bgra[i * 4u];
            d[0] = to_byte(f.rough[i]);                           // B = roughness
            d[1] = to_byte(0.5f + 0.5f * (ny > 1.f ? 1.f : (ny < -1.f ? -1.f : ny)));   // G = normal y
            d[2] = to_byte(0.5f + 0.5f * (nx > 1.f ? 1.f : (nx < -1.f ? -1.f : nx)));   // R = normal x
            d[3] = to_byte(f.h[i]);                               // A = height
        }
    }
    const double inv = count ? 1.0 / static_cast<double>(count) : 1.0;
    for (int c = 0; c < 3; ++c) { f.mean[c] = sum[c] * inv; if (f.mean[c] < 0.002) { f.mean[c] = 0.002; } }
}

/** Convenience single-threaded generator (tests, tools). */
inline void generate(Kind kind, int size, Field& f, std::vector<uint8_t>& albedo_bgra, std::vector<uint8_t>& data_bgra)
{
    f.init(size);
    fill_rows(kind, f, 0, size);
    finish(kind, f, albedo_bgra, data_bgra);
}

} // namespace tex
} // namespace dflook
