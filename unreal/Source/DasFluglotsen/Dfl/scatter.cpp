#include "scatter.h"
#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstring>

namespace dfl {
namespace world {

// ---- hashing -------------------------------------------------------------------------------------------------
uint32_t hash_u32(uint32_t v)
{
    v ^= v >> 16; v *= 0x7feb352dU; v ^= v >> 15; v *= 0x846ca68bU; v ^= v >> 16;
    return v;
}
float rand01(uint32_t seed) { return static_cast<float>(hash_u32(seed) & 0xFFFFFFu) / 16777216.0f; }

// ---- surface -------------------------------------------------------------------------------------------------
uint8_t classify_surface(float forest, float water, float builtup, float farm, float slope, bool near_water_land)
{
    if (water > 0.5f) { return SurfSeaBed; }
    if (slope >= kRockSlope) { return SurfRock; }
    if (near_water_land) { return SurfSand; }
    if (builtup > 0.5f) { return SurfBuiltUp; }
    if (farm > 0.5f) { return SurfFarmland; }
    if (forest > 0.45f) { return SurfForest; }
    return SurfGrass;
}
float slope_from_gradient(float dx, float dz) { return std::sqrt(dx * dx + dz * dz); }

// ---- 2D helpers ----------------------------------------------------------------------------------------------
double seg_dist(double px, double pz, double ax, double az, double bx, double bz)
{
    const double dx = bx - ax, dz = bz - az;
    const double l2 = dx * dx + dz * dz;
    double t = l2 > 1e-12 ? ((px - ax) * dx + (pz - az) * dz) / l2 : 0.0;
    t = t < 0.0 ? 0.0 : (t > 1.0 ? 1.0 : t);
    const double qx = ax + dx * t - px, qz = az + dz * t - pz;
    return std::sqrt(qx * qx + qz * qz);
}

double polygon_area2(const std::vector<WPt>& p)
{
    double a = 0;
    const size_t n = p.size();
    for (size_t i = 0; i < n; ++i) { const WPt& u = p[i]; const WPt& v = p[(i + 1) % n]; a += u.x * v.z - v.x * u.z; }
    return a;
}

std::vector<double> perimeter_cumulative(const std::vector<WPt>& ring)
{
    std::vector<double> d;
    const size_t n = ring.size();
    d.reserve(n + 1);
    d.push_back(0.0);
    for (size_t i = 0; i < n; ++i)
    {
        const WPt& a = ring[i]; const WPt& b = ring[(i + 1) % n];
        d.push_back(d.back() + std::sqrt((b.x - a.x) * (b.x - a.x) + (b.z - a.z) * (b.z - a.z)));
    }
    return d;
}

std::vector<WPt> clean_ring(const std::vector<WPt>& in)
{
    std::vector<WPt> out;
    out.reserve(in.size());
    for (const WPt& p : in)
    {
        if (!out.empty() && std::fabs(out.back().x - p.x) < 0.01 && std::fabs(out.back().z - p.z) < 0.01) { continue; }
        out.push_back(p);
    }
    while (out.size() > 1 && std::fabs(out.front().x - out.back().x) < 0.01 && std::fabs(out.front().z - out.back().z) < 0.01) { out.pop_back(); }
    return out;
}

static double cross3(const WPt& a, const WPt& b, const WPt& c) { return (b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x); }

void ear_clip(const std::vector<WPt>& in, std::vector<int>& out)
{
    const std::vector<WPt> pts = clean_ring(in);
    const int n = static_cast<int>(pts.size());
    if (n < 3) { return; }
    const double area = polygon_area2(pts);
    if (std::fabs(area) < 1e-6) { return; }

    // Indices refer to the cleaned ring; callers must use clean_ring() for their vertices as well.
    std::vector<int> idx;
    idx.reserve(n);
    for (int i = 0; i < n; ++i) { idx.push_back(area > 0.0 ? i : n - 1 - i); }

    int guard = 0;
    while (idx.size() > 3 && guard++ < n * n)
    {
        bool clipped = false;
        const int m = static_cast<int>(idx.size());
        for (int i = 0; i < m; ++i)
        {
            const int ia = idx[(i + m - 1) % m], ib = idx[i], ic = idx[(i + 1) % m];
            const WPt& a = pts[ia]; const WPt& b = pts[ib]; const WPt& c = pts[ic];
            if (cross3(a, b, c) <= 1e-9) { continue; }
            bool inside = false;
            for (int j = 0; j < m && !inside; ++j)
            {
                const int k = idx[j];
                if (k == ia || k == ib || k == ic) { continue; }
                const WPt& q = pts[k];
                inside = cross3(a, b, q) >= 0.0 && cross3(b, c, q) >= 0.0 && cross3(c, a, q) >= 0.0;
            }
            if (inside) { continue; }
            out.push_back(ia); out.push_back(ib); out.push_back(ic);
            idx.erase(idx.begin() + i);
            clipped = true;
            break;
        }
        if (!clipped)
        {
            for (size_t i = 1; i + 1 < idx.size(); ++i) { out.push_back(idx[0]); out.push_back(idx[i]); out.push_back(idx[i + 1]); }
            return;
        }
    }
    if (idx.size() == 3) { out.push_back(idx[0]); out.push_back(idx[1]); out.push_back(idx[2]); }
}

// ---- roofs ---------------------------------------------------------------------------------------------------
GableFit fit_gable(const std::vector<WPt>& in)
{
    GableFit g;
    const std::vector<WPt> r = clean_ring(in);
    if (r.size() != 4) { return g; }
    double ex[4], ez[4], len[4];
    for (int i = 0; i < 4; ++i)
    {
        const WPt& a = r[i]; const WPt& b = r[(i + 1) % 4];
        ex[i] = b.x - a.x; ez[i] = b.z - a.z; len[i] = std::sqrt(ex[i] * ex[i] + ez[i] * ez[i]);
        if (len[i] < 1.0) { return g; }
    }
    for (int i = 0; i < 4; ++i)
    {
        const int j = (i + 1) % 4;
        const double dot = (ex[i] * ex[j] + ez[i] * ez[j]) / (len[i] * len[j]);
        if (std::fabs(dot) > 0.2) { return g; }
    }
    for (int i = 0; i < 4; ++i) { g.c[i] = r[i]; }
    // short edges: pair (0,2) vs (1,3)
    const double l02 = 0.5 * (len[0] + len[2]), l13 = 0.5 * (len[1] + len[3]);
    g.short_edge_a = (l02 <= l13) ? 0 : 1;
    const int s0 = g.short_edge_a, s1 = (s0 + 2) % 4;
    g.ridge_a = WPt{ 0.5 * (r[s0].x + r[(s0 + 1) % 4].x), 0.5 * (r[s0].z + r[(s0 + 1) % 4].z) };
    g.ridge_b = WPt{ 0.5 * (r[s1].x + r[(s1 + 1) % 4].x), 0.5 * (r[s1].z + r[(s1 + 1) % 4].z) };
    g.width = std::min(l02, l13);
    g.length = std::max(l02, l13);
    g.ok = true;
    return g;
}

float gable_rise(float w)
{
    float r = w * 0.27f;
    if (r < 1.2f) { r = 1.2f; }
    if (r > 4.0f) { r = 4.0f; }
    return r;
}

float building_height(float osm, double area, int kind)
{
    if (osm > 0.f) { return osm; }
    if (kind == 1) { return 18.f; }
    if (kind == 3) { return 14.f; }
    if (kind == 4) { return 12.f; }
    if (area < 120.0) { return 5.5f; }
    if (area < 500.0) { return 8.f; }
    if (area < 2500.0) { return 12.f; }
    return 15.f;
}

// ---- exclusion mask --------------------------------------------------------------------------------------------
ExclusionMask::ExclusionMask(float half_extent_m, float cell_m)
    : half_(half_extent_m), cell_(cell_m < 0.5f ? 0.5f : cell_m)
{
    n_ = static_cast<int>(std::ceil(2.0f * half_ / cell_));
    if (n_ < 1) { n_ = 1; }
    bits_.assign(static_cast<size_t>(n_) * static_cast<size_t>(n_), 0);
}

void ExclusionMask::stamp_circle(double x, double z, double r)
{
    const int x0 = std::max(0, static_cast<int>(std::floor((x - r + half_) / cell_)));
    const int x1 = std::min(n_ - 1, static_cast<int>(std::floor((x + r + half_) / cell_)));
    const int z0 = std::max(0, static_cast<int>(std::floor((z - r + half_) / cell_)));
    const int z1 = std::min(n_ - 1, static_cast<int>(std::floor((z + r + half_) / cell_)));
    const double r2 = r * r;
    for (int iz = z0; iz <= z1; ++iz)
    {
        const double cz = -half_ + (iz + 0.5) * cell_ - z;
        for (int ix = x0; ix <= x1; ++ix)
        {
            const double cx = -half_ + (ix + 0.5) * cell_ - x;
            if (cx * cx + cz * cz <= r2) { bits_[static_cast<size_t>(iz) * n_ + ix] = 1; }
        }
    }
}

void ExclusionMask::stamp_capsule(double ax, double az, double bx, double bz, double r)
{
    const double dx = bx - ax, dz = bz - az;
    const double len = std::sqrt(dx * dx + dz * dz);
    const double step = cell_ * 0.5;
    const int steps = std::max(1, static_cast<int>(std::ceil(len / step)));
    for (int i = 0; i <= steps; ++i)
    {
        const double t = static_cast<double>(i) / steps;
        stamp_circle(ax + dx * t, az + dz * t, r);
    }
}

void ExclusionMask::stamp_polygon(const std::vector<WPt>& ring_in, double margin)
{
    const std::vector<WPt> ring = clean_ring(ring_in);
    const size_t n = ring.size();
    if (n < 3) { return; }
    double minx = ring[0].x, maxx = ring[0].x, minz = ring[0].z, maxz = ring[0].z;
    for (const WPt& p : ring) { minx = std::min(minx, p.x); maxx = std::max(maxx, p.x); minz = std::min(minz, p.z); maxz = std::max(maxz, p.z); }
    const int x0 = std::max(0, static_cast<int>(std::floor((minx + half_) / cell_)));
    const int x1 = std::min(n_ - 1, static_cast<int>(std::floor((maxx + half_) / cell_)));
    const int z0 = std::max(0, static_cast<int>(std::floor((minz + half_) / cell_)));
    const int z1 = std::min(n_ - 1, static_cast<int>(std::floor((maxz + half_) / cell_)));
    for (int iz = z0; iz <= z1; ++iz)
    {
        const double pz = -half_ + (iz + 0.5) * cell_;
        for (int ix = x0; ix <= x1; ++ix)
        {
            const double px = -half_ + (ix + 0.5) * cell_;
            bool in = false;
            for (size_t i = 0, j = n - 1; i < n; j = i++)
            {
                const WPt& a = ring[i]; const WPt& b = ring[j];
                if ((a.z > pz) != (b.z > pz) && px < (b.x - a.x) * (pz - a.z) / (b.z - a.z) + a.x) { in = !in; }
            }
            if (in) { bits_[static_cast<size_t>(iz) * n_ + ix] = 1; }
        }
    }
    for (size_t i = 0; i < n; ++i) { const WPt& a = ring[i]; const WPt& b = ring[(i + 1) % n]; stamp_capsule(a.x, a.z, b.x, b.z, margin); }
}

bool ExclusionMask::blocked(double x, double z) const
{
    const int ix = static_cast<int>(std::floor((x + half_) / cell_));
    const int iz = static_cast<int>(std::floor((z + half_) / cell_));
    if (ix < 0 || iz < 0 || ix >= n_ || iz >= n_) { return false; }
    return bits_[static_cast<size_t>(iz) * n_ + ix] != 0;
}

// ---- tree scatter ----------------------------------------------------------------------------------------------
namespace {
struct Cand { TreeSpec t; float key; };
}

void scatter_trees(const uint8_t* rgba, int lc_size, const ExclusionMask* excl, const ScatterParams& prm, std::vector<TreeSpec>& out)
{
    out.clear();
    if (!rgba || lc_size < 2 || prm.max_trees <= 0 || prm.radius_m <= 0.f) { return; }
    const float cell = prm.cell_m < 1.f ? 1.f : prm.cell_m;
    const int nc = static_cast<int>(std::ceil(2.0f * prm.radius_m / cell));
    const float r2max = prm.radius_m * prm.radius_m;
    std::vector<Cand> cand;
    cand.reserve(static_cast<size_t>(prm.max_trees) * 2);

    for (int iz = 0; iz < nc; ++iz)
    {
        for (int ix = 0; ix < nc; ++ix)
        {
            const uint32_t h = hash_u32(static_cast<uint32_t>(ix) * 73856093u ^ static_cast<uint32_t>(iz) * 19349663u ^ prm.seed * 83492791u);
            const float jx = rand01(h ^ 0x1111u), jz = rand01(h ^ 0x2222u);
            const float x = -prm.radius_m + (ix + jx) * cell;
            const float z = -prm.radius_m + (iz + jz) * cell;
            if (x * x + z * z > r2max) { continue; }
            const float u = (x + prm.lc_half_m) / (2.f * prm.lc_half_m);
            const float v = (z + prm.lc_half_m) / (2.f * prm.lc_half_m);
            if (u <= 0.f || u >= 1.f || v <= 0.f || v >= 1.f) { continue; }
            const int col = std::min(lc_size - 1, static_cast<int>(u * lc_size));
            const int row = std::min(lc_size - 1, static_cast<int>(v * lc_size));
            const uint8_t* px = rgba + (static_cast<size_t>(row) * lc_size + col) * 4;
            const float f = px[0] / 255.f, w = px[1] / 255.f, b = px[2] / 255.f;
            if (w > 0.5f) { continue; }
            float p = prm.grass_p;
            if (f > 0.2f) { p = prm.forest_p * f; }
            else if (b > 0.3f) { p = prm.city_p * b; }
            if (rand01(h ^ 0x3333u) >= p) { continue; }
            if (excl && excl->blocked(x, z)) { continue; }

            TreeSpec t;
            t.x = x; t.z = z;
            t.scale = 0.75f + 0.5f * rand01(h ^ 0x4444u);
            t.yaw = 360.f * rand01(h ^ 0x5555u);
            const float rv = rand01(h ^ 0x6666u);
            if (f > 0.3f) { t.variant = static_cast<uint8_t>(rv < 0.55f ? TreeConifer : TreeBroadleaf); }
            else if (b > 0.3f) { t.variant = static_cast<uint8_t>(rv < 0.7f ? TreeBroadleaf : TreeBush); }
            else { t.variant = static_cast<uint8_t>(rv < 0.5f ? TreeBush : TreeBroadleaf); }
            Cand c;
            c.t = t;
            c.key = std::sqrt(x * x + z * z) / prm.radius_m * 0.8f + rand01(h ^ 0x7777u) * 0.4f;
            cand.push_back(c);
        }
    }
    const size_t cap = static_cast<size_t>(prm.max_trees);
    if (cand.size() > cap)
    {
        std::nth_element(cand.begin(), cand.begin() + static_cast<std::ptrdiff_t>(cap), cand.end(), [](const Cand& a, const Cand& b) { return a.key < b.key; });
        cand.resize(cap);
    }
    out.reserve(cand.size());
    for (const Cand& c : cand) { out.push_back(c.t); }
}

// ---- runway markings -------------------------------------------------------------------------------------------
void runway_markings(float length, float width, bool precision, std::vector<MarkRect>& out)
{
    if (length < 300.f || width < 8.f) { return; }
    const float half = length * 0.5f;
    // Edge lines.
    const float edge_w = width >= 45.f ? 0.9f : 0.45f;
    const float edge_lat = width * 0.5f - 1.5f - edge_w * 0.5f;
    out.push_back({ 0.f, edge_lat, length, edge_w });
    out.push_back({ 0.f, -edge_lat, length, edge_w });

    // Threshold stripes at both ends (ICAO count by width).
    int total = 4;
    if (width >= 54.f) { total = 16; } else if (width >= 40.f) { total = 12; } else if (width >= 27.f) { total = 8; } else if (width >= 20.f) { total = 6; }
    const int per_side = total / 2;
    const float pitch = (width * 0.5f - 1.8f - 1.0f) / per_side;
    for (int end = 0; end < 2; ++end)
    {
        const float sgn = end == 0 ? 1.f : -1.f;                 // inward direction
        const float base = end == 0 ? -half : half;
        const float along = base + sgn * (12.f + 15.f);
        for (int j = 0; j < per_side; ++j)
        {
            const float lat = 1.8f + (j + 0.5f) * pitch;
            out.push_back({ along, lat, 30.f, pitch * 0.5f });
            out.push_back({ along, -lat, 30.f, pitch * 0.5f });
        }
    }

    // Aiming points (300 m, or 150 m on short runways) and touchdown-zone bars.
    for (int end = 0; end < 2; ++end)
    {
        const float sgn = end == 0 ? 1.f : -1.f;
        const float base = end == 0 ? -half : half;
        const float aim = length >= 1500.f ? 300.f : 150.f;
        const float aim_len = length >= 2400.f ? 45.f : 30.f;
        const float lat = std::max(width * 0.2f, 5.f);
        out.push_back({ base + sgn * (aim + aim_len * 0.5f), lat, aim_len, std::min(6.f, width * 0.1f) });
        out.push_back({ base + sgn * (aim + aim_len * 0.5f), -lat, aim_len, std::min(6.f, width * 0.1f) });
        if (precision && length >= 1800.f)
        {
            static const float dist[4] = { 450.f, 600.f, 750.f, 900.f };
            static const int pairs[4] = { 3, 2, 2, 1 };
            for (int k = 0; k < 4; ++k)
            {
                if (dist[k] > half - 150.f) { continue; }
                for (int j = 0; j < pairs[k]; ++j)
                {
                    const float l = lat + 4.5f + 3.0f * j;
                    if (l > width * 0.5f - 3.f) { continue; }
                    out.push_back({ base + sgn * (dist[k] + 11.25f), l, 22.5f, 1.8f });
                    out.push_back({ base + sgn * (dist[k] + 11.25f), -l, 22.5f, 1.8f });
                }
            }
        }
    }

    // Centreline dashes: 30 m on, 20 m off, clear of the threshold areas.
    for (float d = -half + 150.f; d + 30.f <= half - 150.f; d += 50.f)
    {
        out.push_back({ d + 15.f, 0.f, 30.f, width >= 45.f ? 0.9f : 0.45f });
    }
}

namespace {
// Seven-segment glyphs: bit0 a(top) 1 b(top right) 2 c(bottom right) 3 d(bottom) 4 e(bottom left) 5 f(top left) 6 g(middle)
uint8_t glyph_mask(char ch)
{
    switch (ch)
    {
    case '0': return 0x3F; case '1': return 0x06; case '2': return 0x5B; case '3': return 0x4F; case '4': return 0x66;
    case '5': return 0x6D; case '6': return 0x7D; case '7': return 0x07; case '8': return 0x7F; case '9': return 0x6F;
    case 'L': return 0x38;  // f e d
    case 'C': return 0x39;  // a f e d
    case 'R': return 0x73;  // a b f e g (+ leg handled separately)
    default: return 0;
    }
}
// Appends the glyph's rectangles in a local frame: x to the right [0,W], y up [0,H].
void glyph_rects(char ch, float W, float H, float t, float ox, float oy, std::vector<MarkRect>& up_right)
{
    const uint8_t m = glyph_mask(ch);
    auto add = [&](float x0, float y0, float x1, float y1) { up_right.push_back({ oy + 0.5f * (y0 + y1), ox + 0.5f * (x0 + x1), y1 - y0, x1 - x0 }); };
    const float hh = H * 0.5f;
    if (m & 0x01) { add(0, H - t, W, H); }
    if (m & 0x02) { add(W - t, hh, W, H); }
    if (m & 0x04) { add(W - t, 0, W, hh); }
    if (m & 0x08) { add(0, 0, W, t); }
    if (m & 0x10) { add(0, 0, t, hh); }
    if (m & 0x20) { add(0, hh, t, H); }
    if (m & 0x40) { add(0, hh - t * 0.5f, W, hh + t * 0.5f); }
    if (ch == 'R') { add(W - t, 0, W, H * 0.4f); }
}
} // namespace

void runway_designator(const char* text, float length, bool is_end_a, std::vector<MarkRect>& out)
{
    if (!text || !text[0]) { return; }
    const float W = 3.6f, H = 9.f, T = 0.9f, gap = 1.8f;
    // Split into the digit row and the letter row.
    char digits[4] = { 0, 0, 0, 0 };
    char letter = 0;
    int nd = 0;
    for (const char* p = text; *p; ++p)
    {
        if (*p >= '0' && *p <= '9') { if (nd < 2) { digits[nd++] = *p; } }
        else if (*p == 'L' || *p == 'R' || *p == 'C') { letter = *p; }
    }
    const float half = length * 0.5f;
    // First row starts 12 m beyond the 30 m threshold stripes.
    const float row1 = 12.f + 30.f + 12.f;
    const float row2 = row1 + H + 6.f;
    std::vector<MarkRect> loc;  // (along = up, lat = right) in the local glyph frame, origin at the row start
    if (nd > 0)
    {
        const float total = nd * W + (nd - 1) * gap;
        for (int i = 0; i < nd; ++i) { glyph_rects(digits[i], W, H, T, -total * 0.5f + i * (W + gap), row1, loc); }
    }
    if (letter) { glyph_rects(letter, W, H, T, -W * 0.5f, row2, loc); }
    for (const MarkRect& r : loc)
    {
        // The pilot looking along the landing direction sees "up" pointing away from the threshold.
        if (is_end_a) { out.push_back({ -half + r.along, r.lat, r.len, r.wid }); }
        else { out.push_back({ half - r.along, -r.lat, r.len, r.wid }); }
    }
}

} // namespace world
} // namespace dfl
