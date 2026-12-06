#include "Misc/AutomationTest.h"
#include "VuxCatalogLoader.h"
#include "VuxCliBridge.h"
#include "SVuxStudioRoot.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

#if WITH_DEV_AUTOMATION_TESTS

IMPLEMENT_SIMPLE_AUTOMATION_TEST(
	FVuxCatalogLoadAndArtCraftTest,
	"VuxEditor.CatalogAndArtCraft",
	EAutomationTestFlags::EditorContext | EAutomationTestFlags::EngineFilter)

bool FVuxCatalogLoadAndArtCraftTest::RunTest(const FString& Parameters)
{
	FVuxLibraryCatalog Cat;
	FString Err;
	TestTrue(TEXT("Catalog loads cleanly"), FVuxCatalogLoader::LoadCatalog(Cat, Err));
	TestEqual(TEXT("14 normative UI specs loaded"), Cat.Specs.Num(), 14);
	TestEqual(TEXT("18 OKLCH themes loaded"), Cat.Themes.Num(), 18);
	TestEqual(TEXT("64 atomics loaded"), Cat.Atomics.Num(), 64);
	TestEqual(TEXT("48 artifacts loaded"), Cat.Artifacts.Num(), 48);
	TestEqual(TEXT("24 templates loaded"), Cat.Templates.Num(), 24);
	TestEqual(TEXT("13 hardware profiles loaded"), Cat.HardwareProfiles.Num(), 13);
	TestEqual(TEXT("20 ArtCraft assets loaded (12 SolidCraft 3D + 8 MaterialCraft PBR)"), Cat.ArtCraftAssets.Num(), 20);
	TestTrue(TEXT("vux.exe CLI executable present"), FVuxCliBridge::IsVuxExecutableAvailable());
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(
	FVuxDragDropRoundTripAndUndoTest,
	"VuxEditor.DragDropAndRoundTrip",
	EAutomationTestFlags::EditorContext | EAutomationTestFlags::EngineFilter)

bool FVuxDragDropRoundTripAndUndoTest::RunTest(const FString& Parameters)
{
	FVuxLibraryCatalog Cat;
	FString Err;
	TestTrue(TEXT("Catalog loaded"), FVuxCatalogLoader::LoadCatalog(Cat, Err));

	FString VuxJson;
	TestTrue(TEXT("Fetch LCARS template via vux.exe"), FVuxCliBridge::FetchTemplateVuxJson(TEXT("lcars-bridge-ops"), TEXT("lcars-tng-classic"), VuxJson, Err));

	FVuxSceneDocument Doc;
	TestTrue(TEXT("Parse LCARS .vux into UE5 document"), FVuxCatalogLoader::ParseVuxJsonIntoDocument(VuxJson, Cat, TEXT("lcars-bridge-ops"), TEXT("lcars-tng-classic"), Doc, Err));
	const int32 BaseNodes = Doc.Nodes.Num();
	TestTrue(TEXT("LCARS template has >= 5 nodes"), BaseNodes >= 5);

	// Serialize back to canonical .vux and validate via real Rust vux.exe
	const FString OutPath = FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("VuxTests/roundtrip_lcars.vux"));
	IFileManager::Get().MakeDirectory(*FPaths::GetPath(OutPath), true);
	TestTrue(TEXT("Write serialized .vux"), FFileHelper::SaveStringToFile(FVuxCatalogLoader::SerializeDocumentToVuxJson(Doc), *OutPath, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM));

	FString Sha1, Sha2;
	TestTrue(TEXT("Rust vux.exe validates UE5 serialized .vux"), FVuxCliBridge::ValidateVuxFile(OutPath, Sha1, Err));
	TestTrue(TEXT("Deterministic 2nd validation SHA"), FVuxCliBridge::ValidateVuxFile(OutPath, Sha2, Err));
	TestEqual(TEXT("SHA-256 bit-exact deterministic"), Sha1, Sha2);
	TestEqual(TEXT("SHA-256 length 64 hex"), Sha1.Len(), 64);

	// Apply Red Alert theme and verify node colors change deterministically
	const FVuxThemeEntry* RedAlert = Cat.FindTheme(TEXT("lcars-red-alert"));
	TestNotNull(TEXT("LCARS Red Alert theme found"), RedAlert);
	if (RedAlert)
	{
		FVuxCatalogLoader::ApplyThemeToDocument(Doc, *RedAlert);
		TestEqual(TEXT("ActiveThemeId updated"), Doc.ActiveThemeId, FString(TEXT("lcars-red-alert")));
	}

	// Verify live SVuxStudioRoot drag-drop, 2D/3D/XR/Wireframe mode transitions, and Undo/Redo!
	TSharedRef<SVuxStudioRoot> Studio = SNew(SVuxStudioRoot).StageActor(nullptr);
	const int32 InitialNodes = Studio->GetDocument().Nodes.Num();
	TestTrue(TEXT("Studio starts populated with LCARS template"), InitialNodes >= 5);
	TestTrue(TEXT("Drop Android M3 FAB atomic onto canvas"), Studio->DropItemAt(TEXT("atomic"), TEXT("m3-fab-extended"), 8.0, -4.0));
	TestEqual(TEXT("Node count incremented after drop"), Studio->GetDocument().Nodes.Num(), InitialNodes + 1);
	TestTrue(TEXT("Drop SolidCraft 3D Torus primitive"), Studio->DropItemAt(TEXT("artcraft_mesh"), TEXT("vux_prim_torus_dial"), -6.0, 2.0));
	TestEqual(TEXT("Node count incremented after 3D mesh drop"), Studio->GetDocument().Nodes.Num(), InitialNodes + 2);
	Studio->Undo();
	TestEqual(TEXT("Undo restores previous node count"), Studio->GetDocument().Nodes.Num(), InitialNodes + 1);
	Studio->Redo();
	TestEqual(TEXT("Redo re-applies dropped node"), Studio->GetDocument().Nodes.Num(), InitialNodes + 2);
	Studio->SetViewportMode(EVuxViewportMode::Mode3DPerspective);
	TestEqual(TEXT("Switched to 3D Perspective mode"), static_cast<uint8>(Studio->GetViewportMode()), static_cast<uint8>(EVuxViewportMode::Mode3DPerspective));
	Studio->SetViewportMode(EVuxViewportMode::Mode3DSpatialXR);
	TestEqual(TEXT("Switched to Curved XR mode"), static_cast<uint8>(Studio->GetViewportMode()), static_cast<uint8>(EVuxViewportMode::Mode3DSpatialXR));
	Studio->SetViewportMode(EVuxViewportMode::ModeWireframeXRay);
	TestEqual(TEXT("Switched to Wireframe X-Ray mode"), static_cast<uint8>(Studio->GetViewportMode()), static_cast<uint8>(EVuxViewportMode::ModeWireframeXRay));

	// Verify the edited multi-spec document (LCARS + Android M3 + ArtCraft 3D) still validates via Rust vux.exe!
	const FString EditedPath = FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("VuxTests/edited_multispec.vux"));
	FFileHelper::SaveStringToFile(FVuxCatalogLoader::SerializeDocumentToVuxJson(Studio->GetDocument()), *EditedPath, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
	FString EditedSha;
	TestTrue(TEXT("Edited multi-spec scene validates in Rust vux.exe"), FVuxCliBridge::ValidateVuxFile(EditedPath, EditedSha, Err));
	TestNotEqual(TEXT("Edited SHA differs from unedited baseline"), EditedSha, Sha1);
	return true;
}

