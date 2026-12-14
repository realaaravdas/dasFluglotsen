#include "Player/DfPlayerCharacter.h"
#include "DasFluglotsen.h"
#include "Player/DfPlayerBridge.h"
#include "Player/DfTowerCab.h"
#include "Core/DfGameMode.h"
#include "Data/DfData.h"
#include "Data/DfDatabase.h"
#include "Data/DfGeo.h"
#include "Camera/CameraComponent.h"
#include "Components/SceneComponent.h"
#include "Components/SpotLightComponent.h"
#include "Components/InputComponent.h"
#include "GameFramework/PlayerController.h"
#include "InputCoreTypes.h"
#include "Engine/Engine.h"
#include "Engine/World.h"
#include <cmath>

namespace
{
	constexpr float kMaxDt = 0.1f;
	constexpr int32 kMsgPrompt = 710101;
	constexpr int32 kMsgCaption = 710102;
	constexpr int32 kMsgStatus = 710103;

	FString ToFString(const std::string& S) { return FString(UTF8_TO_TCHAR(S.c_str())); }

	dfl::Vec2 V2(const FVector2D& P) { return dfl::Vec2{ static_cast<float>(P.X), static_cast<float>(P.Y) }; }

	std::vector<dfl::Vec2> Poly(const TArray<FVector2D>& Pts)
	{
		std::vector<dfl::Vec2> Out;
		Out.reserve(Pts.Num());
		for (const FVector2D& P : Pts) { Out.push_back(V2(P)); }
		return Out;
	}
}

ADfPlayerCharacter::ADfPlayerCharacter()
{
	PrimaryActorTick.bCanEverTick = true;
	PrimaryActorTick.TickGroup = TG_PrePhysics;

	USceneComponent* Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	SetRootComponent(Root);

	Camera = CreateDefaultSubobject<UCameraComponent>(TEXT("Camera"));
	Camera->SetupAttachment(Root);
	Camera->bUsePawnControlRotation = false;
	Camera->FieldOfView = 90.f;

	FlashlightLight = CreateDefaultSubobject<USpotLightComponent>(TEXT("Flashlight"));
	FlashlightLight->SetupAttachment(Root);
	FlashlightLight->SetInnerConeAngle(8.f);
	FlashlightLight->SetOuterConeAngle(24.f);
	FlashlightLight->SetAttenuationRadius(6000.f);
	FlashlightLight->SetIntensity(8000.f);
	FlashlightLight->SetCastShadows(false);
	FlashlightLight->SetVisibility(false);

	bUseControllerRotationYaw = false;
	bUseControllerRotationPitch = false;
	bUseControllerRotationRoll = false;
}

void ADfPlayerCharacter::BeginPlay()
{
	Super::BeginPlay();
	FString Wanted = Icao;
	if (const ADfGameMode* GM = GetWorld() ? GetWorld()->GetAuthGameMode<ADfGameMode>() : nullptr)
	{
		if (!GM->AirportIcao.IsEmpty()) { Wanted = GM->AirportIcao; }
	}
	LoadAirport(Wanted);
}

void ADfPlayerCharacter::LoadAirport(const FString& InIcao)
{
	bReady = false;
	FDfAirport Airport;
	if (!FDfDatabase::LoadAirport(FDfDatabase::DefaultDataDir(), InIcao, Airport) || Airport.Towers.Num() == 0)
	{
		UE_LOG(LogDfl, Warning, TEXT("DfPlayer: airport '%s' not found or has no tower; player disabled."), *InIcao);
		return;
	}
	Icao = InIcao;
	Core = DfBridge::ToCore(Airport);
	TowerIdx = DfBridge::PrimaryTowerIndex(Airport);
	Tower = Core.towers[TowerIdx];

	// Find the cab actor or create one for this airport.
	CabActor = ADfTowerCab::Find(GetWorld());
	if (!CabActor || CabActor->Icao != InIcao)
	{
		if (CabActor)
		{
			CabActor->Icao = InIcao;
			CabActor->TowerIndex = -1;
			CabActor->Build();
		}
		else
		{
			ADfTowerCab* NewCab = GetWorld()->SpawnActorDeferred<ADfTowerCab>(ADfTowerCab::StaticClass(), FTransform::Identity, nullptr, nullptr, ESpawnActorCollisionHandlingMethod::AlwaysSpawn);
			if (NewCab)
			{
				NewCab->Icao = InIcao;
				NewCab->TowerIndex = -1;
				NewCab->FinishSpawning(FTransform::Identity); // BeginPlay builds the geometry
				CabActor = NewCab;
			}
		}
	}

	Cab = dfl::CabState();
	Cab.sync_to_airport(Core, static_cast<size_t>(TowerIdx));
	Foot = dfl::PlayerController();
	Foot.reset_items(Tower);
	Elevator.force_end();
	BuildWalkWorld();
	dfl::tower_ground_door(Tower, &GroundDoor, &GroundSpot);
	Mode = EDfPlayerMode::Cab;
	Fade = 0.f;
	Prompt.Reset();
	bReady = true;
	UE_LOG(LogDfl, Log, TEXT("DfPlayer: %s ready, tower '%s' cab %.1f m high, radius %.1f m."), *InIcao, *ToFString(Tower.name), Tower.cab_height_m, Tower.cab_radius_m);
}

