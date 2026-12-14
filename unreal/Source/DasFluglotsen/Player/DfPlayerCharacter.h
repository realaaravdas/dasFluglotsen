#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Pawn.h"
#include "InputCoreTypes.h"
#include "Dfl/player_controller.h"
#include "Dfl/player_cab.h"
#include "Dfl/player_elevator.h"
#include <vector>
#include "DfPlayerCharacter.generated.h"

class UCameraComponent;
class USpotLightComponent;
class ADfTowerCab;

UENUM(BlueprintType)
enum class EDfPlayerMode : uint8 { Cab, OnFoot, Elevator, FreeFly };

/** Same order as dfl::Surface. */
UENUM(BlueprintType)
enum class EDfFootSurface : uint8 { Terrazzo, Carpet, Asphalt, Grass, Metal };

UENUM(BlueprintType)
enum class EDfPlayerSound : uint8 { Click, Pickup, ElevatorDing, Bump, Blast };

DECLARE_DYNAMIC_MULTICAST_DELEGATE_ThreeParams(FDfFootstepSignature, EDfFootSurface, Surface, float, Volume, bool, bSprint);
DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(FDfBreathSignature, float, Strength);
DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(FDfPlayerSoundSignature, EDfPlayerSound, Sound);
DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(FDfPromptSignature, const FString&, Prompt);
DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(FDfComputerSignature, bool, bOpen);
DECLARE_DYNAMIC_MULTICAST_DELEGATE_OneParam(FDfInteractSignature, const FString&, InteractableKey);
DECLARE_DYNAMIC_MULTICAST_DELEGATE_FourParams(FDfCaptionSignature, const FString&, Speaker, const FString&, Badge, const FString&, Text, float, Seconds);
/** Full result (alertness deltas, light-gun colour, ...) for the sim glue. Not Blueprint-visible. */
DECLARE_MULTICAST_DELEGATE_OneParam(FDfCabInteractNative, const dfl::CabInteractResult&);

/**
 * First-person player: cab (walk / sit / spin / interact / drone), elevator ride, on-foot walk with stamina, flashlight, free-fly debug.
 * All rules live in the plain-C++ core (dfl::CabState, dfl::PlayerController, dfl::ElevatorSim); this class is input + camera glue.
 *
 * Input is legacy: held keys are polled with APlayerController::IsInputKeyDown, edges and mouse axes use UInputComponent::BindKey/BindAxisKey.
 * Keys: WASD/arrows move, mouse look, Shift sprint (drone boost), Ctrl/C crouch (drone down), Space (drone up), E interact, Tab ATC computer,
 * B drone, F flashlight, G drop item, 1/2/3 elevator menu, Esc/Backspace cancel menu / close computer, F1 free-fly debug.
 */
UCLASS()
class DASFLUGLOTSEN_API ADfPlayerCharacter : public APawn
{
	GENERATED_BODY()
public:
	ADfPlayerCharacter();

	virtual void BeginPlay() override;
	virtual void Tick(float DeltaSeconds) override;
	virtual void SetupPlayerInputComponent(UInputComponent* PlayerInputComponent) override;

	/** Airport to load; overridden from ADfGameMode::AirportIcao when that game mode is active. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	FString Icao = TEXT("KSFO");

	/** Degrees per mouse axis unit. With the engine default axis config (0.07 per pixel) 2.5 is about 0.18 deg/pixel as in the Rust game. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Input")
	float MouseSensitivity = 2.5f;

	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl|Input")
	bool bInvertMouseY = false;

	/** Prints the interaction prompt and captions with AddOnScreenDebugMessage until the UI package draws them. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	bool bShowDebugHud = true;

	/** Reads the baked .geo (buildings, aprons, roads) for on-foot collision. */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	bool bLoadGeoCollision = true;

	/** UpgradeId::EspressoBar level (the state package owns it; push it here). */
	UPROPERTY(EditAnywhere, BlueprintReadWrite, Category = "Dfl")
	int32 EspressoLevel = 0;

	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<UCameraComponent> Camera;

	UPROPERTY(VisibleAnywhere, BlueprintReadOnly, Category = "Dfl")
	TObjectPtr<USpotLightComponent> FlashlightLight;

	// ---- events ----
	UPROPERTY(BlueprintAssignable, Category = "Dfl") FDfFootstepSignature OnFootstep;
	UPROPERTY(BlueprintAssignable, Category = "Dfl") FDfBreathSignature OnBreath;
	UPROPERTY(BlueprintAssignable, Category = "Dfl") FDfPlayerSoundSignature OnPlayerSound;
	UPROPERTY(BlueprintAssignable, Category = "Dfl") FDfPromptSignature OnPromptChanged;
	/** Fired when the ATC computer is opened (true) or closed (false): the UI package shows / hides the radar widget. */
	UPROPERTY(BlueprintAssignable, Category = "Dfl") FDfComputerSignature OnAtcComputerToggled;
	/** Fired for every successful cab interaction with the key ("coffee", "chair", "computer", "light_gun", ...). */
	UPROPERTY(BlueprintAssignable, Category = "Dfl") FDfInteractSignature OnInteractableUsed;
	UPROPERTY(BlueprintAssignable, Category = "Dfl") FDfCaptionSignature OnCaption;
	/** Fires when the security PC is used (the CCTV viewer is the UI / render package's job). */
	UPROPERTY(BlueprintAssignable, Category = "Dfl") FDfComputerSignature OnCctvToggled;
	FDfCabInteractNative OnCabInteractNative;

