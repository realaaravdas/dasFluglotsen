#pragma once

#include "CoreMinimal.h"
#include "UObject/Object.h"
#include "Dfl/glb_anim.h"
#include "Dfl/glb.h"
#include "Dfl/glb_model.h"
#include "ProceduralMeshComponent.h"
#include "DfModelLibrary.generated.h"

class UMaterialInterface;
class UMaterialInstanceDynamic;
class UTexture2D;

/** One render section converted to the arrays ProceduralMeshComponent wants (Unreal frame, cm). */
struct FDfSectionData
{
	TArray<FVector> V;
	TArray<int32> T;
	TArray<FVector> N;
	TArray<FVector2D> UV;
	TArray<FColor> C;       // colours baked from the GLB material factors (role sections are recoloured per instance)
	TArray<FProcMeshTangent> Tan;   // only for sections with a normal map (else empty)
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
	TArray<UTexture2D*> Images;             // by GLB image index; null for unused / undecodable images (textures are kept alive by UDfModelLibrary)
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
 * Textures: the embedded JPEG/PNG PBR images are decoded (ImageWrapper) into UTexture2D (cached by name + content hash, shared by all models) and
 * applied through a runtime-built textured material (DfMaterialFactory; editor builds only). Packaged builds / failures fall back to vertex colours.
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

	/** Material for one section of a model: textured instance (base / metal-rough / normal) when the section has textures, else the look material. */
	UMaterialInterface* GetSectionMaterial(const FDfModelAsset& Asset, int32 SectionIndex);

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
	TArray<TObjectPtr<UMaterialInstanceDynamic>> EmissiveMaterials;       // lamp looks
	UPROPERTY(Transient)
	TArray<TObjectPtr<UMaterialInstanceDynamic>> WindowMaterials;         // cabin window rows (lit at night only)
	UPROPERTY(Transient)
	TMap<FString, TObjectPtr<UTexture2D>> TextureCache;                    // "name|bytes|crc|kind" -> decoded texture
	UPROPERTY(Transient)
	TMap<FString, TObjectPtr<UMaterialInstanceDynamic>> TexturedMaterials;

	bool bMaterialTried = false;
	bool bParamMaterial = false;
	float CurrentNight = 0.f;

	FString ResolveDir() const;
	void EnsureMeta();
	void EnsureBaseMaterial();
	UTexture2D* GetOrCreateTexture(const dfl::GlbImage& Image, bool bSRGB, bool bNormal);
};
