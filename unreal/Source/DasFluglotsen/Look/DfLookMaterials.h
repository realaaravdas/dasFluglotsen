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
	 * Default: the runtime-generated material (UDfMaterialLibrary). Console variable df.Look.PreferScriptAssets 1 prefers the Python-script assets when they exist. Returns Fallback only if nothing is available.
	 */
	DASFLUGLOTSEN_API UMaterialInterface* AirportSectionMaterial(int32 SectionIndex, UMaterialInterface* Fallback);

	/**
	 * Base material for glTF aircraft/vehicle models: vertex-colour base colour, scalar parameters Roughness, Metallic, Emissive
	 * (Emissive multiplies the vertex colour into the emissive output). Generated at runtime (editor builds); nullptr otherwise.
	 */
	DASFLUGLOTSEN_API UMaterialInterface* GetModelMaterial();
	/** Runtime-generated translucent glass / simple water materials (nullptr when generation is unavailable). */
	DASFLUGLOTSEN_API UMaterialInterface* GetGlassMaterial();
	DASFLUGLOTSEN_API UMaterialInterface* GetWaterMaterial();

	/**
	 * F-CCTV-03: adds the CCTV post-process material to a scene capture (sets CaptureSource to FinalColorLDR, which the
	 * after-tonemapping post material needs). Returns the dynamic instance (to change Seed/Night/Indoor/Signal later) or nullptr.
	 */
	DASFLUGLOTSEN_API UMaterialInstanceDynamic* ApplyCctvFilter(USceneCaptureComponent2D* Capture, float Seed, bool bIndoor, float Night, bool bSignal);

	/** Updates the parameters of an instance returned by ApplyCctvFilter. */
	DASFLUGLOTSEN_API void UpdateCctvFilter(UMaterialInstanceDynamic* Mid, float Seed, bool bIndoor, float Night, bool bSignal);
}
