#include "Look/DfLookMaterials.h"
#include "DasFluglotsen.h"
#include "Look/DfMaterialLibrary.h"
#include "HAL/IConsoleManager.h"
#include "Materials/MaterialInterface.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Components/SceneCaptureComponent2D.h"
#include "Engine/Scene.h"

namespace
{
	TAutoConsoleVariable<int32> CVarPreferScriptAssets(
		TEXT("df.Look.PreferScriptAssets"), 0,
		TEXT("1: use the /Game/Look/MI_* assets made by Tools/look_materials.py (if they exist) instead of the runtime-generated materials."),
		ECVF_Default);
}

namespace DfLook
{
	UMaterialInterface* LoadMaterial(const TCHAR* AssetName)
	{
		const FString Path = FString::Printf(TEXT("/Game/Look/%s.%s"), AssetName, AssetName);
		UMaterialInterface* M = LoadObject<UMaterialInterface>(nullptr, *Path, nullptr, LOAD_NoWarn | LOAD_Quiet);
		if (!M)
		{
			static TSet<FString> Warned;
			if (!Warned.Contains(Path))
			{
				Warned.Add(Path);
				UE_LOG(LogDfl, Log, TEXT("Optional look asset %s not found (the runtime-generated materials are used instead)"), *Path);
			}
		}
		return M;
	}

	UMaterialInterface* AirportSectionMaterial(int32 SectionIndex, UMaterialInterface* Fallback)
	{
		static const TCHAR* Names[] = { TEXT("MI_DfTerrain"), TEXT("MI_DfPavement"), TEXT("MI_DfMarkings"), TEXT("MI_DfRoads"), TEXT("MI_DfBuildings") };
		if (SectionIndex < 0 || SectionIndex >= UE_ARRAY_COUNT(Names)) { return Fallback; }

		// Optional higher-quality override made by the editor script (opt-in).
		if (CVarPreferScriptAssets.GetValueOnGameThread() != 0)
		{
			if (UMaterialInterface* Scripted = LoadMaterial(Names[SectionIndex])) { return Scripted; }
		}

		// Default: materials generated at runtime in C++ (no asset / script needed).
		if (UDfMaterialLibrary* Lib = UDfMaterialLibrary::Get())
		{
			if (UMaterialInterface* Generated = Lib->GetSectionMaterial(SectionIndex)) { return Generated; }
		}

		static bool bWarned = false;
		if (!bWarned)
		{
			bWarned = true;
			UE_LOG(LogDfl, Error, TEXT("DfLook: runtime material generation is unavailable (cooked build or graph creation failed, see earlier log lines): using the Python-script assets or the fallback vertex-colour material."));
		}
		if (UMaterialInterface* Scripted = LoadMaterial(Names[SectionIndex])) { return Scripted; }
		return Fallback;
	}

	UMaterialInterface* GetModelMaterial()
	{
		UDfMaterialLibrary* Lib = UDfMaterialLibrary::Get();
		return Lib ? Lib->GetModelMaterial() : nullptr;
	}

	UMaterialInterface* GetGlassMaterial()
	{
		UDfMaterialLibrary* Lib = UDfMaterialLibrary::Get();
		return Lib ? Lib->GetGlassMaterial() : nullptr;
	}

	UMaterialInterface* GetWaterMaterial()
	{
		UDfMaterialLibrary* Lib = UDfMaterialLibrary::Get();
		return Lib ? Lib->GetWaterMaterial() : nullptr;
	}

	void UpdateCctvFilter(UMaterialInstanceDynamic* Mid, float Seed, bool bIndoor, float Night, bool bSignal)
	{
		if (!Mid) { return; }
		Mid->SetScalarParameterValue(TEXT("Seed"), Seed);
		Mid->SetScalarParameterValue(TEXT("Indoor"), bIndoor ? 1.f : 0.f);
		Mid->SetScalarParameterValue(TEXT("Night"), FMath::Clamp(Night, 0.f, 1.f));
		Mid->SetScalarParameterValue(TEXT("Signal"), bSignal ? 1.f : 0.f);
	}

	UMaterialInstanceDynamic* ApplyCctvFilter(USceneCaptureComponent2D* Capture, float Seed, bool bIndoor, float Night, bool bSignal)
	{
		if (!Capture) { return nullptr; }
		UMaterialInterface* Parent = LoadMaterial(TEXT("PP_DfCctv"));
		if (!Parent) { return nullptr; }
		UMaterialInstanceDynamic* Mid = UMaterialInstanceDynamic::Create(Parent, Capture);
		if (!Mid) { return nullptr; }
		UpdateCctvFilter(Mid, Seed, bIndoor, Night, bSignal);
		Capture->CaptureSource = ESceneCaptureSource::SCS_FinalColorLDR;
		FWeightedBlendable Blend;
		Blend.Weight = 1.f;
		Blend.Object = Mid;
		Capture->PostProcessSettings.WeightedBlendables.Array.Add(Blend);
		Capture->PostProcessBlendWeight = 1.f;
		return Mid;
	}
}
