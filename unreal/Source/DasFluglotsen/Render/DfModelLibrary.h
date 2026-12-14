#pragma once

#include "CoreMinimal.h"
#include "UObject/Object.h"
#include "Dfl/glb_anim.h"
#include "Dfl/glb_model.h"
#include "DfModelLibrary.generated.h"

class UMaterialInterface;
class UMaterialInstanceDynamic;

/** One render section converted to the arrays ProceduralMeshComponent wants (Unreal frame, cm). */
struct FDfSectionData
{
	TArray<FVector> V;
	TArray<int32> T;
	TArray<FVector> N;
	TArray<FVector2D> UV;
	TArray<FColor> C;       // colours baked from the GLB material factors (role sections are recoloured per instance)
	int32 NumVerts = 0;
	int32 NumTris = 0;
};

/** A loaded GLB: plain-C++ render model (geometry arrays released) + converted section data. Owned by UDfModelLibrary. */
struct FDfModelAsset
{
	FString Name;
	dfl::RenderModel Model;                 // parts, section flags, looks, meta; geometry vectors are cleared after conversion
	TArray<FDfSectionData> Sections;        // parallel to Model.sections
	TArray<int32> RoleSections[dfl::kRoleCount];   // section ids per tintable role
	float HeightM = 0.f;                    // top of the model (Rust y), used for roof beacons
	bool bHasAnimation() const { return Model.parts.size() > 1; }
};

/**
 * Loads and caches the authored GLB models (Content/Raw/models/<name>.glb, copied there by Tools/sync_assets) and hands out the
 * engine materials for their surface "looks". No editor import is involved: the GLB is parsed by the plain-C++ reader
 * (Dfl/glb.h) and converted to ProceduralMeshComponent section data.
 *
 * Materials: if /Game/Materials/M_DfModel exists (Tools/render_setup_materials.py) every look gets a dynamic instance with
 * Roughness / Metallic / Emissive parameters; otherwise the vertex-colour material of the airport (M_DfVertexColor, then the engine's
 * vertex-colour debug materials) is used for everything.
 *
 * TODO (documented, not done): the GLBs embed JPEG PBR texture sets (fuselage panel lines / windows, tiling paint, rubber, steel).
 * They are listed in FDfModelAsset::Model.sections[i].base_tex/mr_tex/normal_tex but are not decoded or applied; only the material
 * base-colour factors are baked into vertex colours. See INTEGRATION_render.md.
 */
UCLASS()
class DASFLUGLOTSEN_API UDfModelLibrary : public UObject
{
	GENERATED_BODY()
public:
	/** Folder holding the .glb files and models.json. Defaults to <Project>/Content/Raw/models. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Render")
	FString ModelDir;

	/** Optional override for the base material. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Render")
	TObjectPtr<UMaterialInterface> MaterialOverride;

	/** Returns the cached asset, loading it on first use. Null (with one log line) if the file is missing or invalid. */
	const FDfModelAsset* GetModel(const FString& Name);

	/** Loads models ahead of time (call during the loading screen: an airliner is ~300k triangles and takes tens of ms to convert). */
	void Preload(const TArray<FString>& Names);

	/** models.json metadata for a model (axis height, wing tips, nose, tail, beacons); null if the model is not listed. */
	const dfl::ModelMeta* GetMeta(const FString& Name);

	/** Engine material for a look class of a model (shared between all instances; a dynamic instance when M_DfModel is available). */
	UMaterialInterface* GetLookMaterial(const dfl::RenderLook& Look);

	/** 0 = day, 1 = full night: drives the emissive strength of lamp materials (Rust: 1.6 + 2.4 * night). */
	void SetNight(float Night01);

	int32 NumLoaded() const { return Cache.Num(); }
	bool bUsingParameterMaterial() const { return bParamMaterial; }

private:
	TMap<FString, TSharedPtr<FDfModelAsset>> Cache;
	TSet<FString> Failed;
	dfl::ModelMetaTable MetaTable;
	bool bMetaTried = false;

	UPROPERTY(Transient)
	TObjectPtr<UMaterialInterface> BaseMaterial;
	UPROPERTY(Transient)
	TMap<int32, TObjectPtr<UMaterialInstanceDynamic>> LookMaterials;
	UPROPERTY(Transient)
	TArray<TObjectPtr<UMaterialInstanceDynamic>> EmissiveMaterials;

	bool bMaterialTried = false;
	bool bParamMaterial = false;
	float CurrentNight = 0.f;

	FString ResolveDir() const;
	void EnsureMeta();
	void EnsureBaseMaterial();
};
