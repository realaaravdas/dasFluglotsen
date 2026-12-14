#pragma once

#include "CoreMinimal.h"
#include "Components/ActorComponent.h"
#include "DfLookComponent.generated.h"

class APostProcessVolume;
class UStaticMeshComponent;
class UDirectionalLightComponent;
class USkyLightComponent;
class UExponentialHeightFogComponent;
class UVolumetricCloudComponent;
class UMaterialInstanceDynamic;
class UMaterialInterface;
class UMaterialParameterCollection;
class ADfEnvironmentActor;

/** Same order as dflook::Weather and dfl::WeatherType, so static_cast works between them. */
UENUM(BlueprintType)
enum class EDfLookWeather : uint8 { Clear, Cloudy, Rain, Fog, Snow, Thunderstorm, WindShear };

/** F-GFX-10 quality profiles. */
UENUM(BlueprintType)
enum class EDfLookQuality : uint8 { Low, Medium, High, Ultra };

DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(FDfLightningSignature, float, Strength);

/**
 * The "look" brain: global post-process volume, quality profile (console variables), time-of-day / weather driven
 * light + fog + cloud values (F-WORLD-04, F-GFX-01/02/04), night sky, rain/snow streak cylinders and lightning.
 * It finds the sun/sky light/fog/clouds of ADfEnvironmentActor by component class (no changes needed there).
 * Add it to any actor, or just place/spawn ADfLookActor.
 */
UCLASS(ClassGroup = (Dfl), meta = (BlueprintSpawnableComponent))
class DASFLUGLOTSEN_API UDfLookComponent : public UActorComponent
{
	GENERATED_BODY()
public:
	UDfLookComponent();

	// ---- inputs (call from game code) ----
	/** Clock hour 0..24. Ignored while bFollowEnvironmentActor and an ADfEnvironmentActor exists. */
	UFUNCTION(BlueprintCallable, Category = "Dfl|Look") void SetHour(float InHour) { Hour = InHour; }
	UFUNCTION(BlueprintCallable, Category = "Dfl|Look") void SetWeather(EDfLookWeather NewWeather, bool bInstant = false);
	/** Accepts static_cast<int>(dfl::WeatherType). */
	UFUNCTION(BlueprintCallable, Category = "Dfl|Look") void SetWeatherIndex(int32 Index, bool bInstant = false);
	UFUNCTION(BlueprintCallable, Category = "Dfl|Look") void SetQuality(EDfLookQuality NewQuality);
	/** 0..1: how sheltered the camera is (inside the cab glass: 1 - no rain/snow streaks, F-GFX-02). */
	UFUNCTION(BlueprintCallable, Category = "Dfl|Look") void SetShelter(float Shelter01) { Shelter = FMath::Clamp(Shelter01, 0.f, 1.f); }
	UFUNCTION(BlueprintCallable, Category = "Dfl|Look") void SetPowerOutage(bool bOutage) { bPowerOutage = bOutage; }
	/** Wind direction (compass degrees the wind blows FROM) and speed in knots. Default follows the weather table. */
	UFUNCTION(BlueprintCallable, Category = "Dfl|Look") void SetWind(float FromDeg, float Knots);
	/** Latitude of the airport, for the aurora (> 60 degrees only). */
	UFUNCTION(BlueprintCallable, Category = "Dfl|Look") void SetLatitude(float Deg) { Latitude = Deg; }
	UFUNCTION(BlueprintCallable, Category = "Dfl|Look") float GetNightFactor() const { return NightFactor; }

	/** Fired at the start of each lightning strike (Strength 0.5..1): hook thunder audio here (delay by distance yourself). */
	UPROPERTY(BlueprintAssignable, Category = "Dfl|Look") FDfLightningSignature OnLightning;

