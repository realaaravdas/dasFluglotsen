// Bit-exact port of rand 0.8's `StdRng` (ChaCha12) with the handful of sampling methods the chat engine uses
// (`seed_from_u64`, `next_u32/u64`, `gen_range(0..n)` for usize, `gen_range(a..=b)` for i32, `gen_bool(p)`).
// The Rust game seeds its simulation RNG with the constant 42_1337, so with the same call sequence this port
// reproduces the Rust game's phraseology line for line (see tests/test_comms_chat.cpp + fixtures/rng.json).
#pragma once
#include <cstddef>
#include <cstdint>

namespace dfl {

class StdRng {
public:
    StdRng() { seed_from_u64(0); }
    explicit StdRng(uint64_t seed) { seed_from_u64(seed); }

    void seed_from_u64(uint64_t state) {
        // rand_core::SeedableRng::seed_from_u64 : PCG32 stream fills the 32-byte seed
        const uint64_t MUL = 6364136223846793005ULL, INC = 11634580027462260723ULL;
        for (int i = 0; i < 8; ++i) {
            state = state * MUL + INC;
            uint32_t xorshifted = static_cast<uint32_t>(((state >> 18) ^ state) >> 27);
            uint32_t rot = static_cast<uint32_t>(state >> 59);
            key_[i] = (xorshifted >> rot) | (xorshifted << ((32 - rot) & 31));
        }
        counter_ = 0; idx_ = 64;
    }

    uint32_t next_u32() {
        if (idx_ >= 64) refill();
        return buf_[idx_++];
    }
    uint64_t next_u64() {
        uint64_t lo = next_u32(); uint64_t hi = next_u32();
        return (hi << 32) | lo;
    }

    /** rand 0.8 `gen_range(0..high)` / `gen_range(low..high)` for `usize` (high > low). */
    size_t gen_range_usize(size_t low, size_t high_exclusive) {
        uint64_t range = static_cast<uint64_t>(high_exclusive - low);   // inclusive upper = high-1 -> range = high-low
        uint64_t zone = (range << clz64(range)) - 1;
        for (;;) {
            uint64_t v = next_u64(), hi, lo;
            wmul64(v, range, hi, lo);
            if (lo <= zone) return low + static_cast<size_t>(hi);
        }
    }
    size_t gen_range(size_t high_exclusive) { return gen_range_usize(0, high_exclusive); }

    /** rand 0.8 `gen_range(low..=high)` for `i32`. */
    int32_t gen_range_i32_incl(int32_t low, int32_t high) {
        uint32_t range = static_cast<uint32_t>(high) - static_cast<uint32_t>(low) + 1u;
        if (range == 0) return static_cast<int32_t>(next_u32());
        uint32_t zone = (range << clz32(range)) - 1u;
        for (;;) {
            uint32_t v = next_u32();
            uint64_t m = static_cast<uint64_t>(v) * range;
            uint32_t hi = static_cast<uint32_t>(m >> 32), lo = static_cast<uint32_t>(m);
            if (lo <= zone) return static_cast<int32_t>(static_cast<uint32_t>(low) + hi);
        }
    }

    /** rand 0.8 `gen_bool(p)`. */
    bool gen_bool(double p) {
        if (p >= 1.0) return true;
        uint64_t p_int = static_cast<uint64_t>(p * 18446744073709551616.0);
        return next_u64() < p_int;
    }

private:
    uint32_t key_[8] = {};
    uint64_t counter_ = 0;
    uint32_t buf_[64] = {};
    size_t idx_ = 64;

    static int clz32(uint32_t x) { int n = 0; if (x == 0) return 32; while (!(x & 0x80000000u)) { x <<= 1; ++n; } return n; }
    static int clz64(uint64_t x) { int n = 0; if (x == 0) return 64; while (!(x & 0x8000000000000000ULL)) { x <<= 1; ++n; } return n; }
    static void wmul64(uint64_t a, uint64_t b, uint64_t& hi, uint64_t& lo) {
        uint64_t a0 = a & 0xFFFFFFFFULL, a1 = a >> 32, b0 = b & 0xFFFFFFFFULL, b1 = b >> 32;
        uint64_t p00 = a0 * b0, p01 = a0 * b1, p10 = a1 * b0, p11 = a1 * b1;
        uint64_t mid = (p00 >> 32) + (p01 & 0xFFFFFFFFULL) + (p10 & 0xFFFFFFFFULL);
        lo = (p00 & 0xFFFFFFFFULL) | (mid << 32);
        hi = p11 + (p01 >> 32) + (p10 >> 32) + (mid >> 32);
    }
    static uint32_t rotl(uint32_t x, int n) { return (x << n) | (x >> (32 - n)); }
    static void qr(uint32_t* x, int a, int b, int c, int d) {
        x[a] += x[b]; x[d] ^= x[a]; x[d] = rotl(x[d], 16);
        x[c] += x[d]; x[b] ^= x[c]; x[b] = rotl(x[b], 12);
        x[a] += x[b]; x[d] ^= x[a]; x[d] = rotl(x[d], 8);
        x[c] += x[d]; x[b] ^= x[c]; x[b] = rotl(x[b], 7);
    }
    void block(uint64_t ctr, uint32_t* out) const {
        uint32_t s[16] = {0x61707865u, 0x3320646eu, 0x79622d32u, 0x6b206574u, key_[0], key_[1], key_[2], key_[3],
                          key_[4], key_[5], key_[6], key_[7], static_cast<uint32_t>(ctr), static_cast<uint32_t>(ctr >> 32), 0u, 0u};
        uint32_t x[16];
        for (int i = 0; i < 16; ++i) x[i] = s[i];
        for (int r = 0; r < 6; ++r) {   // ChaCha12 = 6 double rounds
            qr(x, 0, 4, 8, 12); qr(x, 1, 5, 9, 13); qr(x, 2, 6, 10, 14); qr(x, 3, 7, 11, 15);
            qr(x, 0, 5, 10, 15); qr(x, 1, 6, 11, 12); qr(x, 2, 7, 8, 13); qr(x, 3, 4, 9, 14);
        }
        for (int i = 0; i < 16; ++i) out[i] = x[i] + s[i];
    }
    void refill() {
        for (int b = 0; b < 4; ++b) block(counter_ + static_cast<uint64_t>(b), buf_ + 16 * b);
        counter_ += 4; idx_ = 0;
    }
};

} // namespace dfl
