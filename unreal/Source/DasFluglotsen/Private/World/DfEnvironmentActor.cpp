#include "World/DfEnvironmentActor.h"
#include "Components/DirectionalLightComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Components/VolumetricCloudComponent.h"

ADfEnvironmentActor::ADfEnvironmentActor()
{
	PrimaryActorTick.bCanEverTick = true;

	USceneComponent* Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	SetRootComponent(Root);

	Sun = CreateDefaultSubobject<UDirectionalLightComponent>(TEXT("Sun"));
	Sun->SetupAttachment(Root);
	Sun->SetMobility(EComponentMobility::Movable);
	// A directional light is the atmosphere's sun by default (index 0), so no flag needs setting here.
	Sun->Intensity = 10.f; // lux, the engine default for an atmosphere sun

	Atmosphere = CreateDefaultSubobject<USkyAtmosphereComponent>(TEXT("Atmosphere"));
	Atmosphere->SetupAttachment(Root);

	SkyLight = CreateDefaultSubobject<USkyLightComponent>(TEXT("SkyLight"));
	SkyLight->SetupAttachment(Root);
	SkyLight->SetMobility(EComponentMobility::Movable);
	SkyLight->bRealTimeCapture = true;

	Fog = CreateDefaultSubobject<UExponentialHeightFogComponent>(TEXT("Fog"));
	Fog->SetupAttachment(Root);

	Clouds = CreateDefaultSubobject<UVolumetricCloudComponent>(TEXT("Clouds"));
	Clouds->SetupAttachment(Root);
}

FVector ADfEnvironmentActor::SunDirectionForHour(float Hour)
{
	// Rust: day_angle = ((hour-6)/24)*TAU; sun_elev = sin(a)*0.90+0.17; horiz = cos(a);
	//       dir = normalize(horiz*0.86, max(sun_elev,-0.32), -0.52) in (east, up, south).
	const float A = ((Hour - 6.f) / 24.f) * 2.f * PI;
	const float Elev = FMath::Sin(A) * 0.90f + 0.17f;
	const float Horiz = FMath::Cos(A);
	const FVector Rust = FVector(Horiz * 0.86f, FMath::Max(Elev, -0.32f), -0.52f).GetSafeNormal();
	return FVector(Rust.X, Rust.Z, Rust.Y); // UE = (east, south, up)
}

void ADfEnvironmentActor::ApplySun()
{
	const FVector ToSun = SunDirectionForHour(TimeOfDayHours);
	Sun->SetWorldRotation((-ToSun).Rotation());
}

void ADfEnvironmentActor::BeginPlay()
{
	Super::BeginPlay();
	ApplySun();
	if (SkyLight) { SkyLight->RecaptureSky(); }
}

void ADfEnvironmentActor::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	if (TimeScale > 0.f)
	{
		TimeOfDayHours = FMath::Fmod(TimeOfDayHours + DeltaSeconds * (1.f / 45.f) * TimeScale, 24.f);
		ApplySun();
	}
}
