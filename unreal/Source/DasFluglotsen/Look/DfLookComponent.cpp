#include "Look/DfLookComponent.h"
#include "Look/DfLookMath.h"
#include "Look/DfLookMaterials.h"
#include "Look/DfMaterialLibrary.h"
#include "DasFluglotsen.h"
#include "World/DfEnvironmentActor.h"

#include "Components/DirectionalLightComponent.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Components/VolumetricCloudComponent.h"
#include "Camera/PlayerCameraManager.h"
#include "Engine/Engine.h"
#include "EngineUtils.h"
#include "Engine/PostProcessVolume.h"
#include "Engine/StaticMesh.h"
#include "Engine/World.h"
#include "HAL/IConsoleManager.h"
#include "Kismet/GameplayStatics.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Materials/MaterialInterface.h"
#include "Materials/MaterialParameterCollection.h"
#include "Materials/MaterialParameterCollectionInstance.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Dom/JsonObject.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"
#include "UObject/UnrealType.h"

// Compile-time switches for post-process fields whose names changed between 5.x versions. If the build reports an
// unknown member in ApplyPostProcessStatic/Dynamic, set the matching switch to 0 (see INTEGRATION_look.md "risks").
#ifndef DF_LOOK_PP_EXPOSURE_RANGE
#define DF_LOOK_PP_EXPOSURE_RANGE 1   // AutoExposureMinBrightness / MaxBrightness
#endif
#ifndef DF_LOOK_PP_LOCAL_EXPOSURE
#define DF_LOOK_PP_LOCAL_EXPOSURE 1   // LocalExposureHighlightContrastScale / ShadowContrastScale / DetailStrength
#endif
#ifndef DF_LOOK_PP_LUMEN_EXTRA
#define DF_LOOK_PP_LUMEN_EXTRA 1      // LumenSceneDetail / LumenSceneViewDistance
#endif
#ifndef DF_LOOK_PP_FILM_GRAIN
#define DF_LOOK_PP_FILM_GRAIN 0       // FilmGrainIntensity (5.3+)
#endif
#ifndef DF_LOOK_FOG_LUMINANCE
#define DF_LOOK_FOG_LUMINANCE 1       // UExponentialHeightFogComponent::FogInscatteringLuminance
#endif

namespace
{
	const TCHAR* GMpcPath = TEXT("/Game/Look/MPC_DfLook.MPC_DfLook");

	bool SetCVarNumber(const FString& Name, float V)
	{
		IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(*Name);
		if (!Var)
		{
			static TSet<FString> Warned;
			if (!Warned.Contains(Name)) { Warned.Add(Name); UE_LOG(LogDfl, Warning, TEXT("Look: console variable %s does not exist in this engine version (skipped)"), *Name); }
			return false;
		}
		if (V == FMath::RoundToFloat(V)) { Var->Set(static_cast<int32>(V), ECVF_SetByCode); }
		else { Var->Set(V, ECVF_SetByCode); }
		return true;
	}

	FVector ToUeDir(float East, float Up, float South) { return FVector(East, South, Up); }   // Rust (e,u,s) -> UE (x east, y south, z up)
}

UDfLookComponent::UDfLookComponent()
{
	PrimaryComponentTick.bCanEverTick = true;
	PrimaryComponentTick.bStartWithTickEnabled = true;
	PrimaryComponentTick.TickGroup = TG_PostUpdateWork;   // after the environment actor moved the sun
	Rng.Initialize(0x5eed1234);
}

// ----------------------------------------------------------------------------------------------- lifecycle
void UDfLookComponent::BeginPlay()
{
	Super::BeginPlay();
	Mpc = LoadObject<UMaterialParameterCollection>(nullptr, GMpcPath, nullptr, LOAD_NoWarn | LOAD_Quiet);
	if (!Mpc) { UE_LOG(LogDfl, Log, TEXT("Look: optional %s not found: weather/night values drive the runtime-generated materials directly (UDfMaterialLibrary::SetEnvironment)."), GMpcPath); }
	ApplyTuningFile();
	AcquireEnvironment();
	if (bManagePostProcess) { EnsurePostProcessVolume(); }
	ApplyQuality();
	EnsureMoon();
	EnsureStarDome();
	EnsurePrecipitation();
	bSnapNext = true;
	EnvAccum = 1.f;
	UE_LOG(LogDfl, Log, TEXT("Look: started (quality %s, weather %d, env actor %s)"), UTF8_TO_TCHAR(dflook::quality_name(static_cast<dflook::Quality>(Quality))), static_cast<int32>(Weather), Env.IsValid() ? TEXT("found") : TEXT("NOT found"));
}

