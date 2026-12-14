#include "UI/SDfComputer.h"

#include "UI/DfUiHost.h"
#include "UI/DfUiStyle.h"
#include "UI/SDfRadarScope.h"

#include "HAL/PlatformApplicationMisc.h"
#include "Framework/Application/SlateApplication.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/Input/SMultiLineEditableTextBox.h"
#include "Widgets/Input/SSlider.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Layout/SScrollBox.h"
#include "Widgets/Layout/SSpacer.h"
#include "Widgets/SNullWidget.h"
#include "Widgets/Layout/SWidgetSwitcher.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

#include <algorithm>

using namespace DfUi;

namespace
{
	const dfl::WeatherType kWeathers[] = {
		dfl::WeatherType::Clear, dfl::WeatherType::Cloudy, dfl::WeatherType::Rain, dfl::WeatherType::Fog,
		dfl::WeatherType::Snow, dfl::WeatherType::Thunderstorm, dfl::WeatherType::WindShear };

	FLinearColor LogColor(dfl::LogKind K)
	{
		switch (K)
		{
		case dfl::LogKind::Instruction: return Cyan();
		case dfl::LogKind::Request: return Amber();
		case dfl::LogKind::Warning: return Rgb8(255, 140, 60);
		case dfl::LogKind::Incident: return Red();
		case dfl::LogKind::Score: return Green();
		default: return Rgb8(150, 165, 190);
		}
	}
	const TCHAR* LogTag(dfl::LogKind K)
	{
		switch (K)
		{
		case dfl::LogKind::Instruction: return TEXT("TWR");
		case dfl::LogKind::Request: return TEXT("REQ");
		case dfl::LogKind::Warning: return TEXT("WARN");
		case dfl::LogKind::Incident: return TEXT("INCD");
		case dfl::LogKind::Score: return TEXT("DONE");
		default: return TEXT("INFO");
		}
	}
	const dfl::Aircraft* FindAc(FDfUiHost* H, uint32 Id) { return (H && H->Sim) ? H->Sim->find(Id) : nullptr; }
}

void SDfComputer::Construct(const FArguments& InArgs)
{
	Host = InArgs._Host;
	FDfUiHost* H = Host;
	SideActions = SNew(SVerticalBox);
	for (int32 i = 0; i < 3; ++i) { StripBoxes[i] = SNew(SVerticalBox); }
	LogBox = SNew(SVerticalBox);
	CaptionHistoryBox = SNew(SVerticalBox);

	auto TabButton = [H](const TCHAR* Name, EDfComputerTab T) -> TSharedRef<SWidget>
	{
		const FString Label = Name;
		return MakeToggleButton([Label]() { return Label; }, [H, T]() { return H->Tab == T; }, [H, T]() { H->Tab = T; }, 12);
	};

	TSharedRef<SWidget> StripsTab = MakeToggleButton(
		[H]()
		{
			const int32 N = H->Sim ? dfl_ui::count_waiting(H->Sim->aircraft()) : 0;
			return N > 0 ? FString::Printf(TEXT("Flight Strips (%d)"), N) : FString(TEXT("Flight Strips"));
		},
		[H]() { return H->Tab == EDfComputerTab::Strips; }, [H]() { H->Tab = EDfComputerTab::Strips; }, 12);

	ChildSlot
	[
		SNew(SOverlay)
		+ SOverlay::Slot()
		[
			SNew(SBorder).BorderImage(&FStyleSet::Get().Dim)
		]
		+ SOverlay::Slot().Padding(36, 52, 36, 30)
		[
			MakePanel(
				SNew(SVerticalBox)
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 8)
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 14, 0)
					[
						MakeText(TEXT("ATC COMPUTER"), 14, Amber(), true)
					]
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ TabButton(TEXT("STARS Radar"), EDfComputerTab::Radar) ]
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ StripsTab ]
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ TabButton(TEXT("ATIS"), EDfComputerTab::Atis) ]
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ TabButton(TEXT("ATC Log"), EDfComputerTab::Log) ]
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ TabButton(TEXT("Captions"), EDfComputerTab::Captions) ]
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ TabButton(TEXT("Save"), EDfComputerTab::Save) ]
					+ SHorizontalBox::Slot().FillWidth(1.f)[ SNew(SSpacer) ]
					+ SHorizontalBox::Slot().AutoWidth()
					[
						MakeButton(TEXT("Close [Tab]"), EBtn::Ghost, [H]() { H->SetComputerOpen(false); }, 12)
					]
				]
				+ SVerticalBox::Slot().FillHeight(1.f)
				[
					SNew(SWidgetSwitcher)
					.WidgetIndex(TAttribute<int32>::CreateLambda([H]() { return (int32)H->Tab; }))
					+ SWidgetSwitcher::Slot()[ BuildRadarTab() ]
					+ SWidgetSwitcher::Slot()[ BuildStripsTab() ]
					+ SWidgetSwitcher::Slot()[ BuildAtisTab() ]
					+ SWidgetSwitcher::Slot()[ BuildLogTab() ]
					+ SWidgetSwitcher::Slot()[ BuildCaptionsTab() ]
					+ SWidgetSwitcher::Slot()[ BuildSaveTab() ]
				],
				FMargin(14.f))
		]
	];
}

