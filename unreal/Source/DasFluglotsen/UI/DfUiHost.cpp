#include "UI/DfUiHost.h"

#include "UI/DfUiStyle.h"
#include "UI/SDfComputer.h"
#include "UI/SDfHud.h"
#include "UI/SDfMenus.h"
#include "UI/SDfTutorialCard.h"

#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "Framework/Application/IInputProcessor.h"
#include "Framework/Application/SlateApplication.h"
#include "GameFramework/PlayerController.h"
#include "HAL/FileManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Widgets/Layout/SDPIScaler.h"
#include "Widgets/SOverlay.h"

#include <algorithm>

/** Routes every key press through FDfUiHost::HandleKeyDown before Slate/the game sees it (global hotkeys). */
class FDfUiInputProcessor : public IInputProcessor
{
public:
	explicit FDfUiInputProcessor(FDfUiHost* InHost) : Host(InHost) {}
	virtual void Tick(const float DeltaTime, FSlateApplication& SlateApp, TSharedRef<ICursor> Cursor) override {}
	virtual bool HandleKeyDownEvent(FSlateApplication& SlateApp, const FKeyEvent& InKeyEvent) override
	{
		if (!Host || InKeyEvent.IsRepeat() || InKeyEvent.IsControlDown() || InKeyEvent.IsAltDown()) { return false; }
		return Host->HandleKeyDown(InKeyEvent.GetKey());
	}
	virtual const TCHAR* GetDebugName() const { return TEXT("DfUiInput"); }
private:
	FDfUiHost* Host = nullptr;
};

FDfUiHost::FDfUiHost() {}

FDfUiHost::~FDfUiHost() { Shutdown(); }

FString FDfUiHost::SettingsPath() { return FPaths::ProjectSavedDir() / TEXT("Dfl") / TEXT("settings.cfg"); }

void FDfUiHost::LoadSettings()
{
	FString Text;
	if (!FFileHelper::LoadFileToString(Text, *SettingsPath())) { return; }
	TArray<FString> Lines;
	Text.ParseIntoArrayLines(Lines);
	for (const FString& Line : Lines)
	{
		FString K, V;
		if (!Line.Split(TEXT("="), &K, &V)) { continue; }
		K.TrimStartAndEndInline(); V.TrimStartAndEndInline();
		if (K == TEXT("difficulty")) { Settings.Difficulty = FMath::Clamp(FCString::Atof(*V), 0.f, 1.f); }
		else if (K == TEXT("ui_scale")) { const float F = FCString::Atof(*V); Settings.UiScale = F <= 0.01f ? 0.f : FMath::Clamp(F, 0.6f, 3.f); }
		else if (K == TEXT("clean_language")) { Settings.bCleanPilotLanguage = FCString::Atoi(*V) != 0; }
	}
}

void FDfUiHost::SaveSettings() const
{
	const FString Text = FString::Printf(TEXT("difficulty=%.3f\nui_scale=%.3f\nclean_language=%d\n"), Settings.Difficulty, Settings.UiScale, Settings.bCleanPilotLanguage ? 1 : 0);
	IFileManager::Get().MakeDirectory(*FPaths::GetPath(SettingsPath()), true);
	FFileHelper::SaveStringToFile(Text, *SettingsPath());
}

void FDfUiHost::Init(APlayerController* InController, const FDfUiCallbacks& InCallbacks)
{
	if (bInitialised) { return; }
	Controller = InController;
	Callbacks = InCallbacks;
	LoadSettings();
	BuildWidgets();
	if (bUseInputPreProcessor && FSlateApplication::IsInitialized())
	{
		InputProcessor = MakeShared<FDfUiInputProcessor>(this);
		FSlateApplication::Get().RegisterInputPreProcessor(InputProcessor);
	}
	bInitialised = true;
	SetScreen(Screen);
	UpdateInputMode();
}

