#pragma once

#include "CoreMinimal.h"
#include "Kismet/BlueprintFunctionLibrary.h"
#include "DfCoordinates.generated.h"

/**
 * Coordinate bridge between the Rust game's world frame and Unreal.
 *
 * Rust (glam, right-handed, metres):  x = east, y = up, z = SOUTH. Airport data is stored as [x_east, z_south].
 * Unreal (left-handed, centimetres):  X, Y, Z = up.
 *
 * Mapping used by the whole port:   UE.X = east * 100,  UE.Y = south * 100,  UE.Z = up * 100.
 *   - (East, South, Up) is a left-handed triple, so no mirroring is needed.
 *   - Compass heading h (0 = N, 90 = E, clockwise from above) becomes UE yaw = h - 90.
 * World origin (0,0,0) is the airport reference point of each airport, exactly as in the Rust data.
 */
UCLASS()
class DASFLUGLOTSEN_API UDfCoordinates : public UBlueprintFunctionLibrary
{
	GENERATED_BODY()
public:
	/** Rust [x_east_m, z_south_m] (+ optional up_m) -> Unreal location in cm. */
	UFUNCTION(BlueprintPure, Category = "Dfl|Coordinates")
	static FVector RustToUnreal(float EastM, float SouthM, float UpM = 0.f) { return FVector(EastM * 100.0, SouthM * 100.0, UpM * 100.0); }

	/** Unreal location in cm -> Rust (east_m, up_m, south_m) as X, Y, Z of the returned vector. */
	UFUNCTION(BlueprintPure, Category = "Dfl|Coordinates")
	static FVector UnrealToRust(const FVector& Location) { return FVector(Location.X * 0.01, Location.Z * 0.01, Location.Y * 0.01); }

	/** Compass heading (deg, 0 = N, 90 = E) -> Unreal yaw (deg). */
	UFUNCTION(BlueprintPure, Category = "Dfl|Coordinates")
	static float HeadingToYaw(float HeadingDeg) { return HeadingDeg - 90.f; }

	/** Unreal yaw (deg) -> compass heading in [0, 360). */
	UFUNCTION(BlueprintPure, Category = "Dfl|Coordinates")
	static float YawToHeading(float YawDeg) { return FMath::Fmod(FMath::Fmod(YawDeg + 90.f, 360.f) + 360.f, 360.f); }
};