void UDfLookComponent::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
	if (PostVolume) { PostVolume->Destroy(); PostVolume = nullptr; }
	if (Moon) { Moon->DestroyComponent(); Moon = nullptr; }
	if (StarDome) { StarDome->DestroyComponent(); StarDome = nullptr; }
	for (UStaticMeshComponent* C : RainLayers) { if (C) { C->DestroyComponent(); } }
	for (UStaticMeshComponent* C : SnowLayers) { if (C) { C->DestroyComponent(); } }
	RainLayers.Empty(); SnowLayers.Empty();
	Super::EndPlay(EndPlayReason);
}

void UDfLookComponent::AcquireEnvironment()
{
	UWorld* World = GetWorld();
	if (!World) { return; }
	if (!Env.IsValid())
	{
		for (TActorIterator<ADfEnvironmentActor> It(World); It; ++It) { Env = *It; break; }
	}
	if (Env.IsValid())
	{
		if (!Sun.IsValid()) { Sun = Env->FindComponentByClass<UDirectionalLightComponent>(); }
		if (!Sky.IsValid()) { Sky = Env->FindComponentByClass<USkyLightComponent>(); }
		if (!Fog.IsValid()) { Fog = Env->FindComponentByClass<UExponentialHeightFogComponent>(); }
		if (!Clouds.IsValid()) { Clouds = Env->FindComponentByClass<UVolumetricCloudComponent>(); }
	}
}

// ----------------------------------------------------------------------------------------------- inputs
void UDfLookComponent::SetWeather(EDfLookWeather NewWeather, bool bInstant)
{
	Weather = NewWeather;
	if (bInstant) { bSnapNext = true; }
	EnvAccum = 1.f;   // refresh on the next tick
}

void UDfLookComponent::SetWeatherIndex(int32 Index, bool bInstant)
{
	SetWeather(static_cast<EDfLookWeather>(FMath::Clamp(Index, 0, 6)), bInstant);
}

void UDfLookComponent::SetQuality(EDfLookQuality NewQuality)
{
	Quality = NewQuality;
	ApplyQuality();
}

void UDfLookComponent::SetWind(float FromDeg, float Knots)
{
	WindFromDeg = FromDeg;
	WindKnots = Knots;
}

// ----------------------------------------------------------------------------------------------- tuning file
void UDfLookComponent::ApplyTuningFile()
{
	const FString Path = FPaths::ProjectContentDir() / TEXT("Look/look_tuning.json");
	FString Text;
	if (!FFileHelper::LoadFileToString(Text, *Path)) { return; }
	TSharedPtr<FJsonObject> Root;
	TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(Text);
	if (!FJsonSerializer::Deserialize(Reader, Root) || !Root.IsValid())
	{
		UE_LOG(LogDfl, Warning, TEXT("Look: %s is not valid JSON, ignored"), *Path);
		return;
	}
	const TSharedPtr<FJsonObject>* LookObj = nullptr;
	if (Root->TryGetObjectField(TEXT("look"), LookObj) && LookObj)
	{
		for (const TPair<FString, TSharedPtr<FJsonValue>>& Pair : (*LookObj)->Values)
		{
			FProperty* P = GetClass()->FindPropertyByName(FName(*Pair.Key));
			if (!P || !Pair.Value.IsValid()) { UE_LOG(LogDfl, Warning, TEXT("Look: tuning key '%s' is not a property"), *Pair.Key); continue; }
			if (FFloatProperty* F = CastField<FFloatProperty>(P)) { F->SetPropertyValue_InContainer(this, static_cast<float>(Pair.Value->AsNumber())); }
			else if (FBoolProperty* B = CastField<FBoolProperty>(P)) { B->SetPropertyValue_InContainer(this, Pair.Value->AsBool()); }
			else { UE_LOG(LogDfl, Warning, TEXT("Look: tuning key '%s' must be a float or bool property"), *Pair.Key); }
		}
	}
}

