// Small shared helpers for the simulation: deterministic RNG and aircraft-type lookup. Plain C++17.
#pragma once
#include "Dfl/types.h"
#include <cstdint>
#include <string>

namespace dfl {

/** PCG32. Deterministic for a given seed (the Rust StdRng stream is NOT reproduced; only distributions/ranges are). */
class Rng {
public:
    explicit Rng(uint32_t seed = 1) { reseed(seed); }
    void reseed(uint32_t seed) {
        state_ = 0; inc_ = (((uint64_t)seed << 1u) | 1u) ^ 0xda3e39cb94b95bdbULL; next_u32(); state_ += 0x853c49e6748fea9bULL + seed; next_u32();
    }
    uint32_t next_u32() {
        uint64_t old = state_; state_ = old * 6364136223846793005ULL + inc_;
        uint32_t xorshifted = (uint32_t)(((old >> 18u) ^ old) >> 27u); uint32_t rot = (uint32_t)(old >> 59u);
        return (xorshifted >> rot) | (xorshifted << ((~rot + 1u) & 31u));
    }
    float uniform() { return (float)(next_u32() >> 8) * (1.0f / 16777216.0f); }            // [0,1)
    float range(float lo, float hi) { return lo + (hi - lo) * uniform(); }                   // [lo,hi)
    int range_int(int lo, int hi_exclusive) { uint32_t n = (uint32_t)(hi_exclusive - lo); return n == 0 ? lo : lo + (int)(next_u32() % n); }
    size_t index(size_t n) { return n == 0 ? 0 : (size_t)(next_u32() % (uint32_t)n); }
    bool chance(float p) { return uniform() < p; }
private:
    uint64_t state_ = 0, inc_ = 1;
};

/** Aircraft-type numbers with a safe A320-like fallback so a missing/unknown type never crashes the sim. */
inline const AircraftTypeDef& type_info(const Database* db, const std::string& id) {
    static const AircraftTypeDef fallback = [] { AircraftTypeDef t; t.id = "A320"; t.label = "A320"; t.model = "A320"; t.approach_speed_kts = 136; t.wingspan_m = 35.8f; t.length_m = 38.5f; return t; }();
    if (db) { const AircraftTypeDef* t = db->find_type(id); if (t) return *t; }
    return fallback;
}

} // namespace dfl
