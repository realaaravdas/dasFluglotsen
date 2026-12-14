#include "Core/DfGameMode.h"
#include "DasFluglotsen.h"
#include "Core/DfFlyPawn.h"
#include "Data/DfDatabase.h"
#include "Look/DfLookActor.h"
#include "Look/DfLookComponent.h"
#include "Player/DfPlayerCharacter.h"
#include "Render/DfTrafficRenderer.h"
#include "Camera/PlayerCameraManager.h"
#include "Components/DirectionalLightComponent.h"
#include "Components/ExponentialHeightFogComponent.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Components/SkyLightComponent.h"
#include "Engine/StaticMeshActor.h"
#include "Components/StaticMeshComponent.h"
#include "Components/SkeletalMeshComponent.h"
#include "GameFramework/Info.h"
#include "GameFramework/HUD.h"
#include "GameFramework/Controller.h"
#include "EngineUtils.h"
#include "GameFramework/PlayerController.h"
#include "InputCoreTypes.h"
#include "Kismet/GameplayStatics.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "HAL/FileManager.h"
#include "Engine/Engine.h"
#include "World/DfAirportActor.h"
#include "World/DfEnvironmentActor.h"
#include "Dfl/story.h"
#include "Dfl/upgrades.h"
#include "Dfl/ground_types.h"

namespace
{
	static std::string ToStd(const FString& S) { return std::string(TCHAR_TO_UTF8(*S)); }
	static FString ToFStr(const std::string& S) { return FString(UTF8_TO_TCHAR(S.c_str())); }

	static const char* VehicleKindName(dfl::GroundVehicleKind K)
	{
		switch (K)
		{
		case dfl::GroundVehicleKind::PushbackTug: return "PushbackTug";
		case dfl::GroundVehicleKind::StairTruck: return "StairTruck";
		case dfl::GroundVehicleKind::PaxBus: return "PaxBus";
		case dfl::GroundVehicleKind::BaggageTractor: return "BaggageTractor";
		case dfl::GroundVehicleKind::FuelTruck: return "FuelTruck";
		case dfl::GroundVehicleKind::CargoLoader: return "CargoLoader";
		case dfl::GroundVehicleKind::ToiletTruck: return "ToiletTruck";
		case dfl::GroundVehicleKind::DeIceTruck: return "DeIceTruck";
		case dfl::GroundVehicleKind::FireTruck: return "FireTruck";
		case dfl::GroundVehicleKind::Ambulance: return "Ambulance";
		case dfl::GroundVehicleKind::AirportShuttle: return "AirportShuttle";
		case dfl::GroundVehicleKind::CrewBuggy: return "CrewBuggy";
		}
		return "";
	}
}

ADfGameMode::ADfGameMode()
{
	DefaultPawnClass = ADfPlayerCharacter::StaticClass();
	PrimaryActorTick.bCanEverTick = true;
	PrimaryActorTick.bStartWithTickEnabled = true;
	Traffic = CreateDefaultSubobject<UDfTrafficRenderer>(TEXT("Traffic"));
}

