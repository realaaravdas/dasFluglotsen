// Shared helpers for the render-package tests: locating assets/models from the data dir the Makefile passes in.
#pragma once
#include <string>
#ifndef DFL_DATA_DIR
#define DFL_DATA_DIR "unreal/Content/Data"
#endif
namespace dfltest {
inline std::string models_dir() {
    std::string d = DFL_DATA_DIR;                       // <root>/unreal/Content/Data
    const std::string tail = "/unreal/Content/Data";
    if (d.size() > tail.size() && d.compare(d.size() - tail.size(), tail.size(), tail) == 0) d.resize(d.size() - tail.size());
    else d = ".";
    return d + "/assets/models";
}
inline const char* const* aircraft_models(int& n) {
    static const char* const m[] = {"A320", "A350", "A380", "B737", "B747F", "B777", "B787", "C172", "E190", "MD11F"};
    n = 10; return m;
}
}
