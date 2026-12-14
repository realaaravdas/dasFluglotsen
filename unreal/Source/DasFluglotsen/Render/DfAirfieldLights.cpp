#include "Render/DfAirfieldLights.h"
#include "DasFluglotsen.h"
#include "Render/DfMaterialFactory.h"
#include "Components/InstancedStaticMeshComponent.h"
#include "Components/SceneComponent.h"
#include "Components/SpotLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Materials/MaterialInterface.h"

// Real spot lights use candela like the aircraft lights (already compiled in this project). Set to 0 to fall back to the default intensity units.
#define DF_AIRFIELD_LIGHTS_CANDELAS 1

namespace
{
	struct FDfLightStyle
	{
		FLinearColor Color;
		bool bFlat;          // flat in-pavement disc (cube) instead of a sphere
		float BulbScale;     // uniform scale of the 100 cm engine mesh
		bool bHalo;
		float HaloScale;
		int32 BulbCullCm;
	};

	const FDfLightStyle& StyleFor(dfl::AirLightClass C)
	{
		// colours from render/airlights.rs
		static const FDfLightStyle Table[dfl::kAirLightClassCount] =
		{
			{ FLinearColor(1.00f, 0.95f, 0.84f), false, 0.30f, true,  2.4f, 450000 },   // RwEdgeWhite
			{ FLinearColor(1.00f, 0.60f, 0.05f), false, 0.30f, true,  2.4f, 450000 },   // RwEdgeAmber
			{ FLinearColor(1.00f, 0.95f, 0.84f), true,  0.26f, false, 0.f,  300000 },   // CentreWhite
			{ FLinearColor(1.00f, 0.045f, 0.02f), true, 0.26f, false, 0.f,  300000 },   // CentreRed
			{ FLinearColor(0.03f, 1.00f, 0.26f), false, 0.32f, true,  2.8f, 450000 },   // ThresholdGreen
			{ FLinearColor(1.00f, 0.045f, 0.02f), false, 0.32f, true, 2.8f, 450000 },   // EndRed
			{ FLinearColor(1.00f, 0.95f, 0.84f), false, 0.30f, true,  2.6f, 450000 },   // ApproachWhite
			{ FLinearColor(1.00f, 0.045f, 0.02f), false, 0.30f, true, 2.6f, 450000 },   // ApproachRed
			{ FLinearColor(0.03f, 1.00f, 0.26f), true,  0.22f, false, 0.f,  200000 },   // TaxiCentreGreen
			{ FLinearColor(0.06f, 0.22f, 1.00f), true,  0.20f, false, 0.f,  200000 },   // TaxiEdgeBlue
			{ FLinearColor(1.00f, 0.82f, 0.55f), false, 0.55f, true,  7.0f, 700000 },   // PoleLamp
		};
		return Table[static_cast<int32>(C)];
	}

	FVector ToUe(float XEast, float YUp, float ZSouth) { return FVector(XEast * 100.0, ZSouth * 100.0, YUp * 100.0); }

	float Smooth(float A, float B, float X)
	{
		const float T = FMath::Clamp((X - A) / (B - A), 0.f, 1.f);
		return T * T * (3.f - 2.f * T);
	}
}

ADfAirfieldLights::ADfAirfieldLights()
{
	PrimaryActorTick.bCanEverTick = true;
	PrimaryActorTick.TickInterval = 0.2f;
	Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	SetRootComponent(Root);
}

UInstancedStaticMeshComponent* ADfAirfieldLights::MakeIsm(UStaticMesh* Mesh, UMaterialInterface* Material, int32 EndCullCm)
{
	UInstancedStaticMeshComponent* C = NewObject<UInstancedStaticMeshComponent>(this);
	if (!C) { return nullptr; }
	C->SetStaticMesh(Mesh);
	C->SetMobility(EComponentMobility::Movable);
	C->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	C->SetGenerateOverlapEvents(false);
	C->SetCastShadow(false);
	C->bAffectDynamicIndirectLighting = false;
	C->bAffectDistanceFieldLighting = false;
	C->bReceivesDecals = false;
	C->SetCanEverAffectNavigation(false);
	if (Material) { C->SetMaterial(0, Material); }
	if (EndCullCm > 0) { C->SetCullDistances(0, EndCullCm); }
	C->RegisterComponent();
	C->AttachToComponent(Root, FAttachmentTransformRules::KeepRelativeTransform);
	return C;
}