void ADfGameMode::InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage)
{
	Super::InitGame(MapName, Options, ErrorMessage);

	if (UGameplayStatics::HasOption(Options, TEXT("airport"))) { AirportIcao = UGameplayStatics::ParseOption(Options, TEXT("airport")).ToUpper(); }
	if (UGameplayStatics::HasOption(Options, TEXT("hour"))) { StartHour = FCString::Atof(*UGameplayStatics::ParseOption(Options, TEXT("hour"))); }
	if (UGameplayStatics::HasOption(Options, TEXT("relief"))) { TerrainRelief = FMath::Clamp(FCString::Atof(*UGameplayStatics::ParseOption(Options, TEXT("relief"))), 0.f, 1.f); }
	if (UGameplayStatics::HasOption(Options, TEXT("menu"))) { bShowMainMenu = FCString::Atoi(*UGameplayStatics::ParseOption(Options, TEXT("menu"))) != 0; }
	if (UGameplayStatics::HasOption(Options, TEXT("fly"))) { bUseFlyPawn = FCString::Atoi(*UGameplayStatics::ParseOption(Options, TEXT("fly"))) != 0; }
	if (bUseFlyPawn) { DefaultPawnClass = ADfFlyPawn::StaticClass(); }

	// Work out where a free-fly camera starts (primary tower cab, looking toward the field centre).
	FDfAirport Airport;
	FVector Eye = FVector(0, 0, 3000);
	if (FDfDatabase::LoadAirport(FDfDatabase::DefaultDataDir(), AirportIcao, Airport)) { ADfAirportActor::ComputeTowerEye(Airport, Eye); }
	const FVector Look = FVector(0, 0, Eye.Z - 500.f) - Eye;
	PlayerStart = FTransform(Look.IsNearlyZero() ? FRotator::ZeroRotator : Look.Rotation(), Eye);
	UE_LOG(LogDfl, Log, TEXT("Game mode: airport %s, hour %.1f, menu %d, start %s"), *AirportIcao, StartHour, bShowMainMenu ? 1 : 0, *Eye.ToString());
}

void ADfGameMode::StartPlay()
{
	UWorld* World = GetWorld();
	if (World && bClearTemplateLevel)
	{
		// The default starter level ships its own sun/sky/fog, a checkerboard floor and (in some templates) hills.
		// Everything that renders geometry or light and is not ours is removed; the airport actor builds the world.
		TArray<AActor*> Doomed;
		for (TActorIterator<AActor> It(World); It; ++It)
		{
			AActor* A = *It;
			if (A == this || A->IsA<ADfEnvironmentActor>()) { continue; }
			const FString Pkg = A->GetClass()->GetOutermost()->GetName();
			const bool bOurs = Pkg.Contains(TEXT("DasFluglotsen"));
			if (bOurs || A->IsA<APawn>() || A->IsA<AController>() || A->IsA<AInfo>() || A->IsA<AHUD>()) { continue; }
			const FString ClassName = A->GetClass()->GetName();
			const bool bLight = A->FindComponentByClass<UDirectionalLightComponent>() || A->FindComponentByClass<USkyAtmosphereComponent>()
				|| A->FindComponentByClass<USkyLightComponent>() || A->FindComponentByClass<UExponentialHeightFogComponent>();
			const bool bGeometry = Cast<AStaticMeshActor>(A) || ClassName.Contains(TEXT("Landscape")) || ClassName.Contains(TEXT("Foliage"))
				|| A->FindComponentByClass<UStaticMeshComponent>() || A->FindComponentByClass<USkeletalMeshComponent>();
			UE_LOG(LogDfl, Log, TEXT("Level actor: %s (%s) -> %s"), *A->GetName(), *ClassName, (bLight || bGeometry) ? TEXT("REMOVED") : TEXT("kept"));
			if (bLight || bGeometry) { Doomed.Add(A); }
		}
		for (AActor* A : Doomed) { A->Destroy(); }
		UE_LOG(LogDfl, Log, TEXT("Removed %d starter-level actors (lights, sky, floor, hills)"), Doomed.Num());
	}
	if (World)
	{
		TActorIterator<ADfAirportActor> It(World);
		if (!It)
		{
			ADfAirportActor* Airport = World->SpawnActor<ADfAirportActor>(FVector::ZeroVector, FRotator::ZeroRotator);
			if (Airport) { Airport->Icao = AirportIcao; Airport->TerrainRelief = TerrainRelief; }
		}
		TActorIterator<ADfEnvironmentActor> EnvIt(World);
		if (!EnvIt)
		{
			EnvActor = World->SpawnActor<ADfEnvironmentActor>(FVector::ZeroVector, FRotator::ZeroRotator);
			if (EnvActor) { EnvActor->TimeOfDayHours = StartHour; }
		}
		else { EnvActor = *EnvIt; }

		LookActor = World->SpawnActor<ADfLookActor>(FVector::ZeroVector, FRotator::ZeroRotator);
	}
	Super::StartPlay();
}

