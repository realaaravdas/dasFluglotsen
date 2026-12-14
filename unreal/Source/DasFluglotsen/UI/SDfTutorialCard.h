// Tutorial coach card (F-UI-06). Two instances exist: one floating top-centre, one docked right while the computer is open.
#pragma once

#include "CoreMinimal.h"
#include "Widgets/SCompoundWidget.h"
#include "Widgets/DeclarativeSyntaxSupport.h"

class FDfUiHost;

class SDfTutorialCard : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SDfTutorialCard) {}
		SLATE_ARGUMENT(FDfUiHost*, Host)
		SLATE_ARGUMENT(bool, bDocked)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs);
};
