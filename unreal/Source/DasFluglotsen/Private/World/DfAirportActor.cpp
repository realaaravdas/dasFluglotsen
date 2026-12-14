#include "World/DfAirportActor.h"
#include "DasFluglotsen.h"
#include "Data/DfDatabase.h"
#include "Data/DfGeo.h"
#include "World/DfMeshBuilder.h"
#include "Materials/MaterialInterface.h"
#include "Look/DfLookMaterials.h"
#include "ProceduralMeshComponent.h"
#include "HAL/PlatformTime.h"
#include "Engine/Engine.h"

using namespace DfMesh;

namespace
{
	enum ESection : int32 { SecTerrain = 0, SecPavement, SecMarkings, SecRoads, SecBuildings, SecCount };

	uint32 HashU(uint32 X) { X ^= X >> 16; X *= 0x7feb352dU; X ^= X >> 15; X *= 0x846ca68bU; X ^= X >> 16; return X; }
	float Rand01(uint32 Seed) { return (HashU(Seed) & 0xFFFFFF) / static_cast<float>(0x1000000); }

	FColor WallColor(uint32 Seed, uint8 Kind)
	{
		static const float Palette[][3] = { {0.34f, 0.32f, 0.30f}, {0.46f, 0.43f, 0.39f}, {0.26f, 0.28f, 0.31f}, {0.50f, 0.45f, 0.37f}, {0.40f, 0.40f, 0.41f}, {0.55f, 0.52f, 0.48f} };
		if (Kind == DfGeo::PolyTerminal) { return Col(0.42f, 0.45f, 0.50f); }
		if (Kind == DfGeo::PolyHangar) { return Col(0.30f, 0.31f, 0.31f); }
		if (Kind == DfGeo::PolyParking) { return Col(0.36f, 0.36f, 0.35f); }
		const float* C = Palette[HashU(Seed) % UE_ARRAY_COUNT(Palette)];
		const float V = 0.9f + 0.2f * Rand01(Seed * 7u + 1u);
		return Col(C[0] * V, C[1] * V, C[2] * V);
	}
	FColor RoofColor(uint32 Seed, uint8 Kind)
	{
		if (Kind == DfGeo::PolyTerminal) { return Col(0.22f, 0.23f, 0.25f); }
		const float V = 0.8f + 0.4f * Rand01(Seed * 13u + 5u);
		return Col(0.14f * V, 0.14f * V, 0.15f * V);
	}

	FColor TerrainColor(const FDfTerrain& Ter, float X, float Z)
	{
		float R = 0, G = 0, B = 0, A = 0;
		FLinearColor Grass(0.085f, 0.15f, 0.05f);
		if (!Ter.Lc || !Ter.Lc->Sample(X, Z, R, G, B, A))
		{
			return Ter.IsWater(X, Z) ? Col(0.02f, 0.06f, 0.10f) : Grass.ToFColor(false);
		}
		if (G > 0.5f) { return Col(0.02f, 0.06f, 0.10f); }
		FLinearColor C = Grass;
		C = FMath::Lerp(C, FLinearColor(0.025f, 0.07f, 0.03f), FMath::Clamp(R, 0.f, 1.f));  // forest
		C = FMath::Lerp(C, FLinearColor(0.22f, 0.21f, 0.20f), FMath::Clamp(B, 0.f, 1.f));   // built-up
		C = FMath::Lerp(C, FLinearColor(0.26f, 0.22f, 0.09f), FMath::Clamp(A, 0.f, 1.f) * 0.8f); // farmland
		return C.ToFColor(false);
	}
}

ADfAirportActor::ADfAirportActor()
{
	PrimaryActorTick.bCanEverTick = false;
	Mesh = CreateDefaultSubobject<UProceduralMeshComponent>(TEXT("AirportMesh"));
	Mesh->bUseAsyncCooking = false;
	Mesh->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	SetRootComponent(Mesh);
}

void ADfAirportActor::BeginPlay()
{
	Super::BeginPlay();
	BuildAll();
}

void ADfAirportActor::Rebuild()
{
	BuildAll();
}

bool ADfAirportActor::ComputeTowerEye(const FDfAirport& InAirport, FVector& OutLocation)
{
	const FDfTower* Best = nullptr;
	for (const FDfTower& T : InAirport.Towers) { if (T.bPrimary) { Best = &T; break; } }
	if (!Best && InAirport.Towers.Num() > 0) { Best = &InAirport.Towers[0]; }
	if (!Best) { return false; }
	// Tower position is stored as (east, 0, south); the cab eye is 1.6 m above the cab height (as in the Rust drone/camera code).
	OutLocation = P(Best->PosM.X, Best->PosM.Z, Best->CabHeightM + 1.6);
	return true;
}

