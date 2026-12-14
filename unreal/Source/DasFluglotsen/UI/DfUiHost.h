// Entry point of the Das Fluglotsen UI. The game mode owns one FDfUiHost (plain C++ object, not a UObject), creates it
// with Init(), feeds it every frame with Tick(dt, &Simulation) and asks it WantsMouseCursor() to switch input modes.
// See unreal/INTEGRATION_ui.md for the wiring.
#pragma once

#include "CoreMinimal.h"
#include "InputCoreTypes.h"
#include "UObject/WeakObjectPtrTemplates.h"
#include "Dfl/sim_api.h"
#include "Dfl/types.h"
#include "UI/Logic/UiModel.h"
#include "UI/Logic/UiOps.h"
#include "UI/Logic/UiRadar.h"

#include <string>
#include <vector>

class APlayerController;
class IInputProcessor;
class SWidget;
class SDfHud;
class SDfComputer;
class SDfMainMenu;
class SDfPauseMenu;
class SDfTutorialCard;
class SDfRootOverlay;
class FDfUiInputProcessor;

enum class EDfUiScreen : uint8 { MainMenu, Playing };
enum class EDfComputerTab : uint8 { Radar, Strips, Atis, Log, Captions, Save };
enum class EDfRadarFocus : uint8 { None, Fit, Tower, Selected, AllTraffic };

/** Persistent UI settings (settings.cfg: difficulty=, ui_scale=). */
struct FDfUiSettings
{
	float Difficulty = 0.4f;
	float UiScale = 0.f;            // <= 0.01 = automatic (1.0)
	bool bCleanPilotLanguage = false;
};

/** Everything the UI needs from the rest of the game. Every member is optional (null = feature hidden / default behaviour). */
struct FDfUiCallbacks
{
	/** Issue an ATC command. If null the UI calls Simulation::issue() directly. Return the sim's CommandResult (message = readback / refusal). */
	TFunction<dfl::CommandResult(const dfl::Command&)> IssueCommand;

	// main menu
	TFunction<void(float Difficulty)> OnStartStory;
	TFunction<void(const FString& Icao, float Hour, dfl::WeatherType Weather, float Difficulty)> OnStartFreeShift;
	TFunction<void(float Difficulty)> OnStartTutorial;                  // game starts KSFO 14:00 Clear at difficulty 0.3
	TFunction<FString()> OnResumeLocalSave;                              // returns "" on success, else an error message
	TFunction<FString(const FString& Code)> OnImportSaveCode;            // returns "" on success, else an error message
	TFunction<FString()> OnExportSaveCode;                               // returns the DFL1: code
	TFunction<FString()> OnSaveToDisk;                                   // returns a status message
	TFunction<void()> OnQuitGame;

	// pause / settings
	TFunction<void(bool bPaused)> OnPauseChanged;                        // pause the simulation while true
	TFunction<void(float Difficulty)> OnDifficultyChanged;
	TFunction<void(bool bClean)> OnPilotLanguageChanged;
	TFunction<void()> OnToggleFullscreen;
	TFunction<void()> OnExitToMenu;                                      // "Save and exit to menu"
	TFunction<void()> OnAutosave;                                        // called every 10 s of real time while playing

	// ATC computer
	TFunction<void(dfl::WeatherType)> OnWeatherChosen;                   // default: Simulation::set_weather
	TFunction<void(float Hours)> OnClockChosen;                          // default: Simulation::set_clock_hours
	TFunction<void(bool bOpen)> OnComputerOpenChanged;
	TFunction<void(uint32 AircraftId)> OnSelectionChanged;
};

class FDfUiHost
{
public:
	FDfUiHost();
	~FDfUiHost();

	/** Creates all widgets and adds them to the game viewport. Call once, after the world has begun play. */
	void Init(APlayerController* InController, const FDfUiCallbacks& InCallbacks);
	void Shutdown();
	bool IsInitialised() const { return bInitialised; }

	/** Airports for the main menu (from dfl::Database::airport_index). */
	void SetAirportIndex(const std::vector<dfl::AirportSummary>& Index);

	void SetScreen(EDfUiScreen S);
	EDfUiScreen GetScreen() const { return Screen; }

	/** Per frame. `Sim` may be null on the main menu. Pass the REAL (unscaled, unpaused) delta time. */
	void Tick(float DeltaSeconds, dfl::Simulation* Sim);

