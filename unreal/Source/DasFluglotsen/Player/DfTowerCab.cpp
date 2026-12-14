#include "Player/DfTowerCab.h"
#include "DasFluglotsen.h"
#include "Data/DfDatabase.h"
#include "Player/DfPlayerBridge.h"
#include "World/DfMeshBuilder.h"
#include "Components/PointLightComponent.h"
#include "Components/SceneComponent.h"
#include "Engine/TextureRenderTarget2D.h"
#include "EngineUtils.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Materials/MaterialInterface.h"
#include "ProceduralMeshComponent.h"

using DfMesh::FSection;

namespace
{
	// Cab-local metres (x east, y up, z south) -> actor-local UE cm.
	FORCEINLINE FVector L(double X, double Y, double Z) { return FVector(X * 100.0, Z * 100.0, Y * 100.0); }
	FORCEINLINE FVector L(const FVector& V) { return L(V.X, V.Y, V.Z); }
	FORCEINLINE FVector Ln(const FVector& D) { return FVector(D.X, D.Z, D.Y); } // a direction

	FORCEINLINE double Rad(double Deg) { return Deg * UE_DOUBLE_PI / 180.0; }
	/** Point at compass bearing AngDeg, radius Rd and height Y (cab-local). */
	FORCEINLINE FVector Polar(double AngDeg, double Rd, double Y) { const double A = Rad(AngDeg); return FVector(FMath::Sin(A) * Rd, Y, -FMath::Cos(A) * Rd); }

	/** Oriented box. Half = (along right, up, along forward); heading is a compass heading (0 = north = -z). */
	void Box(FSection& S, const FVector& C, double HeadingDeg, const FVector& Half, const FColor& Col)
	{
		const double H = Rad(HeadingDeg);
		const FVector Ax[3] = { FVector(FMath::Cos(H), 0, FMath::Sin(H)), FVector(0, 1, 0), FVector(FMath::Sin(H), 0, -FMath::Cos(H)) };
		const double Hh[3] = { Half.X, Half.Y, Half.Z };
		for (int32 i = 0; i < 3; ++i)
		{
			for (int32 Sg = -1; Sg <= 1; Sg += 2)
			{
				const FVector N = Ax[i] * Sg;
				const FVector T = Ax[(i + 1) % 3], U = Ax[(i + 2) % 3];
				const double Ht = Hh[(i + 1) % 3], Hu = Hh[(i + 2) % 3];
				const FVector Ctr = C + N * Hh[i];
				const FVector Nn = Ln(N);
				const int32 A = S.Add(L(Ctr - T * Ht - U * Hu), Nn, Col);
				const int32 B = S.Add(L(Ctr + T * Ht - U * Hu), Nn, Col);
				const int32 Cc = S.Add(L(Ctr + T * Ht + U * Hu), Nn, Col);
				const int32 D = S.Add(L(Ctr - T * Ht + U * Hu), Nn, Col);
				S.Quad(A, B, Cc, D, Nn);
			}
		}
	}

	/** Axis-aligned box directly in UE cm (used for chair, doors, props authored in their own frame). */
	void AxBox(FSection& S, const FVector& CtrCm, const FVector& HalfCm, const FColor& Col)
	{
		for (int32 i = 0; i < 3; ++i)
		{
			for (int32 Sg = -1; Sg <= 1; Sg += 2)
			{
				FVector N(0, 0, 0); N[i] = Sg;
				FVector T(0, 0, 0); T[(i + 1) % 3] = 1;
				FVector U(0, 0, 0); U[(i + 2) % 3] = 1;
				const double Ht = HalfCm[(i + 1) % 3], Hu = HalfCm[(i + 2) % 3];
				const FVector Ctr = CtrCm + N * HalfCm[i];
				const int32 A = S.Add(Ctr - T * Ht - U * Hu, N, Col);
				const int32 B = S.Add(Ctr + T * Ht - U * Hu, N, Col);
				const int32 Cc = S.Add(Ctr + T * Ht + U * Hu, N, Col);
				const int32 D = S.Add(Ctr - T * Ht + U * Hu, N, Col);
				S.Quad(A, B, Cc, D, N);
			}
		}
	}