// ----------------------------------------------------------------------------------------------- quality
void UDfLookComponent::ApplyQuality()
{
	const int32 Q = FMath::Clamp(static_cast<int32>(Quality), 0, 3);
	if (bManageQualityCVars)
	{
		int32 N = 0;
		const dflook::CVarEntry* T = dflook::quality_cvars(N);
		for (int32 Pass = 0; Pass < 2; ++Pass)   // sg.* groups first, explicit r.* afterwards (they win)
		{
			for (int32 i = 0; i < N; ++i)
			{
				const bool bGroup = FCStringAnsi::Strnicmp(T[i].name, "sg.", 3) == 0;
				if (bGroup == (Pass == 0)) { SetCVarNumber(UTF8_TO_TCHAR(T[i].name), T[i].value[Q]); }
			}
		}
		// optional per-profile overrides from Content/Look/look_tuning.json
		FString Text;
		if (FFileHelper::LoadFileToString(Text, *(FPaths::ProjectContentDir() / TEXT("Look/look_tuning.json"))))
		{
			TSharedPtr<FJsonObject> Root;
			TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(Text);
			const TSharedPtr<FJsonObject>* CVars = nullptr;
			if (FJsonSerializer::Deserialize(Reader, Root) && Root.IsValid() && Root->TryGetObjectField(TEXT("cvars"), CVars) && CVars)
			{
				const FString Profile = UTF8_TO_TCHAR(dflook::quality_name(static_cast<dflook::Quality>(Q)));
				TArray<FString> Sections;
				Sections.Add(TEXT("all"));
				Sections.Add(Profile);
				for (const FString& Section : Sections)
				{
					const TSharedPtr<FJsonObject>* Obj = nullptr;
					if (!(*CVars)->TryGetObjectField(Section, Obj) || !Obj) { continue; }
					for (const TPair<FString, TSharedPtr<FJsonValue>>& Pair : (*Obj)->Values)
					{
						if (Pair.Value.IsValid()) { SetCVarNumber(Pair.Key, static_cast<float>(Pair.Value->AsNumber())); }
					}
				}
			}
		}
	}

	if (UWorld* World = GetWorld())
	{
		const dflook::QualityLook QL = dflook::quality_look(static_cast<dflook::Quality>(Q));
		if (Fog.IsValid()) { Fog->SetVolumetricFog(QL.volumetric_fog); }
		if (Moon) { Moon->SetVisibility(bEnableMoon && QL.moon_light); }
		(void)World;
	}
	if (bManagePostProcess) { ApplyPostProcessStatic(); }
	EnsurePrecipitation();
	UE_LOG(LogDfl, Log, TEXT("Look: quality profile %s applied"), UTF8_TO_TCHAR(dflook::quality_name(static_cast<dflook::Quality>(Q))));
}

// ----------------------------------------------------------------------------------------------- post process
void UDfLookComponent::EnsurePostProcessVolume()
{
	if (PostVolume) { return; }
	UWorld* World = GetWorld();
	if (!World) { return; }
	FActorSpawnParameters Params;
	Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
	PostVolume = World->SpawnActor<APostProcessVolume>(FVector::ZeroVector, FRotator::ZeroRotator, Params);
	if (!PostVolume) { UE_LOG(LogDfl, Warning, TEXT("Look: could not spawn the post-process volume")); return; }
	PostVolume->bUnbound = true;
	PostVolume->BlendWeight = 1.f;
	PostVolume->Priority = 10.f;
	PostVolume->bEnabled = true;
#if WITH_EDITOR
	PostVolume->SetActorLabel(TEXT("DfLookPostProcess"));
#endif
}

