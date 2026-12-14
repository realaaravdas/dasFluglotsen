#include "Look/DfMaterialLibrary.h"
#include "Look/DfProcTex.h"
#include "DasFluglotsen.h"

#include "Engine/Engine.h"
#include "Engine/Texture2D.h"
#include "Materials/Material.h"
#include "Materials/MaterialInterface.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Async/ParallelFor.h"
#include "HAL/PlatformTime.h"
#include "UObject/Package.h"

#if WITH_EDITOR
#include "Materials/MaterialExpressionAbs.h"
#include "Materials/MaterialExpressionAdd.h"
#include "Materials/MaterialExpressionAppendVector.h"
#include "Materials/MaterialExpressionCameraPositionWS.h"
#include "Materials/MaterialExpressionComponentMask.h"
#include "Materials/MaterialExpressionConstant.h"
#include "Materials/MaterialExpressionConstant2Vector.h"
#include "Materials/MaterialExpressionConstant3Vector.h"
#include "Materials/MaterialExpressionDivide.h"
#include "Materials/MaterialExpressionDotProduct.h"
#include "Materials/MaterialExpressionFloor.h"
#include "Materials/MaterialExpressionFrac.h"
#include "Materials/MaterialExpressionFresnel.h"
#include "Materials/MaterialExpressionLinearInterpolate.h"
#include "Materials/MaterialExpressionMax.h"
#include "Materials/MaterialExpressionMin.h"
#include "Materials/MaterialExpressionMultiply.h"
#include "Materials/MaterialExpressionNormalize.h"
#include "Materials/MaterialExpressionOneMinus.h"
#include "Materials/MaterialExpressionPixelDepth.h"
#include "Materials/MaterialExpressionSaturate.h"
#include "Materials/MaterialExpressionScalarParameter.h"
#include "Materials/MaterialExpressionSine.h"
#include "Materials/MaterialExpressionSubtract.h"
#include "Materials/MaterialExpressionTextureCoordinate.h"
#include "Materials/MaterialExpressionTextureSample.h"
#include "Materials/MaterialExpressionTime.h"
#include "Materials/MaterialExpressionVectorParameter.h"
#include "Materials/MaterialExpressionVertexColor.h"
#include "Materials/MaterialExpressionVertexNormalWS.h"
#include "Materials/MaterialExpressionWorldPosition.h"
#endif

// Compile-time switches (set to 0 if the build reports an unknown engine member; see INTEGRATION_gfx_materials.md).
#ifndef DF_LOOK_TEX_SOURCE
#define DF_LOOK_TEX_SOURCE 1   // editor: build textures through UTexture::Source (gets a full mip chain). 0: CreateTransient (one mip level)
#endif

namespace
{
	using EFamily = dflook::tex::Kind;
	constexpr int32 GTexSize = 512;
	constexpr int32 GNumFamilies = static_cast<int32>(dflook::tex::Kind::Count);

	UDfMaterialLibrary* GInstance = nullptr;
}

// ================================================================================================ lifecycle
UDfMaterialLibrary* UDfMaterialLibrary::GetIfBuilt()
{
	return (GInstance && IsValid(GInstance)) ? GInstance : nullptr;
}

UDfMaterialLibrary* UDfMaterialLibrary::Get()
{
	if (!GInstance || !IsValid(GInstance))
	{
		GInstance = NewObject<UDfMaterialLibrary>(GetTransientPackage(), NAME_None, RF_Transient);
		GInstance->AddToRoot();
		GInstance->Build();
	}
	return GInstance;
}

void UDfMaterialLibrary::Build()
{
	if (bBuilt) { return; }
	bBuilt = true;
	BuildTextures();
	BuildMaterials();
	SummaryText = FString::Printf(TEXT("DfLook runtime materials: %s (%d textures %.0f ms, %d material graphs / %d nodes %.0f ms)"),
		bGraphsOk ? TEXT("OK") : TEXT("FAILED"), AlbedoTex.Num() + DataTex.Num(), TexSeconds * 1000.0, 9, NumGraphNodes, MatSeconds * 1000.0);
	if (bGraphsOk) { UE_LOG(LogDfl, Log, TEXT("%s"), *SummaryText); }
	else { UE_LOG(LogDfl, Error, TEXT("%s - the world falls back to the vertex-colour material"), *SummaryText); }
	if (GEngine)
	{
		GEngine->AddOnScreenDebugMessage(-1, 8.f, bGraphsOk ? FColor::Green : FColor::Red, SummaryText);
	}
}

// ================================================================================================ textures
UTexture2D* UDfMaterialLibrary::MakeTexture(const FString& TexName, int32 Size, const TArray<uint8>& Bgra, bool bSrgb)
{
#if WITH_EDITOR && DF_LOOK_TEX_SOURCE
	UTexture2D* NewTex = NewObject<UTexture2D>(GetTransientPackage(), FName(*TexName), RF_Transient);
	if (!NewTex) { return nullptr; }
	NewTex->Source.Init(Size, Size, 1, 1, TSF_BGRA8, Bgra.GetData());
	NewTex->SRGB = bSrgb;
	NewTex->CompressionSettings = bSrgb ? TC_Default : TC_Masks;
	NewTex->MipGenSettings = TMGS_FromTextureGroup;
	NewTex->LODGroup = TEXTUREGROUP_World;
	NewTex->AddressX = TA_Wrap;
	NewTex->AddressY = TA_Wrap;
	NewTex->NeverStream = true;
	NewTex->PostEditChange();   // builds platform data (mips, compression) and the render resource
	return NewTex;
#else
	UTexture2D* NewTex = UTexture2D::CreateTransient(Size, Size, PF_B8G8R8A8, FName(*TexName));
	if (!NewTex) { return nullptr; }
	NewTex->SRGB = bSrgb;
	NewTex->AddressX = TA_Wrap;
	NewTex->AddressY = TA_Wrap;
	NewTex->Filter = TF_Trilinear;
	NewTex->NeverStream = true;
	if (FTexturePlatformData* PlatformData = NewTex->GetPlatformData())
	{
		if (PlatformData->Mips.Num() > 0)
		{
			FTexture2DMipMap& Mip = PlatformData->Mips[0];
			void* Dst = Mip.BulkData.Lock(LOCK_READ_WRITE);
			FMemory::Memcpy(Dst, Bgra.GetData(), static_cast<SIZE_T>(Size) * static_cast<SIZE_T>(Size) * 4u);
			Mip.BulkData.Unlock();
		}
	}
	NewTex->UpdateResource();
	return NewTex;
#endif
}