FVector ADfAirportActor::GetTowerEyeLocation() const
{
	FVector Eye = FVector(0, 0, 3000);
	ComputeTowerEye(Airport, Eye);
	return GetActorTransform().TransformPosition(Eye);
}

UMaterialInterface* ADfAirportActor::ResolveMaterial() const
{
	if (MaterialOverride) { return MaterialOverride; }
	static const TCHAR* Candidates[] =
	{
		TEXT("/Game/Materials/M_DfVertexColor.M_DfVertexColor"),                              // made by Tools/setup_editor.py (lit, two-sided)
		TEXT("/Engine/EngineDebugMaterials/VertexColorMaterial.VertexColorMaterial"),          // engine fallbacks (unlit)
		TEXT("/Engine/EngineDebugMaterials/VertexColorViewMode_ColorOnly.VertexColorViewMode_ColorOnly"),
	};
	for (const TCHAR* Path : Candidates)
	{
		if (UMaterialInterface* M = LoadObject<UMaterialInterface>(nullptr, Path))
		{
			UE_LOG(LogDfl, Log, TEXT("Airport material: %s"), Path);
			return M;
		}
	}
	return nullptr;
}

void ADfAirportActor::BuildAll()
{
	const double T0 = FPlatformTime::Seconds();
	Mesh->ClearAllMeshSections();

	if (!FDfDatabase::LoadAirport(FDfDatabase::DefaultDataDir(), Icao, Airport))
	{
		UE_LOG(LogDfl, Error, TEXT("Cannot load airport %s"), *Icao);
		return;
	}

	// ---- inputs ----
	const float ElevM = Airport.ElevationFt * 0.3048f;
	FDfGeoData Geo; FDfDem Dem; FDfLandCover Lc;
	const bool bGeo = FDfGeoLoader::LoadGeo(Icao, Geo);
	const bool bDem = FDfGeoLoader::LoadDem(Icao, ElevM, Dem);
	const bool bLc = FDfGeoLoader::LoadLandCover(Icao, Lc);
	if (!bGeo)
	{
		UE_LOG(LogDfl, Warning, TEXT("%s: no baked geometry (run Tools/sync_assets); drawing runways/terminals from the airport table only."), *Icao);
	}
	FDfTerrain Ter; Ter.ElevM = ElevM; Ter.Relief = TerrainRelief; Ter.Dem = bDem ? &Dem : nullptr; Ter.Lc = bLc ? &Lc : nullptr;

	TArray<FSection> S; S.SetNum(SecCount);
	const FVector Up(0, 0, 1);

	// ---- terrain: warped grid, dense near the airport (F-WORLD-03) ----
	{
		const int32 N = FMath::Clamp(TerrainGrid, 65, 1537);
		const float Half = DfGeo::DemSizeM * 0.5f;
		TArray<float> Axis; Axis.SetNumUninitialized(N);
		for (int32 i = 0; i < N; ++i)
		{
			const float s = -1.f + 2.f * i / (N - 1);
			Axis[i] = Half * (0.32f * s + 0.68f * s * s * s);
		}
		TArray<float> H; H.SetNumUninitialized(N * N);
		for (int32 j = 0; j < N; ++j) { for (int32 i = 0; i < N; ++i) { H[j * N + i] = Ter.Ground(Axis[i], Axis[j]) - 0.14f; } }

		{
			float Lo = TNumericLimits<float>::Max(), Hi = -TNumericLimits<float>::Max(); int32 Above100 = 0;
			for (float V : H) { Lo = FMath::Min(Lo, V); Hi = FMath::Max(Hi, V); if (V > 100.f) { ++Above100; } }
			UE_LOG(LogDfl, Log, TEXT("%s terrain heights: min %.1f m, max %.1f m, %d vertices above 100 m (field elevation %.1f m)"), *Icao, Lo, Hi, Above100, ElevM);
		}
		FSection& T = S[SecTerrain];
		T.V.Reserve(N * N); T.N.Reserve(N * N); T.C.Reserve(N * N); T.UV.Reserve(N * N); T.T.Reserve((N - 1) * (N - 1) * 6);
		for (int32 j = 0; j < N; ++j)
		{
			for (int32 i = 0; i < N; ++i)
			{
				const int32 i0 = FMath::Max(i - 1, 0), i1 = FMath::Min(i + 1, N - 1), j0 = FMath::Max(j - 1, 0), j1 = FMath::Min(j + 1, N - 1);
				const float Dx = (H[j * N + i1] - H[j * N + i0]) / FMath::Max(Axis[i1] - Axis[i0], 0.01f);
				const float Dz = (H[j1 * N + i] - H[j0 * N + i]) / FMath::Max(Axis[j1] - Axis[j0], 0.01f);
				const FVector Nrm = FVector(-Dx, -Dz, 1.0).GetSafeNormal();
				T.Add(P(Axis[i], Axis[j], H[j * N + i]), Nrm, TerrainColor(Ter, Axis[i], Axis[j]));
			}
		}
		for (int32 j = 0; j + 1 < N; ++j)
		{
			for (int32 i = 0; i + 1 < N; ++i)
			{
				const int32 A = j * N + i, B = A + 1, C = A + N + 1, D = A + N;
				T.Tri(A, B, C, Up); T.Tri(A, C, D, Up);
			}
		}
		// Sea beyond the DEM edge.
		if (bDem)
		{
			const float Y = Ter.SeaY() - 0.6f; const float E = 60000.f;
			const FColor W = Col(0.02f, 0.06f, 0.10f);
			const int32 A = T.Add(P(-E, -E, Y), Up, W), B = T.Add(P(E, -E, Y), Up, W), C = T.Add(P(E, E, Y), Up, W), D = T.Add(P(-E, E, Y), Up, W);
			T.Quad(A, B, C, D, Up);
		}
	}

	// ---- real-world vector geometry ----
	int32 NBuild = 0, NLines = 0, NPolys = 0;
	if (bGeo)
	{
		const FColor Runway = Col(0.030f, 0.030f, 0.033f), Taxiway = Col(0.055f, 0.055f, 0.058f), Taxilane = Col(0.07f, 0.07f, 0.073f);
		const FColor Apron = Col(0.12f, 0.12f, 0.12f), Parking = Col(0.09f, 0.09f, 0.09f);
		const FColor RoadMajor = Col(0.045f, 0.045f, 0.05f), RoadMinor = Col(0.065f, 0.065f, 0.07f), Service = Col(0.085f, 0.085f, 0.09f), Rail = Col(0.06f, 0.05f, 0.04f);
		const FColor Bridge = Col(0.16f, 0.16f, 0.16f);

		for (const FDfGeoPoly& Poly : Geo.Polys)
		{
			if (Poly.Pts.Num() < 3) { continue; }
			++NPolys;
			if (Poly.Kind == DfGeo::PolyApron) { AddFlatPoly(S[SecPavement], Poly.Pts, Ter, 0.02f, Apron); continue; }
			if (Poly.Kind == DfGeo::PolyParking && Poly.Height <= 0.f) { AddFlatPoly(S[SecPavement], Poly.Pts, Ter, 0.02f, Parking); continue; }
			if (Poly.Pts[0].Size() > BuildingRadiusM && Poly.Kind == DfGeo::PolyBuilding) { continue; }
			const uint32 Seed = static_cast<uint32>(Poly.Pts[0].X * 31.f + Poly.Pts[0].Y * 17.f) ^ static_cast<uint32>(Poly.Pts.Num() * 2654435761u);
			const float Height = Poly.Height > 0.f ? Poly.Height : 6.f;
			AddBuilding(S[SecBuildings], Poly.Pts, Height, Ter, WallColor(Seed, Poly.Kind), RoofColor(Seed, Poly.Kind));
			++NBuild;
		}
		for (const FDfGeoLine& Line : Geo.Lines)
		{
			if (Line.Pts.Num() < 2) { continue; }
			const bool bRoad = Line.Kind == DfGeo::LineRoadMajor || Line.Kind == DfGeo::LineRoadMinor || Line.Kind == DfGeo::LineService || Line.Kind == DfGeo::LineRail;
			if (bRoad && Line.Pts[0].Size() > RoadRadiusM) { continue; }
			++NLines;
			const FColor Bridgey = Line.Level > 0 ? Bridge : FColor();
			switch (Line.Kind)
			{
			case DfGeo::LineRunway:   AddRibbon(S[SecPavement], Line.Pts, Line.Width, Ter, 0.035f, 0, Runway); break;
			case DfGeo::LineTaxiway:  AddRibbon(S[SecPavement], Line.Pts, Line.Width, Ter, 0.035f, 0, Taxiway); break;
			case DfGeo::LineTaxilane: AddRibbon(S[SecPavement], Line.Pts, Line.Width, Ter, 0.030f, 0, Taxilane); break;
			case DfGeo::LineJetbridge: AddRibbon(S[SecPavement], Line.Pts, FMath::Max(Line.Width, 3.f), Ter, 4.5f, 0, Col(0.5f, 0.5f, 0.52f)); break;
			case DfGeo::LineRoadMajor: AddRibbon(S[SecRoads], Line.Pts, Line.Width, Ter, 0.16f, Line.Level, Line.Level ? Bridgey : RoadMajor); break;
			case DfGeo::LineRoadMinor: AddRibbon(S[SecRoads], Line.Pts, Line.Width, Ter, 0.12f, Line.Level, Line.Level ? Bridgey : RoadMinor); break;
			case DfGeo::LineService:   AddRibbon(S[SecRoads], Line.Pts, Line.Width, Ter, 0.08f, Line.Level, Line.Level ? Bridgey : Service); break;
			case DfGeo::LineRail:      AddRibbon(S[SecRoads], Line.Pts, FMath::Max(Line.Width, 2.5f), Ter, 0.06f, Line.Level, Rail); break;
			default: break;
			}
		}
	}

	// ---- runway markings + fallback layout from the airport table (works for every airport) ----
	{
		const FColor White = Col(0.8f, 0.8f, 0.78f);
		const FColor Asphalt = Col(0.030f, 0.030f, 0.033f);
		for (const FDfRunway& Rw : Airport.Runways)
		{
			const double H = FMath::DegreesToRadians(Rw.HeadingDeg);
			const FVector2D Dir(FMath::Sin(H), -FMath::Cos(H)); // (east, south)
			const FVector2D C = Rw.CenterM;
			const double Half = Rw.LengthM * 0.5;
			if (!bGeo)
			{
				TArray<FVector2D> Line = { C - Dir * Half, C + Dir * Half };
				AddRibbon(S[SecPavement], Line, Rw.WidthM, Ter, 0.035f, 0, Asphalt, 200.f);
			}
			// centreline dashes (30 m on, 20 m off), with thresholds kept clear (first/last 60 m)
			for (double D = -Half + 60.0; D + 30.0 < Half - 60.0; D += 50.0)
			{
				TArray<FVector2D> Dash = { C + Dir * D, C + Dir * (D + 30.0) };
				AddRibbon(S[SecMarkings], Dash, 0.9f, Ter, 0.06f, 0, White, 100.f);
			}
			// threshold bars at both ends
			for (int32 End = 0; End < 2; ++End)
			{
				const FVector2D Origin = C + Dir * (End == 0 ? -Half + 8.0 : Half - 8.0);
				const FVector2D Perp(-Dir.Y, Dir.X);
				for (int32 k = -4; k <= 4; ++k)
				{
					if (k == 0) { continue; }
					const FVector2D Pos = Origin + Perp * (k * Rw.WidthM / 10.0);
					TArray<FVector2D> Bar = { Pos - Dir * 6.0, Pos + Dir * 6.0 };
					AddRibbon(S[SecMarkings], Bar, 1.2f, Ter, 0.06f, 0, White, 100.f);
				}
			}
		}
		if (!bGeo)
		{
			for (const FDfTerminal& Tm : Airport.Terminals)
			{
				const FLinearColor C = Tm.Color;
				AddBox(S[SecBuildings], Tm.CenterM.X, Tm.CenterM.Y, Tm.SizeM.X, Tm.SizeM.Y, Tm.SizeM.Z, Tm.YawDeg, 0.f, FLinearColor(C.R * 0.5f, C.G * 0.5f, C.B * 0.5f).ToFColor(false), Col(0.2f, 0.2f, 0.22f));
			}
		}
		// Control towers (simple shaft + cab) so the player can see where they stand.
		for (const FDfTower& Tw : Airport.Towers)
		{
			TArray<FVector2D> Shaft;
			const double R = 4.0;
			for (int32 k = 0; k < 12; ++k)
			{
				const double A = k * 2.0 * PI / 12.0;
				Shaft.Add(FVector2D(Tw.PosM.X + R * FMath::Cos(A), Tw.PosM.Z + R * FMath::Sin(A)));
			}
			AddBuilding(S[SecBuildings], Shaft, FMath::Max(Tw.CabHeightM - 4.f, 5.f), Ter, Col(0.62f, 0.62f, 0.60f), Col(0.3f, 0.3f, 0.3f));
		}
	}

	// ---- push sections ----
	UMaterialInterface* Mat = ResolveMaterial();
	if (!Mat)
	{
		UE_LOG(LogDfl, Error, TEXT("No vertex-colour material found: geometry will show the grey placeholder grid. Run Tools/setup_editor.py."));
		if (GEngine) { GEngine->AddOnScreenDebugMessage(-1, 30.f, FColor::Red, TEXT("dasFluglotsen: no vertex-colour material found (run Tools > Execute Python Script > setup_editor.py)")); }
	}
	int64 Verts = 0;
	for (int32 i = 0; i < SecCount; ++i)
	{
		if (S[i].IsEmpty()) { continue; }
		Mesh->CreateMeshSection(i, S[i].V, S[i].T, S[i].N, S[i].UV, S[i].C, TArray<FProcMeshTangent>(), false);
		if (Mat) { Mesh->SetMaterial(i, DfLook::AirportSectionMaterial(i, Mat)); }
		Verts += S[i].V.Num();
	}
	UE_LOG(LogDfl, Log, TEXT("Built %s: %lld vertices, %d buildings, %d lines, %d polys in %.2f s"), *Icao, Verts, NBuild, NLines, NPolys, FPlatformTime::Seconds() - T0);
}