void UDfLookComponent::ApplyPostProcessStatic()
{
	if (!PostVolume) { return; }
	FPostProcessSettings& S = PostVolume->Settings;
	const dflook::QualityLook QL = dflook::quality_look(static_cast<dflook::Quality>(FMath::Clamp(static_cast<int32>(Quality), 0, 3)));

	// Global illumination / reflections: Lumen (matches DefaultEngine.ini), quality from the profile.
	S.bOverride_DynamicGlobalIlluminationMethod = true;
	S.DynamicGlobalIlluminationMethod = EDynamicGlobalIlluminationMethod::Lumen;
	S.bOverride_ReflectionMethod = true;
	S.ReflectionMethod = QL.lumen_reflections ? EReflectionMethod::Lumen : EReflectionMethod::ScreenSpace;
	S.bOverride_LumenSceneLightingQuality = true;  S.LumenSceneLightingQuality = QL.lumen_scene_lighting_quality;
	S.bOverride_LumenFinalGatherQuality = true;    S.LumenFinalGatherQuality = QL.lumen_final_gather_quality;
#if DF_LOOK_PP_LUMEN_EXTRA
	S.bOverride_LumenSceneDetail = true;           S.LumenSceneDetail = QL.lumen_scene_detail;
	S.bOverride_LumenSceneViewDistance = true;     S.LumenSceneViewDistance = QL.lumen_scene_view_distance_cm;
#endif

	// Bloom / vignette / AO / motion blur / fringe (F-GFX-04)
	S.bOverride_BloomIntensity = true;             S.BloomIntensity = BloomIntensity;
	S.bOverride_VignetteIntensity = true;          S.VignetteIntensity = VignetteIntensity;
	S.bOverride_AmbientOcclusionIntensity = true;  S.AmbientOcclusionIntensity = QL.ao_intensity;
	S.bOverride_AmbientOcclusionRadius = true;     S.AmbientOcclusionRadius = 160.f;   // cm; Rust SSAO radius 1.6 m
	S.bOverride_MotionBlurAmount = true;           S.MotionBlurAmount = QL.motion_blur_amount;
	S.bOverride_SceneFringeIntensity = true;       S.SceneFringeIntensity = 0.0f;

	// Auto exposure: histogram metering, 1-2 s adaptation like the Rust game (F-GFX-04)
	S.bOverride_AutoExposureMethod = true;         S.AutoExposureMethod = EAutoExposureMethod::AEM_Histogram;
	S.bOverride_AutoExposureSpeedUp = true;        S.AutoExposureSpeedUp = 3.f;
	S.bOverride_AutoExposureSpeedDown = true;      S.AutoExposureSpeedDown = 1.5f;
#if DF_LOOK_PP_EXPOSURE_RANGE
	S.bOverride_AutoExposureMinBrightness = true;  S.AutoExposureMinBrightness = ExposureMinEV;
	S.bOverride_AutoExposureMaxBrightness = true;  S.AutoExposureMaxBrightness = ExposureMaxEV;
#endif
#if DF_LOOK_PP_LOCAL_EXPOSURE
	S.bOverride_LocalExposureHighlightContrastScale = true; S.LocalExposureHighlightContrastScale = 0.8f;
	S.bOverride_LocalExposureShadowContrastScale = true;    S.LocalExposureShadowContrastScale = 0.8f;
	S.bOverride_LocalExposureDetailStrength = true;         S.LocalExposureDetailStrength = 1.0f;
#endif
#if DF_LOOK_PP_FILM_GRAIN
	S.bOverride_FilmGrainIntensity = true;         S.FilmGrainIntensity = 0.04f;
#endif

	// Filmic tone curve: a bit softer shoulder than UE default to approximate the Rust AgX look
	S.bOverride_FilmSlope = true;                  S.FilmSlope = 0.86f;
	S.bOverride_FilmToe = true;                    S.FilmToe = 0.52f;
	S.bOverride_FilmShoulder = true;               S.FilmShoulder = 0.30f;
	S.bOverride_FilmBlackClip = true;              S.FilmBlackClip = 0.0f;
	S.bOverride_FilmWhiteClip = true;              S.FilmWhiteClip = 0.04f;

	PostVolume->MarkComponentsRenderStateDirty();
}

void UDfLookComponent::ApplyPostProcessDynamic(float GoldenBand, float NightF, float ExposureBiasEV)
{
	if (!PostVolume) { return; }
	FPostProcessSettings& S = PostVolume->Settings;
	const dflook::Grade G = dflook::compute_grade(GoldenBand, NightF, static_cast<dflook::Weather>(Weather));
	const float Contrast = 1.f + (G.contrast - 0.28f);
	S.bOverride_ColorSaturation = true; S.ColorSaturation = FVector4(G.saturation, G.saturation, G.saturation, 1.0);
	S.bOverride_ColorGain = true;       S.ColorGain = FVector4(G.wb.r, G.wb.g, G.wb.b, 1.0);
	S.bOverride_ColorContrast = true;   S.ColorContrast = FVector4(Contrast, Contrast, Contrast, 1.0);
	S.bOverride_AutoExposureBias = true;
	S.AutoExposureBias = ExposureBiasEV + DayExposureBiasEV * (1.f - NightF);
}

