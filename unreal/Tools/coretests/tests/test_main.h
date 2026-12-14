// Tiny test framework (no dependencies). Add tests with  DFL_TEST(name) { DFL_CHECK(cond); DFL_CHECK_NEAR(a, b, eps); }
#pragma once
#include <cmath>
#include <cstdio>
#include <functional>
#include <string>
#include <vector>
namespace dfltest {
struct Case { const char* name; std::function<void()> fn; };
inline std::vector<Case>& registry() { static std::vector<Case> r; return r; }
inline int& failures() { static int f = 0; return f; }
struct Reg { Reg(const char* n, std::function<void()> f) { registry().push_back({n, f}); } };
}
#define DFL_TEST(NAME) static void NAME(); static dfltest::Reg reg_##NAME(#NAME, NAME); static void NAME()
#define DFL_CHECK(COND) do { if (!(COND)) { ++dfltest::failures(); std::printf("  FAIL %s:%d  %s\n", __FILE__, __LINE__, #COND); } } while (0)
#define DFL_CHECK_NEAR(A, B, EPS) do { double a_ = (A), b_ = (B); if (std::fabs(a_ - b_) > (EPS)) { ++dfltest::failures(); std::printf("  FAIL %s:%d  %s=%g vs %s=%g\n", __FILE__, __LINE__, #A, a_, #B, b_); } } while (0)