void UDfMaterialLibrary::BuildTextures()
{
	const double T0 = FPlatformTime::Seconds();
	AlbedoTex.Reset(); DataTex.Reset(); MeanColor.Reset();
	bool bAll = true;
	for (int32 Index = 0; Index < GNumFamilies; ++Index)
	{
		const EFamily Family = static_cast<EFamily>(Index);
		dflook::tex::Field Fld;
		Fld.init(GTexSize);
		ParallelFor(GTexSize, [&Fld, Family](int32 Row) { dflook::tex::fill_rows(Family, Fld, Row, Row + 1); });
		std::vector<uint8_t> AlbedoBytes, DataBytes;
		dflook::tex::finish(Family, Fld, AlbedoBytes, DataBytes);

		TArray<uint8> AlbedoArr, DataArr;
		AlbedoArr.Append(AlbedoBytes.data(), static_cast<int32>(AlbedoBytes.size()));
		DataArr.Append(DataBytes.data(), static_cast<int32>(DataBytes.size()));
		const FString Base = FString::Printf(TEXT("T_DfRt_%s"), UTF8_TO_TCHAR(dflook::tex::kind_name(Family)));
		UTexture2D* A = MakeTexture(Base + TEXT("_A"), GTexSize, AlbedoArr, true);
		UTexture2D* D = MakeTexture(Base + TEXT("_D"), GTexSize, DataArr, false);
		if (!A || !D) { bAll = false; UE_LOG(LogDfl, Error, TEXT("DfLook: texture %s could not be created"), *Base); }
		AlbedoTex.Add(A);
		DataTex.Add(D);
		MeanColor.Add(FLinearColor(static_cast<float>(Fld.mean[0]), static_cast<float>(Fld.mean[1]), static_cast<float>(Fld.mean[2])));
	}
	bTexturesOk = bAll;
	TexSeconds = FPlatformTime::Seconds() - T0;
}

// ================================================================================================ material graphs
#if WITH_EDITOR
namespace
{
	/** Handle to one output pin of an expression node. */
	struct FV
	{
		UMaterialExpression* E = nullptr;
		int32 Out = 0;
	};

	int32 GNodeCounter = 0;

	/** Tiny helper DSL over the editor-only UMaterialExpression API. */
	class FGraph
	{
	public:
		explicit FGraph(UMaterial* InMat) : Mat(InMat) {}
		UMaterial* Mat;

		template<typename TExpr> TExpr* Make()
		{
			TExpr* Ex = NewObject<TExpr>(Mat);
			Mat->GetExpressionCollection().AddExpression(Ex);
			Ex->Material = Mat;
			++GNodeCounter;
			return Ex;
		}
		static FV Mk(UMaterialExpression* Ex, int32 OutIndex = 0) { FV Result; Result.E = Ex; Result.Out = OutIndex; return Result; }
		static void Link(FExpressionInput& In, const FV& Src) { In.Connect(Src.Out, Src.E); }
		static FV Ch(FV Src, int32 OutIndex) { Src.Out = OutIndex; return Src; }

		// ---- constants / parameters
		FV C(float Value) { UMaterialExpressionConstant* Ex = Make<UMaterialExpressionConstant>(); Ex->R = Value; return Mk(Ex); }
		FV C2(float Vx, float Vy) { UMaterialExpressionConstant2Vector* Ex = Make<UMaterialExpressionConstant2Vector>(); Ex->R = Vx; Ex->G = Vy; return Mk(Ex); }
		FV C3(float Vx, float Vy, float Vz) { UMaterialExpressionConstant3Vector* Ex = Make<UMaterialExpressionConstant3Vector>(); Ex->Constant = FLinearColor(Vx, Vy, Vz); return Mk(Ex); }
		FV P(const TCHAR* ParamName, float DefaultValue)
		{
			UMaterialExpressionScalarParameter* Ex = Make<UMaterialExpressionScalarParameter>();
			Ex->ParameterName = FName(ParamName);
			Ex->DefaultValue = DefaultValue;
			return Mk(Ex);
		}
		FV PV(const TCHAR* ParamName, const FLinearColor& DefaultValue)
		{
			UMaterialExpressionVectorParameter* Ex = Make<UMaterialExpressionVectorParameter>();
			Ex->ParameterName = FName(ParamName);
			Ex->DefaultValue = DefaultValue;
			return Mk(Ex);
		}