void ADfPlayerCharacter::BuildWalkWorld()
{
	WalkWorld = dfl::WalkWorld();
	FDfGeoData Geo;
	const bool bGeo = bLoadGeoCollision && FDfGeoLoader::LoadGeo(Icao, Geo);
	WalkWorld.build_from_airport(Core, !bGeo);
	if (!bGeo) { return; }
	for (const FDfGeoPoly& P : Geo.Polys)
	{
		if (P.Pts.Num() < 3) { continue; }
		switch (P.Kind)
		{
		case DfGeo::PolyApron: WalkWorld.add_apron(Poly(P.Pts)); break;
		case DfGeo::PolyTerminal: WalkWorld.add_terminal_footprint(Poly(P.Pts)); break;
		case DfGeo::PolyBuilding:
		case DfGeo::PolyHangar:
			if (P.Height >= 2.5f) { WalkWorld.add_building(Poly(P.Pts), P.Height); }
			break;
		default: break;
		}
	}
	for (const FDfGeoLine& L : Geo.Lines)
	{
		if (L.Level != 0 || L.Pts.Num() < 2) { continue; }
		const bool bRoad = (L.Kind == DfGeo::LineRoadMajor || L.Kind == DfGeo::LineRoadMinor || L.Kind == DfGeo::LineService);
		if (!bRoad) { continue; }
		const bool bFast = (L.Kind != DfGeo::LineService);
		const float Half = FMath::Max(L.Width, 3.f) * 0.5f;
		for (int32 i = 0; i + 1 < L.Pts.Num(); ++i) { WalkWorld.add_road(V2(L.Pts[i]), V2(L.Pts[i + 1]), Half, bFast); }
	}
}

bool ADfPlayerCharacter::IsKeyDown(const FKey& Key) const
{
	const APlayerController* PC = Cast<APlayerController>(GetController());
	return PC && PC->IsInputKeyDown(Key);
}

void ADfPlayerCharacter::SetupPlayerInputComponent(UInputComponent* IC)
{
	Super::SetupPlayerInputComponent(IC);
	if (!IC) { return; }
	IC->BindAxisKey(EKeys::MouseX, this, &ADfPlayerCharacter::OnMouseX);
	IC->BindAxisKey(EKeys::MouseY, this, &ADfPlayerCharacter::OnMouseY);
	IC->BindKey(EKeys::E, IE_Pressed, this, &ADfPlayerCharacter::OnInteract);
	IC->BindKey(EKeys::Tab, IE_Pressed, this, &ADfPlayerCharacter::OnToggleComputer);
	IC->BindKey(EKeys::B, IE_Pressed, this, &ADfPlayerCharacter::OnDrone);
	IC->BindKey(EKeys::F, IE_Pressed, this, &ADfPlayerCharacter::OnFlashlight);
	IC->BindKey(EKeys::G, IE_Pressed, this, &ADfPlayerCharacter::OnDrop);
	IC->BindKey(EKeys::Escape, IE_Pressed, this, &ADfPlayerCharacter::OnCancel);
	IC->BindKey(EKeys::BackSpace, IE_Pressed, this, &ADfPlayerCharacter::OnCancel);
	IC->BindKey(EKeys::One, IE_Pressed, this, &ADfPlayerCharacter::OnMenu1);
	IC->BindKey(EKeys::Two, IE_Pressed, this, &ADfPlayerCharacter::OnMenu2);
	IC->BindKey(EKeys::Three, IE_Pressed, this, &ADfPlayerCharacter::OnMenu3);
	IC->BindKey(EKeys::F1, IE_Pressed, this, &ADfPlayerCharacter::OnFlyToggle);
}

