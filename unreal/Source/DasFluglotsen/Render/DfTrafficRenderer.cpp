#include "Render/DfTrafficRenderer.h"
#include "DasFluglotsen.h"
#include "Render/DfAircraftActor.h"
#include "Render/DfVehicleActor.h"
#include "Render/DfModelLibrary.h"
#include "Engine/World.h"
#include "GameFramework/Actor.h"
#include <string>

namespace
{
	uint64 HashModel(const std::string& S)
	{
		uint64 H = 1469598103934665603ULL;   // FNV-1a
		for (char C : S) { H ^= static_cast<uint8>(C); H *= 1099511628211ULL; }
		return H & 0xFFFFFFFF00000000ULL;
	}
	bool IsFigure(const std::string& M) { return M == "worker" || M == "worker_wand" || M == "civ" || M == "person"; }
}

UDfTrafficRenderer::UDfTrafficRenderer()
{
	PrimaryComponentTick.bCanEverTick = false;
}

void UDfTrafficRenderer::BeginPlay()
{
	Super::BeginPlay();
	if (!Library) { Library = NewObject<UDfModelLibrary>(this); }
}

void UDfTrafficRenderer::EndPlay(const EEndPlayReason::Type Reason)
{
	for (ADfAircraftActor* A : AllAircraft) { if (A) { A->Destroy(); } }
	for (ADfVehicleActor* V : AllVehicles) { if (V) { V->Destroy(); } }
	AllAircraft.Reset(); AllVehicles.Reset();
	ActiveAircraft.Reset(); ActiveInstances.Reset(); FreeAircraft.Reset(); FreeVehicles.Reset();
	Super::EndPlay(Reason);
}

void UDfTrafficRenderer::Prewarm(const std::vector<std::string>& ModelNames)
{
	if (!Library) { Library = NewObject<UDfModelLibrary>(this); }
	for (const std::string& N : ModelNames) { Library->GetModel(FString(UTF8_TO_TCHAR(N.c_str()))); }
}

void UDfTrafficRenderer::Hide(AActor* A)
{
	A->SetActorHiddenInGame(true);
}

ADfAircraftActor* UDfTrafficRenderer::AcquireAircraft(const FString& Model, float LengthM, float SpanM, const dfl::RoleColors& Colors)
{
	if (TArray<ADfAircraftActor*>* Pool = FreeAircraft.Find(Model))
	{
		if (Pool->Num() > 0)
		{
			ADfAircraftActor* A = Pool->Pop();
			A->SetActorHiddenInGame(false);
			return A;
		}
	}
	UWorld* World = GetWorld();
	if (!World) { return nullptr; }
	FActorSpawnParameters Params;
	Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
	ADfAircraftActor* A = World->SpawnActor<ADfAircraftActor>(FVector::ZeroVector, FRotator::ZeroRotator, Params);
	if (!A) { return nullptr; }
	A->LightScale = AircraftLightScale;
	if (!A->Setup(Library, Model, LengthM, SpanM, Colors)) { A->Destroy(); return nullptr; }
	AllAircraft.Add(A);
	return A;
}

ADfVehicleActor* UDfTrafficRenderer::AcquireVehicle(const FString& Model)
{
	if (TArray<ADfVehicleActor*>* Pool = FreeVehicles.Find(Model))
	{
		if (Pool->Num() > 0)
		{
			ADfVehicleActor* V = Pool->Pop();
			V->SetActorHiddenInGame(false);
			return V;
		}
	}
	UWorld* World = GetWorld();
	if (!World) { return nullptr; }
	FActorSpawnParameters Params;
	Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
	ADfVehicleActor* V = World->SpawnActor<ADfVehicleActor>(FVector::ZeroVector, FRotator::ZeroRotator, Params);
	if (!V) { return nullptr; }
	if (!V->Setup(Library, Model)) { V->Destroy(); return nullptr; }
	AllVehicles.Add(V);
	return V;
}

