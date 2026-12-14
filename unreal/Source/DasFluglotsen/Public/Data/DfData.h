#pragma once

#include "CoreMinimal.h"
#include "DfData.generated.h"

// Static game data exported from the Rust game by Tools/export_data (see unreal/README.md).
// Positions are kept in the Rust frame (metres, [east, south]); convert with UDfCoordinates.

USTRUCT(BlueprintType)
struct FDfAircraftType
{
	GENERATED_BODY()
	UPROPERTY(BlueprintReadOnly) FString Id;
	UPROPERTY(BlueprintReadOnly) FString Label;   // ICAO type designator shown to the player, e.g. "B738"
	UPROPERTY(BlueprintReadOnly) FString Model;   // name of the authored glb in assets/models
	UPROPERTY(BlueprintReadOnly) bool bHeavy = false;
	UPROPERTY(BlueprintReadOnly) bool bSuper = false;
	UPROPERTY(BlueprintReadOnly) float ApproachSpeedKts = 0.f;
	UPROPERTY(BlueprintReadOnly) float WingspanM = 0.f;
	UPROPERTY(BlueprintReadOnly) float LengthM = 0.f;
};

USTRUCT(BlueprintType)
struct FDfAirline
{
	GENERATED_BODY()
	UPROPERTY(BlueprintReadOnly) FString Icao;
	UPROPERTY(BlueprintReadOnly) FString Name;
	UPROPERTY(BlueprintReadOnly) FString Callsign;
	UPROPERTY(BlueprintReadOnly) FLinearColor Primary = FLinearColor::White;
	UPROPERTY(BlueprintReadOnly) FLinearColor Secondary = FLinearColor::White;
	UPROPERTY(BlueprintReadOnly) FLinearColor Tail = FLinearColor::White;
	UPROPERTY(BlueprintReadOnly) bool bCargo = false;
	UPROPERTY(BlueprintReadOnly) TArray<FString> Fleet;    // FDfAircraftType::Id values
	UPROPERTY(BlueprintReadOnly) TArray<FString> Regions;  // US, UK, Sweden, Switzerland, Germany, India, ChinaHK, Global
};

USTRUCT(BlueprintType)
struct FDfRunway
{
	GENERATED_BODY()
	UPROPERTY(BlueprintReadOnly) FString Name;
	UPROPERTY(BlueprintReadOnly) FString DesignatorA;
	UPROPERTY(BlueprintReadOnly) FString DesignatorB;
	UPROPERTY(BlueprintReadOnly) float HeadingDeg = 0.f;   // compass heading toward DesignatorA
	UPROPERTY(BlueprintReadOnly) FVector2D CenterM = FVector2D::ZeroVector; // (east, south)
	UPROPERTY(BlueprintReadOnly) float LengthM = 0.f;
	UPROPERTY(BlueprintReadOnly) float WidthM = 0.f;
	UPROPERTY(BlueprintReadOnly) bool bHasIls = false;
	UPROPERTY(BlueprintReadOnly) FString SimultaneousPair;
	UPROPERTY(BlueprintReadOnly) float SteepApproachDeg = 3.f;
	UPROPERTY(BlueprintReadOnly) bool bCurvedApproach = false;
	UPROPERTY(BlueprintReadOnly) FString NodeA;
	UPROPERTY(BlueprintReadOnly) FString NodeB;
};

USTRUCT(BlueprintType)
struct FDfTaxiNode
{
	GENERATED_BODY()
	UPROPERTY(BlueprintReadOnly) FString Id;
	UPROPERTY(BlueprintReadOnly) FVector2D PosM = FVector2D::ZeroVector; // (east, south)
	UPROPERTY(BlueprintReadOnly) FString Kind; // Gate, RemoteStand, DeIcePad, Taxi, HoldShort, RunwayEnd
	UPROPERTY(BlueprintReadOnly) float HeadingDeg = 0.f;
	UPROPERTY(BlueprintReadOnly) bool bCargo = false;
};

USTRUCT(BlueprintType)
struct FDfTaxiEdge
{
	GENERATED_BODY()
	UPROPERTY(BlueprintReadOnly) FString From;
	UPROPERTY(BlueprintReadOnly) FString To;
	UPROPERTY(BlueprintReadOnly) FString Taxiway;
};

