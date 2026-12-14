#include "Data/DfDatabase.h"
#include "DasFluglotsen.h"
#include "Dom/JsonObject.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

namespace
{
	using FObj = TSharedPtr<FJsonObject>;

	bool ReadJsonFile(const FString& Path, FObj& Out)
	{
		FString Text;
		if (!FFileHelper::LoadFileToString(Text, *Path))
		{
			UE_LOG(LogDfl, Error, TEXT("Cannot read data file: %s"), *Path);
			return false;
		}
		TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(Text);
		if (!FJsonSerializer::Deserialize(Reader, Out) || !Out.IsValid())
		{
			UE_LOG(LogDfl, Error, TEXT("Invalid JSON: %s"), *Path);
			return false;
		}
		return true;
	}

	FString Str(const FObj& O, const TCHAR* K) { FString S; O->TryGetStringField(K, S); return S; }
	float Num(const FObj& O, const TCHAR* K) { double D = 0; O->TryGetNumberField(K, D); return static_cast<float>(D); }
	int32 Int(const FObj& O, const TCHAR* K) { double D = 0; O->TryGetNumberField(K, D); return static_cast<int32>(D); }
	bool Bool(const FObj& O, const TCHAR* K) { bool B = false; O->TryGetBoolField(K, B); return B; }

	// Fixed-size numeric arrays, e.g. [x, z] or [r, g, b]. Missing entries stay 0.
	TArray<float> Floats(const FObj& O, const TCHAR* K)
	{
		TArray<float> Out;
		const TArray<TSharedPtr<FJsonValue>>* A = nullptr;
		if (O->TryGetArrayField(K, A))
		{
			for (const TSharedPtr<FJsonValue>& V : *A) { Out.Add(static_cast<float>(V->AsNumber())); }
		}
		while (Out.Num() < 3) { Out.Add(0.f); }
		return Out;
	}
	FVector2D Vec2(const FObj& O, const TCHAR* K) { TArray<float> F = Floats(O, K); return FVector2D(F[0], F[1]); }
	FVector Vec3(const FObj& O, const TCHAR* K) { TArray<float> F = Floats(O, K); return FVector(F[0], F[1], F[2]); }
	FLinearColor Col(const FObj& O, const TCHAR* K) { TArray<float> F = Floats(O, K); return FLinearColor(F[0], F[1], F[2], 1.f); }

	TArray<FString> Strings(const FObj& O, const TCHAR* K)
	{
		TArray<FString> Out;
		const TArray<TSharedPtr<FJsonValue>>* A = nullptr;
		if (O->TryGetArrayField(K, A)) { for (const TSharedPtr<FJsonValue>& V : *A) { Out.Add(V->AsString()); } }
		return Out;
	}

	template <typename T, typename F>
	void ForEachObject(const FObj& O, const TCHAR* K, TArray<T>& Out, F&& Fn)
	{
		const TArray<TSharedPtr<FJsonValue>>* A = nullptr;
		if (!O->TryGetArrayField(K, A)) { return; }
		Out.Reserve(A->Num());
		for (const TSharedPtr<FJsonValue>& V : *A)
		{
			const FObj Item = V->AsObject();
			if (Item.IsValid()) { Fn(Item, Out.AddDefaulted_GetRef()); }
		}
	}
}

FString FDfDatabase::DefaultDataDir()
{
	return FPaths::Combine(FPaths::ProjectContentDir(), TEXT("Data"));
}

