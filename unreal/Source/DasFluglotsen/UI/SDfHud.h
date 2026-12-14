// In-game heads-up display: status strip, waiting-on-you panel, captions bar (RADIO/LOCAL), clearance prompt bar with
// [1]/[2] hotkeys, crosshair, interaction prompt, toast, emergency banner (F-UI-02).
#pragma once

#include "CoreMinimal.h"
#include "Widgets/SCompoundWidget.h"
#include "Widgets/DeclarativeSyntaxSupport.h"
#include "Widgets/SBoxPanel.h"
#include "Brushes/SlateRoundedBoxBrush.h"

class FDfUiHost;

class SDfHud : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDfHud) {}
		SLATE_ARGUMENT(FDfUiHost*, Host)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs);
	/** Called once per frame by the host; rebuilds the list widgets only when their data changed. */
	void Refresh();

private:
	FDfUiHost* Host = nullptr;
	TSharedPtr<SVerticalBox> WaitingBox;
	TSharedPtr<SVerticalBox> CaptionsBox;
	TSharedPtr<SHorizontalBox> ActionsBox;
	TSharedPtr<SHorizontalBox> PromptBox;
	FSlateRoundedBoxBrush CrosshairBrush{ FLinearColor(0.f, 0.f, 0.f, 0.f), 5.f, FLinearColor(1.f, 1.f, 1.f, 0.82f), 1.2f };

	FString WaitingSignature;
	FString ClearanceSignature;
	FString PromptSignature;
	unsigned CaptionVersion = ~0u;

	void RebuildWaiting();
	void RebuildCaptions();
	void RebuildClearance();
	void RebuildPrompt();
	bool CaptionsVisible() const;
};
