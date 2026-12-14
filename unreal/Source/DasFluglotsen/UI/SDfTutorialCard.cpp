#include "UI/SDfTutorialCard.h"

#include "UI/DfUiHost.h"
#include "UI/DfUiStyle.h"

#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

using namespace DfUi;

void SDfTutorialCard::Construct(const FArguments& InArgs)
{
	FDfUiHost* H = InArgs._Host;
	const bool bDocked = InArgs._bDocked;

	auto Step = [H]() -> const dfl_ui::TutorialStep* { return H->TutorialState.current(); };

	ChildSlot
	[
		SNew(SBox)
		.Visibility(TAttribute<EVisibility>::CreateLambda([H, bDocked]()
		{
			const bool bShow = H->TutorialState.active() && H->Screen == EDfUiScreen::Playing && !H->bPaused && (H->bComputerOpen == bDocked);
			return bShow ? EVisibility::SelfHitTestInvisible : EVisibility::Collapsed;
		}))
		.WidthOverride(bDocked ? 360.f : 500.f)
		[
			SNew(SBorder).BorderImage(&FStyleSet::Get().Glass).Padding(FMargin(16.f))
			[
				SNew(SVerticalBox)
				+ SVerticalBox::Slot().AutoHeight()
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().FillWidth(1.f).VAlign(VAlign_Center)
					[
						MakeDynText([H]() { return FString::Printf(TEXT("TUTORIAL  %d/%d"), H->TutorialState.step + 1, dfl_ui::Tutorial::step_count()); }, 11, []() { return Amber(); }, true)
					]
					+ SHorizontalBox::Slot().AutoWidth()
					[
						MakeButton(TEXT("Skip tutorial"), EBtn::Ghost, [H]() { H->TutorialState.skip(); }, 11)
					]
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 6)
				[
					SNew(SBox).HeightOverride(3.f)
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().FillWidth(TAttribute<float>::CreateLambda([H]() { return FMath::Max(0.001f, (float)(H->TutorialState.step + 1) / (float)dfl_ui::Tutorial::step_count()); }))
						[
							SNew(SBorder).BorderImage(&FStyleSet::Get().Solid).BorderBackgroundColor(FSlateColor(Amber()))
						]
						+ SHorizontalBox::Slot().FillWidth(TAttribute<float>::CreateLambda([H]() { return FMath::Max(0.001f, 1.f - (float)(H->TutorialState.step + 1) / (float)dfl_ui::Tutorial::step_count()); }))
						[
							SNew(SBorder).BorderImage(&FStyleSet::Get().Solid).BorderBackgroundColor(FSlateColor(FLinearColor(1.f, 1.f, 1.f, 0.1f)))
						]
					]
				]
				+ SVerticalBox::Slot().AutoHeight()
				[
					MakeDynText([Step]() { const dfl_ui::TutorialStep* S2 = Step(); return S2 ? FString(UTF8_TO_TCHAR(S2->title)) : FString(); }, 18, []() { return FLinearColor::White; }, true, true)
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 4, 0, 0)
				[
					MakeDynText([Step]() { const dfl_ui::TutorialStep* S2 = Step(); return S2 ? FString(UTF8_TO_TCHAR(S2->body)) : FString(); }, 12, []() { return Rgb8(210, 218, 230); }, false, true)
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 6, 0, 0)
				[
					MakeDynText([Step]() { const dfl_ui::TutorialStep* S2 = Step(); return S2 ? FString(UTF8_TO_TCHAR(S2->hint)) : FString(); }, 11, []() { return Amber(); }, false, true)
				]
				+ SVerticalBox::Slot().AutoHeight().Padding(0, 8, 0, 0)
				[
					SNew(SHorizontalBox)
					+ SHorizontalBox::Slot().AutoWidth().Padding(0, 0, 6, 0)
					[
						SNew(SBox)
						.Visibility(TAttribute<EVisibility>::CreateLambda([H]() { return H->TutorialState.step > 0 ? EVisibility::Visible : EVisibility::Collapsed; }))
						[
							MakeButton(TEXT("Back"), EBtn::Ghost, [H]() { H->TutorialState.prev(); }, 12)
						]
					]
					+ SHorizontalBox::Slot().AutoWidth()
					[
						SNew(SBox)
						.Visibility(TAttribute<EVisibility>::CreateLambda([H]() { return H->TutorialState.waiting_for_computer(H->bComputerOpen) ? EVisibility::Collapsed : EVisibility::Visible; }))
						[
							MakeButton(TEXT("Next"), EBtn::Primary, [H]() { H->TutorialState.next(); }, 12)
						]
					]
					+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
					[
						SNew(SBox)
						.Visibility(TAttribute<EVisibility>::CreateLambda([H]() { return H->TutorialState.waiting_for_computer(H->bComputerOpen) ? EVisibility::Visible : EVisibility::Collapsed; }))
						[
							MakeText(TEXT("Waiting for you to open the computer..."), 11, TextDim())
						]
					]
				]
			]
		]
	];
}
