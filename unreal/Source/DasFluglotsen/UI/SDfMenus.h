// Main menu (Story / Free Shift / Tutorial / Load; F-UI-01) and pause menu with settings (F-UI-05).
#pragma once

#include "CoreMinimal.h"
#include "Widgets/SCompoundWidget.h"
#include "Widgets/DeclarativeSyntaxSupport.h"
#include "Widgets/SBoxPanel.h"
#include "Dfl/sim_api.h"
#include "Widgets/Input/SMultiLineEditableTextBox.h"

class FDfUiHost;

/** Shared difficulty slider + tier name + plain-language summary (theme.rs::difficulty_panel). */
TSharedRef<SWidget> MakeDifficultyPanel(FDfUiHost* Host, bool bShowDetails);

class SDfMainMenu : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDfMainMenu) {}
		SLATE_ARGUMENT(FDfUiHost*, Host)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs);
	/** Called when the airport index changes (rebuilds the airport list). */
	void RebuildAirportList();

private:
	enum class ETab : uint8 { Story, FreeShift, Tutorial, Load };
	FDfUiHost* Host = nullptr;
	ETab Tab = ETab::Story;
	int32 RegionFilter = -1;
	FString SelectedIcao = TEXT("KSFO");
	float Hour = 17.25f;
	dfl::WeatherType Weather = dfl::WeatherType::Clear;
	FString LoadStatus;
	bool bLoadOk = true;
	TSharedPtr<SVerticalBox> AirportList;
	TSharedPtr<SMultiLineEditableTextBox> ImportBox;

	TSharedRef<SWidget> MakeItem(const FString& Title, const FString& Sub, ETab T);
	TSharedRef<SWidget> BuildStoryTab();
	TSharedRef<SWidget> BuildFreeShiftTab();
	TSharedRef<SWidget> BuildTutorialTab();
	TSharedRef<SWidget> BuildLoadTab();
	const dfl::AirportSummary* FindSelected() const;
	void StartFreeShift();
};

class SDfPauseMenu : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDfPauseMenu) {}
		SLATE_ARGUMENT(FDfUiHost*, Host)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs);

private:
	FDfUiHost* Host = nullptr;
	FString Status;
};
