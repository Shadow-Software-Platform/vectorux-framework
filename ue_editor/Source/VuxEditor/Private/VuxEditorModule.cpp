#include "VuxEditorModule.h"

DEFINE_LOG_CATEGORY(LogVuxEditor);

void FVuxEditorModule::StartupModule()
{
	UE_LOG(LogVuxEditor, Log, TEXT("VectorUX Unreal Engine 5.8 Comprehensive Editor Module initialized."));
}

void FVuxEditorModule::ShutdownModule()
{
	UE_LOG(LogVuxEditor, Log, TEXT("VectorUX Unreal Engine 5.8 Comprehensive Editor Module shutdown."));
}

IMPLEMENT_PRIMARY_GAME_MODULE(FVuxEditorModule, VuxEditor, "VuxEditor");