void FDfUiHost::BuildWidgets()
{
	FDfUiHost* H = this;
	Hud = SNew(SDfHud).Host(H);
	Computer = SNew(SDfComputer).Host(H);
	MainMenu = SNew(SDfMainMenu).Host(H);
	PauseMenu = SNew(SDfPauseMenu).Host(H);
	TutorialFloating = SNew(SDfTutorialCard).Host(H).bDocked(false);
	TutorialDocked = SNew(SDfTutorialCard).Host(H).bDocked(true);
	Computer->SetVisibility(EVisibility::Collapsed);
	PauseMenu->SetVisibility(EVisibility::Collapsed);

	TSharedRef<SDPIScaler> Scaler = SNew(SDPIScaler)
		.DPIScale_Lambda([H]() { return H->Settings.UiScale > 0.01f ? FMath::Clamp(H->Settings.UiScale, 0.6f, 3.f) : 1.f; })
		[
			SNew(SOverlay)
			.Visibility(EVisibility::SelfHitTestInvisible)
			+ SOverlay::Slot()[ Hud.ToSharedRef() ]
			+ SOverlay::Slot()[ Computer.ToSharedRef() ]
			+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Top).Padding(0, 52, 0, 0)[ TutorialFloating.ToSharedRef() ]
			+ SOverlay::Slot().HAlign(HAlign_Right).VAlign(VAlign_Center).Padding(0, 16, 14, 0)[ TutorialDocked.ToSharedRef() ]
			+ SOverlay::Slot()[ PauseMenu.ToSharedRef() ]
			+ SOverlay::Slot()[ MainMenu.ToSharedRef() ]
		];
	Scaler->SetVisibility(EVisibility::SelfHitTestInvisible);
	Root = Scaler;
	if (GEngine && GEngine->GameViewport) { GEngine->GameViewport->AddViewportWidgetContent(Scaler, 10); }
}

void FDfUiHost::Shutdown()
{
	if (InputProcessor.IsValid() && FSlateApplication::IsInitialized())
	{
		FSlateApplication::Get().UnregisterInputPreProcessor(InputProcessor);
	}
	InputProcessor.Reset();
	if (Root.IsValid() && GEngine && GEngine->GameViewport) { GEngine->GameViewport->RemoveViewportWidgetContent(Root.ToSharedRef()); }
	Root.Reset(); Hud.Reset(); Computer.Reset(); MainMenu.Reset(); PauseMenu.Reset(); TutorialFloating.Reset(); TutorialDocked.Reset();
	Sim = nullptr;
	bInitialised = false;
}

void FDfUiHost::SetAirportIndex(const std::vector<dfl::AirportSummary>& Index)
{
	AirportIndex = Index;
	if (MainMenu.IsValid()) { MainMenu->RebuildAirportList(); }
}

void FDfUiHost::SetScreen(EDfUiScreen S)
{
	Screen = S;
	if (S == EDfUiScreen::MainMenu) { bPaused = false; bComputerOpen = false; Route.cancel(); TutorialState.skip(); }
	if (MainMenu.IsValid()) { MainMenu->SetVisibility(S == EDfUiScreen::MainMenu ? EVisibility::Visible : EVisibility::Collapsed); }
	if (Hud.IsValid()) { Hud->SetVisibility(S == EDfUiScreen::Playing ? EVisibility::SelfHitTestInvisible : EVisibility::Collapsed); }
	if (Computer.IsValid()) { Computer->SetVisibility(bComputerOpen ? EVisibility::Visible : EVisibility::Collapsed); }
	if (PauseMenu.IsValid()) { PauseMenu->SetVisibility(bPaused ? EVisibility::Visible : EVisibility::Collapsed); }
	UpdateInputMode();
}

