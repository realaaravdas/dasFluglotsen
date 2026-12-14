#pragma once

#include "CoreMinimal.h"
#include "Data/DfData.h"
#include "Dfl/player_elevator.h"

/** Conversions between the plain-C++ core (Rust frame, metres) and Unreal (cm, X east / Y south / Z up). */
namespace DfBridge
{
	FORCEINLINE FVector ToUE(const dfl::Vec3& V) { return FVector(static_cast<double>(V.x) * 100.0, static_cast<double>(V.z) * 100.0, static_cast<double>(V.y) * 100.0); }
	FORCEINLINE dfl::Vec3 FromUE(const FVector& V) { return dfl::Vec3{ static_cast<float>(V.X * 0.01), static_cast<float>(V.Z * 0.01), static_cast<float>(V.Y * 0.01) }; }

	/** Rotation looking from Pos toward Look (both core frame), with roll in degrees. */
	inline FRotator LookRotation(const dfl::Vec3& Pos, const dfl::Vec3& Look, float RollDeg)
	{
		const FVector Dir = ToUE(Look) - ToUE(Pos);
		FRotator R = Dir.IsNearlyZero() ? FRotator::ZeroRotator : Dir.Rotation();
		R.Roll = RollDeg;
		return R;
	}

	inline dfl::TowerDef ToCore(const FDfTower& T)
	{
		dfl::TowerDef Out;
		Out.id = TCHAR_TO_UTF8(*T.Id);
		Out.name = TCHAR_TO_UTF8(*T.Name);
		Out.pos = dfl::Vec3{ static_cast<float>(T.PosM.X), static_cast<float>(T.PosM.Y), static_cast<float>(T.PosM.Z) }; // (east, up, south)
		Out.cab_height_m = T.CabHeightM;
		Out.cab_radius_m = T.CabRadiusM;
		Out.is_primary = T.bPrimary;
		return Out;
	}

	/** Fills the parts of AirportDef the player package needs: towers, runways, terminals, taxi node positions, names. */
	inline dfl::AirportDef ToCore(const FDfAirport& A)
	{
		dfl::AirportDef Out;
		Out.icao = TCHAR_TO_UTF8(*A.Icao);
		Out.name = TCHAR_TO_UTF8(*A.Name);
		Out.famous_for = TCHAR_TO_UTF8(*A.FamousFor);
		for (const FDfTower& T : A.Towers) { Out.towers.push_back(ToCore(T)); }
		for (const FDfRunway& R : A.Runways)
		{
			dfl::RunwayDef D;
			D.name = TCHAR_TO_UTF8(*R.Name);
			D.heading_deg = R.HeadingDeg;
			D.center = dfl::Vec2{ static_cast<float>(R.CenterM.X), static_cast<float>(R.CenterM.Y) };
			D.length_m = R.LengthM;
			D.width_m = R.WidthM;
			Out.runways.push_back(D);
		}
		for (const FDfTerminal& Tm : A.Terminals)
		{
			dfl::TerminalDef D;
			D.name = TCHAR_TO_UTF8(*Tm.Name);
			D.center = dfl::Vec2{ static_cast<float>(Tm.CenterM.X), static_cast<float>(Tm.CenterM.Y) };
			D.size = dfl::Vec3{ static_cast<float>(Tm.SizeM.X), static_cast<float>(Tm.SizeM.Y), static_cast<float>(Tm.SizeM.Z) };
			D.yaw_deg = Tm.YawDeg;
			Out.terminals.push_back(D);
		}
		for (const FDfTaxiNode& N : A.TaxiNodes)
		{
			dfl::TaxiNodeDef D;
			D.id = TCHAR_TO_UTF8(*N.Id);
			D.pos = dfl::Vec2{ static_cast<float>(N.PosM.X), static_cast<float>(N.PosM.Y) };
			Out.taxi_nodes.push_back(D);
		}
		return Out;
	}

	/** Index of the primary tower (or 0). */
	inline int32 PrimaryTowerIndex(const FDfAirport& A)
	{
		for (int32 i = 0; i < A.Towers.Num(); ++i) { if (A.Towers[i].bPrimary) { return i; } }
		return 0;
	}
}
