#include "Render/DfModelLibrary.h"
#include "DasFluglotsen.h"
#include "Dfl/glb.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Materials/MaterialInterface.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "HAL/PlatformTime.h"
#include "Engine/Engine.h"
#include <string>

namespace
{
	FDfSectionData ConvertSection(const dfl::RenderSection& S)
	{
		FDfSectionData D;
		const int32 NV = static_cast<int32>(S.vertex_count());
		D.NumVerts = NV;
		D.NumTris = static_cast<int32>(S.triangle_count());
		D.V.SetNumUninitialized(NV);
		D.N.SetNumUninitialized(NV);
		D.UV.SetNumUninitialized(NV);
		D.C.SetNumUninitialized(NV);
		for (int32 i = 0; i < NV; ++i)
		{
			D.V[i] = FVector(S.pos[i * 3], S.pos[i * 3 + 1], S.pos[i * 3 + 2]);
			D.N[i] = FVector(S.nrm[i * 3], S.nrm[i * 3 + 1], S.nrm[i * 3 + 2]);
			D.UV[i] = FVector2D(S.uv[i * 2], S.uv[i * 2 + 1]);
			D.C[i] = FColor(S.rgba[i * 4], S.rgba[i * 4 + 1], S.rgba[i * 4 + 2], S.rgba[i * 4 + 3]);
		}
		D.T.SetNumUninitialized(static_cast<int32>(S.idx.size()));
		for (int32 i = 0; i < D.T.Num(); ++i) { D.T[i] = static_cast<int32>(S.idx[i]); }
		return D;
	}
}

FString UDfModelLibrary::ResolveDir() const
{
	if (!ModelDir.IsEmpty()) { return ModelDir; }
	return FPaths::Combine(FPaths::ProjectContentDir(), TEXT("Raw/models"));
}

void UDfModelLibrary::EnsureMeta()
{
	if (bMetaTried) { return; }
	bMetaTried = true;
	FString Text;
	const FString Path = FPaths::Combine(ResolveDir(), TEXT("models.json"));
	if (!FFileHelper::LoadFileToString(Text, *Path))
	{
		UE_LOG(LogDfl, Warning, TEXT("models.json not found at %s (run Tools/sync_assets); aircraft pivot/light metadata falls back to defaults."), *Path);
		return;
	}
	std::string Err;
	if (!MetaTable.parse(std::string(TCHAR_TO_UTF8(*Text)), &Err))
	{
		UE_LOG(LogDfl, Warning, TEXT("models.json: %s"), UTF8_TO_TCHAR(Err.c_str()));
	}
}

const dfl::ModelMeta* UDfModelLibrary::GetMeta(const FString& Name)
{
	EnsureMeta();
	return MetaTable.find(std::string(TCHAR_TO_UTF8(*Name)));
}

const FDfModelAsset* UDfModelLibrary::GetModel(const FString& Name)
{
	if (const TSharedPtr<FDfModelAsset>* Found = Cache.Find(Name)) { return Found->Get(); }
	if (Failed.Contains(Name)) { return nullptr; }

	const double T0 = FPlatformTime::Seconds();
	const FString Path = FPaths::Combine(ResolveDir(), Name + TEXT(".glb"));
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *Path))
	{
		UE_LOG(LogDfl, Warning, TEXT("Model %s: file not found (%s). Run Tools/sync_assets to copy assets/models into Content/Raw."), *Name, *Path);
		Failed.Add(Name);
		return nullptr;
	}

	dfl::GlbModel Glb;
	std::string Err;
	dfl::GlbParseOptions Opt;
	Opt.load_images = false;   // embedded JPEGs are not used yet (see header TODO)
	if (!dfl::glb_parse(Bytes.GetData(), static_cast<size_t>(Bytes.Num()), Glb, &Err, Opt))
	{
		UE_LOG(LogDfl, Error, TEXT("Model %s: GLB parse failed: %s"), *Name, UTF8_TO_TCHAR(Err.c_str()));
		Failed.Add(Name);
		return nullptr;
	}

	TSharedPtr<FDfModelAsset> Asset = MakeShared<FDfModelAsset>();
	Asset->Name = Name;
	const dfl::ModelMeta* Meta = GetMeta(Name);
	if (!dfl::build_render_model(Glb, std::string(TCHAR_TO_UTF8(*Name)), Meta, Asset->Model, &Err))
	{
		UE_LOG(LogDfl, Error, TEXT("Model %s: %s"), *Name, UTF8_TO_TCHAR(Err.c_str()));
		Failed.Add(Name);
		return nullptr;
	}
	Asset->HeightM = Glb.bmax[1];

	dfl::RenderModel& M = Asset->Model;
	Asset->Sections.Reserve(static_cast<int32>(M.sections.size()));
	int64 Verts = 0;
	for (size_t i = 0; i < M.sections.size(); ++i)
	{
		dfl::RenderSection& S = M.sections[i];
		Asset->Sections.Add(ConvertSection(S));
		Verts += S.vertex_count();
		const int32 Role = static_cast<int32>(S.role);
		if (Role > 0 && Role < dfl::kRoleCount) { Asset->RoleSections[Role].Add(static_cast<int32>(i)); }
		// release the plain-C++ copies of the geometry: the converted arrays are what the engine uses
		std::vector<float>().swap(S.pos); std::vector<float>().swap(S.nrm); std::vector<float>().swap(S.uv);
		std::vector<uint8_t>().swap(S.rgba); std::vector<uint32_t>().swap(S.idx);
	}
	Cache.Add(Name, Asset);
	UE_LOG(LogDfl, Log, TEXT("Model %s: %d parts, %d sections, %lld vertices, %.0f tris near / %.0f far, %.0f ms"), *Name, static_cast<int32>(M.parts.size()), static_cast<int32>(M.sections.size()), Verts,
		static_cast<double>(M.triangles_full), static_cast<double>(M.triangles_far), (FPlatformTime::Seconds() - T0) * 1000.0);
	return Asset.Get();
}