// ----------------------------------------------------------------------------------------------- spawned scene objects
UStaticMeshComponent* UDfLookComponent::MakeShapeComponent(AActor* Owner, const TCHAR* MeshPath, UMaterialInterface* Mat)
{
	if (!Owner) { return nullptr; }
	UStaticMesh* Mesh = LoadObject<UStaticMesh>(nullptr, MeshPath);
	if (!Mesh) { UE_LOG(LogDfl, Warning, TEXT("Look: engine mesh %s not found"), MeshPath); return nullptr; }
	UStaticMeshComponent* C = NewObject<UStaticMeshComponent>(Owner);
	C->SetStaticMesh(Mesh);
	C->SetMobility(EComponentMobility::Movable);
	C->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	C->SetGenerateOverlapEvents(false);
	C->SetCastShadow(false);
	C->bAffectDynamicIndirectLighting = false;
	C->bAffectDistanceFieldLighting = false;
	C->bReceivesDecals = false;
	C->SetCanEverAffectNavigation(false);
	if (Mat) { C->SetMaterial(0, Mat); }
	C->RegisterComponent();
	return C;
}

void UDfLookComponent::EnsureMoon()
{
	if (Moon || !bEnableMoon) { return; }
	AActor* Owner = GetOwner();
	if (!Owner) { return; }
	Moon = NewObject<UDirectionalLightComponent>(Owner, TEXT("DfMoon"));
	Moon->SetMobility(EComponentMobility::Movable);
	Moon->SetIntensity(0.f);
	Moon->SetLightColor(FLinearColor(0.62f, 0.72f, 1.0f), false);
	// Rust night fallback light direction (0.45, 0.55, 0.45) in (east, up, south)
	Moon->SetWorldRotation((-ToUeDir(0.45f, 0.55f, 0.45f)).GetSafeNormal().Rotation());
	Moon->RegisterComponent();
	// NOTE: like every directional light it defaults to atmosphere-sun slot 0; the engine uses the brightest one, so the moon
	// takes over the sky at night and the sun by day. Nothing to configure.
}

void UDfLookComponent::EnsureStarDome()
{
	if (StarDome || !bEnableStars) { return; }
	UMaterialInterface* Mat = DfLook::LoadMaterial(TEXT("M_DfStars"));
	if (!Mat)
	{
		UDfMaterialLibrary* Lib = UDfMaterialLibrary::Get();
		Mat = Lib ? Lib->GetStarMaterial() : nullptr;
	}
	if (!Mat) { return; }
	StarDome = MakeShapeComponent(GetOwner(), TEXT("/Engine/BasicShapes/Sphere.Sphere"), Mat);
	if (StarDome)
	{
		StarDome->SetWorldScale3D(FVector(40000.0));   // radius 50 uu * 40000 = 20 km, far outside the scene
		StarDome->SetVisibility(false);
	}
}

void UDfLookComponent::EnsurePrecipitation()
{
	if (!bEnablePrecipitation) { return; }
	const int32 Want = dflook::quality_look(static_cast<dflook::Quality>(FMath::Clamp(static_cast<int32>(Quality), 0, 3))).rain_layers;
	static const float Radii[3] = { 600.f, 1600.f, 4000.f };   // cm
	static const TCHAR* RainMi[3] = { TEXT("MI_DfRain_0"), TEXT("MI_DfRain_1"), TEXT("MI_DfRain_2") };
	static const TCHAR* SnowMi[3] = { TEXT("MI_DfSnow_0"), TEXT("MI_DfSnow_1"), TEXT("MI_DfSnow_2") };
	for (int32 Kind = 0; Kind < 2; ++Kind)
	{
		TArray<TObjectPtr<UStaticMeshComponent>>& Layers = Kind == 0 ? RainLayers : SnowLayers;
		while (Layers.Num() < Want)
		{
			const int32 i = Layers.Num();
			UMaterialInterface* Mat = DfLook::LoadMaterial(Kind == 0 ? RainMi[i] : SnowMi[i]);
			if (!Mat) { break; }
			UStaticMeshComponent* C = MakeShapeComponent(GetOwner(), TEXT("/Engine/BasicShapes/Cylinder.Cylinder"), Mat);
			if (!C) { break; }
			// the engine cylinder is 100 x 100 x 100 uu: radius 50, height 100.  Height 40 m, radius from the table.
			C->SetWorldScale3D(FVector(Radii[i] / 50.f, Radii[i] / 50.f, 40.f));
			C->SetVisibility(false);
			Layers.Add(C);
		}
		for (int32 i = Layers.Num() - 1; i >= Want; --i) { if (Layers[i]) { Layers[i]->DestroyComponent(); } Layers.RemoveAt(i); }
	}
}

