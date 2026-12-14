#include "Data/DfGeo.h"
#include "DasFluglotsen.h"
#include "IImageWrapper.h"
#include "IImageWrapperModule.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Modules/ModuleManager.h"

namespace
{
	struct FReader
	{
		const TArray<uint8>& B;
		int32 O = 8; // skip "DFLG" + u32 version
		bool bOk = true;
		explicit FReader(const TArray<uint8>& InB) : B(InB) {}

		uint8 U8() { if (O + 1 > B.Num()) { bOk = false; return 0; } return B[O++]; }
		uint32 U32() { if (O + 4 > B.Num()) { bOk = false; return 0; } uint32 V; FMemory::Memcpy(&V, &B[O], 4); O += 4; return V; }
		float F32() { if (O + 4 > B.Num()) { bOk = false; return 0.f; } float V; FMemory::Memcpy(&V, &B[O], 4); O += 4; return V; }
		void Pts(uint32 N, TArray<FVector2D>& Out)
		{
			if (!bOk || static_cast<int64>(N) * 8 > B.Num() - O) { bOk = false; return; }
			Out.SetNumUninitialized(static_cast<int32>(N));
			for (uint32 i = 0; i < N; ++i) { const float X = F32(); const float Z = F32(); Out[i] = FVector2D(X, Z); }
		}
	};

	bool DecodePng(const FString& Path, ERGBFormat Format, int32 BitDepth, TArray64<uint8>& Raw, int32& W, int32& H)
	{
		TArray<uint8> File;
		if (!FFileHelper::LoadFileToArray(File, *Path)) { UE_LOG(LogDfl, Warning, TEXT("Missing raster: %s"), *Path); return false; }
		IImageWrapperModule& Mod = FModuleManager::LoadModuleChecked<IImageWrapperModule>(TEXT("ImageWrapper"));
		TSharedPtr<IImageWrapper> Wrapper = Mod.CreateImageWrapper(EImageFormat::PNG);
		if (!Wrapper.IsValid() || !Wrapper->SetCompressed(File.GetData(), File.Num())) { UE_LOG(LogDfl, Error, TEXT("Cannot decode PNG: %s"), *Path); return false; }
		W = Wrapper->GetWidth();
		H = Wrapper->GetHeight();
		return Wrapper->GetRaw(Format, BitDepth, Raw);
	}
}

float FDfDem::Sample(float X, float Z) const
{
	if (!IsValid()) { return 0.f; }
	const float Max = static_cast<float>(Size - 1) - 0.001f;
	const float U = FMath::Clamp((X / DfGeo::DemSizeM + 0.5f) * (Size - 1), 0.f, Max);
	const float V = FMath::Clamp((Z / DfGeo::DemSizeM + 0.5f) * (Size - 1), 0.f, Max);
	const int32 X0 = FMath::FloorToInt(U), Y0 = FMath::FloorToInt(V);
	const float Fx = U - X0, Fy = V - Y0;
	const float H00 = Heights[Y0 * Size + X0], H10 = Heights[Y0 * Size + X0 + 1];
	const float H01 = Heights[(Y0 + 1) * Size + X0], H11 = Heights[(Y0 + 1) * Size + X0 + 1];
	return FMath::Lerp(FMath::Lerp(H00, H10, Fx), FMath::Lerp(H01, H11, Fx), Fy);
}

bool FDfLandCover::Sample(float X, float Z, float& R, float& G, float& B, float& A) const
{
	if (!IsValid()) { return false; }
	const float Half = DfGeo::LandCoverHalfExtentM;
	if (X <= -Half || X >= Half || Z <= -Half || Z >= Half) { return false; }
	const int32 Col = FMath::Clamp(FMath::FloorToInt((X + Half) / (2.f * Half) * Size), 0, Size - 1);
	const int32 Row = FMath::Clamp(FMath::FloorToInt((Z + Half) / (2.f * Half) * Size), 0, Size - 1);
	const uint8* P = &Rgba[(Row * Size + Col) * 4];
	R = P[0] / 255.f; G = P[1] / 255.f; B = P[2] / 255.f; A = P[3] / 255.f;
	return true;
}

FString FDfGeoLoader::RawDir()
{
	return FPaths::Combine(FPaths::ProjectContentDir(), TEXT("Raw"), TEXT("real"));
}

