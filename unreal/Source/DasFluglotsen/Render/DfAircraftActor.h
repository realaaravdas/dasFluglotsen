#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Dfl/sim_api.h"
#include "Dfl/glb_anim.h"
#include "DfAircraftActor.generated.h"

class USceneComponent;
class UDfModelComponent;
class UDfModelLibrary;
class UPointLightComponent;
class USpotLightComponent;

/**
 * Visual for one simulated aircraft: the authored GLB (livery tinted by the airline colours), pose animation (gear, flaps, slats,
 * spoilers, control surfaces, spinning fans) and the external light rig (nav, strobes, beacons, landing lights).
 * Pooled by UDfTrafficRenderer: Setup once per model, then UpdateFromAircraft every frame / reassign to another aircraft.
 */
UCLASS()
class DASFLUGLOTSEN_API ADfAircraftActor : public AActor
{
	GENERATED_BODY()
public:
	ADfAircraftActor();

	/** Beyond this distance (m) from the camera lights are switched off. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Lights")
	float LightRadiusM = 3000.f;

	/** Global brightness multiplier for all aircraft lights (candela values below are starting points; tune against the exposure). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Lights")
	float LightScale = 1.f;

	/** Loads the model and creates the lights. Length/span are used for the light positions. Returns false if the model failed to load. */
	bool Setup(UDfModelLibrary* Library, const FString& ModelName, float LengthM, float WingspanM, const dfl::RoleColors& InitialColors);

	/** Applies position/attitude, livery (cheap if unchanged), pose, LOD tier and lights. */
	void UpdateFromAircraft(const dfl::Aircraft& Ac, float TimeS, const FVector& CameraLocationUE, float Night01, bool bUpdatePose);

	uint32 GetAircraftId() const { return AircraftId; }
	const FString& GetModelName() const;
	int32 LastStamp = 0;   // used by UDfTrafficRenderer for mark & sweep

private:
	UPROPERTY(VisibleAnywhere, Category = "Dfl")
	TObjectPtr<USceneComponent> Root;

	UPROPERTY(VisibleAnywhere, Category = "Dfl")
	TObjectPtr<UDfModelComponent> Model;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UPointLightComponent>> PointLights;   // indexed by dfl::AcLight (NavLeft .. BeaconBottom)

	UPROPERTY(Transient)
	TArray<TObjectPtr<USpotLightComponent>> SpotLights;     // LandingLeft, LandingRight

	uint32 AircraftId = 0;
	const dfl::ModelMeta* Meta = nullptr;
	bool bLightsBuilt = false;

	void BuildLights(float LengthM, float WingspanM);
	void UpdateLights(const dfl::Aircraft& Ac, float TimeS, float DistM, float Night01);
};
