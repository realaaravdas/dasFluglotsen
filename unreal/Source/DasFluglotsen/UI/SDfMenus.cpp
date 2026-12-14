#include "UI/SDfMenus.h"

#include "UI/DfUiHost.h"
#include "UI/DfUiStyle.h"

#include "Widgets/Input/SButton.h"
#include "Widgets/Input/SMultiLineEditableTextBox.h"
#include "Widgets/Input/SSlider.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Layout/SScrollBox.h"
#include "Widgets/Layout/SSpacer.h"
#include "Widgets/Layout/SWidgetSwitcher.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

#include <algorithm>
#include <cmath>

using namespace DfUi;

namespace
{
	const dfl::WeatherType kMenuWeathers[] = {
		dfl::WeatherType::Clear, dfl::WeatherType::Cloudy, dfl::WeatherType::Rain,
		dfl::WeatherType::Fog, dfl::WeatherType::Snow, dfl::WeatherType::Thunderstorm };
	struct FRegionChip { const TCHAR* Name; int32 Tag; };
	const FRegionChip kRegions[] = {
		{ TEXT("All"), -1 }, { TEXT("US"), (int32)dfl::RegionTag::US }, { TEXT("UK"), (int32)dfl::RegionTag::UK },
		{ TEXT("Sweden"), (int32)dfl::RegionTag::Sweden }, { TEXT("Swiss"), (int32)dfl::RegionTag::Switzerland },
		{ TEXT("Germany"), (int32)dfl::RegionTag::Germany }, { TEXT("India"), (int32)dfl::RegionTag::India },
		{ TEXT("China/HK"), (int32)dfl::RegionTag::ChinaHK } };
}

// ------------------------------------------------------------------ difficulty panel
TSharedRef<SWidget> MakeDifficultyPanel(FDfUiHost* H, bool bShowDetails)
{
	TSharedRef<SVerticalBox> Box = SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().FillWidth(1.f)
			[
				MakeDynText([H]() { return S(dfl_ui::difficulty_name(H->Settings.Difficulty)); }, 18, [H]() { return FromRgb(dfl_ui::tier_color(H->Settings.Difficulty)); }, true)
			]
			+ SHorizontalBox::Slot().AutoWidth()
			[
				MakeDynText([H]() { return FString::Printf(TEXT("%.0f%%"), H->Settings.Difficulty * 100.f); }, 12, []() { return TextDim(); })
			]
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 0)
		[
			SNew(SSlider)
			.Value_Lambda([H]() { return H->Settings.Difficulty; })
			.StepSize(0.05f)
			.OnValueChanged_Lambda([H](float V)
			{
				FDfUiSettings S2 = H->Settings;
				S2.Difficulty = std::min(std::max(std::round(V * 20.f) / 20.f, 0.f), 1.f);
				H->ApplySettings(S2, false);
			})
			.OnMouseCaptureEnd(FSimpleDelegate::CreateLambda([H]() { H->ApplySettings(H->Settings, true); }))
		]
		+ SVerticalBox::Slot().AutoHeight()
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().FillWidth(1.f)[ MakeText(TEXT("RELAXED"), 9, TextMute()) ]
			+ SHorizontalBox::Slot().AutoWidth()[ MakeText(TEXT("REALISTIC"), 9, TextMute()) ]
		];
	if (bShowDetails)
	{
		Box->AddSlot().AutoHeight().Padding(0, 8, 0, 0)
		[
			MakeDynText([H]()
			{
				FString Out;
				for (const std::string& L : dfl_ui::difficulty_summary(H->Settings.Difficulty)) { Out += S(L) + TEXT("\n"); }
				return Out;
			}, 11, []() { return TextDim(); }, false, true)
		];
	}
	return Box;
}

// ------------------------------------------------------------------ main menu
TSharedRef<SWidget> SDfMainMenu::MakeItem(const FString& Title, const FString& Sub, ETab T)
{
	return SNew(SButton)
		.ButtonStyle(&FStyleSet::Get().Plain)
		.ContentPadding(FMargin(0.f))
		.OnClicked_Lambda([this, T]() { Tab = T; return FReply::Handled(); })
		[
			SNew(SBorder)
			.BorderImage(&FStyleSet::Get().Solid)
			.BorderBackgroundColor_Lambda([this, T]() { return FSlateColor(Tab == T ? WithAlpha(Amber(), 0.22f) : FLinearColor(1.f, 1.f, 1.f, 0.04f)); })
			.Padding(FMargin(14.f, 10.f))
			[
				SNew(SVerticalBox)
				+ SVerticalBox::Slot().AutoHeight()
				[
					SNew(STextBlock).Text(FText::FromString(Title)).Font(Font(17, true))
					.ColorAndOpacity_Lambda([this, T]() { return FSlateColor(Tab == T ? Amber() : TextCol()); })
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 2, 0, 0)
				[
					MakeText(Sub, 11, TextDim())
				]
			]
		];
}

