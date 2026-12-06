#include "VuxEditorToolsModule.h"
#include "SVuxStudioRoot.h"
#include "VuxStageActor.h"
#include "EngineUtils.h"
#include "Editor.h"
#include "Framework/Docking/TabManager.h"
#include "LevelEditor.h"
#include "ToolMenus.h"
#include "WorkspaceMenuStructure.h"
#include "WorkspaceMenuStructureModule.h"
#include "Widgets/Docking/SDockTab.h"

static const FName VectorUXStudioTabName(TEXT("VectorUXStudioTab"));

void FVuxEditorToolsModule::StartupModule()
{
	FGlobalTabmanager::Get()->RegisterNomadTabSpawner(
		VectorUXStudioTabName,
		FOnSpawnTab::CreateRaw(this, &FVuxEditorToolsModule::OnSpawnVuxStudioTab))
		.SetDisplayName(FText::FromString(TEXT("VectorUX Comprehensive Editor")))
		.SetTooltipText(FText::FromString(TEXT("Open the VectorUX 2D/3D UI Editor, ArtCraft Library & Multi-Hardware Simulator")))
		.SetGroup(WorkspaceMenu::GetMenuStructure().GetToolsCategory());

	UToolMenus::RegisterStartupCallback(FSimpleMulticastDelegate::FDelegate::CreateRaw(this, &FVuxEditorToolsModule::RegisterMenus));
}

void FVuxEditorToolsModule::ShutdownModule()
{
	UToolMenus::UnRegisterStartupCallback(this);
	UToolMenus::UnregisterOwner(this);
	FGlobalTabmanager::Get()->UnregisterNomadTabSpawner(VectorUXStudioTabName);
}

void FVuxEditorToolsModule::RegisterMenus()
{
	FToolMenuOwnerScoped OwnerScoped(this);
	if (UToolMenu* Menu = UToolMenus::Get()->ExtendMenu(TEXT("LevelEditor.MainMenu.Window")))
	{
		FToolMenuSection& Sec = Menu->FindOrAddSection(TEXT("VectorUX"));
		Sec.AddMenuEntry(
			TEXT("OpenVectorUXStudio"),
			FText::FromString(TEXT("VectorUX Comprehensive Editor")),
			FText::FromString(TEXT("Launch the 2D/3D VectorUX UI Editor & 13-Hardware Simulator")),
			FSlateIcon(),
			FUIAction(FExecuteAction::CreateLambda([]()
			{
				FGlobalTabmanager::Get()->TryInvokeTab(VectorUXStudioTabName);
			})));
	}
}

TSharedRef<SDockTab> FVuxEditorToolsModule::OnSpawnVuxStudioTab(const FSpawnTabArgs& Args)
{
	AVuxStageActor* FoundStage = nullptr;
	if (GEditor && GEditor->GetEditorWorldContext().World())
	{
		for (TActorIterator<AVuxStageActor> It(GEditor->GetEditorWorldContext().World()); It; ++It)
		{
			FoundStage = *It;
			break;
		}
	}
	return SNew(SDockTab)
		.TabRole(ETabRole::NomadTab)
		[
			SNew(SVuxStudioRoot).StageActor(FoundStage)
		];
}

IMPLEMENT_MODULE(FVuxEditorToolsModule, VuxEditorTools);
