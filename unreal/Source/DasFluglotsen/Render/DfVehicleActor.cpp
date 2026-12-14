#include "Render/DfVehicleActor.h"
#include "DasFluglotsen.h"
#include "Render/DfModelComponent.h"
#include "Render/DfModelLibrary.h"
#include "Components/PointLightComponent.h"
#include "Components/SceneComponent.h"
#include "Dfl/glb_model.h"

ADfVehicleActor::ADfVehicleActor()
{
	PrimaryActorTick.bCanEverTick = false;
	Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	SetRootComponent(Root);
	Model = CreateDefaultSubobject<UDfModelComponent>(TEXT("Model"));
	Model->SetupAttachment(Root);
}

const FString& ADfVehicleActor::GetModelName() const
{
	return Model->GetModelName();
}

bool ADfVehicleActor::Setup(UDfModelLibrary* Library, const FString& ModelName)
{
	if (!Model->SetModel(Library, ModelName, dfl::RoleColors())) { return false; }
	if (!Beacon)
	{
		const FDfModelAsset* A = Model->GetAsset();
		UPointLightComponent* L = NewObject<UPointLightComponent>(this);
		L->SetMobility(EComponentMobility::Movable);
		L->RegisterComponent();
		L->AttachToComponent(Model, FAttachmentTransformRules::KeepRelativeTransform);
		L->SetRelativeLocation(FVector(0.0, 0.0, (A ? A->HeightM + 0.35 : 3.0) * 100.0));
		L->IntensityUnits = ELightUnits::Candelas;
		L->SetCastShadows(false);
		L->SetLightColor(FLinearColor(1.f, 0.55f, 0.05f));
		L->SetAttenuationRadius(1800.f);
		L->SetIntensity(0.f);
		L->SetVisibility(false);
		Beacon = L;
	}
	return true;
}

void ADfVehicleActor::UpdateFromInstance(const dfl::ModelInstance& Inst, float TimeS, const FVector& CameraLocationUE, bool bAnimate)
{
	const dfl::Quat Q = dfl::quat_to_unreal(dfl::make_rotation(Inst.heading_deg, Inst.pitch_deg, Inst.bank_deg));
	const FVector Loc(Inst.pos.x * 100.0, Inst.pos.z * 100.0, (Inst.pos.y + Inst.dy * Inst.scale.y) * 100.0);
	SetActorLocationAndRotation(Loc, FQuat(Q.x, Q.y, Q.z, Q.w), false, nullptr, ETeleportType::TeleportPhysics);
	// Rust scale (x, y up, z) -> Unreal (x, z, y)
	Model->SetRelativeScale3D(FVector(Inst.scale.x, Inst.scale.z, Inst.scale.y));
	Model->SetRoleColors(Inst.roles);
	Model->SetLodTier(dfl::lod_tier_for_distance(static_cast<float>(FVector::Dist(Loc, CameraLocationUE) * 0.01)));
	if (bAnimate) { Model->ApplyPose(Inst.pose, Inst.joints); }

	if (Beacon)
	{
		// flashing amber roof beacon, same cadence as the Rust renderer: on for 35 % of a 1/3.4 s cycle
		const float Ph = FMath::Frac(TimeS * 3.4f);
		const bool bOn = Inst.beacon && Ph < 0.35f;
		if (Beacon->IsVisible() != bOn) { Beacon->SetVisibility(bOn); }
		if (bOn) { Beacon->SetIntensity(30000.f); }
	}
}
