#pragma once

#include "CoreMinimal.h"
#include "ProceduralMeshComponent.h"
#include "Data/DfGeo.h"
#include "Dfl/scatter.h"
#include <algorithm>
#include <vector>

// Helpers for building ProceduralMeshComponent sections from airport data (owner: gfx-world).
//
// FRAME: UE.X = east*100, UE.Y = south*100, UE.Z = up*100 (see UDfCoordinates); one UE unit = 1 cm.
//
// =====================================================================================================================
// UV / VERTEX-ATTRIBUTE CONTRACT (shared with the material package; materials depend on it - do not change lightly)
// ---------------------------------------------------------------------------------------------------------------------
// UV0 is NEVER an atlas. It is a metric, unwrapped coordinate so a material scaled by 1/tileSizeMetres tiles seamlessly:
//   terrain, water, pavement, markings, roads, rail:  U = East in metres,  V = South in metres   (= UE.X/100, UE.Y/100)
//   building walls:                                    U = metres along the wall, continuous around the footprint
//                                                      (cumulative perimeter, starts at 0 at the first footprint vertex),
//                                                      V = metres of height above the ground (BaseY of the footprint;
//                                                      the sunk foundation strip has V in [-1, 0])
//   building roofs (flat and gable):                   U = East metres, V = South metres (world planar projection)
// Ground-floor / upper-floor banding: walls of buildings taller than 6 m are split at V = 4.5 m. The ground floor band
//   (V < 4.5) is tinted 0.88 of the upper band; materials may use V to draw shop-fronts / window rows.
// Tangents are supplied (TangentX = direction of increasing U, TangentY = direction of increasing V, no flip), so
//   tangent-space normal maps work on every section.
//
// VERTEX COLOUR RGB = base tint (land-cover tint for terrain, per-building tint for walls/roofs, paint colour for markings).
// VERTEX COLOUR ALPHA:
//   Terrain sections: SURFACE ID (raw byte, read it as round(A * 255)):
//        0 grass   1 forest floor   2 farmland   3 built-up / dirt   4 sand / shore   5 rock (steep slope)
//        6 sea bed / lake bed (only visible through the water surface)
//      Each terrain vertex carries ONE dominant id; the material should blend between ids using the interpolated alpha
//      (e.g. compare against id +- 0.5/255 with smoothsteps) and may add noise to the blend.
//   Water section: alpha = water depth, 0 = shoreline .. 255 = 6 m or deeper (use for shore foam / transparency fade).
//   All other sections: alpha = 255.
// =====================================================================================================================

namespace DfMesh
{
	FORCEINLINE FVector P(double EastM, double SouthM, double UpM) { return FVector(EastM * 100.0, SouthM * 100.0, UpM * 100.0); }
	FORCEINLINE FColor Col(float R, float G, float B) { return FLinearColor(R, G, B).ToFColor(false); }
	FORCEINLINE FColor ColA(float R, float G, float B, uint8 Alpha) { FColor Out = FLinearColor(R, G, B).ToFColor(false); Out.A = Alpha; return Out; }
	FORCEINLINE FColor Mul(const FColor& In, float F)
	{
		return FColor(static_cast<uint8>(FMath::Clamp(In.R * F, 0.f, 255.f)), static_cast<uint8>(FMath::Clamp(In.G * F, 0.f, 255.f)),
			static_cast<uint8>(FMath::Clamp(In.B * F, 0.f, 255.f)), In.A);
	}
	FORCEINLINE float Smooth01(float X) { X = FMath::Clamp(X, 0.f, 1.f); return X * X * (3.f - 2.f * X); }
	/** World-planar UV in metres (U east, V south). */
	FORCEINLINE FVector2D WorldUV(const FVector& Pos) { return FVector2D(Pos.X * 0.01, Pos.Y * 0.01); }

	struct FSection
	{
		TArray<FVector> V;
		TArray<int32> T;
		TArray<FVector> N;
		TArray<FVector2D> UV;
		TArray<FColor> C;
		TArray<FProcMeshTangent> Tg;

		/** Planar vertex: UV = world metres, tangent = east projected onto the surface. */
		int32 Add(const FVector& Pos, const FVector& Normal, const FColor& Color)
		{
			FVector Tx = (FVector(1, 0, 0) - Normal * Normal.X).GetSafeNormal();
			if (Tx.IsNearlyZero()) { Tx = FVector(0, 1, 0); }
			return AddFull(Pos, Normal, Color, WorldUV(Pos), Tx);
		}
		/** Fully specified vertex. */
		int32 AddFull(const FVector& Pos, const FVector& Normal, const FColor& Color, const FVector2D& Uv, const FVector& TangentX)
		{
			V.Add(Pos); N.Add(Normal); C.Add(Color); UV.Add(Uv); Tg.Add(FProcMeshTangent(TangentX, false));
			return V.Num() - 1;
		}