void FDfUiHost::Tick(float DeltaSeconds, dfl::Simulation* InSim)
{
	if (!bInitialised) { return; }
	RealTimeSeconds += DeltaSeconds;
	Sim = InSim;
	ToastState.ttl = FMath::Max(0.f, ToastState.ttl - DeltaSeconds);
	Captions.tick(DeltaSeconds);

	if (Sim && Screen == EDfUiScreen::Playing)
	{
		const FString Icao = DfUi::S(Sim->airport().icao);
		if (Icao != CurrentIcao)
		{
			CurrentIcao = Icao;
			View.need_fit = true; RadarFocus = EDfRadarFocus::Fit;
			Route.cancel(); SelectedId = 0;
			if (Computer.IsValid()) { Computer->RebuildRadarGeometry(Sim->airport()); }
		}
		Captions.set_clock(dfl_ui::time_str(Sim->clock_hours()));
		const uint32 Sel = dfl_ui::choose_selected(Sim->aircraft(), SelectedId);
		if (Sel != SelectedId) { SelectedId = Sel; if (Callbacks.OnSelectionChanged) { Callbacks.OnSelectionChanged(Sel); } }
		if (Route.active && !Sim->find(Route.ac_id)) { Route.cancel(); }
		TutorialState.on_computer_state(bComputerOpen);
		if (!bPaused)
		{
			AutosaveAccum += DeltaSeconds;
			if (AutosaveAccum >= 10.f) { AutosaveAccum = 0.f; if (Callbacks.OnAutosave) { Callbacks.OnAutosave(); } }
		}
	}
	RefreshFocused();

	RefreshAccum += DeltaSeconds;
	if (RefreshAccum >= 0.1f)
	{
		RefreshAccum = 0.f;
		if (Screen == EDfUiScreen::Playing)
		{
			if (Hud.IsValid()) { Hud->Refresh(); }
			if (bComputerOpen && Computer.IsValid()) { Computer->Refresh(); }
		}
	}
	if (WantsMouseCursor() != bLastWantsCursor || !bInputModeInitialised) { UpdateInputMode(); }
}

void FDfUiHost::RefreshFocused()
{
	FocusedActions.clear();
	FString Sig;
	if (Sim && Screen == EDfUiScreen::Playing)
	{
		if (const dfl::Aircraft* A = Sim->find(SelectedId))
		{
			FocusedActions = dfl_ui::actions_for(Sim->airport(), GetDifficulty(), *A);
			Sig = FString::Printf(TEXT("%u"), A->id);
			for (const dfl_ui::Action& Act : FocusedActions) { Sig += TEXT("|") + DfUi::S(Act.label); }
		}
	}
	FocusedSignature = Sig;
}

// ------------------------------------------------------------------ feeds
void FDfUiHost::PushRadioEvent(const dfl::RadioEvent& E) { Captions.push_radio(E); }
void FDfUiHost::PushLocalCaption(const FString& Badge, const FString& Speaker, const FString& Text, bool bEmergency)
{
	Captions.push(dfl_ui::CaptionChannel::Local, DfUi::Std(Badge), DfUi::Std(Speaker), DfUi::Std(Text), bEmergency);
}
void FDfUiHost::ShowToast(const FString& Text, bool bOk) { ToastState.show(DfUi::Std(Text), bOk); }
void FDfUiHost::SetInteractionPrompt(const FString& Prompt) { InteractionPrompt = Prompt; }

void FDfUiHost::SelectAircraft(uint32 Id)
{
	if (Id == SelectedId) { return; }
	SelectedId = Id;
	RefreshFocused();
	if (Callbacks.OnSelectionChanged) { Callbacks.OnSelectionChanged(Id); }
}

// ------------------------------------------------------------------ input
bool FDfUiHost::WantsMouseCursor() const { return Screen == EDfUiScreen::MainMenu || bPaused || bComputerOpen; }

bool FDfUiHost::IsTextInputFocused() const
{
	if (!FSlateApplication::IsInitialized()) { return false; }
	const TSharedPtr<SWidget> W = FSlateApplication::Get().GetKeyboardFocusedWidget();
	if (!W.IsValid()) { return false; }
	const FName Type = W->GetType();
	return Type == FName(TEXT("SEditableText")) || Type == FName(TEXT("SMultiLineEditableText"));
}