const dfl::AirportSummary* SDfMainMenu::FindSelected() const
{
	if (!Host) { return nullptr; }
	for (const dfl::AirportSummary& A : Host->AirportIndex) { if (S(A.icao) == SelectedIcao) { return &A; } }
	return nullptr;
}

void SDfMainMenu::Construct(const FArguments& InArgs)
{
	Host = InArgs._Host;
	FDfUiHost* H = Host;
	AirportList = SNew(SVerticalBox);

	TSharedRef<SWidget> Left =
		SNew(SBox).WidthOverride(340.f)
		[
			SNew(SVerticalBox)
			+ SVerticalBox::Slot().AutoHeight()[ MakeText(TEXT("DAS"), 40, Amber(), true) ]
			+ SVerticalBox::Slot().AutoHeight()[ MakeText(TEXT("FLUGLOTSEN"), 40, TextCol(), true) ]
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 24)[ MakeText(TEXT("ATC CAREER SIMULATOR"), 12, TextDim(), true) ]
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)[ MakeItem(TEXT("Career Story"), TEXT("Seven chapters, Lapland to Atlanta"), ETab::Story) ]
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)[ MakeItem(TEXT("Free Shift"), TEXT("Pick any airport"), ETab::FreeShift) ]
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)[ MakeItem(TEXT("Tutorial"), TEXT("Guided first shift at San Francisco"), ETab::Tutorial) ]
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)[ MakeItem(TEXT("Load Game"), TEXT("Resume a save or import a code"), ETab::Load) ]
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 14, 0, 0)
			[
				SNew(SBox)
				.Visibility(TAttribute<EVisibility>::CreateLambda([H]() { return H->Callbacks.OnQuitGame ? EVisibility::Visible : EVisibility::Collapsed; }))
				[
					MakeButton(TEXT("Quit"), EBtn::Danger, [H]() { if (H->Callbacks.OnQuitGame) { H->Callbacks.OnQuitGame(); } }, 12)
				]
			]
		];

	TSharedRef<SWidget> Detail =
		SNew(SBox).WidthOverride(470.f)
		[
			MakePanel(
				SNew(SWidgetSwitcher)
				.WidgetIndex(TAttribute<int32>::CreateLambda([this]() { return (int32)Tab; }))
				+ SWidgetSwitcher::Slot()[ BuildStoryTab() ]
				+ SWidgetSwitcher::Slot()[ BuildFreeShiftTab() ]
				+ SWidgetSwitcher::Slot()[ BuildTutorialTab() ]
				+ SWidgetSwitcher::Slot()[ BuildLoadTab() ],
				FMargin(16.f))
		];

	TSharedRef<SWidget> Diff =
		SNew(SBox).WidthOverride(292.f)
		.Visibility(TAttribute<EVisibility>::CreateLambda([this]() { return (Tab == ETab::Story || Tab == ETab::FreeShift) ? EVisibility::Visible : EVisibility::Collapsed; }))
		[
			MakePanel(
				SNew(SVerticalBox)
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)[ MakeText(TEXT("DIFFICULTY"), 12, Amber(), true) ]
				+ SVerticalBox::Slot().AutoHeight()[ MakeDifficultyPanel(H, true) ],
				FMargin(14.f))
		];

	ChildSlot
	[
		SNew(SOverlay)
		+ SOverlay::Slot()[ SNew(SBorder).BorderImage(&FStyleSet::Get().Dim) ]
		+ SOverlay::Slot().HAlign(HAlign_Left).VAlign(VAlign_Center).Padding(56, 0, 0, 0)
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[ Left ]
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Top).Padding(40, 0, 0, 0)[ Detail ]
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Top).Padding(24, 0, 0, 0)[ Diff ]
		]
		+ SOverlay::Slot().HAlign(HAlign_Left).VAlign(VAlign_Bottom).Padding(56, 0, 0, 20)
		[
			MakeText(TEXT("ALPHA 0.1.0  -  REAL AIRPORTS  -  MAP DATA (C) OPENSTREETMAP CONTRIBUTORS"), 10, TextMute())
		]
	];
	RebuildAirportList();
}

