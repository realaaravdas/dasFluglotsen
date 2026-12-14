#include "UI/SDfHud.h"

#include "UI/DfUiHost.h"
#include "UI/DfUiStyle.h"

#include "Widgets/Input/SButton.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

using namespace DfUi;

void SDfHud::Construct(const FArguments& InArgs)
{
	Host = InArgs._Host;
	SetVisibility(EVisibility::SelfHitTestInvisible);
	FDfUiHost* H = Host;

	// ---- top status strip ------------------------------------------------------------------
	TSharedRef<SWidget> Strip = MakePanel(
		SNew(SHorizontalBox)
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 10, 0)
		[
			MakeText(TEXT("DAS FLUGLOTSEN"), 13, Amber(), true)
		]
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 10, 0)
		[
			MakeChip([H]() { return H->Sim ? S(H->Sim->airport().icao) : FString(TEXT("----")); }, []() { return TextCol(); })
		]
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 10, 0)
		[
			MakeButton(TEXT("ATC Computer [Tab]"), EBtn::Ghost, [H]() { H->ToggleComputer(); }, 11)
		]
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 10, 0)
		[
			MakeButton(TEXT("Menu [Esc]"), EBtn::Ghost, [H]() { H->SetPaused(true); }, 11)
		]
		+ SHorizontalBox::Slot().FillWidth(1.f).VAlign(VAlign_Center)
		[
			MakeDynText([H]() { return H->StoryLine; }, 11, []() { return TextDim(); })
		]
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(6, 0)
		[
			MakeDynText([H]() { return H->FpsValue > 0.f ? FString::Printf(TEXT("%.0f FPS"), H->FpsValue) : FString(); }, 10, []() { return TextMute(); })
		]
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(6, 0)
		[
			MakeChip([H]() { return S(dfl_ui::difficulty_name(H->Settings.Difficulty)); },
				[H]() { return FromRgb(dfl_ui::tier_color(H->Settings.Difficulty)); })
		]
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(6, 0)
		[
			MakeDynText([H]() { return H->Sim ? S(dfl_ui::time_str(H->Sim->clock_hours())) : FString(TEXT("--:--")); }, 16, []() { return TextCol(); }, true)
		]
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(6, 0)
		[
			MakeDynText([H]()
			{
				if (!H->Sim) { return FString(); }
				return FString::Printf(TEXT("ATIS %s  %.2f inHg"), *S(dfl_ui::atis_letter(H->Sim->atis_letter_index())), H->Sim->altimeter_inhg());
			}, 12, []() { return Cyan(); })
		]
		+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(6, 0)
		[
			MakeDynText([H]()
			{
				if (!H->Sim) { return FString(); }
				return S(std::string(dfl_ui::weather_name(H->Sim->weather())) + "  " + dfl_ui::wind_str(H->Sim->wind_dir_deg(), H->Sim->wind_speed_kts()));
			}, 12, []() { return TextCol(); })
		]
		, FMargin(12.f, 6.f));

	// ---- left column: status card + waiting-on-you ----------------------------------------------
	WaitingBox = SNew(SVerticalBox);
	TSharedRef<SWidget> LeftColumn =
		SNew(SBox).WidthOverride(310.f)
		[
			SNew(SVerticalBox)
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 8)
			[
				MakePanel(
					SNew(SVerticalBox)
					+ SVerticalBox::Slot().AutoHeight()
					[
						MakeDynText([H]() { return H->Sim ? S(H->Sim->airport().city + " - " + H->Sim->airport().name) : FString(); }, 12, []() { return TextCol(); }, true)
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 0)
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
						[
							MakeChip([H]() { return H->Sim ? S(dfl_ui::clock_reputation_chip(H->Sim->profile().reputation)) : FString(); },
								[H]()
								{
									const int32 Cls = H->Sim ? dfl_ui::reputation_class(H->Sim->profile().reputation) : 2;
									return Cls == 2 ? Green() : (Cls == 1 ? Amber() : Red());
								})
						]
						+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
						[
							MakeChip([H]() { return H->Sim ? FString::Printf(TEXT("XP %.0f"), H->Sim->profile().xp) : FString(); }, []() { return Cyan(); })
						]
						+ SHorizontalBox::Slot().AutoWidth()
						[
							MakeChip([H]() { return H->Sim ? FString::Printf(TEXT("$%.0f"), H->Sim->profile().budget) : FString(); }, []() { return Green(); })
						]
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 0)
					[
						MakeDynText([H]()
						{
							if (!H->Sim) { return FString(); }
							const dfl::ShiftStats& St = H->Sim->stats();
							return FString::Printf(TEXT("Movements %d   Instructions %d   Go-arounds %d   Incidents %d"), St.movements, St.clearances, St.go_arounds, St.incidents);
						}, 10, []() { return TextDim(); }, false, true)
					],
					FMargin(10.f, 8.f))
			]
			+ SVerticalBox::Slot().AutoHeight()
			[
				SNew(SBox)
				.Visibility(TAttribute<EVisibility>::CreateLambda([this]() { return WaitingSignature.IsEmpty() ? EVisibility::Collapsed : EVisibility::SelfHitTestInvisible; }))
				[
					MakePanel(
						SNew(SVerticalBox)
						+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 4)
						[
							MakeDynText([]() { return FString(TEXT("WAITING ON YOU")); }, 11, [this]()
							{
								// red > 120 s, amber > 45 s, else cyan (urgency is encoded in the first character of the signature)
								const TCHAR C = WaitingSignature.Len() > 0 ? WaitingSignature[0] : TEXT('0');
								return C == TEXT('2') ? Red() : (C == TEXT('1') ? Amber() : Cyan());
							}, true)
						]
						+ SVerticalBox::Slot().AutoHeight()
						[
							WaitingBox.ToSharedRef()
						]
						+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 0)
						[
							MakeText(TEXT("Open the ATC computer [Tab] to answer"), 10, TextMute())
						],
						FMargin(10.f, 8.f))
				]
			]
		];

	// ---- bottom: captions + clearance bar -------------------------------------------------------
	CaptionsBox = SNew(SVerticalBox);
	ActionsBox = SNew(SHorizontalBox);
	TSharedRef<SWidget> Bottom =
		SNew(SBox).MinDesiredWidth(560.f).MaxDesiredWidth(900.f)
		[
			SNew(SVerticalBox)
			+ SVerticalBox::Slot().AutoHeight().Padding(0, 0, 0, 8)
			[
				SNew(SBox)
				.Visibility(TAttribute<EVisibility>::CreateLambda([this]() { return CaptionsVisible() ? EVisibility::SelfHitTestInvisible : EVisibility::Collapsed; }))
				[
					CaptionsBox.ToSharedRef()
				]
			]
			+ SVerticalBox::Slot().AutoHeight()
			[
				SNew(SBox)
				.Visibility(TAttribute<EVisibility>::CreateLambda([H]() { return (H->Sim && !H->bComputerOpen && !H->bPaused) ? EVisibility::SelfHitTestInvisible : EVisibility::Collapsed; }))
				[
					MakePanel(
						SNew(SVerticalBox)
						+ SVerticalBox::Slot().AutoHeight()
						[
							SNew(SHorizontalBox)
							+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 8, 0)
							[
								MakeDynText([H]()
								{
									const dfl::Aircraft* A = H->Sim ? H->Sim->find(H->SelectedId) : nullptr;
									if (!A) { return FString(TEXT("No aircraft selected  ( , / . cycle )")); }
									return S(A->radio_callsign.empty() ? A->callsign : A->radio_callsign);
								}, 15, []() { return TextCol(); }, true)
							]
							+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 8, 0)
							[
								MakeChip([H]()
								{
									const dfl::Aircraft* A = H->Sim ? H->Sim->find(H->SelectedId) : nullptr;
									return A ? S(A->aircraft_type) : FString();
								}, []() { return TextDim(); })
							]
							+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 8, 0)
							[
								MakeChip([H]()
								{
									const dfl::Aircraft* A = H->Sim ? H->Sim->find(H->SelectedId) : nullptr;
									return A ? S(dfl_ui::phase_name(A->phase)) : FString();
								}, [H]()
								{
									const dfl::Aircraft* A = H->Sim ? H->Sim->find(H->SelectedId) : nullptr;
									return (A && dfl_ui::is_airborne(A->phase)) ? Cyan() : Green();
								})
							]
							+ SHorizontalBox::Slot().FillWidth(1.f).VAlign(VAlign_Center)
							[
								MakeDynText([H]()
								{
									const dfl::Aircraft* A = H->Sim ? H->Sim->find(H->SelectedId) : nullptr;
									return A ? S(dfl_ui::clearance_data_line(H->Sim->airport(), *A)) : FString();
								}, 11, []() { return TextDim(); })
							]
						]
						+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 0)
						[
							ActionsBox.ToSharedRef()
						],
						FMargin(12.f, 8.f))
				]
			]
		];

	// ---- crosshair, prompt, toast, emergency banner ---------------------------------------------------
	PromptBox = SNew(SHorizontalBox);

	ChildSlot
	[
		SNew(SOverlay)
		+ SOverlay::Slot().HAlign(HAlign_Fill).VAlign(VAlign_Top).Padding(8, 8, 8, 0)
		[
			Strip
		]
		+ SOverlay::Slot().HAlign(HAlign_Left).VAlign(VAlign_Top).Padding(8, 64, 0, 0)
		[
			LeftColumn
		]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Top).Padding(0, 64, 0, 0)
		[
			SNew(SBox)
			.Visibility(TAttribute<EVisibility>::CreateLambda([H]() { return H->ToastState.ttl > 0.f ? EVisibility::SelfHitTestInvisible : EVisibility::Collapsed; }))
			[
				MakePanel(
					MakeDynText([H]() { return S(H->ToastState.text); }, 13, [H]() { return H->ToastState.ok ? Green() : Red(); }, true),
					FMargin(16.f, 8.f))
			]
		]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Top).Padding(0, 110, 0, 0)
		[
			SNew(SBox)
			.Visibility(TAttribute<EVisibility>::CreateLambda([H]() { return H->EmergencyBanner.IsEmpty() ? EVisibility::Collapsed : EVisibility::SelfHitTestInvisible; }))
			[
				SNew(SBorder)
				.BorderImage(&FStyleSet::Get().Solid)
				.BorderBackgroundColor(FSlateColor(WithAlpha(Red(), 0.75f)))
				.Padding(FMargin(16.f, 6.f))
				[
					MakeDynText([H]() { return FString(TEXT("EMERGENCY  ")) + H->EmergencyBanner; }, 13, []() { return FLinearColor::White; }, true)
				]
			]
		]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Center)
		[
			SNew(SBox).WidthOverride(11.f).HeightOverride(11.f)
			.Visibility(TAttribute<EVisibility>::CreateLambda([H]()
			{
				return (H->Sim && !H->bPlayerAway && !H->WantsMouseCursor()) ? EVisibility::HitTestInvisible : EVisibility::Collapsed;
			}))
			[
				SNew(SBorder).BorderImage(&CrosshairBrush)
			]
		]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Center).Padding(0, 100, 0, 0)
		[
			PromptBox.ToSharedRef()
		]
		+ SOverlay::Slot().HAlign(HAlign_Center).VAlign(VAlign_Bottom).Padding(0, 0, 0, 26)
		[
			Bottom
		]
	];
}