	/** Vertical cylinder centred at cab-local (Cx, Cz) from Y0 to Y1. */
	void Cyl(FSection& S, double Cx, double Cz, double Y0, double Y1, double Rd, int32 Segs, const FColor& Col)
	{
		const FVector Up(0, 0, 1), Down(0, 0, -1);
		const int32 TopC = S.Add(L(Cx, Y1, Cz), Up, Col);
		const int32 BotC = S.Add(L(Cx, Y0, Cz), Down, Col);
		for (int32 k = 0; k < Segs; ++k)
		{
			const double A0 = 360.0 * k / Segs, A1 = 360.0 * (k + 1) / Segs, Am = 0.5 * (A0 + A1);
			const FVector P0 = Polar(A0, Rd, 0), P1 = Polar(A1, Rd, 0);
			const FVector N = Ln(Polar(Am, 1.0, 0));
			const int32 a = S.Add(L(Cx + P0.X, Y0, Cz + P0.Z), N, Col);
			const int32 b = S.Add(L(Cx + P1.X, Y0, Cz + P1.Z), N, Col);
			const int32 c = S.Add(L(Cx + P1.X, Y1, Cz + P1.Z), N, Col);
			const int32 d = S.Add(L(Cx + P0.X, Y1, Cz + P0.Z), N, Col);
			S.Quad(a, b, c, d, N);
			const int32 t0 = S.Add(L(Cx + P0.X, Y1, Cz + P0.Z), Up, Col);
			const int32 t1 = S.Add(L(Cx + P1.X, Y1, Cz + P1.Z), Up, Col);
			S.Tri(TopC, t0, t1, Up);
			const int32 b0 = S.Add(L(Cx + P0.X, Y0, Cz + P0.Z), Down, Col);
			const int32 b1 = S.Add(L(Cx + P1.X, Y0, Cz + P1.Z), Down, Col);
			S.Tri(BotC, b0, b1, Down);
		}
	}

	void QuadPts(FSection& S, const FVector& P0, const FVector& P1, const FVector& P2, const FVector& P3, const FVector& NRust, const FColor& Col)
	{
		const FVector N = Ln(NRust);
		const int32 a = S.Add(L(P0), N, Col), b = S.Add(L(P1), N, Col), c = S.Add(L(P2), N, Col), d = S.Add(L(P3), N, Col);
		S.Quad(a, b, c, d, N);
	}

	/** Wall piece between two bearings (outer face, inner face, top). */
	void WallSpan(FSection& S, double Lo, double Hi, double Rd, double Y0, double Y1, double Thick, const FColor& Col)
	{
		const double Ro = Rd + Thick * 0.5, Ri = Rd - Thick * 0.5, Mid = 0.5 * (Lo + Hi);
		const FVector Nout = Polar(Mid, 1.0, 0), Nin = -Nout, Up(0, 1, 0);
		QuadPts(S, Polar(Lo, Ro, Y0), Polar(Hi, Ro, Y0), Polar(Hi, Ro, Y1), Polar(Lo, Ro, Y1), Nout, Col);
		QuadPts(S, Polar(Lo, Ri, Y0), Polar(Hi, Ri, Y0), Polar(Hi, Ri, Y1), Polar(Lo, Ri, Y1), Nin, Col);
		QuadPts(S, Polar(Lo, Ri, Y1), Polar(Hi, Ri, Y1), Polar(Hi, Ro, Y1), Polar(Lo, Ro, Y1), Up, Col);
	}

	FVector2D ScreenUV(int32 Corner) { static const FVector2D UVs[4] = { FVector2D(0, 0), FVector2D(1, 0), FVector2D(1, 1), FVector2D(0, 1) }; return UVs[Corner]; }

	/** Screen quad facing the operator (against the bay forward direction). Corners TL, TR, BR, BL; UV 0..1 with (0,0) at top left. */
	void ScreenQuad(FSection& S, const FVector& C, double HeadingDeg, double W, double Ht, const FColor& Col)
	{
		const double H = Rad(HeadingDeg);
		const FVector R(FMath::Cos(H), 0, FMath::Sin(H)), U(0, 1, 0), F(FMath::Sin(H), 0, -FMath::Cos(H));
		const FVector N = Ln(-F);
		// The operator looks along -F; his right-hand side is -R.
		const FVector TL = C + R * (W * 0.5) + U * (Ht * 0.5), TR = C - R * (W * 0.5) + U * (Ht * 0.5);
		const FVector BR = C - R * (W * 0.5) - U * (Ht * 0.5), BL = C + R * (W * 0.5) - U * (Ht * 0.5);
		const FVector Pts[4] = { TL, TR, BR, BL };
		int32 Idx[4];
		for (int32 i = 0; i < 4; ++i) { Idx[i] = S.Add(L(Pts[i]), N, Col); S.UV[Idx[i]] = ScreenUV(i); }
		S.Quad(Idx[0], Idx[1], Idx[2], Idx[3], N);
	}

	void Push(UProceduralMeshComponent* Comp, int32 Index, FSection& S, UMaterialInterface* Mat)
	{
		if (!Comp) { return; }
		Comp->ClearMeshSection(Index);
		if (S.IsEmpty()) { return; }
		Comp->CreateMeshSection(Index, S.V, S.T, S.N, S.UV, S.C, TArray<FProcMeshTangent>(), false);
		if (Mat) { Comp->SetMaterial(Index, Mat); }
	}

