#pragma once

#include "CoreMinimal.h"
#include "VuxTypes.h"

class UTexture2D;

class VUXEDITOR_API FVuxCliBridge
{
public:
	static FString ResolveVuxExecutablePath();
	static bool IsVuxExecutableAvailable();

	static bool FetchTemplateVuxJson(
		const FString& TemplateId,
		const FString& ThemeId,
		FString& OutJson,
		FString& OutError);

	static bool ValidateVuxFile(
		const FString& VuxFilePath,
		FString& OutSha256,
		FString& OutError);

	static bool RunHardwareSimulation(
		const FString& HardwareId,
		const FString& VuxFilePath,
		int32 StateId,
		int32 FocusIndex,
		bool bWireframe,
		const FString& OutDir,
		FVuxSimReceipt& OutReceipt);

	static bool ExportFlipperC(
		const FString& VuxFilePath,
		const FString& AppIdent,
		const FString& OutCPath,
		FString& OutError);

	static bool ExportAll7Backends(
		const FString& VuxFilePath,
		const FString& OutDir,
		FString& OutError);

	/** Loads a PNG file produced by `vux.exe` into a crisp transient UE5 UTexture2D. */
	static UTexture2D* LoadPngToTexture2D(const FString& PngFilePath, bool bNearestFilter = false);

private:
	static bool RunVuxProcess(const FString& Args, int32& OutExitCode, FString& OutStdOut, FString& OutStdErr);
};
