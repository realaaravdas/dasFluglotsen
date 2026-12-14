#include "Render/DfModelLibrary.h"
#include "DasFluglotsen.h"
#include "Dfl/glb.h"
#include "Render/DfMaterialFactory.h"
#include "Look/DfLookMaterials.h"
#include "Engine/Texture2D.h"
#include "Misc/Crc.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Materials/MaterialInterface.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "HAL/PlatformTime.h"
#include "Engine/Engine.h"
#include <string>

namespace
{
	// Rust: lamps 1.6 + 2.4 * night. Cabin windows are warm light rows that only really glow after dark.
	float LampEmissive(float Night) { return 1.6f + 2.4f * Night; }
	float WindowEmissive(float Night) { return 0.04f + 2.4f * Night * Night; }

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
		const bool bTan = S.tan.size() == static_cast<size_t>(NV) * 4;
		if (bTan) { D.Tan.SetNumUninitialized(NV); }
		for (int32 i = 0; i < NV; ++i)
		{
			D.V[i] = FVector(S.pos[i * 3], S.pos[i * 3 + 1], S.pos[i * 3 + 2]);
			D.N[i] = FVector(S.nrm[i * 3], S.nrm[i * 3 + 1], S.nrm[i * 3 + 2]);
			D.UV[i] = FVector2D(S.uv[i * 2], S.uv[i * 2 + 1]);
			D.C[i] = FColor(S.rgba[i * 4], S.rgba[i * 4 + 1], S.rgba[i * 4 + 2], S.rgba[i * 4 + 3]);
			if (bTan) { D.Tan[i] = FProcMeshTangent(FVector(S.tan[i * 4], S.tan[i * 4 + 1], S.tan[i * 4 + 2]), S.tan[i * 4 + 3] < 0.f); }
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
	Opt.load_images = DfMaterialFactory::IsAvailable();   // embedded JPEG/PNG PBR images are decoded below (editor builds)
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
	int32 NumTextures = 0;
	if (!M.used_images.empty() && DfMaterialFactory::IsAvailable())
	{
		// image role: 0 base colour (sRGB), 1 metal-rough (linear), 2 normal map
		TArray<int8> Kind;
		Kind.Init(-1, static_cast<int32>(Glb.images.size()));
		for (const dfl::RenderSection& S : M.sections)
		{
			if (S.img_base >= 0) { Kind[S.img_base] = 0; }
			if (S.img_mr >= 0) { Kind[S.img_mr] = 1; }
			if (S.img_nrm >= 0) { Kind[S.img_nrm] = 2; }
		}
		Asset->Images.Init(nullptr, static_cast<int32>(Glb.images.size()));
		for (int Im : M.used_images)
		{
			if (Im < 0 || Im >= Kind.Num() || Kind[Im] < 0) { continue; }
			Asset->Images[Im] = GetOrCreateTexture(Glb.images[static_cast<size_t>(Im)], Kind[Im] == 0, Kind[Im] == 2);
			if (Asset->Images[Im]) { ++NumTextures; }
		}
	}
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
		std::vector<uint8_t>().swap(S.rgba); std::vector<uint32_t>().swap(S.idx); std::vector<float>().swap(S.tan);
	}
	Cache.Add(Name, Asset);
	UE_LOG(LogDfl, Log, TEXT("Model %s: %d textures, %d parts, %d sections, %lld vertices, %.0f tris near / %.0f far, %.0f ms"), *Name, NumTextures, static_cast<int32>(M.parts.size()), static_cast<int32>(M.sections.size()), Verts,
		static_cast<double>(M.triangles_full), static_cast<double>(M.triangles_far), (FPlatformTime::Seconds() - T0) * 1000.0);
	return Asset.Get();
}

UTexture2D* UDfModelLibrary::GetOrCreateTexture(const dfl::GlbImage& Image, bool bSRGB, bool bNormal)
{
	if (Image.data.empty()) { return nullptr; }
	const uint32 Crc = FCrc::MemCrc32(Image.data.data(), static_cast<int32>(Image.data.size()));
	const FString Key = FString::Printf(TEXT("%s|%d|%08x|%d"), UTF8_TO_TCHAR(Image.name.c_str()), static_cast<int32>(Image.data.size()), Crc, bNormal ? 2 : (bSRGB ? 0 : 1));
	if (const TObjectPtr<UTexture2D>* Found = TextureCache.Find(Key)) { return Found->Get(); }
	const bool bPng = Image.mime.find("png") != std::string::npos;
	UTexture2D* Tex = DfMaterialFactory::CreateTextureFromEncoded(Image.data.data(), static_cast<int64>(Image.data.size()), bPng, bSRGB, bNormal, Key);
	if (Tex) { TextureCache.Add(Key, Tex); }
	else { TextureCache.Add(Key, TObjectPtr<UTexture2D>()); }   // do not retry a broken image every model
	return Tex;
}

