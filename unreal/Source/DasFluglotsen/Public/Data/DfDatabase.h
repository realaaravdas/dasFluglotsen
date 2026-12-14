#pragma once

#include "CoreMinimal.h"
#include "Data/DfData.h"
#include "Subsystems/GameInstanceSubsystem.h"
#include "DfDatabase.generated.h"

/** Plain C++ loader for the exported JSON tables. Usable from tests and tools without a running game. */
struct DASFLUGLOTSEN_API FDfDatabase
{
	TArray<FDfAircraftType> AircraftTypes;
	TArray<FDfAirline> Airlines;
	TArray<FDfAirportSummary> AirportIndex;

	/** Reads aircraft_types.json, airlines.json and airports_index.json from DataDir. */
	bool LoadTables(const FString& DataDir);

	/** Reads DataDir/Airports/<ICAO>.json. */
	static bool LoadAirport(const FString& DataDir, const FString& Icao, FDfAirport& Out);

	static FString DefaultDataDir();
};

/** Game-wide access to the static data (airports, airlines, aircraft). Airports are parsed lazily and cached. */
UCLASS()
class DASFLUGLOTSEN_API UDfDataSubsystem : public UGameInstanceSubsystem
{
	GENERATED_BODY()
public:
	virtual void Initialize(FSubsystemCollectionBase& Collection) override;

	UFUNCTION(BlueprintCallable, Category = "Dfl|Data")
	bool GetAirport(const FString& Icao, FDfAirport& OutAirport);

	UFUNCTION(BlueprintPure, Category = "Dfl|Data")
	const TArray<FDfAirportSummary>& GetAirportIndex() const { return Db.AirportIndex; }

	UFUNCTION(BlueprintPure, Category = "Dfl|Data")
	const TArray<FDfAirline>& GetAirlines() const { return Db.Airlines; }

	UFUNCTION(BlueprintPure, Category = "Dfl|Data")
	const TArray<FDfAircraftType>& GetAircraftTypes() const { return Db.AircraftTypes; }

	/** C++ access without copying. Returns null if the airport is unknown. */
	const FDfAirport* FindAirport(const FString& Icao);
	const FDfAirline* FindAirline(const FString& Icao) const;
	const FDfAircraftType* FindAircraftType(const FString& Id) const;

private:
	FDfDatabase Db;
	FString DataDir;
	TMap<FString, FDfAirport> AirportCache;
};
