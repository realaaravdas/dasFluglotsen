#include "World/DfAirportActor.h"
#include "DasFluglotsen.h"
#include "Data/DfDatabase.h"
#include "Data/DfGeo.h"
#include "World/DfMeshBuilder.h"
#include "Dfl/scatter.h"
#include "Materials/MaterialInterface.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Look/DfLookMaterials.h"
#include "ProceduralMeshComponent.h"
#include "Components/InstancedStaticMeshComponent.h"
#include "Components/HierarchicalInstancedStaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "HAL/PlatformTime.h"
#include "Engine/Engine.h"
#include <vector>

using namespace DfMesh;

namespace
{
	// Logical section kinds. Index = material slot kind for DfLook::AirportSectionMaterial (0..4 are fixed by the Look package;
	// SecWater = 5 is new: the material package should provide MI_DfWater at index 5, see INTEGRATION_gfx_world.md).
	enum ESection : int32 { SecTerrain = 0, SecPavement, SecMarkings, SecRoads, SecBuildings, SecWater, SecCount };

	uint32 HashU(uint32 X) { return dfl::world::hash_u32(X); }
	float Rand01(uint32 Seed) { return dfl::world::rand01(Seed); }

	FColor WallColor(uint32 Seed, uint8 Kind, float HeightM)
	{
		// plaster / brick / concrete / painted render palette (linear)
		static const float Palette[][3] =
		{
			{0.34f, 0.32f, 0.30f}, {0.46f, 0.43f, 0.39f}, {0.26f, 0.28f, 0.31f}, {0.50f, 0.45f, 0.37f}, {0.40f, 0.40f, 0.41f}, {0.55f, 0.52f, 0.48f},
			{0.62f, 0.60f, 0.55f}, {0.30f, 0.15f, 0.10f}, {0.38f, 0.22f, 0.15f}, {0.58f, 0.52f, 0.40f}, {0.45f, 0.50f, 0.52f}, {0.66f, 0.64f, 0.60f}
		};
		if (Kind == DfGeo::PolyTerminal) { return Col(0.42f, 0.45f, 0.50f); }
		if (Kind == DfGeo::PolyHangar) { return Col(0.30f, 0.31f, 0.31f); }
		if (Kind == DfGeo::PolyParking) { return Col(0.36f, 0.36f, 0.35f); }
		if (HeightM > 30.f) { const float Vg = 0.85f + 0.3f * Rand01(Seed * 5u + 3u); return Col(0.20f * Vg, 0.26f * Vg, 0.32f * Vg); } // glazed towers
		const float* Pal = Palette[HashU(Seed) % UE_ARRAY_COUNT(Palette)];
		const float Var = 0.88f + 0.24f * Rand01(Seed * 7u + 1u);
		return Col(Pal[0] * Var, Pal[1] * Var, Pal[2] * Var);
	}
	FColor RoofColor(uint32 Seed, uint8 Kind)
	{
		if (Kind == DfGeo::PolyTerminal) { return Col(0.22f, 0.23f, 0.25f); }
		const float Var = 0.8f + 0.4f * Rand01(Seed * 13u + 5u);
		if (Rand01(Seed * 17u + 9u) < 0.25f) { return Col(0.26f * Var, 0.11f * Var, 0.07f * Var); } // terracotta
		return Col(0.14f * Var, 0.14f * Var, 0.15f * Var);
	}

	// ---------------------------------------------------------------------------------------------------------------
	// Terrain mesh
	// ---------------------------------------------------------------------------------------------------------------
	struct FTerrainCtx
	{
		const FDfTerrain* Ter = nullptr;
		const FDfAirport* Ap = nullptr;
		float Sea = 0.f;
	};

	const float kDirs[8][2] = { {1.f, 0.f}, {0.7071f, 0.7071f}, {0.f, 1.f}, {-0.7071f, 0.7071f}, {-1.f, 0.f}, {-0.7071f, -0.7071f}, {0.f, -1.f}, {0.7071f, -0.7071f} };

	float WaterFraction(const FDfTerrain& Ter, float X, float Z)
	{
		int32 Wet = Ter.IsWater(X, Z) ? 1 : 0, Total = 1;
		for (int32 k = 0; k < 8; ++k)
		{
			Wet += Ter.IsWater(X + kDirs[k][0] * 40.f, Z + kDirs[k][1] * 40.f) ? 1 : 0;
			Wet += Ter.IsWater(X + kDirs[k][0] * 90.f, Z + kDirs[k][1] * 90.f) ? 1 : 0;
			Total += 2;
		}
		return static_cast<float>(Wet) / Total;
	}

	bool NearWater(const FDfTerrain& Ter, float X, float Z, float RadM)
	{
		for (int32 k = 0; k < 8; ++k) { if (Ter.IsWater(X + kDirs[k][0] * RadM, Z + kDirs[k][1] * RadM)) { return true; } }
		return false;
	}

	/** Height of the terrain MESH (relative to the field datum). Land sits 0.14 m under the pavements; water cells slope down from the shore. */
	float MeshHeight(const FTerrainCtx& Ctx, float X, float Z)
	{
		if (Ctx.Ter->IsWater(X, Z))
		{
			const float Frac = WaterFraction(*Ctx.Ter, X, Z);
			return Ctx.Sea - (0.35f + 5.5f * Frac * Frac);
		}
		return Ctx.Ter->Ground(X, Z) - 0.14f;
	}

	bool InAirfield(const FDfAirport& Ap, float X, float Z)
	{
		for (const FDfRunway& Rw : Ap.Runways)
		{
			const double Hd = FMath::DegreesToRadians(Rw.HeadingDeg);
			const double Dx = FMath::Sin(Hd) * Rw.LengthM * 0.5, Dz = -FMath::Cos(Hd) * Rw.LengthM * 0.5;
			if (dfl::world::seg_dist(X, Z, Rw.CenterM.X - Dx, Rw.CenterM.Y - Dz, Rw.CenterM.X + Dx, Rw.CenterM.Y + Dz) < Rw.WidthM * 0.5 + 110.0) { return true; }
		}
		return false;
	}

