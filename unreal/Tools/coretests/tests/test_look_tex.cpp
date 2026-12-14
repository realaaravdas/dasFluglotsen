// Procedural texture generators of the runtime material library (Source/DasFluglotsen/Look/DfProcTex.h).
#include "Look/DfProcTex.h"
#include "tests/test_main.h"

using namespace dflook::tex;

DFL_TEST(look_tex_noise_is_periodic_and_in_range)
{
    for (int i = 0; i < 200; ++i)
    {
        const float u = static_cast<float>(i) * 0.00497f, v = static_cast<float>(i) * 0.00311f;
        const float a = vnoise(u, v, 8, 8, 1u);
        const float b = vnoise(u + 1.f, v + 1.f, 8, 8, 1u);
        DFL_CHECK(a >= 0.f && a <= 1.f);
        DFL_CHECK_NEAR(a, b, 1e-3);
        const float f = fbm(u, v, 4, 4, 4, 3u);
        DFL_CHECK(f >= 0.f && f <= 1.f);
        const Worley w = worley(u, v, 5, 9u);
        const Worley w2 = worley(u + 1.f, v + 1.f, 5, 9u);
        DFL_CHECK(w.f1 <= w.f2);
        DFL_CHECK_NEAR(w.f1, w2.f1, 1e-3);
    }
}

DFL_TEST(look_tex_all_families_tile_and_have_sane_values)
{
    const int n = 128;
    for (int k = 0; k < static_cast<int>(Kind::Count); ++k)
    {
        const Kind kind = static_cast<Kind>(k);
        Field f; std::vector<uint8_t> albedo, data;
        generate(kind, n, f, albedo, data);
        DFL_CHECK(albedo.size() == static_cast<size_t>(n * n * 4));
        DFL_CHECK(data.size() == static_cast<size_t>(n * n * 4));
        for (int c = 0; c < 3; ++c) { DFL_CHECK(f.mean[c] > 0.0 && f.mean[c] <= 1.0); }
        if (kind == Kind::Stars) { continue; }
        // The wrap seam must not be rougher than the interior (tileability): compare |h(0)-h(n-1)| to |h(x)-h(x+1)| on average.
        double seam = 0, inner = 0;
        for (int y = 0; y < n; ++y)
        {
            seam += std::fabs(f.h[static_cast<size_t>(y * n)] - f.h[static_cast<size_t>(y * n + n - 1)]);
            inner += std::fabs(f.h[static_cast<size_t>(y * n + 63)] - f.h[static_cast<size_t>(y * n + 64)]);
        }
        for (int x = 0; x < n; ++x)
        {
            seam += std::fabs(f.h[static_cast<size_t>(x)] - f.h[static_cast<size_t>((n - 1) * n + x)]);
            inner += std::fabs(f.h[static_cast<size_t>(63 * n + x)] - f.h[static_cast<size_t>(64 * n + x)]);
        }
        DFL_CHECK(seam <= inner * 2.0 + 1.0);
        // the normal map is not flat for the textured families and the roughness stays in range
        double dev = 0;
        for (size_t i = 0; i < static_cast<size_t>(n * n); ++i) { dev += std::fabs(static_cast<int>(data[i * 4 + 2]) - 128); }
        if (kind != Kind::Water) { DFL_CHECK(dev / (n * n) > 0.3); }
    }
}

DFL_TEST(look_tex_deterministic_and_means_plausible)
{
    Field a, b; std::vector<uint8_t> a1, a2, b1, b2;
    generate(Kind::Asphalt, 64, a, a1, a2);
    generate(Kind::Asphalt, 64, b, b1, b2);
    DFL_CHECK(a1 == b1);
    DFL_CHECK(a2 == b2);
    DFL_CHECK(a.mean[1] > 0.04 && a.mean[1] < 0.2);      // asphalt is dark
    Field c; generate(Kind::Concrete, 64, c, b1, b2);
    DFL_CHECK(c.mean[1] > a.mean[1] * 1.8);               // concrete is much brighter than asphalt
    Field g; generate(Kind::Grass, 64, g, b1, b2);
    DFL_CHECK(g.mean[1] > g.mean[0] && g.mean[1] > g.mean[2]);   // green wins
}