void ADfPlayerCharacter::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	if (!bReady) { return; }

	APlayerController* PC = Cast<APlayerController>(GetController());
	if (PC && !bInputModeSet)
	{
		PC->SetInputMode(FInputModeGameOnly());
		PC->bShowMouseCursor = false;
		bInputModeSet = true;
	}

	const float Dt = FMath::Clamp(DeltaSeconds, 0.f, kMaxDt);

	// Held keys.
	const bool bUp = IsKeyDown(EKeys::W) || IsKeyDown(EKeys::Up);
	const bool bDown = IsKeyDown(EKeys::S) || IsKeyDown(EKeys::Down);
	const bool bLeft = IsKeyDown(EKeys::A) || IsKeyDown(EKeys::Left);
	const bool bRight = IsKeyDown(EKeys::D) || IsKeyDown(EKeys::Right);
	const float Fwd = (bUp ? 1.f : 0.f) - (bDown ? 1.f : 0.f);
	const float Right = (bRight ? 1.f : 0.f) - (bLeft ? 1.f : 0.f);

	float YawD = 0.f, PitchD = 0.f;
	if (!bLookBlocked)
	{
		YawD = MouseDX * MouseSensitivity;
		PitchD = MouseDY * MouseSensitivity * (bInvertMouseY ? -1.f : 1.f);
	}
	MouseDX = 0.f;
	MouseDY = 0.f;

	switch (Mode)
	{
	case EDfPlayerMode::Cab: TickCab(Dt, Fwd, Right, YawD, PitchD); break;
	case EDfPlayerMode::OnFoot: TickFoot(Dt, Fwd, Right, YawD, PitchD); break;
	case EDfPlayerMode::Elevator: TickRide(Dt); break;
	case EDfPlayerMode::FreeFly:
	{
		const float Up = (IsKeyDown(EKeys::SpaceBar) ? 1.f : 0.f) - ((IsKeyDown(EKeys::LeftControl) || IsKeyDown(EKeys::C)) ? 1.f : 0.f);
		TickFreeFly(Dt, Fwd, Right, YawD, PitchD, IsKeyDown(EKeys::LeftShift), Up);
		break;
	}
	}
	FinishFrame();
}

void ADfPlayerCharacter::TickCab(float Dt, float Fwd, float Right, float YawD, float PitchD)
{
	const bool bFrozen = Cab.cutscene_active || Cab.computer_open || Elevator.in_menu();
	if (bFrozen) { Fwd = 0.f; Right = 0.f; YawD = 0.f; PitchD = 0.f; }

	Cab.drone.boost = IsKeyDown(EKeys::LeftShift);
	Cab.drone.up = bFrozen ? 0.f : ((IsKeyDown(EKeys::SpaceBar) ? 1.f : 0.f) - ((IsKeyDown(EKeys::LeftControl) || IsKeyDown(EKeys::C)) ? 1.f : 0.f));
	Cab.move_player(Fwd, Right, YawD, PitchD, Tower.cab_radius_m, Dt);
	Cab.tick(Dt, Core.has_shuttle());

	const dfl::CabCamera C = Cab.camera_pose(Tower);
	LastCam.pos = C.pos;
	LastCam.look = C.look;
	LastCam.fov = C.fov;
	LastCam.roll = C.roll;

	// Mirror the cab eye into the on-foot controller so item focus (flashlight / radio at the gear station) works in the cab.
	const dfl::Vec3 Eye = Cab.eye_world(Tower);
	Foot.pos = dfl::Vec3{ Eye.x, Tower.cab_height_m, Eye.z };
	Foot.yaw_deg = Cab.yaw_deg;
	Foot.pitch_deg = Cab.pitch_deg;
	Foot.cam = LastCam;
	Fade = 0.f;
}

