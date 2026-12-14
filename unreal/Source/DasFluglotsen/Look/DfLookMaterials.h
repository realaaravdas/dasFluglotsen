#pragma once

#include "CoreMinimal.h"

class UMaterialInterface;
class UMaterialInstanceDynamic;
class USceneCaptureComponent2D;

/** Helpers that resolve the assets made by Tools/look_materials.py (all under /Game/Look). Every function tolerates missing assets. */
namespace DfLook
{
	/** Loads /Game/Look/<AssetName>; returns nullptr (and logs once) if the Python script has not been run. */
	DASFLUGLOTSEN_API UMaterialInterface* LoadMaterial(const TCHAR* AssetName);

	/**
	 * Material for a DfAirportActor mesh section: 0 Terrain, 1 Pavement, 2 Markings, 3 Roads, 4 Buildings.
	 * Returns Fallback when the look material does not exist, so the airport keeps the vertex-colour material.
	 */
	DASFLUGLOTSEN_API UMaterialInterface* AirportSectionMaterial(int32 SectionIndex, UMaterialInterface* Fallback);

	/**
	 * F-CCTV-03: adds the CCTV post-process material to a scene capture (sets CaptureSource to FinalColorLDR, which the
	 * after-tonemapping post material needs). Returns the dynamic instance (to change Seed/Night/Indoor/Signal later) or nullptr.
	 */
	DASFLUGLOTSEN_API UMaterialInstanceDynamic* ApplyCctvFilter(USceneCaptureComponent2D* Capture, float Seed, bool bIndoor, float Night, bool bSignal);

	/** Updates the parameters of an instance returned by ApplyCctvFilter. */
	DASFLUGLOTSEN_API void UpdateCctvFilter(UMaterialInstanceDynamic* Mid, float Seed, bool bIndoor, float Night, bool bSignal);
}
