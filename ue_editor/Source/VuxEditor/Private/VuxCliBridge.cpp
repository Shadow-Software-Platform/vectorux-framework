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

static bool IsSafeVuxToken(const FString& Token)
{
	if (Token.IsEmpty() || Token.Len() > 64 || Token[0] == TEXT('-'))
	{
		return false;
	}
	for (TCHAR Ch : Token)
	{
		const bool bOk = (Ch >= TEXT('a') && Ch <= TEXT('z'))
			|| (Ch >= TEXT('A') && Ch <= TEXT('Z'))
			|| (Ch >= TEXT('0') && Ch <= TEXT('9'))
			|| Ch == TEXT('_') || Ch == TEXT('-');
		if (!bOk)
		{
			return false;
		}
	}
	return true;
}

static FString QuoteWindowsArg(const FString& Raw)
{
	// Exact Microsoft CommandLineToArgvW quoting rules:
	// - Double backslashes immediately before `"` and before the closing `"`.
	// - Strip CR/LF/NUL control characters.
	FString Out;
	Out.Reserve(Raw.Len() + 8);
	Out.AppendChar(TEXT('"'));
	int32 NumBackslashes = 0;
	for (TCHAR Ch : Raw)
	{
		if (Ch == TEXT('\r') || Ch == TEXT('\n') || Ch == TEXT('\0'))
		{
			continue;
		}
		if (Ch == TEXT('\\'))
		{
			++NumBackslashes;
		}
		else if (Ch == TEXT('"'))
		{
			for (int32 i = 0; i < NumBackslashes * 2 + 1; ++i)
			{
				Out.AppendChar(TEXT('\\'));
			}
			Out.AppendChar(TEXT('"'));
			NumBackslashes = 0;
		}
		else
		{
			for (int32 i = 0; i < NumBackslashes; ++i)
			{
				Out.AppendChar(TEXT('\\'));
			}
			NumBackslashes = 0;
			Out.AppendChar(Ch);
		}
	}
	for (int32 i = 0; i < NumBackslashes * 2; ++i)
	{
		Out.AppendChar(TEXT('\\'));
	}
	Out.AppendChar(TEXT('"'));
	return Out;
}

bool FVuxCliBridge::FetchTemplateVuxJson(
	const FString& TemplateId,
	const FString& ThemeId,
	FString& OutJson,
	FString& OutError)
{
	if (!IsSafeVuxToken(TemplateId))
	{
		OutError = FString::Printf(TEXT("Rejected invalid template identifier: %s"), *TemplateId);
		return false;
	}
	FString Args = FString::Printf(TEXT("library template %s"), *QuoteWindowsArg(TemplateId));
	if (!ThemeId.IsEmpty())
	{
		if (!IsSafeVuxToken(ThemeId))
		{
			OutError = FString::Printf(TEXT("Rejected invalid theme identifier: %s"), *ThemeId);
			return false;
		}
		Args += FString::Printf(TEXT(" --theme %s"), *QuoteWindowsArg(ThemeId));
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
	const FString Args = FString::Printf(TEXT("screen validate --file %s"), *QuoteWindowsArg(VuxFilePath));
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
	if (!IsSafeVuxToken(HardwareId))
	{
		OutReceipt.bSuccess = false;
		OutReceipt.ErrorMessage = FString::Printf(TEXT("Rejected invalid hardware identifier: %s"), *HardwareId);
		return false;
	}
	FString Args = FString::Printf(
		TEXT("sim run --hardware %s --file %s --state %d --focus %d --out-dir %s"),
		*QuoteWindowsArg(HardwareId), *QuoteWindowsArg(VuxFilePath), FMath::Max(0, StateId), FMath::Max(0, FocusIndex), *QuoteWindowsArg(OutDir));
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
	if (!IsSafeVuxToken(AppIdent))
	{
		OutError = FString::Printf(TEXT("Rejected invalid Flipper app identifier: %s"), *AppIdent);
		return false;
	}
	const FString Args = FString::Printf(
		TEXT("sim export-flipper --file %s --app %s -o %s"),
		*QuoteWindowsArg(VuxFilePath), *QuoteWindowsArg(AppIdent), *QuoteWindowsArg(OutCPath));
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
		TEXT("screen render --file %s --backend all --out-dir %s"),
		*QuoteWindowsArg(VuxFilePath), *QuoteWindowsArg(OutDir));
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
	if (W <= 0 || H <= 0 || W > 8192 || H > 8192)
	{
		return nullptr;
	}
	const int64 ExpectedBytes = static_cast<int64>(W) * static_cast<int64>(H) * 4;
	if (RawBGRA.Num() != ExpectedBytes)
	{
		return nullptr;
	}

	UTexture2D* Tex = UTexture2D::CreateTransient(W, H, PF_B8G8R8A8);
	if (!Tex || !Tex->GetPlatformData() || Tex->GetPlatformData()->Mips.Num() == 0)
	{
		return nullptr;
	}

	Tex->SRGB = true;
	Tex->Filter = bNearestFilter ? TF_Nearest : TF_Bilinear;
	FTexture2DMipMap& Mip = Tex->GetPlatformData()->Mips[0];
	const int64 BulkBytes = Mip.BulkData.GetBulkDataSize();
	if (BulkBytes < ExpectedBytes)
	{
		return nullptr;
	}
	void* MipData = Mip.BulkData.Lock(LOCK_READ_WRITE);
	if (MipData)
	{
		FMemory::Memcpy(MipData, RawBGRA.GetData(), static_cast<SIZE_T>(ExpectedBytes));
	}
	Mip.BulkData.Unlock();
	Tex->UpdateResource();
	return Tex;
}