TSharedRef<SWidget> SDfMainMenu::BuildStoryTab()
{
	FDfUiHost* H = Host;
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ MakeText(TEXT("CAREER STORY"), 14, Amber(), true) ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 14)
		[
			MakeText(TEXT("Start as a trainee controller in Lapland and work your way through seven chapters to the busiest tower in the world. Earn reputation and budget, unlock airports and upgrades, and keep everyone safe."), 12, TextDim(), false, true)
		]
		+ SVerticalBox::Slot().AutoHeight()
		[
			MakeButton(TEXT("Start story"), EBtn::Go, [H]()
			{
				if (H->Callbacks.OnStartStory) { H->Callbacks.OnStartStory(H->Settings.Difficulty); }
				H->ApplySettings(H->Settings, true);
				H->SetScreen(EDfUiScreen::Playing);
			}, 14, [H]() { return (bool)H->Callbacks.OnStartStory; }, TEXT("Begin Chapter 1"))
		];
}

TSharedRef<SWidget> SDfMainMenu::BuildFreeShiftTab()
{
	FDfUiHost* H = Host;
	TSharedRef<SHorizontalBox> Regions = SNew(SHorizontalBox);
	for (const FRegionChip& R : kRegions)
	{
		const int32 ChipTag = R.Tag;
		const FString Name = R.Name;
		Regions->AddSlot().AutoWidth().Padding(0, 0, 4, 4)
		[
			MakeToggleButton([Name]() { return Name; }, [this, ChipTag]() { return RegionFilter == ChipTag; },
				[this, ChipTag]() { RegionFilter = ChipTag; RebuildAirportList(); }, 11)
		];
	}
	TSharedRef<SHorizontalBox> Weathers = SNew(SHorizontalBox);
	for (const dfl::WeatherType W : kMenuWeathers)
	{
		Weathers->AddSlot().AutoWidth().Padding(0, 0, 4, 4)
		[
			MakeToggleButton([W]() { return S(dfl_ui::weather_name(W)); }, [this, W]() { return Weather == W; }, [this, W]() { Weather = W; }, 11)
		];
	}
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ MakeText(TEXT("FREE SHIFT"), 14, Amber(), true) ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)[ Regions ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 0)
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 10, 0)[ MakeText(TEXT("Hour"), 12, TextDim()) ]
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
			[
				SNew(SBox).WidthOverride(240.f)
				[
					SNew(SSlider).Value_Lambda([this]() { return Hour / 23.5f; }).StepSize(0.5f / 23.5f)
					.OnValueChanged_Lambda([this](float V) { Hour = std::round(std::min(std::max(V, 0.f), 1.f) * 47.f) * 0.5f; })
				]
			]
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(10, 0, 0, 0)
			[
				MakeDynText([this]() { return S(dfl_ui::time_str(Hour)); }, 14, []() { return Cyan(); }, true)
			]
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 0)[ Weathers ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 0)
		[
			MakeCard(
				SNew(SVerticalBox)
				+ SVerticalBox::Slot().AutoHeight()
				[
					MakeDynText([this]()
					{
						const dfl::AirportSummary* A = FindSelected();
						return A ? S(A->icao + (A->iata.empty() ? "" : " (" + A->iata + ")") + "  " + A->name) : FString(TEXT("Select an airport"));
					}, 14, []() { return TextCol(); }, true, true)
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 2, 0, 0)
				[
					MakeDynText([this]()
					{
						const dfl::AirportSummary* A = FindSelected();
						if (!A) { return FString(); }
						return S(A->city + ", " + A->country + "   " + std::to_string(A->runways) + " runways   difficulty " + std::to_string(A->difficulty) + "/5");
					}, 11, []() { return TextDim(); }, false, true)
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)
				[
					MakeButton(TEXT("Start shift"), EBtn::Go, [this]() { StartFreeShift(); }, 13,
						[this]() { return FindSelected() != nullptr && (bool)Host->Callbacks.OnStartFreeShift; })
				],
				false, FMargin(10.f))
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)
		[
			SNew(SBox).HeightOverride(250.f)
			[
				SNew(SBorder).BorderImage(&FStyleSet::Get().GlassDeep).Padding(FMargin(4.f))
				[
					SNew(SScrollBox)
					+ SScrollBox::Slot()[ AirportList.ToSharedRef() ]
				]
			]
		];
}