	// ---- tunables (also overridable from Content/Look/look_tuning.json -> "look": {"Name": value}) ----
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look") EDfLookQuality Quality = EDfLookQuality::High;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look") EDfLookWeather Weather = EDfLookWeather::Clear;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look") float Hour = 17.25f;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look") float Latitude = 37.6f;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look") bool bFollowEnvironmentActor = true;

	/** Lux of a clear noon sun (the env actor ships 10). Everything else scales from this. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Light") float ClearSunLux = 10.f;
	/** Lux of the night light at full night (Rust ratio moon:sun is about 1:10). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Light") float MoonLux = 1.f;
	/** Moves the Rust day window down so the sun keeps lighting the sky after the geometric sunset (0 = exact Rust window). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Light") float TwilightExtend = 0.08f;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Light") float SkyLightScale = 1.f;
	/** EV the image is darkened at full night (the Rust game keeps night about 2 stops darker than day). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Light") float NightExposureEV = 2.f;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Light") float TransitionSeconds = 6.f;
	/** Extra auto-exposure bias (EV) in full daylight: the landscape is dark (albedo 0.03-0.15) so the histogram meter under-exposes slightly at 0. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Exposure") float DayExposureBiasEV = 0.5f;
	/** Lower limit of the UE FogDensity (UE default 0.02): keeps a little ground haze on clear days so distance reads. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Fog") float MinFogDensity = 0.004f;

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Fog") float FogDensityScale = 1.f;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Fog") float FogLuminanceScale = 0.35f;

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Exposure") float ExposureMinEV = -6.f;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Exposure") float ExposureMaxEV = 14.f;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Exposure") float BloomIntensity = 0.5f;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Exposure") float VignetteIntensity = 0.35f;

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Features") bool bManagePostProcess = true;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Features") bool bManageQualityCVars = true;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Features") bool bManageEnvironment = true;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Features") bool bEnableMoon = true;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Features") bool bEnableStars = true;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Features") bool bEnablePrecipitation = true;
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Look|Features") bool bEnableLightning = true;

	/** Applies the quality profile now (cvars + post-process + feature flags). Called automatically on BeginPlay and by SetQuality. */
	UFUNCTION(BlueprintCallable, CallInEditor, Category = "Dfl|Look") void ApplyQuality();

	virtual void BeginPlay() override;
	virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;
	virtual void TickComponent(float DeltaTime, ELevelTick TickType, FActorComponentTickFunction* ThisTickFunction) override;

private:
	// runtime state
	float Shelter = 0.f;
	bool bPowerOutage = false;
	float WindFromDeg = 280.f, WindKnots = -1.f;   // < 0: use the weather table
	float NightFactor = 0.f;
	float EnvAccum = 1.f;
	bool bSnapNext = true;
	bool bSummaryPending = true;

	// smoothed outputs
	float CurSunLux = 0, CurMoonLux = 0, CurSkyScale = 1, CurSourceAngle = 0.5357f;
	float CurFogDensity = 0.0002f, CurFogFalloff = 0.15f, CurCloudBaseKm = 1.7f, CurCloudHeightKm = 1.8f;
	FLinearColor CurFogRgb = FLinearColor(0.66f, 0.8f, 0.94f);
	float CurOvercast = 0, CurRain = 0, CurSnowI = 0, CurWet = 0, CurSnowCover = 0, CurChop = 0.3f;
	float CurSkyIntensity = 1.f;

	// lightning
	FRandomStream Rng;
	float NextStrike = 6.f, StrikeT = -1.f, StrikeStrength = 0.f, CurFlash = 0.f;

	// found / spawned objects
	TWeakObjectPtr<ADfEnvironmentActor> Env;
	TWeakObjectPtr<UDirectionalLightComponent> Sun;
	TWeakObjectPtr<USkyLightComponent> Sky;
	TWeakObjectPtr<UExponentialHeightFogComponent> Fog;
	TWeakObjectPtr<UVolumetricCloudComponent> Clouds;
	UPROPERTY(Transient) TObjectPtr<APostProcessVolume> PostVolume;
	UPROPERTY(Transient) TObjectPtr<UDirectionalLightComponent> Moon;
	UPROPERTY(Transient) TObjectPtr<UStaticMeshComponent> StarDome;
	UPROPERTY(Transient) TArray<TObjectPtr<UStaticMeshComponent>> RainLayers;
	UPROPERTY(Transient) TArray<TObjectPtr<UStaticMeshComponent>> SnowLayers;
	UPROPERTY(Transient) TObjectPtr<UMaterialParameterCollection> Mpc;

	void AcquireEnvironment();
	void EnsurePostProcessVolume();
	void ApplyPostProcessStatic();
	void ApplyPostProcessDynamic(float GoldenBand, float NightF, float ExposureBiasEV);
	void EnsureMoon();
	void EnsureStarDome();
	void EnsurePrecipitation();
	void UpdateEnvironment(float Dt);
	void UpdateCameraAttached();
	void UpdateLightning(float Dt);
	void ApplyTuningFile();
	void SetMpc(const TCHAR* Name, float Value);
	bool GetCameraLocation(FVector& Out) const;
	static UStaticMeshComponent* MakeShapeComponent(AActor* Owner, const TCHAR* MeshPath, UMaterialInterface* Mat);
};
