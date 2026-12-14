#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "DfGameMode.generated.h"

class ADfAirportActor;

/**
 * Default game mode. Builds the airport and sky at start so any empty level becomes a playable slice.
 *
 * Options (console / launch URL):   ?airport=KSFO   ?hour=10
 * In the editor you can also set them in World Settings -> Game Mode Override.
 */
UCLASS()
class DASFLUGLOTSEN_API ADfGameMode : public AGameModeBase
{
	GENERATED_BODY()
public:
	ADfGameMode();

	virtual void InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage) override;
	virtual void StartPlay() override;
	virtual APawn* SpawnDefaultPawnFor_Implementation(AController* NewPlayer, AActor* StartSpot) override;

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	FString AirportIcao = TEXT("KSFO");

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	float StartHour = 10.f;

	/** Removes the starter level's sun, sky, sky light, fog and floor so only this game's environment is used. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	bool bClearTemplateLevel = true;

private:
	FTransform PlayerStart = FTransform::Identity;
};