void ADfAirfieldLights::ClearLights()
{
	for (UInstancedStaticMeshComponent* C : LightIsms) { if (C) { C->DestroyComponent(); } }
	for (UInstancedStaticMeshComponent* C : PoleIsms) { if (C) { C->DestroyComponent(); } }
	for (UStaticMeshComponent* C : PapiComps) { if (C) { C->DestroyComponent(); } }
	for (USpotLightComponent* C : FloodSpots) { if (C) { C->DestroyComponent(); } }
	LightIsms.Reset(); PoleIsms.Reset(); BulbMids.Reset(); HaloMids.Reset(); PapiComps.Reset(); FloodSpots.Reset(); SpotPole.Reset(); PapiIsWhite.Reset();
	PapiRedMid = nullptr; PapiWhiteMid = nullptr;
	Layout = dfl::AirfieldLayout();
	TotalInstances = 0; bBuilt = false; Night = -1.f;
}

void ADfAirfieldLights::BuildFromAirport(const dfl::AirportDef& Airport)
{
	ClearLights();
	UStaticMesh* Sphere = LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Sphere.Sphere"));
	UStaticMesh* Cube = LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cube.Cube"));
	UStaticMesh* Cylinder = LoadObject<UStaticMesh>(nullptr, TEXT("/Engine/BasicShapes/Cylinder.Cylinder"));
	UMaterialInterface* BulbMat = DfMaterialFactory::GetLightBulbMaterial();
	UMaterialInterface* HaloMat = DfMaterialFactory::GetLightHaloMaterial();
	if (!Sphere || !Cube) { UE_LOG(LogDfl, Warning, TEXT("AirfieldLights: engine basic shapes missing, no light geometry.")); return; }
	if (!BulbMat || !HaloMat)
	{
		UE_LOG(LogDfl, Warning, TEXT("AirfieldLights: emissive materials are only built in editor builds; packaged builds need pre-made materials (see INTEGRATION_gfx_aircraft.md). Lights will look grey."));
	}

	dfl::build_airfield_layout(Airport, Layout);

	// transforms per light class
	TArray<FTransform> Bulb[dfl::kAirLightClassCount];
	TArray<FTransform> Halo[dfl::kAirLightClassCount];
	for (const dfl::AirLight& L : Layout.lights)
	{
		const int32 K = static_cast<int32>(L.cls);
		const FDfLightStyle& St = StyleFor(L.cls);
		const FVector Loc = ToUe(L.x, L.y, L.z);
		const FVector Scale = St.bFlat ? FVector(St.BulbScale, St.BulbScale, St.BulbScale * 0.2f) : FVector(St.BulbScale);
		Bulb[K].Add(FTransform(FRotator::ZeroRotator, Loc, Scale));
		if (St.bHalo) { Halo[K].Add(FTransform(FRotator::ZeroRotator, Loc, FVector(St.HaloScale))); }
	}

	for (int32 K = 0; K < dfl::kAirLightClassCount; ++K)
	{
		const FDfLightStyle& St = StyleFor(static_cast<dfl::AirLightClass>(K));
		if (Bulb[K].Num() > 0)
		{
			UMaterialInstanceDynamic* Mid = BulbMat ? UMaterialInstanceDynamic::Create(BulbMat, this) : nullptr;
			if (Mid)
			{
				Mid->SetVectorParameterValue(TEXT("Color"), St.Color);
				Mid->SetScalarParameterValue(TEXT("Intensity"), 0.f);
				Mid->SetScalarParameterValue(TEXT("Grow"), 0.0035f);
				Mid->SetScalarParameterValue(TEXT("MaxGrow"), 14.f);
				BulbMids.Add(Mid);
			}
			if (UInstancedStaticMeshComponent* C = MakeIsm(St.bFlat ? Cube : Sphere, Mid, St.BulbCullCm))
			{
				C->AddInstances(Bulb[K], false);
				C->SetVisibility(false);
				LightIsms.Add(C);
				TotalInstances += Bulb[K].Num();
			}
		}
		if (Halo[K].Num() > 0)
		{
			UMaterialInstanceDynamic* Mid = HaloMat ? UMaterialInstanceDynamic::Create(HaloMat, this) : nullptr;
			if (Mid)
			{
				Mid->SetVectorParameterValue(TEXT("Color"), St.Color);
				Mid->SetScalarParameterValue(TEXT("Intensity"), 0.f);
				Mid->SetScalarParameterValue(TEXT("Grow"), 0.003f);
				Mid->SetScalarParameterValue(TEXT("MaxGrow"), 9.f);
				HaloMids.Add(Mid);
			}
			if (UInstancedStaticMeshComponent* C = MakeIsm(Sphere, Mid, FMath::Min(St.BulbCullCm, 300000)))
			{
				C->AddInstances(Halo[K], false);
				C->SetVisibility(false);
				LightIsms.Add(C);
				TotalInstances += Halo[K].Num();
			}
		}
	}

	// apron pole shafts (lit, visible by day too)
	if (Cylinder && !Layout.poles.empty())
	{
		TArray<FTransform> Shafts;
		for (const dfl::FloodPole& P : Layout.poles)
		{
			// the engine cylinder is 100 cm tall and 100 cm in diameter, centred
			Shafts.Add(FTransform(FRotator::ZeroRotator, ToUe(P.x, P.height * 0.5f, P.z), FVector(0.35, 0.35, P.height)));
		}
		UMaterialInterface* PoleMat = DfMaterialFactory::GetModelMaterial(false);
		UMaterialInstanceDynamic* PoleMid = PoleMat ? UMaterialInstanceDynamic::Create(PoleMat, this) : nullptr;
		if (PoleMid) { PoleMid->SetScalarParameterValue(TEXT("Roughness"), 0.55f); PoleMid->SetScalarParameterValue(TEXT("Metallic"), 0.6f); PoleMid->SetScalarParameterValue(TEXT("Emissive"), 0.f); }
		if (UInstancedStaticMeshComponent* C = MakeIsm(Cylinder, PoleMid, 900000))
		{
			C->AddInstances(Shafts, false);
			C->SetCastShadow(true);
			PoleIsms.Add(C);
		}
	}

	// PAPI: one small sphere per unit, red/white switched by the camera elevation angle
	if (BulbMat && !Layout.papi.empty())
	{
		PapiRedMid = UMaterialInstanceDynamic::Create(BulbMat, this);
		PapiWhiteMid = UMaterialInstanceDynamic::Create(BulbMat, this);
		if (PapiRedMid) { PapiRedMid->SetVectorParameterValue(TEXT("Color"), FLinearColor(1.f, 0.045f, 0.02f)); PapiRedMid->SetScalarParameterValue(TEXT("Grow"), 0.004f); PapiRedMid->SetScalarParameterValue(TEXT("MaxGrow"), 12.f); }
		if (PapiWhiteMid) { PapiWhiteMid->SetVectorParameterValue(TEXT("Color"), FLinearColor(1.f, 0.97f, 0.9f)); PapiWhiteMid->SetScalarParameterValue(TEXT("Grow"), 0.004f); PapiWhiteMid->SetScalarParameterValue(TEXT("MaxGrow"), 12.f); }
		for (const dfl::PapiUnit& U : Layout.papi)
		{
			UStaticMeshComponent* C = NewObject<UStaticMeshComponent>(this);
			if (!C) { continue; }
			C->SetStaticMesh(Sphere);
			C->SetMobility(EComponentMobility::Movable);
			C->SetCollisionEnabled(ECollisionEnabled::NoCollision);
			C->SetCastShadow(false);
			C->SetMaterial(0, PapiRedMid.Get());
			C->RegisterComponent();
			C->AttachToComponent(Root, FAttachmentTransformRules::KeepRelativeTransform);
			C->SetRelativeLocation(ToUe(U.x, U.y, U.z));
			C->SetRelativeScale3D(FVector(0.45));
			PapiComps.Add(C);
		}
		PapiIsWhite.Init(2, PapiComps.Num());
	}

	// real flood lights: a small pool moved to the nearest poles
	const int32 NumSpots = FMath::Clamp(NumFloodLights, 0, 16);
	for (int32 i = 0; i < NumSpots && !Layout.poles.empty(); ++i)
	{
		USpotLightComponent* S = NewObject<USpotLightComponent>(this);
		if (!S) { continue; }
		S->SetMobility(EComponentMobility::Movable);
#if DF_AIRFIELD_LIGHTS_CANDELAS
		S->IntensityUnits = ELightUnits::Candelas;
#endif
		S->SetCastShadows(false);
		S->SetLightColor(FLinearColor(1.f, 0.85f, 0.62f));
		S->SetAttenuationRadius(5500.f);
		S->SetInnerConeAngle(35.f);
		S->SetOuterConeAngle(70.f);
		S->SetIntensity(0.f);
		S->RegisterComponent();
		S->AttachToComponent(Root, FAttachmentTransformRules::KeepRelativeTransform);
		S->SetRelativeRotation(FRotator(-90.f, 0.f, 0.f));
		S->SetVisibility(false);
		FloodSpots.Add(S);
	}
	SpotPole.Init(-1, FloodSpots.Num());

	bBuilt = true;
	UE_LOG(LogDfl, Log, TEXT("AirfieldLights %s: %d light instances, %d PAPI units, %d flood poles, %d real spot lights"), UTF8_TO_TCHAR(Airport.icao.c_str()), TotalInstances, PapiComps.Num(), static_cast<int32>(Layout.poles.size()), FloodSpots.Num());
	ApplyNight();
}