UMaterialInterface* UDfModelLibrary::GetSectionMaterial(const FDfModelAsset& Asset, int32 SectionIndex)
{
	if (!Asset.Model.sections.empty() && SectionIndex >= 0 && SectionIndex < static_cast<int32>(Asset.Model.sections.size()))
	{
		const dfl::RenderSection& S = Asset.Model.sections[static_cast<size_t>(SectionIndex)];
		const dfl::RenderLook& Look = Asset.Model.looks[static_cast<size_t>(S.look)];
		UTexture2D* BaseTex = Asset.Images.IsValidIndex(S.img_base) ? Asset.Images[S.img_base] : nullptr;
		if (S.textured() && BaseTex)
		{
			UTexture2D* MrTex = Asset.Images.IsValidIndex(S.img_mr) ? Asset.Images[S.img_mr] : nullptr;
			UTexture2D* NrmTex = Asset.Images.IsValidIndex(S.img_nrm) ? Asset.Images[S.img_nrm] : nullptr;
			const FString Key = FString::Printf(TEXT("%u_%u_%u_%d_%d"), BaseTex->GetUniqueID(), MrTex ? MrTex->GetUniqueID() : 0u, NrmTex ? NrmTex->GetUniqueID() : 0u,
				FMath::RoundToInt(Look.roughness * 100.f), FMath::RoundToInt(Look.metallic * 100.f));
			if (const TObjectPtr<UMaterialInstanceDynamic>* Found = TexturedMaterials.Find(Key)) { return Found->Get(); }
			UMaterialInterface* Parent = DfMaterialFactory::GetModelMaterial(true);
			if (Parent)
			{
				UMaterialInstanceDynamic* Mid = UMaterialInstanceDynamic::Create(Parent, this);
				if (Mid)
				{
					Mid->SetTextureParameterValue(TEXT("BaseTex"), BaseTex);
					if (MrTex) { Mid->SetTextureParameterValue(TEXT("MRTex"), MrTex); }
					if (NrmTex) { Mid->SetTextureParameterValue(TEXT("NormalTex"), NrmTex); }
					Mid->SetScalarParameterValue(TEXT("NormalStrength"), NrmTex ? 1.f : 0.f);
					Mid->SetScalarParameterValue(TEXT("Roughness"), Look.roughness);
					Mid->SetScalarParameterValue(TEXT("Metallic"), Look.metallic);
					Mid->SetScalarParameterValue(TEXT("Emissive"), 0.f);
					TexturedMaterials.Add(Key, Mid);
					return Mid;
				}
			}
		}
		return GetLookMaterial(Look);
	}
	return nullptr;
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
	// An existing /Game/Materials/M_DfModel (parameters Roughness / Metallic / Emissive) wins; otherwise the runtime-built parameter material
	// (editor builds); the rest are the vertex-colour materials the airport uses (no parameters: every look renders identically).
	static const TCHAR* Candidates[] =
	{
		TEXT("<look>"),
		TEXT("/Game/Materials/M_DfModel.M_DfModel"),
		TEXT("<runtime>"),
		TEXT("/Game/Materials/M_DfVertexColor.M_DfVertexColor"),
		TEXT("/Engine/EngineDebugMaterials/VertexColorMaterial.VertexColorMaterial"),
		TEXT("/Engine/EngineDebugMaterials/VertexColorViewMode_ColorOnly.VertexColorViewMode_ColorOnly"),
	};
	for (int32 i = 0; i < UE_ARRAY_COUNT(Candidates); ++i)
	{
		UMaterialInterface* Mat = nullptr;
		if (i == 0) { Mat = DfLook::GetModelMaterial(); }                       // gfx-materials package (Look/): runtime vertex-colour model material
		else if (i == 2) { Mat = DfMaterialFactory::GetModelMaterial(false); }
		else { Mat = LoadObject<UMaterialInterface>(nullptr, Candidates[i]); }
		if (Mat)
		{
			BaseMaterial = Mat;
			bParamMaterial = (i <= 2);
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
	const int32 Key = FMath::RoundToInt(Look.roughness * 100.f) * 1000 + FMath::RoundToInt(Look.metallic * 100.f) * 4 + (Look.emissive ? 1 : 0) + (Look.window ? 2 : 0);
	if (const TObjectPtr<UMaterialInstanceDynamic>* Found = LookMaterials.Find(Key)) { return Found->Get(); }
	UMaterialInstanceDynamic* Mid = UMaterialInstanceDynamic::Create(BaseMaterial, this);
	if (!Mid) { return BaseMaterial; }
	Mid->SetScalarParameterValue(TEXT("Roughness"), Look.roughness);
	Mid->SetScalarParameterValue(TEXT("Metallic"), Look.metallic);
	Mid->SetScalarParameterValue(TEXT("Emissive"), Look.window ? WindowEmissive(CurrentNight) : (Look.emissive ? LampEmissive(CurrentNight) : 0.f));
	LookMaterials.Add(Key, Mid);
	if (Look.window) { WindowMaterials.Add(Mid); }
	else if (Look.emissive) { EmissiveMaterials.Add(Mid); }
	return Mid;
}

void UDfModelLibrary::SetNight(float Night01)
{
	Night01 = FMath::Clamp(Night01, 0.f, 1.f);
	if (FMath::IsNearlyEqual(Night01, CurrentNight, 0.002f)) { return; }
	CurrentNight = Night01;
	for (UMaterialInstanceDynamic* Mid : EmissiveMaterials)
	{
		if (Mid) { Mid->SetScalarParameterValue(TEXT("Emissive"), LampEmissive(CurrentNight)); }
	}
	for (UMaterialInstanceDynamic* Mid : WindowMaterials)
	{
		if (Mid) { Mid->SetScalarParameterValue(TEXT("Emissive"), WindowEmissive(CurrentNight)); }
	}
}