void SDfMainMenu::RebuildAirportList()
{
	if (!AirportList.IsValid() || !Host) { return; }
	AirportList->ClearChildren();
	const std::vector<dfl_ui::AirportRow> Rows = dfl_ui::filter_airports(Host->AirportIndex, RegionFilter);
	for (const dfl_ui::AirportRow& R : Rows)
	{
		const FString Icao = S(Host->AirportIndex[R.index].icao);
		const FString Label = S(R.label);
		AirportList->AddSlot().AutoHeight().Padding(0, 1)
		[
			MakeToggleButton([Label]() { return Label; }, [this, Icao]() { return SelectedIcao == Icao; }, [this, Icao]() { SelectedIcao = Icao; }, 11)
		];
	}
	if (Rows.empty())
	{
		AirportList->AddSlot().AutoHeight().Padding(8)[ MakeText(TEXT("No airports loaded."), 11, TextMute()) ];
	}
}

void SDfMainMenu::StartFreeShift()
{
	if (!Host || !Host->Callbacks.OnStartFreeShift || !FindSelected()) { return; }
	Host->ApplySettings(Host->Settings, true);
	Host->Callbacks.OnStartFreeShift(SelectedIcao, Hour, Weather, Host->Settings.Difficulty);
	Host->SetScreen(EDfUiScreen::Playing);
}

TSharedRef<SWidget> SDfMainMenu::BuildTutorialTab()
{
	FDfUiHost* H = Host;
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ MakeText(TEXT("TUTORIAL"), 14, Amber(), true) ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 14)
		[
			MakeText(TEXT("A guided first shift at San Francisco: 14:00, clear weather, Controller difficulty. A coach card walks you through the radar, clearances, taxi routes and departures."), 12, TextDim(), false, true)
		]
		+ SVerticalBox::Slot().AutoHeight()
		[
			MakeButton(TEXT("Start tutorial"), EBtn::Go, [H]() { H->StartTutorial(); }, 14, [H]() { return (bool)H->Callbacks.OnStartTutorial; })
		];
}

TSharedRef<SWidget> SDfMainMenu::BuildLoadTab()
{
	FDfUiHost* H = Host;
	ImportBox = SNew(SMultiLineEditableTextBox).HintText(FText::FromString(TEXT("Paste a DFL1: save code here"))).AutoWrapText(true);
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()[ MakeText(TEXT("LOAD GAME"), 14, Amber(), true) ]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 10, 0, 0)
		[
			MakeButton(TEXT("Resume local save"), EBtn::Go, [this, H]()
			{
				if (!H->Callbacks.OnResumeLocalSave) { LoadStatus = TEXT("Loading is not wired up in this build."); bLoadOk = false; return; }
				const FString Err = H->Callbacks.OnResumeLocalSave();
				bLoadOk = Err.IsEmpty(); LoadStatus = bLoadOk ? FString(TEXT("Save loaded.")) : Err;
				if (bLoadOk) { H->SetScreen(EDfUiScreen::Playing); }
			}, 13)
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 14, 0, 4)[ MakeText(TEXT("Import DFL1 code"), 12, TextDim(), true) ]
		+ SVerticalBox::Slot().AutoHeight()
		[
			SNew(SBox).HeightOverride(130.f)[ ImportBox.ToSharedRef() ]
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)
		[
			MakeButton(TEXT("Import code"), EBtn::Primary, [this, H]()
			{
				const FString Code = ImportBox->GetText().ToString();
				if (!dfl_ui::looks_like_save_code(Std(Code))) { LoadStatus = TEXT("That does not look like a DFL1: save code."); bLoadOk = false; return; }
				if (!H->Callbacks.OnImportSaveCode) { LoadStatus = TEXT("Import is not wired up in this build."); bLoadOk = false; return; }
				const FString Err = H->Callbacks.OnImportSaveCode(Code);
				bLoadOk = Err.IsEmpty(); LoadStatus = bLoadOk ? FString(TEXT("Save imported.")) : Err;
				if (bLoadOk) { H->SetScreen(EDfUiScreen::Playing); }
			}, 13)
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)
		[
			MakeDynText([this]() { return LoadStatus; }, 12, [this]() { return bLoadOk ? Green() : Red(); }, true, true)
		];
}