// ----------------------------------------------------------------------------------------------- MPC + camera
void UDfLookComponent::SetMpc(const TCHAR* Name, float Value)
{
	UWorld* World = GetWorld();
	if (!Mpc || !World) { return; }
	if (UMaterialParameterCollectionInstance* Inst = World->GetParameterCollectionInstance(Mpc))
	{
		Inst->SetScalarParameterValue(FName(Name), Value);
	}
}

bool UDfLookComponent::GetCameraLocation(FVector& Out) const
{
	if (APlayerCameraManager* Cam = UGameplayStatics::GetPlayerCameraManager(GetWorld(), 0)) { Out = Cam->GetCameraLocation(); return true; }
	return false;
}

void UDfLookComponent::UpdateCameraAttached()
{
	FVector Cam;
	if (!GetCameraLocation(Cam)) { return; }
	if (StarDome && StarDome->IsVisible()) { StarDome->SetWorldLocation(Cam); }
	const bool bShow = Shelter < 0.99f;
	for (UStaticMeshComponent* C : RainLayers) { if (C) { C->SetVisibility(bShow && CurRain > 0.01f); if (C->IsVisible()) { C->SetWorldLocation(Cam); } } }
	for (UStaticMeshComponent* C : SnowLayers) { if (C) { C->SetVisibility(bShow && CurSnowI > 0.01f); if (C->IsVisible()) { C->SetWorldLocation(Cam); } } }
}