	const FColor kFloor = DfMesh::Col(0.10f, 0.11f, 0.13f), kWall = DfMesh::Col(0.55f, 0.57f, 0.60f), kFrame = DfMesh::Col(0.20f, 0.21f, 0.23f);
	const FColor kDesk = DfMesh::Col(0.38f, 0.40f, 0.43f), kTop = DfMesh::Col(0.08f, 0.09f, 0.10f), kScreen = DfMesh::Col(0.10f, 0.32f, 0.55f);
	const FColor kDark = DfMesh::Col(0.04f, 0.04f, 0.05f), kConcrete = DfMesh::Col(0.45f, 0.45f, 0.43f), kSteel = DfMesh::Col(0.34f, 0.37f, 0.42f);
}

ADfTowerCab::ADfTowerCab()
{
	PrimaryActorTick.bCanEverTick = false;

	USceneComponent* Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	SetRootComponent(Root);

	auto MakeMesh = [this, Root](const TCHAR* Name) -> UProceduralMeshComponent*
	{
		UProceduralMeshComponent* C = CreateDefaultSubobject<UProceduralMeshComponent>(Name);
		C->SetupAttachment(Root);
		C->SetCollisionEnabled(ECollisionEnabled::NoCollision);
		return C;
	};
	Shell = MakeMesh(TEXT("Shell"));
	Chair = MakeMesh(TEXT("Chair"));
	DoorLeft = MakeMesh(TEXT("DoorLeft"));
	DoorRight = MakeMesh(TEXT("DoorRight"));
	Blinds = MakeMesh(TEXT("Blinds"));
	Donuts = MakeMesh(TEXT("Donuts"));
	PaperPlane = MakeMesh(TEXT("PaperPlane"));
	LightGunLens = MakeMesh(TEXT("LightGunLens"));
	AtcScreen = MakeMesh(TEXT("AtcScreen"));

	AtcScreenAnchor = CreateDefaultSubobject<USceneComponent>(TEXT("AtcScreenAnchor"));
	AtcScreenAnchor->SetupAttachment(Root);

	auto MakeLight = [this, Root](const TCHAR* Name) -> UPointLightComponent*
	{
		UPointLightComponent* Lt = CreateDefaultSubobject<UPointLightComponent>(Name);
		Lt->SetupAttachment(Root);
		Lt->SetMobility(EComponentMobility::Movable);
		Lt->SetCastShadows(false);
		return Lt;
	};
	CabLight = MakeLight(TEXT("CabLight"));
	LightGunLight = MakeLight(TEXT("LightGunLight"));
	AlarmLight = MakeLight(TEXT("AlarmLight"));
	LightGunLight->SetAttenuationRadius(400.f);
	AlarmLight->SetAttenuationRadius(800.f);
	AlarmLight->SetLightColor(FLinearColor(1.f, 0.1f, 0.05f));
	AlarmLight->SetIntensity(0.f);
}

ADfTowerCab* ADfTowerCab::Find(UWorld* World)
{
	if (!World) { return nullptr; }
	for (TActorIterator<ADfTowerCab> It(World); It; ++It) { return *It; }
	return nullptr;
}

void ADfTowerCab::BeginPlay()
{
	Super::BeginPlay();
	if (bBuildOnBeginPlay && !bBuilt) { Build(); }
}

UMaterialInterface* ADfTowerCab::ResolveMaterial() const
{
	if (MaterialOverride) { return MaterialOverride; }
	static const TCHAR* Candidates[] =
	{
		TEXT("/Game/Materials/M_DfVertexColor.M_DfVertexColor"),
		TEXT("/Engine/EngineDebugMaterials/VertexColorMaterial.VertexColorMaterial"),
		TEXT("/Engine/EngineDebugMaterials/VertexColorViewMode_ColorOnly.VertexColorViewMode_ColorOnly"),
	};
	for (const TCHAR* Path : Candidates)
	{
		if (UMaterialInterface* M = LoadObject<UMaterialInterface>(nullptr, Path)) { return M; }
	}
	return nullptr;
}