void ADfPlayerCharacter::TickFoot(float Dt, float Fwd, float Right, float YawD, float PitchD)
{
	dfl::PlayerInput In;
	In.fwd = Fwd;
	In.right = Right;
	In.sprint = IsKeyDown(EKeys::LeftShift);
	In.crouch = IsKeyDown(EKeys::LeftControl) || IsKeyDown(EKeys::C);
	In.yaw_delta = YawD;
	In.pitch_delta = PitchD;
	if (Elevator.in_menu())
	{
		In.fwd = 0.f; In.right = 0.f;
		Foot.step_look_only(In, Dt);
	}
	else
	{
		Foot.step(In, Dt, WalkWorld, &Obstacles);
	}
	LastCam = Foot.cam;
	Fade = Foot.fade;
}

void ADfPlayerCharacter::TickRide(float Dt)
{
	const dfl::ElevatorFrame F = Elevator.step(Dt, Tower);
	if (F.moving)
	{
		LastCam.pos = F.eye;
		LastCam.look = F.look;
		LastCam.fov = F.fov;
		LastCam.roll = 0.f;
	}
	Fade = F.fade;
	if (F.ding) { OnPlayerSound.Broadcast(EDfPlayerSound::ElevatorDing); }
	if (F.arrived) { Arrive(F.arrive_level); }
}

void ADfPlayerCharacter::TickFreeFly(float Dt, float Fwd, float Right, float YawD, float PitchD, bool bFast, float Up)
{
	FlyYaw += YawD;
	FlyPitch = FMath::Clamp(FlyPitch + PitchD, -89.f, 89.f);
	const FRotator Rot(FlyPitch, FlyYaw, 0.f);
	const float Speed = (bFast ? 6000.f : 1200.f) * Dt;
	FlyPos += Rot.Vector() * (Fwd * Speed) + FRotationMatrix(Rot).GetScaledAxis(EAxis::Y) * (Right * Speed) + FVector(0.f, 0.f, Up * Speed);
	Fade = 0.f;
	SetActorLocation(FlyPos);
	Camera->SetFieldOfView(90.f);
	Camera->SetWorldLocationAndRotation(FlyPos, Rot);
}

void ADfPlayerCharacter::FinishFrame()
{
	DrainFootEvents();
	if (Mode != EDfPlayerMode::FreeFly) { ApplyCamera(LastCam); }
	UpdateFlashlight();
	UpdatePrompt();
	if (CabActor && Mode != EDfPlayerMode::FreeFly) { CabActor->ApplyCabState(Cab); }

	if (bShowDebugHud && GEngine)
	{
		if (Mode == EDfPlayerMode::OnFoot)
		{
			GEngine->AddOnScreenDebugMessage(kMsgStatus, 0.f, FColor::Silver,
				FString::Printf(TEXT("Stamina %d%%   Torch %d%%   %s"), FMath::RoundToInt(Foot.stamina * 100.f), FMath::RoundToInt(Foot.battery * 100.f), Foot.exhausted ? TEXT("(exhausted)") : TEXT("")));
		}
		if (!Prompt.IsEmpty()) { GEngine->AddOnScreenDebugMessage(kMsgPrompt, 0.f, FColor::White, Prompt); }
	}
}

float ADfPlayerCharacter::ToHorizontalFov(float VerticalDeg) const
{
	float Aspect = 16.f / 9.f;
	if (const APlayerController* PC = Cast<APlayerController>(GetController()))
	{
		int32 SX = 0, SY = 0;
		PC->GetViewportSize(SX, SY);
		if (SX > 0 && SY > 0) { Aspect = static_cast<float>(SX) / static_cast<float>(SY); }
	}
	const float HalfV = FMath::DegreesToRadians(FMath::Clamp(VerticalDeg, 5.f, 120.f)) * 0.5f;
	return FMath::RadiansToDegrees(2.f * FMath::Atan(FMath::Tan(HalfV) * Aspect));
}

void ADfPlayerCharacter::ApplyCamera(const dfl::PlayerCam& Cam)
{
	const FVector P = DfBridge::ToUE(Cam.pos);
	SetActorLocation(P);
	Camera->SetFieldOfView(ToHorizontalFov(Cam.fov));
	Camera->SetWorldLocationAndRotation(P, DfBridge::LookRotation(Cam.pos, Cam.look, Cam.roll));
}

