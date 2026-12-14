#include "Render/DfModelComponent.h"
#include "DasFluglotsen.h"
#include "Render/DfModelLibrary.h"
#include "ProceduralMeshComponent.h"
#include "Materials/MaterialInterface.h"
#include "Dfl/glb_model.h"

UDfModelComponent::UDfModelComponent()
{
	PrimaryComponentTick.bCanEverTick = false;
}

void UDfModelComponent::BuildSection(int32 GlobalId, const dfl::RoleColors& Colors)
{
	const dfl::RenderSection& S = Asset->Model.sections[GlobalId];
	UProceduralMeshComponent* Comp = PartComps[S.part];
	if (!Comp) { return; }
	const FDfSectionData& D = Asset->Sections[GlobalId];
	const int32 Local = SectionLocalIndex[GlobalId];
	const int32 Role = static_cast<int32>(S.role);
	if (Role > 0 && Colors.set[Role])
	{
		// role sections are uniformly tinted: rebuild the colour array (the geometry arrays are shared with the asset)
		const dfl::Rgb& C = Colors.c[Role];
		const FColor Col(dfl::color_to_byte(C.r), dfl::color_to_byte(C.g), dfl::color_to_byte(C.b), 255);
		TArray<FColor> Tinted;
		Tinted.Init(Col, D.NumVerts);
		Comp->CreateMeshSection(Local, D.V, D.T, D.N, D.UV, Tinted, TArray<FProcMeshTangent>(), false);
	}
	else
	{
		Comp->CreateMeshSection(Local, D.V, D.T, D.N, D.UV, D.C, TArray<FProcMeshTangent>(), false);
	}
	if (UMaterialInterface* Mat = Lib ? Lib->GetLookMaterial(Asset->Model.looks[S.look]) : nullptr) { Comp->SetMaterial(Local, Mat); }
	Comp->SetMeshSectionVisible(Local, SectionShown[GlobalId] != 0);
}

bool UDfModelComponent::SetModel(UDfModelLibrary* Library, const FString& ModelName, const dfl::RoleColors& InitialColors)
{
	if (Asset && LoadedName == ModelName) { SetRoleColors(InitialColors); return true; }
	ClearModel();
	if (!Library || !GetOwner()) { return false; }
	const FDfModelAsset* A = Library->GetModel(ModelName);
	if (!A) { return false; }
	Asset = A; Lib = Library; LoadedName = ModelName;

	const dfl::RenderModel& M = A->Model;
	const int32 NumParts = static_cast<int32>(M.parts.size());
	const int32 NumSections = static_cast<int32>(M.sections.size());
	PartComps.SetNum(NumParts);
	LocalSection.SetNum(NumParts);
	SectionLocalIndex.SetNumZeroed(NumSections);
	SectionShown.SetNumZeroed(NumSections);
	LastPartXf.Init(FTransform::Identity, NumParts);
	PartVisible.Init(1, NumParts);
	CurrentColors = InitialColors;
	AppliedColors = InitialColors;
	Tier = 0; bGearDown = true;

	for (int32 P = 0; P < NumParts; ++P)
	{
		if (M.parts[P].sections.empty()) { PartComps[P] = nullptr; continue; }
		UProceduralMeshComponent* Comp = NewObject<UProceduralMeshComponent>(GetOwner());
		Comp->bUseAsyncCooking = false;
		Comp->SetCollisionEnabled(ECollisionEnabled::NoCollision);
		Comp->RegisterComponent();
		Comp->AttachToComponent(this, FAttachmentTransformRules::KeepRelativeTransform);
		PartComps[P] = Comp;
		for (int32 GlobalId : M.parts[P].sections)
		{
			SectionLocalIndex[GlobalId] = LocalSection[P].Num();
			LocalSection[P].Add(GlobalId);
			SectionShown[GlobalId] = M.sections[GlobalId].visible_in_tier(0) ? 1 : 0;   // tier 0, gear down
		}
	}
	for (int32 i = 0; i < NumSections; ++i) { BuildSection(i, InitialColors); }
	return true;
}

