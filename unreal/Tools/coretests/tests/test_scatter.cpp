// Tests for Dfl/scatter.h (gfx-world math): surface ids, ear clipping, gable fit, exclusion mask, tree scatter, runway markings.
#include "scatter.h"
#include "tests/test_main.h"
#include <cmath>
#include <vector>

using namespace dfl::world;

static std::vector<WPt> rect(double x0, double z0, double x1, double z1) { return { {x0, z0}, {x1, z0}, {x1, z1}, {x0, z1} }; }

DFL_TEST(scatter_surface_ids)
{
    DFL_CHECK(classify_surface(0, 0, 0, 0, 0.f, false) == SurfGrass);
    DFL_CHECK(classify_surface(0.9f, 0, 0, 0, 0.f, false) == SurfForest);
    DFL_CHECK(classify_surface(0, 0, 0, 0.8f, 0.f, false) == SurfFarmland);
    DFL_CHECK(classify_surface(0, 0, 0.8f, 0, 0.f, false) == SurfBuiltUp);
    DFL_CHECK(classify_surface(0, 0, 0, 0, 0.f, true) == SurfSand);
    DFL_CHECK(classify_surface(0.9f, 0, 0, 0, 0.7f, true) == SurfRock);   // steep wins over everything on land
    DFL_CHECK(classify_surface(0, 1.f, 0, 0, 0.9f, false) == SurfSeaBed); // water wins over slope
    DFL_CHECK_NEAR(slope_from_gradient(0.3f, 0.4f), 0.5, 1e-6);
}

DFL_TEST(scatter_ear_clip_square_and_concave)
{
    std::vector<int> idx;
    ear_clip(rect(0, 0, 10, 10), idx);
    DFL_CHECK(idx.size() == 6);
    // L shape (concave), area 3: 6 vertices -> 4 triangles.
    const std::vector<WPt> l = { {0, 0}, {2, 0}, {2, 1}, {1, 1}, {1, 2}, {0, 2} };
    idx.clear();
    ear_clip(l, idx);
    DFL_CHECK(idx.size() == 12);
    double area = 0;
    for (size_t i = 0; i + 2 < idx.size(); i += 3)
    {
        const WPt& a = l[idx[i]]; const WPt& b = l[idx[i + 1]]; const WPt& c = l[idx[i + 2]];
        area += 0.5 * ((b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x));
    }
    DFL_CHECK_NEAR(area, 3.0, 1e-9);
    // Clockwise input and a closing duplicate still triangulate.
    std::vector<WPt> cw = { {0, 0}, {0, 10}, {10, 10}, {10, 0}, {0, 0} };
    idx.clear();
    ear_clip(cw, idx);
    DFL_CHECK(idx.size() == 6);
}

DFL_TEST(scatter_perimeter_and_clean_ring)
{
    const std::vector<WPt> r = rect(0, 0, 4, 3);
    const std::vector<double> d = perimeter_cumulative(r);
    DFL_CHECK(d.size() == 5);
    DFL_CHECK_NEAR(d[1], 4.0, 1e-9);
    DFL_CHECK_NEAR(d[2], 7.0, 1e-9);
    DFL_CHECK_NEAR(d[4], 14.0, 1e-9);
    std::vector<WPt> closed = r; closed.push_back(r[0]); closed.insert(closed.begin() + 1, r[0]);
    DFL_CHECK(clean_ring(closed).size() == 4);
}

DFL_TEST(scatter_gable_fit)
{
    GableFit g = fit_gable(rect(0, 0, 12, 6));
    DFL_CHECK(g.ok);
    DFL_CHECK_NEAR(g.length, 12.0, 1e-9);
    DFL_CHECK_NEAR(g.width, 6.0, 1e-9);
    // ridge runs along the long axis: both ends at z = 3, x = 0 and 12
    const double lo = std::fmin(g.ridge_a.x, g.ridge_b.x), hi = std::fmax(g.ridge_a.x, g.ridge_b.x);
    DFL_CHECK_NEAR(lo, 0.0, 1e-9); DFL_CHECK_NEAR(hi, 12.0, 1e-9);
    DFL_CHECK_NEAR(g.ridge_a.z, 3.0, 1e-9); DFL_CHECK_NEAR(g.ridge_b.z, 3.0, 1e-9);
    // tall narrow footprint: ridge along z
    g = fit_gable(rect(0, 0, 5, 20));
    DFL_CHECK(g.ok); DFL_CHECK_NEAR(g.ridge_a.x, 2.5, 1e-9);
    // a trapezoid and a triangle are not gables
    DFL_CHECK(!fit_gable({ {0, 0}, {10, 0}, {8, 6}, {2, 6} }).ok);
    DFL_CHECK(!fit_gable({ {0, 0}, {10, 0}, {5, 6} }).ok);
    DFL_CHECK_NEAR(gable_rise(6.f), 1.62, 1e-4);
    DFL_CHECK_NEAR(gable_rise(1.f), 1.2, 1e-6);
    DFL_CHECK_NEAR(gable_rise(40.f), 4.0, 1e-6);
}

DFL_TEST(scatter_building_height_fallbacks)
{
    DFL_CHECK_NEAR(building_height(23.f, 50.0, 2), 23.0, 1e-6);
    DFL_CHECK_NEAR(building_height(0.f, 80.0, 2), 5.5, 1e-6);
    DFL_CHECK_NEAR(building_height(0.f, 400.0, 2), 8.0, 1e-6);
    DFL_CHECK_NEAR(building_height(0.f, 9000.0, 2), 15.0, 1e-6);
    DFL_CHECK_NEAR(building_height(0.f, 9000.0, 1), 18.0, 1e-6);
}