void ADfTowerCab::Build()
{
	FDfAirport Airport;
	if (!FDfDatabase::LoadAirport(FDfDatabase::DefaultDataDir(), Icao, Airport) || Airport.Towers.Num() == 0)
	{
		UE_LOG(LogDfl, Error, TEXT("Tower cab: cannot load airport %s"), *Icao);
		return;
	}
	const int32 Idx = TowerIndex >= 0 ? TowerIndex % Airport.Towers.Num() : DfBridge::PrimaryTowerIndex(Airport);
	CoreTower = DfBridge::ToCore(Airport.Towers[Idx]);
	CabRadiusM = CoreTower.cab_radius_m;
	CabHeightM = CoreTower.cab_height_m;
	SetActorLocation(FVector(CoreTower.pos.x * 100.0, CoreTower.pos.z * 100.0, CoreTower.cab_height_m * 100.0));
	SetActorRotation(FRotator::ZeroRotator);

	const double R = CabRadiusM;
	const double S = R / 9.0;
	const double EdgeR = dfl::cab_edge_radius(CabRadiusM);
	const double SB = EdgeR / 7.56;
	const double RW = FMath::Max(R * 0.944, EdgeR + 0.9);   // glazing radius (8.5 m for the 9 m cab)
	const double RhoTop = RW + (3.2 - 0.85) * FMath::Tan(Rad(8.0));

	FSection O, G;

	// ---- floor, ceiling, catwalk ----
	Cyl(O, 0, 0, 0.0, 0.03, RW, 48, kFloor);
	Cyl(O, 0, 0, 3.45, 3.62, RW + 0.4, 48, kConcrete);
	Cyl(O, 0, 0, -0.10, 0.02, R * 1.18, 48, kSteel);
	for (int32 i = 0; i < 12; ++i)
	{
		const double A = 360.0 * i / 12.0, CatR = R * 1.18 * 0.98;
		const FVector P = Polar(A, CatR, 0.34);
		Box(O, P, A, FVector(R * 1.18 * 0.98 * FMath::Tan(Rad(15.0)), 0.02, 0.025), kSteel);              // top rail segment
		Box(O, FVector(P.X, 0.34, P.Z), A, FVector(0.03, 0.34, 0.03), kSteel);                               // post
	}

	// ---- 20 window bays: knee wall, mullions, glazing; the pane at the balcony bearing is split around the door ----
	{
		const int32 N = 20;
		const double Hw = 180.0 / N;
		const double HalfDoor = FMath::RadiansToDegrees(0.55 / RW);
		for (int32 k = 0; k < N; ++k)
		{
			const double A = 360.0 * k / N;
			const double Dd = FMath::Fmod(dfl::kBalconyDoorDeg - A + 540.0, 360.0) - 180.0;
			TArray<FVector2D> Spans;
			if (FMath::Abs(Dd) < Hw) { Spans.Add(FVector2D(-Hw, Dd - HalfDoor)); Spans.Add(FVector2D(Dd + HalfDoor, Hw)); }
			else { Spans.Add(FVector2D(-Hw, Hw)); }
			for (const FVector2D& Sp : Spans)
			{
				if (Sp.Y - Sp.X < 0.2) { continue; }
				WallSpan(O, A + Sp.X, A + Sp.Y, RW, 0.0, 0.85, 0.14, kWall);
				const FVector Nrm = Polar(A + 0.5 * (Sp.X + Sp.Y), 1.0, 0.0);
				QuadPts(G, Polar(A + Sp.X, RW, 0.85), Polar(A + Sp.Y, RW, 0.85), Polar(A + Sp.Y, RhoTop, 3.2), Polar(A + Sp.X, RhoTop, 3.2), Nrm, DfMesh::Col(0.60f, 0.75f, 0.90f));
			}
			// mullion on the pane boundary
			const double Ab = A + Hw;
			Box(O, Polar(Ab, 0.5 * (RW + RhoTop), 2.025), Ab, FVector(0.035, 1.175, 0.035), kFrame);
		}
		// window header above the glazing
		for (int32 k = 0; k < N; ++k) { WallSpan(O, 360.0 * k / N, 360.0 * (k + 1) / N, RhoTop, 3.2, 3.45, 0.2, kFrame); }
	}

	// ---- overhead instrument pods ----
	for (double B : { -30.0, 0.0, 30.0 })
	{
		const FVector P = Polar(B, EdgeR, 3.06);
		Box(O, P, B, FVector(1.15, 0.18, 0.15), kDesk);
		Box(O, P + FVector(-FMath::Sin(Rad(B)) * 0.14, 0, FMath::Cos(Rad(B)) * 0.14), B, FVector(0.95, 0.12, 0.01), kScreen);
	}

	// ---- console bays (horseshoe from -87 to +87 degrees) ----
	FVector AtcCentre(0, 1.0, -EdgeR - 0.135);
	for (double B : { -87.0, -58.0, -29.0, 0.0, 29.0, 58.0, 87.0 })
	{
		const FVector C = Polar(B, EdgeR, 0.0);
		const double Br = Rad(B);
		const FVector Fw(FMath::Sin(Br), 0, -FMath::Cos(Br));
		Box(O, C + FVector(0, 0.37, 0), B, FVector(1.25 * SB, 0.37, 0.42), kDesk);
		Box(O, C + FVector(0, 0.755, 0), B, FVector(1.30 * SB, 0.012, 0.46), kTop);
		Box(O, C + FVector(0, 0.77, 0) - Fw * 0.18, B, FVector(0.28, 0.01, 0.10), kDark);                    // keyboard
		if (FMath::Abs(B) < 65.0)
		{
			Box(O, C + FVector(0, 1.0, 0) + Fw * 0.17, B, FVector(0.42, 0.25, 0.03), kDark);              // monitor body
			if (FMath::Abs(B) > 0.5) { ScreenQuad(O, C + FVector(0, 1.0, 0) + Fw * 0.135, B, 0.77, 0.38, kScreen); }
			else { AtcCentre = C + FVector(0, 1.0, 0) + Fw * 0.135; }
			Box(O, C + FVector(0, 0.85, 0) + Fw * 0.17, B, FVector(0.05, 0.1, 0.05), kDark);              // stand
		}
	}

	// ---- supervisor desk, strip island, security desk ----
	Box(O, FVector(-3.3 * S, 0.37, -0.9 * S), 12.0, FVector(1.3, 0.37, 0.65), kDesk);
	Box(O, FVector(-3.3 * S, 0.755, -0.9 * S), 12.0, FVector(1.35, 0.012, 0.7), kTop);
	for (double Sx : { -0.62, 0.62 })
	{
		const FVector P = FVector(-3.3 * S, 0, -0.9 * S) + FVector(FMath::Cos(Rad(12.0)) * Sx, 1.1, FMath::Sin(Rad(12.0)) * Sx);
		ScreenQuad(O, P + FVector(FMath::Sin(Rad(12.0)) * -0.17, 0, FMath::Cos(Rad(12.0)) * 0.17) * -1.0, 12.0, 0.55, 0.31, kScreen);
	}
	Box(O, FVector(3.3 * S, 0.37, -0.9 * S), -12.0, FVector(1.0, 0.37, 0.5), kDesk);
	Box(O, FVector(3.3 * S, 0.755, -0.9 * S), -12.0, FVector(1.05, 0.012, 0.55), kTop);
	Box(O, FVector(-R * 0.84, 0.37, R * 0.19), 0.0, FVector(0.5, 0.37, 1.15), kDesk);
	Box(O, FVector(-R * 0.84, 0.755, R * 0.19), 0.0, FVector(0.52, 0.012, 1.17), kTop);
	Box(O, FVector(-R * 0.84 + 0.15, 1.05, R * 0.19), 90.0, FVector(0.35, 0.2, 0.03), kDark);   // security PC

	// ---- side chairs (the centre chair is its own component so it can spin) ----
	for (double B : { -29.0, 29.0 })
	{
		const FVector P = Polar(B, EdgeR - 1.15, 0.0);
		Box(O, P + FVector(0, 0.45, 0), B * 0.55, FVector(0.26, 0.05, 0.26), kDark);
		Box(O, P + FVector(0, 0.20, 0), B * 0.55, FVector(0.04, 0.20, 0.04), kSteel);
		Box(O, P + FVector(0, 0.85, 0) + Polar(B * 0.55, 0.24, 0) * -1.0 + FVector(0, 0, 0), B * 0.55, FVector(0.26, 0.25, 0.03), kDark);
	}

	// ---- coffee station and donuts ----
	Box(O, FVector(-R * 0.38 - 0.5, 0.47, R * 0.34), 0.0, FVector(1.6, 0.47, 0.7), kDesk);
	Box(O, FVector(-R * 0.38 - 0.5, 0.945, R * 0.34), 0.0, FVector(1.65, 0.012, 0.75), kTop);
	Box(O, FVector(-R * 0.42, 1.25, R * 0.34), 0.0, FVector(0.28, 0.30, 0.22), kDark);
	Box(O, FVector(-R * 0.42, 1.2, R * 0.34 - 0.23), 0.0, FVector(0.18, 0.02, 0.005), DfMesh::Col(1.f, 0.55f, 0.15f));

	// ---- elevator core with a doorway (doors are separate components), podium, pillar, racks, bench ----
	{
		const double Z0 = 3.9 * S, Z1 = 6.1 * S, Gap = 1.03 * S;
		Box(O, FVector(-(Gap + 2.05 * S) * 0.5, 1.7, 5.0 * S), 0.0, FVector((2.05 * S - Gap) * 0.5, 1.7, 1.1 * S), kConcrete);
		Box(O, FVector((Gap + 2.05 * S) * 0.5, 1.7, 5.0 * S), 0.0, FVector((2.05 * S - Gap) * 0.5, 1.7, 1.1 * S), kConcrete);
		Box(O, FVector(0, 2.9, 5.0 * S), 0.0, FVector(Gap, 0.5, 1.1 * S), kConcrete);                  // lintel
		Box(O, FVector(0, 1.7, Z1 - 0.1), 0.0, FVector(Gap, 1.7, 0.05), kFrame);                         // back of the car
		(void)Z0;
		Box(O, FVector(0, 0.01, 5.0 * S), 0.0, FVector(Gap, 0.01, 1.0 * S), kSteel);                     // car floor
		for (double Sx : { -1.47, 1.47 }) { ScreenQuad(O, FVector(Sx * S, 2.05, 3.9 * S - 0.02), 180.0, 0.8 * S, 0.5, DfMesh::Col(0.2f, 0.65f, 1.f)); }
	}
	Box(O, FVector(2.05, 0.55, R * 0.46 - 1.35), 168.0, FVector(0.5, 0.55, 0.4), kDesk);
	Cyl(O, R * 0.42, R * 0.32, 0.0, 3.45, 0.35, 12, kConcrete);
	for (double A : { 118.0, 142.0, 218.0, 242.0 })
	{
		const FVector P = Polar(A, R * 0.86, 1.0);
		Box(O, P, A, FVector(0.45, 1.0, 0.4), kDark);
		for (int32 k = 0; k < 6; ++k) { Box(O, P + FVector(0, -0.8 + k * 0.3, 0), A, FVector(0.3, 0.015, 0.41), (k % 2) ? DfMesh::Col(0.2f, 1.f, 0.35f) : DfMesh::Col(1.f, 0.7f, 0.2f)); }
	}
	Box(O, Polar(196.0, R * 0.8, 0.25), 196.0, FVector(0.9, 0.25, 0.3), kDesk);

	// ---- desk props: binoculars, light gun, fern, wall clock ----
	{
		auto BayPoint = [&](double B, double Lx, double Ly, double Lz) -> FVector
		{
			const double Br = Rad(B);
			const FVector Rt(FMath::Cos(Br), 0, FMath::Sin(Br)), Fw(FMath::Sin(Br), 0, -FMath::Cos(Br));
			return Polar(B, EdgeR, 0.0) + Rt * (Lx * SB) - Fw * (Lz * SB) + FVector(0, Ly, 0);
		};
		Box(O, BayPoint(29.0, 1.2, 0.80, 0.12), 17.0, FVector(0.10, 0.06, 0.12), kDark);
		Box(O, BayPoint(-29.0, -1.2, 0.80, 0.12), -21.0, FVector(0.08, 0.05, 0.18), kDark);
		LightGunPos = BayPoint(-29.0, -1.2, 0.95, 0.12) + FVector(FMath::Sin(Rad(-21.0)), 0, -FMath::Cos(Rad(-21.0))) * 0.3;
		Box(O, BayPoint(0.0, -1.25, 0.8, 0.15), 0.0, FVector(0.08, 0.05, 0.08), DfMesh::Col(0.20f, 0.5f, 0.2f));                    // fern pot
		Box(O, BayPoint(0.0, -1.25, 0.98, 0.15), 0.0, FVector(0.14, 0.12, 0.14), DfMesh::Col(0.12f, 0.45f, 0.14f));                 // fern
		Cyl(O, R * 0.25, R * 0.42 + 0.4, 2.0, 2.05, 0.2, 16, kDark);                                                               // wall clock disc
	}
	Push(Shell, 0, O, ResolveMaterial());
	if (GlassMaterial) { Push(Shell, 1, G, GlassMaterial); }   // glass only when a translucent material was provided

	// ---- ATC screen ----
	{
		FSection Sc;
		ScreenQuad(Sc, AtcCentre, 0.0, AtcScreenWidthM, AtcScreenHeightM, DfMesh::Col(0.05f, 0.12f, 0.20f));
		Push(AtcScreen, 0, Sc, ResolveMaterial());
		AtcScreenAnchor->SetRelativeLocation(L(AtcCentre));
		AtcScreenAnchor->SetRelativeRotation(FRotator(0.f, 90.f, 0.f)); // +X toward the operator (south)
	}

	// ---- centre chair (spins) ----
	{
		FSection C;
		const FColor Fabric = DfMesh::Col(0.07f, 0.07f, 0.09f);
		AxBox(C, FVector(0, 0, 8), FVector(26, 26, 3), kSteel);      // star base (simplified disc)
		AxBox(C, FVector(0, 0, 28), FVector(3, 3, 20), kSteel);      // gas lift
		AxBox(C, FVector(0, 0, 50), FVector(26, 26, 5), Fabric);     // seat; forward = +X, right = +Y
		AxBox(C, FVector(-24, 0, 82), FVector(3, 26, 27), Fabric);   // back rest, behind the operator
		Push(Chair, 0, C, ResolveMaterial());
		Chair->SetRelativeLocation(L(0, 0, -(EdgeR - 1.15)));
	}

	// ---- elevator door leaves ----
	{
		FSection D;
		AxBox(D, FVector(0, 0, 120), FVector(51.5 * S, 2, 120), DfMesh::Col(0.62f, 0.64f, 0.67f));
		Push(DoorLeft, 0, D, ResolveMaterial());
		Push(DoorRight, 0, D, ResolveMaterial());
	}

	// ---- paper plane ----
	{
		FSection P;
		AxBox(P, FVector(0, 0, 0), FVector(10, 1, 7), DfMesh::Col(0.95f, 0.95f, 0.92f));
		Push(PaperPlane, 0, P, ResolveMaterial());
		PaperPlane->SetVisibility(false);
	}

	// ---- lights ----
	CabLight->SetRelativeLocation(L(0, 3.2, 0));
	CabLight->SetIntensity(CabLightIntensity);
	CabLight->SetAttenuationRadius(1500.f);
	CabLight->SetLightColor(FLinearColor(1.f, 0.95f, 0.88f));
	LightGunLight->SetRelativeLocation(L(LightGunPos));
	AlarmLight->SetRelativeLocation(L(R * 0.42, 1.6, R * 0.32));

	LastDoor = LastBlinds = LastLightGunFlash = -1.f; LastChairHeading = -999.f; LastDonuts = LastLightGunColour = -1;
	bBuilt = true;
	SetElevatorDoorOpen(0.f);
	SetDonutsRemaining(6);
	SetLightGunColour(0, 0.f);
	UE_LOG(LogDfl, Log, TEXT("Tower cab built for %s: radius %.1f m, floor at %.1f m"), *Icao, CabRadiusM, CabHeightM);
}