		// ---- arithmetic
		FV Mul(const FV& L, const FV& R) { UMaterialExpressionMultiply* Ex = Make<UMaterialExpressionMultiply>(); Link(Ex->A, L); Link(Ex->B, R); return Mk(Ex); }
		FV Add(const FV& L, const FV& R) { UMaterialExpressionAdd* Ex = Make<UMaterialExpressionAdd>(); Link(Ex->A, L); Link(Ex->B, R); return Mk(Ex); }
		FV Sub(const FV& L, const FV& R) { UMaterialExpressionSubtract* Ex = Make<UMaterialExpressionSubtract>(); Link(Ex->A, L); Link(Ex->B, R); return Mk(Ex); }
		FV Div(const FV& L, const FV& R) { UMaterialExpressionDivide* Ex = Make<UMaterialExpressionDivide>(); Link(Ex->A, L); Link(Ex->B, R); return Mk(Ex); }
		FV Max(const FV& L, const FV& R) { UMaterialExpressionMax* Ex = Make<UMaterialExpressionMax>(); Link(Ex->A, L); Link(Ex->B, R); return Mk(Ex); }
		FV Min(const FV& L, const FV& R) { UMaterialExpressionMin* Ex = Make<UMaterialExpressionMin>(); Link(Ex->A, L); Link(Ex->B, R); return Mk(Ex); }
		FV Dot(const FV& L, const FV& R) { UMaterialExpressionDotProduct* Ex = Make<UMaterialExpressionDotProduct>(); Link(Ex->A, L); Link(Ex->B, R); return Mk(Ex); }
		FV Append(const FV& L, const FV& R) { UMaterialExpressionAppendVector* Ex = Make<UMaterialExpressionAppendVector>(); Link(Ex->A, L); Link(Ex->B, R); return Mk(Ex); }
		FV Lerp(const FV& L, const FV& R, const FV& Alpha)
		{
			UMaterialExpressionLinearInterpolate* Ex = Make<UMaterialExpressionLinearInterpolate>();
			Link(Ex->A, L); Link(Ex->B, R); Link(Ex->Alpha, Alpha);
			return Mk(Ex);
		}
		FV Sat(const FV& V) { UMaterialExpressionSaturate* Ex = Make<UMaterialExpressionSaturate>(); Link(Ex->Input, V); return Mk(Ex); }
		FV Frac(const FV& V) { UMaterialExpressionFrac* Ex = Make<UMaterialExpressionFrac>(); Link(Ex->Input, V); return Mk(Ex); }
		FV Floor(const FV& V) { UMaterialExpressionFloor* Ex = Make<UMaterialExpressionFloor>(); Link(Ex->Input, V); return Mk(Ex); }
		FV Abs(const FV& V) { UMaterialExpressionAbs* Ex = Make<UMaterialExpressionAbs>(); Link(Ex->Input, V); return Mk(Ex); }
		FV OneMinus(const FV& V) { UMaterialExpressionOneMinus* Ex = Make<UMaterialExpressionOneMinus>(); Link(Ex->Input, V); return Mk(Ex); }
		FV Normalize(const FV& V) { UMaterialExpressionNormalize* Ex = Make<UMaterialExpressionNormalize>(); Link(Ex->VectorInput, V); return Mk(Ex); }
		FV SinRad(const FV& V)
		{
			UMaterialExpressionSine* Ex = Make<UMaterialExpressionSine>();
			Ex->Period = 6.2831853f;   // sin(x) (the node computes sin(x * 2 PI / Period))
			Link(Ex->Input, V);
			return Mk(Ex);
		}
		FV Mask(const FV& V, bool bR, bool bG, bool bB, bool bA)
		{
			UMaterialExpressionComponentMask* Ex = Make<UMaterialExpressionComponentMask>();
			Link(Ex->Input, V);
			Ex->R = bR; Ex->G = bG; Ex->B = bB; Ex->A = bA;
			return Mk(Ex);
		}
		FV X(const FV& V) { return Mask(V, true, false, false, false); }
		FV Y(const FV& V) { return Mask(V, false, true, false, false); }
		FV Z(const FV& V) { return Mask(V, false, false, true, false); }
		FV XY(const FV& V) { return Mask(V, true, true, false, false); }

		// ---- scene inputs
		FV WorldPos() { return Mk(Make<UMaterialExpressionWorldPosition>()); }
		FV CameraPos() { return Mk(Make<UMaterialExpressionCameraPositionWS>()); }
		FV VNormal() { return Mk(Make<UMaterialExpressionVertexNormalWS>()); }
		FV VColor() { return Mk(Make<UMaterialExpressionVertexColor>()); }
		FV Depth() { return Mk(Make<UMaterialExpressionPixelDepth>()); }
		FV GameTime() { return Mk(Make<UMaterialExpressionTime>()); }
		FV UV0() { return Mk(Make<UMaterialExpressionTextureCoordinate>()); }
		FV Fresnel() { return Mk(Make<UMaterialExpressionFresnel>()); }

		FV Tex(UTexture2D* Texture, const FV& Coords, bool bSrgbColor)
		{
			UMaterialExpressionTextureSample* Ex = Make<UMaterialExpressionTextureSample>();
			Ex->Texture = Texture;
			Ex->SamplerType = bSrgbColor ? SAMPLERTYPE_Color : SAMPLERTYPE_Masks;
			Link(Ex->Coordinates, Coords);
			return Mk(Ex);
		}

		// ---- composites
		FV Ramp(const FV& V, float From, float To) { return Sat(Mul(Sub(V, C(From)), C(1.f / (To - From)))); }
		FV Dec(const FV& V) { return Sub(Mul(V, C(2.f)), C(1.f)); }   // 0..1 -> -1..1
		/** Pseudo random 0..1 per 2D cell. */
		FV Hash(const FV& Cell, float K1, float K2) { return Frac(Mul(SinRad(Dot(Cell, C2(K1, K2))), C(43758.5453f))); }
		/** Metres coordinates: world X (east) / world Y (south) in metres, or the mesh UV when UseUV = 1. */
		FV GroundUV()
		{
			const FV Wxy = Mul(XY(WorldPos()), C(0.01f));
			const FV Use = P(TEXT("UseUV"), 0.f);
			return Add(Mul(Wxy, OneMinus(Use)), Mul(UV0(), Use));
		}
		/** 1 near the camera, 0 beyond ~340 m (detail fade, PixelDepth is in cm). */
		FV DistFade() { return OneMinus(Sat(Div(Sub(Depth(), C(4000.f)), C(30000.f)))); }

		void Out(EMaterialProperty Prop, const FV& Src)
		{
			if (FExpressionInput* In = Mat->GetExpressionInputForProperty(Prop)) { Link(*In, Src); }
			else { UE_LOG(LogDfl, Error, TEXT("DfLook: material %s has no input for property %d"), *Mat->GetName(), static_cast<int32>(Prop)); }
		}
	};

	/** One procedural texture family as seen by the graph builders. */
	struct FSet
	{
		UTexture2D* A = nullptr;
		UTexture2D* D = nullptr;
		FLinearColor Mean = FLinearColor(0.5f, 0.5f, 0.5f);
	};

	/** Two-scale sample of one family: absolute albedo, albedo relative to the mean (~1), roughness, height, normal offsets (-1..1). */
	struct FSurf
	{
		FV Albedo, Rel, Rough, H, Nx, Ny;
	};

	FSurf Surf(FGraph& G, const FSet& T, const FV& UVm, const TCHAR* TileName, float TileDefault, const FV& Fade)
	{
		const FV Tile = G.P(TileName, TileDefault);
		const FV UvNear = G.Div(UVm, Tile);
		const FV Swapped = G.Append(G.Y(UVm), G.X(UVm));
		const FV UvFar = G.Add(G.Div(Swapped, G.Mul(Tile, G.C(7.31f))), G.C2(0.37f, 0.61f));
		const FV AlbNear = G.Tex(T.A, UvNear, true);
		const FV AlbFar = G.Tex(T.A, UvFar, true);
		const FV DatNear = G.Tex(T.D, UvNear, false);
		const FV DatFar = G.Tex(T.D, UvFar, false);
		const FV Mean = G.C3(T.Mean.R, T.Mean.G, T.Mean.B);
		const FV RelFar = G.Div(AlbFar, Mean);
		const FV Varied = G.Mul(AlbNear, G.Lerp(G.C3(1.f, 1.f, 1.f), RelFar, G.C(0.55f)));
		FSurf S;
		S.Albedo = G.Lerp(Mean, Varied, Fade);
		S.Rel = G.Div(S.Albedo, Mean);
		S.Rough = FGraph::Ch(DatNear, 3);
		S.H = FGraph::Ch(DatNear, 4);
		S.Nx = G.Mul(G.Add(G.Dec(FGraph::Ch(DatNear, 1)), G.Mul(G.Dec(FGraph::Ch(DatFar, 1)), G.C(0.5f))), Fade);
		S.Ny = G.Mul(G.Add(G.Dec(FGraph::Ch(DatNear, 2)), G.Mul(G.Dec(FGraph::Ch(DatFar, 2)), G.C(0.5f))), Fade);
		return S;
	}