void ADfAirfieldLights::SetNightFactor(float Night01)
{
	Night01 = FMath::Clamp(Night01, 0.f, 1.f);
	if (FMath::IsNearlyEqual(Night01, Night, 0.003f)) { return; }
	Night = Night01;
	ApplyNight();
}

void ADfAirfieldLights::ApplyNight()
{
	if (!bBuilt) { return; }
	const float On = Smooth(0.04f, 0.55f, FMath::Max(Night, 0.f));     // dusk ramp: lights come up while the sky is still bright
	const bool bShow = On > 0.01f;
	for (UInstancedStaticMeshComponent* C : LightIsms) { if (C && C->IsVisible() != bShow) { C->SetVisibility(bShow); } }
	for (UMaterialInstanceDynamic* M : BulbMids) { if (M) { M->SetScalarParameterValue(TEXT("Intensity"), BulbIntensity * On); } }
	for (UMaterialInstanceDynamic* M : HaloMids) { if (M) { M->SetScalarParameterValue(TEXT("Intensity"), HaloIntensity * On); } }
	// PAPI is lit by day as well (dimmer)
	const float PapiI = BulbIntensity * (0.25f + 0.75f * On);
	if (PapiRedMid) { PapiRedMid->SetScalarParameterValue(TEXT("Intensity"), PapiI); }
	if (PapiWhiteMid) { PapiWhiteMid->SetScalarParameterValue(TEXT("Intensity"), PapiI); }
	ApplySpots();
}