void ADfPlayerCharacter::UpdateFlashlight()
{
	dfl::Vec3 Src, Dir;
	float K = 0.f;
	const bool bOn = Mode != EDfPlayerMode::FreeFly && Mode != EDfPlayerMode::Elevator && Foot.flash_beam(Mode == EDfPlayerMode::Cab, &Src, &Dir, &K);
	if (!bOn)
	{
		FlashlightLight->SetVisibility(false);
		return;
	}
	FlashlightLight->SetVisibility(true);
	FlashlightLight->SetIntensity(8000.f * K);
	const FVector Dv(Dir.x, Dir.z, Dir.y);
	FlashlightLight->SetWorldLocationAndRotation(DfBridge::ToUE(Src), Dv.Rotation());
}

void ADfPlayerCharacter::DrainFootEvents()
{
	for (const dfl::PlayerAudioEvent& E : Foot.drain_events())
	{
		switch (E.kind)
		{
		case dfl::PlayerAudioEvent::Kind::Footstep: OnFootstep.Broadcast(static_cast<EDfFootSurface>(static_cast<uint8>(E.surface)), E.vol, E.sprint); break;
		case dfl::PlayerAudioEvent::Kind::Breath: OnBreath.Broadcast(E.strength); break;
		case dfl::PlayerAudioEvent::Kind::Click: OnPlayerSound.Broadcast(EDfPlayerSound::Click); break;
		case dfl::PlayerAudioEvent::Kind::Pickup: OnPlayerSound.Broadcast(EDfPlayerSound::Pickup); break;
		case dfl::PlayerAudioEvent::Kind::ElevatorDing: OnPlayerSound.Broadcast(EDfPlayerSound::ElevatorDing); break;
		case dfl::PlayerAudioEvent::Kind::Bump: OnPlayerSound.Broadcast(EDfPlayerSound::Bump); break;
		case dfl::PlayerAudioEvent::Kind::Blast: OnPlayerSound.Broadcast(EDfPlayerSound::Blast); break;
		}
	}
}

bool ADfPlayerCharacter::NearElevator(dfl::Level* OutLevel) const
{
	if (Mode != EDfPlayerMode::OnFoot) { return false; }
	const float DGround = std::sqrt((Foot.pos.x - GroundDoor.x) * (Foot.pos.x - GroundDoor.x) + (Foot.pos.z - GroundDoor.z) * (Foot.pos.z - GroundDoor.z));
	if (DGround < 4.5f && Foot.pos.y < 2.f)
	{
		if (OutLevel) { *OutLevel = dfl::Level::Ground; }
		return true;
	}
	if (const dfl::WalkEntry* E = WalkWorld.find_entry("tower_elevator_car"))
	{
		const float D = std::sqrt((Foot.pos.x - E->pos.x) * (Foot.pos.x - E->pos.x) + (Foot.pos.z - E->pos.z) * (Foot.pos.z - E->pos.z));
		if (D < 3.0f && FMath::Abs(Foot.pos.y - E->pos.y) < 1.5f)
		{
			if (OutLevel) { *OutLevel = dfl::Level::Terminal; }
			return true;
		}
	}
	return false;
}

void ADfPlayerCharacter::UpdatePrompt()
{
	FString P;
	if (Elevator.in_menu())
	{
		const dfl::Level From = Elevator.ride().from;
		P = TEXT("Elevator:");
		if (From != dfl::Level::Terminal) { P += TEXT("  [1] Terminal concourse"); }
		if (From != dfl::Level::Ground) { P += TEXT("  [2] Ground level"); }
		if (From != dfl::Level::Cab) { P += TEXT("  [3] Tower cab"); }
		P += TEXT("   [Esc] Cancel");
	}
	else if (Mode == EDfPlayerMode::Cab)
	{
		if (Cab.drone.active) { P = TEXT("Drone: WASD fly, Space / Ctrl up and down, Shift boost, [B] recall"); }
		else if (Cab.computer_open) { P = TEXT("[Tab] Leave the ATC computer"); }
		else if (Foot.focused_item() >= 0)
		{
			P = FString::Printf(TEXT("[E] Pick up %s"), *ToFString(dfl::item_name(Foot.items[Foot.focused_item()].kind)));
		}
		else if (const dfl::CabInteractable* I = Cab.focused_interactable()) { P = ToFString(dfl::interactable_prompt(I->id)); }
	}
	else if (Mode == EDfPlayerMode::OnFoot)
	{
		dfl::Level L;
		if (Foot.focused_item() >= 0) { P = FString::Printf(TEXT("[E] Pick up %s"), *ToFString(dfl::item_name(Foot.items[Foot.focused_item()].kind))); }
		else if (NearElevator(&L)) { P = TEXT("[E] Call the tower elevator"); }
	}
	SetPrompt(P);
}