	// ---- state for HUD / other packages ----
	UFUNCTION(BlueprintPure, Category = "Dfl") EDfPlayerMode GetMode() const { return Mode; }
	UFUNCTION(BlueprintPure, Category = "Dfl") FString GetPrompt() const { return Prompt; }
	/** 0 clear .. 1 black (elevator arrival fade). */
	UFUNCTION(BlueprintPure, Category = "Dfl") float GetFade() const { return Fade; }
	UFUNCTION(BlueprintPure, Category = "Dfl") float GetStamina() const { return Foot.stamina; }
	UFUNCTION(BlueprintPure, Category = "Dfl") float GetFlashlightBattery() const { return Foot.battery; }
	UFUNCTION(BlueprintPure, Category = "Dfl") bool IsComputerOpen() const { return Cab.computer_open; }
	UFUNCTION(BlueprintPure, Category = "Dfl") bool IsDroneActive() const { return Cab.drone.active; }
	/** True while the player is anywhere but at the console (computer refused). */
	UFUNCTION(BlueprintPure, Category = "Dfl") bool IsAwayFromCab() const { return Mode == EDfPlayerMode::OnFoot; }

	/** The UI package sets this while a widget wants the mouse (stops mouse look). */
	UFUNCTION(BlueprintCallable, Category = "Dfl") void SetLookInputBlocked(bool bBlocked) { bLookBlocked = bBlocked; }
	UFUNCTION(BlueprintCallable, Category = "Dfl") void ToggleFreeFly();
	/** Teleports back to the console (cutscene end, menu reset). */
	UFUNCTION(BlueprintCallable, Category = "Dfl") void ReturnToCab();

	// ---- C++ access for the integrator ----
	dfl::CabState& GetCabState() { return Cab; }
	dfl::PlayerController& GetFoot() { return Foot; }
	dfl::WalkWorld& GetWalkWorld() { return WalkWorld; }
	const dfl::TowerDef& GetTower() const { return Tower; }
	/** Moving obstacles for on-foot collision (grounded aircraft via dfl::aircraft_footprint, vehicles). Rebuild each frame or at ~10 Hz. */
	void SetObstacles(const std::vector<dfl::PShape>& InObstacles) { Obstacles = InObstacles; }
	/** Player eye in core frame (listener position for the audio package). */
	dfl::Vec3 GetEyeCore() const { return LastCam.pos; }
	/** Feeds EspressoLevel / airport changes: call after switching airport. */
	void LoadAirport(const FString& InIcao);

private:
	dfl::CabState Cab;
	dfl::PlayerController Foot;
	dfl::WalkWorld WalkWorld;
	dfl::ElevatorSim Elevator;
	dfl::AirportDef Core;
	dfl::TowerDef Tower;
	std::vector<dfl::PShape> Obstacles;
	int32 TowerIdx = 0;
	dfl::Vec2 GroundDoor, GroundSpot;
	dfl::PlayerCam LastCam;

	UPROPERTY(Transient)
	TObjectPtr<ADfTowerCab> CabActor;

	EDfPlayerMode Mode = EDfPlayerMode::Cab;
	EDfPlayerMode ModeBeforeFly = EDfPlayerMode::Cab;
	bool bReady = false, bInputModeSet = false, bLookBlocked = false;
	float MouseDX = 0.f, MouseDY = 0.f, Fade = 0.f;
	FString Prompt;
	FVector FlyPos = FVector::ZeroVector;
	float FlyYaw = 0.f, FlyPitch = 0.f;

	void OnMouseX(float V) { MouseDX += V; }
	void OnMouseY(float V) { MouseDY += V; }
	void OnInteract();
	void OnToggleComputer();
	void OnDrone();
	void OnFlashlight();
	void OnDrop();
	void OnCancel();
	void OnMenu1() { MenuKey(1); }
	void OnMenu2() { MenuKey(2); }
	void OnMenu3() { MenuKey(3); }
	void MenuKey(int32 N);
	void OnFlyToggle() { ToggleFreeFly(); }

	void TickCab(float Dt, float Fwd, float Right, float YawD, float PitchD);
	void TickFoot(float Dt, float Fwd, float Right, float YawD, float PitchD);
	void TickRide(float Dt);
	void TickFreeFly(float Dt, float Fwd, float Right, float YawD, float PitchD, bool bFast, float Up);
	void FinishFrame();
	bool IsKeyDown(const FKey& Key) const;
	void UpdatePrompt();
	bool NearElevator(dfl::Level* OutLevel) const;
	void DoCabInteract(dfl::InteractableId Id);
	void OpenElevatorMenu(dfl::Level From);
	void Arrive(dfl::Level L);
	void SetPrompt(const FString& NewPrompt);
	void Say(const char* Text, float Seconds = 3.f);
	void EmitCaption(const FString& Speaker, const FString& Badge, const FString& Text, float Seconds);
	void DrainFootEvents();
	void ApplyCamera(const dfl::PlayerCam& Cam);
	void UpdateFlashlight();
	float ToHorizontalFov(float VerticalDeg) const;
	void BuildWalkWorld();
};
