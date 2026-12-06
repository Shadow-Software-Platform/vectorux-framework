#pragma once

#include "CoreMinimal.h"

enum class EVuxViewportMode : uint8
{
	Mode2DOrtho = 0,
	Mode3DPerspective = 1,
	Mode3DSpatialXR = 2,
	ModeWireframeXRay = 3,
	ModeHardwareSim = 4,
};

enum class EVuxLibraryTab : uint8
{
	Atomics = 0,
	Artifacts = 1,
	Templates = 2,
	Themes = 3,
	ArtCraft = 4,
};

struct FVuxColorToken
{
	double L = 0.5;
	double C = 0.05;
	double H = 4.3;
	double Alpha = 1.0;
	FString Hex = TEXT("#808080");
	FLinearColor Linear = FLinearColor(0.2f, 0.25f, 0.35f, 1.0f);
};

struct FVuxSpecEntry
{
	FString Id;
	FString Name;
	FString Category;
	int32 MinTargetPx = 32;
	int32 ViewportW = 1280;
	int32 ViewportH = 720;
	FString DisplayClass;
	FString DefaultShader;
	FString NormativeRef;
	FString Description;
};

struct FVuxThemeEntry
{
	FString Id;
	FString Name;
	FString SpecId;
	FString ShaderPreset;
	FString ArtCraftMaterial;
	double MinWcagRatio = 7.0;
	FVuxColorToken Bg;
	FVuxColorToken Surface;
	FVuxColorToken Primary;
	FVuxColorToken Accent;
	FVuxColorToken Text;
	FVuxColorToken Border;
};

struct FVuxAtomicEntry
{
	FString Id;
	FString Name;
	FString SpecId;
	FString Category;
	FString PrimitiveGeom;
	FString ArtCraftMesh;
	FString ShaderPreset;
	double DefaultW = 14.0;
	double DefaultH = 4.5;
	double DefaultDepth = 0.6;
	FString Role;
	FString DefaultLabel;
	bool bFocusable = true;
	bool bSupportsFlipper = true;
};

struct FVuxArtifactEntry
{
	FString Id;
	FString Name;
	FString SpecId;
	FString Category;
	FString ArtCraftMesh;
	FString ShaderPreset;
	double DefaultW = 24.0;
	double DefaultH = 12.0;
	double DefaultDepth = 0.8;
	FString Label;
	bool bSupportsFlipper = true;
};

struct FVuxTemplateEntry
{
	FString Id;
	FString Name;
	FString SpecId;
	FString ThemeId;
	FString DefaultHardware;
	FString ModeHint;
	bool bOrthographic = true;
	FString Description;
	int32 NodeCount = 0;
	FString SorSha256;
};

struct FVuxHardwareProfileEntry
{
	FString Id;
	FString Name;
	FString Category;
	FString DisplayClass;
	FString RuntimeTarget;
	int32 NativeW = 128;
	int32 NativeH = 64;
	int32 PreviewW = 512;
	int32 PreviewH = 256;
	int32 BitDepth = 1;
	int32 RefreshHz = 30;
	int32 FlashBudgetBytes = 32768;
	int32 VramBytes = 1024;
	int32 MinTouchTargetPx = 12;
	FString ChassisMesh;
	FString ShaderPreset;
	FString InputModel;
	FString HardwareNotes;
};

struct FVuxArtCraftAssetEntry
{
	FString Id;
	FString Title;
	FString Kind; // "3DPrimitive" or "PBRMaterial"
	FString Category;
	FString AssetPath;
	FString UeObjectPath;
	FString ShaderPreset;
	double VolumeMm3 = 0.0;
	int32 Faces = 0;
	bool bClosedManifold = true;
};

