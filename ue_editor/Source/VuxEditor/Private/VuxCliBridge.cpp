#include "VuxCliBridge.h"
#include "VuxCatalogLoader.h"
#include "VuxEditorModule.h"
#include "HAL/PlatformProcess.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"
#include "IImageWrapper.h"
#include "IImageWrapperModule.h"
#include "Modules/ModuleManager.h"
#include "Engine/Texture2D.h"
#include "TextureResource.h"

FString FVuxCliBridge::ResolveVuxExecutablePath()
{
	const FString Root = FVuxCatalogLoader::ResolveWorkspaceRoot();
	const FString ReleaseExe = FPaths::Combine(Root, TEXT("target/release/vux.exe"));
	if (FPaths::FileExists(ReleaseExe))
	{
		return ReleaseExe;
	}
	return FPaths::Combine(Root, TEXT("target/debug/vux.exe"));
}

bool FVuxCliBridge::IsVuxExecutableAvailable()
{
	return FPaths::FileExists(ResolveVuxExecutablePath());
}

bool FVuxCliBridge::RunVuxProcess(const FString& Args, int32& OutExitCode, FString& OutStdOut, FString& OutStdErr)
{
	const FString Exe = ResolveVuxExecutablePath();
	if (!FPaths::FileExists(Exe))
	{
		OutExitCode = -1;
		OutStdErr = FString::Printf(TEXT("vux.exe not found at %s"), *Exe);
		return false;
	}
	const bool bLaunched = FPlatformProcess::ExecProcess(*Exe, *Args, &OutExitCode, &OutStdOut, &OutStdErr);
	return bLaunched && OutExitCode == 0;
}

bool FVuxCliBridge::FetchTemplateVuxJson(
	const FString& TemplateId,
	const FString& ThemeId,
	FString& OutJson,
	FString& OutError)
{
	FString Args = FString::Printf(TEXT("library template %s"), *TemplateId);
	if (!ThemeId.IsEmpty())
	{
		Args += FString::Printf(TEXT(" --theme %s"), *ThemeId);
	}
	int32 ExitCode = -1;
	FString StdErr;
	if (!RunVuxProcess(Args, ExitCode, OutJson, StdErr))
	{
		OutError = FString::Printf(TEXT("vux library template failed (exit %d): %s"), ExitCode, *StdErr);
		return false;
	}
	return true;
}

bool FVuxCliBridge::ValidateVuxFile(const FString& VuxFilePath, FString& OutSha256, FString& OutError)
{
	const FString Args = FString::Printf(TEXT("screen validate --file \"%s\""), *VuxFilePath);
	int32 ExitCode = -1;
	FString StdOut, StdErr;
	if (!RunVuxProcess(Args, ExitCode, StdOut, StdErr))
	{
		OutError = FString::Printf(TEXT("vux screen validate failed (exit %d): %s"), ExitCode, *StdErr);
		return false;
	}
	TSharedPtr<FJsonObject> Root;
	TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(StdOut);
	if (FJsonSerializer::Deserialize(Reader, Root) && Root.IsValid())
	{
		Root->TryGetStringField(TEXT("sha256"), OutSha256);
		return true;
	}
	OutError = TEXT("Failed to parse validation receipt JSON");
	return false;
}