APawn* ADfGameMode::SpawnDefaultPawnFor_Implementation(AController* NewPlayer, AActor* StartSpot)
{
	return SpawnDefaultPawnAtTransform(NewPlayer, PlayerStart);
}

void ADfGameMode::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
	if (Ui.IsValid()) { Ui->Shutdown(); Ui.Reset(); }
	Sim.reset();
	Super::EndPlay(EndPlayReason);
}

// ---------------------------------------------------------------------------------------------------------------- boot
void ADfGameMode::Boot()
{
	bBooted = true;
	std::string Err;
	bDbLoaded = Db.load_tables(ToStd(FDfDatabase::DefaultDataDir()), &Err);
	if (!bDbLoaded)
	{
		UE_LOG(LogDfl, Error, TEXT("Could not load game data tables from %s: %s  (run Tools/export_data.ps1)"), *FDfDatabase::DefaultDataDir(), *ToFStr(Err));
		if (GEngine) { GEngine->AddOnScreenDebugMessage(-1, 60.f, FColor::Red, TEXT("dasFluglotsen: game data missing - run unreal/Tools/export_data.ps1")); }
		return;
	}
	State.set_airport_catalogue(Db.airport_index);

	SetupUi();
	if (!Ui.IsValid()) { return; }
	Ui->SetAirportIndex(Db.airport_index);
	if (bShowMainMenu)
	{
		Ui->SetScreen(EDfUiScreen::MainMenu);
	}
	else
	{
		StartFreeShift(AirportIcao, StartHour, dfl::WeatherType::Clear, Ui->Settings.Difficulty > 0.f ? Ui->Settings.Difficulty : StartDifficulty);
		Ui->SetScreen(EDfUiScreen::Playing);
	}
}

void ADfGameMode::SetupUi()
{
	APlayerController* PC = GetWorld() ? GetWorld()->GetFirstPlayerController() : nullptr;
	if (!PC) { UE_LOG(LogDfl, Warning, TEXT("No player controller yet - UI not created")); return; }

	FDfUiCallbacks CB;
	CB.OnStartFreeShift = [this](const FString& Icao, float Hour, dfl::WeatherType W, float Diff) { StartFreeShift(Icao, Hour, W, Diff); };
	CB.OnStartTutorial = [this](float Diff) { StartFreeShift(TEXT("KSFO"), 14.f, dfl::WeatherType::Clear, Diff); };
	CB.OnStartStory = [this](float Diff)
	{
		const dfl::StoryChapter* Ch = dfl::get_chapter(State.profile.story_chapter);
		if (!Ch) { Ch = dfl::get_chapter(1); }
		if (!Ch) { return; }
		StartFreeShift(ToFStr(Ch->airport_icao), Ch->start_hour, Ch->initial_weather, Diff);
		if (Sim) { Sim->set_mode(dfl::SimMode::Story); }
		State.start_story_chapter(Ch->chapter_num);
	};
	CB.OnResumeLocalSave = [this]() -> FString
	{
		FString Text;
		if (!FFileHelper::LoadFileToString(Text, *SaveFilePath())) { return TEXT("No saved game found."); }
		return DoLoadFromText(Text);
	};
	CB.OnImportSaveCode = [this](const FString& Code) { return DoLoadFromText(Code); };
	CB.OnExportSaveCode = [this]() -> FString
	{
		if (Sim) { State.profile.reputation = Sim->profile().reputation; }
		return ToFStr(State.export_save_code());
	};
	CB.OnSaveToDisk = [this]() { return DoSaveToDisk(); };
	CB.OnAutosave = [this]() { DoSaveToDisk(); };
	CB.OnQuitGame = [this]()
	{
		if (APlayerController* P = GetWorld() ? GetWorld()->GetFirstPlayerController() : nullptr) { P->ConsoleCommand(TEXT("quit")); }
	};
	CB.OnDifficultyChanged = [this](float D) { State.difficulty.level = D; if (Sim) { Sim->set_difficulty(D); } };
	CB.OnPilotLanguageChanged = [this](bool bClean) { State.profile.swearing_enabled = !bClean; };
	CB.OnToggleFullscreen = [this]()
	{
		if (APlayerController* P = GetWorld() ? GetWorld()->GetFirstPlayerController() : nullptr) { P->ConsoleCommand(TEXT("r.SetRes 1920x1080f")); }
	};
	CB.OnExitToMenu = [this]()
	{
		DoSaveToDisk();
		bPlaying = false;
		Sim.reset();
		if (Traffic) { Traffic->ReleaseAll(); }
		if (Ui.IsValid()) { Ui->SetScreen(EDfUiScreen::MainMenu); }
	};
	CB.OnComputerOpenChanged = [this](bool bOpen)
	{
		// The pawn owns the console state machine; mirror a UI-initiated change (the pawn's own Tab is the normal path).
		if (ADfPlayerCharacter* P = GetPlayerPawn()) { if (P->IsComputerOpen() != bOpen) { P->GetCabState().computer_open = bOpen; } }
	};

	Ui = MakeShared<FDfUiHost>();
	Ui->bUseInputPreProcessor = false;   // the pawn owns Tab; the few other hotkeys are polled in PollUiKeys()
	Ui->Init(PC, CB);
}

