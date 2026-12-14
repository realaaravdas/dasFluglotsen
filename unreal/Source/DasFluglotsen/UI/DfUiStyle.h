// Slate style helpers for the Das Fluglotsen UI: palette (src/desktop_ui/theme.rs), brushes, button styles and small
// widget factories. Everything that touches Slate construction lives here so API fixes are made in one place.
#pragma once

#include "CoreMinimal.h"
#include "Styling/SlateTypes.h"
#include "Styling/SlateBrush.h"
#include "Brushes/SlateColorBrush.h"
#include "Brushes/SlateRoundedBoxBrush.h"
#include "Fonts/SlateFontInfo.h"
#include "Widgets/SWidget.h"
#include "Widgets/Text/STextBlock.h"
#include "Dfl/types.h"
#include "UI/Logic/UiOps.h"

#include <string>

namespace DfUi
{
	// ---- strings
	inline FString S(const std::string& In) { return FString(UTF8_TO_TCHAR(In.c_str())); }
	inline std::string Std(const FString& In) { return std::string(TCHAR_TO_UTF8(*In)); }

	// ---- palette (theme.rs). Colours are authored as sRGB 0..255 and converted for Slate.
	FLinearColor Rgb8(int R, int G, int B, int A = 255);
	FLinearColor FromRgb(const dfl::Rgb& C, float A = 1.f);
	FLinearColor WithAlpha(const FLinearColor& C, float A);
	const FLinearColor& Amber();
	const FLinearColor& AmberSoft();
	const FLinearColor& Cyan();
	const FLinearColor& Green();
	const FLinearColor& Red();
	const FLinearColor& Purple();
	const FLinearColor& TextCol();
	const FLinearColor& TextDim();
	const FLinearColor& TextMute();
	const FLinearColor& Ink();
	FLinearColor SevColor(dfl_ui::Sev S);

	enum class EBtn : uint8 { Primary, Go, Danger, Info, Ghost };
	EBtn ToBtn(dfl_ui::BtnKind K);
	FLinearColor BtnColor(EBtn K);

	/** Brushes and button styles, built once on first use (after Slate is initialised). */
	struct FStyleSet
	{
		FSlateRoundedBoxBrush Glass;        // main panels
		FSlateRoundedBoxBrush GlassDeep;    // inset panels / radar frame
		FSlateRoundedBoxBrush Card;         // strips, rows
		FSlateRoundedBoxBrush CardSel;      // selected row
		FSlateRoundedBoxBrush Chip;
		FSlateRoundedBoxBrush Solid;        // opaque white rounded rect: tint with BorderBackgroundColor
		FSlateRoundedBoxBrush Dim;          // full-screen dimmer
		FSlateColorBrush Flat;              // plain colour rect (tint with BorderBackgroundColor)
		FButtonStyle Buttons[5];            // indexed by EBtn
		FButtonStyle Plain;                 // transparent button used for list rows
		FButtonStyle Tab;
		static const FStyleSet& Get();
	private:
		FStyleSet();
	};

	FSlateFontInfo Font(int32 Size, bool bBold = false);

	TSharedRef<SWidget> MakeText(const FString& Text, int32 Size = 12, const FLinearColor& Color = FLinearColor::White, bool bBold = false, bool bWrap = false);
	/** Text that is re-evaluated every frame. */
	TSharedRef<STextBlock> MakeDynText(TFunction<FString()> Get, int32 Size = 12, TFunction<FLinearColor()> GetColor = nullptr, bool bBold = false, bool bWrap = false);
	TSharedRef<SWidget> MakeButton(const FString& Label, EBtn Kind, TFunction<void()> OnClick, int32 FontSize = 12,
		TFunction<bool()> Enabled = nullptr, const FString& Tip = FString());
	/** Button whose label is evaluated each frame; `Active` highlights it (tabs, toggles, chips). */
	TSharedRef<SWidget> MakeToggleButton(TFunction<FString()> Label, TFunction<bool()> Active, TFunction<void()> OnClick, int32 FontSize = 12);
	TSharedRef<SWidget> MakePanel(TSharedRef<SWidget> Content, const FMargin& Pad = FMargin(12.f), bool bDeep = false);
	TSharedRef<SWidget> MakeCard(TSharedRef<SWidget> Content, bool bSelected = false, const FMargin& Pad = FMargin(8.f));
	/** Small rounded label ("chip"). */
	TSharedRef<SWidget> MakeChip(TFunction<FString()> Get, TFunction<FLinearColor()> GetColor, int32 Size = 11);
	TSharedRef<SWidget> MakeChipStatic(const FString& Text, const FLinearColor& Color, int32 Size = 11);
	TSharedRef<SWidget> MakeKeycap(const FString& Key);
}