		/** Adds a triangle wound so that its front face points along `Want` (UE front faces are clockwise). */
		void Tri(int32 A, int32 B, int32 Cc, const FVector& Want)
		{
			const FVector G = FVector::CrossProduct(V[B] - V[A], V[Cc] - V[A]);
			if (FVector::DotProduct(G, Want) >= 0.0) { T.Add(A); T.Add(B); T.Add(Cc); }
			else { T.Add(A); T.Add(Cc); T.Add(B); }
		}
		void Quad(int32 A, int32 B, int32 Cc, int32 D, const FVector& Want) { Tri(A, B, Cc, Want); Tri(A, Cc, D, Want); }
		/** Visible from both sides (skirts, parapets). */
		void TriBoth(int32 A, int32 B, int32 Cc) { T.Add(A); T.Add(B); T.Add(Cc); T.Add(A); T.Add(Cc); T.Add(B); }

		bool IsEmpty() const { return V.Num() == 0 || T.Num() == 0; }
	};

	/** Sections split into square world tiles so the engine can cull them. */
	struct FTiledSections
	{
		float TileM;
		TMap<int32, FSection> Tiles;
		explicit FTiledSections(float InTileM) : TileM(InTileM) {}
		FSection& At(double EastM, double SouthM)
		{
			const int32 Ix = FMath::Clamp(FMath::FloorToInt(static_cast<float>(EastM) / TileM), -500, 500);
			const int32 Iz = FMath::Clamp(FMath::FloorToInt(static_cast<float>(SouthM) / TileM), -500, 500);
			return Tiles.FindOrAdd((Ix + 512) * 1024 + (Iz + 512));
		}
	};

	inline std::vector<dfl::world::WPt> ToRing(const TArray<FVector2D>& In)
	{
		std::vector<dfl::world::WPt> Out; Out.reserve(In.Num());
		for (const FVector2D& Pt : In) { Out.push_back(dfl::world::WPt{ Pt.X, Pt.Y }); }
		return Out;
	}

	/** Polyline offset sideways by OffM (positive = left of travel in the east/south frame). */
	inline void OffsetPolyline(const TArray<FVector2D>& In, float OffM, TArray<FVector2D>& Out)
	{
		Out.Reset();
		const int32 Count = In.Num();
		for (int32 i = 0; i < Count; ++i)
		{
			const FVector2D D0 = (i > 0 ? In[i] - In[i - 1] : (Count > 1 ? In[1] - In[0] : FVector2D(1, 0))).GetSafeNormal();
			const FVector2D D1 = (i < Count - 1 ? In[i + 1] - In[i] : D0).GetSafeNormal();
			FVector2D Mid = FVector2D(-D0.Y, D0.X) + FVector2D(-D1.Y, D1.X);
			const double ML = Mid.Size();
			Mid = ML < 0.1 ? FVector2D(-D1.Y, D1.X) : Mid / ML;
			Out.Add(In[i] + Mid * OffM);
		}
	}

