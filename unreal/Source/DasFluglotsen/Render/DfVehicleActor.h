#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Dfl/glb_anim.h"
#include "DfVehicleActor.generated.h"

class USceneComponent;
class UDfModelComponent;
class UDfModelLibrary;
class UPointLightComponent;

/**
 * Visual for any non-aircraft GLB instance: ground vehicles, ramp workers and passengers (articulated 13-joint figures),
 * jetbridge parts, carts, chocks ... driven by a dfl::ModelInstance. Pooled per model by UDfTrafficRenderer.
 */
UCLASS()
class DASFLUGLOTSEN_API ADfVehicleActor : public AActor
{
	GENERATED_BODY()
public:
	ADfVehicleActor();

	/** Loads the model. Returns false if it cannot be loaded. Adds a roof beacon light above the model. */
	bool Setup(UDfModelLibrary* Library, const FString& ModelName);

	/** Position (ground level), heading/pitch/bank, scale, role colours, pose/joints, LOD tier and roof beacon. */
	void UpdateFromInstance(const dfl::ModelInstance& Inst, float TimeS, const FVector& CameraLocationUE, bool bAnimate);

	const FString& GetModelName() const;
	int32 LastStamp = 0;   // mark & sweep by UDfTrafficRenderer

private:
	UPROPERTY(VisibleAnywhere, Category = "Dfl")
	TObjectPtr<USceneComponent> Root;

	UPROPERTY(VisibleAnywhere, Category = "Dfl")
	TObjectPtr<UDfModelComponent> Model;

	UPROPERTY(Transient)
	TObjectPtr<UPointLightComponent> Beacon;
};
