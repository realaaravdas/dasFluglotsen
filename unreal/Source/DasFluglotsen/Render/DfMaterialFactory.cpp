#include "Render/DfMaterialFactory.h"
#include "DasFluglotsen.h"
#include "Engine/Texture2D.h"
#include "Materials/MaterialInterface.h"
#include "IImageWrapper.h"
#include "IImageWrapperModule.h"
#include "Modules/ModuleManager.h"

#if WITH_EDITOR
#include "Materials/Material.h"
#include "Materials/MaterialExpressionAdd.h"
#include "Materials/MaterialExpressionCameraPositionWS.h"
#include "Materials/MaterialExpressionCameraVectorWS.h"
#include "Materials/MaterialExpressionClamp.h"
#include "Materials/MaterialExpressionConstant3Vector.h"
#include "Materials/MaterialExpressionDistance.h"
#include "Materials/MaterialExpressionDotProduct.h"
#include "Materials/MaterialExpressionLinearInterpolate.h"
#include "Materials/MaterialExpressionMultiply.h"
#include "Materials/MaterialExpressionObjectPositionWS.h"
#include "Materials/MaterialExpressionPixelNormalWS.h"
#include "Materials/MaterialExpressionPower.h"
#include "Materials/MaterialExpressionSaturate.h"
#include "Materials/MaterialExpressionScalarParameter.h"
#include "Materials/MaterialExpressionSubtract.h"
#include "Materials/MaterialExpressionTextureSampleParameter2D.h"
#include "Materials/MaterialExpressionVectorParameter.h"
#include "Materials/MaterialExpressionVertexColor.h"
#include "Materials/MaterialExpressionWorldPosition.h"
#include "UObject/UObjectGlobals.h"
#endif

namespace DfMaterialFactory
{
	bool IsAvailable()
	{
#if WITH_EDITOR
		return true;
#else
		return false;
#endif
	}

#if WITH_EDITOR
	namespace
	{
		UMaterial* GModelUntextured = nullptr;
		UMaterial* GModelTextured = nullptr;
		UMaterial* GBulb = nullptr;
		UMaterial* GHalo = nullptr;
		bool bTriedUntextured = false, bTriedTextured = false, bTriedBulb = false, bTriedHalo = false;
		UTexture2D* GDefaultBase = nullptr;
		UTexture2D* GDefaultMr = nullptr;
		UTexture2D* GDefaultNormal = nullptr;

		UTexture2D* CreateTextureFromBgra(const uint8* Bgra, int32 W, int32 H, bool bSRGB, bool bNormal)
		{
			if (!Bgra || W <= 0 || H <= 0) { return nullptr; }
			UTexture2D* Tex = NewObject<UTexture2D>(GetTransientPackage(), NAME_None, RF_Transient);
			if (!Tex) { return nullptr; }
			Tex->Source.Init(W, H, 1, 1, TSF_BGRA8, Bgra);
			Tex->SRGB = bSRGB;
			Tex->CompressionSettings = bNormal ? TC_Normalmap : (bSRGB ? TC_Default : TC_Masks);
			Tex->LODGroup = bNormal ? TEXTUREGROUP_WorldNormalMap : TEXTUREGROUP_World;
			Tex->MipGenSettings = TMGS_FromTextureGroup;
			Tex->AddressX = TA_Wrap;
			Tex->AddressY = TA_Wrap;
			Tex->NeverStream = true;
			Tex->AddToRoot();
			Tex->UpdateResource();
			return Tex;
		}

		UTexture2D* MakeSolid(uint8 B, uint8 G, uint8 R, bool bSRGB, bool bNormal)
		{
			const uint8 Px[4] = {B, G, R, 255};
			return CreateTextureFromBgra(Px, 1, 1, bSRGB, bNormal);
		}

		template <typename T>
		T* AddExpr(UMaterial* M)
		{
			T* E = NewObject<T>(M);
			E->Material = M;
			M->GetExpressionCollection().AddExpression(E);
			return E;
		}