	/** N' = normalize(N + AxisX*nx*k + AxisY*ny*k). */
	FV Perturb(FGraph& G, const FV& N, const FV& AxisX, const FV& AxisY, const FV& Nx, const FV& Ny, const FV& Strength)
	{
		return G.Normalize(G.Add(N, G.Add(G.Mul(AxisX, G.Mul(Nx, Strength)), G.Mul(AxisY, G.Mul(Ny, Strength)))));
	}

	/** Scrolling water normal offsets (two layers) for world-metres coordinates. */
	void WaterWaves(FGraph& G, const FSet& W, const FV& Pm, FV& OutNx, FV& OutNy)
	{
		const FV Time = G.GameTime();
		const FV UvA = G.Add(G.Div(Pm, G.C(9.f)), G.Mul(G.C2(0.015f, 0.010f), Time));
		const FV UvB = G.Sub(G.Div(G.Append(G.Y(Pm), G.X(Pm)), G.C(3.7f)), G.Mul(G.C2(0.020f, -0.013f), Time));
		const FV Da = G.Tex(W.D, UvA, false);
		const FV Db = G.Tex(W.D, UvB, false);
		OutNx = G.Mul(G.Add(G.Dec(FGraph::Ch(Da, 1)), G.Dec(FGraph::Ch(Db, 1))), G.C(0.5f));
		OutNy = G.Mul(G.Add(G.Dec(FGraph::Ch(Da, 2)), G.Dec(FGraph::Ch(Db, 2))), G.C(0.5f));
	}

	UMaterial* NewMat(const TCHAR* MatName)
	{
		UMaterial* M = NewObject<UMaterial>(GetTransientPackage(), FName(MatName), RF_Transient);
		if (M)
		{
			M->TwoSided = true;
			M->bTangentSpaceNormal = false;   // normals are built in world space (the procedural meshes carry no tangents)
		}
		return M;
	}

	void Compile(UMaterial* M)
	{
		if (!M) { return; }
		M->PreEditChange(static_cast<FProperty*>(nullptr));
		M->PostEditChange();
	}

	// ---------------------------------------------------------------------------------------- terrain
	UMaterial* BuildTerrain(const FSet* Sets)
	{
		UMaterial* M = NewMat(TEXT("M_DfRt_Terrain"));
		if (!M) { return nullptr; }
		FGraph G(M);
		const FV VC = G.VColor();
		const FV R = FGraph::Ch(VC, 1), Gc = FGraph::Ch(VC, 2), B = FGraph::Ch(VC, 3);
		const FV N = G.VNormal();
		const FV Nz = G.Z(N);
		const FV Pm = G.GroundUV();
		const FV Fade = G.DistFade();
		const FV Wet = G.P(TEXT("Wetness"), 0.f);
		const FV SnowCover = G.P(TEXT("SnowCover"), 0.f);

		const FV Lum = G.Dot(VC, G.C3(0.30f, 0.59f, 0.11f));
		const FV WWater = G.Ramp(G.Sub(B, G.Max(R, Gc)), 0.012f, 0.03f);
		const FV Mx = G.Max(R, G.Max(Gc, B));
		const FV Mn = G.Min(R, G.Min(Gc, B));
		const FV WUrban = G.Mul(G.OneMinus(G.Ramp(G.Sub(Mx, Mn), 0.02f, 0.06f)), G.Ramp(Lum, 0.10f, 0.16f));
		const FV WDirt = G.Mul(G.Ramp(G.Sub(R, Gc), -0.005f, 0.03f), G.OneMinus(WUrban));
		const FV WGrass = G.Sat(G.Sub(G.Sub(G.C(1.f), WUrban), WDirt));
		const FV Slope = G.Ramp(G.OneMinus(Nz), 0.12f, 0.35f);

		const FSurf Grass = Surf(G, Sets[static_cast<int32>(EFamily::Grass)], Pm, TEXT("GrassTile"), 6.f, Fade);
		const FSurf Dirt = Surf(G, Sets[static_cast<int32>(EFamily::Dirt)], Pm, TEXT("DirtTile"), 5.f, Fade);
		const FSurf Rock = Surf(G, Sets[static_cast<int32>(EFamily::Rock)], Pm, TEXT("RockTile"), 8.f, Fade);

		const FV Rel = G.Add(G.Add(G.Mul(Grass.Rel, WGrass), G.Mul(Dirt.Rel, WDirt)), G.Mul(Rock.Rel, WUrban));
		const FV DetailAmt = G.P(TEXT("DetailAmount"), 1.f);
		FV Land = G.Mul(VC, G.Lerp(G.C3(1.f, 1.f, 1.f), Rel, DetailAmt));
		const FV RockCol = G.Mul(G.PV(TEXT("RockColor"), FLinearColor(0.20f, 0.19f, 0.18f)), Rock.Rel);
		Land = G.Lerp(Land, RockCol, Slope);
		const FV SnowAmt = G.Mul(SnowCover, G.Ramp(Nz, 0.5f, 0.85f));
		Land = G.Mul(Land, G.Lerp(G.C(1.f), G.C(0.7f), Wet));
		Land = G.Lerp(Land, G.C3(0.80f, 0.82f, 0.86f), SnowAmt);
		const FV Base = G.Lerp(Land, VC, WWater);

		FV RoughLand = G.Add(G.Add(G.Mul(Grass.Rough, WGrass), G.Mul(Dirt.Rough, WDirt)), G.Mul(Rock.Rough, WUrban));
		RoughLand = G.Lerp(RoughLand, Rock.Rough, Slope);
		RoughLand = G.Mul(RoughLand, G.Lerp(G.C(1.f), G.C(0.5f), Wet));
		RoughLand = G.Lerp(RoughLand, G.C(0.7f), SnowAmt);
		const FV Rough = G.Lerp(RoughLand, G.P(TEXT("WaterRoughness"), 0.05f), WWater);

		FV NxLand = G.Add(G.Add(G.Mul(Grass.Nx, WGrass), G.Mul(Dirt.Nx, WDirt)), G.Mul(Rock.Nx, WUrban));
		FV NyLand = G.Add(G.Add(G.Mul(Grass.Ny, WGrass), G.Mul(Dirt.Ny, WDirt)), G.Mul(Rock.Ny, WUrban));
		NxLand = G.Lerp(NxLand, Rock.Nx, Slope);
		NyLand = G.Lerp(NyLand, Rock.Ny, Slope);
		FV WNx, WNy;
		WaterWaves(G, Sets[static_cast<int32>(EFamily::Water)], Pm, WNx, WNy);
		const FV Nx = G.Lerp(NxLand, G.Mul(WNx, G.C(1.5f)), WWater);
		const FV Ny = G.Lerp(NyLand, G.Mul(WNy, G.C(1.5f)), WWater);
		const FV NormalOut = Perturb(G, N, G.C3(1.f, 0.f, 0.f), G.C3(0.f, 1.f, 0.f), Nx, Ny, G.P(TEXT("NormalStrength"), 0.7f));

		G.Out(MP_BaseColor, Base);
		G.Out(MP_Roughness, Rough);
		G.Out(MP_Normal, NormalOut);
		G.Out(MP_Metallic, G.C(0.f));
		Compile(M);
		return M;
	}

