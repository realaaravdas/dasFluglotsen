#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "DfEnvironmentActor.generated.h"

class UDirectionalLightComponent;
class USkyAtmosphereComponent;
class USkyLightComponent;
class UExponentialHeightFogComponent;
class UVolumetricCloudComponent;

/**
 * Sun, sky atmosphere, sky light and height fog, driven by the in-game clock.
 * Sun path and clock rate follow the Rust game (FEATURES.md F-WORLD-04): 1 in-game hour = 45 real seconds.
 */
UCLASS()
class DASFLUGLOTSEN_API ADfEnvironmentActor : public AActor
{
	GENERATED_BODY()
public:
	ADfEnvironmentActor();

	/** In-game hour, 0..24. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	float TimeOfDayHours = 10.f;

	/** 1 = the Rust game's rate (24 h in 18 real minutes). 0 freezes time. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	float TimeScale = 1.f;

	virtual void Tick(float DeltaSeconds) override;
	virtual void BeginPlay() override;

	/** Direction TOWARD the sun in Unreal axes for a given in-game hour (Rust formula, converted). */
	UFUNCTION(BlueprintPure, Category = "Dfl")
	static FVector SunDirectionForHour(float Hour);

private:
	UPROPERTY(VisibleAnywhere) TObjectPtr<UDirectionalLightComponent> Sun;
	UPROPERTY(VisibleAnywhere) TObjectPtr<USkyAtmosphereComponent> Atmosphere;
	UPROPERTY(VisibleAnywhere) TObjectPtr<USkyLightComponent> SkyLight;
	UPROPERTY(VisibleAnywhere) TObjectPtr<UExponentialHeightFogComponent> Fog;
	UPROPERTY(VisibleAnywhere) TObjectPtr<UVolumetricCloudComponent> Clouds;

	void ApplySun();
};
