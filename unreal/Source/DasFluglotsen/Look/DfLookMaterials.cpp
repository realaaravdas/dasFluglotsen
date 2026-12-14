#include "Look/DfLookMaterials.h"
#include "DasFluglotsen.h"
#include "Materials/MaterialInterface.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Components/SceneCaptureComponent2D.h"
#include "Engine/Scene.h"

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
				UE_LOG(LogDfl, Warning, TEXT("Look material %s not found - run Tools > Execute Python Script > Tools/look_materials.py"), *Path);
			}
		}
		return M;
	}

	UMaterialInterface* AirportSectionMaterial(int32 SectionIndex, UMaterialInterface* Fallback)
	{
		static const TCHAR* Names[] = { TEXT("MI_DfTerrain"), TEXT("MI_DfPavement"), TEXT("MI_DfMarkings"), TEXT("MI_DfRoads"), TEXT("MI_DfBuildings") };
		if (SectionIndex < 0 || SectionIndex >= UE_ARRAY_COUNT(Names)) { return Fallback; }
		UMaterialInterface* M = LoadMaterial(Names[SectionIndex]);
		return M ? M : Fallback;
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
