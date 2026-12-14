#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "Dfl/types.h"
#include "Dfl/sim_api.h"
#include "Dfl/state.h"
#include "Dfl/glb_anim.h"
#include "UI/DfUiHost.h"
#include <memory>
#include <vector>
#include "DfGameMode.generated.h"

class ADfAirportActor;
class ADfAirfieldLights;
class ADfEnvironmentActor;
class ADfLookActor;
class ADfPlayerCharacter;
class UDfTrafficRenderer;

/**
 * The game. Owns the plain-C++ simulation (dfl::Simulation), the game state, the UI host, and feeds the renderer / look
 * / player every frame. See unreal/INTEGRATION_*.md for the packages this wires together.
 *
 * Launch options (URL / "Open" console command):   ?airport=KSFO   ?hour=10   ?menu=1 (start on the main menu)   ?fly=1 (free-fly camera)
 */
UCLASS()
class DASFLUGLOTSEN_API ADfGameMode : public AGameModeBase
{
	GENERATED_BODY()
public:
	ADfGameMode();

	virtual void InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage) override;
	virtual void StartPlay() override;
	virtual void Tick(float DeltaSeconds) override;
	virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;
	virtual APawn* SpawnDefaultPawnFor_Implementation(AController* NewPlayer, AActor* StartSpot) override;

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	FString AirportIcao = TEXT("KSFO");

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	float StartHour = 10.f;

	/** Starting difficulty 0..1 when playing without the menu (the menu / settings.cfg override it). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	float StartDifficulty = 0.4f;

	/** Start on the main menu instead of going straight into a free shift. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	bool bShowMainMenu = false;

	/** Use the old free-fly camera instead of the first-person tower pawn. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	bool bUseFlyPawn = false;

	/** Hill height 0..1 for the real terrain around the airport (0 = flat). Launch option ?relief=0.5 */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	float TerrainRelief = 0.f;

	/** Removes the starter level's sun, sky, sky light, fog and floor so only this game's environment is used. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	bool bClearTemplateLevel = true;

	/** Draws ground vehicles (tugs, trucks, buses ...) from the simulation. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	bool bRenderGroundVehicles = true;

	/** Switches airport/shift at runtime (what the main menu calls). */
	void StartFreeShift(const FString& Icao, float Hour, dfl::WeatherType Weather, float Difficulty);

	dfl::Simulation* GetSim() const { return Sim.get(); }
	dfl::GameState& GetState() { return State; }

	UFUNCTION() void HandlePlayerCaption(const FString& Speaker, const FString& Badge, const FString& Text, float Seconds);
	UFUNCTION() void HandleComputerToggled(bool bOpen);

private:
	// Declaration order matters: Sim is destroyed before Db (it keeps a pointer to it).
	dfl::Database Db;
	bool bDbLoaded = false;
	std::unique_ptr<dfl::Simulation> Sim;
	dfl::AirportDef SimAirport;
	dfl::GameState State;
	TSharedPtr<FDfUiHost> Ui;
	std::vector<dfl::ModelInstance> Instances;

	UPROPERTY(Transient) TObjectPtr<UDfTrafficRenderer> Traffic;
	UPROPERTY(Transient) TObjectPtr<ADfLookActor> LookActor;
	UPROPERTY(Transient) TObjectPtr<ADfEnvironmentActor> EnvActor;
	UPROPERTY(Transient) TObjectPtr<ADfAirfieldLights> AirfieldLights;

	TWeakObjectPtr<ADfPlayerCharacter> BoundPawn;
	int32 LastWeatherIdx = -1;
	bool bBooted = false;
	FTransform PlayerStart = FTransform::Identity;
	bool bPlaying = false;
	float ClockSyncAccum = 0.f;
	float SaveAccum = 0.f;

	void SetupUi();
	bool LoadSimAirport(const FString& Icao);
	void SwitchWorldAirport(const FString& Icao);
	void BuildGroundInstances();
	void PollUiKeys();
	FString SaveFilePath() const;
	FString DoSaveToDisk();
	FString DoLoadFromText(const FString& Code);
	FVector CameraLocation() const;
	ADfPlayerCharacter* GetPlayerPawn() const;
	void Boot();
	void RunDiagnostics();
	float DiagTimer = 0.f;
	bool bDiagDone = false;
	void StartSimulation(const FString& Icao, float Hour, dfl::WeatherType Weather, float Difficulty);
};