bool SDfHud::CaptionsVisible() const
{
	return Host && !Host->bComputerOpen && !Host->bPaused && !Host->Captions.active().empty();
}

void SDfHud::Refresh()
{
	if (!Host) { return; }
	// waiting list
	{
		FString Sig;
		if (Host->Sim)
		{
			const std::vector<dfl_ui::WaitingRow> Rows = dfl_ui::waiting_rows(Host->Sim->aircraft());
			if (!Rows.empty())
			{
				Sig = FString::Printf(TEXT("%d"), dfl_ui::waiting_urgency(Rows));
				for (const dfl_ui::WaitingRow& R : Rows) { Sig += FString::Printf(TEXT("|%u:%s"), R.id, *S(R.short_text)); }
			}
		}
		if (Sig != WaitingSignature) { WaitingSignature = Sig; RebuildWaiting(); }
	}
	if (Host->Captions.version() != CaptionVersion) { CaptionVersion = Host->Captions.version(); RebuildCaptions(); }
	if (Host->FocusedSignature != ClearanceSignature) { ClearanceSignature = Host->FocusedSignature; RebuildClearance(); }
	if (Host->InteractionPrompt != PromptSignature) { PromptSignature = Host->InteractionPrompt; RebuildPrompt(); }
}

void SDfHud::RebuildWaiting()
{
	WaitingBox->ClearChildren();
	if (!Host || !Host->Sim) { return; }
	FDfUiHost* H = Host;
	const std::vector<dfl_ui::WaitingRow> Rows = dfl_ui::waiting_rows(H->Sim->aircraft());
	for (const dfl_ui::WaitingRow& R : Rows)
	{
		const uint32 Id = R.id;
		const FLinearColor Col = R.emergency ? Red() : SevColor(R.sev);
		WaitingBox->AddSlot().AutoHeight().Padding(0, 1)
		[
			SNew(SButton)
			.ButtonStyle(&FStyleSet::Get().Plain)
			.ContentPadding(FMargin(4.f, 2.f))
			.OnClicked_Lambda([H, Id]() { H->SelectAircraft(Id); return FReply::Handled(); })
			[
				SNew(SHorizontalBox)
				+ SHorizontalBox::Slot().FillWidth(1.f)
				[
					MakeText(S(R.callsign), 12, TextCol(), true)
				]
				+ SHorizontalBox::Slot().AutoWidth().Padding(6, 0)
				[
					MakeText(S(R.short_text), 11, Col, true)
				]
				+ SHorizontalBox::Slot().AutoWidth()
				[
					MakeDynText([H, Id]()
					{
						const dfl::Aircraft* A = H->Sim ? H->Sim->find(Id) : nullptr;
						return A ? FString::Printf(TEXT("%ds"), (int32)A->wait_s) : FString();
					}, 11, []() { return TextDim(); })
				]
			]
		];
	}
}