	/** RGB = base tint, A = surface id (see the contract at the top of DfMeshBuilder.h). */
	FColor TerrainTint(const FTerrainCtx& Ctx, float ProbeM, float X, float Z, float Hgt, float Slope)
	{
		using namespace dfl::world;
		const FDfTerrain& Ter = *Ctx.Ter;
		float R = 0, G = 0, B = 0, A = 0;
		const bool bHaveLc = Ter.Lc && Ter.Lc->Sample(X, Z, R, G, B, A);
		const bool bWater = bHaveLc ? (G > 0.5f) : Ter.IsWater(X, Z);
		if (bWater) { return ColA(0.05f, 0.07f, 0.06f, SurfSeaBed); }
		const bool bInfield = InAirfield(*Ctx.Ap, X, Z);
		if (bInfield) { R = 0.f; B = 0.f; A = 0.f; }
		const bool bShore = (Hgt - Ctx.Sea) < 5.f && NearWater(Ter, X, Z, ProbeM);
		const uint8 Id = classify_surface(R, 0.f, B, A, Slope, bShore);

		FLinearColor C(0.085f, 0.15f, 0.05f);                                                     // grass
		if (bInfield) { C = FLinearColor(0.10f, 0.17f, 0.06f); }                                 // mown airfield grass
		C = FMath::Lerp(C, FLinearColor(0.025f, 0.07f, 0.03f), FMath::Clamp(R, 0.f, 1.f));        // forest
		C = FMath::Lerp(C, FLinearColor(0.22f, 0.21f, 0.20f), FMath::Clamp(B, 0.f, 1.f));         // built-up
		C = FMath::Lerp(C, FLinearColor(0.26f, 0.22f, 0.09f), FMath::Clamp(A, 0.f, 1.f) * 0.8f);  // farmland
		if (Id == SurfSand) { C = FLinearColor(0.30f, 0.26f, 0.17f); }
		if (Id == SurfRock) { C = FMath::Lerp(C, FLinearColor(0.17f, 0.16f, 0.15f), 0.8f); }
		FColor Out = C.ToFColor(false);
		Out.A = Id;
		return Out;
	}

	struct FGrid
	{
		TArray<float> AxX, AxZ, H;
		int32 NX = 0, NZ = 0;
		int32 HoleI0 = 0, HoleI1 = 0;     // cells [HoleI0, HoleI1) in both axes are not emitted (covered by the detail patch)
		bool bSkirtBorder = false;
		bool bSkirtHole = false;
		float ProbeM = 14.f;
		bool CellSkipped(int32 I, int32 J) const { return I >= HoleI0 && I < HoleI1 && J >= HoleI0 && J < HoleI1; }
		float HAt(int32 I, int32 J) const { return H[J * NX + I]; }
	};

	void FillHeights(FGrid& G, const FTerrainCtx& Ctx)
	{
		G.H.SetNumUninitialized(G.NX * G.NZ);
		for (int32 j = 0; j < G.NZ; ++j) { for (int32 i = 0; i < G.NX; ++i) { G.H[j * G.NX + i] = MeshHeight(Ctx, G.AxX[i], G.AxZ[j]); } }
	}

	void AddSkirt(FSection& S, int32 A, int32 B)
	{
		const FVector Drop(0, 0, -400.0);
		const int32 A2 = S.AddFull(S.V[A] + Drop, S.N[A], S.C[A], S.UV[A], FVector(1, 0, 0));
		const int32 B2 = S.AddFull(S.V[B] + Drop, S.N[B], S.C[B], S.UV[B], FVector(1, 0, 0));
		S.TriBoth(A, B, B2);
		S.TriBoth(A, B2, A2);
	}

