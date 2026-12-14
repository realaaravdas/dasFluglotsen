// STARS-style radar scope: custom-painted airfield map with aircraft blips, data tags and the taxi route builder overlay.
// View/route state lives in FDfUiHost (plain logic in UI/Logic/UiRadar.h); this widget only paints and forwards the mouse.
#pragma once

#include "CoreMinimal.h"
#include "Widgets/SCompoundWidget.h"
#include "Widgets/DeclarativeSyntaxSupport.h"
#include "Dfl/sim_api.h"

class FDfUiHost;

class SDfRadarScope : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDfRadarScope) {}
		SLATE_ARGUMENT(FDfUiHost*, Host)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs);

	/** Called by the host when the airport changes: rebuilds the cached taxiway segments and label candidates. */
	void RebuildGeometry(const dfl::AirportDef& Airport);

	virtual int32 OnPaint(const FPaintArgs& Args, const FGeometry& AllottedGeometry, const FSlateRect& MyCullingRect,
		FSlateWindowElementList& OutDrawElements, int32 LayerId, const FWidgetStyle& InWidgetStyle, bool bParentEnabled) const override;
	virtual FReply OnMouseButtonDown(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual FReply OnMouseButtonUp(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual FReply OnMouseMove(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual FReply OnMouseWheel(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual FCursorReply OnCursorQuery(const FGeometry& MyGeometry, const FPointerEvent& CursorEvent) const override;

	// layer toggles (toolbar)
	bool bShowTaxiwayNames = true;
	bool bShowGates = true;
	bool bShowRings = true;

private:
	struct FSeg { dfl::Vec2 A, B; std::string Label; float Len = 0.f; };
	struct FLabelSpot { dfl::Vec2 P; FString Text; float Len = 0.f; };
	struct FNodeSpot { dfl::Vec2 P; FString Id; dfl::TaxiNodeKind Kind = dfl::TaxiNodeKind::Taxi; };

	FDfUiHost* Host = nullptr;
	FString GeometryIcao;
	std::vector<FSeg> Segments;
	std::vector<FLabelSpot> Labels;            // longest edges first, thinned
	std::vector<FNodeSpot> NodeSpots;          // gates, stands, hold-short points, de-ice pads
	mutable TArray<FVector2f> Scratch;         // reused line point buffer (no per-frame allocation)

	bool bPressed = false;
	bool bDragged = false;
	FVector2f DownPos = FVector2f::ZeroVector;
	FVector2f LastPos = FVector2f::ZeroVector;
	FString HoverNode;
	bool bHoverInside = false;

	void ApplyFocusRequest(const FVector2f& Size) const;
	void HandleClick(const FVector2f& Local);
};
