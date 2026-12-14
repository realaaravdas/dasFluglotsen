#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "DfLookActor.generated.h"

class UDfLookComponent;

/** Place (or spawn) one of these per level: it owns a UDfLookComponent. See Look/README.md. */
UCLASS()
class DASFLUGLOTSEN_API ADfLookActor : public AActor
{
	GENERATED_BODY()
public:
	ADfLookActor();

	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UDfLookComponent> Look;
};