void SDfComputer::RebuildRadarGeometry(const dfl::AirportDef& Airport)
{
	if (Radar.IsValid()) { Radar->RebuildGeometry(Airport); }
}

// ------------------------------------------------------------------ radar tab
TSharedRef<SWidget> SDfComputer::BuildRadarTab()
{
	FDfUiHost* H = Host;
	Radar = SNew(SDfRadarScope).Host(H);
	SDfRadarScope* R = Radar.Get();

	auto Focus = [H](EDfRadarFocus F) { return [H, F]() { H->RadarFocus = F; }; };

	TSharedRef<SWidget> Toolbar =
		SNew(SHorizontalBox)
		+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ MakeButton(TEXT("+"), EBtn::Ghost, [H]() { H->View.zoom_factor(1.5f); }, 13) ]
		+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ MakeButton(TEXT("-"), EBtn::Ghost, [H]() { H->View.zoom_factor(1.f / 1.5f); }, 13) ]
		+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ MakeButton(TEXT("Fit"), EBtn::Ghost, Focus(EDfRadarFocus::Fit), 11, nullptr, TEXT("Fit airfield")) ]
		+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ MakeButton(TEXT("Tower"), EBtn::Ghost, Focus(EDfRadarFocus::Tower), 11, nullptr, TEXT("Centre on tower")) ]
		+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ MakeButton(TEXT("Selected"), EBtn::Ghost, Focus(EDfRadarFocus::Selected), 11, nullptr, TEXT("Centre on selected aircraft")) ]
		+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 10, 0)[ MakeButton(TEXT("All traffic"), EBtn::Ghost, Focus(EDfRadarFocus::AllTraffic), 11, nullptr, TEXT("Show all traffic")) ]
		+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ MakeToggleButton([]() { return FString(TEXT("Taxiways")); }, [R]() { return R->bShowTaxiwayNames; }, [R]() { R->bShowTaxiwayNames = !R->bShowTaxiwayNames; }, 11) ]
		+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 4, 0)[ MakeToggleButton([]() { return FString(TEXT("Gates")); }, [R]() { return R->bShowGates; }, [R]() { R->bShowGates = !R->bShowGates; }, 11) ]
		+ SHorizontalBox::Slot().AutoWidth()[ MakeToggleButton([]() { return FString(TEXT("Rings")); }, [R]() { return R->bShowRings; }, [R]() { R->bShowRings = !R->bShowRings; }, 11) ];

	TSharedRef<SWidget> Side =
		SNew(SBox).WidthOverride(350.f)
		[
			SNew(SScrollBox)
			+ SScrollBox::Slot()
			[
				SNew(SVerticalBox)
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 8)
				[
					MakeCard(
						SNew(SVerticalBox)
						+ SVerticalBox::Slot().AutoHeight()
						[
							MakeDynText([H]()
							{
								const dfl::Aircraft* A = FindAc(H, H->SelectedId);
								return A ? S(A->radio_callsign.empty() ? A->callsign : A->radio_callsign) : FString(TEXT("No aircraft selected"));
							}, 15, []() { return TextCol(); }, true)
						]
						+ SVerticalBox::Slot().AutoHeight().Padding(0, 2, 0, 0)
						[
							MakeDynText([H]()
							{
								const dfl::Aircraft* A = FindAc(H, H->SelectedId);
								if (!A) { return FString(); }
								return S(A->aircraft_type + "  -  " + dfl_ui::phase_name(A->phase) + "  -  " + dfl_ui::clearance_data_line(H->Sim->airport(), *A));
							}, 11, []() { return TextDim(); }, false, true)
						]
						+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 0)
						[
							MakeDynText([H]()
							{
								const dfl::Aircraft* A = FindAc(H, H->SelectedId);
								return A ? S(dfl_ui::status_of(*A).long_text) : FString();
							}, 11, [H]()
							{
								const dfl::Aircraft* A = FindAc(H, H->SelectedId);
								return A ? SevColor(dfl_ui::status_of(*A).sev) : TextDim();
							}, false, true)
						]
						+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)
						[
							SideActions.ToSharedRef()
						])
				]
				+ SVerticalBox::Slot().AutoHeight()
				[
					BuildRoutePanel()
				]
			]
		];

	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)[ Toolbar ]
		+ SVerticalBox::Slot().FillHeight(1.f)
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().FillWidth(1.f).Padding(0, 0, 8, 0)
			[
				SNew(SBorder).BorderImage(&FStyleSet::Get().GlassDeep).Padding(FMargin(2.f))
				[
					Radar.ToSharedRef()
				]
			]
			+ SHorizontalBox::Slot().AutoWidth()[ Side ]
		];
}