// -------------------------------------------------------------------------------------------------------- start / switch
void ADfGameMode::StartFreeShift(const FString& Icao, float Hour, dfl::WeatherType Weather, float Difficulty)
{
	State.start_freeform(ToStd(Icao), Hour, Weather);
	State.difficulty.level = Difficulty;
	StartSimulation(Icao, Hour, Weather, Difficulty);
}

bool ADfGameMode::LoadSimAirport(const FString& Icao)
{
	std::string Err;
	if (!dfl::Database::load_airport(ToStd(FDfDatabase::DefaultDataDir()), ToStd(Icao), SimAirport, &Err))
	{
		UE_LOG(LogDfl, Error, TEXT("Cannot load airport %s: %s"), *Icao, *ToFStr(Err));
		return false;
	}
	return true;
}

void ADfGameMode::SwitchWorldAirport(const FString& Icao)
{
	UWorld* World = GetWorld();
	if (!World) { return; }
	AirportIcao = Icao;
	TActorIterator<ADfAirportActor> It(World);
	if (!It)
	{
		if (ADfAirportActor* A = World->SpawnActor<ADfAirportActor>(FVector::ZeroVector, FRotator::ZeroRotator)) { A->Icao = Icao; A->TerrainRelief = TerrainRelief; A->Rebuild(); }
	}
	else if (It->Icao != Icao)
	{
		It->Icao = Icao;
		It->TerrainRelief = TerrainRelief;
		It->Rebuild();
	}
	if (ADfPlayerCharacter* P = GetPlayerPawn()) { P->LoadAirport(Icao); }
}

