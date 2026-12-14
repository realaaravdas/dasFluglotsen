# Integration note: ui package

## 1. What was built (all under `Source/DasFluglotsen/UI/`)
Plain C++ (no Unreal, tested: `Tools/coretests/tests/test_ui_logic.cpp`, 13 tests green via `make -C unreal/Tools/coretests test`):
- `Logic/UiOps.h/.cpp` - port of `desktop_ui/ops.rs`: `status_of`, `actions_for` (per-phase buttons, difficulty gating), lanes, taxi phraseology (`route_readout`), `TaxiGraph` interface + `SimTaxiGraph` adapter over `dfl::Simulation`.
- `Logic/UiRadar.h/.cpp` - radar view maths (zoom about cursor, pan, fit), picking, shortest path, `RouteDraft` route-builder state machine (append / truncate / far-node shortest path / undo / hold-short).
- `Logic/UiModel.h/.cpp` - formatting (clock, ATIS text, wind), difficulty tiers/colours, `CaptionLog` (RADIO/LOCAL, history <= 80), selection + "waiting on you" lists, airport filter, `Tutorial` (15 steps from `tutorial.rs`), hotkey routing (`route_key`, Esc layering).

Slate / Unreal glue:
- `DfUiStyle.h/.cpp` - palette (theme.rs dark-glass amber/cyan; NOT the Yosemite Aqua look - theme.rs is dark glass), rounded-box brushes, button styles, widget factories.
- `DfUiHost.h/.cpp` - `FDfUiHost` (plain C++ object, no UObject): creates widgets, adds them to the game viewport, Tick, settings (`Saved/Dfl/settings.cfg`), input pre-processor (global hotkeys), input-mode switching.
- `SDfHud` (status strip, waiting-on-you card, captions bar with RADIO/LOCAL, clearance bar with [1]/[2], crosshair, interaction prompt, toast, emergency banner), `SDfRadarScope` (custom `OnPaint` STARS scope), `SDfComputer` (tabs: Radar + toolbar + route builder, Flight Strips, ATIS/weather/hour, ATC Log, Captions, Save/DFL1), `SDfMenus` (`SDfMainMenu`: Story/Free Shift/Tutorial/Load + difficulty panel; `SDfPauseMenu`: resume, difficulty, UI scale, pilot language, fullscreen, save, replay tutorial, exit), `SDfTutorialCard`.

## 2. Wiring (integrator)
Build.cs: add `"ApplicationCore"` (clipboard) to `PublicDependencyModuleNames`. Already present: Slate, SlateCore, InputCore, UMG, Engine.
```cpp
#include "UI/DfUiHost.h"
TSharedPtr<FDfUiHost> Ui;                       // member of the game mode
// BeginPlay / StartPlay, after the player controller exists:
FDfUiCallbacks CB;
CB.OnStartFreeShift = [this](const FString& Icao, float Hour, dfl::WeatherType W, float Diff){ /* load airport, sim.set_*, ... */ };
CB.OnStartStory / OnStartTutorial / OnResumeLocalSave / OnImportSaveCode / OnExportSaveCode / OnSaveToDisk / OnPauseChanged / OnExitToMenu ...  // see FDfUiCallbacks, all optional
Ui = MakeShared<FDfUiHost>();
Ui->Init(GetWorld()->GetFirstPlayerController(), CB);
Ui->SetAirportIndex(Db.airport_index);          // dfl::Database::airport_index (main menu list)
Ui->SetScreen(EDfUiScreen::MainMenu);           // or Playing for a direct start (e.g. ?airport=KSFO)
// every frame (real delta time, even while paused):
Ui->Tick(DeltaSeconds, SimPtr);                 // SimPtr may be null on the main menu
// when the sim produces radio: for (auto& e : sim.drain_radio()) { Ui->PushRadioEvent(e); /* + audio */ }
// destruction (EndPlay): Ui->Shutdown();
```
- Mouse/pause: `Ui->WantsMouseCursor()` is true in main menu / pause / ATC computer; `Init`/`Tick` already call `UpdateInputMode()` (sets cursor + `FInputModeGameAndUI`/`GameOnly`). The player package must ignore look/move input while it is true. Stop the simulation while `Ui->IsPaused()` (also signalled by `OnPauseChanged`).
- Starting a game from a callback: the menu calls `SetScreen(Playing)` itself after the callback returns; call `Ui->SetScreen(MainMenu)` if the load failed.
- Hotkeys are registered globally with an `IInputProcessor` (Tab computer, Esc layered close/pause, 1-4 = actions of the selected aircraft, `,` `.` cycle aircraft, Backspace = route undo, F11 if `OnToggleFullscreen` set). They are consumed. To route keys yourself set `Ui->bUseInputPreProcessor = false` before `Init` and call `Ui->HandleKeyDown(Key)`. In PIE, Esc is consumed by the UI (pause menu) rather than ending the session.
- Optional feeds: `SetInteractionPrompt("[E] Open door")`, `PushLocalCaption`, `ShowToast`, `SetEmergencyBanner`, `SetStoryProgress`, `SetFps`, `SetPlayerAway`, `SelectAircraft(id)` (3-D tag click).
- Difficulty is owned by `Ui->Settings.Difficulty` (loaded from settings.cfg); with no `OnDifficultyChanged` callback the UI calls `Simulation::set_difficulty`. The sim has no difficulty getter, so set the initial difficulty from `Ui->Settings.Difficulty` after load.
- Debug demo scene: no fake-sim code shipped. For a visual check, create a `dfl::Simulation`, `load_airport(KSFO)`, spawn traffic and run it with `Ui->SetScreen(Playing)`.

## 3. Untested / at risk (nothing here could be compiled)
Plain logic is compiled and tested with g++. All Slate/Unreal files were only re-read. Highest compile risk, in order: (1) `FSlateDrawElement::MakeLines/MakeText` with `TArray<FVector2f>` / `FSlateLayoutTransform(FVector2f)` and `FGeometry::ToPaintGeometry(size, transform)` in `SDfRadarScope.cpp` (all drawing goes through the `DrawLine/DrawCircle/PutText` lambdas there); (2) `IInputProcessor` overrides in `DfUiHost.cpp` (`GetDebugName` is declared without `override` on purpose); (3) `SNew(...) + Slot()` expressions passed as `TSharedRef<SWidget>` arguments to the factory helpers; (4) `FSlateRoundedBoxBrush` 4-arg constructor and `FButtonStyle::SetNormal` in `DfUiStyle.cpp`. Behaviour: strips/waiting list rebuild at 10 Hz only when their signature changes (so clicks are not lost); aircraft glyph size is a fixed ~36 m (type length is not in sim_api); radar labels are simplified (longest edges, 250 m apart).

## 4. Not done from FEATURES.md
F-UI-01 live 3-D globe (airport list only); F-UI-02 drone HUD, tracking chip, tower-actions panel, story-ending modal, 3-D aircraft tags (render side calls `SelectAircraft`); F-UI-03 Upgrades tab and emergency/disaster simulator buttons (no API in `sim_api.h`); F-UI-05 UI-scale auto mode is 1.0 (engine DPI curve applies), "Globe / transfer"; F-UI-07 world-mode HUD (elevator menu, FIDS, relief indicator, handheld radio); CCTV. Tutorial step text is copied verbatim from Rust and still describes Rust-era controls. Tutorial last step button says "Next" (finishes the tutorial).