		UMaterialExpressionScalarParameter* AddScalar(UMaterial* M, const TCHAR* Name, float Default)
		{
			UMaterialExpressionScalarParameter* P = AddExpr<UMaterialExpressionScalarParameter>(M);
			P->ParameterName = FName(Name);
			P->DefaultValue = Default;
			return P;
		}

		UMaterialExpressionTextureSampleParameter2D* AddTexParam(UMaterial* M, const TCHAR* Name, UTexture2D* Default, EMaterialSamplerType Type)
		{
			UMaterialExpressionTextureSampleParameter2D* P = AddExpr<UMaterialExpressionTextureSampleParameter2D>(M);
			P->ParameterName = FName(Name);
			P->Texture = Default;
			P->SamplerType = Type;
			return P;
		}

		UMaterialExpressionMultiply* AddMul(UMaterial* M, UMaterialExpression* A, int32 OutA, UMaterialExpression* B, int32 OutB)
		{
			UMaterialExpressionMultiply* X = AddExpr<UMaterialExpressionMultiply>(M);
			X->A.Connect(OutA, A);
			X->B.Connect(OutB, B);
			return X;
		}

		UMaterial* NewMaterial()
		{
			UMaterial* M = NewObject<UMaterial>(GetTransientPackage(), NAME_None, RF_Transient);
			if (M) { M->AddToRoot(); }
			return M;
		}

		void Compile(UMaterial* M)
		{
			M->PreEditChange(nullptr);
			M->PostEditChange();
		}

		/** WorldPositionOffset that grows the mesh around its instance origin with camera distance: offset = (WorldPos - ObjectPos) * (clamp(dist * Grow, 1, MaxGrow) - 1). */
		void AddDistanceGrow(UMaterial* M)
		{
			UMaterialExpressionScalarParameter* Grow = AddScalar(M, TEXT("Grow"), 0.0f);
			UMaterialExpressionScalarParameter* MaxGrow = AddScalar(M, TEXT("MaxGrow"), 1.0f);
			UMaterialExpressionObjectPositionWS* ObjPos = AddExpr<UMaterialExpressionObjectPositionWS>(M);
			UMaterialExpressionCameraPositionWS* CamPos = AddExpr<UMaterialExpressionCameraPositionWS>(M);
			UMaterialExpressionWorldPosition* WorldPos = AddExpr<UMaterialExpressionWorldPosition>(M);
			UMaterialExpressionDistance* Dist = AddExpr<UMaterialExpressionDistance>(M);
			Dist->A.Connect(0, ObjPos);
			Dist->B.Connect(0, CamPos);
			UMaterialExpressionMultiply* Raw = AddMul(M, Dist, 0, Grow, 0);
			UMaterialExpressionClamp* Scale = AddExpr<UMaterialExpressionClamp>(M);
			Scale->Input.Connect(0, Raw);
			Scale->MinDefault = 1.0f;
			Scale->Max.Connect(0, MaxGrow);
			UMaterialExpressionSubtract* Extra = AddExpr<UMaterialExpressionSubtract>(M);
			Extra->A.Connect(0, Scale);
			Extra->ConstB = 1.0f;
			UMaterialExpressionSubtract* Rel = AddExpr<UMaterialExpressionSubtract>(M);
			Rel->A.Connect(0, WorldPos);
			Rel->B.Connect(0, ObjPos);
			UMaterialExpressionMultiply* Offset = AddMul(M, Rel, 0, Extra, 0);
			M->GetEditorOnlyData()->WorldPositionOffset.Connect(0, Offset);
		}