	/** Emits the grid as TilesPerSide^2 terrain sections (plus matching water sections). Returns triangle count. */
	void EmitGrid(const FGrid& G, const FTerrainCtx& Ctx, int32 TilesPerSide, TArray<FSection>& OutTerrain, TArray<FSection>& OutWater)
	{
		const FVector Up(0, 0, 1);
		for (int32 Tj = 0; Tj < TilesPerSide; ++Tj)
		{
			for (int32 Ti = 0; Ti < TilesPerSide; ++Ti)
			{
				const int32 Ci0 = Ti * (G.NX - 1) / TilesPerSide, Ci1 = (Ti + 1) * (G.NX - 1) / TilesPerSide;
				const int32 Cj0 = Tj * (G.NZ - 1) / TilesPerSide, Cj1 = (Tj + 1) * (G.NZ - 1) / TilesPerSide;
				const int32 Wc = Ci1 - Ci0, Hc = Cj1 - Cj0;
				if (Wc <= 0 || Hc <= 0) { continue; }
				FSection Ter, Wat;
				TArray<int32> Map, WMap;
				Map.Init(-1, (Wc + 1) * (Hc + 1));
				WMap.Init(-1, (Wc + 1) * (Hc + 1));

				auto Vtx = [&](int32 I, int32 J) -> int32
				{
					int32& Slot = Map[(J - Cj0) * (Wc + 1) + (I - Ci0)];
					if (Slot < 0)
					{
						const int32 I0 = FMath::Max(I - 1, 0), I1 = FMath::Min(I + 1, G.NX - 1), J0 = FMath::Max(J - 1, 0), J1 = FMath::Min(J + 1, G.NZ - 1);
						const float Dx = (G.HAt(I1, J) - G.HAt(I0, J)) / FMath::Max(G.AxX[I1] - G.AxX[I0], 0.01f);
						const float Dz = (G.HAt(I, J1) - G.HAt(I, J0)) / FMath::Max(G.AxZ[J1] - G.AxZ[J0], 0.01f);
						const FVector Nrm = FVector(-Dx, -Dz, 1.0).GetSafeNormal();
						const float Slope = dfl::world::slope_from_gradient(Dx, Dz);
						const FColor Tint = TerrainTint(Ctx, G.ProbeM, G.AxX[I], G.AxZ[J], G.HAt(I, J), Slope);
						Slot = Ter.Add(P(G.AxX[I], G.AxZ[J], G.HAt(I, J)), Nrm, Tint);
					}
					return Slot;
				};
				auto WVtx = [&](int32 I, int32 J) -> int32
				{
					int32& Slot = WMap[(J - Cj0) * (Wc + 1) + (I - Ci0)];
					if (Slot < 0)
					{
						const float Depth = FMath::Clamp((Ctx.Sea - G.HAt(I, J)) / 6.f, 0.f, 1.f);
						Slot = Wat.Add(P(G.AxX[I], G.AxZ[J], Ctx.Sea), Up, ColA(0.02f, 0.06f, 0.10f, static_cast<uint8>(Depth * 255.f)));
					}
					return Slot;
				};

				for (int32 J = Cj0; J < Cj1; ++J)
				{
					for (int32 I = Ci0; I < Ci1; ++I)
					{
						if (G.CellSkipped(I, J)) { continue; }
						const int32 A = Vtx(I, J), B = Vtx(I + 1, J), C = Vtx(I + 1, J + 1), D = Vtx(I, J + 1);
						Ter.Tri(A, B, C, Up); Ter.Tri(A, C, D, Up);

						const float WaterLevel = Ctx.Sea - 0.005f;
						if (G.HAt(I, J) < WaterLevel || G.HAt(I + 1, J) < WaterLevel || G.HAt(I + 1, J + 1) < WaterLevel || G.HAt(I, J + 1) < WaterLevel)
						{
							Wat.Quad(WVtx(I, J), WVtx(I + 1, J), WVtx(I + 1, J + 1), WVtx(I, J + 1), Up);
						}
						// skirts on the sides facing the hole / the grid border
						if (G.bSkirtBorder || G.bSkirtHole)
						{
							auto NeedSkirt = [&](int32 Ni, int32 Nj) -> bool
							{
								if (Ni < 0 || Nj < 0 || Ni >= G.NX - 1 || Nj >= G.NZ - 1) { return G.bSkirtBorder; }
								return G.bSkirtHole && G.CellSkipped(Ni, Nj);
							};
							if (NeedSkirt(I, J - 1)) { AddSkirt(Ter, A, B); }
							if (NeedSkirt(I + 1, J)) { AddSkirt(Ter, B, C); }
							if (NeedSkirt(I, J + 1)) { AddSkirt(Ter, C, D); }
							if (NeedSkirt(I - 1, J)) { AddSkirt(Ter, D, A); }
						}
					}
				}
				if (!Ter.IsEmpty()) { OutTerrain.Add(MoveTemp(Ter)); }
				if (!Wat.IsEmpty()) { OutWater.Add(MoveTemp(Wat)); }
			}
		}
	}

	// ---------------------------------------------------------------------------------------------------------------
	// Airfield markings
	// ---------------------------------------------------------------------------------------------------------------
	void AddMarkRects(FSection& M, const FDfTerrain& Ter, const FVector2D& Centre, const FVector2D& Dir, const std::vector<dfl::world::MarkRect>& Rects, float YOffM, const FColor& Paint)
	{
		// Right of travel in the (east, south) frame: heading h -> forward (sin h, -cos h), right (cos h, sin h) = (-fwd.Y, fwd.X).
		const FVector2D RightVec(-Dir.Y, Dir.X);
		for (const dfl::world::MarkRect& R : Rects)
		{
			const FVector2D Pos = Centre + Dir * R.along + RightVec * R.lat;
			AddOrientedRect(M, Ter, Pos.X, Pos.Y, Dir.X, Dir.Y, R.len, R.wid, YOffM, Paint, 40.0);
		}
	}

