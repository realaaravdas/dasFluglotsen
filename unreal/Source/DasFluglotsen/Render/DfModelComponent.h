#pragma once

#include "CoreMinimal.h"
#include "Components/SceneComponent.h"
#include "Dfl/glb_anim.h"
#include "DfModelComponent.generated.h"

class UProceduralMeshComponent;
class UDfModelLibrary;
struct FDfModelAsset;

/**
 * Renders one authored GLB model: a ProceduralMeshComponent for the static part plus one per animated part (gear leg, flap, fan,
 * limb ...), so animation is just a relative transform per part. Geometry and material semantics come from UDfModelLibrary.
 * Everything here is driven by the owning actor; the component does not tick.
 */
UCLASS(ClassGroup = (Dfl))
class DASFLUGLOTSEN_API UDfModelComponent : public USceneComponent
{
	GENERATED_BODY()
public:
	UDfModelComponent();

	/** Builds the part components for `ModelName` (once; a different model rebuilds). Returns false if the model cannot be loaded. */
	bool SetModel(UDfModelLibrary* Library, const FString& ModelName, const dfl::RoleColors& InitialColors);

	bool HasModel() const { return Asset != nullptr; }
	const FString& GetModelName() const { return LoadedName; }
	const FDfModelAsset* GetAsset() const { return Asset; }

	/** Re-tints the role sections (livery_*, car_paint, vest, helm, suitcase_a). Only roles whose colour changed are rebuilt. */
	void SetRoleColors(const dfl::RoleColors& Colors);

	/** Aircraft channels (gear, flaps, spin ...) and/or articulated-figure joints. Joints may be null. Cheap: only changed parts are touched. */
	void ApplyPose(const dfl::AircraftPose& Pose, const float* Joints);

	/** 0 near / 1 mid / 2 far, see dfl::lod_tier_for_distance. */
	void SetLodTier(int32 Tier);

	/** Destroys the part components. */
	void ClearModel();

private:
	UPROPERTY(Transient)
	TArray<TObjectPtr<UProceduralMeshComponent>> PartComps;   // by part index; entries may be null (empty parts)

	const FDfModelAsset* Asset = nullptr;
	UDfModelLibrary* Lib = nullptr;
	FString LoadedName;

	TArray<TArray<int32>> LocalSection;      // per part: global section ids in creation order (index = local section index)
	TArray<int32> SectionLocalIndex;         // per global section: local index inside its part component
	TArray<uint8> SectionShown;              // per global section: currently visible?
	TArray<FTransform> LastPartXf;
	TArray<uint8> PartVisible;
	dfl::RoleColors CurrentColors;
	dfl::RoleColors AppliedColors;
	int32 Tier = 0;
	bool bGearDown = true;

	void BuildSection(int32 GlobalId, const dfl::RoleColors& Colors);
	void RefreshSectionVisibility();
};