DFL_TEST(scatter_exclusion_mask)
{
    ExclusionMask m(1000.f, 4.f);
    DFL_CHECK(!m.blocked(0, 0));
    m.stamp_capsule(-100, 0, 100, 0, 10);
    DFL_CHECK(m.blocked(0, 0));
    DFL_CHECK(m.blocked(95, 8));
    DFL_CHECK(!m.blocked(0, 30));
    DFL_CHECK(!m.blocked(150, 0));
    m.stamp_polygon(rect(200, 200, 240, 220), 2.0);
    DFL_CHECK(m.blocked(220, 210));
    DFL_CHECK(m.blocked(242, 210));
    DFL_CHECK(!m.blocked(260, 210));
    DFL_CHECK(!m.blocked(5000, 5000));   // outside the mask is free
}

static std::vector<uint8_t> make_lc(int n, uint8_t r, uint8_t g, uint8_t b, uint8_t a)
{
    std::vector<uint8_t> v(static_cast<size_t>(n) * n * 4);
    for (size_t i = 0; i < v.size(); i += 4) { v[i] = r; v[i + 1] = g; v[i + 2] = b; v[i + 3] = a; }
    return v;
}

DFL_TEST(scatter_trees_forest_water_and_cap)
{
    ScatterParams p; p.radius_m = 1000.f; p.max_trees = 500;
    // all forest: capped, all inside the radius, deterministic
    std::vector<uint8_t> forest = make_lc(64, 255, 0, 0, 0);
    std::vector<TreeSpec> a, b;
    scatter_trees(forest.data(), 64, nullptr, p, a);
    scatter_trees(forest.data(), 64, nullptr, p, b);
    DFL_CHECK(a.size() == 500);
    DFL_CHECK(a.size() == b.size());
    bool same = true; double meanr = 0;
    for (size_t i = 0; i < a.size(); ++i)
    {
        same = same && a[i].x == b[i].x && a[i].z == b[i].z;
        const double r = std::sqrt(static_cast<double>(a[i].x) * a[i].x + static_cast<double>(a[i].z) * a[i].z);
        DFL_CHECK(r <= 1000.0);
        meanr += r;
    }
    DFL_CHECK(same);
    DFL_CHECK(meanr / a.size() < 700.0);        // nearer trees preferred: plain area-uniform mean would be about 667
    // all water: nothing
    std::vector<uint8_t> water = make_lc(64, 255, 255, 0, 0);
    scatter_trees(water.data(), 64, nullptr, p, a);
    DFL_CHECK(a.empty());
    // exclusion everywhere: nothing
    ExclusionMask all(2000.f, 4.f);
    all.stamp_polygon(rect(-1900, -1900, 1900, 1900), 4.0);
    p.max_trees = 5000;
    scatter_trees(forest.data(), 64, &all, p, a);
    DFL_CHECK(a.empty());
    // no raster: nothing
    scatter_trees(nullptr, 0, nullptr, p, a);
    DFL_CHECK(a.empty());
    // plain grass is sparse, urban sparse but denser than grass
    std::vector<uint8_t> grass = make_lc(64, 0, 0, 0, 0), city = make_lc(64, 0, 0, 255, 0);
    p.max_trees = 100000;
    std::vector<TreeSpec> g, c;
    scatter_trees(grass.data(), 64, nullptr, p, g);
    scatter_trees(city.data(), 64, nullptr, p, c);
    DFL_CHECK(!g.empty() && c.size() > g.size());
    for (const TreeSpec& t : c) { DFL_CHECK(t.variant != TreeConifer); }
}

DFL_TEST(scatter_runway_markings_layout)
{
    std::vector<MarkRect> m;
    runway_markings(3000.f, 60.f, true, m);
    int stripes = 0, edges = 0, dashes = 0;
    for (const MarkRect& r : m)
    {
        DFL_CHECK(std::fabs(r.lat) + r.wid * 0.5f <= 30.01f);             // nothing sticks out of the pavement
        DFL_CHECK(std::fabs(r.along) + r.len * 0.5f <= 1500.01f);         // nor past the ends
        if (r.len == 30.f && r.wid < 2.f && std::fabs(std::fabs(r.along) - 1500.f + 27.f) < 0.01f) { ++stripes; }
        if (r.len == 3000.f) { ++edges; }
        if (r.len == 30.f && r.lat == 0.f) { ++dashes; }
    }
    DFL_CHECK(stripes == 32);   // 16 per end for a 60 m runway
    DFL_CHECK(edges == 2);
    DFL_CHECK(dashes > 40);
    std::vector<MarkRect> d;
    runway_designator("28R", 3000.f, true, d);
    DFL_CHECK(!d.empty());
    for (const MarkRect& r : d) { DFL_CHECK(r.along > -1500.f && r.along < -1300.f); DFL_CHECK(std::fabs(r.lat) < 10.f); }
    std::vector<MarkRect> e;
    runway_designator("10L", 3000.f, false, e);
    for (const MarkRect& r : e) { DFL_CHECK(r.along < 1500.f && r.along > 1300.f); }
    std::vector<MarkRect> z;
    runway_designator("", 3000.f, true, z);
    DFL_CHECK(z.empty());
}
