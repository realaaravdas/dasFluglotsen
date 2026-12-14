#include "Render/DfAircraftActor.h"
#include "DasFluglotsen.h"
#include "Render/DfModelComponent.h"
#include "Render/DfModelLibrary.h"
#include "Components/PointLightComponent.h"
#include "Components/SpotLightComponent.h"
#include "Components/SceneComponent.h"
#include "Dfl/glb_model.h"

namespace
{
	// Starting intensities in candela (tune with ADfAircraftActor::LightScale). Rust values are screen-space glow sizes, not photometric.
	constexpr float NavCd = 800.f, StrobeCd = 60000.f, BeaconCd = 20000.f, LandingCd = 400000.f;

	FVector ToUe(const float* P) { return FVector(P[0] * 100.0, P[2] * 100.0, P[1] * 100.0); }
}

ADfAircraftActor::ADfAircraftActor()
{
	PrimaryActorTick.bCanEverTick = false;
	Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	SetRootComponent(Root);
	Model = CreateDefaultSubobject<UDfModelComponent>(TEXT("Model"));
	Model->SetupAttachment(Root);
}

const FString& ADfAircraftActor::GetModelName() const
{
	return Model->GetModelName();
}

bool ADfAircraftActor::Setup(UDfModelLibrary* Library, const FString& ModelName, float LengthM, float WingspanM, const dfl::RoleColors& InitialColors)
{
	if (!Model->SetModel(Library, ModelName, InitialColors)) { return false; }
	Meta = Library->GetMeta(ModelName);
	// The model rotates about the fuselage axis: its origin sits `axis` metres below the actor origin (see dfl::aircraft_placement).
	const float Axis = (Meta && Meta->present) ? Meta->axis : 0.f;
	Model->SetRelativeLocation(FVector(0.0, 0.0, -Axis * 100.0));
	if (!bLightsBuilt) { BuildLights(LengthM, WingspanM); }
	return true;
}

void ADfAircraftActor::BuildLights(float LengthM, float WingspanM)
{
	bLightsBuilt = true;
	const std::vector<dfl::AcLightPoint> Pts = dfl::aircraft_light_points(Meta, LengthM, WingspanM);
	PointLights.SetNum(5);
	SpotLights.SetNum(2);
	for (const dfl::AcLightPoint& P : Pts)
	{
		const int32 Kind = static_cast<int32>(P.kind);
		if (Kind <= static_cast<int32>(dfl::AcLight::BeaconBottom))
		{
			UPointLightComponent* L = NewObject<UPointLightComponent>(this);
			L->SetMobility(EComponentMobility::Movable);
			L->RegisterComponent();
			L->AttachToComponent(Model, FAttachmentTransformRules::KeepRelativeTransform);
			L->SetRelativeLocation(ToUe(P.pos));
			L->IntensityUnits = ELightUnits::Candelas;
			L->SetCastShadows(false);
			L->SetAttenuationRadius(Kind >= static_cast<int32>(dfl::AcLight::BeaconTop) ? 2500.f : 1500.f);
			L->SetIntensity(0.f);
			L->SetVisibility(false);
			PointLights[Kind] = L;
		}
		else if (P.kind == dfl::AcLight::LandingLeft || P.kind == dfl::AcLight::LandingRight)
		{
			USpotLightComponent* L = NewObject<USpotLightComponent>(this);
			L->SetMobility(EComponentMobility::Movable);
			L->RegisterComponent();
			L->AttachToComponent(Model, FAttachmentTransformRules::KeepRelativeTransform);
			L->SetRelativeLocation(ToUe(P.pos));
			L->SetRelativeRotation(FRotator(-4.f, -90.f, 0.f));   // UE forward is +X; the nose points to -Y; slightly down
			L->IntensityUnits = ELightUnits::Candelas;
			L->SetCastShadows(false);
			L->SetAttenuationRadius(40000.f);
			L->SetInnerConeAngle(6.f);
			L->SetOuterConeAngle(20.f);
			L->SetIntensity(0.f);
			L->SetVisibility(false);
			SpotLights[P.kind == dfl::AcLight::LandingLeft ? 0 : 1] = L;
		}
	}
}