struct FVuxCanvasNode
{
	int32 Id = 1;
	FString Name = TEXT("node_1");
	FString SpecId = TEXT("web-w3c");
	FString Role = TEXT("region");
	FString AriaLabel = TEXT("VectorUX Node");
	FString Label = TEXT("NODE");
	FString PrimitiveGeom = TEXT("ExtrudedRoundedRect");
	FString ArtCraftMesh = TEXT("vux_prim_beveled_panel");
	FString ShaderPreset = TEXT("M_VuxMaster_PBR");
	double X = 0.0;
	double Y = 0.0;
	double DepthZ = 0.4;
	double W = 16.0;
	double H = 6.0;
	double ExtrudeDepth = 0.6;
	double CornerRadius = 0.8;
	double RotationDeg = 0.0;
	FVuxColorToken Fill;
	FVuxColorToken Stroke;
	FVuxColorToken TextColor;
	bool bFocusable = true;
};

struct FVuxSceneDocument
{
	FString Id = TEXT("vux_editor_scene");
	FString Title = TEXT("VectorUX UE 5.8 Scene");
	FString ActiveTemplateId = TEXT("lcars-bridge-ops");
	FString ActiveThemeId = TEXT("lcars-tng-classic");
	FString ActiveHardwareId = TEXT("flipper-zero");
	bool bOrthographic = true;
	int32 ViewportW = 1280;
	int32 ViewportH = 720;
	FVuxColorToken Background;
	TArray<FVuxCanvasNode> Nodes;
	int32 SelectedNodeId = -1;
	int32 NextNodeId = 100;
	FString LastSorSha256;
};

struct FVuxSimReceipt
{
	bool bSuccess = false;
	FString ErrorMessage;
	FString HardwareId;
	FString HardwareName;
	FString ScreenId;
	int32 NativeW = 128;
	int32 NativeH = 64;
	int32 PreviewW = 512;
	int32 PreviewH = 256;
	int32 BitDepth = 1;
	int32 RefreshHz = 30;
	int32 StateId = 0;
	int32 FocusIndex = 0;
	int32 FocusedNodeId = -1;
	bool bWireframe = false;
	int32 ZBufferBytes = 0;
	int32 PrimitivesDrawn = 0;
	int32 GlyphsDrawn = 0;
	int32 FlashEstimateBytes = 0;
	int32 FlashBudgetBytes = 32768;
	int32 VramUsedBytes = 0;
	double WcagMinRatio = 0.0;
	bool bWcagPass = true;
	FString NyquistStatus;
	bool bDqBoundsOk = true;
	int32 BspDepth = 0;
	FString SorSha256;
	FString ProjectionSha256;
	FString PreviewSha256;
	FString PreviewFile;
	FString NativeFile;
	TArray<int32> FocusOrder;
	TArray<FString> Warnings;
};

struct FVuxLibraryCatalog
{
	TArray<FVuxSpecEntry> Specs;
	TArray<FVuxThemeEntry> Themes;
	TArray<FVuxAtomicEntry> Atomics;
	TArray<FVuxArtifactEntry> Artifacts;
	TArray<FVuxTemplateEntry> Templates;
	TArray<FVuxHardwareProfileEntry> HardwareProfiles;
	TArray<FVuxArtCraftAssetEntry> ArtCraftAssets;

	const FVuxThemeEntry* FindTheme(const FString& ThemeId) const
	{
		return Themes.FindByPredicate([&](const FVuxThemeEntry& T) { return T.Id == ThemeId; });
	}
	const FVuxAtomicEntry* FindAtomic(const FString& AtomicId) const
	{
		return Atomics.FindByPredicate([&](const FVuxAtomicEntry& A) { return A.Id == AtomicId; });
	}
	const FVuxArtifactEntry* FindArtifact(const FString& ArtifactId) const
	{
		return Artifacts.FindByPredicate([&](const FVuxArtifactEntry& A) { return A.Id == ArtifactId; });
	}
	const FVuxTemplateEntry* FindTemplate(const FString& TemplateId) const
	{
		return Templates.FindByPredicate([&](const FVuxTemplateEntry& T) { return T.Id == TemplateId; });
	}
	const FVuxHardwareProfileEntry* FindHardware(const FString& HwId) const
	{
		return HardwareProfiles.FindByPredicate([&](const FVuxHardwareProfileEntry& H) { return H.Id == HwId; });
	}
};