TSharedRef<SWidget> SDfComputer::BuildRoutePanel()
{
	FDfUiHost* H = Host;
	auto Active = [H]() { return H->Route.active; };
	return SNew(SBox)
		.Visibility(TAttribute<EVisibility>::CreateLambda([H]() { return H->Route.active ? EVisibility::Visible : EVisibility::Collapsed; }))
		[
			MakeCard(
				SNew(SVerticalBox)
				+ SVerticalBox::Slot().AutoHeight()
				[
					MakeText(TEXT("TAXI ROUTE BUILDER"), 12, Cyan(), true)
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 0)
				[
					MakeText(TEXT("Click a highlighted node to extend, or a far node for the shortest path. Right-click / Backspace = undo."), 10, TextMute(), false, true)
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 0)
				[
					MakeDynText([this]() { return RouteReadout; }, 12, []() { return TextCol(); }, true, true)
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 0)
				[
					MakeDynText([this]() { return RouteWarning; }, 11, []() { return Amber(); }, false, true)
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
					[
						MakeButton(TEXT("Issue taxi route"), EBtn::Go,
							[H]()
							{
								if (!H->Route.can_issue()) { return; }
								const dfl::CommandResult R = H->IssueCommand(H->Route.build_command());
								if (R.ok) { H->Route.cancel(); }
							}, 12,
							[H]()
							{
								if (!H->Route.can_issue() || !H->Sim) { return false; }
								return H->Sim->validate_route(H->Route.nodes).empty();
							})
					]
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)[ MakeButton(TEXT("Undo"), EBtn::Ghost, [H]() { H->Route.undo(); }, 12) ]
					+ SHorizontalBox::Slot().AutoWidth()[ MakeButton(TEXT("Clear"), EBtn::Ghost, [H]() { H->Route.clear_keep_start(); }, 12) ]
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 0)
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
					[
						MakeButton(TEXT("Add hold-short"), EBtn::Primary,
							[H]() { H->Route.placing_hold = !H->Route.placing_hold; }, 11,
							[H]() { return H->Route.can_place_hold(H->GetDifficulty()); },
							TEXT("Place a hold-short marker on a route node (Senior Controller difficulty and above)"))
					]
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
					[
						MakeButton(TEXT("Remove hold"), EBtn::Ghost, [H]() { H->Route.hold_short.clear(); H->Route.placing_hold = false; }, 11,
							[H]() { return !H->Route.hold_short.empty(); })
					]
					+ SHorizontalBox::Slot().AutoWidth()[ MakeButton(TEXT("Close"), EBtn::Danger, [H]() { H->Route.cancel(); }, 11) ]
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 0)
				[
					MakeDynText([H]()
					{
						const dfl::Difficulty D = H->GetDifficulty();
						if (H->Route.placing_hold) { return FString(TEXT("Click a route node to place the hold-short point.")); }
						return D.hold_short_required() ? FString() : FString(TEXT("Hold-short points are only honoured from Senior Controller difficulty."));
					}, 10, []() { return TextMute(); }, false, true)
				])
		];
}

