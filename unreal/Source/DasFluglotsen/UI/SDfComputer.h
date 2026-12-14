// The ATC computer window (F-UI-03/04): tabs Radar (STARS scope + toolbar + taxi route builder), Flight Strips,
// ATIS, ATC Log, Captions, Save. Visibility is toggled by FDfUiHost.
#pragma once

#include "CoreMinimal.h"
#include "Widgets/SCompoundWidget.h"
#include "Widgets/DeclarativeSyntaxSupport.h"
#include "Widgets/SBoxPanel.h"
#include "Dfl/sim_api.h"
#include "UI/SDfRadarScope.h"
#include "Widgets/Layout/SScrollBox.h"
#include "Widgets/Input/SMultiLineEditableTextBox.h"

class FDfUiHost;

class SDfComputer : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDfComputer) {}
		SLATE_ARGUMENT(FDfUiHost*, Host)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs);
	/** ~10 Hz from the host: rebuilds list widgets whose data changed, refreshes route readout text. */
	void Refresh();
	void RebuildRadarGeometry(const dfl::AirportDef& Airport);

private:
	FDfUiHost* Host = nullptr;
	TSharedPtr<SDfRadarScope> Radar;
	TSharedPtr<SVerticalBox> SideActions;
	TSharedPtr<SVerticalBox> StripBoxes[3];
	TSharedPtr<SVerticalBox> LogBox;
	TSharedPtr<SScrollBox> LogScroll;
	TSharedPtr<SVerticalBox> CaptionHistoryBox;
	TSharedPtr<SScrollBox> CaptionScroll;
	TSharedPtr<SMultiLineEditableTextBox> SaveBox;

	FString SideSignature, StripSignature;
	size_t LogCount = ~(size_t)0;
	unsigned CaptionVersion = ~0u;
	FString RouteReadout, RouteWarning;
	FString SaveStatus;
	bool bSaveStatusOk = true;

	TSharedRef<SWidget> BuildRadarTab();
	TSharedRef<SWidget> BuildStripsTab();
	TSharedRef<SWidget> BuildAtisTab();
	TSharedRef<SWidget> BuildLogTab();
	TSharedRef<SWidget> BuildCaptionsTab();
	TSharedRef<SWidget> BuildSaveTab();
	TSharedRef<SWidget> BuildRoutePanel();
	TSharedRef<SWidget> MakeStripCard(uint32 AircraftId);

	void RebuildSideActions();
	void RebuildStrips();
	void RebuildLog();
	void RebuildCaptionHistory();
	void UpdateRouteText();
};
