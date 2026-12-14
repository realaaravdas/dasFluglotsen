# Team charter - Unreal port of dasFluglotsen

Goal: a complete playable KSFO (other airports run off the same data) in the Unreal Engine 5.9 project in `unreal/`,
matching the Rust game's behaviour as specified in `/FEATURES.md`, and looking as photoreal as we can make it.
The Rust game in `src/` is the executable reference: when the spec is unclear, read the Rust.

## Hard facts about this environment
- **Nobody can compile or run Unreal here.** The owner builds on a Windows PC and reports errors. Every Unreal-specific
  line you write is unverified, so: use only well-known, stable engine APIs; do not invent function or property names;
  when unsure, choose the more basic API; keep Unreal-facing files small and simple.
  Known 5.9 pitfalls already hit: `UDirectionalLightComponent::bUsedAsAtmosphereSunLight` is not public (not needed);
  `ERGBFormat::Gray16` does not exist (use `ERGBFormat::Gray` + 16 bits).
- **What CAN be tested here:** plain C++17. All game logic therefore lives in the plain-C++ core `unreal/Source/DasFluglotsen/Dfl/`
  (namespace `dfl`, NO Unreal includes, no exceptions, no RTTI, no `<iostream>`, avoid identifiers that are Unreal macros:
  `check verify ensure TEXT PI`), tested with `make -C unreal/Tools/coretests test` (g++, `-fno-exceptions -fno-rtti`).
  Unreal files are thin glue over `dfl::` types.
- Tests live in `unreal/Tools/coretests/tests/` (NOT in the module folder: Unreal compiles every .cpp under `Source/`).
  Framework: see `tests/test_main.h` (`DFL_TEST`, `DFL_CHECK`, `DFL_CHECK_NEAR`). Golden values must come from the Rust code
  (its unit tests, or numbers computed from its formulas / by running it) and from FEATURES.md "Acceptance" lines.
- Unreal module: `unreal/Source/DasFluglotsen/` (UBT globs it; `bUseUnity=false`; `#include "Dfl/xyz.h"` works).
  C++ types are prefixed `Df` (`ADfFoo`, `UDfFoo`, `FDfFoo`); log category `LogDfl`.
- Coordinates: Rust frame (x east, y up, z SOUTH, metres) is used inside `dfl::`. Unreal conversion is
  `UE = (x*100, z*100, y*100)` cm and `yaw = compass_heading - 90` (see `Public/Data/DfCoordinates.h`).
- Data: `unreal/Content/Data/*.json` (exported from Rust; `dfl::Database` loads it). Raw assets (models, `.geo`, audio banks) are in
  `/assets/` and copied to `unreal/Content/Raw/` on the owner's PC by `Tools/sync_assets.ps1`; Unreal code reads
  `FPaths::ProjectContentDir()/Raw/...`.
- The shared contract is `Dfl/types.h` and `Dfl/sim_api.h`. **Changes to them must be additive** (add fields/methods; never rename,
  remove or change meaning) so parallel work keeps compiling.

## Ownership (touch only your own paths; put anything else in your integration note)
| Package | Owns |
|---|---|
| sim | `Dfl/sim*`, `Dfl/taxi*`, `Dfl/env*`, `Dfl/ground*`, `tests/test_sim*`, `tests/test_taxi*`, `tests/test_env*` |
| state-comms | `Dfl/state*`, `Dfl/story*`, `Dfl/upgrades*`, `Dfl/save*`, `Dfl/comms*`, `Dfl/chat*`, `Dfl/captions*`, matching tests |
| render | `Dfl/glb*`, `Source/DasFluglotsen/Render/`, matching tests |
| ui | `Source/DasFluglotsen/UI/` |
| player | `Source/DasFluglotsen/Player/` |
| look | `Source/DasFluglotsen/Look/`, `Tools/look_*.py`, `Content/Look/` |
The integrator (the lead) owns `Core/DfGameMode.*`, `DasFluglotsen.Build.cs`, `Config/*`, `Public/World/*`, `Private/World/*` and merges all branches.
If you need a change in a file you do not own, do not edit it: describe the exact change in `unreal/INTEGRATION_<package>.md`.

## Working rules
- Work in your own git worktree/branch; commit often with clear messages; do not push to any remote branch.
- Finish with: `unreal/INTEGRATION_<package>.md` = (1) what you built, file by file, (2) exactly how the integrator wires it
  (class names, constructors, tick order, includes, Build.cs module/plugin additions, ini lines), (3) what is untested/at risk,
  (4) what is left undone from FEATURES.md for your area.
- Quality bar for plain-C++ logic: port the Rust faithfully (same constants, same order of operations), add tests with golden values,
  all tests green (`make -C unreal/Tools/coretests test`). No stubs that silently pretend to work: if a feature is not ported, say so.
- Quality bar for Unreal glue: compile-clean by inspection. Re-read every file once looking only for: missing includes, wrong
  signatures, misspelled engine names, missing `UPROPERTY`/`GENERATED_BODY`/`.generated.h` lines, const-correctness.
- Frame budget: the game must hold 60 fps on a laptop RTX 5080: no per-frame allocations in hot loops, no O(n^2) over thousands.
- Be economical: do not re-read the whole repo; read what you need (FEATURES.md sections for your area, the Rust files they cite).
