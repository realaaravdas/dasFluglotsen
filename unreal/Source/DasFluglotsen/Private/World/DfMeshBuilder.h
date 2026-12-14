#pragma once

#include "CoreMinimal.h"
#include "ProceduralMeshComponent.h"
#include "Data/DfGeo.h"

// Small helpers for building ProceduralMeshComponent sections from airport data.
// Frame: UE.X = east*100, UE.Y = south*100, UE.Z = up*100 (see UDfCoordinates).

namespace DfMesh
{
	FORCEINLINE FVector P(double EastM, double SouthM, double UpM) { return FVector(EastM * 100.0, SouthM * 100.0, UpM * 100.0); }
	FORCEINLINE FColor Col(float R, float G, float B) { return FLinearColor(R, G, B).ToFColor(false); }
	FORCEINLINE float Smooth01(float T) { T = FMath::Clamp(T, 0.f, 1.f); return T * T * (3.f - 2.f * T); }

	struct FSection
	{
		TArray<FVector> V;
		TArray<int32> T;
		TArray<FVector> N;
		TArray<FVector2D> UV;
		TArray<FColor> C;

		int32 Add(const FVector& Pos, const FVector& Normal, const FColor& Color)
		{
			V.Add(Pos); N.Add(Normal); C.Add(Color);
			UV.Add(FVector2D(Pos.X * 0.0001, Pos.Y * 0.0001));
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

		bool IsEmpty() const { return V.Num() == 0 || T.Num() == 0; }
	};