void ADfPlayerCharacter::SetPrompt(const FString& NewPrompt)
{
	if (NewPrompt == Prompt) { return; }
	Prompt = NewPrompt;
	OnPromptChanged.Broadcast(Prompt);
}

void ADfPlayerCharacter::EmitCaption(const FString& Speaker, const FString& Badge, const FString& Text, float Seconds)
{
	OnCaption.Broadcast(Speaker, Badge, Text, Seconds);
	if (bShowDebugHud && GEngine)
	{
		const FString Line = Speaker.IsEmpty() ? Text : FString::Printf(TEXT("%s: %s"), *Speaker, *Text);
		GEngine->AddOnScreenDebugMessage(kMsgCaption, Seconds, FColor::Yellow, Line);
	}
}

void ADfPlayerCharacter::Say(const char* Text, float Seconds)
{
	EmitCaption(FString(), FString(), ToFString(Text), Seconds);
}

// ---- input handlers ----

void ADfPlayerCharacter::OnInteract()
{
	if (!bReady || Elevator.in_menu() || Mode == EDfPlayerMode::Elevator || Mode == EDfPlayerMode::FreeFly) { return; }
	if (Mode == EDfPlayerMode::Cab)
	{
		if (Cab.drone.active || Cab.cutscene_active) { return; }
		if (!Cab.computer_open)
		{
			const int32 Idx = Foot.focused_item();
			if (Idx >= 0)
			{
				const char* Name = dfl::item_name(Foot.items[Idx].kind);
				Foot.pick_up(static_cast<size_t>(Idx));
				EmitCaption(FString(), FString(), FString::Printf(TEXT("Picked up the %s."), *ToFString(Name)), 2.f);
				return;
			}
		}
		if (const dfl::CabInteractable* I = Cab.focused_interactable()) { DoCabInteract(I->id); }
		return;
	}
	// On foot.
	const int32 Idx = Foot.focused_item();
	if (Idx >= 0)
	{
		const char* Name = dfl::item_name(Foot.items[Idx].kind);
		Foot.pick_up(static_cast<size_t>(Idx));
		EmitCaption(FString(), FString(), FString::Printf(TEXT("Picked up the %s."), *ToFString(Name)), 2.f);
		return;
	}
	dfl::Level L;
	if (NearElevator(&L)) { OpenElevatorMenu(L); }
}

void ADfPlayerCharacter::OnToggleComputer()
{
	if (!bReady || Mode != EDfPlayerMode::Cab || Cab.drone.active || Cab.cutscene_active || Elevator.in_menu()) { return; }
	if (Cab.find(dfl::InteractableId::AtcComputer) == nullptr) { return; }
	DoCabInteract(dfl::InteractableId::AtcComputer);
}

void ADfPlayerCharacter::OnDrone()
{
	if (!bReady || Mode != EDfPlayerMode::Cab || Cab.computer_open || Cab.cutscene_active || Elevator.in_menu()) { return; }
	const bool bActive = Cab.toggle_drone(Tower);
	Say(bActive ? "Camera drone launched." : "Camera drone recalled.", 2.f);
	OnPlayerSound.Broadcast(EDfPlayerSound::Click);
}

void ADfPlayerCharacter::OnFlashlight()
{
	if (!bReady || Mode == EDfPlayerMode::FreeFly || Mode == EDfPlayerMode::Elevator) { return; }
	switch (Foot.toggle_flashlight())
	{
	case dfl::FlashToggle::NoItem: Say("You are not carrying a flashlight (look for it at the gear station).", 3.f); break;
	case dfl::FlashToggle::Dead: Say("The flashlight battery is dead.", 3.f); break;
	case dfl::FlashToggle::Toggled: break;
	}
}

void ADfPlayerCharacter::OnDrop()
{
	if (!bReady || Mode == EDfPlayerMode::FreeFly || Mode == EDfPlayerMode::Elevator || Cab.drone.active || Cab.computer_open) { return; }
	dfl::ItemKind K = dfl::ItemKind::Flashlight;
	const float Ahead = (Mode == EDfPlayerMode::Cab) ? 0.6f : 0.7f;
	if (Foot.drop_held(Foot.pos, Foot.yaw_deg, Ahead, &K))
	{
		EmitCaption(FString(), FString(), FString::Printf(TEXT("Dropped the %s."), *ToFString(dfl::item_name(K))), 2.f);
	}
}