void ADfGameMode::StartSimulation(const FString& Icao, float Hour, dfl::WeatherType Weather, float Difficulty)
{
	if (!bDbLoaded) { return; }
	if (!LoadSimAirport(Icao))
	{
		if (Ui.IsValid()) { Ui->ShowToast(FString::Printf(TEXT("Could not load airport %s"), *Icao), false); Ui->SetScreen(EDfUiScreen::MainMenu); }
		return;
	}
	SwitchWorldAirport(Icao);
	if (Traffic) { Traffic->ReleaseAll(); }

	Sim = std::make_unique<dfl::Simulation>(&Db, static_cast<uint32>(FPlatformTime::Cycles() ^ 0x9E3779B9u));
	Sim->set_mode(dfl::SimMode::Freeform);
	Sim->set_difficulty(Difficulty);
	Sim->set_clock_hours(Hour);
	Sim->set_weather(Weather);
	dfl::UpgradeLevels U;
	U.cat_iii_ils = State.profile.upgrade_level(dfl::UpgradeId::CatIiiIls);
	U.extra_ground_crew = State.profile.upgrade_level(dfl::UpgradeId::ExtraGroundCrew);
	U.express_deice = State.profile.upgrade_level(dfl::UpgradeId::ExpressDeIce);
	U.espresso_bar = State.profile.upgrade_level(dfl::UpgradeId::EspressoBar);
	Sim->set_upgrades(U);
	Sim->set_profile(State.profile.to_sim_profile());
	Sim->load_airport(SimAirport);

	if (EnvActor) { EnvActor->TimeOfDayHours = Hour; EnvActor->TimeScale = 1.f; }
	if (LookActor && LookActor->Look)
	{
		LookActor->Look->SetLatitude(SimAirport.latitude_deg);
		LookActor->Look->SetWeatherIndex(static_cast<int32>(Weather), true);
		LastWeatherIdx = static_cast<int32>(Weather);
	}
	bPlaying = true;
	SaveAccum = 0.f;
	UE_LOG(LogDfl, Log, TEXT("Shift started: %s hour %.1f difficulty %.2f"), *Icao, Hour, Difficulty);
}

// ------------------------------------------------------------------------------------------------------------ save/load
FString ADfGameMode::SaveFilePath() const { return FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("Dfl"), TEXT("save.dfl")); }

FString ADfGameMode::DoSaveToDisk()
{
	if (!bPlaying || !Sim) { return TEXT("Nothing to save."); }
	State.profile.reputation = Sim->profile().reputation;
	State.profile.xp = static_cast<uint32_t>(FMath::Max(0.f, Sim->profile().xp));
	State.profile.budget = static_cast<uint32_t>(FMath::Max(0.f, Sim->profile().budget));
	State.time_of_day_hours = Sim->clock_hours();
	const FString Path = SaveFilePath();
	IFileManager::Get().MakeDirectory(*FPaths::GetPath(Path), true);
	if (!FFileHelper::SaveStringToFile(ToFStr(State.export_save_code()), *Path)) { return TEXT("Could not write the save file."); }
	return TEXT("Game saved.");
}

FString ADfGameMode::DoLoadFromText(const FString& Code)
{
	const dfl::OpResult R = State.import_save_code(ToStd(Code.TrimStartAndEnd()));
	if (!R.ok) { return ToFStr(R.error); }
	StartSimulation(ToFStr(State.current_airport), State.time_of_day_hours, State.weather, State.difficulty.level);
	if (Ui.IsValid()) { Ui->SetScreen(EDfUiScreen::Playing); }
	return FString();
}

// ----------------------------------------------------------------------------------------------------------------- tick
ADfPlayerCharacter* ADfGameMode::GetPlayerPawn() const
{
	APlayerController* PC = GetWorld() ? GetWorld()->GetFirstPlayerController() : nullptr;
	return PC ? Cast<ADfPlayerCharacter>(PC->GetPawn()) : nullptr;
}

FVector ADfGameMode::CameraLocation() const
{
	APlayerController* PC = GetWorld() ? GetWorld()->GetFirstPlayerController() : nullptr;
	if (PC && PC->PlayerCameraManager) { return PC->PlayerCameraManager->GetCameraLocation(); }
	return FVector::ZeroVector;
}

void ADfGameMode::HandlePlayerCaption(const FString& Speaker, const FString& Badge, const FString& Text, float Seconds)
{
	if (Ui.IsValid()) { Ui->PushLocalCaption(Badge, Speaker, Text, false); }
}

