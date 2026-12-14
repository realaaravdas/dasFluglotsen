#pragma once

#include "CoreMinimal.h"
#include "Components/ActorComponent.h"
#include "Dfl/sim_api.h"
#include "Dfl/glb_anim.h"
#include <string>
#include <vector>
#include "DfTrafficRenderer.generated.h"

class ADfAircraftActor;
class ADfVehicleActor;
class UDfModelLibrary;

/**
 * Turns simulation state into visible actors. Add it to the game mode's actor (or any actor), then each frame call
 *   SyncAircraft(sim.aircraft(), &db, TimeS, CameraLocation, Night)           - aircraft by dfl::Aircraft::id
 *   SyncInstances(std::vector<dfl::ModelInstance>, CameraLocation, TimeS)     - ground vehicles, people, jetbridges, props
 * Actors are spawned on demand, pooled per model, re-used and hidden when their id disappears. No allocation in steady state.
 */
UCLASS(ClassGroup = (Dfl), meta = (BlueprintSpawnableComponent))
class DASFLUGLOTSEN_API UDfTrafficRenderer : public UActorComponent
{
	GENERATED_BODY()
public:
	UDfTrafficRenderer();

	/** Aircraft further than this from the camera are not drawn (metres). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Render")
	float AircraftDrawRadiusM = 40000.f;

	/** Vehicles / props further than this are not drawn (metres). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Render")
	float VehicleDrawRadiusM = 4000.f;

	/** Articulated people: drawn within 520 m, animated within 170 m (render/crew.rs R_DRAW / R_ANIM). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Render")
	float FigureDrawRadiusM = 520.f;

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Render")
	float FigureAnimRadiusM = 170.f;

	/** Aircraft beyond this distance only refresh their pose every 8th frame (fans/gear are not visible there). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Render")
	float PoseFullRateRadiusM = 2500.f;

	/** Global brightness multiplier of aircraft lights. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Lights")
	float AircraftLightScale = 1.f;

	/** Models loaded by Prewarm(): the aircraft types + the common vehicles. */
	void Prewarm(const std::vector<std::string>& ModelNames);

	void SyncAircraft(const std::vector<dfl::Aircraft>& Aircraft, const dfl::Database* Db, float TimeS, const FVector& CameraLocationUE, float Night01);
	void SyncInstances(const std::vector<dfl::ModelInstance>& Instances, const FVector& CameraLocationUE, float TimeS, float Night01);

	/** Hides everything (e.g. when changing airport). Actors stay pooled. */
	void ReleaseAll();

	UDfModelLibrary* GetLibrary() const;
	int32 NumActiveAircraft() const { return ActiveAircraft.Num(); }
	int32 NumActiveInstances() const { return ActiveInstances.Num(); }

	virtual void BeginPlay() override;
	virtual void EndPlay(const EEndPlayReason::Type Reason) override;

private:
	UPROPERTY(Transient)
	TObjectPtr<UDfModelLibrary> Library;

	UPROPERTY(Transient)
	TArray<TObjectPtr<ADfAircraftActor>> AllAircraft;

	UPROPERTY(Transient)
	TArray<TObjectPtr<ADfVehicleActor>> AllVehicles;

	TMap<uint32, ADfAircraftActor*> ActiveAircraft;
	TMap<uint64, ADfVehicleActor*> ActiveInstances;
	TMap<FString, TArray<ADfAircraftActor*>> FreeAircraft;   // pooled by model name
	TMap<FString, TArray<ADfVehicleActor*>> FreeVehicles;
	TArray<uint32> ScratchAircraftKeys;
	TArray<uint64> ScratchInstanceKeys;
	int32 Stamp = 0;
	int32 Frame = 0;

	ADfAircraftActor* AcquireAircraft(const FString& Model, float LengthM, float SpanM, const dfl::RoleColors& Colors);
	ADfVehicleActor* AcquireVehicle(const FString& Model);
	void Hide(AActor* A);
};