	/** A road/taxiway/runway ribbon following the terrain. */
	inline void AddRibbon(FSection& S, const TArray<FVector2D>& In, float WidthM, const FDfTerrain& Ter, float YOffM, int32 Level, const FColor& Color, float MaxStepM = 60.f)
	{
		if (In.Num() < 2 || WidthM <= 0.f) { return; }

		TArray<FVector2D> Pts; Pts.Reserve(In.Num());
		Pts.Add(In[0]);
		for (int32 i = 1; i < In.Num(); ++i)
		{
			const FVector2D Seg = In[i] - In[i - 1];
			const double Len = Seg.Size();
			if (Len < 0.05) { continue; }
			const int32 Steps = FMath::Max(1, FMath::CeilToInt(Len / MaxStepM));
			for (int32 k = 1; k <= Steps; ++k) { Pts.Add(In[i - 1] + Seg * (static_cast<double>(k) / Steps)); }
		}
		const int32 Count = Pts.Num();
		if (Count < 2) { return; }

		TArray<float> Dist; Dist.SetNumUninitialized(Count);
		Dist[0] = 0.f;
		for (int32 i = 1; i < Count; ++i) { Dist[i] = Dist[i - 1] + static_cast<float>((Pts[i] - Pts[i - 1]).Size()); }
		const float Total = Dist[Count - 1];

		const FVector Up(0, 0, 1);
		const int32 Base = S.V.Num();
		for (int32 i = 0; i < Count; ++i)
		{
			const FVector2D D0 = (i > 0 ? Pts[i] - Pts[i - 1] : Pts[i + 1] - Pts[i]).GetSafeNormal();
			const FVector2D D1 = (i < Count - 1 ? Pts[i + 1] - Pts[i] : Pts[i] - Pts[i - 1]).GetSafeNormal();
			const FVector2D N0(-D0.Y, D0.X), N1(-D1.Y, D1.X);
			FVector2D M = N0 + N1;
			const double ML = M.Size();
			M = ML < 0.1 ? N1 : M / ML;
			const double Miter = FMath::Min(1.0 / FMath::Max(FVector2D::DotProduct(M, N1), 0.5), 2.0);
			const FVector2D Off = M * (WidthM * 0.5 * Miter);

			float Lift = 0.f;
			if (Level > 0) { Lift = Level * 6.5f * Smooth01(FMath::Min(Dist[i], Total - Dist[i]) / 80.f); }
			const float Y = Ter.Ground(Pts[i].X, Pts[i].Y) + YOffM + Lift;
			S.Add(P(Pts[i].X + Off.X, Pts[i].Y + Off.Y, Y), Up, Color);
			S.Add(P(Pts[i].X - Off.X, Pts[i].Y - Off.Y, Y), Up, Color);
		}
		for (int32 i = 0; i + 1 < Count; ++i)
		{
			const int32 A = Base + 2 * i;
			S.Quad(A, A + 1, A + 3, A + 2, Up);
		}
	}

	/** Flat rectangle centred at (CxM, CzM); DirX/DirZ = unit vector of the long axis (east, south). Split into <= MaxPieceM pieces so it follows the terrain. */
	inline void AddOrientedRect(FSection& S, const FDfTerrain& Ter, double CxM, double CzM, double DirX, double DirZ, double AlongM, double WidM, float YOffM, const FColor& Color, double MaxPieceM = 40.0)
	{
		if (AlongM <= 0.0 || WidM <= 0.0) { return; }
		const FVector Up(0, 0, 1);
		const int32 Pieces = FMath::Max(1, FMath::CeilToInt(static_cast<float>(AlongM / MaxPieceM)));
		const double PieceLen = AlongM / Pieces;
		const double RightX = -DirZ, RightZ = DirX;  // perpendicular (either side is fine for a symmetric rectangle)
		for (int32 k = 0; k < Pieces; ++k)
		{
			const double S0 = -AlongM * 0.5 + k * PieceLen, S1 = S0 + PieceLen;
			int32 Idx[4]; int32 n = 0;
			const double Ss[4] = { S0, S1, S1, S0 };
			const double Ls[4] = { -0.5 * WidM, -0.5 * WidM, 0.5 * WidM, 0.5 * WidM };
			for (int32 c = 0; c < 4; ++c)
			{
				const double X = CxM + DirX * Ss[c] + RightX * Ls[c], Z = CzM + DirZ * Ss[c] + RightZ * Ls[c];
				Idx[n++] = S.Add(P(X, Z, Ter.Ground(static_cast<float>(X), static_cast<float>(Z)) + YOffM), Up, Color);
			}
			S.Quad(Idx[0], Idx[1], Idx[2], Idx[3], Up);
		}
	}

	/** Flat polygon draped on the terrain. */
	inline void AddFlatPoly(FSection& S, const TArray<FVector2D>& InPts, const FDfTerrain& Ter, float YOffM, const FColor& Color)
	{
		const std::vector<dfl::world::WPt> Ring = dfl::world::clean_ring(ToRing(InPts));
		std::vector<int> Idx; dfl::world::ear_clip(Ring, Idx);
		if (Idx.size() < 3) { return; }
		const FVector Up(0, 0, 1);
		const int32 Base = S.V.Num();
		for (const dfl::world::WPt& Pt : Ring) { S.Add(P(Pt.x, Pt.z, Ter.Ground(static_cast<float>(Pt.x), static_cast<float>(Pt.z)) + YOffM), Up, Color); }
		for (size_t i = 0; i + 2 < Idx.size(); i += 3) { S.Tri(Base + Idx[i], Base + Idx[i + 1], Base + Idx[i + 2], Up); }
	}