		UMaterial* BuildModelMaterial(bool bTextured)
		{
			UMaterial* M = NewMaterial();
			if (!M) { return nullptr; }
			M->TwoSided = true;
			M->bUsedWithInstancedStaticMeshes = true;   // also used on engine basic-shape instances (apron poles)

			UMaterialExpressionVertexColor* VC = AddExpr<UMaterialExpressionVertexColor>(M);
			UMaterialExpressionScalarParameter* Rough = AddScalar(M, TEXT("Roughness"), 0.5f);
			UMaterialExpressionScalarParameter* Metal = AddScalar(M, TEXT("Metallic"), 0.0f);
			UMaterialExpressionScalarParameter* Emis = AddScalar(M, TEXT("Emissive"), 0.0f);
			UMaterialEditorOnlyData* Ed = M->GetEditorOnlyData();

			if (bTextured)
			{
				if (!GDefaultBase) { GDefaultBase = MakeSolid(255, 255, 255, true, false); }
				if (!GDefaultMr) { GDefaultMr = MakeSolid(255, 255, 255, false, false); }
				if (!GDefaultNormal) { GDefaultNormal = MakeSolid(255, 128, 128, false, true); }   // BGR: (128, 128, 255) = flat tangent-space normal
				UMaterialExpressionTextureSampleParameter2D* Base = AddTexParam(M, TEXT("BaseTex"), GDefaultBase, SAMPLERTYPE_Color);
				UMaterialExpressionTextureSampleParameter2D* Mr = AddTexParam(M, TEXT("MRTex"), GDefaultMr, SAMPLERTYPE_Masks);
				UMaterialExpressionTextureSampleParameter2D* Nrm = AddTexParam(M, TEXT("NormalTex"), GDefaultNormal, SAMPLERTYPE_Normal);
				UMaterialExpressionScalarParameter* NStrength = AddScalar(M, TEXT("NormalStrength"), 0.0f);

				UMaterialExpressionMultiply* BaseColor = AddMul(M, VC, 0, Base, 0);
				Ed->BaseColor.Connect(0, BaseColor);
				Ed->Roughness.Connect(0, AddMul(M, Rough, 0, Mr, 2));   // output 2 = G
				Ed->Metallic.Connect(0, AddMul(M, Metal, 0, Mr, 3));    // output 3 = B

				UMaterialExpressionConstant3Vector* FlipG = AddExpr<UMaterialExpressionConstant3Vector>(M);
				FlipG->Constant = FLinearColor(1.f, -1.f, 1.f);        // glTF normal maps are +Y up, Unreal expects +Y down
				UMaterialExpressionConstant3Vector* Flat = AddExpr<UMaterialExpressionConstant3Vector>(M);
				Flat->Constant = FLinearColor(0.f, 0.f, 1.f);
				UMaterialExpressionMultiply* Flipped = AddMul(M, Nrm, 0, FlipG, 0);
				UMaterialExpressionLinearInterpolate* Mix = AddExpr<UMaterialExpressionLinearInterpolate>(M);
				Mix->A.Connect(0, Flat);
				Mix->B.Connect(0, Flipped);
				Mix->Alpha.Connect(0, NStrength);
				Ed->Normal.Connect(0, Mix);
			}
			else
			{
				Ed->BaseColor.Connect(0, VC);
				Ed->Roughness.Connect(0, Rough);
				Ed->Metallic.Connect(0, Metal);
			}
			Ed->EmissiveColor.Connect(0, AddMul(M, VC, 0, Emis, 0));
			Compile(M);
			return M;
		}