void ADfAircraftActor::UpdateFromAircraft(const dfl::Aircraft& Ac, float TimeS, const FVector& CameraLocationUE, float Night01, bool bUpdatePose)
{
	AircraftId = Ac.id;

	// transform: root at the fuselage axis, rotation from heading / pitch / bank (Rust quaternion converted to Unreal axes)
	const dfl::AircraftPlacement Pl = dfl::aircraft_placement(Ac, Meta);
	const dfl::Quat Q = dfl::quat_to_unreal(Pl.rot);
	const FVector Loc(Pl.root.x * 100.0, Pl.root.z * 100.0, Pl.root.y * 100.0);
	SetActorLocationAndRotation(Loc, FQuat(Q.x, Q.y, Q.z, Q.w), false, nullptr, ETeleportType::TeleportPhysics);

	dfl::RoleColors Colors = dfl::livery_roles(Ac.primary, Ac.secondary, Ac.tail);
	Model->SetRoleColors(Colors);

	const double DistCm = FVector::Dist(Loc, CameraLocationUE);
	const float DistM = static_cast<float>(DistCm * 0.01);
	Model->SetLodTier(dfl::lod_tier_for_distance(DistM));
	if (bUpdatePose) { Model->ApplyPose(dfl::pose_for_aircraft(Ac, TimeS), nullptr); }
	UpdateLights(Ac, TimeS, DistM, Night01);
}

void ADfAircraftActor::UpdateLights(const dfl::Aircraft& Ac, float TimeS, float DistM, float Night01)
{
	if (!bLightsBuilt) { return; }
	const bool bNear = DistM < LightRadiusM;
	const dfl::AircraftLightState St = dfl::aircraft_light_state(Ac, TimeS);
	const float Glow = LightScale * (0.15f + 0.85f * FMath::Clamp(Night01, 0.f, 1.f));   // lamps are barely visible in daylight

	auto Set = [&](UPointLightComponent* L, bool bOn, const FLinearColor& Col, float Cd)
	{
		if (!L) { return; }
		const bool bShow = bNear && bOn;
		if (L->IsVisible() != bShow) { L->SetVisibility(bShow); }
		if (bShow) { L->SetLightColor(Col); L->SetIntensity(Cd * Glow); }
	};
	const FLinearColor Red(1.f, 0.05f, 0.03f), Green(0.05f, 1.f, 0.15f), White(1.f, 0.97f, 0.9f);
	const bool bStrobe = St.strobe_flash;
	// wing tips + tail: steady nav colours, replaced by a white flash during the strobe pulses
	Set(PointLights[static_cast<int32>(dfl::AcLight::NavLeft)], St.powered || bStrobe, bStrobe ? White : Red, bStrobe ? StrobeCd : NavCd);
	Set(PointLights[static_cast<int32>(dfl::AcLight::NavRight)], St.powered || bStrobe, bStrobe ? White : Green, bStrobe ? StrobeCd : NavCd);
	Set(PointLights[static_cast<int32>(dfl::AcLight::Tail)], St.powered || bStrobe, White, bStrobe ? StrobeCd : NavCd);
	// red anti-collision beacons (top and belly) while beacon_flash is high
	Set(PointLights[static_cast<int32>(dfl::AcLight::BeaconTop)], St.beacon, Red, BeaconCd);
	Set(PointLights[static_cast<int32>(dfl::AcLight::BeaconBottom)], St.beacon, Red, BeaconCd);
	for (USpotLightComponent* L : SpotLights)
	{
		if (!L) { continue; }
		const bool bShow = bNear && St.landing;
		if (L->IsVisible() != bShow) { L->SetVisibility(bShow); }
		if (bShow) { L->SetLightColor(FLinearColor(1.f, 0.97f, 0.88f)); L->SetIntensity(LandingCd * Glow); }
	}
}
