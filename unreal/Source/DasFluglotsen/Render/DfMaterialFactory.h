#pragma once

#include "CoreMinimal.h"

class UMaterialInterface;
class UTexture2D;

/**
 * Runtime-created materials and textures for the render package (no hand-made assets, no Python needed).
 * Everything that builds a UMaterial graph exists only in editor builds (WITH_EDITOR); in a packaged game these return nullptr and the
 * callers fall back to the project's vertex-colour materials (see DfModelLibrary). Objects are rooted, so they live as long as the process.
 *
 * Model materials (vertex colour = livery / material factor):
 *   untextured: BaseColor = VertexColor; scalar params Roughness, Metallic, Emissive (EmissiveColor = VertexColor * Emissive). TwoSided.
 *   textured  : BaseColor = VertexColor * BaseTex; Roughness = Roughness * MRTex.G; Metallic = Metallic * MRTex.B;
 *               Normal = lerp(flat, NormalTex with green flipped (glTF -> Unreal), NormalStrength). Texture params BaseTex, MRTex, NormalTex.
 * Airfield light materials (Unlit): vector param Color, scalar Intensity (and Grow / MaxGrow: instances grow with camera distance so far lights stay visible).
 */
namespace DfMaterialFactory
{
	/** True when this build can create materials / textures at runtime (editor builds). */
	bool IsAvailable();

	/** Parameter material for aircraft / vehicle / figure sections. Null if unavailable or the graph could not be built. */
	UMaterialInterface* GetModelMaterial(bool bTextured);

	/** Decodes an embedded JPEG/PNG (glTF image) into a mip-mapped texture. bSRGB for base colour; bNormal for normal maps (linear, normal-map compression);
	 *  neither = linear mask (metal/roughness). Null on failure or when unavailable. */
	UTexture2D* CreateTextureFromEncoded(const uint8* Data, int64 NumBytes, bool bPng, bool bSRGB, bool bNormal, const FString& DebugName);

	/** Opaque unlit emissive light bulb material (params Color, Intensity, Grow, MaxGrow). */
	UMaterialInterface* GetLightBulbMaterial();
	/** Additive soft round glare (a sphere shaded with a view-facing falloff) material (params Color, Intensity, Grow, MaxGrow). */
	UMaterialInterface* GetLightHaloMaterial();
}