// ------------------------------------------------------------------ strips tab
TSharedRef<SWidget> SDfComputer::BuildStripsTab()
{
	const TCHAR* Titles[3] = { TEXT("ARRIVALS"), TEXT("GROUND"), TEXT("DEPARTURES") };
	const TCHAR* Subs[3] = { TEXT("inbound and rolling out"), TEXT("gates, taxiways, pushback"), TEXT("holding, lining up, rolling") };
	TSharedRef<SHorizontalBox> Row = SNew(SHorizontalBox);
	for (int32 i = 0; i < 3; ++i)
	{
		Row->AddSlot().FillWidth(1.f).Padding(i == 0 ? 0 : 6, 0, 0, 0)
		[
			SNew(SVerticalBox)
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 4)
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 8, 0)[ MakeText(Titles[i], 12, Amber(), true) ]
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)[ MakeText(Subs[i], 10, TextMute()) ]
			]
			+ SVerticalBox::Slot().FillHeight(1.f)
			[
				SNew(SBorder).BorderImage(&FStyleSet::Get().GlassDeep).Padding(FMargin(6.f))
				[
					SNew(SScrollBox)
					+ SScrollBox::Slot()[ StripBoxes[i].ToSharedRef() ]
				]
			]
		];
	}
	return Row;
}

TSharedRef<SWidget> SDfComputer::MakeStripCard(uint32 Id)
{
	FDfUiHost* H = Host;
	const dfl::Aircraft* A0 = FindAc(H, Id);
	if (!A0 || !H->Sim) { return SNullWidget::NullWidget; }
	const std::vector<dfl_ui::Action> Acts = dfl_ui::actions_for(H->Sim->airport(), H->GetDifficulty(), *A0);
	TSharedRef<SHorizontalBox> Buttons = SNew(SHorizontalBox);
	for (const dfl_ui::Action& Act : Acts)
	{
		const dfl_ui::Action Copy = Act;
		Buttons->AddSlot().AutoWidth().Padding(0, 0, 4, 2)
		[
			MakeButton(S(Act.label), ToBtn(Act.kind), [H, Copy]() { H->ExecuteAction(Copy); }, 11, nullptr, S(Act.tip))
		];
	}
	const bool bSel = Id == H->SelectedId;
	return MakeCard(
		SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().FillWidth(1.f).VAlign(VAlign_Center)
			[
				SNew(SButton).ButtonStyle(&FStyleSet::Get().Plain).ContentPadding(FMargin(2.f))
				.OnClicked_Lambda([H, Id]() { H->SelectAircraft(Id); return FReply::Handled(); })
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 8, 0)
					[
						MakeDynText([H, Id]() { const dfl::Aircraft* A = FindAc(H, Id); return A ? S(A->radio_callsign.empty() ? A->callsign : A->radio_callsign) : FString(); }, 13, []() { return TextCol(); }, true)
					]
					+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
					[
						MakeDynText([H, Id]() { const dfl::Aircraft* A = FindAc(H, Id); return A ? S(A->aircraft_type + "  " + dfl_ui::phase_name(A->phase)) : FString(); }, 10, []() { return TextDim(); })
					]
				]
			]
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
			[
				MakeChip([H, Id]() { const dfl::Aircraft* A = FindAc(H, Id); return A ? S(dfl_ui::status_of(*A).short_text) : FString(); },
					[H, Id]() { const dfl::Aircraft* A = FindAc(H, Id); return A ? SevColor(dfl_ui::status_of(*A).sev) : TextDim(); }, 10)
			]
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 3, 0, 3)
		[
			SNew(SBox)
			.Visibility(TAttribute<EVisibility>::CreateLambda([H, Id]() { const dfl::Aircraft* A = FindAc(H, Id); return (A && !dfl_ui::status_of(*A).long_text.empty()) ? EVisibility::Visible : EVisibility::Collapsed; }))
			[
				MakeDynText([H, Id]() { const dfl::Aircraft* A = FindAc(H, Id); return A ? S(dfl_ui::status_of(*A).long_text) : FString(); }, 10, []() { return TextDim(); }, false, true)
			]
		]
		+ SVerticalBox::Slot().AutoHeight()
		[
			Buttons
		],
		bSel, FMargin(8.f, 6.f));
}