void ADfGameMode::HandleComputerToggled(bool bOpen)
{
	if (Ui.IsValid()) { Ui->SetComputerOpen(bOpen); }
}

void ADfGameMode::PollUiKeys()
{
	APlayerController* PC = GetWorld() ? GetWorld()->GetFirstPlayerController() : nullptr;
	if (!PC || !Ui.IsValid()) { return; }
	ADfPlayerCharacter* P = GetPlayerPawn();
	const bool bElevator = P && P->GetMode() == EDfPlayerMode::Elevator;

	if (PC->WasInputKeyJustPressed(EKeys::Escape))
	{
		// While the console is open the pawn closes it on Esc; otherwise Esc opens/closes the pause menu.
		const bool bConsole = Ui->IsComputerOpen() || (P && P->IsComputerOpen());
		if (!bConsole) { Ui->HandleKeyDown(EKeys::Escape); }
	}
	if (!bElevator)
	{
		static const FKey Digits[] = { EKeys::One, EKeys::Two, EKeys::Three, EKeys::Four };
		for (const FKey& K : Digits) { if (PC->WasInputKeyJustPressed(K)) { Ui->HandleKeyDown(K); } }
	}
	if (PC->WasInputKeyJustPressed(EKeys::Comma)) { Ui->HandleKeyDown(EKeys::Comma); }
	if (PC->WasInputKeyJustPressed(EKeys::Period)) { Ui->HandleKeyDown(EKeys::Period); }
	if (PC->WasInputKeyJustPressed(EKeys::BackSpace)) { Ui->HandleKeyDown(EKeys::BackSpace); }
	if (PC->WasInputKeyJustPressed(EKeys::F11)) { Ui->HandleKeyDown(EKeys::F11); }
}

void ADfGameMode::BuildGroundInstances()
{
	Instances.clear();
	if (!Sim || !bRenderGroundVehicles) { return; }
	for (const dfl::GroundVehicle& V : Sim->ground_vehicles())
	{
		const std::string Model = dfl::ground_vehicle_model(VehicleKindName(V.kind));
		if (Model.empty()) { continue; }
		dfl::ModelInstance I;
		I.id = V.id;
		I.model = Model;
		I.pos = V.pos;
		I.heading_deg = V.heading_deg;
		I.beacon = V.beacon_on;
		Instances.push_back(I);
	}
}