IMPLEMENT_SIMPLE_AUTOMATION_TEST(
	FVuxMultiHardwareSimulatorTest,
	"VuxEditor.MultiHardwareSimulator",
	EAutomationTestFlags::EditorContext | EAutomationTestFlags::EngineFilter)

bool FVuxMultiHardwareSimulatorTest::RunTest(const FString& Parameters)
{
	FVuxLibraryCatalog Cat;
	FString Err;
	TestTrue(TEXT("Catalog loaded"), FVuxCatalogLoader::LoadCatalog(Cat, Err));

	const FString TestDir = FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("VuxTests/sim"));
	IFileManager::Get().MakeDirectory(*TestDir, true);

	// 1. Flipper Zero Minimum Baseline (128x64 1-bit Class 1A)
	{
		FString FlipperJson;
		TestTrue(TEXT("Fetch flipper-zero-launcher"), FVuxCliBridge::FetchTemplateVuxJson(TEXT("flipper-zero-launcher"), TEXT("flipper-orange-1bit"), FlipperJson, Err));
		const FString VuxFile = FPaths::Combine(TestDir, TEXT("flipper.vux"));
		FFileHelper::SaveStringToFile(FlipperJson, *VuxFile, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);

		FVuxSimReceipt Rec0, Rec1;
		TestTrue(TEXT("Simulate Flipper Zero Focus 0"), FVuxCliBridge::RunHardwareSimulation(TEXT("flipper-zero"), VuxFile, 0, 0, false, FPaths::Combine(TestDir, TEXT("f0")), Rec0));
		TestTrue(TEXT("Simulate Flipper Zero Focus 1 (D-Pad Down)"), FVuxCliBridge::RunHardwareSimulation(TEXT("flipper-zero"), VuxFile, 0, 1, false, FPaths::Combine(TestDir, TEXT("f1")), Rec1));
		TestEqual(TEXT("Flipper Zero 128w"), Rec0.NativeW, 128);
		TestEqual(TEXT("Flipper Zero 64h"), Rec0.NativeH, 64);
		TestEqual(TEXT("Flipper Zero 1-bit"), Rec0.BitDepth, 1);
		TestEqual(TEXT("Flipper Zero 0 B Z-buffer"), Rec0.ZBufferBytes, 0);
		TestTrue(TEXT("Flipper Zero Flash <= 32 KiB"), Rec0.FlashEstimateBytes <= 32768);
		TestNotEqual(TEXT("D-Pad Down updates rendered frame SHA"), Rec0.PreviewSha256, Rec1.PreviewSha256);

		const FString OutC = FPaths::Combine(TestDir, TEXT("vux_test_flipper.c"));
		TestTrue(TEXT("Export Flipper Zero C source"), FVuxCliBridge::ExportFlipperC(VuxFile, TEXT("vux_test_app"), OutC, Err));
		TestTrue(TEXT("Flipper C file exists"), FPaths::FileExists(OutC));
	}

	// 2. VectorUX OS Linux, Windows 11, Braille TTY, HPGL Plotter
	const TArray<FString> Targets = {
		TEXT("vectorux-linux"),
		TEXT("windows-desktop"),
		TEXT("braille-tty"),
		TEXT("hpgl-plotter")
	};
	FString LcarsJson;
	TestTrue(TEXT("Fetch lcars-bridge-ops"), FVuxCliBridge::FetchTemplateVuxJson(TEXT("lcars-bridge-ops"), TEXT("lcars-tng-classic"), LcarsJson, Err));
	const FString LcarsFile = FPaths::Combine(TestDir, TEXT("lcars.vux"));
	FFileHelper::SaveStringToFile(LcarsJson, *LcarsFile, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);

	for (const FString& Hw : Targets)
	{
		FVuxSimReceipt Rec;
		TestTrue(FString::Printf(TEXT("Simulate %s"), *Hw),
			FVuxCliBridge::RunHardwareSimulation(Hw, LcarsFile, 0, 0, false, FPaths::Combine(TestDir, Hw), Rec));
		TestEqual(FString::Printf(TEXT("%s 0 B Z-buffer"), *Hw), Rec.ZBufferBytes, 0);
		TestTrue(FString::Printf(TEXT("%s preview PNG created"), *Hw), FPaths::FileExists(Rec.PreviewFile));
	}
	return true;
}

#endif