	// ---------------------------------------------------------------------------------------- pavement / road
	UMaterial* BuildPavement(const FSet* Sets, bool bRoad)
	{
		UMaterial* M = NewMat(bRoad ? TEXT("M_DfRt_Road") : TEXT("M_DfRt_Pavement"));
		if (!M) { return nullptr; }
		FGraph G(M);
		const FV VC = G.VColor();
		const FV N = G.VNormal();
		const FV Nz = G.Z(N);
		const FV Pm = G.GroundUV();
		const FV Fade = G.DistFade();
		const FV Wet = G.P(TEXT("Wetness"), 0.f);
		const FV SnowCover = G.P(TEXT("SnowCover"), 0.f);
		const FV Lum = G.Dot(VC, G.C3(0.30f, 0.59f, 0.11f));

		const FV WMetal = G.Ramp(Lum, 0.30f, 0.40f);
		const FV WConc = G.Mul(G.Ramp(Lum, 0.10f, 0.14f), G.OneMinus(WMetal));
		const FV WAsph = G.Sat(G.OneMinus(G.Add(WConc, WMetal)));

		const FSet& AsphSet = Sets[static_cast<int32>(EFamily::Asphalt)];
		const FSurf Asph = Surf(G, AsphSet, Pm, TEXT("AsphaltTile"), 6.f, Fade);
		const FSurf Conc = Surf(G, Sets[static_cast<int32>(EFamily::Concrete)], Pm, TEXT("ConcreteTile"), 6.f, Fade);

		// asphalt: albedo from the texture, brightness trend from the vertex colour (runway darkest)
		const FV TintA = G.Min(G.Max(G.Lerp(G.C(1.f), G.Div(Lum, G.C(0.06f)), G.C(0.6f)), G.C(0.45f)), G.C(1.6f));
		FV AsphCol = G.Mul(Asph.Albedo, TintA);
		FV AsphRough = Asph.Rough;
		if (!bRoad)
		{
			// tyre rubber: darker, smoother patches on the darkest pavement (runways), from a very large scale noise
			const FV Macro = G.Div(FGraph::Ch(G.Tex(AsphSet.A, G.Div(Pm, G.C(37.f)), true), 2), G.C(FMath::Max(AsphSet.Mean.G, 0.01f)));
			const FV Rubber = G.Mul(G.OneMinus(G.Ramp(Lum, 0.035f, 0.045f)), G.Ramp(Macro, 1.0f, 1.5f));
			AsphCol = G.Mul(AsphCol, G.Lerp(G.C(1.f), G.C(0.55f), Rubber));
			AsphRough = G.Mul(AsphRough, G.Lerp(G.C(1.f), G.C(0.8f), Rubber));
		}

		// concrete: panel joints every PanelMetres, per-panel tone
		const FV Panel = G.P(TEXT("PanelMetres"), 7.5f);
		const FV Q = G.Div(Pm, Panel);
		const FV Cell = G.Floor(Q);
		const FV Fr = G.Frac(Q);
		const FV Edge = G.Min(Fr, G.OneMinus(Fr));
		const FV EdgeM = G.Mul(G.Min(G.X(Edge), G.Y(Edge)), Panel);
		const FV Joint = G.OneMinus(G.Ramp(EdgeM, 0.012f, 0.04f));
		const FV Tone = G.Add(G.C(0.88f), G.Mul(G.Hash(Cell, 12.9898f, 78.233f), G.C(0.24f)));
		const FV TintC = G.Min(G.Max(G.Lerp(G.C(1.f), G.Div(Lum, G.C(0.12f)), G.C(0.35f)), G.C(0.6f)), G.C(1.5f));
		FV ConcCol = G.Mul(G.Mul(G.Mul(Conc.Albedo, TintC), Tone), G.Lerp(G.C(1.f), G.C(0.5f), Joint));
		const FV ConcRough = G.Add(Conc.Rough, G.Mul(Joint, G.C(0.15f)));

		FV Base = G.Add(G.Add(G.Mul(AsphCol, WAsph), G.Mul(ConcCol, WConc)), G.Mul(VC, WMetal));
		const FV SnowAmt = G.Mul(G.Mul(SnowCover, G.Ramp(Nz, 0.6f, 0.9f)), G.C(0.6f));
		Base = G.Mul(Base, G.Lerp(G.C(1.f), G.C(0.62f), Wet));
		Base = G.Lerp(Base, G.C3(0.80f, 0.82f, 0.86f), SnowAmt);

		FV Rough = G.Add(G.Add(G.Mul(AsphRough, WAsph), G.Mul(ConcRough, WConc)), G.Mul(G.C(0.45f), WMetal));
		Rough = G.Mul(Rough, G.Lerp(G.C(1.f), G.C(0.4f), Wet));
		Rough = G.Lerp(Rough, G.C(0.7f), SnowAmt);

		const FV Nx = G.Add(G.Mul(Asph.Nx, WAsph), G.Mul(Conc.Nx, WConc));
		const FV Ny = G.Add(G.Mul(Asph.Ny, WAsph), G.Mul(Conc.Ny, WConc));
		const FV NormalOut = Perturb(G, N, G.C3(1.f, 0.f, 0.f), G.C3(0.f, 1.f, 0.f), Nx, Ny, G.P(TEXT("NormalStrength"), 0.6f));

		G.Out(MP_BaseColor, Base);
		G.Out(MP_Roughness, Rough);
		G.Out(MP_Normal, NormalOut);
		G.Out(MP_Metallic, G.Mul(WMetal, G.C(0.3f)));
		Compile(M);
		return M;
	}