USTRUCT(BlueprintType)
struct FDfTerminal
{
	GENERATED_BODY()
	UPROPERTY(BlueprintReadOnly) FString Name;
	UPROPERTY(BlueprintReadOnly) FVector2D CenterM = FVector2D::ZeroVector;
	UPROPERTY(BlueprintReadOnly) FVector SizeM = FVector::ZeroVector; // width, height, depth
	UPROPERTY(BlueprintReadOnly) float YawDeg = 0.f;
	UPROPERTY(BlueprintReadOnly) FString Style;
	UPROPERTY(BlueprintReadOnly) FLinearColor Color = FLinearColor::White;
};

USTRUCT(BlueprintType)
struct FDfTower
{
	GENERATED_BODY()
	UPROPERTY(BlueprintReadOnly) FString Id;
	UPROPERTY(BlueprintReadOnly) FString Name;
	UPROPERTY(BlueprintReadOnly) FVector PosM = FVector::ZeroVector; // (east, up, south) as stored by Rust
	UPROPERTY(BlueprintReadOnly) float CabHeightM = 0.f;
	UPROPERTY(BlueprintReadOnly) float CabRadiusM = 0.f;
	UPROPERTY(BlueprintReadOnly) bool bPrimary = false;
};

USTRUCT(BlueprintType)
struct FDfLandmark
{
	GENERATED_BODY()
	UPROPERTY(BlueprintReadOnly) FString Kind;
	UPROPERTY(BlueprintReadOnly) FVector2D CenterM = FVector2D::ZeroVector;
	UPROPERTY(BlueprintReadOnly) FVector SizeM = FVector::ZeroVector;
	UPROPERTY(BlueprintReadOnly) float YawDeg = 0.f;
};

USTRUCT(BlueprintType)
struct FDfAirportSummary
{
	GENERATED_BODY()
	UPROPERTY(BlueprintReadOnly) FString Icao;
	UPROPERTY(BlueprintReadOnly) FString Iata;
	UPROPERTY(BlueprintReadOnly) FString Name;
	UPROPERTY(BlueprintReadOnly) FString City;
	UPROPERTY(BlueprintReadOnly) FString Country;
	UPROPERTY(BlueprintReadOnly) FString Region;
	UPROPERTY(BlueprintReadOnly) int32 Difficulty = 1;
	UPROPERTY(BlueprintReadOnly) int32 UnlockCost = 0;
	UPROPERTY(BlueprintReadOnly) int32 NumRunways = 0;
	UPROPERTY(BlueprintReadOnly) int32 NumTowers = 0;
	UPROPERTY(BlueprintReadOnly) bool bHasRealGeo = false;
};

USTRUCT(BlueprintType)
struct FDfAirport
{
	GENERATED_BODY()
	UPROPERTY(BlueprintReadOnly) FString Icao;
	UPROPERTY(BlueprintReadOnly) FString Iata;
	UPROPERTY(BlueprintReadOnly) FString Name;
	UPROPERTY(BlueprintReadOnly) FString City;
	UPROPERTY(BlueprintReadOnly) FString Country;
	UPROPERTY(BlueprintReadOnly) FString Region;
	UPROPERTY(BlueprintReadOnly) int32 Difficulty = 1;
	UPROPERTY(BlueprintReadOnly) int32 UnlockCost = 0;
	UPROPERTY(BlueprintReadOnly) float LatitudeDeg = 0.f;
	UPROPERTY(BlueprintReadOnly) int32 ElevationFt = 0;
	UPROPERTY(BlueprintReadOnly) FString Description;
	UPROPERTY(BlueprintReadOnly) FString FamousFor;
	UPROPERTY(BlueprintReadOnly) FString SpecialFeature;
	UPROPERTY(BlueprintReadOnly) bool bHasRealGeo = false;
	UPROPERTY(BlueprintReadOnly) TArray<FDfRunway> Runways;
	UPROPERTY(BlueprintReadOnly) TArray<FDfTaxiNode> TaxiNodes;
	UPROPERTY(BlueprintReadOnly) TArray<FDfTaxiEdge> TaxiEdges;
	UPROPERTY(BlueprintReadOnly) TArray<FDfTerminal> Terminals;
	UPROPERTY(BlueprintReadOnly) TArray<FDfTower> Towers;
	UPROPERTY(BlueprintReadOnly) TArray<FDfLandmark> Landmarks;

	bool HasShuttle() const { return Towers.Num() > 1; }
};