// ------------------------------------------------------------------ ATIS tab
TSharedRef<SWidget> SDfComputer::BuildAtisTab()
{
	FDfUiHost* H = Host;
	TSharedRef<SHorizontalBox> Weather = SNew(SHorizontalBox);
	for (const dfl::WeatherType W : kWeathers)
	{
		Weather->AddSlot().AutoWidth().Padding(0, 0, 4, 0)
		[
			MakeToggleButton([W]() { return S(dfl_ui::weather_name(W)); }, [H, W]() { return H->Sim && H->Sim->weather() == W; },
				[H, W]()
				{
					if (H->Callbacks.OnWeatherChosen) { H->Callbacks.OnWeatherChosen(W); }
					else if (H->Sim) { H->Sim->set_weather(W); }
				}, 12)
		];
	}
	return MakeCard(
		SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()
		[
			MakeText(TEXT("WEATHER AND DAYLIGHT"), 12, Amber(), true)
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)
		[
			MakeDynText([H]()
			{
				if (!H->Sim) { return FString(); }
				return S(dfl_ui::atis_text(H->Sim->airport().icao, H->Sim->atis_letter_index(), H->Sim->weather(), H->Sim->wind_dir_deg(), H->Sim->wind_speed_kts(), H->Sim->altimeter_inhg()));
			}, 14, []() { return TextCol(); }, false, true)
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 14, 0, 0)
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 10, 0)[ MakeText(TEXT("Local hour"), 12, TextDim()) ]
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
			[
				SNew(SBox).WidthOverride(320.f)
				[
					SNew(SSlider)
					.Value_Lambda([H]() { return H->Sim ? std::min(H->Sim->clock_hours() / 24.f, 1.f) : 0.f; })
					.OnValueChanged_Lambda([H](float V)
					{
						const float Hours = std::min(V * 24.f, 23.9f);
						if (H->Callbacks.OnClockChosen) { H->Callbacks.OnClockChosen(Hours); }
						else if (H->Sim) { H->Sim->set_clock_hours(Hours); }
					})
				]
			]
			+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(10, 0, 0, 0)
			[
				MakeDynText([H]() { return H->Sim ? S(dfl_ui::time_str(H->Sim->clock_hours())) : FString(); }, 14, []() { return Cyan(); }, true)
			]
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 14, 0, 0)
		[
			Weather
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 14, 0, 0)
		[
			MakeText(TEXT("Debug controls: these change the live simulation immediately."), 10, TextMute())
		],
		false, FMargin(14.f));
}