	// ---------------------------------------------------------------------------------------- markings
	UMaterial* BuildMarkings(const FSet* Sets)
	{
		UMaterial* M = NewMat(TEXT("M_DfRt_Markings"));
		if (!M) { return nullptr; }
		FGraph G(M);
		const FV VC = G.VColor();
		const FV N = G.VNormal();
		const FV Pm = G.GroundUV();
		const FV Fade = G.DistFade();
		const FV Wet = G.P(TEXT("Wetness"), 0.f);
		const FSurf Asph = Surf(G, Sets[static_cast<int32>(EFamily::Asphalt)], Pm, TEXT("AsphaltTile"), 6.f, Fade);
		// worn paint: the asphalt height field decides where the paint is chipped / dirty
		const FV Paint = G.Ramp(Asph.H, 0.22f, 0.50f);
		FV Base = G.Mul(VC, G.Lerp(G.C(0.55f), G.C(0.9f), Paint));
		Base = G.Mul(Base, G.Lerp(G.C(1.f), G.C(0.75f), Wet));
		FV Rough = G.Lerp(G.C(0.8f), G.C(0.5f), Paint);
		Rough = G.Mul(Rough, G.Lerp(G.C(1.f), G.C(0.5f), Wet));
		const FV NormalOut = Perturb(G, N, G.C3(1.f, 0.f, 0.f), G.C3(0.f, 1.f, 0.f), Asph.Nx, Asph.Ny, G.P(TEXT("NormalStrength"), 0.35f));
		G.Out(MP_BaseColor, Base);
		G.Out(MP_Roughness, Rough);
		G.Out(MP_Normal, NormalOut);
		G.Out(MP_Metallic, G.C(0.f));
		Compile(M);
		return M;
	}