void ADfPlayerCharacter::OnCancel()
{
	if (!bReady) { return; }
	if (Elevator.in_menu())
	{
		Elevator.cancel();
		return;
	}
	if (Mode == EDfPlayerMode::Cab && Cab.computer_open) { DoCabInteract(dfl::InteractableId::AtcComputer); }
}

void ADfPlayerCharacter::MenuKey(int32 N)
{
	if (!bReady || !Elevator.in_menu()) { return; }
	dfl::Level To;
	if (!dfl::level_from_menu_key(N, &To)) { return; }
	const bool bExists = dfl::level_spot(Core, static_cast<size_t>(TowerIdx), To, WalkWorld, nullptr, nullptr);
	const std::string Err = Elevator.choose(To, bExists);
	if (!Err.empty())
	{
		EmitCaption(FString(), FString(), ToFString(Err), 2.5f);
		return;
	}
	// Ride started: hand the camera to the elevator.
	Cab.computer_open = false;
	Cab.seated_in_chair = false;
	Cab.binoculars_zoom = false;
	Mode = EDfPlayerMode::Elevator;
	OnPlayerSound.Broadcast(EDfPlayerSound::Click);
}

void ADfPlayerCharacter::OpenElevatorMenu(dfl::Level From)
{
	Elevator.open_menu(From, false);
}

void ADfPlayerCharacter::Arrive(dfl::Level L)
{
	dfl::Vec3 Spot;
	float Heading = 0.f;
	if (!dfl::level_spot(Core, static_cast<size_t>(TowerIdx), L, WalkWorld, &Spot, &Heading)) { L = dfl::Level::Cab; }
	if (L == dfl::Level::Cab)
	{
		dfl::arrive_in_cab(Cab, Tower.cab_radius_m);
		Mode = EDfPlayerMode::Cab;
	}
	else
	{
		Foot.place(Spot, Heading, 0.f);
		Mode = EDfPlayerMode::OnFoot;
	}
	Elevator.force_end();
}

void ADfPlayerCharacter::ReturnToCab()
{
	if (!bReady) { return; }
	Elevator.force_end();
	Cab.drone.active = false;
	dfl::arrive_in_cab(Cab, Tower.cab_radius_m);
	Mode = EDfPlayerMode::Cab;
}

void ADfPlayerCharacter::ToggleFreeFly()
{
	if (!bReady) { return; }
	if (Mode == EDfPlayerMode::FreeFly)
	{
		Mode = ModeBeforeFly;
		return;
	}
	ModeBeforeFly = Mode;
	FlyPos = Camera->GetComponentLocation();
	const FRotator R = Camera->GetComponentRotation();
	FlyYaw = R.Yaw;
	FlyPitch = R.Pitch;
	Mode = EDfPlayerMode::FreeFly;
}

void ADfPlayerCharacter::DoCabInteract(dfl::InteractableId Id)
{
	dfl::CabInteractCtx Ctx;
	Ctx.cab_radius = Tower.cab_radius_m;
	Ctx.espresso_level = EspressoLevel;
	Ctx.away = false;
	Ctx.computer_blocked = Elevator.active();
	Ctx.has_shuttle = Core.has_shuttle();
	Ctx.airport_icao = Core.icao;
	Ctx.famous_for = Core.famous_for;

	const dfl::CabInteractResult R = Cab.interact(Id, Ctx);
	switch (R.effect)
	{
	case dfl::CabEffect::None: return;
	case dfl::CabEffect::OpenElevatorMenu: OpenElevatorMenu(dfl::Level::Cab); break;
	case dfl::CabEffect::ComputerToggled: OnAtcComputerToggled.Broadcast(R.computer_open); break;
	case dfl::CabEffect::OpenSecurityPc: OnCctvToggled.Broadcast(Cab.cctv_open); break;
	default: break;
	}
	if (!R.text.empty()) { EmitCaption(ToFString(R.speaker), ToFString(R.badge), ToFString(R.text), R.seconds); }
	OnInteractableUsed.Broadcast(ToFString(dfl::interactable_key(R.id)));
	OnCabInteractNative.Broadcast(R);
	OnPlayerSound.Broadcast(EDfPlayerSound::Click);
}