bool FVuxCliBridge::RunHardwareSimulation(
	const FString& HardwareId,
	const FString& VuxFilePath,
	int32 StateId,
	int32 FocusIndex,
	bool bWireframe,
	const FString& OutDir,
	FVuxSimReceipt& OutReceipt)
{
	OutReceipt = FVuxSimReceipt();
	FString Args = FString::Printf(
		TEXT("sim run --hardware %s --file \"%s\" --state %d --focus %d --out-dir \"%s\""),
		*HardwareId, *VuxFilePath, FMath::Max(0, StateId), FMath::Max(0, FocusIndex), *OutDir);
	if (bWireframe)
	{
		Args += TEXT(" --wireframe");
	}

	int32 ExitCode = -1;
	FString StdOut, StdErr;
	if (!RunVuxProcess(Args, ExitCode, StdOut, StdErr))
	{
		OutReceipt.bSuccess = false;
		OutReceipt.ErrorMessage = FString::Printf(TEXT("vux sim run failed (exit %d): %s"), ExitCode, *StdErr);
		return false;
	}

	TSharedPtr<FJsonObject> Root;
	TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(StdOut);
	if (!FJsonSerializer::Deserialize(Reader, Root) || !Root.IsValid())
	{
		OutReceipt.bSuccess = false;
		OutReceipt.ErrorMessage = TEXT("Failed to parse sim_receipt JSON");
		return false;
	}

	OutReceipt.bSuccess = true;
	Root->TryGetStringField(TEXT("hardware_id"), OutReceipt.HardwareId);
	Root->TryGetStringField(TEXT("hardware_name"), OutReceipt.HardwareName);
	Root->TryGetStringField(TEXT("screen_id"), OutReceipt.ScreenId);
	Root->TryGetNumberField(TEXT("native_w"), OutReceipt.NativeW);
	Root->TryGetNumberField(TEXT("native_h"), OutReceipt.NativeH);
	Root->TryGetNumberField(TEXT("preview_w"), OutReceipt.PreviewW);
	Root->TryGetNumberField(TEXT("preview_h"), OutReceipt.PreviewH);
	Root->TryGetNumberField(TEXT("bit_depth"), OutReceipt.BitDepth);
	Root->TryGetNumberField(TEXT("refresh_hz"), OutReceipt.RefreshHz);
	Root->TryGetNumberField(TEXT("state_id"), OutReceipt.StateId);
	Root->TryGetNumberField(TEXT("focus_index"), OutReceipt.FocusIndex);
	Root->TryGetNumberField(TEXT("focused_node_id"), OutReceipt.FocusedNodeId);
	Root->TryGetBoolField(TEXT("wireframe"), OutReceipt.bWireframe);
	Root->TryGetNumberField(TEXT("z_buffer_bytes"), OutReceipt.ZBufferBytes);
	Root->TryGetNumberField(TEXT("primitives_drawn"), OutReceipt.PrimitivesDrawn);
	Root->TryGetNumberField(TEXT("glyphs_drawn"), OutReceipt.GlyphsDrawn);
	Root->TryGetNumberField(TEXT("flash_estimate_bytes"), OutReceipt.FlashEstimateBytes);
	Root->TryGetNumberField(TEXT("flash_budget_bytes"), OutReceipt.FlashBudgetBytes);
	Root->TryGetNumberField(TEXT("vram_used_bytes"), OutReceipt.VramUsedBytes);
	Root->TryGetNumberField(TEXT("wcag_min_ratio"), OutReceipt.WcagMinRatio);
	Root->TryGetBoolField(TEXT("wcag_pass"), OutReceipt.bWcagPass);
	Root->TryGetStringField(TEXT("nyquist_status"), OutReceipt.NyquistStatus);
	Root->TryGetBoolField(TEXT("dq_bounds_ok"), OutReceipt.bDqBoundsOk);
	Root->TryGetNumberField(TEXT("bsp_depth"), OutReceipt.BspDepth);
	Root->TryGetStringField(TEXT("sor_sha256"), OutReceipt.SorSha256);
	Root->TryGetStringField(TEXT("projection_sha256"), OutReceipt.ProjectionSha256);
	Root->TryGetStringField(TEXT("preview_sha256"), OutReceipt.PreviewSha256);
	Root->TryGetStringField(TEXT("preview_file"), OutReceipt.PreviewFile);
	Root->TryGetStringField(TEXT("native_file"), OutReceipt.NativeFile);

	const TArray<TSharedPtr<FJsonValue>>* Arr = nullptr;
	if (Root->TryGetArrayField(TEXT("focus_order"), Arr) && Arr)
	{
		for (const auto& V : *Arr)
		{
			OutReceipt.FocusOrder.Add(static_cast<int32>(V->AsNumber()));
		}
	}
	if (Root->TryGetArrayField(TEXT("warnings"), Arr) && Arr)
	{
		for (const auto& V : *Arr)
		{
			OutReceipt.Warnings.Add(V->AsString());
		}
	}
	return true;
}

bool FVuxCliBridge::ExportFlipperC(
	const FString& VuxFilePath,
	const FString& AppIdent,
	const FString& OutCPath,
	FString& OutError)
{
	const FString Args = FString::Printf(
		TEXT("sim export-flipper --file \"%s\" --app %s -o \"%s\""),
		*VuxFilePath, *AppIdent, *OutCPath);
	int32 ExitCode = -1;
	FString StdOut, StdErr;
	if (!RunVuxProcess(Args, ExitCode, StdOut, StdErr))
	{
		OutError = FString::Printf(TEXT("vux sim export-flipper failed (exit %d): %s"), ExitCode, *StdErr);
		return false;
	}
	return true;
}

bool FVuxCliBridge::ExportAll7Backends(const FString& VuxFilePath, const FString& OutDir, FString& OutError)
{
	const FString Args = FString::Printf(
		TEXT("screen render --file \"%s\" --backend all --out-dir \"%s\""),
		*VuxFilePath, *OutDir);
	int32 ExitCode = -1;
	FString StdOut, StdErr;
	if (!RunVuxProcess(Args, ExitCode, StdOut, StdErr))
	{
		OutError = FString::Printf(TEXT("vux screen render --backend all failed (exit %d): %s"), ExitCode, *StdErr);
		return false;
	}
	return true;
}

UTexture2D* FVuxCliBridge::LoadPngToTexture2D(const FString& PngFilePath, bool bNearestFilter)
{
	TArray<uint8> CompressedData;
	if (!FFileHelper::LoadFileToArray(CompressedData, *PngFilePath))
	{
		return nullptr;
	}
	IImageWrapperModule& ImgMod = FModuleManager::LoadModuleChecked<IImageWrapperModule>(FName("ImageWrapper"));
	TSharedPtr<IImageWrapper> Wrapper = ImgMod.CreateImageWrapper(EImageFormat::PNG);
	if (!Wrapper.IsValid() || !Wrapper->SetCompressed(CompressedData.GetData(), CompressedData.Num()))
	{
		return nullptr;
	}

	TArray<uint8> RawBGRA;
	if (!Wrapper->GetRaw(ERGBFormat::BGRA, 8, RawBGRA))
	{
		return nullptr;
	}

	const int32 W = Wrapper->GetWidth();
	const int32 H = Wrapper->GetHeight();
	UTexture2D* Tex = UTexture2D::CreateTransient(W, H, PF_B8G8R8A8);
	if (!Tex || !Tex->GetPlatformData() || Tex->GetPlatformData()->Mips.Num() == 0)
	{
		return nullptr;
	}

	Tex->SRGB = true;
	Tex->Filter = bNearestFilter ? TF_Nearest : TF_Bilinear;
	void* MipData = Tex->GetPlatformData()->Mips[0].BulkData.Lock(LOCK_READ_WRITE);
	FMemory::Memcpy(MipData, RawBGRA.GetData(), RawBGRA.Num());
	Tex->GetPlatformData()->Mips[0].BulkData.Unlock();
	Tex->UpdateResource();
	return Tex;
}