void SDfHud::RebuildCaptions()
{
	CaptionsBox->ClearChildren();
	if (!Host) { return; }
	for (const dfl_ui::Caption& C : Host->Captions.active())
	{
		const bool bRadio = C.channel == dfl_ui::CaptionChannel::Radio;
		TSharedRef<SHorizontalBox> Row = SNew(SHorizontalBox);
		Row->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 8, 0)
		[
			MakeChipStatic(bRadio ? TEXT("RADIO") : TEXT("LOCAL"), bRadio ? Green() : Amber(), 10)
		];
		if (!C.badge.empty())
		{
			Row->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 8, 0)
			[
				MakeText(TEXT("[") + S(C.badge) + TEXT("]"), 11, TextMute(), true)
			];
		}
		Row->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 8, 0)
		[
			MakeText(S(C.speaker), 12, Rgb8(150, 200, 255), true)
		];
		Row->AddSlot().FillWidth(1.f).VAlign(VAlign_Center)
		[
			MakeText(S(C.text), 12, TextCol(), false, true)
		];
		CaptionsBox->AddSlot().AutoHeight().Padding(0, 2)
		[
			SNew(SBorder)
			.BorderImage(&FStyleSet::Get().Glass)
			.BorderBackgroundColor(FSlateColor(C.emergency ? FLinearColor(1.f, 0.35f, 0.3f, 1.f) : FLinearColor::White))
			.Padding(FMargin(10.f, 5.f))
			[
				Row
			]
		];
	}
}

