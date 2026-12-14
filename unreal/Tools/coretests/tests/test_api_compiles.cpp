#include "Dfl/sim_api.h"
#include "tests/test_main.h"
DFL_TEST(sim_api_header_compiles) { dfl::Command c; c.kind = dfl::CmdKind::ClearLand; DFL_CHECK(c.runway_idx == -1); DFL_CHECK(dfl::Difficulty().crossing_clearance() == true); }