// ----------------------------------------------------------------------------------------------- environment
void UDfLookComponent::UpdateEnvironment(float Dt)
{
	const dflook::Weather W = static_cast<dflook::Weather>(Weather);
	const dflook::Lighting L = dflook::compute_lighting(Hour, W, bPowerOutage);
	const dflook::UeLightParams P = dflook::map_to_unreal(L, ClearSunLux, MoonLux, TwilightExtend, NightExposureEV);
	const dflook::FogRow Row = dflook::fog_row(W);
	const dflook::CloudSlab Slab = dflook::cloud_slab(W);
	NightFactor = L.night_factor;

	const float Alpha = bSnapNext ? 1.f : 1.f - FMath::Exp(-Dt / FMath::Max(TransitionSeconds, 0.05f));
	auto Ease = [Alpha](float& Cur, float Target) { Cur += (Target - Cur) * Alpha; };

	// ---- smoothed targets ----
	Ease(CurSunLux, P.sun_lux);
	Ease(CurMoonLux, P.moon_lux);
	Ease(CurSkyScale, P.sky_scale);
	Ease(CurSourceAngle, P.source_angle_deg);

	const bool bRainy = (W == dflook::Weather::Rain || W == dflook::Weather::Thunderstorm);
	const float Knots = WindKnots >= 0.f ? WindKnots : dflook::wind_kts(W);
	Ease(CurRain, bRainy ? 1.f : 0.f);
	Ease(CurSnowI, W == dflook::Weather::Snow ? 1.f : 0.f);
	Ease(CurOvercast, dflook::clamp01((Slab.cover - 0.3f) / 0.7f));
	Ease(CurChop, FMath::Clamp(Knots / 26.f + (bRainy ? 0.2f : 0.f), 0.1f, 1.f));
	Ease(CurFogDensity, FMath::Max(Row.density_per_m * 10.f * FogDensityScale, MinFogDensity));   // UE FogDensity = per-metre extinction * 1000 / 100 (see README)
	const float Falloff = (W == dflook::Weather::Fog) ? 0.05f : (bRainy ? 0.10f : 0.15f);
	Ease(CurFogFalloff, Falloff);
	const dflook::Rgbf FogC = dflook::fog_color_night(Row.rgb, L.night_factor);
	Ease(CurFogRgb.R, FogC.r); Ease(CurFogRgb.G, FogC.g); Ease(CurFogRgb.B, FogC.b);
	Ease(CurCloudBaseKm, Slab.base_m * 0.001f);
	Ease(CurCloudHeightKm, Slab.thick_m * 0.001f);

	// wetness / snow cover accumulate slowly (instant on SetWeather(..., true))
	const float WetT = Row.wet;
	if (bSnapNext) { CurWet = WetT; CurSnowCover = (W == dflook::Weather::Snow) ? 1.f : 0.f; }
	else
	{
		CurWet += (WetT - CurWet) * FMath::Min(1.f, Dt * (WetT > CurWet ? 0.12f : 0.015f));
		const float SnowT = (W == dflook::Weather::Snow) ? 1.f : 0.f;
		CurSnowCover += (SnowT - CurSnowCover) * FMath::Min(1.f, Dt * (SnowT > CurSnowCover ? 0.02f : 0.01f));
	}

	// ---- apply to the environment actor's components ----
	if (bManageEnvironment)
	{
		AcquireEnvironment();
		if (UDirectionalLightComponent* S = Sun.Get())
		{
			S->SetIntensity(CurSunLux);
			S->SetLightColor(FLinearColor::White, false);
			if (!FMath::IsNearlyEqual(S->LightSourceAngle, CurSourceAngle, 0.05f)) { S->LightSourceAngle = CurSourceAngle; S->MarkRenderStateDirty(); }
		}
		if (Moon)
		{
			Moon->SetIntensity(CurMoonLux);
			Moon->SetVisibility(bEnableMoon && CurMoonLux > 0.001f);
		}
		CurSkyIntensity = SkyLightScale * CurSkyScale;
		if (USkyLightComponent* K = Sky.Get()) { K->SetIntensity(CurSkyIntensity * (1.f + CurFlash * 6.f)); }
		if (UExponentialHeightFogComponent* F = Fog.Get())
		{
			F->SetFogDensity(CurFogDensity);
			F->SetFogHeightFalloff(CurFogFalloff);
#if DF_LOOK_FOG_LUMINANCE
			const float Glow = FogLuminanceScale * (0.15f + 0.85f * L.day_t) * L.wm.amb_dim;
			F->FogInscatteringLuminance = FLinearColor(CurFogRgb.R * Glow, CurFogRgb.G * Glow, CurFogRgb.B * Glow);
			F->MarkRenderStateDirty();
#endif
		}
		if (UVolumetricCloudComponent* C = Clouds.Get())
		{
			C->SetLayerBottomAltitude(CurCloudBaseKm);
			C->SetLayerHeight(CurCloudHeightKm);
		}
	}

	// ---- stars / moon sky ----
	if (StarDome) { StarDome->SetVisibility(bEnableStars && L.night_factor > 0.02f); }

	// ---- shared material parameters ----
	SetMpc(TEXT("Wetness"), CurWet);
	SetMpc(TEXT("RainIntensity"), CurRain);
	SetMpc(TEXT("SnowIntensity"), CurSnowI);
	SetMpc(TEXT("SnowCover"), CurSnowCover);
	SetMpc(TEXT("WaterChop"), CurChop);
	SetMpc(TEXT("NightFactor"), L.night_factor);
	SetMpc(TEXT("Overcast"), CurOvercast);
	SetMpc(TEXT("AuroraStrength"), dflook::aurora_strength(L.night_factor, Latitude));
	SetMpc(TEXT("BuildingLit"), FMath::Clamp(L.night_factor * 0.55f + (1.f - L.wm.amb_dim) * 0.1f + (L.wm.sun_dim < 0.3f ? 0.1f : 0.f), 0.f, 0.65f));
	SetMpc(TEXT("Shelter"), Shelter);
	const float Rad = FMath::DegreesToRadians(WindFromDeg + 180.f);   // direction the air moves toward
	const float Slant = Knots / 26.f;
	SetMpc(TEXT("WindX"), FMath::Sin(Rad) * Slant);
	SetMpc(TEXT("WindY"), -FMath::Cos(Rad) * Slant);                  // UE +Y = south
	SetMpc(TEXT("WindDir"), WindFromDeg);
	SetMpc(TEXT("AmbientLuma"), dflook::clamp01(0.12f + 0.88f * L.day_t * L.wm.amb_dim));

	// ---- runtime-generated materials (windows at night, wet / snowy surfaces) ----
	const float BuildingLitNow = FMath::Clamp(L.night_factor * 0.55f + (1.f - L.wm.amb_dim) * 0.1f + (L.wm.sun_dim < 0.3f ? 0.1f : 0.f), 0.f, 0.65f);
	if (UDfMaterialLibrary* MatLib = UDfMaterialLibrary::GetIfBuilt())
	{
		MatLib->SetEnvironment(L.night_factor, CurWet, CurSnowCover, BuildingLitNow + 0.15f * L.night_factor);
	}

	// ---- post process (grade + exposure bias) ----
	if (bManagePostProcess) { ApplyPostProcessDynamic(L.sunset_band, L.night_factor, P.exposure_bias_ev); }

	if (bSummaryPending)
	{
		bSummaryPending = false;
		const FString Msg = FString::Printf(TEXT("DfLook applied: hour %.1f, weather %d, sun %.1f lux, moon %.2f lux, sky x%.2f, fog density %.4f, exposure EV %.1f..%.1f bias %.1f (+%.1f day), env actor %s, post volume %s, materials %s"),
			Hour, static_cast<int32>(Weather), CurSunLux, CurMoonLux, CurSkyIntensity, CurFogDensity, ExposureMinEV, ExposureMaxEV, P.exposure_bias_ev, DayExposureBiasEV,
			Env.IsValid() ? TEXT("yes") : TEXT("NO"), PostVolume ? TEXT("yes") : TEXT("NO"), (UDfMaterialLibrary::GetIfBuilt() && UDfMaterialLibrary::GetIfBuilt()->IsReady()) ? TEXT("runtime OK") : TEXT("fallback"));
		UE_LOG(LogDfl, Log, TEXT("%s"), *Msg);
		if (GEngine) { GEngine->AddOnScreenDebugMessage(-1, 8.f, FColor::Cyan, Msg); }
	}
	bSnapNext = false;
}