	// ---- feeds from other systems
	void PushRadioEvent(const dfl::RadioEvent& E);                                      // caption with the RADIO tag
	void PushLocalCaption(const FString& Badge, const FString& Speaker, const FString& Text, bool bEmergency = false);   // LOCAL tag
	void ShowToast(const FString& Text, bool bOk);
	void SetInteractionPrompt(const FString& Prompt);                                   // "[E] Open door"; empty hides
	void SetPlayerAway(bool bAway) { bPlayerAway = bAway; }                             // hides the cab crosshair
	void SetEmergencyBanner(const FString& Text) { EmergencyBanner = Text; }            // "" hides
	void SetStoryProgress(const FString& Text) { StoryLine = Text; }                    // "Chapter 2  3/10" shown in the status strip
	void SetFps(float Fps) { FpsValue = Fps; }
	void SelectAircraft(uint32 Id);                                                     // e.g. from a click on a 3-D tag
	uint32 GetSelectedAircraft() const { return SelectedId; }

	// ---- input integration
	/** True while the mouse cursor must be visible and mouse-look disabled (main menu, pause menu, ATC computer). */
	bool WantsMouseCursor() const;
	/** True while the simulation should not advance (pause menu) - mirrors OnPauseChanged. */
	bool IsPaused() const { return bPaused; }
	bool IsComputerOpen() const { return bComputerOpen; }
	/** Call from your own input code if you do not want the built-in Slate input pre-processor (see bUseInputPreProcessor). */
	bool HandleKeyDown(const FKey& Key);
	/** Applies cursor visibility + input mode to the controller (FInputModeGameAndUI while WantsMouseCursor(), else GameOnly). Called by Tick on change. */
	void UpdateInputMode();
	bool bUseInputPreProcessor = true;      // set BEFORE Init(); false = you route keys to HandleKeyDown yourself

	// ---- state changes
	void SetComputerOpen(bool bOpen);
	void ToggleComputer() { SetComputerOpen(!bComputerOpen); }
	void SetPaused(bool bNewPaused);
	void StartTutorial();
	void OpenRouteBuilder(uint32 AircraftId);                                          // opens the computer on the radar tab with the builder armed
	/** Runs an action from ops::actions_for (command or route builder) for the given aircraft. */
	void ExecuteAction(const dfl_ui::Action& A);
	dfl::CommandResult IssueCommand(const dfl::Command& Cmd);                          // toast shows the readback / refusal
	void ApplySettings(const FDfUiSettings& S, bool bSave);
	dfl::Difficulty GetDifficulty() const { dfl::Difficulty D; D.level = Settings.Difficulty; return D; }

	// ---- shared state read by the widgets (public on purpose: widgets are friends of the data, not of the logic)
	dfl::Simulation* Sim = nullptr;
	FDfUiCallbacks Callbacks;
	FDfUiSettings Settings;
	std::vector<dfl::AirportSummary> AirportIndex;
	dfl_ui::CaptionLog Captions;
	dfl_ui::Toast ToastState;
	dfl_ui::Tutorial TutorialState;
	dfl_ui::RouteDraft Route;
	dfl_ui::RadarView View;
	EDfRadarFocus RadarFocus = EDfRadarFocus::Fit;
	EDfComputerTab Tab = EDfComputerTab::Radar;
	uint32 SelectedId = 0;
	FString InteractionPrompt, EmergencyBanner, StoryLine;
	float FpsValue = 0.f;
	bool bPlayerAway = false;
	bool bComputerOpen = false;
	bool bPaused = false;
	EDfUiScreen Screen = EDfUiScreen::MainMenu;
	FString CurrentIcao;                                                               // detects airport changes
	double RealTimeSeconds = 0.0;

	/** Hotkey-bound actions of the focused aircraft, rebuilt every Tick (first entries get [1]/[2]). */
	std::vector<dfl_ui::Action> FocusedActions;
	FString FocusedSignature;                       // changes when the focused aircraft or its action set changes (widgets rebuild on it)

	/** True when a Slate text box has keyboard focus (hotkeys are suppressed). */
	bool IsTextInputFocused() const;

private:
	void BuildWidgets();
	void RefreshFocused();
	void LoadSettings();
	void SaveSettings() const;
	static FString SettingsPath();
	void RunHudAction(int Index);

	bool bInitialised = false;
	TWeakObjectPtr<APlayerController> Controller;
	TSharedPtr<SWidget> Root;
	TSharedPtr<SDfHud> Hud;
	TSharedPtr<SDfComputer> Computer;
	TSharedPtr<SDfMainMenu> MainMenu;
	TSharedPtr<SDfPauseMenu> PauseMenu;
	TSharedPtr<SDfTutorialCard> TutorialFloating;
	TSharedPtr<SDfTutorialCard> TutorialDocked;
	TSharedPtr<FDfUiInputProcessor> InputProcessor;
	bool bLastWantsCursor = false;
	bool bInputModeInitialised = false;
	float AutosaveAccum = 0.f;
	float RefreshAccum = 0.f;
};
