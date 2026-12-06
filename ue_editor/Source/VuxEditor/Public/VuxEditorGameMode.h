#pragma once

#include "CoreMinimal.h"
#include "GameFramework/GameModeBase.h"
#include "VuxEditorGameMode.generated.h"

class AVuxStageActor;
class SVuxStudioRoot;

UCLASS()
class VUXEDITOR_API AVuxEditorGameMode : public AGameModeBase
{
	GENERATED_BODY()

public:
	AVuxEditorGameMode();
	virtual void BeginPlay() override;
	virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;

private:
	void RunAutomatedVisualCaptureStep();

	UPROPERTY()
	TObjectPtr<AVuxStageActor> StageActor;

	TSharedPtr<SVuxStudioRoot> StudioWidget;
	FString AutoCaptureDir;
	int32 AutoCaptureStep = 0;
	FTimerHandle AutoCaptureTimer;
};