	void AddAirfieldMarkings(FSection& M, const FDfAirport& Ap, const FDfGeoData* Geo, const FDfTerrain& Ter)
	{
		const FColor White = Col(0.80f, 0.80f, 0.78f);
		const FColor Yellow = Col(0.80f, 0.62f, 0.04f);
		for (const FDfRunway& Rw : Ap.Runways)
		{
			const double H = FMath::DegreesToRadians(Rw.HeadingDeg);
			const FVector2D Dir(FMath::Sin(H), -FMath::Cos(H));
			std::vector<dfl::world::MarkRect> Rects;
			dfl::world::runway_markings(Rw.LengthM, Rw.WidthM, Rw.bHasIls, Rects);
			dfl::world::runway_designator(TCHAR_TO_ANSI(*Rw.DesignatorA), Rw.LengthM, true, Rects);
			dfl::world::runway_designator(TCHAR_TO_ANSI(*Rw.DesignatorB), Rw.LengthM, false, Rects);
			AddMarkRects(M, Ter, Rw.CenterM, Dir, Rects, 0.07f, White);
		}
		if (!Geo) { return; }

		// taxiway / taxilane centrelines and taxiway edge lines
		TArray<FVector2D> Off;
		for (const FDfGeoLine& Line : Geo->Lines)
		{
			if (Line.Pts.Num() < 2) { continue; }
			if (Line.Kind != DfGeo::LineTaxiway && Line.Kind != DfGeo::LineTaxilane) { continue; }
			AddRibbon(M, Line.Pts, 0.30f, Ter, 0.07f, 0, Yellow, 25.f);
			if (Line.Kind == DfGeo::LineTaxiway && Line.Width > 8.f)
			{
				const float Edge = Line.Width * 0.5f - 0.6f;
				OffsetPolyline(Line.Pts, Edge, Off);  AddRibbon(M, Off, 0.18f, Ter, 0.065f, 0, Yellow, 30.f);
				OffsetPolyline(Line.Pts, -Edge, Off); AddRibbon(M, Off, 0.18f, Ter, 0.065f, 0, Yellow, 30.f);
			}
		}
		// hold-short lines: two solid + two dashed bars across the taxiway at every mapped hold position (as the Rust renderer)
		for (const FDfGeoPoint& Pt : Geo->Points)
		{
			if (Pt.Kind != DfGeo::PointHold) { continue; }
			double BestD = 1e9; FVector2D BestDir(1, 0); float BestW = 20.f;
			for (const FDfGeoLine& Line : Geo->Lines)
			{
				if (Line.Kind != DfGeo::LineTaxiway && Line.Kind != DfGeo::LineTaxilane) { continue; }
				for (int32 i = 0; i + 1 < Line.Pts.Num(); ++i)
				{
					const double D = dfl::world::seg_dist(Pt.X, Pt.Z, Line.Pts[i].X, Line.Pts[i].Y, Line.Pts[i + 1].X, Line.Pts[i + 1].Y);
					if (D < BestD) { BestD = D; BestDir = (Line.Pts[i + 1] - Line.Pts[i]).GetSafeNormal(); BestW = Line.Width; }
				}
			}
			if (BestD > 25.0) { continue; }
			const FVector2D Across(-BestDir.Y, BestDir.X);
			const FVector2D At(Pt.X, Pt.Z);
			const float Wide = FMath::Clamp(BestW, 14.f, 40.f);
			AddOrientedRect(M, Ter, At.X - BestDir.X * 0.45, At.Y - BestDir.Y * 0.45, Across.X, Across.Y, Wide, 0.16, 0.075f, Yellow, 40.0);
			AddOrientedRect(M, Ter, At.X + BestDir.X * 0.45, At.Y + BestDir.Y * 0.45, Across.X, Across.Y, Wide, 0.16, 0.075f, Yellow, 40.0);
			for (const double Off2 : { 1.1, 1.75 })
			{
				for (float Lat = -Wide * 0.5f + 0.75f; Lat < Wide * 0.5f; Lat += 3.0f)
				{
					const FVector2D C2 = At + BestDir * Off2 + Across * Lat;
					AddOrientedRect(M, Ter, C2.X, C2.Y, Across.X, Across.Y, 1.5, 0.16, 0.075f, Yellow, 40.0);
				}
			}
		}
	}

	UStaticMesh* LoadShape(const TCHAR* Path) { return LoadObject<UStaticMesh>(nullptr, Path, nullptr, LOAD_NoWarn | LOAD_Quiet); }

	struct FPart
	{
		UStaticMesh* MeshPtr = nullptr;
		FVector Size = FVector(100, 100, 100);   // cm
		double MinZ = 0.0;                       // cm, bottom of the mesh in its own space
		bool IsValid() const { return MeshPtr != nullptr; }
	};
	FPart MakePart(UStaticMesh* InMesh)
	{
		FPart Part;
		if (!InMesh) { return Part; }
		const FBoxSphereBounds B = InMesh->GetBounds();
		Part.MeshPtr = InMesh;
		Part.Size = FVector(FMath::Max(B.BoxExtent.X * 2.0, 1.0), FMath::Max(B.BoxExtent.Y * 2.0, 1.0), FMath::Max(B.BoxExtent.Z * 2.0, 1.0));
		Part.MinZ = B.Origin.Z - B.BoxExtent.Z;
		return Part;
	}
	/** Transform that stretches the part to DiamM x DiamM x HeightM and puts its bottom BaseM above GroundPos. */
	FTransform PartXform(const FPart& Part, const FVector& GroundPos, float YawDeg, float DiamM, float HeightM, float BaseM)
	{
		const FVector Scale(DiamM * 100.0 / Part.Size.X, DiamM * 100.0 / Part.Size.Y, HeightM * 100.0 / Part.Size.Z);
		FVector Loc = GroundPos + FVector(0, 0, BaseM * 100.0);
		Loc.Z -= Part.MinZ * Scale.Z;
		return FTransform(FRotator(0.0, YawDeg, 0.0), Loc, Scale);
	}
}