void FDfUiHost::UpdateInputMode()
{
	bLastWantsCursor = WantsMouseCursor();
	bInputModeInitialised = true;
	APlayerController* PC = Controller.Get();
	if (!PC) { return; }
	if (bLastWantsCursor)
	{
		PC->bShowMouseCursor = true;
		FInputModeGameAndUI Mode;
		Mode.SetLockMouseToViewportBehavior(EMouseLockMode::DoNotLock);
		Mode.SetHideCursorDuringCapture(false);
		PC->SetInputMode(Mode);
	}
	else
	{
		PC->bShowMouseCursor = false;
		PC->SetInputMode(FInputModeGameOnly());
	}
}

bool FDfUiHost::HandleKeyDown(const FKey& Key)
{
	if (!bInitialised) { return false; }
	if (Key == EKeys::F11 && Callbacks.OnToggleFullscreen) { Callbacks.OnToggleFullscreen(); return true; }
	dfl_ui::UiKey K = dfl_ui::UiKey::Other;
	if (Key == EKeys::Tab) { K = dfl_ui::UiKey::Tab; }
	else if (Key == EKeys::Escape) { K = dfl_ui::UiKey::Escape; }
	else if (Key == EKeys::One || Key == EKeys::NumPadOne) { K = dfl_ui::UiKey::Num1; }
	else if (Key == EKeys::Two || Key == EKeys::NumPadTwo) { K = dfl_ui::UiKey::Num2; }
	else if (Key == EKeys::Three || Key == EKeys::NumPadThree) { K = dfl_ui::UiKey::Num3; }
	else if (Key == EKeys::Four || Key == EKeys::NumPadFour) { K = dfl_ui::UiKey::Num4; }
	else if (Key == EKeys::BackSpace) { K = dfl_ui::UiKey::Backspace; }
	else if (Key == EKeys::Comma) { K = dfl_ui::UiKey::Comma; }
	else if (Key == EKeys::Period) { K = dfl_ui::UiKey::Period; }
	else { return false; }

	dfl_ui::UiFlags F;
	F.in_game = Screen == EDfUiScreen::Playing;
	F.computer_open = bComputerOpen;
	F.pause_open = bPaused;
	F.route_active = Route.active;
	F.route_placing_hold = Route.placing_hold;
	F.radar_tab = Tab == EDfComputerTab::Radar;
	F.text_focused = IsTextInputFocused();
	const dfl_ui::UiAct Act = dfl_ui::route_key(K, F);
	switch (Act)
	{
	case dfl_ui::UiAct::None: return false;
	case dfl_ui::UiAct::ToggleComputer: SetComputerOpen(true); break;
	case dfl_ui::UiAct::CloseComputer: SetComputerOpen(false); break;
	case dfl_ui::UiAct::TogglePause: SetPaused(true); break;
	case dfl_ui::UiAct::ClosePause: SetPaused(false); break;
	case dfl_ui::UiAct::CancelRouteHold: Route.placing_hold = false; break;
	case dfl_ui::UiAct::CloseRouteBuilder: Route.cancel(); break;
	case dfl_ui::UiAct::HudAction1: RunHudAction(0); break;
	case dfl_ui::UiAct::HudAction2: RunHudAction(1); break;
	case dfl_ui::UiAct::HudAction3: RunHudAction(2); break;
	case dfl_ui::UiAct::HudAction4: RunHudAction(3); break;
	case dfl_ui::UiAct::RouteUndo: Route.undo(); break;
	case dfl_ui::UiAct::SelectPrev: if (Sim) { SelectAircraft(dfl_ui::cycle_selected(Sim->aircraft(), SelectedId, -1)); } break;
	case dfl_ui::UiAct::SelectNext: if (Sim) { SelectAircraft(dfl_ui::cycle_selected(Sim->aircraft(), SelectedId, +1)); } break;
	default: return false;
	}
	return true;
}

