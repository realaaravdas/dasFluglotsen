#pragma once

#include "CoreMinimal.h"

// Real-world airport geometry baked by tools/bake_airport.py (see FEATURES.md section B1).
// All coordinates are metres in the airport-reference-point frame: x = east, z = south (Rust frame).

namespace DfGeo
{
	enum EPolyKind : uint8 { PolyApron = 0, PolyTerminal = 1, PolyBuilding = 2, PolyHangar = 3, PolyParking = 4 };
	enum ELineKind : uint8 { LineTaxiway = 0, LineTaxilane = 1, LineRoadMajor = 2, LineRoadMinor = 3, LineRail = 4, LineJetbridge = 5, LineService = 6, LineRunway = 7 };
	enum EPointKind : uint8 { PointHold = 0, PointWindsock = 1, PointPapi = 2, PointTree = 3, PointLamp = 4, PointGate = 5 };

	constexpr float DemSizeM = 36000.f;        // full side of the DEM raster
	constexpr float LandCoverHalfExtentM = 6000.f;
}

struct FDfGeoPoly  { uint8 Kind = 0; float Height = 0.f; TArray<FVector2D> Pts; };
struct FDfGeoLine  { uint8 Kind = 0; uint8 Level = 0; float Width = 0.f; TArray<FVector2D> Pts; };
struct FDfGeoPoint { uint8 Kind = 0; float X = 0.f; float Z = 0.f; float HeadingDeg = 0.f; };

struct FDfGeoData
{
	TArray<FDfGeoPoly> Polys;
	TArray<FDfGeoLine> Lines;
	TArray<FDfGeoPoint> Points;
};

/** 16-bit terrain raster. height_m = v / 40 - 200. Row 0 = north edge. */
struct FDfDem
{
	int32 Size = 0;
	TArray<float> Heights; // metres above sea level
	bool IsValid() const { return Size > 1 && Heights.Num() == Size * Size; }
	/** Bilinear sample at (x east, z south) metres from the ARP. */
	float Sample(float X, float Z) const;
};

/** RGBA8 land cover: R forest, G water, B built-up, A farmland. Covers +-6000 m. */
struct FDfLandCover
{
	int32 Size = 0;
	TArray<uint8> Rgba;
	bool IsValid() const { return Size > 1 && Rgba.Num() == Size * Size * 4; }
	/** Returns false outside the raster. Output channels in 0..1. */
	bool Sample(float X, float Z, float& R, float& G, float& B, float& A) const;
};

struct DASFLUGLOTSEN_API FDfGeoLoader
{
	/** Directory holding <ICAO>.geo / _dem.png / _lc.png (Content/Raw/real, filled by Tools/sync_assets). */
	static FString RawDir();
	static bool LoadGeo(const FString& Icao, FDfGeoData& Out);
	/** ExpectedCenterM is the field elevation; it is used to detect the 16-bit byte order of the decoded PNG. */
	static bool LoadDem(const FString& Icao, float ExpectedCenterM, FDfDem& Out);
	static bool LoadLandCover(const FString& Icao, FDfLandCover& Out);
};

/** Ground height model shared by every builder (FEATURES.md F-WORLD-03). Heights are metres relative to the field datum. */
struct FDfTerrain
{
	const FDfDem* Dem = nullptr;
	const FDfLandCover* Lc = nullptr;
	float ElevM = 0.f;
	/** 0 = flat ground at the field elevation everywhere (water stays), 1 = the real DEM hills beyond 4.3 km. */
	float Relief = 1.f;

	float SeaY() const { return -ElevM; }
	bool IsWater(float X, float Z) const;
	float Ground(float X, float Z) const;
};