bool FDfDatabase::LoadTables(const FString& DataDir)
{
	FObj Root;
	if (!ReadJsonFile(FPaths::Combine(DataDir, TEXT("aircraft_types.json")), Root)) { return false; }
	AircraftTypes.Reset();
	ForEachObject(Root, TEXT("aircraft_types"), AircraftTypes, [](const FObj& J, FDfAircraftType& T)
	{
		T.Id = Str(J, TEXT("id")); T.Label = Str(J, TEXT("label")); T.Model = Str(J, TEXT("model"));
		T.bHeavy = Bool(J, TEXT("heavy")); T.bSuper = Bool(J, TEXT("super"));
		T.ApproachSpeedKts = Num(J, TEXT("approach_speed_kts"));
		T.WingspanM = Num(J, TEXT("wingspan_m")); T.LengthM = Num(J, TEXT("length_m"));
	});

	if (!ReadJsonFile(FPaths::Combine(DataDir, TEXT("airlines.json")), Root)) { return false; }
	Airlines.Reset();
	ForEachObject(Root, TEXT("airlines"), Airlines, [](const FObj& J, FDfAirline& A)
	{
		A.Icao = Str(J, TEXT("icao")); A.Name = Str(J, TEXT("name")); A.Callsign = Str(J, TEXT("callsign"));
		A.Primary = Col(J, TEXT("primary_rgb")); A.Secondary = Col(J, TEXT("secondary_rgb")); A.Tail = Col(J, TEXT("tail_rgb"));
		A.bCargo = Bool(J, TEXT("is_cargo"));
		A.Fleet = Strings(J, TEXT("fleet")); A.Regions = Strings(J, TEXT("regions"));
	});

	if (!ReadJsonFile(FPaths::Combine(DataDir, TEXT("airports_index.json")), Root)) { return false; }
	AirportIndex.Reset();
	ForEachObject(Root, TEXT("airports"), AirportIndex, [](const FObj& J, FDfAirportSummary& S)
	{
		S.Icao = Str(J, TEXT("icao")); S.Iata = Str(J, TEXT("iata")); S.Name = Str(J, TEXT("name"));
		S.City = Str(J, TEXT("city")); S.Country = Str(J, TEXT("country")); S.Region = Str(J, TEXT("region"));
		S.Difficulty = Int(J, TEXT("difficulty")); S.UnlockCost = Int(J, TEXT("unlock_cost"));
		S.NumRunways = Int(J, TEXT("runways")); S.NumTowers = Int(J, TEXT("towers"));
		S.bHasRealGeo = Bool(J, TEXT("has_real_geo"));
	});
	return true;
}