void FDfUiHost::RunHudAction(int Index)
{
	if (Index >= 0 && Index < (int)FocusedActions.size())
	{
		const dfl_ui::Action A = FocusedActions[(size_t)Index];
		ExecuteAction(A);
	}
}

// ------------------------------------------------------------------ state changes
void FDfUiHost::SetComputerOpen(bool bOpen)
{
	if (bOpen && (Screen != EDfUiScreen::Playing || bPaused || !Sim)) { return; }
	if (bComputerOpen == bOpen) { return; }
	bComputerOpen = bOpen;
	if (Computer.IsValid()) { Computer->SetVisibility(bOpen ? EVisibility::Visible : EVisibility::Collapsed); }
	if (!bOpen) { Route.cancel(); }
	if (Callbacks.OnComputerOpenChanged) { Callbacks.OnComputerOpenChanged(bOpen); }
	UpdateInputMode();
}

void FDfUiHost::SetPaused(bool bNewPaused)
{
	if (bNewPaused && Screen != EDfUiScreen::Playing) { return; }
	if (bPaused == bNewPaused) { return; }
	bPaused = bNewPaused;
	if (PauseMenu.IsValid()) { PauseMenu->SetVisibility(bPaused ? EVisibility::Visible : EVisibility::Collapsed); }
	if (Callbacks.OnPauseChanged) { Callbacks.OnPauseChanged(bPaused); }
	UpdateInputMode();
}

void FDfUiHost::StartTutorial()
{
	FDfUiSettings S2 = Settings;
	S2.Difficulty = 0.3f;
	ApplySettings(S2, true);
	if (Callbacks.OnStartTutorial) { Callbacks.OnStartTutorial(0.3f); }
	SetPaused(false);
	SetScreen(EDfUiScreen::Playing);
	TutorialState.start();
}

void FDfUiHost::OpenRouteBuilder(uint32 AircraftId)
{
	if (!Sim) { return; }
	const dfl::Aircraft* A = Sim->find(AircraftId);
	if (!A) { return; }
	SelectedId = AircraftId;
	dfl::Vec2 P; P.x = A->pos.x; P.z = A->pos.z;
	Route.begin(AircraftId, Sim->nearest_node(P));
	SetComputerOpen(true);
	Tab = EDfComputerTab::Radar;
	RadarFocus = EDfRadarFocus::Selected;
	View.zoom = std::min(std::max(View.zoom, View.fit_zoom * 4.f), View.max_zoom());
}

void FDfUiHost::ExecuteAction(const dfl_ui::Action& A)
{
	if (A.is_route) { OpenRouteBuilder(A.cmd.aircraft_id); }
	else { IssueCommand(A.cmd); }
}

dfl::CommandResult FDfUiHost::IssueCommand(const dfl::Command& Cmd)
{
	dfl::CommandResult R;
	if (Callbacks.IssueCommand) { R = Callbacks.IssueCommand(Cmd); }
	else if (Sim) { R = Sim->issue(Cmd); }
	else { R.ok = false; R.message = "No simulation running."; }
	ToastState.show(R.message.empty() ? std::string(R.ok ? "Done" : "Refused") : R.message, R.ok);
	return R;
}

void FDfUiHost::ApplySettings(const FDfUiSettings& NewSettings, bool bSave)
{
	const float OldDifficulty = Settings.Difficulty;
	Settings = NewSettings;
	if (FMath::Abs(OldDifficulty - Settings.Difficulty) > 1e-4f)
	{
		if (Callbacks.OnDifficultyChanged) { Callbacks.OnDifficultyChanged(Settings.Difficulty); }
		else if (Sim) { Sim->set_difficulty(Settings.Difficulty); }
	}
	if (bSave) { SaveSettings(); }
}