void ADfAirfieldLights::ApplySpots()
{
	const float On = Smooth(0.04f, 0.55f, FMath::Max(Night, 0.f));
	const bool bShow = On > 0.01f;
	for (int32 i = 0; i < FloodSpots.Num(); ++i)
	{
		USpotLightComponent* S = FloodSpots[i];
		if (!S) { continue; }
		const bool bOn = bShow && SpotPole.IsValidIndex(i) && SpotPole[i] >= 0;
		if (S->IsVisible() != bOn) { S->SetVisibility(bOn); }
		if (bOn) { S->SetIntensity(FloodIntensityCd * On); }
	}
}

void ADfAirfieldLights::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	if (bBuilt) { UpdateNearLights(); }
}

void ADfAirfieldLights::UpdateNearLights()
{
	UWorld* World = GetWorld();
	APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	if (!PC) { return; }
	FVector CamLoc; FRotator CamRot;
	PC->GetPlayerViewPoint(CamLoc, CamRot);

	// PAPI colours from the eye elevation angle (Rust frame: x east, y up, z south)
	const float Ex = static_cast<float>(CamLoc.X * 0.01), Ey = static_cast<float>(CamLoc.Z * 0.01), Ez = static_cast<float>(CamLoc.Y * 0.01);
	for (int32 i = 0; i < PapiComps.Num() && i < static_cast<int32>(Layout.papi.size()); ++i)
	{
		const dfl::PapiUnit& U = Layout.papi[static_cast<size_t>(i)];
		const float Dx = Ex - U.base_x, Dz = Ez - U.base_z;
		if (Dx * Dx + Dz * Dz > 9000.f * 9000.f) { continue; }
		const uint8 White = dfl::papi_unit_white(U, dfl::papi_view_angle_deg(U, Ex, Ey, Ez)) ? 1 : 0;
		if (PapiIsWhite[i] == White) { continue; }
		PapiIsWhite[i] = White;
		if (PapiComps[i]) { PapiComps[i]->SetMaterial(0, White ? PapiWhiteMid.Get() : PapiRedMid.Get()); }
	}

	// real flood lights on the nearest poles
	if (FloodSpots.Num() == 0 || Night < 0.04f) { return; }
	const float MaxD2 = FloodRadiusM * FloodRadiusM;
	TArray<TPair<float, int32>> Near;
	for (int32 p = 0; p < static_cast<int32>(Layout.poles.size()); ++p)
	{
		const dfl::FloodPole& P = Layout.poles[static_cast<size_t>(p)];
		const float Dx = Ex - P.x, Dz = Ez - P.z;
		const float D2 = Dx * Dx + Dz * Dz;
		if (D2 < MaxD2) { Near.Add(TPair<float, int32>(D2, p)); }
	}
	Near.Sort([](const TPair<float, int32>& A, const TPair<float, int32>& B) { return A.Key < B.Key; });
	const int32 Want = FMath::Min(Near.Num(), FloodSpots.Num());
	TArray<int32> Chosen;
	for (int32 i = 0; i < Want; ++i) { Chosen.Add(Near[i].Value); }
	// keep slots whose pole is still chosen, free the others, then give free slots to new poles
	TArray<uint8> Taken;
	Taken.Init(0, Chosen.Num());
	for (int32 s = 0; s < SpotPole.Num(); ++s)
	{
		const int32 At = Chosen.Find(SpotPole[s]);
		if (SpotPole[s] >= 0 && At != INDEX_NONE) { Taken[At] = 1; } else { SpotPole[s] = -1; }
	}
	for (int32 c = 0; c < Chosen.Num(); ++c)
	{
		if (Taken[c]) { continue; }
		for (int32 s = 0; s < SpotPole.Num(); ++s)
		{
			if (SpotPole[s] >= 0) { continue; }
			SpotPole[s] = Chosen[c];
			const dfl::FloodPole& P = Layout.poles[static_cast<size_t>(Chosen[c])];
			if (FloodSpots[s]) { FloodSpots[s]->SetRelativeLocation(ToUe(P.x, P.height - 0.5f, P.z)); }
			break;
		}
	}
	ApplySpots();
}