		UMaterial* BuildLightMaterial(bool bHalo)
		{
			UMaterial* M = NewMaterial();
			if (!M) { return nullptr; }
			M->SetShadingModel(MSM_Unlit);
			M->bUsedWithInstancedStaticMeshes = true;
			if (bHalo) { M->BlendMode = BLEND_Additive; }

			UMaterialExpressionVectorParameter* Col = AddExpr<UMaterialExpressionVectorParameter>(M);
			Col->ParameterName = FName(TEXT("Color"));
			Col->DefaultValue = FLinearColor(1.f, 1.f, 1.f, 1.f);
			UMaterialExpressionScalarParameter* Intensity = AddScalar(M, TEXT("Intensity"), 0.0f);
			UMaterialExpressionMultiply* Lit = AddMul(M, Col, 0, Intensity, 0);
			UMaterialExpression* Out = Lit;
			if (bHalo)
			{
				UMaterialExpressionPixelNormalWS* N = AddExpr<UMaterialExpressionPixelNormalWS>(M);
				UMaterialExpressionCameraVectorWS* V = AddExpr<UMaterialExpressionCameraVectorWS>(M);
				UMaterialExpressionDotProduct* D = AddExpr<UMaterialExpressionDotProduct>(M);
				D->A.Connect(0, N);
				D->B.Connect(0, V);
				UMaterialExpressionSaturate* S = AddExpr<UMaterialExpressionSaturate>(M);
				S->Input.Connect(0, D);
				UMaterialExpressionPower* P = AddExpr<UMaterialExpressionPower>(M);
				P->Base.Connect(0, S);
				P->ConstExponent = 2.2f;
				Out = AddMul(M, Lit, 0, P, 0);
			}
			M->GetEditorOnlyData()->EmissiveColor.Connect(0, Out);
			AddDistanceGrow(M);
			Compile(M);
			return M;
		}
	}
#endif // WITH_EDITOR

	UMaterialInterface* GetModelMaterial(bool bTextured)
	{
#if WITH_EDITOR
		if (bTextured)
		{
			if (!bTriedTextured) { bTriedTextured = true; GModelTextured = BuildModelMaterial(true); if (!GModelTextured) { UE_LOG(LogDfl, Warning, TEXT("DfMaterialFactory: textured model material could not be built.")); } }
			return GModelTextured;
		}
		if (!bTriedUntextured) { bTriedUntextured = true; GModelUntextured = BuildModelMaterial(false); if (!GModelUntextured) { UE_LOG(LogDfl, Warning, TEXT("DfMaterialFactory: model material could not be built.")); } }
		return GModelUntextured;
#else
		return nullptr;
#endif
	}

	UTexture2D* CreateTextureFromEncoded(const uint8* Data, int64 NumBytes, bool bPng, bool bSRGB, bool bNormal, const FString& DebugName)
	{
#if WITH_EDITOR
		if (!Data || NumBytes <= 0) { return nullptr; }
		IImageWrapperModule& Mod = FModuleManager::LoadModuleChecked<IImageWrapperModule>(TEXT("ImageWrapper"));
		TSharedPtr<IImageWrapper> Wrapper = Mod.CreateImageWrapper(bPng ? EImageFormat::PNG : EImageFormat::JPEG);
		if (!Wrapper.IsValid() || !Wrapper->SetCompressed(Data, NumBytes))
		{
			UE_LOG(LogDfl, Warning, TEXT("Texture %s: cannot decode embedded image."), *DebugName);
			return nullptr;
		}
		const int32 W = Wrapper->GetWidth();
		const int32 H = Wrapper->GetHeight();
		TArray64<uint8> Raw;
		if (!Wrapper->GetRaw(ERGBFormat::BGRA, 8, Raw) || Raw.Num() < static_cast<int64>(W) * H * 4)
		{
			UE_LOG(LogDfl, Warning, TEXT("Texture %s: decode produced no pixels."), *DebugName);
			return nullptr;
		}
		return CreateTextureFromBgra(Raw.GetData(), W, H, bSRGB, bNormal);
#else
		return nullptr;
#endif
	}

	UMaterialInterface* GetLightBulbMaterial()
	{
#if WITH_EDITOR
		if (!bTriedBulb) { bTriedBulb = true; GBulb = BuildLightMaterial(false); }
		return GBulb;
#else
		return nullptr;
#endif
	}

	UMaterialInterface* GetLightHaloMaterial()
	{
#if WITH_EDITOR
		if (!bTriedHalo) { bTriedHalo = true; GHalo = BuildLightMaterial(true); }
		return GHalo;
#else
		return nullptr;
#endif
	}
}