void UDfLookComponent::UpdateLightning(float Dt)
{
	if (bEnableLightning && Weather == EDfLookWeather::Thunderstorm)
	{
		NextStrike -= Dt;
		if (NextStrike <= 0.f && StrikeT < 0.f)
		{
			StrikeT = 0.f;
			StrikeStrength = Rng.FRandRange(0.5f, 1.f);
			NextStrike = Rng.FRandRange(4.f, 14.f);
			OnLightning.Broadcast(StrikeStrength);
		}
	}
	float Flash = 0.f;
	if (StrikeT >= 0.f)
	{
		Flash = StrikeStrength * dflook::lightning_envelope(StrikeT);
		StrikeT += Dt;
		if (StrikeT > 1.5f) { StrikeT = -1.f; Flash = 0.f; }
	}
	if (!FMath::IsNearlyEqual(Flash, CurFlash, 0.001f) || (Flash == 0.f && CurFlash != 0.f))
	{
		CurFlash = Flash;
		if (USkyLightComponent* K = Sky.Get()) { K->SetIntensity(CurSkyIntensity * (1.f + CurFlash * 6.f)); }
		SetMpc(TEXT("LightningFlash"), CurFlash);
	}
}

void UDfLookComponent::TickComponent(float DeltaTime, ELevelTick TickType, FActorComponentTickFunction* ThisTickFunction)
{
	Super::TickComponent(DeltaTime, TickType, ThisTickFunction);
	if (!Env.IsValid()) { AcquireEnvironment(); }
	if (bFollowEnvironmentActor && Env.IsValid()) { Hour = Env->TimeOfDayHours; }

	EnvAccum += DeltaTime;
	if (EnvAccum >= 0.1f || bSnapNext)
	{
		UpdateEnvironment(FMath::Max(EnvAccum, 0.001f));
		EnvAccum = 0.f;
	}
	UpdateLightning(DeltaTime);
	UpdateCameraAttached();
}
