// Loads golden fixtures (JSON written by Tools/save_fixtures from the real Rust code) next to the tests.
#pragma once
#include "Dfl/json.h"
#include <cstdio>
#include <string>

namespace dfltest {

inline std::string fixture_dir() {
    std::string f = __FILE__;
    size_t p = f.find_last_of("/\\");
    return (p == std::string::npos ? std::string(".") : f.substr(0, p)) + "/fixtures/";
}

inline bool load_fixture(const char* name, dfl::Json& out) {
    std::string path = fixture_dir() + name;
    FILE* fp = std::fopen(path.c_str(), "rb");
    if (!fp) { std::printf("  cannot open fixture %s\n", path.c_str()); return false; }
    std::string text; char buf[65536]; size_t n;
    while ((n = std::fread(buf, 1, sizeof buf, fp)) > 0) text.append(buf, n);
    std::fclose(fp);
    if (!dfl::JsonParser::parse(text, out)) { std::printf("  cannot parse fixture %s\n", path.c_str()); return false; }
    return true;
}

// Fixture values are written as f64 by serde; our floats are the f32 rounding of those.
inline float f32(double d) { return static_cast<float>(d); }

} // namespace dfltest
