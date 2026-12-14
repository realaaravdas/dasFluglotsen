#include "Core/DfGameMode.h"
#include "DasFluglotsen.h"
#include "Core/DfFlyPawn.h"
#include "Data/DfDatabase.h"
#include "Components/DirectionalLightComponent.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Engine/StaticMeshActor.h"
#include "EngineUtils.h"
#include "Kismet/GameplayStatics.h"
#include "World/DfAirportActor.h"
#include "World/DfEnvironmentActor.h"

ADfGameMode::ADfGameMode()
{
	DefaultPawnClass = ADfFlyPawn::StaticClass();
}

void ADfGameMode::InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage)
{
	Super::InitGame(MapName, Options, ErrorMessage);

	if (UGameplayStatics::HasOption(Options, TEXT("airport"))) { AirportIcao = UGameplayStatics::ParseOption(Options, TEXT("airport")).ToUpper(); }
	if (UGameplayStatics::HasOption(Options, TEXT("hour"))) { StartHour = FCString::Atof(*UGameplayStatics::ParseOption(Options, TEXT("hour"))); }

	// Work out where the player starts (primary tower cab, looking toward the field centre).
	FDfAirport Airport;
	FVector Eye = FVector(0, 0, 3000);
	if (FDfDatabase::LoadAirport(FDfDatabase::DefaultDataDir(), AirportIcao, Airport)) { ADfAirportActor::ComputeTowerEye(Airport, Eye); }
	const FVector Look = FVector(0, 0, Eye.Z - 500.f) - Eye;
	PlayerStart = FTransform(Look.IsNearlyZero() ? FRotator::ZeroRotator : Look.Rotation(), Eye);
	UE_LOG(LogDfl, Log, TEXT("Game mode: airport %s, hour %.1f, start %s"), *AirportIcao, StartHour, *Eye.ToString());
}

void ADfGameMode::StartPlay()
{
	UWorld* World = GetWorld();
	if (World && bClearTemplateLevel)
	{
		// The default starter level ships its own sun/sky/fog and a checkerboard floor; they would fight with ours.
		TArray<AActor*> Doomed;
		for (TActorIterator<AActor> It(World); It; ++It)
		{
			AActor* A = *It;
			if (A->IsA<ADfEnvironmentActor>()) { continue; }
			// Catches plain light/sky actors and Blueprint rigs such as the starter level's "SunSky".
			if (A->FindComponentByClass<UDirectionalLightComponent>() || A->FindComponentByClass<USkyAtmosphereComponent>()
				|| A->FindComponentByClass<USkyLightComponent>() || A->FindComponentByClass<UExponentialHeightFogComponent>())
			{
				UE_LOG(LogDfl, Log, TEXT("Removing starter-level actor %s (%s)"), *A->GetName(), *A->GetClass()->GetName());
				Doomed.Add(A);
				continue;
			}
#if WITH_EDITOR
			if (Cast<AStaticMeshActor>(A) && A->GetActorLabel().Contains(TEXT("Floor"))) { Doomed.Add(A); }
#endif
		}
		for (AActor* A : Doomed) { A->Destroy(); }
		if (Doomed.Num() > 0) { UE_LOG(LogDfl, Log, TEXT("Removed %d starter-level lighting/floor actors"), Doomed.Num()); }
	}
	if (World)
	{
		TActorIterator<ADfAirportActor> It(World);
		if (!It)
		{
			ADfAirportActor* Airport = World->SpawnActor<ADfAirportActor>(FVector::ZeroVector, FRotator::ZeroRotator);
			if (Airport) { Airport->Icao = AirportIcao; }
		}
		TActorIterator<ADfEnvironmentActor> EnvIt(World);
		if (!EnvIt)
		{
			if (ADfEnvironmentActor* Env = World->SpawnActor<ADfEnvironmentActor>(FVector::ZeroVector, FRotator::ZeroRotator)) { Env->TimeOfDayHours = StartHour; }
		}
	}
	Super::StartPlay();
}

APawn* ADfGameMode::SpawnDefaultPawnFor_Implementation(AController* NewPlayer, AActor* StartSpot)
{
	return SpawnDefaultPawnAtTransform(NewPlayer, PlayerStart);
}