// ------------------------------------------------------------------ log tab
TSharedRef<SWidget> SDfComputer::BuildLogTab()
{
	FDfUiHost* H = Host;
	LogScroll = SNew(SScrollBox);
	LogScroll->AddSlot()[ LogBox.ToSharedRef() ];
	return SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 6)
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
			[
				MakeChip([H]() { return H->Sim ? S(dfl_ui::clock_reputation_chip(H->Sim->profile().reputation)) : FString(); },
					[H]() { const int32 C = H->Sim ? dfl_ui::reputation_class(H->Sim->profile().reputation) : 2; return C == 2 ? Green() : (C == 1 ? Amber() : Red()); }, 11)
			]
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
			[
				MakeChip([H]() { return H->Sim ? FString::Printf(TEXT("INSTRUCTIONS %d"), H->Sim->stats().clearances) : FString(); }, []() { return Cyan(); }, 11)
			]
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
			[
				MakeChip([H]() { return H->Sim ? FString::Printf(TEXT("GO-AROUNDS %d"), H->Sim->stats().go_arounds) : FString(); }, []() { return Amber(); }, 11)
			]
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
			[
				MakeChip([H]() { return H->Sim ? FString::Printf(TEXT("INCIDENTS %d"), H->Sim->stats().incidents) : FString(); }, []() { return Red(); }, 11)
			]
			+ SHorizontalBox::Slot().AutoWidth()
			[
				MakeChip([H]() { return H->Sim ? FString::Printf(TEXT("PAX DELAY %.0f min"), H->Sim->stats().delays_s / 60.f) : FString(); }, []() { return TextDim(); }, 11)
			]
		]
		+ SVerticalBox::Slot().FillHeight(1.f)
		[
			SNew(SBorder).BorderImage(&FStyleSet::Get().GlassDeep).Padding(FMargin(8.f))
			[
				LogScroll.ToSharedRef()
			]
		];
}

TSharedRef<SWidget> SDfComputer::BuildCaptionsTab()
{
	CaptionScroll = SNew(SScrollBox);
	CaptionScroll->AddSlot()[ CaptionHistoryBox.ToSharedRef() ];
	return SNew(SBorder).BorderImage(&FStyleSet::Get().GlassDeep).Padding(FMargin(8.f))
		[
			CaptionScroll.ToSharedRef()
		];
}

// ------------------------------------------------------------------ save tab
TSharedRef<SWidget> SDfComputer::BuildSaveTab()
{
	FDfUiHost* H = Host;
	SaveBox = SNew(SMultiLineEditableTextBox)
		.HintText(FText::FromString(TEXT("DFL1: save code - paste here to import")))
		.AutoWrapText(true);
	auto SetStatus = [this](const FString& Msg, bool bOk) { SaveStatus = Msg; bSaveStatusOk = bOk; };
	return MakeCard(
		SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight()
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
			[
				MakeButton(TEXT("Save to disk"), EBtn::Go, [H, SetStatus]()
				{
					if (H->Callbacks.OnSaveToDisk) { const FString M = H->Callbacks.OnSaveToDisk(); SetStatus(M.IsEmpty() ? FString(TEXT("Saved.")) : M, true); }
					else { SetStatus(TEXT("Saving is not wired up in this build."), false); }
				}, 12)
			]
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
			[
				MakeButton(TEXT("Load local save"), EBtn::Info, [H, SetStatus]()
				{
					if (!H->Callbacks.OnResumeLocalSave) { SetStatus(TEXT("Loading is not wired up in this build."), false); return; }
					const FString Err = H->Callbacks.OnResumeLocalSave();
					SetStatus(Err.IsEmpty() ? FString(TEXT("Loaded.")) : Err, Err.IsEmpty());
				}, 12)
			]
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
			[
				MakeButton(TEXT("Generate DFL1 code"), EBtn::Ghost, [this, H, SetStatus]()
				{
					if (!H->Callbacks.OnExportSaveCode) { SetStatus(TEXT("Save codes are not wired up in this build."), false); return; }
					const FString Code = H->Callbacks.OnExportSaveCode();
					SaveBox->SetText(FText::FromString(Code));
					FPlatformApplicationMisc::ClipboardCopy(*Code);
					SetStatus(TEXT("Code generated and copied to the clipboard."), true);
				}, 12)
			]
			+ SHorizontalBox::Slot().AutoWidth()
			[
				MakeButton(TEXT("Import code"), EBtn::Primary, [this, H, SetStatus]()
				{
					const FString Code = SaveBox->GetText().ToString();
					if (!dfl_ui::looks_like_save_code(Std(Code))) { SetStatus(TEXT("That does not look like a DFL1: save code."), false); return; }
					if (!H->Callbacks.OnImportSaveCode) { SetStatus(TEXT("Import is not wired up in this build."), false); return; }
					const FString Err = H->Callbacks.OnImportSaveCode(Code);
					SetStatus(Err.IsEmpty() ? FString(TEXT("Imported.")) : Err, Err.IsEmpty());
				}, 12)
			]
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 10, 0, 0)
		[
			SNew(SBox).HeightOverride(150.f)
			[
				SaveBox.ToSharedRef()
			]
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)
		[
			MakeDynText([this]() { return SaveStatus; }, 12, [this]() { return bSaveStatusOk ? Green() : Red(); }, true, true)
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)
		[
			MakeText(TEXT("The difficulty setting and UI scale are stored separately in settings."), 10, TextMute())
		],
		false, FMargin(14.f));
}