	/** One wall quad strip between heights Y0 and Y1 (world metres, absolute) of the edge A-B, UV per the contract. */
	inline void AddWallQuad(FSection& S, const dfl::world::WPt& A, const dfl::world::WPt& B, float Y0, float Y1, float BaseY,
		double U0, double U1, const FVector& Out, const FVector& TanX, const FColor& Color)
	{
		const int32 I0 = S.AddFull(P(A.x, A.z, Y0), Out, Color, FVector2D(U0, Y0 - BaseY), TanX);
		const int32 I1 = S.AddFull(P(B.x, B.z, Y0), Out, Color, FVector2D(U1, Y0 - BaseY), TanX);
		const int32 I2 = S.AddFull(P(B.x, B.z, Y1), Out, Color, FVector2D(U1, Y1 - BaseY), TanX);
		const int32 I3 = S.AddFull(P(A.x, A.z, Y1), Out, Color, FVector2D(U0, Y1 - BaseY), TanX);
		S.Quad(I0, I1, I2, I3, Out);
	}

	/** Extruded building: banded walls, flat roof with parapet, or a gable roof on small rectangular houses. */
	inline void AddBuilding(FSection& S, const TArray<FVector2D>& InPts, float HeightM, const FDfTerrain& Ter, const FColor& Wall, const FColor& Roof, bool bAllowGable = true)
	{
		using namespace dfl::world;
		std::vector<WPt> Ring = clean_ring(ToRing(InPts));
		const int32 N = static_cast<int32>(Ring.size());
		if (N < 3 || HeightM <= 0.f) { return; }
		const double Area2 = polygon_area2(Ring);
		if (FMath::Abs(Area2) < 2e-3) { return; }
		if (Area2 < 0.0) { std::reverse(Ring.begin(), Ring.end()); }
		const double AreaM2 = FMath::Abs(Area2) * 0.5;

		float BaseY = TNumericLimits<float>::Max();
		for (const WPt& Pt : Ring) { BaseY = FMath::Min(BaseY, Ter.Ground(static_cast<float>(Pt.x), static_cast<float>(Pt.z))); }
		const float Floor = BaseY - 1.0f;      // sink into slopes so there is never a gap or z-fight with the terrain
		const float Eave = BaseY + HeightM;

		GableFit Gable;
		if (bAllowGable && N == 4 && AreaM2 < 260.0 && HeightM <= 12.f) { Gable = fit_gable(Ring); }
		const bool bGable = Gable.ok;
		const float Rise = bGable ? gable_rise(static_cast<float>(Gable.width)) : 0.f;
		const float Parapet = (!bGable && HeightM >= 6.f && AreaM2 > 60.0) ? 0.9f : 0.f;
		const bool bBand = HeightM > 6.f;
		const float BandY = BaseY + 4.5f;

		const std::vector<double> Cum = perimeter_cumulative(Ring);
		for (int32 i = 0; i < N; ++i)
		{
			const WPt& A = Ring[i]; const WPt& B = Ring[(i + 1) % N];
			const double Ex = B.x - A.x, Ez = B.z - A.z;
			const double L = FMath::Sqrt(Ex * Ex + Ez * Ez);
			if (L < 0.05) { continue; }
			const FVector Out(Ez / L, -Ex / L, 0.0);   // outward for a counter-clockwise ring in (east, south)
			const FVector TanX(Ex / L, Ez / L, 0.0);
			const double U0 = Cum[i], U1 = Cum[i + 1];
			if (bBand)
			{
				AddWallQuad(S, A, B, Floor, BandY, BaseY, U0, U1, Out, TanX, Mul(Wall, 0.88f));
				AddWallQuad(S, A, B, BandY, Eave, BaseY, U0, U1, Out, TanX, Wall);
			}
			else { AddWallQuad(S, A, B, Floor, Eave, BaseY, U0, U1, Out, TanX, Wall); }
			if (Parapet > 0.f)
			{
				AddWallQuad(S, A, B, Eave, Eave + Parapet, BaseY, U0, U1, Out, TanX, Mul(Wall, 0.95f));
				// inner face of the parapet: same quad, reversed
				const FVector In = -Out;
				const int32 I0 = S.AddFull(P(A.x, A.z, Eave), In, Wall, FVector2D(U0, Eave - BaseY), TanX);
				const int32 I1 = S.AddFull(P(B.x, B.z, Eave), In, Wall, FVector2D(U1, Eave - BaseY), TanX);
				const int32 I2 = S.AddFull(P(B.x, B.z, Eave + Parapet), In, Wall, FVector2D(U1, Eave + Parapet - BaseY), TanX);
				const int32 I3 = S.AddFull(P(A.x, A.z, Eave + Parapet), In, Wall, FVector2D(U0, Eave + Parapet - BaseY), TanX);
				S.Quad(I0, I1, I2, I3, In);
			}
			if (bGable && (i == Gable.short_edge_a || i == (Gable.short_edge_a + 2) % 4))
			{
				// triangular gable end in wall colour
				const WPt& Ridge = (i == Gable.short_edge_a) ? Gable.ridge_a : Gable.ridge_b;
				const int32 I0 = S.AddFull(P(A.x, A.z, Eave), Out, Wall, FVector2D(U0, Eave - BaseY), TanX);
				const int32 I1 = S.AddFull(P(B.x, B.z, Eave), Out, Wall, FVector2D(U1, Eave - BaseY), TanX);
				const int32 I2 = S.AddFull(P(Ridge.x, Ridge.z, Eave + Rise), Out, Wall, FVector2D(0.5 * (U0 + U1), Eave + Rise - BaseY), TanX);
				S.Tri(I0, I1, I2, Out);
			}
		}

		if (bGable)
		{
			const int32 S0 = Gable.short_edge_a;
			const int32 LongEdges[2] = { (S0 + 1) % 4, (S0 + 3) % 4 };
			for (int32 e = 0; e < 2; ++e)
			{
				const int32 Ei = LongEdges[e];
				const WPt& A = Ring[Ei]; const WPt& B = Ring[(Ei + 1) % 4];
				const WPt& R0 = (e == 0) ? Gable.ridge_b : Gable.ridge_a;   // ridge end above corner B
				const WPt& R1 = (e == 0) ? Gable.ridge_a : Gable.ridge_b;   // ridge end above corner A
				const FVector Pa = P(A.x, A.z, Eave), Pb = P(B.x, B.z, Eave), Pr0 = P(R0.x, R0.z, Eave + Rise), Pr1 = P(R1.x, R1.z, Eave + Rise);
				FVector Nrm = FVector::CrossProduct(Pb - Pa, Pr0 - Pa).GetSafeNormal();
				if (Nrm.Z < 0.0) { Nrm = -Nrm; }
				FVector Tx = (FVector(1, 0, 0) - Nrm * Nrm.X).GetSafeNormal();
				if (Tx.IsNearlyZero()) { Tx = FVector(0, 1, 0); }
				const int32 I0 = S.AddFull(Pa, Nrm, Roof, WorldUV(Pa), Tx);
				const int32 I1 = S.AddFull(Pb, Nrm, Roof, WorldUV(Pb), Tx);
				const int32 I2 = S.AddFull(Pr0, Nrm, Roof, WorldUV(Pr0), Tx);
				const int32 I3 = S.AddFull(Pr1, Nrm, Roof, WorldUV(Pr1), Tx);
				S.Quad(I0, I1, I2, I3, Nrm);
			}
			return;
		}

		std::vector<int> Idx; ear_clip(Ring, Idx);
		if (Idx.size() >= 3)
		{
			const FVector Up(0, 0, 1);
			const int32 Base = S.V.Num();
			for (const WPt& Pt : Ring) { S.Add(P(Pt.x, Pt.z, Eave), Up, Roof); }
			for (size_t i = 0; i + 2 < Idx.size(); i += 3) { S.Tri(Base + Idx[i], Base + Idx[i + 1], Base + Idx[i + 2], Up); }
		}
	}

