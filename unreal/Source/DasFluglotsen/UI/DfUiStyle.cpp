#include "UI/DfUiStyle.h"

#include "Styling/CoreStyle.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"

namespace DfUi
{
	FLinearColor Rgb8(int R, int G, int B, int A)
	{
		FLinearColor C = FLinearColor::FromSRGBColor(FColor((uint8)R, (uint8)G, (uint8)B, 255));
		C.A = (float)A / 255.f;
		return C;
	}
	FLinearColor FromRgb(const dfl::Rgb& C, float A)
	{
		return Rgb8((int)(C.r * 255.f + 0.5f), (int)(C.g * 255.f + 0.5f), (int)(C.b * 255.f + 0.5f), (int)(A * 255.f));
	}
	FLinearColor WithAlpha(const FLinearColor& C, float A) { return FLinearColor(C.R, C.G, C.B, A); }

#define DF_COLOR(Name, R, G, B) const FLinearColor& Name() { static const FLinearColor C = Rgb8(R, G, B); return C; }
	DF_COLOR(Amber, 255, 176, 32)
	DF_COLOR(AmberSoft, 255, 205, 110)
	DF_COLOR(Cyan, 86, 200, 250)
	DF_COLOR(Green, 74, 222, 128)
	DF_COLOR(Red, 250, 92, 84)
	DF_COLOR(Purple, 192, 150, 252)
	DF_COLOR(TextCol, 232, 237, 245)
	DF_COLOR(TextDim, 168, 178, 196)
	DF_COLOR(TextMute, 116, 126, 146)
	DF_COLOR(Ink, 14, 16, 22)
#undef DF_COLOR

	FLinearColor SevColor(dfl_ui::Sev S)
	{
		switch (S)
		{
		case dfl_ui::Sev::Ok: return Green();
		case dfl_ui::Sev::Info: return Cyan();
		case dfl_ui::Sev::Wait: return Amber();
		default: return Red();
		}
	}

	EBtn ToBtn(dfl_ui::BtnKind K)
	{
		switch (K)
		{
		case dfl_ui::BtnKind::Primary: return EBtn::Primary;
		case dfl_ui::BtnKind::Go: return EBtn::Go;
		case dfl_ui::BtnKind::Danger: return EBtn::Danger;
		case dfl_ui::BtnKind::Info: return EBtn::Info;
		default: return EBtn::Ghost;
		}
	}
	FLinearColor BtnColor(EBtn K)
	{
		switch (K)
		{
		case EBtn::Primary: return Amber();
		case EBtn::Go: return Green();
		case EBtn::Danger: return Red();
		case EBtn::Info: return Cyan();
		default: return TextCol();
		}
	}

	static FButtonStyle MakeButtonStyle(const FLinearColor& Accent)
	{
		const float Radius = 4.f;
		FButtonStyle S;
		S.SetNormal(FSlateRoundedBoxBrush(FLinearColor(Accent.R, Accent.G, Accent.B, 0.16f), Radius, FLinearColor(Accent.R, Accent.G, Accent.B, 0.65f), 1.f));
		S.SetHovered(FSlateRoundedBoxBrush(FLinearColor(Accent.R, Accent.G, Accent.B, 0.34f), Radius, Accent, 1.f));
		S.SetPressed(FSlateRoundedBoxBrush(FLinearColor(Accent.R, Accent.G, Accent.B, 0.60f), Radius, Accent, 1.f));
		S.SetDisabled(FSlateRoundedBoxBrush(FLinearColor(1.f, 1.f, 1.f, 0.04f), Radius, FLinearColor(1.f, 1.f, 1.f, 0.10f), 1.f));
		S.SetNormalPadding(FMargin(0.f));
		S.SetPressedPadding(FMargin(0.f, 1.f, 0.f, -1.f));
		return S;
	}

	FStyleSet::FStyleSet()
		: Glass(Rgb8(8, 12, 19, 226), 6.f, Rgb8(70, 74, 82, 120), 1.f)
		, GlassDeep(Rgb8(4, 7, 11, 240), 4.f, Rgb8(70, 74, 82, 90), 1.f)
		, Card(FLinearColor(1.f, 1.f, 1.f, 0.05f), 4.f, FLinearColor(1.f, 1.f, 1.f, 0.10f), 1.f)
		, CardSel(WithAlpha(Cyan(), 0.12f), 4.f, Cyan(), 1.5f)
		, Chip(FLinearColor(1.f, 1.f, 1.f, 0.08f), 8.f)
		, Solid(FLinearColor::White, 4.f)
		, Dim(FLinearColor(0.f, 0.f, 0.f, 0.55f), 0.f)
		, Flat(FLinearColor::White)
	{
		Buttons[(int)EBtn::Primary] = MakeButtonStyle(Amber());
		Buttons[(int)EBtn::Go] = MakeButtonStyle(Green());
		Buttons[(int)EBtn::Danger] = MakeButtonStyle(Red());
		Buttons[(int)EBtn::Info] = MakeButtonStyle(Cyan());
		Buttons[(int)EBtn::Ghost] = MakeButtonStyle(FLinearColor(0.75f, 0.8f, 0.9f, 1.f));

		const FSlateColorBrush Clear(FLinearColor(0.f, 0.f, 0.f, 0.f));
		const FSlateColorBrush Hover(FLinearColor(1.f, 1.f, 1.f, 0.07f));
		const FSlateColorBrush Press(FLinearColor(1.f, 1.f, 1.f, 0.14f));
		Plain.SetNormal(Clear).SetHovered(Hover).SetPressed(Press).SetDisabled(Clear);
		Plain.SetNormalPadding(FMargin(0.f)).SetPressedPadding(FMargin(0.f));

		Tab = MakeButtonStyle(FLinearColor(0.75f, 0.8f, 0.9f, 1.f));
	}