	/** Ear-clipping triangulation of a simple polygon (no holes). Returns indices into Pts. */
	inline void EarClip(const TArray<FVector2D>& Pts, TArray<int32>& Out)
	{
		int32 N = Pts.Num();
		if (N > 1 && Pts[0].Equals(Pts[N - 1], 0.001)) { --N; } // closed ring
		if (N < 3) { return; }

		double Area = 0.0;
		for (int32 i = 0; i < N; ++i) { const FVector2D& A = Pts[i]; const FVector2D& B = Pts[(i + 1) % N]; Area += A.X * B.Y - B.X * A.Y; }
		if (FMath::Abs(Area) < 1e-6) { return; }

		TArray<int32> Idx; Idx.Reserve(N);
		for (int32 i = 0; i < N; ++i) { Idx.Add(Area > 0.0 ? i : N - 1 - i); } // counter-clockwise

		auto Cross = [](const FVector2D& A, const FVector2D& B, const FVector2D& C) { return (B.X - A.X) * (C.Y - A.Y) - (B.Y - A.Y) * (C.X - A.X); };

		int32 Guard = 0;
		while (Idx.Num() > 3 && Guard++ < N * N)
		{
			bool bClipped = false;
			for (int32 i = 0; i < Idx.Num(); ++i)
			{
				const int32 Ia = Idx[(i + Idx.Num() - 1) % Idx.Num()], Ib = Idx[i], Ic = Idx[(i + 1) % Idx.Num()];
				const FVector2D& A = Pts[Ia]; const FVector2D& B = Pts[Ib]; const FVector2D& C = Pts[Ic];
				if (Cross(A, B, C) <= 1e-9) { continue; } // reflex or degenerate corner
				bool bInside = false;
				for (int32 j = 0; j < Idx.Num() && !bInside; ++j)
				{
					const int32 K = Idx[j];
					if (K == Ia || K == Ib || K == Ic) { continue; }
					const FVector2D& Q = Pts[K];
					if (Q.Equals(A, 1e-6) || Q.Equals(B, 1e-6) || Q.Equals(C, 1e-6)) { continue; }
					bInside = Cross(A, B, Q) >= 0.0 && Cross(B, C, Q) >= 0.0 && Cross(C, A, Q) >= 0.0;
				}
				if (bInside) { continue; }
				Out.Add(Ia); Out.Add(Ib); Out.Add(Ic);
				Idx.RemoveAt(i);
				bClipped = true;
				break;
			}
			if (!bClipped)
			{
				// Self-touching or degenerate ring: fan the rest so we always terminate.
				for (int32 i = 1; i + 1 < Idx.Num(); ++i) { Out.Add(Idx[0]); Out.Add(Idx[i]); Out.Add(Idx[i + 1]); }
				return;
			}
		}
		if (Idx.Num() == 3) { Out.Add(Idx[0]); Out.Add(Idx[1]); Out.Add(Idx[2]); }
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
		const int32 N = Pts.Num();
		if (N < 2) { return; }

		TArray<float> Dist; Dist.SetNumUninitialized(N);
		Dist[0] = 0.f;
		for (int32 i = 1; i < N; ++i) { Dist[i] = Dist[i - 1] + static_cast<float>((Pts[i] - Pts[i - 1]).Size()); }
		const float Total = Dist[N - 1];

		const FVector Up(0, 0, 1);
		const int32 Base = S.V.Num();
		for (int32 i = 0; i < N; ++i)
		{
			const FVector2D D0 = (i > 0 ? Pts[i] - Pts[i - 1] : Pts[i + 1] - Pts[i]).GetSafeNormal();
			const FVector2D D1 = (i < N - 1 ? Pts[i + 1] - Pts[i] : Pts[i] - Pts[i - 1]).GetSafeNormal();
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
		for (int32 i = 0; i + 1 < N; ++i)
		{
			const int32 A = Base + 2 * i;
			S.Quad(A, A + 1, A + 3, A + 2, Up);
		}
	}

	/** Flat polygon draped on the terrain. */
	inline void AddFlatPoly(FSection& S, const TArray<FVector2D>& Pts, const FDfTerrain& Ter, float YOffM, const FColor& Color)
	{
		TArray<int32> Idx; EarClip(Pts, Idx);
		if (Idx.Num() < 3) { return; }
		const FVector Up(0, 0, 1);
		const int32 Base = S.V.Num();
		for (const FVector2D& Pt : Pts) { S.Add(P(Pt.X, Pt.Y, Ter.Ground(Pt.X, Pt.Y) + YOffM), Up, Color); }
		for (int32 i = 0; i + 2 < Idx.Num(); i += 3) { S.Tri(Base + Idx[i], Base + Idx[i + 1], Base + Idx[i + 2], Up); }
	}

	/** Extruded building: vertical walls plus a flat roof. */
	inline void AddBuilding(FSection& S, const TArray<FVector2D>& InPts, float HeightM, const FDfTerrain& Ter, const FColor& Wall, const FColor& Roof)
	{
		TArray<FVector2D> Pts = InPts;
		if (Pts.Num() > 1 && Pts[0].Equals(Pts.Last(), 0.001)) { Pts.Pop(); }
		const int32 N = Pts.Num();
		if (N < 3 || HeightM <= 0.f) { return; }

		double Area = 0.0;
		float BaseY = TNumericLimits<float>::Max();
		for (int32 i = 0; i < N; ++i)
		{
			const FVector2D& A = Pts[i]; const FVector2D& B = Pts[(i + 1) % N];
			Area += A.X * B.Y - B.X * A.Y;
			BaseY = FMath::Min(BaseY, Ter.Ground(A.X, A.Y));
		}
		if (FMath::Abs(Area) < 1e-3) { return; }
		const float Floor = BaseY - 1.0f; // sink into slopes
		const float Top = BaseY + HeightM;

		for (int32 i = 0; i < N; ++i)
		{
			const FVector2D& A = Pts[i]; const FVector2D& B = Pts[(i + 1) % N];
			const FVector2D E = B - A;
			const double L = E.Size();
			if (L < 0.05) { continue; }
			// Outward normal for the polygon's winding.
			const FVector2D Out2 = (Area > 0.0 ? FVector2D(E.Y, -E.X) : FVector2D(-E.Y, E.X)) / L;
			const FVector Out(Out2.X, Out2.Y, 0.0);
			const int32 V0 = S.Add(P(A.X, A.Y, Floor), Out, Wall);
			const int32 V1 = S.Add(P(B.X, B.Y, Floor), Out, Wall);
			const int32 V2 = S.Add(P(B.X, B.Y, Top), Out, Wall);
			const int32 V3 = S.Add(P(A.X, A.Y, Top), Out, Wall);
			S.Quad(V0, V1, V2, V3, Out);
		}

		TArray<int32> Idx; EarClip(Pts, Idx);
		if (Idx.Num() >= 3)
		{
			const FVector Up(0, 0, 1);
			const int32 Base = S.V.Num();
			for (const FVector2D& Pt : Pts) { S.Add(P(Pt.X, Pt.Y, Top), Up, Roof); }
			for (int32 i = 0; i + 2 < Idx.Num(); i += 3) { S.Tri(Base + Idx[i], Base + Idx[i + 1], Base + Idx[i + 2], Up); }
		}
	}

	/** Axis-aligned-in-local-space box (used for procedural terminals when no polygon data exists). */
	inline void AddBox(FSection& S, double CxM, double CzM, double WidthM, double HeightM, double DepthM, double YawCompassDeg, float BaseYM, const FColor& Wall, const FColor& Roof)
	{
		// Heading h (0=N, 90=E): forward = (sin h, -cos h) in (east, south).
		const double H = FMath::DegreesToRadians(YawCompassDeg);
		const FVector2D Fwd(FMath::Sin(H), -FMath::Cos(H));
		const FVector2D Right(FMath::Cos(H), FMath::Sin(H));
		const FVector2D C(CxM, CzM);
		TArray<FVector2D> Pts;
		Pts.Add(C - Right * (WidthM * 0.5) - Fwd * (DepthM * 0.5));
		Pts.Add(C + Right * (WidthM * 0.5) - Fwd * (DepthM * 0.5));
		Pts.Add(C + Right * (WidthM * 0.5) + Fwd * (DepthM * 0.5));
		Pts.Add(C - Right * (WidthM * 0.5) + Fwd * (DepthM * 0.5));
		FDfTerrain Flat; // flat ground at BaseYM
		AddBuilding(S, Pts, static_cast<float>(HeightM), Flat, Wall, Roof);
		(void)BaseYM;
	}
}