void ADfGameMode::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	if (!bBooted) { Boot(); }

	if (Ui.IsValid())
	{
		if (ADfPlayerCharacter* P = GetPlayerPawn())
		{
			if (BoundPawn.Get() != P)
			{
				BoundPawn = P;
				P->OnCaption.AddDynamic(this, &ADfGameMode::HandlePlayerCaption);
				P->OnAtcComputerToggled.AddDynamic(this, &ADfGameMode::HandleComputerToggled);
				P->bShowDebugHud = false;   // the UI draws prompts and captions
			}
			P->SetLookInputBlocked(Ui->WantsMouseCursor());
			Ui->SetPlayerAway(P->IsAwayFromCab());
			Ui->SetInteractionPrompt(P->GetPrompt());
		}
		PollUiKeys();
		Ui->SetFps(DeltaSeconds > 0.f ? 1.f / DeltaSeconds : 0.f);
		Ui->Tick(DeltaSeconds, Sim.get());
	}

	DiagTimer += DeltaSeconds;
	if (!bDiagDone && DiagTimer > 4.f) { bDiagDone = true; RunDiagnostics(); }

	if (!bPlaying || !Sim) { return; }
	const bool bPaused = Ui.IsValid() && Ui->IsPaused();
	if (EnvActor) { EnvActor->TimeScale = bPaused ? 0.f : 1.f; }
	if (bPaused) { return; }

	// ---- simulate
	const float Dt = FMath::Min(DeltaSeconds, 0.1f);
	Sim->tick(Dt);

	for (const dfl::RadioEvent& E : Sim->drain_radio()) { if (Ui.IsValid()) { Ui->PushRadioEvent(E); } }
	for (const dfl::MovementEvent& M : Sim->drain_movements()) { State.record_movement(M.is_landing); }
	for (const dfl::Notice& N : Sim->drain_notices())
	{
		if (Ui.IsValid()) { Ui->PushLocalCaption(ToFStr(N.badge), ToFStr(N.speaker), ToFStr(N.text), N.category == dfl::NoticeCategory::Emergency); }
	}

	// ---- mirror state the rest of the game reads
	State.time_of_day_hours = Sim->clock_hours();
	State.weather = Sim->weather();
	State.shift_period = Sim->shift_period();
	State.wind_dir_deg = Sim->wind_dir_deg();
	State.wind_speed_kts = Sim->wind_speed_kts();
	State.altimeter_inhg = Sim->altimeter_inhg();
	State.visibility_m = Sim->visibility_m();
	State.atis_letter = Sim->atis_letter();

	// keep the sky in step with the sim clock
	ClockSyncAccum += Dt;
	if (ClockSyncAccum > 1.f)
	{
		ClockSyncAccum = 0.f;
		if (EnvActor) { EnvActor->TimeOfDayHours = Sim->clock_hours(); }
	}
	if (LookActor && LookActor->Look)
	{
		const int32 W = static_cast<int32>(Sim->weather());
		if (W != LastWeatherIdx) { LookActor->Look->SetWeatherIndex(W, false); LastWeatherIdx = W; }
		LookActor->Look->SetWind(Sim->wind_dir_deg(), Sim->wind_speed_kts());
		LookActor->Look->SetPowerOutage(Sim->power_outage());
	}

	// ---- render
	const FVector Cam = CameraLocation();
	const float Night = Sim->night_factor();
	if (Traffic)
	{
		Traffic->SyncAircraft(Sim->aircraft(), &Db, static_cast<float>(GetWorld()->GetTimeSeconds()), Cam, Night);
		BuildGroundInstances();
		Traffic->SyncInstances(Instances, Cam, static_cast<float>(GetWorld()->GetTimeSeconds()), Night);
	}
}

void ADfGameMode::RunDiagnostics()
{
	APlayerController* PC = GetWorld() ? GetWorld()->GetFirstPlayerController() : nullptr;
	if (!PC) { return; }
	FVector Loc; FRotator Rot;
	PC->GetPlayerViewPoint(Loc, Rot);
	FString Msg = FString::Printf(TEXT("DIAG eye=(%.0f, %.0f, %.0f) cm yaw=%.0f pitch=%.0f"), Loc.X, Loc.Y, Loc.Z, Rot.Yaw, Rot.Pitch);
	FHitResult Hit;
	FCollisionQueryParams Q(SCENE_QUERY_STAT(DflDiag), false);
	if (GetWorld()->LineTraceSingleByChannel(Hit, Loc, Loc + Rot.Vector() * 2000000.f, ECC_Visibility, Q) && Hit.GetActor())
	{
		Msg += FString::Printf(TEXT(" | first hit: %s (%s) at %.0f m"), *Hit.GetActor()->GetName(), *Hit.GetActor()->GetClass()->GetName(), Hit.Distance / 100.f);
	}
	else { Msg += TEXT(" | first hit: nothing with collision"); }
	int32 Count = 0;
	for (TActorIterator<ADfAirportActor> It(GetWorld()); It; ++It) { ++Count; Msg += FString::Printf(TEXT(" | airport actor %s relief %.2f"), *It->Icao, It->TerrainRelief); }
	if (Count == 0) { Msg += TEXT(" | NO airport actor"); }
	UE_LOG(LogDfl, Log, TEXT("%s"), *Msg);
	if (GEngine) { GEngine->AddOnScreenDebugMessage(-1, 20.f, FColor::Yellow, Msg); }
}
