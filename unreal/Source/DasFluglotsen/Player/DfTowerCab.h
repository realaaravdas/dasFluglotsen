#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Data/DfData.h"
#include "Dfl/player_cab.h"
#include "DfTowerCab.generated.h"

class UProceduralMeshComponent;
class UMaterialInterface;
class UMaterialInstanceDynamic;
class UPointLightComponent;
class UTextureRenderTarget2D;

/**
 * The control-tower cab interior, built procedurally (F-WORLD-10 / F-PLAYER-01): floor, 20-pane 360 degree glazing with a door gap
 * at the balcony bearing, catwalk, console bays, supervisor desk, chair, coffee station, elevator core with sliding doors,
 * equipment racks, props. Placed at the tower position at cab height. All dimensions scale with cab_radius / 9.
 *
 * Cab-local frame used by the dfl core (x east, y up, z south, origin = cab floor centre) maps to actor-local UE as (x, z, y) * 100.
 * Collision is off: the player package uses its own collision (dfl::cab_blocked).
 */
UCLASS()
class DASFLUGLOTSEN_API ADfTowerCab : public AActor
{
	GENERATED_BODY()
public:
	ADfTowerCab();

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	FString Icao = TEXT("KSFO");

	/** -1 = primary tower. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	int32 TowerIndex = -1;

	/** Optional override for the vertex-colour material (else /Game/Materials/M_DfVertexColor, else an engine fallback). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	TObjectPtr<UMaterialInterface> MaterialOverride;

	/** Optional translucent glass material (vertex colour or constant). If empty the window panes are left open (no glass). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	TObjectPtr<UMaterialInterface> GlassMaterial;

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	bool bBuildOnBeginPlay = true;

	/** Interior ambient light (no shadows). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	float CabLightIntensity = 300.f;

	// ---- components ----
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UProceduralMeshComponent> Shell;
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UProceduralMeshComponent> Chair;
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UProceduralMeshComponent> DoorLeft;
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UProceduralMeshComponent> DoorRight;
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UProceduralMeshComponent> Blinds;
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UProceduralMeshComponent> Donuts;
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UProceduralMeshComponent> PaperPlane;
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UProceduralMeshComponent> LightGunLens;

	/** The ATC computer monitor: a front-facing quad with UVs 0..1 (top-left = 0,0) facing the operator. The UI package renders the
	 *  ATC widget into a render target and applies it with SetAtcScreenRenderTarget (or assigns its own material). */
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UProceduralMeshComponent> AtcScreen;

	/** Marker at the screen centre, +X pointing toward the operator (south). Attach a UWidgetComponent here if preferred. */
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<USceneComponent> AtcScreenAnchor;

	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UPointLightComponent> CabLight;
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UPointLightComponent> LightGunLight;
	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UPointLightComponent> AlarmLight;

	virtual void BeginPlay() override;

	/** Loads the airport, positions the actor at the tower and (re)builds all geometry. */
	UFUNCTION(BlueprintCallable, CallInEditor, Category = "Dfl")
	void Build();

	/** Physical size of the screen in metres (for sizing a widget / render target). */
	UFUNCTION(BlueprintPure, Category = "Dfl")
	FVector2D GetAtcScreenSizeM() const { return FVector2D(AtcScreenWidthM, AtcScreenHeightM); }

	UFUNCTION(BlueprintCallable, Category = "Dfl")
	void SetAtcScreenMaterial(UMaterialInterface* Material);

	/** Creates a dynamic instance of BaseMaterial, sets texture parameter TextureParam to RenderTarget and puts it on the screen. */
	UFUNCTION(BlueprintCallable, Category = "Dfl")
	UMaterialInstanceDynamic* SetAtcScreenRenderTarget(UMaterialInterface* BaseMaterial, UTextureRenderTarget2D* RenderTarget, FName TextureParam);

	/** 0 = doors closed .. 1 = open (slide 0.72 m * s each). */
	UFUNCTION(BlueprintCallable, Category = "Dfl")
	void SetElevatorDoorOpen(float Open01);
	/** Heading in compass degrees of the centre chair (yaw + chair spin while seated). */
	UFUNCTION(BlueprintCallable, Category = "Dfl")
	void SetChairHeading(float HeadingDeg);
	/** 0 .. 0.65 as in the Rust game; lowers dark anti-glare blinds from the top of the glazing. */
	UFUNCTION(BlueprintCallable, Category = "Dfl")
	void SetBlindsTint(float Tint);
	UFUNCTION(BlueprintCallable, Category = "Dfl")
	void SetDonutsRemaining(int32 Count);
	/** 0 green, 1 red, 2 white. */
	UFUNCTION(BlueprintCallable, Category = "Dfl")
	void SetLightGunColour(int32 ColourIndex, float FlashSecondsLeft);
	UFUNCTION(BlueprintCallable, Category = "Dfl")
	void SetAlarm(float FlashSecondsLeft);
	/** Cab-local metres (x east, y up, z south), heading in compass degrees. */
	UFUNCTION(BlueprintCallable, Category = "Dfl")
	void SetPaperPlane(bool bActive, FVector LocalPosM, float HeadingDeg);

	/** Pushes every visual from the core state (cheap; call each frame or on change). */
	void ApplyCabState(const dfl::CabState& State);

	float GetCabRadiusM() const { return CabRadiusM; }
	float GetCabHeightM() const { return CabHeightM; }

	/** Core tower definition used (valid after Build). */
	const dfl::TowerDef& GetCoreTower() const { return CoreTower; }

	/** Looks up the first ADfTowerCab in the world (null if none). */
	static ADfTowerCab* Find(UWorld* World);

private:
	dfl::TowerDef CoreTower;
	float CabRadiusM = 9.f;
	float CabHeightM = 0.f;
	float AtcScreenWidthM = 0.77f;
	float AtcScreenHeightM = 0.43f;
	float LastDoor = -1.f, LastBlinds = -1.f, LastChairHeading = -999.f, LastLightGunFlash = -1.f;
	int32 LastDonuts = -1, LastLightGunColour = -1;
	bool bBuilt = false;
	FVector LightGunPos = FVector::ZeroVector;   // cab-local metres

	UMaterialInterface* ResolveMaterial() const;
	void BuildBlinds(float Tint);
	void BuildDonuts(int32 Count);
	void BuildLens(int32 ColourIndex);
};