	// ---------------------------------------------------------------------------------------- buildings
	UMaterial* BuildBuildings(const FSet* Sets)
	{
		UMaterial* M = NewMat(TEXT("M_DfRt_Buildings"));
		if (!M) { return nullptr; }
		FGraph G(M);
		const FV VC = G.VColor();
		const FV N = G.VNormal();
		const FV Nz = G.Z(N);
		const FV Fade = G.DistFade();
		const FV Wet = G.P(TEXT("Wetness"), 0.f);
		const FV SnowCover = G.P(TEXT("SnowCover"), 0.f);
		const FV Night = G.P(TEXT("NightFactor"), 0.f);
		const FV Lit = G.P(TEXT("LitFraction"), 0.4f);

		// ---- coordinates: walls (metres along the wall, metres up) and roofs (world metres)
		const FV RoofUV = G.GroundUV();
		const FV Use = G.P(TEXT("UseUV"), 0.f);
		const FV Wxy = G.Mul(G.XY(G.WorldPos()), G.C(0.01f));
		const FV Tan = G.Normalize(G.Add(G.Append(G.Mul(G.Y(N), G.C(-1.f)), G.X(N)), G.C2(0.0001f, 0.f)));
		const FV UWorld = G.Dot(Wxy, Tan);
		const FV VWorld = G.Mul(G.Z(G.WorldPos()), G.C(0.01f));
		const FV Uv0 = G.UV0();
		const FV UWall = G.Add(G.Mul(UWorld, G.OneMinus(Use)), G.Mul(G.X(Uv0), Use));
		const FV VWall = G.Add(G.Mul(VWorld, G.OneMinus(Use)), G.Mul(G.Y(Uv0), Use));
		const FV WallUV = G.Append(UWall, VWall);
		const FV WWall = G.OneMinus(G.Ramp(G.Abs(Nz), 0.35f, 0.65f));

		// ---- wall surface and roof surface
		const FSurf Wall = Surf(G, Sets[static_cast<int32>(EFamily::Facade)], WallUV, TEXT("FacadeTile"), 8.f, Fade);
		const FSurf Roof = Surf(G, Sets[static_cast<int32>(EFamily::Roof)], RoofUV, TEXT("RoofTile"), 8.f, Fade);

		// ---- window grid
		const FV Bay = G.P(TEXT("BayMetres"), 3.0f);
		const FV Floor = G.P(TEXT("FloorMetres"), 3.6f);
		const FV Cells = G.Div(WallUV, G.Append(Bay, Floor));
		const FV CellId = G.Floor(Cells);
		const FV CellFr = G.Frac(Cells);
		const FV Centre = G.Abs(G.Sub(CellFr, G.C2(0.5f, 0.5f)));
		// terminals (bluish walls) get big glass fronts, everything else punched windows
		const FV Glassy = G.Ramp(G.Sub(FGraph::Ch(VC, 3), FGraph::Ch(VC, 1)), 0.03f, 0.07f);
		const FV HalfW = G.Mul(G.Lerp(G.P(TEXT("WindowWidth"), 0.60f), G.C(0.92f), Glassy), G.C(0.5f));
		const FV HalfH = G.Mul(G.Lerp(G.P(TEXT("WindowHeight"), 0.56f), G.C(0.80f), Glassy), G.C(0.5f));
		const FV WinX = G.OneMinus(G.Sat(G.Mul(G.Sub(G.X(Centre), G.Sub(HalfW, G.C(0.02f))), G.C(50.f))));
		const FV WinY = G.OneMinus(G.Sat(G.Mul(G.Sub(G.Y(Centre), G.Sub(HalfH, G.C(0.02f))), G.C(50.f))));
		const FV Window = G.Mul(WinX, WinY);
		const FV FrameX = G.OneMinus(G.Sat(G.Mul(G.Sub(G.X(Centre), G.Add(HalfW, G.C(0.03f))), G.C(50.f))));
		const FV FrameY = G.OneMinus(G.Sat(G.Mul(G.Sub(G.Y(Centre), G.Add(HalfH, G.C(0.03f))), G.C(50.f))));
		const FV Frame = G.Sat(G.Sub(G.Mul(FrameX, FrameY), Window));

		const FV WinFade = G.OneMinus(G.Ramp(G.Depth(), 30000.f, 100000.f));   // grid fades out beyond 300 m .. 1 km
		const FV WindowM = G.Mul(Window, WinFade);
		const FV FrameM = G.Mul(Frame, WinFade);

		const FV H1 = G.Hash(CellId, 12.9898f, 78.233f);
		const FV H2 = G.Hash(CellId, 39.346f, 11.135f);
		const FV H3 = G.Hash(CellId, 73.156f, 52.235f);
		const FV IsLit = G.Ramp(G.Sub(Lit, H1), 0.f, 0.001f);
		const FV GlassCol = G.Lerp(G.C3(0.015f, 0.022f, 0.030f), G.C3(0.09f, 0.09f, 0.085f), G.Ramp(H3, 0.75f, 0.95f));
		const FV FrameCol = G.C3(0.05f, 0.05f, 0.055f);

		FV WallCol = G.Mul(VC, Wall.Rel);
		WallCol = G.Lerp(WallCol, FrameCol, G.Mul(FrameM, G.C(0.85f)));
		WallCol = G.Lerp(WallCol, GlassCol, WindowM);
		WallCol = G.Mul(WallCol, G.Lerp(G.C(0.82f), G.C(1.f), WinFade));
		const FV RoofCol = G.Mul(VC, Roof.Rel);
		FV Base = G.Lerp(RoofCol, WallCol, WWall);
		const FV SnowAmt = G.Mul(SnowCover, G.Mul(G.Ramp(Nz, 0.5f, 0.85f), G.OneMinus(WWall)));
		Base = G.Mul(Base, G.Lerp(G.C(1.f), G.C(0.75f), Wet));
		Base = G.Lerp(Base, G.C3(0.82f, 0.84f, 0.88f), SnowAmt);

		FV Rough = G.Lerp(Roof.Rough, G.Lerp(Wall.Rough, G.C(0.06f), WindowM), WWall);
		Rough = G.Mul(Rough, G.Lerp(G.C(1.f), G.C(0.6f), Wet));
		Rough = G.Lerp(Rough, G.C(0.7f), SnowAmt);

		// normal: wall bump along (tangent, up), roof bump along (east, south); flat glass
		const FV NxMix = G.Lerp(Roof.Nx, G.Mul(Wall.Nx, G.OneMinus(WindowM)), WWall);
		const FV NyMix = G.Lerp(Roof.Ny, G.Mul(Wall.Ny, G.OneMinus(WindowM)), WWall);
		const FV AxisX = G.Lerp(G.C3(1.f, 0.f, 0.f), G.Append(G.Mask(Tan, true, true, false, false), G.C(0.f)), WWall);
		const FV AxisY = G.Lerp(G.C3(0.f, 1.f, 0.f), G.C3(0.f, 0.f, 1.f), WWall);
		const FV NormalOut = Perturb(G, N, AxisX, AxisY, NxMix, NyMix, G.P(TEXT("NormalStrength"), 0.5f));

		// night: lit windows (warm / cool by hash), dim average glow when the grid is too small to resolve
		const FV NightOn = G.Ramp(Night, 0.15f, 0.6f);
		const FV Tint = G.Lerp(G.C3(1.0f, 0.72f, 0.42f), G.C3(0.75f, 0.88f, 1.0f), G.Ramp(H2, 0.55f, 0.8f));
		const FV Mask = G.Lerp(G.Mul(Window, IsLit), G.Mul(G.C(0.12f), Lit), G.OneMinus(WinFade));
		const FV Emis = G.Mul(G.Mul(G.Mul(Tint, Mask), G.Mul(NightOn, WWall)), G.P(TEXT("EmissiveStrength"), 4.f));

		G.Out(MP_BaseColor, Base);
		G.Out(MP_Roughness, Rough);
		G.Out(MP_Normal, NormalOut);
		G.Out(MP_Metallic, G.C(0.f));
		G.Out(MP_EmissiveColor, Emis);
		Compile(M);
		return M;
	}

	// ---------------------------------------------------------------------------------------- glass / water / model / stars
	UMaterial* BuildGlass()
	{
		UMaterial* M = NewMat(TEXT("M_DfRt_Glass"));
		if (!M) { return nullptr; }
		M->BlendMode = BLEND_Translucent;
		FGraph G(M);
		const FV Fres = G.Fresnel();
		G.Out(MP_BaseColor, G.PV(TEXT("GlassTint"), FLinearColor(0.02f, 0.03f, 0.035f)));
		G.Out(MP_Roughness, G.P(TEXT("Roughness"), 0.03f));
		G.Out(MP_Metallic, G.C(0.f));
		G.Out(MP_Specular, G.C(0.9f));
		G.Out(MP_Opacity, G.Lerp(G.P(TEXT("MinOpacity"), 0.14f), G.C(0.85f), Fres));
		Compile(M);
		return M;
	}

	UMaterial* BuildWater(const FSet* Sets)
	{
		UMaterial* M = NewMat(TEXT("M_DfRt_Water"));
		if (!M) { return nullptr; }
		FGraph G(M);
		const FV N = G.VNormal();
		const FV Pm = G.GroundUV();
		FV WNx, WNy;
		WaterWaves(G, Sets[static_cast<int32>(EFamily::Water)], Pm, WNx, WNy);
		const FV NormalOut = Perturb(G, N, G.C3(1.f, 0.f, 0.f), G.C3(0.f, 1.f, 0.f), WNx, WNy, G.P(TEXT("NormalStrength"), 0.9f));
		const FV Deep = G.PV(TEXT("DeepColor"), FLinearColor(0.008f, 0.03f, 0.04f));
		const FV Shallow = G.PV(TEXT("ShallowColor"), FLinearColor(0.02f, 0.07f, 0.08f));
		G.Out(MP_BaseColor, G.Lerp(Deep, Shallow, G.Fresnel()));
		G.Out(MP_Roughness, G.P(TEXT("Roughness"), 0.04f));
		G.Out(MP_Metallic, G.C(0.f));
		G.Out(MP_Specular, G.C(0.7f));
		G.Out(MP_Normal, NormalOut);
		Compile(M);
		return M;
	}