void ADfTowerCab::SetAtcScreenMaterial(UMaterialInterface* Material)
{
	if (AtcScreen && Material) { AtcScreen->SetMaterial(0, Material); }
}

UMaterialInstanceDynamic* ADfTowerCab::SetAtcScreenRenderTarget(UMaterialInterface* BaseMaterial, UTextureRenderTarget2D* RenderTarget, FName TextureParam)
{
	if (!AtcScreen || !BaseMaterial) { return nullptr; }
	UMaterialInstanceDynamic* Mid = UMaterialInstanceDynamic::Create(BaseMaterial, this);
	if (Mid && RenderTarget) { Mid->SetTextureParameterValue(TextureParam, RenderTarget); }
	if (Mid) { AtcScreen->SetMaterial(0, Mid); }
	return Mid;
}

void ADfTowerCab::SetElevatorDoorOpen(float Open01)
{
	if (!bBuilt || FMath::IsNearlyEqual(Open01, LastDoor, 0.002f)) { return; }
	LastDoor = Open01;
	const double S = CabRadiusM / 9.0;
	const double Slide = FMath::Clamp(Open01, 0.f, 1.f) * 0.72;
	const double Z = 4.2 * S + 0.03;
	if (DoorLeft) { DoorLeft->SetRelativeLocation(L(-(0.515 + Slide) * S, 0.0, Z)); }
	if (DoorRight) { DoorRight->SetRelativeLocation(L((0.515 + Slide) * S, 0.0, Z)); }
}

