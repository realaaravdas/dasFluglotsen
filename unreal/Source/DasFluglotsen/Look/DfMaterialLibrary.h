#pragma once

#include "CoreMinimal.h"
#include "UObject/Object.h"
#include "DfMaterialLibrary.generated.h"

class UMaterial;
class UMaterialInterface;
class UMaterialInstanceDynamic;
class UTexture2D;

/**
 * Runtime material + texture library: builds, in C++ and without any imported asset or Python script,
 *   - procedural tileable textures (asphalt, concrete, grass, dirt, rock, roof, facade, water normals, stars),
 *   - the UMaterial node graphs for terrain, pavement, markings, roads, buildings, glass, water, glTF models and the star dome.
 * The material graphs are created with the editor-only UMaterialExpression API, so they exist in the editor / PIE /
 * "-game" runs of the editor binary (WITH_EDITOR).  In a cooked game build graph creation is impossible: the getters return
 * nullptr and callers fall back (see INTEGRATION_gfx_materials.md for saving the generated assets).
 *
 * Generation is lazy (first Get()) and cached for the process lifetime; target < 1 s for all textures.
 *
 * UV contract (shared with the airport mesh builder): ground, pavement, marking, road sections use UV = world metres
 * (U = East, V = South); walls U = metres along the wall, V = metres of height; roofs = world metres.  The materials
 * default to deriving the same coordinates from the world position / vertex normal (scalar parameter UseUV = 0), so they
 * look right whatever UVs the mesh carries.  Set UseUV = 1 on the instances to use the mesh UVs instead.
 */
UCLASS()
class DASFLUGLOTSEN_API UDfMaterialLibrary : public UObject
{
	GENERATED_BODY()
public:
	/** Builds everything on first call. Never returns nullptr; check IsReady() / the getters. */
	static UDfMaterialLibrary* Get();
	/** The library if it was already created (does not trigger generation). */
	static UDfMaterialLibrary* GetIfBuilt();

	/** True when the textures and material graphs were created successfully. */
	bool IsReady() const { return bGraphsOk; }

	/** Instance (dynamic) material for an airport mesh section: 0 Terrain, 1 Pavement, 2 Markings, 3 Roads, 4 Buildings. */
	UMaterialInterface* GetSectionMaterial(int32 SectionIndex);
	/** Base material with scalar parameters Roughness, Metallic, Emissive and vertex-colour base colour (glTF aircraft/vehicles). */
	UMaterialInterface* GetModelMaterial();
	UMaterialInterface* GetGlassMaterial();
	UMaterialInterface* GetWaterMaterial();
	/** Additive unlit star dome material (drive with NightFactor). */
	UMaterialInterface* GetStarMaterial();

	/**
	 * Pushes the environment to all dynamic instances: Night 0..1, Wet 0..1, Snow 0..1, LitFraction 0..1 (share of lit
	 * windows).  Cheap; call at <= 10 Hz.
	 */
	void SetEnvironment(float Night, float Wet, float Snow, float LitFraction);

	/** One-line description of what was built (for logs / on-screen). */
	const FString& GetSummary() const { return SummaryText; }

private:
	void Build();
	void BuildTextures();
	void BuildMaterials();
	UTexture2D* MakeTexture(const FString& TexName, int32 Size, const TArray<uint8>& Bgra, bool bSrgb);
	UMaterialInstanceDynamic* MakeInstance(UMaterialInterface* Parent);

	UPROPERTY(Transient) TArray<TObjectPtr<UTexture2D>> AlbedoTex;
	UPROPERTY(Transient) TArray<TObjectPtr<UTexture2D>> DataTex;
	/** Linear mean albedo per texture family (x3 floats each), used to normalise detail. */
	TArray<FLinearColor> MeanColor;

	UPROPERTY(Transient) TArray<TObjectPtr<UMaterial>> SectionBase;      // 5 entries
	UPROPERTY(Transient) TArray<TObjectPtr<UMaterialInstanceDynamic>> SectionMid;   // 5 entries
	UPROPERTY(Transient) TObjectPtr<UMaterial> ModelBase;
	UPROPERTY(Transient) TObjectPtr<UMaterial> GlassBase;
	UPROPERTY(Transient) TObjectPtr<UMaterial> WaterBase;
	UPROPERTY(Transient) TObjectPtr<UMaterial> StarBase;
	UPROPERTY(Transient) TObjectPtr<UMaterialInstanceDynamic> StarMid;
	UPROPERTY(Transient) TArray<TObjectPtr<UMaterialInstanceDynamic>> AllMids;

	bool bTexturesOk = false;
	bool bGraphsOk = false;
	bool bBuilt = false;
	float EnvNight = 0.f, EnvWet = 0.f, EnvSnow = 0.f, EnvLit = 0.4f;
	int32 NumGraphNodes = 0;
	double TexSeconds = 0.0, MatSeconds = 0.0;
	FString SummaryText;
};