	UMaterial* BuildModel()
	{
		UMaterial* M = NewMat(TEXT("M_DfRt_Model"));
		if (!M) { return nullptr; }
		FGraph G(M);
		const FV VC = G.VColor();
		G.Out(MP_BaseColor, VC);
		G.Out(MP_Roughness, G.P(TEXT("Roughness"), 0.6f));
		G.Out(MP_Metallic, G.P(TEXT("Metallic"), 0.f));
		G.Out(MP_EmissiveColor, G.Mul(VC, G.P(TEXT("Emissive"), 0.f)));
		Compile(M);
		return M;
	}

	UMaterial* BuildStars(const FSet* Sets)
	{
		UMaterial* M = NewMat(TEXT("M_DfRt_Stars"));
		if (!M) { return nullptr; }
		M->BlendMode = BLEND_Additive;
		M->SetShadingModel(MSM_Unlit);
		FGraph G(M);
		const FV Dir = G.Normalize(G.Sub(G.WorldPos(), G.CameraPos()));
		const FV Denom = G.Add(G.C(1.f), G.Max(G.Z(Dir), G.C(-0.2f)));
		const FV Uv = G.Div(G.XY(Dir), Denom);   // stereographic projection of the sky hemisphere
		const FSet& S = Sets[static_cast<int32>(EFamily::Stars)];
		const FV LayerA = G.Tex(S.A, G.Mul(Uv, G.C(2.0f)), true);
		const FV LayerB = G.Tex(S.A, G.Add(G.Mul(G.Append(G.Y(Uv), G.X(Uv)), G.C(3.1f)), G.C2(0.37f, 0.11f)), true);
		const FV Stars = G.Add(LayerA, G.Mul(LayerB, G.C(0.6f)));
		G.Out(MP_EmissiveColor, G.Mul(Stars, G.Mul(G.P(TEXT("NightFactor"), 0.f), G.P(TEXT("StarGain"), 3.f))));
		Compile(M);
		return M;
	}
}
#endif // WITH_EDITOR

void UDfMaterialLibrary::BuildMaterials()
{
	const double T0 = FPlatformTime::Seconds();
	SectionBase.Reset(); SectionMid.Reset(); AllMids.Reset();
	bGraphsOk = false;
#if WITH_EDITOR
	if (!bTexturesOk)
	{
		UE_LOG(LogDfl, Error, TEXT("DfLook: textures failed, not building material graphs"));
		return;
	}
	GNodeCounter = 0;
	FSet Sets[GNumFamilies];
	for (int32 Index = 0; Index < GNumFamilies; ++Index)
	{
		Sets[Index].A = AlbedoTex[Index];
		Sets[Index].D = DataTex[Index];
		Sets[Index].Mean = MeanColor[Index];
	}
	SectionBase.Add(BuildTerrain(Sets));
	SectionBase.Add(BuildPavement(Sets, false));
	SectionBase.Add(BuildMarkings(Sets));
	SectionBase.Add(BuildPavement(Sets, true));
	SectionBase.Add(BuildBuildings(Sets));
	GlassBase = BuildGlass();
	WaterBase = BuildWater(Sets);
	ModelBase = BuildModel();
	StarBase = BuildStars(Sets);
	NumGraphNodes = GNodeCounter;

	bool bOk = ModelBase != nullptr && GlassBase != nullptr && WaterBase != nullptr && StarBase != nullptr;
	for (int32 Index = 0; Index < SectionBase.Num(); ++Index)
	{
		if (!SectionBase[Index]) { bOk = false; }
	}
	bGraphsOk = bOk;
	for (int32 Index = 0; Index < SectionBase.Num(); ++Index)
	{
		SectionMid.Add(SectionBase[Index] ? MakeInstance(SectionBase[Index]) : nullptr);
	}
#else
	UE_LOG(LogDfl, Warning, TEXT("DfLook: runtime material graphs need the editor (WITH_EDITOR); save the generated assets or run in the editor."));
#endif
	MatSeconds = FPlatformTime::Seconds() - T0;
}

// ================================================================================================ access
UMaterialInstanceDynamic* UDfMaterialLibrary::MakeInstance(UMaterialInterface* Parent)
{
	UMaterialInstanceDynamic* Mid = UMaterialInstanceDynamic::Create(Parent, this);
	if (!Mid) { return nullptr; }
	Mid->SetScalarParameterValue(TEXT("NightFactor"), EnvNight);
	Mid->SetScalarParameterValue(TEXT("Wetness"), EnvWet);
	Mid->SetScalarParameterValue(TEXT("SnowCover"), EnvSnow);
	Mid->SetScalarParameterValue(TEXT("LitFraction"), EnvLit);
	AllMids.Add(Mid);
	return Mid;
}

UMaterialInterface* UDfMaterialLibrary::GetSectionMaterial(int32 SectionIndex)
{
	if (!bGraphsOk || !SectionMid.IsValidIndex(SectionIndex)) { return nullptr; }
	return SectionMid[SectionIndex];
}

UMaterialInterface* UDfMaterialLibrary::GetModelMaterial() { return bGraphsOk ? ModelBase.Get() : nullptr; }
UMaterialInterface* UDfMaterialLibrary::GetGlassMaterial() { return bGraphsOk ? GlassBase.Get() : nullptr; }
UMaterialInterface* UDfMaterialLibrary::GetWaterMaterial() { return bGraphsOk ? WaterBase.Get() : nullptr; }

UMaterialInterface* UDfMaterialLibrary::GetStarMaterial()
{
	if (!bGraphsOk || !StarBase) { return nullptr; }
	if (!StarMid) { StarMid = MakeInstance(StarBase); }
	return StarMid;
}

void UDfMaterialLibrary::SetEnvironment(float Night, float Wet, float Snow, float LitFraction)
{
	EnvNight = FMath::Clamp(Night, 0.f, 1.f);
	EnvWet = FMath::Clamp(Wet, 0.f, 1.f);
	EnvSnow = FMath::Clamp(Snow, 0.f, 1.f);
	EnvLit = FMath::Clamp(LitFraction, 0.f, 1.f);
	for (UMaterialInstanceDynamic* Mid : AllMids)
	{
		if (!Mid) { continue; }
		Mid->SetScalarParameterValue(TEXT("NightFactor"), EnvNight);
		Mid->SetScalarParameterValue(TEXT("Wetness"), EnvWet);
		Mid->SetScalarParameterValue(TEXT("SnowCover"), EnvSnow);
		Mid->SetScalarParameterValue(TEXT("LitFraction"), EnvLit);
	}
}