void ADfTowerCab::SetChairHeading(float HeadingDeg)
{
	if (!bBuilt || FMath::IsNearlyEqual(HeadingDeg, LastChairHeading, 0.05f)) { return; }
	LastChairHeading = HeadingDeg;
	if (Chair) { Chair->SetRelativeRotation(FRotator(0.f, HeadingDeg - 90.f, 0.f)); }
}

void ADfTowerCab::BuildBlinds(float Tint)
{
	FSection B;
	const double Drop = FMath::Clamp(Tint, 0.f, 0.65f) * 1.4;
	if (Drop > 0.02)
	{
		const int32 N = 20;
		const double RW = FMath::Max(CabRadiusM * 0.944, dfl::cab_edge_radius(CabRadiusM) + 0.9);
		const double Wd = RW * FMath::Tan(Rad(180.0 / N));
		for (int32 k = 0; k < N; ++k)
		{
			const double A = 360.0 * k / N;
			if (FMath::Abs(FMath::Fmod(dfl::kBalconyDoorDeg - A + 540.0, 360.0) - 180.0) < 180.0 / N) { continue; } // leave the door pane open
			Box(B, Polar(A, RW - 0.10, 3.2 - Drop * 0.5), A, FVector(Wd * 0.98, Drop * 0.5, 0.015), DfMesh::Col(0.06f, 0.07f, 0.08f));
		}
	}
	Push(Blinds, 0, B, ResolveMaterial());
}