void UDfModelLibrary::Preload(const TArray<FString>& Names)
{
	for (const FString& N : Names) { GetModel(N); }
}

void UDfModelLibrary::EnsureBaseMaterial()
{
	if (bMaterialTried) { return; }
	bMaterialTried = true;
	if (MaterialOverride) { BaseMaterial = MaterialOverride; return; }
	// M_DfModel (parameters Roughness / Metallic / Emissive, made by Tools/render_setup_materials.py) is preferred;
	// the rest are the vertex-colour materials the airport uses (no parameters: every look renders identically).
	static const TCHAR* Candidates[] =
	{
		TEXT("/Game/Materials/M_DfModel.M_DfModel"),
		TEXT("/Game/Materials/M_DfVertexColor.M_DfVertexColor"),
		TEXT("/Engine/EngineDebugMaterials/VertexColorMaterial.VertexColorMaterial"),
		TEXT("/Engine/EngineDebugMaterials/VertexColorViewMode_ColorOnly.VertexColorViewMode_ColorOnly"),
	};
	for (int32 i = 0; i < UE_ARRAY_COUNT(Candidates); ++i)
	{
		if (UMaterialInterface* Mat = LoadObject<UMaterialInterface>(nullptr, Candidates[i]))
		{
			BaseMaterial = Mat;
			bParamMaterial = (i == 0);
			UE_LOG(LogDfl, Log, TEXT("Model material: %s%s"), Candidates[i], bParamMaterial ? TEXT("") : TEXT(" (no parameters: roughness/metal/emissive not available, run Tools/render_setup_materials.py)"));
			return;
		}
	}
	UE_LOG(LogDfl, Error, TEXT("No vertex-colour material found for models: they will render with the default grey material."));
	if (GEngine) { GEngine->AddOnScreenDebugMessage(-1, 20.f, FColor::Red, TEXT("dasFluglotsen: no vertex-colour material for models (run Tools/setup_editor.py)")); }
}

UMaterialInterface* UDfModelLibrary::GetLookMaterial(const dfl::RenderLook& Look)
{
	EnsureBaseMaterial();
	if (!BaseMaterial) { return nullptr; }
	if (!bParamMaterial) { return BaseMaterial; }
	const int32 Key = FMath::RoundToInt(Look.roughness * 100.f) * 1000 + FMath::RoundToInt(Look.metallic * 100.f) * 2 + (Look.emissive ? 1 : 0);
	if (const TObjectPtr<UMaterialInstanceDynamic>* Found = LookMaterials.Find(Key)) { return Found->Get(); }
	UMaterialInstanceDynamic* Mid = UMaterialInstanceDynamic::Create(BaseMaterial, this);
	if (!Mid) { return BaseMaterial; }
	Mid->SetScalarParameterValue(TEXT("Roughness"), Look.roughness);
	Mid->SetScalarParameterValue(TEXT("Metallic"), Look.metallic);
	Mid->SetScalarParameterValue(TEXT("Emissive"), Look.emissive ? (1.6f + 2.4f * CurrentNight) : 0.f);
	LookMaterials.Add(Key, Mid);
	if (Look.emissive) { EmissiveMaterials.Add(Mid); }
	return Mid;
}

void UDfModelLibrary::SetNight(float Night01)
{
	Night01 = FMath::Clamp(Night01, 0.f, 1.f);
	if (FMath::IsNearlyEqual(Night01, CurrentNight, 0.002f)) { return; }
	CurrentNight = Night01;
	for (UMaterialInstanceDynamic* Mid : EmissiveMaterials)
	{
		if (Mid) { Mid->SetScalarParameterValue(TEXT("Emissive"), 1.6f + 2.4f * CurrentNight); }
	}
}