void UDfTrafficRenderer::SyncAircraft(const std::vector<dfl::Aircraft>& Aircraft, const dfl::Database* Db, float TimeS, const FVector& CameraLocationUE, float Night01)
{
	if (!Library) { Library = NewObject<UDfModelLibrary>(this); }
	Library->SetNight(Night01);
	++Stamp; ++Frame;
	const double DrawCm = AircraftDrawRadiusM * 100.0;

	for (const dfl::Aircraft& Ac : Aircraft)
	{
		const FVector Pos(Ac.pos.x * 100.0, Ac.pos.z * 100.0, Ac.pos.y * 100.0);
		if (FVector::Dist(Pos, CameraLocationUE) > DrawCm) { continue; }   // not marked: released below if it was active

		ADfAircraftActor* Actor = nullptr;
		if (ADfAircraftActor** Found = ActiveAircraft.Find(Ac.id)) { Actor = *Found; }
		if (!Actor)
		{
			const dfl::AircraftTypeDef* Type = Db ? Db->find_type(Ac.aircraft_type) : nullptr;
			const std::string ModelName = Type ? Type->model : Ac.aircraft_type;
			const FString Model(UTF8_TO_TCHAR(ModelName.c_str()));
			const float Len = Type ? Type->length_m : 40.f, Span = Type ? Type->wingspan_m : 36.f;
			Actor = AcquireAircraft(Model, Len, Span, dfl::livery_roles(Ac.primary, Ac.secondary, Ac.tail));
			if (!Actor) { continue; }
			ActiveAircraft.Add(Ac.id, Actor);
		}
		Actor->LastStamp = Stamp;
		const double DistM = FVector::Dist(Pos, CameraLocationUE) * 0.01;
		const bool bPose = DistM < PoseFullRateRadiusM || ((Frame + static_cast<int32>(Ac.id)) & 7) == 0;
		Actor->UpdateFromAircraft(Ac, TimeS, CameraLocationUE, Night01, bPose);
	}

	ScratchAircraftKeys.Reset();
	for (const TPair<uint32, ADfAircraftActor*>& P : ActiveAircraft)
	{
		if (!P.Value || P.Value->LastStamp != Stamp) { ScratchAircraftKeys.Add(P.Key); }
	}
	for (uint32 Key : ScratchAircraftKeys)
	{
		ADfAircraftActor* A = ActiveAircraft.FindRef(Key);
		ActiveAircraft.Remove(Key);
		if (A) { Hide(A); FreeAircraft.FindOrAdd(A->GetModelName()).Add(A); }
	}
}

void UDfTrafficRenderer::SyncInstances(const std::vector<dfl::ModelInstance>& Instances, const FVector& CameraLocationUE, float TimeS, float Night01)
{
	if (!Library) { Library = NewObject<UDfModelLibrary>(this); }
	Library->SetNight(Night01);
	++Stamp;

	for (const dfl::ModelInstance& Inst : Instances)
	{
		const bool bFigure = IsFigure(Inst.model);
		const FVector Pos(Inst.pos.x * 100.0, Inst.pos.z * 100.0, Inst.pos.y * 100.0);
		const double DistM = FVector::Dist(Pos, CameraLocationUE) * 0.01;
		if (DistM > (bFigure ? FigureDrawRadiusM : VehicleDrawRadiusM)) { continue; }

		const uint64 Key = HashModel(Inst.model) | static_cast<uint64>(Inst.id);
		ADfVehicleActor* Actor = nullptr;
		if (ADfVehicleActor** Found = ActiveInstances.Find(Key)) { Actor = *Found; }
		if (!Actor)
		{
			Actor = AcquireVehicle(FString(UTF8_TO_TCHAR(Inst.model.c_str())));
			if (!Actor) { continue; }
			ActiveInstances.Add(Key, Actor);
		}
		Actor->LastStamp = Stamp;
		Actor->UpdateFromInstance(Inst, TimeS, CameraLocationUE, !bFigure || DistM < FigureAnimRadiusM);
	}

	ScratchInstanceKeys.Reset();
	for (const TPair<uint64, ADfVehicleActor*>& P : ActiveInstances)
	{
		if (!P.Value || P.Value->LastStamp != Stamp) { ScratchInstanceKeys.Add(P.Key); }
	}
	for (uint64 Key : ScratchInstanceKeys)
	{
		ADfVehicleActor* V = ActiveInstances.FindRef(Key);
		ActiveInstances.Remove(Key);
		if (V) { Hide(V); FreeVehicles.FindOrAdd(V->GetModelName()).Add(V); }
	}
}

void UDfTrafficRenderer::ReleaseAll()
{
	for (const TPair<uint32, ADfAircraftActor*>& P : ActiveAircraft) { if (P.Value) { Hide(P.Value); FreeAircraft.FindOrAdd(P.Value->GetModelName()).Add(P.Value); } }
	ActiveAircraft.Reset();
	for (const TPair<uint64, ADfVehicleActor*>& P : ActiveInstances) { if (P.Value) { Hide(P.Value); FreeVehicles.FindOrAdd(P.Value->GetModelName()).Add(P.Value); } }
	ActiveInstances.Reset();
}

UDfModelLibrary* UDfTrafficRenderer::GetLibrary() const
{
	return Library;
}
