#include "VuxEditorGameMode.h"
#include "VuxStageActor.h"
#include "SVuxStudioRoot.h"
#include "VuxEditorModule.h"
#include "Engine/Engine.h"
#include "Engine/GameViewportClient.h"
#include "GameFramework/PlayerController.h"
#include "HighResScreenshot.h"
#include "Misc/CommandLine.h"
#include "Misc/Parse.h"
#include "Misc/Paths.h"
#include "TimerManager.h"
#include "Kismet/KismetSystemLibrary.h"
#include "Widgets/SWeakWidget.h"

AVuxEditorGameMode::AVuxEditorGameMode()
{
	DefaultPawnClass = nullptr;
}

void AVuxEditorGameMode::BeginPlay()
{
	Super::BeginPlay();

	FActorSpawnParameters Params;
	Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
	StageActor = GetWorld()->SpawnActor<AVuxStageActor>(AVuxStageActor::StaticClass(), FVector::ZeroVector, FRotator::ZeroRotator, Params);

	if (APlayerController* PC = GetWorld()->GetFirstPlayerController())
	{
		PC->bShowMouseCursor = true;
		PC->bEnableClickEvents = true;
		PC->bEnableMouseOverEvents = true;
		if (StageActor)
		{
			PC->SetViewTarget(StageActor);
		}
		FInputModeUIOnly Mode;
		Mode.SetLockMouseToViewportBehavior(EMouseLockMode::DoNotLock);
		PC->SetInputMode(Mode);
	}

	if (GEngine && GEngine->GameViewport)
	{
		StudioWidget = SNew(SVuxStudioRoot).StageActor(StageActor);
		GEngine->GameViewport->AddViewportWidgetContent(
			SNew(SWeakWidget).PossiblyNullContent(StudioWidget.ToSharedRef()),
			10);
	}

	// Optional headless/standalone proof screenshot sequence via `-VuxCaptureDir=<dir>`
	if (FParse::Value(FCommandLine::Get(), TEXT("VuxCaptureDir="), AutoCaptureDir) && !AutoCaptureDir.IsEmpty())
	{
		AutoCaptureDir = AutoCaptureDir.TrimQuotes();
		IFileManager::Get().MakeDirectory(*AutoCaptureDir, true);
		if (GEngine)
		{
			GEngine->Exec(GetWorld(), TEXT("DisableAllScreenMessages"));
		}
		UE_LOG(LogVuxEditor, Log, TEXT("Automated UE5 visual proof capture enabled -> %s"), *AutoCaptureDir);
		AutoCaptureStep = 0;
		// 2-tick-per-view state machine (even tick configures view, odd tick snaps after full GPU render & shader flush)
		GetWorldTimerManager().SetTimer(AutoCaptureTimer, this, &AVuxEditorGameMode::RunAutomatedVisualCaptureStep, 1.8f, true, 4.5f);
	}
}

void AVuxEditorGameMode::RunAutomatedVisualCaptureStep()
{
	if (!StudioWidget.IsValid())
	{
		return;
	}

	auto Snap = [&](const FString& FileName)
	{
		const FString FullPath = FPaths::Combine(AutoCaptureDir, FileName);
		FScreenshotRequest::RequestScreenshot(FullPath, true, false);
		UE_LOG(LogVuxEditor, Log, TEXT("Requested UE5 proof screenshot -> %s"), *FullPath);
	};

	switch (AutoCaptureStep)
	{
	case 0:
		StudioWidget->LoadTemplateAndRefresh(TEXT("lcars-bridge-ops"), TEXT("lcars-tng-classic"));
		StudioWidget->SetViewportMode(EVuxViewportMode::Mode2DOrtho);
		break;
	case 1:
		Snap(TEXT("ue5_01_2d_ortho_lcars.png"));
		break;
	case 2:
		StudioWidget->SetViewportMode(EVuxViewportMode::Mode3DPerspective);
		break;
	case 3:
		Snap(TEXT("ue5_02_3d_spatial_artcraft.png"));
		break;
	case 4:
		StudioWidget->LoadTemplateAndRefresh(TEXT("vr-openxr-command-deck"), TEXT("openxr-cyber-holo"));
		StudioWidget->SetViewportMode(EVuxViewportMode::Mode3DSpatialXR);
		break;
	case 5:
		Snap(TEXT("ue5_03_curved_xr_hologram.png"));
		break;
	case 6:
		StudioWidget->SetViewportMode(EVuxViewportMode::ModeWireframeXRay);
		break;
	case 7:
		Snap(TEXT("ue5_04_wireframe_xray.png"));
		break;
	case 8:
		StudioWidget->LoadTemplateAndRefresh(TEXT("flipper-zero-launcher"), TEXT("flipper-orange-1bit"));
		StudioWidget->SetHardwareProfile(TEXT("flipper-zero"));
		StudioWidget->SetSimShow3DChassis(false);
		StudioWidget->SetViewportMode(EVuxViewportMode::ModeHardwareSim);
		break;
	case 9:
		Snap(TEXT("ue5_05_sim_flipper_zero.png"));
		break;
	case 10:
		StudioWidget->SetSimShow3DChassis(true);
		break;
	case 11:
		Snap(TEXT("ue5_06_sim_flipper_3d_chassis.png"));
		break;
	case 12:
		StudioWidget->SetSimShow3DChassis(false);
		StudioWidget->LoadTemplateAndRefresh(TEXT("vux-linux-desktop"), TEXT("vux-aurora-dark"));
		StudioWidget->SetHardwareProfile(TEXT("vectorux-linux"));
		StudioWidget->SetViewportMode(EVuxViewportMode::ModeHardwareSim);
		break;
	case 13:
		Snap(TEXT("ue5_07_sim_vectorux_linux.png"));
		break;
	case 14:
		StudioWidget->LoadTemplateAndRefresh(TEXT("windows-fluent-studio"), TEXT("fluent2-mica-dark"));
		StudioWidget->SetHardwareProfile(TEXT("windows-desktop"));
		StudioWidget->SetViewportMode(EVuxViewportMode::ModeHardwareSim);
		break;
	case 15:
		Snap(TEXT("ue5_08_sim_windows_fluent.png"));
		break;
	case 16:
		// Extra tick so final queued screenshot flushes cleanly to disk before exit
		break;
	default:
		GetWorldTimerManager().ClearTimer(AutoCaptureTimer);
		FGenericPlatformMisc::RequestExit(false);
		break;
	}
	++AutoCaptureStep;
}

void AVuxEditorGameMode::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
	if (GEngine && GEngine->GameViewport && StudioWidget.IsValid())
	{
		GEngine->GameViewport->RemoveAllViewportWidgets();
	}
	StudioWidget.Reset();
	Super::EndPlay(EndPlayReason);
}