// ------------------------------------------------------------------ refresh
void SDfComputer::UpdateRouteText()
{
	RouteReadout.Reset(); RouteWarning.Reset();
	if (!Host || !Host->Sim || !Host->Route.active) { return; }
	const dfl_ui::RouteDraft& R = Host->Route;
	const dfl_ui::SimTaxiGraph G(*Host->Sim);
	const dfl::AirportDef& Ap = Host->Sim->airport();
	const dfl::Aircraft* A = Host->Sim->find(R.ac_id);
	std::string Suffix;
	bool bAtDest = false;
	if (A && !R.nodes.empty())
	{
		if (A->phase == dfl::FlightPhase::TaxiToGate && !A->assigned_gate_id.empty())
		{
			bAtDest = R.nodes.back() == A->assigned_gate_id;
			if (bAtDest) { Suffix = ", to gate " + A->assigned_gate_id; }
		}
		else
		{
			for (const dfl::TaxiNodeDef& N : Ap.taxi_nodes)
			{
				if (N.id == R.nodes.back()) { bAtDest = N.kind == dfl::TaxiNodeKind::RunwayEnd || N.kind == dfl::TaxiNodeKind::HoldShort; break; }
			}
		}
	}
	RouteReadout = S(dfl_ui::route_readout(G, R.nodes, R.hold_short, dfl_ui::runway_labels_of(Ap), "", Suffix));
	if (R.nodes.size() >= 2)
	{
		const std::string Bad = Host->Sim->validate_route(R.nodes);
		if (!Bad.empty()) { RouteWarning = S(Bad); }
		else if (!bAtDest) { RouteWarning = TEXT("The aircraft will stop at the end of this route and request further taxi instructions."); }
		else { RouteWarning = FString::Printf(TEXT("Route length %.0f m"), dfl_ui::route_length_m(G, R.nodes)); }
	}
}

void SDfComputer::Refresh()
{
	if (!Host) { return; }
	if (Host->Route.active) { UpdateRouteText(); }
	if (Host->FocusedSignature != SideSignature) { SideSignature = Host->FocusedSignature; RebuildSideActions(); }
	if (Host->Tab == EDfComputerTab::Strips && Host->Sim)
	{
		FString Sig;
		const std::vector<dfl::Aircraft>& Ac = Host->Sim->aircraft();
		for (int32 L = 0; L < 3; ++L)
		{
			Sig += TEXT("#");
			for (const uint32 Id : dfl_ui::lane_ids(Ac, (dfl_ui::Lane)L))
			{
				const dfl::Aircraft* A = Host->Sim->find(Id);
				if (!A) { continue; }
				const dfl_ui::Status St = dfl_ui::status_of(*A);
				Sig += FString::Printf(TEXT("%u:%d:%d%d|"), Id, (int32)A->phase, (int32)St.sev, Id == Host->SelectedId ? 1 : 0);
				for (const dfl_ui::Action& Act : dfl_ui::actions_for(Host->Sim->airport(), Host->GetDifficulty(), *A)) { Sig += S(Act.label) + TEXT(";"); }
				if (A->hold_msg.empty() == false) { Sig += TEXT("h"); }
			}
		}
		if (Sig != StripSignature) { StripSignature = Sig; RebuildStrips(); }
	}
	if (Host->Tab == EDfComputerTab::Log && Host->Sim && Host->Sim->log().size() != LogCount) { RebuildLog(); }
	if (Host->Tab == EDfComputerTab::Captions && Host->Captions.version() != CaptionVersion) { RebuildCaptionHistory(); }
}

