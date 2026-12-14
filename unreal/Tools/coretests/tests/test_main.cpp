#include "tests/test_main.h"
#include <cstring>
int main(int argc, char** argv) {
    const char* filter = argc > 1 ? argv[1] : nullptr;
    int run = 0;
    for (auto& c : dfltest::registry()) {
        if (filter && !std::strstr(c.name, filter)) continue;
        int before = dfltest::failures(); c.fn(); ++run;
        std::printf("%s %s\n", dfltest::failures() == before ? "ok  " : "FAIL", c.name);
    }
    std::printf("%d tests, %d failed checks\n", run, dfltest::failures());
    return dfltest::failures() ? 1 : 0;
}