bool FDfDatabase::LoadAirport(const FString& DataDir, const FString& Icao, FDfAirport& Out)
{
	FObj J;
	if (!ReadJsonFile(FPaths::Combine(DataDir, TEXT("Airports"), Icao.ToUpper() + TEXT(".json")), J)) { return false; }

	Out = FDfAirport();
	Out.Icao = Str(J, TEXT("icao")); Out.Iata = Str(J, TEXT("iata")); Out.Name = Str(J, TEXT("name"));
	Out.City = Str(J, TEXT("city")); Out.Country = Str(J, TEXT("country")); Out.Region = Str(J, TEXT("region"));
	Out.Difficulty = Int(J, TEXT("difficulty")); Out.UnlockCost = Int(J, TEXT("unlock_cost"));
	Out.LatitudeDeg = Num(J, TEXT("latitude_deg")); Out.ElevationFt = Int(J, TEXT("elevation_ft"));
	Out.Description = Str(J, TEXT("description")); Out.FamousFor = Str(J, TEXT("famous_for"));
	Out.SpecialFeature = Str(J, TEXT("special_feature")); Out.bHasRealGeo = Bool(J, TEXT("has_real_geo"));

	ForEachObject(J, TEXT("runways"), Out.Runways, [](const FObj& R, FDfRunway& D)
	{
		D.Name = Str(R, TEXT("name")); D.DesignatorA = Str(R, TEXT("designator_a")); D.DesignatorB = Str(R, TEXT("designator_b"));
		D.HeadingDeg = Num(R, TEXT("heading_deg")); D.CenterM = Vec2(R, TEXT("center"));
		D.LengthM = Num(R, TEXT("length_m")); D.WidthM = Num(R, TEXT("width_m"));
		D.bHasIls = Bool(R, TEXT("has_ils")); D.SimultaneousPair = Str(R, TEXT("simultaneous_pair"));
		D.SteepApproachDeg = Num(R, TEXT("steep_approach_deg")); D.bCurvedApproach = Bool(R, TEXT("curved_approach"));
		D.NodeA = Str(R, TEXT("node_a")); D.NodeB = Str(R, TEXT("node_b"));
	});
	ForEachObject(J, TEXT("taxi_nodes"), Out.TaxiNodes, [](const FObj& N, FDfTaxiNode& D)
	{
		D.Id = Str(N, TEXT("id")); D.PosM = Vec2(N, TEXT("pos")); D.Kind = Str(N, TEXT("kind"));
		D.HeadingDeg = Num(N, TEXT("heading_deg")); D.bCargo = Bool(N, TEXT("is_cargo"));
	});
	ForEachObject(J, TEXT("taxi_edges"), Out.TaxiEdges, [](const FObj& E, FDfTaxiEdge& D)
	{
		D.From = Str(E, TEXT("from")); D.To = Str(E, TEXT("to")); D.Taxiway = Str(E, TEXT("taxiway"));
	});
	ForEachObject(J, TEXT("terminals"), Out.Terminals, [](const FObj& T, FDfTerminal& D)
	{
		D.Name = Str(T, TEXT("name")); D.CenterM = Vec2(T, TEXT("center")); D.SizeM = Vec3(T, TEXT("size"));
		D.YawDeg = Num(T, TEXT("yaw_deg")); D.Style = Str(T, TEXT("style")); D.Color = Col(T, TEXT("color"));
	});
	ForEachObject(J, TEXT("towers"), Out.Towers, [](const FObj& T, FDfTower& D)
	{
		D.Id = Str(T, TEXT("id")); D.Name = Str(T, TEXT("name")); D.PosM = Vec3(T, TEXT("pos"));
		D.CabHeightM = Num(T, TEXT("cab_height_m")); D.CabRadiusM = Num(T, TEXT("cab_radius_m")); D.bPrimary = Bool(T, TEXT("is_primary"));
	});
	ForEachObject(J, TEXT("landmarks"), Out.Landmarks, [](const FObj& L, FDfLandmark& D)
	{
		D.Kind = Str(L, TEXT("kind")); D.CenterM = Vec2(L, TEXT("center")); D.SizeM = Vec3(L, TEXT("size")); D.YawDeg = Num(L, TEXT("yaw_deg"));
	});
	return true;
}

void UDfDataSubsystem::Initialize(FSubsystemCollectionBase& Collection)
{
	Super::Initialize(Collection);
	DataDir = FDfDatabase::DefaultDataDir();
	if (Db.LoadTables(DataDir))
	{
		UE_LOG(LogDfl, Log, TEXT("Loaded %d airports, %d airlines, %d aircraft types from %s"),
			Db.AirportIndex.Num(), Db.Airlines.Num(), Db.AircraftTypes.Num(), *DataDir);
	}
}

const FDfAirport* UDfDataSubsystem::FindAirport(const FString& Icao)
{
	const FString Key = Icao.ToUpper();
	if (const FDfAirport* Hit = AirportCache.Find(Key)) { return Hit; }
	FDfAirport Loaded;
	if (!FDfDatabase::LoadAirport(DataDir, Key, Loaded)) { return nullptr; }
	return &AirportCache.Add(Key, MoveTemp(Loaded));
}

bool UDfDataSubsystem::GetAirport(const FString& Icao, FDfAirport& OutAirport)
{
	if (const FDfAirport* A = FindAirport(Icao)) { OutAirport = *A; return true; }
	return false;
}

const FDfAirline* UDfDataSubsystem::FindAirline(const FString& Icao) const
{
	return Db.Airlines.FindByPredicate([&](const FDfAirline& A) { return A.Icao == Icao; });
}

const FDfAircraftType* UDfDataSubsystem::FindAircraftType(const FString& Id) const
{
	return Db.AircraftTypes.FindByPredicate([&](const FDfAircraftType& T) { return T.Id == Id; });
}
