#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Data/DfData.h"
#include "DfAirportActor.generated.h"

class UProceduralMeshComponent;
class UMaterialInterface;
class UStaticMesh;
class UInstancedStaticMeshComponent;
struct FDfTerrain;
struct FDfGeoData;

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

	/** Vertices per side of the coarse 36 km terrain grid (the area near the airfield is replaced by the detail patch). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Quality", meta = (ClampMin = "65", ClampMax = "1537"))
	int32 TerrainGrid = 481;

	/** Half size (m) of the dense uniform terrain patch around the airport reference point. 0 disables the patch. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Quality", meta = (ClampMin = "0.0", ClampMax = "6000.0"))
	float DetailRadiusM = 2400.f;

	/** Grid spacing (m) of the detail patch. 12 m over +-2400 m is about 160k vertices. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Quality", meta = (ClampMin = "4.0", ClampMax = "60.0"))
	float DetailSpacingM = 12.f;

	/** Scatter trees and bushes (instanced meshes) over forest / green built-up land cover. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Vegetation")
	bool bGenerateVegetation = true;

	/** Upper bound on tree + bush instances (nearest ones are kept). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Vegetation", meta = (ClampMin = "0", ClampMax = "100000"))
	int32 MaxTrees = 20000;

	/** Trees are only scattered within this distance of the airport reference point. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Vegetation")
	float VegetationRadiusM = 2500.f;

	/** Instances are culled beyond this distance (metres). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Vegetation")
	float TreeCullDistanceM = 1800.f;

	/** Optional replacements for the engine basic-shape tree parts (cone / sphere / cylinder). Pivot should be at the base. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Vegetation")
	TObjectPtr<UStaticMesh> ConiferCrownMesh;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Vegetation")
	TObjectPtr<UStaticMesh> BroadleafCrownMesh;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Vegetation")
	TObjectPtr<UStaticMesh> TrunkMesh;

	/** Optional foliage / bark materials. If empty /Game/Look/MI_DfFoliage and MI_DfBark are tried, then the engine basic-shape material. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Vegetation")
	TObjectPtr<UMaterialInterface> FoliageMaterial;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Vegetation")
	TObjectPtr<UMaterialInterface> BarkMaterial;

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

	/** Runtime-created tree instance components (destroyed on Rebuild). */
	UPROPERTY(Transient)
	TArray<TObjectPtr<UInstancedStaticMeshComponent>> VegetationComponents;

	void BuildAll();
	void BuildVegetation(const FDfTerrain& Ter, const FDfGeoData* Geo, double T0);
	UMaterialInterface* ResolveMaterial() const;
};