void ADfTowerCab::SetBlindsTint(float Tint)
{
	if (!bBuilt || FMath::IsNearlyEqual(Tint, LastBlinds, 0.002f)) { return; }
	LastBlinds = Tint;
	BuildBlinds(Tint);
}

void ADfTowerCab::BuildDonuts(int32 Count)
{
	FSection D;
	const double R = CabRadiusM;
	const FVector Base(-R * 0.38 + 0.606, 0.0, R * 0.34 + 0.129);
	Box(D, Base + FVector(0, 0.99, 0), 12.0, FVector(0.23, 0.02, 0.18), DfMesh::Col(0.96f, 0.62f, 0.74f));
	const double H = Rad(12.0);
	const FVector Rt(FMath::Cos(H), 0, FMath::Sin(H)), Fw(FMath::Sin(H), 0, -FMath::Cos(H));
	for (int32 d = 0; d < FMath::Clamp(Count, 0, 6); ++d)
	{
		const double Col = (d % 3) - 1.0, Row = (d / 3) - 0.5;
		const FVector P = Base + Rt * (Col * 0.13) + Fw * (Row * 0.13);
		Cyl(D, P.X, P.Z, 1.01, 1.05, 0.05, 10, (d % 2 == 0) ? DfMesh::Col(0.96f, 0.48f, 0.68f) : DfMesh::Col(0.38f, 0.22f, 0.14f));
	}
	Push(Donuts, 0, D, ResolveMaterial());
}

