#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Dfl/types.h"
#include "Dfl/ground_render_lights.h"
#include "DfAirfieldLights.generated.h"

class USceneComponent;
class UInstancedStaticMeshComponent;
class UStaticMeshComponent;
class USpotLightComponent;
class UMaterialInstanceDynamic;
class UStaticMesh;

/**
 * Night airfield lighting (F-GFX-07): runway edge / centreline / threshold / end bars, approach lights, PAPI, taxiway centreline + edge lights
 * and apron flood poles, generated from the airport definition (Dfl/ground_render_lights.h).
 *
 * Everything visible is instanced emissive geometry (UInstancedStaticMeshComponent, unlit materials built in C++ by DfMaterialFactory) with a
 * camera-distance "grow" so far lights stay visible, plus additive soft halos for the important lights. Only a small pool of real spot
 * lights (NumFloodLights, default 8) is moved to the apron poles nearest the camera. No light is a real light otherwise: budget is a few draw calls.
 *
 * Wiring: spawn the actor once, call BuildFromAirport(sim.airport()) whenever the airport changes and SetNightFactor(sim.night_factor()) every frame
 * (cheap when unchanged). Lights are off by day.
 */
UCLASS()
class DASFLUGLOTSEN_API ADfAirfieldLights : public AActor
{
	GENERATED_BODY()
public:
	ADfAirfieldLights();

	/** Emissive strength of the bulbs at full night (HDR: > 1 so the engine's bloom picks them up). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Lights")
	float BulbIntensity = 8.f;

	/** Strength of the additive glare discs. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Lights")
	float HaloIntensity = 0.9f;

	/** Candela of each real apron flood spot light at full night. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Lights")
	float FloodIntensityCd = 150000.f;

	/** Number of real spot lights moved to the poles nearest to the camera (set before BuildFromAirport). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Lights")
	int32 NumFloodLights = 8;

	/** Poles further than this from the camera (m) never get a real light. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Lights")
	float FloodRadiusM = 450.f;

	/** (Re)builds all light geometry for the airport. Safe to call again for another airport. */
	void BuildFromAirport(const dfl::AirportDef& Airport);

	/** 0 = day (everything off) .. 1 = night. Call every frame; only touches materials when the value changed. */
	void SetNightFactor(float Night01);

	/** Removes everything built so far. */
	void ClearLights();

	int32 NumLightInstances() const { return TotalInstances; }

	virtual void Tick(float DeltaSeconds) override;

private:
	UPROPERTY(VisibleAnywhere, Category = "Dfl")
	TObjectPtr<USceneComponent> Root;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UInstancedStaticMeshComponent>> LightIsms;     // bulb + halo instance components (hidden by day)
	UPROPERTY(Transient)
	TArray<TObjectPtr<UInstancedStaticMeshComponent>> PoleIsms;      // pole shafts (always visible)
	UPROPERTY(Transient)
	TArray<TObjectPtr<UMaterialInstanceDynamic>> BulbMids;           // bulb + halo materials (Intensity driven by the night factor)
	UPROPERTY(Transient)
	TArray<TObjectPtr<UMaterialInstanceDynamic>> HaloMids;
	UPROPERTY(Transient)
	TArray<TObjectPtr<UStaticMeshComponent>> PapiComps;
	UPROPERTY(Transient)
	TObjectPtr<UMaterialInstanceDynamic> PapiRedMid;
	UPROPERTY(Transient)
	TObjectPtr<UMaterialInstanceDynamic> PapiWhiteMid;
	UPROPERTY(Transient)
	TArray<TObjectPtr<USpotLightComponent>> FloodSpots;

	dfl::AirfieldLayout Layout;
	TArray<int32> SpotPole;          // pole index served by each spot light (-1 = none)
	TArray<uint8> PapiIsWhite;       // last colour state per PAPI unit (2 = unset)
	float Night = -1.f;
	int32 TotalInstances = 0;
	bool bBuilt = false;

	void ApplyNight();
	void ApplySpots();
	void UpdateNearLights();
	UInstancedStaticMeshComponent* MakeIsm(UStaticMesh* Mesh, UMaterialInterface* Material, int32 EndCullCm);
};