void SDfComputer::RebuildSideActions()
{
	SideActions->ClearChildren();
	FDfUiHost* H = Host;
	for (const dfl_ui::Action& A0 : H->FocusedActions)
	{
		const dfl_ui::Action A = A0;
		SideActions->AddSlot().AutoHeight().Padding(0, 0, 0, 4)
		[
			MakeButton(S(A.label), ToBtn(A.kind), [H, A]() { H->ExecuteAction(A); }, 12, nullptr, S(A.tip))
		];
	}
}

void SDfComputer::RebuildStrips()
{
	for (int32 L = 0; L < 3; ++L)
	{
		StripBoxes[L]->ClearChildren();
		for (const uint32 Id : dfl_ui::lane_ids(Host->Sim->aircraft(), (dfl_ui::Lane)L))
		{
			StripBoxes[L]->AddSlot().AutoHeight().Padding(0, 3)[ MakeStripCard(Id) ];
		}
	}
}

void SDfComputer::RebuildLog()
{
	const std::vector<dfl::LogEntry>& Log = Host->Sim->log();
	LogCount = Log.size();
	LogBox->ClearChildren();
	const size_t Start = Log.size() > 250 ? Log.size() - 250 : 0;
	for (size_t i = Start; i < Log.size(); ++i)
	{
		const dfl::LogEntry& E = Log[i];
		const FLinearColor Col = LogColor(E.kind);
		LogBox->AddSlot().AutoHeight().Padding(0, 1)
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 10, 0)[ SNew(SBox).WidthOverride(52.f)[ MakeText(S(E.clock), 11, TextMute()) ] ]
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 10, 0)[ SNew(SBox).WidthOverride(36.f)[ MakeText(LogTag(E.kind), 11, Col, true) ] ]
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 10, 0)[ SNew(SBox).WidthOverride(90.f)[ MakeText(S(E.callsign), 11, TextCol(), true) ] ]
			+ SHorizontalBox::Slot().FillWidth(1.f)[ MakeText(S(E.text), 11, TextDim(), false, true) ]
		];
	}
	LogScroll->ScrollToEnd();
}

void SDfComputer::RebuildCaptionHistory()
{
	CaptionVersion = Host->Captions.version();
	CaptionHistoryBox->ClearChildren();
	for (const dfl_ui::Caption& C : Host->Captions.history())
	{
		const bool bRadio = C.channel == dfl_ui::CaptionChannel::Radio;
		CaptionHistoryBox->AddSlot().AutoHeight().Padding(0, 1)
		[
			SNew(SHorizontalBox)
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 8, 0)[ SNew(SBox).WidthOverride(48.f)[ MakeText(S(C.clock), 11, TextMute()) ] ]
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 8, 0)[ SNew(SBox).WidthOverride(48.f)[ MakeText(bRadio ? TEXT("RADIO") : TEXT("LOCAL"), 10, bRadio ? Green() : Amber(), true) ] ]
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 8, 0)[ MakeText(C.badge.empty() ? FString() : TEXT("[") + S(C.badge) + TEXT("]"), 11, TextMute(), true) ]
			+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 8, 0)[ MakeText(S(C.speaker) + TEXT(":"), 11, Rgb8(150, 200, 255), true) ]
			+ SHorizontalBox::Slot().FillWidth(1.f)[ MakeText(S(C.text), 11, TextCol(), false, true) ]
		];
	}
	CaptionScroll->ScrollToEnd();
}