void ADfTowerCab::SetDonutsRemaining(int32 Count)
{
	if (!bBuilt || Count == LastDonuts) { return; }
	LastDonuts = Count;
	BuildDonuts(Count);
}

void ADfTowerCab::BuildLens(int32 ColourIndex)
{
	static const FLinearColor Cols[3] = { FLinearColor(0.1f, 1.f, 0.3f), FLinearColor(1.f, 0.15f, 0.12f), FLinearColor(1.f, 1.f, 0.95f) };
	const FLinearColor C = Cols[FMath::Clamp(ColourIndex, 0, 2)];
	FSection S;
	Box(S, LightGunPos, -21.0, FVector(0.07, 0.07, 0.015), DfMesh::Col(C.R, C.G, C.B));
	Push(LightGunLens, 0, S, ResolveMaterial());
	if (LightGunLight) { LightGunLight->SetLightColor(C); }
}

void ADfTowerCab::SetLightGunColour(int32 ColourIndex, float FlashSecondsLeft)
{
	if (!bBuilt) { return; }
	if (ColourIndex != LastLightGunColour) { LastLightGunColour = ColourIndex; BuildLens(ColourIndex); }
	if (!FMath::IsNearlyEqual(FlashSecondsLeft, LastLightGunFlash, 0.01f) && LightGunLight)
	{
		LastLightGunFlash = FlashSecondsLeft;
		LightGunLight->SetIntensity(FlashSecondsLeft > 0.f ? 4000.f : 60.f);
	}
}

void ADfTowerCab::SetAlarm(float FlashSecondsLeft)
{
	if (!AlarmLight) { return; }
	const UWorld* W = GetWorld();
	const double T = W ? W->GetTimeSeconds() : 0.0;
	const bool bOn = FlashSecondsLeft > 0.f && FMath::Sin(T * 8.0) > 0.0;
	AlarmLight->SetIntensity(bOn ? 8000.f : 0.f);
}

void ADfTowerCab::SetPaperPlane(bool bActive, FVector LocalPosM, float HeadingDeg)
{
	if (!PaperPlane) { return; }
	PaperPlane->SetVisibility(bActive);
	if (bActive)
	{
		PaperPlane->SetRelativeLocation(L(LocalPosM));
		PaperPlane->SetRelativeRotation(FRotator(0.f, HeadingDeg - 90.f, 0.f));
	}
}

void ADfTowerCab::ApplyCabState(const dfl::CabState& St)
{
	if (!bBuilt) { return; }
	SetElevatorDoorOpen(St.elevator_door_open);
	SetChairHeading(St.seated_in_chair ? St.yaw_deg + St.chair_spin_deg : 0.f);
	SetBlindsTint(St.blinds_tint);
	SetDonutsRemaining(St.donuts_remaining);
	SetLightGunColour(static_cast<int32>(St.light_gun_color), St.light_gun_flash_s);
	SetAlarm(St.alarm_flash_s);
	SetPaperPlane(St.paper_plane.active, FVector(St.paper_plane.local_pos.x, St.paper_plane.local_pos.y, St.paper_plane.local_pos.z), St.paper_plane.yaw_deg);
}