void SDfHud::RebuildClearance()
{
	ActionsBox->ClearChildren();
	if (!Host) { return; }
	FDfUiHost* H = Host;
	for (size_t i = 0; i < H->FocusedActions.size(); ++i)
	{
		const dfl_ui::Action A = H->FocusedActions[i];
		FString Label = S(A.label);
		if (i < 2) { Label = FString::Printf(TEXT("[%d] "), (int32)i + 1) + Label; }
		ActionsBox->AddSlot().AutoWidth().Padding(0, 0, 6, 0)
		[
			MakeButton(Label, ToBtn(A.kind), [H, A]() { H->ExecuteAction(A); }, 12, nullptr, S(A.tip))
		];
	}
	ActionsBox->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(6, 0, 0, 0)
	[
		MakeText(TEXT("[ , ] [ . ] select aircraft"), 10, TextMute())
	];
}

void SDfHud::RebuildPrompt()
{
	PromptBox->ClearChildren();
	if (!Host) { return; }
	std::string Key, Text;
	if (dfl_ui::parse_prompt(Std(Host->InteractionPrompt), Key, Text))
	{
		PromptBox->AddSlot().AutoWidth().VAlign(VAlign_Center).Padding(0, 0, 8, 0)[ MakeKeycap(S(Key)) ];
		PromptBox->AddSlot().AutoWidth().VAlign(VAlign_Center)[ MakeText(S(Text), 14, TextCol(), true) ];
	}
	else if (!Host->InteractionPrompt.IsEmpty())
	{
		PromptBox->AddSlot().AutoWidth().VAlign(VAlign_Center)[ MakeText(Host->InteractionPrompt, 14, TextCol(), true) ];
	}
}