bool FDfGeoLoader::LoadGeo(const FString& Icao, FDfGeoData& Out)
{
	const FString Path = FPaths::Combine(RawDir(), Icao.ToUpper() + TEXT(".geo"));
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *Path)) { UE_LOG(LogDfl, Warning, TEXT("No .geo for %s (%s)"), *Icao, *Path); return false; }
	if (Bytes.Num() < 12 || FMemory::Memcmp(Bytes.GetData(), "DFLG", 4) != 0) { UE_LOG(LogDfl, Error, TEXT("Bad .geo header: %s"), *Path); return false; }

	FReader R(Bytes);
	Out = FDfGeoData();
	const uint32 NPoly = R.U32();
	for (uint32 i = 0; i < NPoly && R.bOk; ++i)
	{
		FDfGeoPoly& P = Out.Polys.AddDefaulted_GetRef();
		P.Kind = R.U8(); P.Height = R.F32(); R.Pts(R.U32(), P.Pts);
	}
	const uint32 NLine = R.U32();
	for (uint32 i = 0; i < NLine && R.bOk; ++i)
	{
		FDfGeoLine& L = Out.Lines.AddDefaulted_GetRef();
		const uint8 KindByte = R.U8();
		L.Kind = KindByte & 0x0F; L.Level = KindByte >> 4;
		L.Width = R.F32(); R.Pts(R.U32(), L.Pts);
	}
	const uint32 NPoint = R.U32();
	for (uint32 i = 0; i < NPoint && R.bOk; ++i)
	{
		FDfGeoPoint& P = Out.Points.AddDefaulted_GetRef();
		P.Kind = R.U8(); P.X = R.F32(); P.Z = R.F32(); P.HeadingDeg = R.F32();
	}
	if (!R.bOk) { UE_LOG(LogDfl, Error, TEXT("Truncated .geo: %s"), *Path); return false; }
	UE_LOG(LogDfl, Log, TEXT("%s: %d polys, %d lines, %d points"), *Icao, Out.Polys.Num(), Out.Lines.Num(), Out.Points.Num());
	return true;
}

bool FDfGeoLoader::LoadDem(const FString& Icao, float ExpectedCenterM, FDfDem& Out)
{
	TArray64<uint8> Raw; int32 W = 0, H = 0;
	if (!DecodePng(FPaths::Combine(RawDir(), Icao.ToUpper() + TEXT("_dem.png")), ERGBFormat::Gray, 16, Raw, W, H) || W != H || W < 2) { return false; }
	const int32 Count = W * H;
	if (Raw.Num() < static_cast<int64>(Count) * 2) { return false; }

	// The wrapper hands back 16-bit samples in some byte order; try both and keep the one whose centre
	// pixel is nearest the known field elevation.
	auto Decode = [&](bool bSwap, TArray<float>& Heights)
	{
		Heights.SetNumUninitialized(Count);
		const uint8* P = Raw.GetData();
		for (int32 i = 0; i < Count; ++i)
		{
			const uint16 V = bSwap ? static_cast<uint16>((P[i * 2] << 8) | P[i * 2 + 1]) : static_cast<uint16>(P[i * 2] | (P[i * 2 + 1] << 8));
			Heights[i] = V / 40.f - 200.f;
		}
	};
	TArray<float> A, B;
	Decode(false, A); Decode(true, B);
	const int32 Center = (H / 2) * W + W / 2;
	const bool bUseB = FMath::Abs(B[Center] - ExpectedCenterM) < FMath::Abs(A[Center] - ExpectedCenterM);
	Out.Size = W;
	Out.Heights = MoveTemp(bUseB ? B : A);
	UE_LOG(LogDfl, Log, TEXT("%s DEM %dx%d, centre %.1f m (expected ~%.1f), byte-swapped=%d"), *Icao, W, H, Out.Heights[Center], ExpectedCenterM, bUseB ? 1 : 0);
	return true;
}

bool FDfGeoLoader::LoadLandCover(const FString& Icao, FDfLandCover& Out)
{
	TArray64<uint8> Raw; int32 W = 0, H = 0;
	if (!DecodePng(FPaths::Combine(RawDir(), Icao.ToUpper() + TEXT("_lc.png")), ERGBFormat::RGBA, 8, Raw, W, H) || W != H || W < 2) { return false; }
	if (Raw.Num() < static_cast<int64>(W) * H * 4) { return false; }
	Out.Size = W;
	Out.Rgba.SetNumUninitialized(W * H * 4);
	FMemory::Memcpy(Out.Rgba.GetData(), Raw.GetData(), Out.Rgba.Num());
	return true;
}

bool FDfTerrain::IsWater(float X, float Z) const
{
	float R, G, B, A;
	if (Lc && Lc->Sample(X, Z, R, G, B, A)) { return G > 0.5f; }
	if (Dem && Dem->IsValid()) { return Dem->Sample(X, Z) <= 0.6f; }
	return false;
}

float FDfTerrain::Ground(float X, float Z) const
{
	const float Sea = SeaY();
	if (IsWater(X, Z)) { return Sea; }
	if (!Dem || !Dem->IsValid()) { return 0.f; }
	const float Rad = FMath::Sqrt(X * X + Z * Z);
	const float T = FMath::Clamp((Rad - 1700.f) / (4300.f - 1700.f), 0.f, 1.f);
	const float Smooth = T * T * (3.f - 2.f * T);
	const float H = (Dem->Sample(X, Z) - ElevM) * Smooth * Relief;
	return FMath::Max(H, Sea + 0.45f);
}