	/** Oriented box (used for procedural terminals when no polygon data exists). */
	inline void AddBox(FSection& S, double CxM, double CzM, double WidthM, double HeightM, double DepthM, double YawCompassDeg, float BaseYM, const FColor& Wall, const FColor& Roof)
	{
		// Heading h (0=N, 90=E): forward = (sin h, -cos h) in (east, south).
		const double H = FMath::DegreesToRadians(YawCompassDeg);
		const FVector2D Fwd(FMath::Sin(H), -FMath::Cos(H));
		const FVector2D Right(FMath::Cos(H), FMath::Sin(H));
		const FVector2D Ctr(CxM, CzM);
		TArray<FVector2D> Pts;
		Pts.Add(Ctr - Right * (WidthM * 0.5) - Fwd * (DepthM * 0.5));
		Pts.Add(Ctr + Right * (WidthM * 0.5) - Fwd * (DepthM * 0.5));
		Pts.Add(Ctr + Right * (WidthM * 0.5) + Fwd * (DepthM * 0.5));
		Pts.Add(Ctr - Right * (WidthM * 0.5) + Fwd * (DepthM * 0.5));
		FDfTerrain Flat; // flat ground at the field datum
		AddBuilding(S, Pts, static_cast<float>(HeightM), Flat, Wall, Roof, false);
		(void)BaseYM;
	}
}