ADfAirportActor::ADfAirportActor()
{
	PrimaryActorTick.bCanEverTick = false;
	Mesh = CreateDefaultSubobject<UProceduralMeshComponent>(TEXT("AirportMesh"));
	Mesh->bUseAsyncCooking = true;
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


namespace
{
	UHierarchicalInstancedStaticMeshComponent* MakeInstances(AActor* InOwner, USceneComponent* InParent, const FPart& Part, UMaterialInterface* InMat,
		const TArray<FTransform>& Xforms, float CullM, bool bShadow)
	{
		if (!Part.IsValid() || Xforms.Num() == 0 || !InOwner) { return nullptr; }
		UHierarchicalInstancedStaticMeshComponent* Comp = NewObject<UHierarchicalInstancedStaticMeshComponent>(InOwner);
		Comp->SetStaticMesh(Part.MeshPtr);
		if (InMat) { Comp->SetMaterial(0, InMat); }
		Comp->SetCollisionEnabled(ECollisionEnabled::NoCollision);
		Comp->SetCastShadow(bShadow);
		Comp->SetCullDistances(FMath::RoundToInt(CullM * 0.7f * 100.f), FMath::RoundToInt(CullM * 100.f));
		Comp->SetupAttachment(InParent);
		Comp->RegisterComponent();
		InOwner->AddInstanceComponent(Comp);
		Comp->AddInstances(Xforms, false);
		return Comp;
	}

	UMaterialInterface* TintedMaterial(AActor* InOwner, UMaterialInterface* Preferred, const TCHAR* LookPath, const FLinearColor& Tint)
	{
		UMaterialInterface* Base = Preferred;
		if (!Base) { Base = LoadObject<UMaterialInterface>(nullptr, LookPath, nullptr, LOAD_NoWarn | LOAD_Quiet); }
		if (!Base) { Base = LoadObject<UMaterialInterface>(nullptr, TEXT("/Engine/BasicShapes/BasicShapeMaterial.BasicShapeMaterial"), nullptr, LOAD_NoWarn | LOAD_Quiet); }
		if (!Base) { return nullptr; }
		UMaterialInstanceDynamic* Mid = UMaterialInstanceDynamic::Create(Base, InOwner);
		if (Mid) { Mid->SetVectorParameterValue(TEXT("Color"), Tint); }
		return Mid ? static_cast<UMaterialInterface*>(Mid) : Base;
	}
}

void ADfAirportActor::BuildVegetation(const FDfTerrain& Ter, const FDfGeoData* Geo)
{
	for (UInstancedStaticMeshComponent* OldComp : VegetationComponents) { if (OldComp) { OldComp->DestroyComponent(); } }
	VegetationComponents.Reset();
	if (!bGenerateVegetation || MaxTrees <= 0 || !Ter.Lc || !Ter.Lc->IsValid()) { return; }
	const double TStart = FPlatformTime::Seconds();

	using namespace dfl::world;
	const float MaskHalf = VegetationRadiusM + 300.f;
	ExclusionMask Excl(MaskHalf, 4.f);
	auto Ring = [](const TArray<FVector2D>& InPts) { return ToRing(InPts); };
	if (Geo)
	{
		for (const FDfGeoPoly& Poly : Geo->Polys)
		{
			if (Poly.Pts.Num() < 3) { continue; }
			const bool bPaved = Poly.Kind == DfGeo::PolyApron || Poly.Kind == DfGeo::PolyParking;
			Excl.stamp_polygon(Ring(Poly.Pts), bPaved ? 8.0 : 1.5);
		}
		for (const FDfGeoLine& Line : Geo->Lines)
		{
			double Margin = 0.0;
			switch (Line.Kind)
			{
			case DfGeo::LineRunway:   Margin = Line.Width * 0.5 + 120.0; break;
			case DfGeo::LineTaxiway:
			case DfGeo::LineTaxilane: Margin = Line.Width * 0.5 + 22.0; break;
			case DfGeo::LineRoadMajor:
			case DfGeo::LineRoadMinor:
			case DfGeo::LineService:  Margin = Line.Width * 0.5 + 1.0; break;
			case DfGeo::LineRail:     Margin = 3.5; break;
			default: break;
			}
			if (Margin <= 0.0) { continue; }
			for (int32 i = 0; i + 1 < Line.Pts.Num(); ++i) { Excl.stamp_capsule(Line.Pts[i].X, Line.Pts[i].Y, Line.Pts[i + 1].X, Line.Pts[i + 1].Y, Margin); }
		}
	}
	for (const FDfRunway& Rw : Airport.Runways)
	{
		const double Hd = FMath::DegreesToRadians(Rw.HeadingDeg);
		const double Dx = FMath::Sin(Hd) * Rw.LengthM * 0.5, Dz = -FMath::Cos(Hd) * Rw.LengthM * 0.5;
		Excl.stamp_capsule(Rw.CenterM.X - Dx, Rw.CenterM.Y - Dz, Rw.CenterM.X + Dx, Rw.CenterM.Y + Dz, Rw.WidthM * 0.5 + 120.0);
	}
	for (const FDfTower& Tw : Airport.Towers) { Excl.stamp_circle(Tw.PosM.X, Tw.PosM.Z, 25.0); }

	ScatterParams Prm;
	Prm.radius_m = VegetationRadiusM;
	Prm.max_trees = MaxTrees;
	Prm.lc_half_m = DfGeo::LandCoverHalfExtentM;
	Prm.seed = 1u;
	std::vector<TreeSpec> Trees;
	scatter_trees(Ter.Lc->Rgba.GetData(), Ter.Lc->Size, &Excl, Prm, Trees);

	// Parts: the engine's basic shapes unless the designer assigned real tree meshes.
	const FPart Cone = MakePart(ConiferCrownMesh ? ConiferCrownMesh.Get() : LoadShape(TEXT("/Engine/BasicShapes/Cone.Cone")));
	const FPart Sphere = MakePart(BroadleafCrownMesh ? BroadleafCrownMesh.Get() : LoadShape(TEXT("/Engine/BasicShapes/Sphere.Sphere")));
	const FPart Cylinder = MakePart(TrunkMesh ? TrunkMesh.Get() : LoadShape(TEXT("/Engine/BasicShapes/Cylinder.Cylinder")));
	if (!Cone.IsValid() || !Sphere.IsValid() || !Cylinder.IsValid())
	{
		UE_LOG(LogDfl, Warning, TEXT("Vegetation skipped: engine basic shapes (Cone/Sphere/Cylinder) could not be loaded."));
		return;
	}

	TArray<FTransform> XfTrunk, XfConifer, XfBroad, XfBush;
	const float SeaLimit = Ter.SeaY() + 0.6f;
	for (size_t k = 0; k < Trees.size(); ++k)
	{
		const TreeSpec& Tr = Trees[k];
		const float Gy = Ter.Ground(Tr.x, Tr.z);
		if (Gy < SeaLimit) { continue; }                      // never on water / the shoreline
		const FVector Base = P(Tr.x, Tr.z, Gy - 0.14f);
		const float Rv = Rand01(static_cast<uint32>(k) * 7919u + 13u);
		const float Sc = Tr.scale;
		if (Tr.variant == TreeConifer)
		{
			const float Ht = (9.f + 6.f * Rv) * Sc;
			XfTrunk.Add(PartXform(Cylinder, Base, Tr.yaw, 0.45f * Sc, Ht * 0.55f, -0.1f));
			XfConifer.Add(PartXform(Cone, Base, Tr.yaw, Ht * 0.34f, Ht - 1.8f, 1.8f));
		}
		else if (Tr.variant == TreeBroadleaf)
		{
			const float Ht = (8.f + 5.f * Rv) * Sc;
			XfTrunk.Add(PartXform(Cylinder, Base, Tr.yaw, 0.55f * Sc, Ht * 0.5f, -0.1f));
			XfBroad.Add(PartXform(Sphere, Base, Tr.yaw, Ht * 0.7f, Ht * 0.62f, Ht * 0.36f));
		}
		else
		{
			const float Dm = (1.4f + 1.2f * Rv) * Sc;
			XfBush.Add(PartXform(Sphere, Base, Tr.yaw, Dm, Dm * 0.7f, -0.15f));
		}
	}

	USceneComponent* Parent = GetRootComponent();
	const float Cull = TreeCullDistanceM;
	UMaterialInterface* BarkMat = TintedMaterial(this, BarkMaterial, TEXT("/Game/Look/MI_DfBark.MI_DfBark"), FLinearColor(0.10f, 0.07f, 0.045f));
	UMaterialInterface* ConiferMat = TintedMaterial(this, FoliageMaterial, TEXT("/Game/Look/MI_DfFoliage.MI_DfFoliage"), FLinearColor(0.025f, 0.075f, 0.035f));
	UMaterialInterface* BroadMat = TintedMaterial(this, FoliageMaterial, TEXT("/Game/Look/MI_DfFoliage.MI_DfFoliage"), FLinearColor(0.07f, 0.14f, 0.04f));
	UMaterialInterface* BushMat = TintedMaterial(this, FoliageMaterial, TEXT("/Game/Look/MI_DfFoliage.MI_DfFoliage"), FLinearColor(0.08f, 0.12f, 0.05f));
	UHierarchicalInstancedStaticMeshComponent* Comps[4] =
	{
		MakeInstances(this, Parent, Cylinder, BarkMat, XfTrunk, Cull * 0.6f, true),
		MakeInstances(this, Parent, Cone, ConiferMat, XfConifer, Cull, true),
		MakeInstances(this, Parent, Sphere, BroadMat, XfBroad, Cull, true),
		MakeInstances(this, Parent, Sphere, BushMat, XfBush, Cull * 0.5f, false),
	};
	for (UHierarchicalInstancedStaticMeshComponent* Comp : Comps) { if (Comp) { VegetationComponents.Add(Comp); } }
	UE_LOG(LogDfl, Log, TEXT("%s vegetation: %d conifers, %d broadleaf, %d bushes (cap %d) in %.2f s (basic-shape meshes; assign better ones on the actor)"),
		*Icao, XfConifer.Num(), XfBroad.Num(), XfBush.Num(), MaxTrees, FPlatformTime::Seconds() - TStart);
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

	// Output sections: (logical kind, geometry).
	TArray<FSection> Secs; TArray<int32> Kinds;
	auto Push = [&](int32 Kind, FSection& Sec) { if (!Sec.IsEmpty()) { Kinds.Add(Kind); Secs.Add(MoveTemp(Sec)); } };

	FSection Pavement, Markings;
	FTiledSections Roads(3000.f), Buildings(1800.f);
	const FVector Up(0, 0, 1);

	// ---- terrain: coarse warped grid with a dense uniform patch around the airfield (F-WORLD-03) ----
	{
		FTerrainCtx Ctx; Ctx.Ter = &Ter; Ctx.Ap = &Airport; Ctx.Sea = Ter.SeaY();
		const int32 N = FMath::Clamp(TerrainGrid, 65, 1537) | 1;      // odd so that axis index (N-1)/2 is exactly 0
		const float Half = DfGeo::DemSizeM * 0.5f;
		FGrid Outer;
		Outer.NX = N; Outer.NZ = N;
		Outer.AxX.SetNumUninitialized(N);
		for (int32 i = 0; i < N; ++i)
		{
			const float s = -1.f + 2.f * i / (N - 1);
			Outer.AxX[i] = Half * (0.32f * s + 0.68f * s * s * s);
		}
		Outer.AxZ = Outer.AxX;
		Outer.ProbeM = 30.f;

		FGrid Inner; bool bInner = false;
		if (DetailRadiusM > 50.f)
		{
			int32 Ia = 0;
			for (int32 i = 0; i < N / 2 - 2; ++i) { if (Outer.AxX[i] <= -DetailRadiusM) { Ia = i; } }
			if (Ia > 0 && Ia < N / 2 - 2)
			{
				const float Ext = -Outer.AxX[Ia];
				const int32 NI = FMath::Clamp(FMath::CeilToInt(2.f * Ext / FMath::Max(DetailSpacingM, 4.f)) + 1, 9, 801);
				Inner.NX = NI; Inner.NZ = NI;
				Inner.AxX.SetNumUninitialized(NI);
				for (int32 i = 0; i < NI; ++i) { Inner.AxX[i] = -Ext + 2.f * Ext * i / (NI - 1); }
				Inner.AxZ = Inner.AxX;
				Inner.bSkirtBorder = true;
				Inner.ProbeM = FMath::Max(DetailSpacingM, 8.f);
				Outer.HoleI0 = Ia; Outer.HoleI1 = N - 1 - Ia;
				Outer.bSkirtHole = true;
				bInner = true;
			}
		}
		FillHeights(Outer, Ctx);
		if (bInner) { FillHeights(Inner, Ctx); }

		{
			float Lo = TNumericLimits<float>::Max(), Hi = -TNumericLimits<float>::Max(); int32 Above100 = 0;
			for (float Hv : Outer.H) { Lo = FMath::Min(Lo, Hv); Hi = FMath::Max(Hi, Hv); if (Hv > 100.f) { ++Above100; } }
			UE_LOG(LogDfl, Log, TEXT("%s terrain heights: min %.1f m, max %.1f m, %d vertices above 100 m (field elevation %.1f m)"), *Icao, Lo, Hi, Above100, ElevM);
		}

		TArray<FSection> TerrainSecs, WaterSecs;
		EmitGrid(Outer, Ctx, 4, TerrainSecs, WaterSecs);
		if (bInner) { EmitGrid(Inner, Ctx, 4, TerrainSecs, WaterSecs); }
		for (FSection& Sec : TerrainSecs) { Push(SecTerrain, Sec); }
		for (FSection& Sec : WaterSecs) { Push(SecWater, Sec); }

		// Open sea beyond the DEM edge (frame of four quads, so nothing overlaps the land mesh).
		if (bDem)
		{
			FSection Sea;
			const float Y = Ctx.Sea; const float E = 60000.f, Hd = Half;
			const FColor W = ColA(0.02f, 0.06f, 0.10f, 255);
			auto SeaQuad = [&](float X0, float Z0, float X1, float Z1)
			{
				const int32 A = Sea.Add(P(X0, Z0, Y), Up, W), B = Sea.Add(P(X1, Z0, Y), Up, W), C = Sea.Add(P(X1, Z1, Y), Up, W), D = Sea.Add(P(X0, Z1, Y), Up, W);
				Sea.Quad(A, B, C, D, Up);
			};
			SeaQuad(-E, -E, E, -Hd); SeaQuad(-E, Hd, E, E); SeaQuad(-E, -Hd, -Hd, Hd); SeaQuad(Hd, -Hd, E, Hd);
			Push(SecWater, Sea);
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
		const FColor ShoulderRw = Col(0.075f, 0.075f, 0.078f), ShoulderTw = Col(0.085f, 0.085f, 0.085f);

		for (const FDfGeoPoly& Poly : Geo.Polys)
		{
			if (Poly.Pts.Num() < 3) { continue; }
			++NPolys;
			if (Poly.Kind == DfGeo::PolyApron) { AddFlatPoly(Pavement, Poly.Pts, Ter, 0.02f, Apron); continue; }
			if (Poly.Kind == DfGeo::PolyParking && Poly.Height <= 0.f) { AddFlatPoly(Pavement, Poly.Pts, Ter, 0.02f, Parking); continue; }
			if (Poly.Pts[0].Size() > BuildingRadiusM && Poly.Kind == DfGeo::PolyBuilding) { continue; }
			const uint32 Seed = static_cast<uint32>(Poly.Pts[0].X * 31.f + Poly.Pts[0].Y * 17.f) ^ static_cast<uint32>(Poly.Pts.Num() * 2654435761u);
			const double AreaM2 = FMath::Abs(dfl::world::polygon_area2(ToRing(Poly.Pts))) * 0.5;
			const float Height = dfl::world::building_height(Poly.Height, AreaM2, Poly.Kind);
			const bool bHouse = Poly.Kind == DfGeo::PolyBuilding;   // only plain buildings may get gable roofs
			AddBuilding(Buildings.At(Poly.Pts[0].X, Poly.Pts[0].Y), Poly.Pts, Height, Ter, WallColor(Seed, Poly.Kind, Height), RoofColor(Seed, Poly.Kind), bHouse);
			++NBuild;
		}
		for (const FDfGeoLine& Line : Geo.Lines)
		{
			if (Line.Pts.Num() < 2) { continue; }
			const bool bRoad = Line.Kind == DfGeo::LineRoadMajor || Line.Kind == DfGeo::LineRoadMinor || Line.Kind == DfGeo::LineService || Line.Kind == DfGeo::LineRail;
			if (bRoad && Line.Pts[0].Size() > RoadRadiusM) { continue; }
			++NLines;
			const FColor Bridgey = Line.Level > 0 ? Bridge : FColor();
			FSection& RoadSec = Roads.At(Line.Pts[0].X, Line.Pts[0].Y);
			switch (Line.Kind)
			{
			case DfGeo::LineRunway:
				AddRibbon(Pavement, Line.Pts, Line.Width + 15.f, Ter, 0.012f, 0, ShoulderRw);
				AddRibbon(Pavement, Line.Pts, Line.Width, Ter, 0.035f, 0, Runway);
				break;
			case DfGeo::LineTaxiway:
				AddRibbon(Pavement, Line.Pts, Line.Width + 5.f, Ter, 0.014f, 0, ShoulderTw);
				AddRibbon(Pavement, Line.Pts, Line.Width, Ter, 0.035f, 0, Taxiway);
				break;
			case DfGeo::LineTaxilane: AddRibbon(Pavement, Line.Pts, Line.Width, Ter, 0.030f, 0, Taxilane); break;
			case DfGeo::LineJetbridge: AddRibbon(Pavement, Line.Pts, FMath::Max(Line.Width, 3.f), Ter, 4.5f, 0, Col(0.5f, 0.5f, 0.52f)); break;
			case DfGeo::LineRoadMajor: AddRibbon(RoadSec, Line.Pts, Line.Width, Ter, 0.16f, Line.Level, Line.Level ? Bridgey : RoadMajor); break;
			case DfGeo::LineRoadMinor: AddRibbon(RoadSec, Line.Pts, Line.Width, Ter, 0.12f, Line.Level, Line.Level ? Bridgey : RoadMinor); break;
			case DfGeo::LineService:   AddRibbon(RoadSec, Line.Pts, Line.Width, Ter, 0.08f, Line.Level, Line.Level ? Bridgey : Service); break;
			case DfGeo::LineRail:      AddRibbon(RoadSec, Line.Pts, FMath::Max(Line.Width, 2.5f), Ter, 0.06f, Line.Level, Rail); break;
			default: break;
			}
		}
	}

	// ---- runway fallback layout (no .geo) + markings + terminals/towers ----
	{
		if (!bGeo)
		{
			const FColor Asphalt = Col(0.030f, 0.030f, 0.033f);
			for (const FDfRunway& Rw : Airport.Runways)
			{
				const double Hd = FMath::DegreesToRadians(Rw.HeadingDeg);
				const FVector2D Dir(FMath::Sin(Hd), -FMath::Cos(Hd)); // (east, south)
				const double HalfLen = Rw.LengthM * 0.5;
				TArray<FVector2D> Line = { Rw.CenterM - Dir * HalfLen, Rw.CenterM + Dir * HalfLen };
				AddRibbon(Pavement, Line, Rw.WidthM + 15.f, Ter, 0.012f, 0, Col(0.075f, 0.075f, 0.078f), 200.f);
				AddRibbon(Pavement, Line, Rw.WidthM, Ter, 0.035f, 0, Asphalt, 200.f);
			}
			for (const FDfTerminal& Tm : Airport.Terminals)
			{
				const FLinearColor TmColor = Tm.Color;
				AddBox(Buildings.At(Tm.CenterM.X, Tm.CenterM.Y), Tm.CenterM.X, Tm.CenterM.Y, Tm.SizeM.X, Tm.SizeM.Y, Tm.SizeM.Z, Tm.YawDeg, 0.f,
					FLinearColor(TmColor.R * 0.5f, TmColor.G * 0.5f, TmColor.B * 0.5f).ToFColor(false), Col(0.2f, 0.2f, 0.22f));
			}
		}
		AddAirfieldMarkings(Markings, Airport, bGeo ? &Geo : nullptr, Ter);

		// Control towers (simple shaft + cab) so the player can see where they stand.
		for (const FDfTower& Tw : Airport.Towers)
		{
			TArray<FVector2D> Shaft;
			const double Rad = 4.0;
			for (int32 k = 0; k < 12; ++k)
			{
				const double Ang = k * 2.0 * PI / 12.0;
				Shaft.Add(FVector2D(Tw.PosM.X + Rad * FMath::Cos(Ang), Tw.PosM.Z + Rad * FMath::Sin(Ang)));
			}
			AddBuilding(Buildings.At(Tw.PosM.X, Tw.PosM.Z), Shaft, FMath::Max(Tw.CabHeightM - 4.f, 5.f), Ter, Col(0.62f, 0.62f, 0.60f), Col(0.3f, 0.3f, 0.3f), false);
		}
	}
	Push(SecPavement, Pavement);
	Push(SecMarkings, Markings);
	for (TPair<int32, FSection>& Pair : Roads.Tiles) { Push(SecRoads, Pair.Value); }
	for (TPair<int32, FSection>& Pair : Buildings.Tiles) { Push(SecBuildings, Pair.Value); }

	// ---- push sections ----
	UMaterialInterface* Mat = ResolveMaterial();
	if (!Mat)
	{
		UE_LOG(LogDfl, Error, TEXT("No vertex-colour material found: geometry will show the grey placeholder grid. Run Tools/setup_editor.py."));
		if (GEngine) { GEngine->AddOnScreenDebugMessage(-1, 30.f, FColor::Red, TEXT("dasFluglotsen: no vertex-colour material found (run Tools > Execute Python Script > setup_editor.py)")); }
	}
	UMaterialInterface* KindMat[SecCount] = {};
	bool bKindResolved[SecCount] = {};
	int64 Verts[SecCount] = {}, Tris[SecCount] = {};
	int32 Counts[SecCount] = {};
	for (int32 i = 0; i < Secs.Num(); ++i)
	{
		const int32 Kind = Kinds[i];
		FSection& Sec = Secs[i];
		Mesh->CreateMeshSection(i, Sec.V, Sec.T, Sec.N, Sec.UV, Sec.C, Sec.Tg, false);
		if (!bKindResolved[Kind])
		{
			bKindResolved[Kind] = true;
			UMaterialInterface* Chosen = nullptr;
			if (Kind == SecWater)
			{
				Chosen = DfLook::GetWaterMaterial();   // runtime-generated water; falls back to the script asset, then to Mat
				if (!Chosen) { Chosen = LoadObject<UMaterialInterface>(nullptr, TEXT("/Game/Look/MI_DfWater.MI_DfWater"), nullptr, LOAD_NoWarn | LOAD_Quiet); }
				if (!Chosen) { Chosen = Mat; }
			}
			else { Chosen = DfLook::AirportSectionMaterial(Kind, Mat); }   // Mat may be null: the Look package then falls back itself
			KindMat[Kind] = Chosen;
		}
		if (KindMat[Kind]) { Mesh->SetMaterial(i, KindMat[Kind]); }
		Verts[Kind] += Sec.V.Num(); Tris[Kind] += Sec.T.Num() / 3; ++Counts[Kind];
	}
	static const TCHAR* KindNames[SecCount] = { TEXT("terrain"), TEXT("pavement"), TEXT("markings"), TEXT("roads"), TEXT("buildings"), TEXT("water") };
	int64 TotalV = 0, TotalT = 0;
	for (int32 k = 0; k < SecCount; ++k)
	{
		UE_LOG(LogDfl, Log, TEXT("  %-9s %3d sections, %9lld vertices, %9lld triangles"), KindNames[k], Counts[k], Verts[k], Tris[k]);
		TotalV += Verts[k]; TotalT += Tris[k];
	}
	UE_LOG(LogDfl, Log, TEXT("Built %s: %lld vertices, %lld triangles, %d sections, %d buildings, %d lines, %d polys in %.2f s"), *Icao, TotalV, TotalT, Secs.Num(), NBuild, NLines, NPolys, FPlatformTime::Seconds() - T0);

	BuildVegetation(Ter, bGeo ? &Geo : nullptr);
}
