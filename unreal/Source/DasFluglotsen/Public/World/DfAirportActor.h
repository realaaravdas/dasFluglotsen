#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Data/DfData.h"
#include "DfAirportActor.generated.h"

class UProceduralMeshComponent;
class UMaterialInterface;

/**
 * Builds one airport from the exported data tables plus the baked real-world geometry
 * (terrain from DEM + land cover, taxiways, runways, aprons, roads, buildings).
 * Runtime/editor procedural geometry - the first vertical slice; assets and materials come later.
 */
UCLASS()
class DASFLUGLOTSEN_API ADfAirportActor : public AActor
{
	GENERATED_BODY()
public:
	ADfAirportActor();

	/** ICAO code, e.g. KSFO. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	FString Icao = TEXT("KSFO");

	/** Vertices per side of the 36 km terrain grid. 641 is about 410k vertices. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Quality", meta = (ClampMin = "65", ClampMax = "1537"))
	int32 TerrainGrid = 641;

	/** Scale of the real-world hills beyond 4.3 km: 0 = flat (default), 1 = real terrain from the elevation data. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Quality", meta = (ClampMin = "0.0", ClampMax = "1.0"))
	float TerrainRelief = 0.f;

	/** Buildings further than this from the airport reference point are skipped. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Quality")
	float BuildingRadiusM = 3500.f;

	/** Roads and rail further than this are skipped. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Quality")
	float RoadRadiusM = 9000.f;

	/** Optional override. If empty, /Game/Materials/M_DfVertexColor is used, else an engine vertex-colour material. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	TObjectPtr<UMaterialInterface> MaterialOverride;

	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UProceduralMeshComponent> Mesh;

	virtual void BeginPlay() override;

	/** Rebuilds all geometry. Also available from the editor's Details panel. */
	UFUNCTION(CallInEditor, Category = "Dfl")
	void Rebuild();

	const FDfAirport& GetAirport() const { return Airport; }

	/** World location of the primary tower's controller eye. */
	UFUNCTION(BlueprintPure, Category = "Dfl")
	FVector GetTowerEyeLocation() const;

	/** Same, without needing a spawned actor (used by the game mode before the world exists). */
	static bool ComputeTowerEye(const FDfAirport& InAirport, FVector& OutLocation);

private:
	UPROPERTY(Transient)
	FDfAirport Airport;

	void BuildAll();
	UMaterialInterface* ResolveMaterial() const;
};