void UDfModelComponent::SetRoleColors(const dfl::RoleColors& Colors)
{
	if (!Asset) { return; }
	CurrentColors = Colors;
	for (int32 Role = 1; Role < dfl::kRoleCount; ++Role)
	{
		const bool bSame = Colors.set[Role] == AppliedColors.set[Role]
			&& (!Colors.set[Role] || (Colors.c[Role].r == AppliedColors.c[Role].r && Colors.c[Role].g == AppliedColors.c[Role].g && Colors.c[Role].b == AppliedColors.c[Role].b));
		if (bSame) { continue; }
		for (int32 GlobalId : Asset->RoleSections[Role]) { BuildSection(GlobalId, Colors); }
		AppliedColors.set[Role] = Colors.set[Role];
		AppliedColors.c[Role] = Colors.c[Role];
	}
}

void UDfModelComponent::RefreshSectionVisibility()
{
	if (!Asset) { return; }
	const dfl::RenderModel& M = Asset->Model;
	for (int32 i = 0; i < static_cast<int32>(M.sections.size()); ++i)
	{
		const dfl::RenderSection& S = M.sections[i];
		const uint8 Want = (S.visible_in_tier(Tier) && (!S.gear || bGearDown)) ? 1 : 0;
		if (Want == SectionShown[i]) { continue; }
		SectionShown[i] = Want;
		if (UProceduralMeshComponent* Comp = PartComps[S.part]) { Comp->SetMeshSectionVisible(SectionLocalIndex[i], Want != 0); }
	}
}

void UDfModelComponent::SetLodTier(int32 NewTier)
{
	NewTier = FMath::Clamp(NewTier, 0, 2);
	if (NewTier == Tier) { return; }
	Tier = NewTier;
	RefreshSectionVisibility();
}

void UDfModelComponent::ApplyPose(const dfl::AircraftPose& Pose, const float* Joints)
{
	if (!Asset) { return; }
	const dfl::RenderModel& M = Asset->Model;
	for (int32 P = 1; P < static_cast<int32>(M.parts.size()); ++P)
	{
		UProceduralMeshComponent* Comp = PartComps[P];
		if (!Comp) { continue; }
		const std::vector<dfl::AnimLink>& Chain = M.parts[P].chain;
		dfl::Mat4 Mat;
		bool bPartShown = true;
		if (Chain[0].ch == dfl::Ch::Joint)
		{
			if (Joints) { Mat = dfl::joint_chain_matrix(Chain, Joints); }
		}
		else
		{
			bPartShown = dfl::aircraft_part_matrix(Chain, Pose, Mat);
		}
		if ((PartVisible[P] != 0) != bPartShown)
		{
			PartVisible[P] = bPartShown ? 1 : 0;
			Comp->SetVisibility(bPartShown);
		}
		if (!bPartShown) { continue; }
		const dfl::UeTransform T = dfl::to_unreal_transform(Mat);
		const FTransform Xf(FQuat(T.qx, T.qy, T.qz, T.qw), FVector(T.tx, T.ty, T.tz));
		if (!Xf.Equals(LastPartXf[P], 0.001f))
		{
			LastPartXf[P] = Xf;
			Comp->SetRelativeTransform(Xf);
		}
	}
	const bool bDown = dfl::gear_part_visible(Pose);
	if (bDown != bGearDown) { bGearDown = bDown; RefreshSectionVisibility(); }
}

void UDfModelComponent::ClearModel()
{
	for (UProceduralMeshComponent* C : PartComps)
	{
		if (C) { C->DestroyComponent(); }
	}
	PartComps.Reset();
	LocalSection.Reset(); SectionLocalIndex.Reset(); SectionShown.Reset(); LastPartXf.Reset(); PartVisible.Reset();
	Asset = nullptr; Lib = nullptr; LoadedName.Empty();
}
