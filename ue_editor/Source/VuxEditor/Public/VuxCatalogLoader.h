#pragma once

#include "CoreMinimal.h"
#include "VuxTypes.h"

class VUXEDITOR_API FVuxCatalogLoader
{
public:
	static FString ResolveWorkspaceRoot();
	static FString ResolveCatalogJsonPath();
	static FString ResolveArtCraft3DManifestPath();
	static FString ResolveArtCraftMaterialsManifestPath();

	static bool LoadCatalog(FVuxLibraryCatalog& OutCatalog, FString& OutError);

	/** Converts a live UE5 editor document into canonical VectorUX VuxScreenGraph JSON. */
	static FString SerializeDocumentToVuxJson(const FVuxSceneDocument& Doc);

	/** Parses a canonical VuxScreenGraph JSON (e.g. from `vux library template`) into a live UE5 document. */
	static bool ParseVuxJsonIntoDocument(
		const FString& VuxJson,
		const FVuxLibraryCatalog& Catalog,
		const FString& TemplateId,
		const FString& ThemeId,
		FVuxSceneDocument& OutDoc,
		FString& OutError);

	/** Applies an OKLCH theme entry directly to every node in a live editor document. */
	static void ApplyThemeToDocument(FVuxSceneDocument& Doc, const FVuxThemeEntry& Theme);

	/** Helper converting OKLCH to linear sRGB for UE5 Slate & Material rendering. */
	static FLinearColor OklchToLinearSrgb(double L, double C, double H, double Alpha = 1.0);
};