	const FStyleSet& FStyleSet::Get()
	{
		static const FStyleSet Instance;
		return Instance;
	}

	FSlateFontInfo Font(int32 Size, bool bBold)
	{
		return FCoreStyle::GetDefaultFontStyle(bBold ? "Bold" : "Regular", Size);
	}

	TSharedRef<SWidget> MakeText(const FString& Text, int32 Size, const FLinearColor& Color, bool bBold, bool bWrap)
	{
		return SNew(STextBlock)
			.Text(FText::FromString(Text))
			.Font(Font(Size, bBold))
			.ColorAndOpacity(FSlateColor(Color))
			.AutoWrapText(bWrap);
	}

	TSharedRef<STextBlock> MakeDynText(TFunction<FString()> Get, int32 Size, TFunction<FLinearColor()> GetColor, bool bBold, bool bWrap)
	{
		return SNew(STextBlock)
			.Text_Lambda([Get]() { return FText::FromString(Get()); })
			.Font(Font(Size, bBold))
			.ColorAndOpacity_Lambda([GetColor]() { return FSlateColor(GetColor ? GetColor() : FLinearColor::White); })
			.AutoWrapText(bWrap);
	}

	TSharedRef<SWidget> MakeButton(const FString& Label, EBtn Kind, TFunction<void()> OnClick, int32 FontSize, TFunction<bool()> Enabled, const FString& Tip)
	{
		const FLinearColor Col = BtnColor(Kind);
		return SNew(SButton)
			.ButtonStyle(&FStyleSet::Get().Buttons[(int)Kind])
			.ContentPadding(FMargin(10.f, 4.f))
			.IsEnabled(TAttribute<bool>::CreateLambda([Enabled]() { return Enabled ? Enabled() : true; }))
			.ToolTipText(FText::FromString(Tip))
			.OnClicked_Lambda([OnClick]()
			{
				if (OnClick) { OnClick(); }
				return FReply::Handled();
			})
			[
				SNew(STextBlock)
				.Text(FText::FromString(Label))
				.Font(Font(FontSize, true))
				.ColorAndOpacity(FSlateColor(Col))
				.Justification(ETextJustify::Center)
			];
	}

	TSharedRef<SWidget> MakeToggleButton(TFunction<FString()> Label, TFunction<bool()> Active, TFunction<void()> OnClick, int32 FontSize)
	{
		return SNew(SButton)
			.ButtonStyle(&FStyleSet::Get().Plain)
			.ContentPadding(FMargin(0.f))
			.OnClicked_Lambda([OnClick]()
			{
				if (OnClick) { OnClick(); }
				return FReply::Handled();
			})
			[
				SNew(SBorder)
				.BorderImage(&FStyleSet::Get().Solid)
				.BorderBackgroundColor_Lambda([Active]() { return FSlateColor(Active && Active() ? WithAlpha(Amber(), 0.32f) : FLinearColor(1.f, 1.f, 1.f, 0.06f)); })
				.Padding(FMargin(10.f, 4.f))
				[
					SNew(STextBlock)
					.Text_Lambda([Label]() { return FText::FromString(Label()); })
					.Font(Font(FontSize, true))
					.ColorAndOpacity_Lambda([Active]() { return FSlateColor(Active && Active() ? Amber() : TextDim()); })
				]
			];
	}

	TSharedRef<SWidget> MakePanel(TSharedRef<SWidget> Content, const FMargin& Pad, bool bDeep)
	{
		return SNew(SBorder)
			.BorderImage(bDeep ? &FStyleSet::Get().GlassDeep : &FStyleSet::Get().Glass)
			.Padding(Pad)
			[
				Content
			];
	}

	TSharedRef<SWidget> MakeCard(TSharedRef<SWidget> Content, bool bSelected, const FMargin& Pad)
	{
		return SNew(SBorder)
			.BorderImage(bSelected ? &FStyleSet::Get().CardSel : &FStyleSet::Get().Card)
			.Padding(Pad)
			[
				Content
			];
	}

	TSharedRef<SWidget> MakeChip(TFunction<FString()> Get, TFunction<FLinearColor()> GetColor, int32 Size)
	{
		return SNew(SBorder)
			.BorderImage(&FStyleSet::Get().Chip)
			.Padding(FMargin(7.f, 2.f))
			[
				MakeDynText(Get, Size, GetColor, true)
			];
	}

	TSharedRef<SWidget> MakeChipStatic(const FString& Text, const FLinearColor& Color, int32 Size)
	{
		return SNew(SBorder)
			.BorderImage(&FStyleSet::Get().Chip)
			.Padding(FMargin(7.f, 2.f))
			[
				MakeText(Text, Size, Color, true)
			];
	}

	TSharedRef<SWidget> MakeKeycap(const FString& Key)
	{
		return SNew(SBorder)
			.BorderImage(&FStyleSet::Get().Solid)
			.BorderBackgroundColor(Amber())
			.Padding(FMargin(7.f, 2.f))
			[
				MakeText(Key, 12, Ink(), true)
			];
	}
}