// ------------------------------------------------------------------ pause menu
void SDfPauseMenu::Construct(const FArguments& InArgs)
{
	Host = InArgs._Host;
	FDfUiHost* H = Host;
	auto Row = [](const TCHAR* Label, TSharedRef<SWidget> W) -> TSharedRef<SWidget>
	{
		return SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().FillWidth(1.f).VAlign(VAlign_Center)[ MakeText(Label, 12, TextDim()) ]
			+ SHorizontalBox::Slot().AutoWidth()[ W ];
	};

	ChildSlot
	[
		SNew(SOverlay)
		+ SOverlay::Slot()[ SNew(SBorder).BorderImage(&FStyleSet::Get().Dim) ]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Center)
		[
			SNew(SBox).WidthOverride(480.f)
			[
				MakePanel(
					SNew(SVerticalBox)
					+ SVerticalBox::Slot().AutoHeight()[ MakeText(TEXT("PAUSED"), 22, TextCol(), true) ]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 12)[ MakeText(TEXT("Settings"), 12, TextDim()) ]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 12)
					[
						MakeButton(TEXT("Resume shift"), EBtn::Go, [H]() { H->SetPaused(false); }, 14)
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 4)[ MakeText(TEXT("DIFFICULTY"), 11, Amber(), true) ]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 12)[ MakeDifficultyPanel(H, true) ]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 4)[ MakeText(TEXT("INTERFACE"), 11, Amber(), true) ]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)
					[
						Row(TEXT("UI scale"),
							SNew(SHorizontalBox)
							+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 8, 0)
							[
								MakeToggleButton([H]() { return FString(TEXT("Auto")); }, [H]() { return H->Settings.UiScale <= 0.01f; },
									[H]() { FDfUiSettings S2 = H->Settings; S2.UiScale = S2.UiScale <= 0.01f ? 1.f : 0.f; H->ApplySettings(S2, true); }, 11)
							]
							+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
							[
								SNew(SBox).WidthOverride(180.f)
								[
									SNew(SSlider)
									.Value_Lambda([H]() { return (std::min(std::max(H->Settings.UiScale, 0.75f), 2.5f) - 0.75f) / 1.75f; })
									.IsEnabled(TAttribute<bool>::CreateLambda([H]() { return H->Settings.UiScale > 0.01f; }))
									.OnValueChanged_Lambda([H](float V)
									{
										FDfUiSettings S2 = H->Settings;
										S2.UiScale = 0.75f + V * 1.75f;
										H->ApplySettings(S2, false);
									})
									.OnMouseCaptureEnd(FSimpleDelegate::CreateLambda([H]() { H->ApplySettings(H->Settings, true); }))
								]
							])
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)
					[
						Row(TEXT("Pilot language"),
							MakeToggleButton([H]() { return H->Settings.bCleanPilotLanguage ? FString(TEXT("clean")) : FString(TEXT("spicy")); }, []() { return true; },
								[H]()
								{
									FDfUiSettings S2 = H->Settings; S2.bCleanPilotLanguage = !S2.bCleanPilotLanguage;
									H->ApplySettings(S2, true);
									if (H->Callbacks.OnPilotLanguageChanged) { H->Callbacks.OnPilotLanguageChanged(S2.bCleanPilotLanguage); }
								}, 11))
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 12)
					[
						SNew(SBox)
						.Visibility(TAttribute<EVisibility>::CreateLambda([H]() { return H->Callbacks.OnToggleFullscreen ? EVisibility::Visible : EVisibility::Collapsed; }))
						[
							Row(TEXT("Window"), MakeButton(TEXT("Fullscreen [F11]"), EBtn::Ghost, [H]() { if (H->Callbacks.OnToggleFullscreen) { H->Callbacks.OnToggleFullscreen(); } }, 11))
						]
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)
					[
						MakeButton(TEXT("Save game"), EBtn::Info, [this, H]()
						{
							if (H->Callbacks.OnSaveToDisk) { const FString M = H->Callbacks.OnSaveToDisk(); Status = M.IsEmpty() ? FString(TEXT("Saved.")) : M; }
							else { Status = TEXT("Saving is not wired up in this build."); }
						}, 12)
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)
					[
						MakeButton(TEXT("Replay tutorial"), EBtn::Ghost, [H]() { H->StartTutorial(); }, 12, [H]() { return (bool)H->Callbacks.OnStartTutorial; })
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)
					[
						MakeButton(TEXT("Save and exit to menu"), EBtn::Danger, [H]()
						{
							if (H->Callbacks.OnSaveToDisk) { H->Callbacks.OnSaveToDisk(); }
							H->SetPaused(false);
							H->SetComputerOpen(false);
							H->SetScreen(EDfUiScreen::MainMenu);
							if (H->Callbacks.OnExitToMenu) { H->Callbacks.OnExitToMenu(); }
						}, 12)
					]
					+ SVerticalBox::Slot().AutoHeight()
					[
						MakeDynText([this]() { return Status; }, 11, []() { return Green(); }, false, true)
					],
					FMargin(20.f))
			]
		]
	];
}
