#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "VuxTypes.h"
#include "VuxStageActor.generated.h"

class UCameraComponent;
class UDirectionalLightComponent;
class UPointLightComponent;
class UStaticMesh;
class UStaticMeshComponent;
class UMaterialInterface;
class UMaterialInstanceDynamic;
class UProceduralMeshComponent;
class UTexture2D;

UCLASS()
class VUXEDITOR_API AVuxStageActor : public AActor
{
	GENERATED_BODY()

public:
	AVuxStageActor();

	virtual void BeginPlay() override;

	/** Rebuilds the entire Unreal Engine 3D/2D/XR/Wireframe/Hardware-Chassis stage from the active document. */
	void SyncFromDocument(const FVuxSceneDocument& Doc, EVuxViewportMode Mode, const FVuxLibraryCatalog& Catalog);

	/** Updates the dynamic GPU texture mounted inside the 3D Hardware Chassis LCD/Display screen. */
	void SetSimulatorScreenTexture(UTexture2D* InTexture, const FString& ChassisMeshId);

	/** Orbit camera interaction for 3D Perspective / Curved XR / Wireframe / 3D Chassis inspection. */
	void AddCameraOrbit(float DeltaYawDeg, float DeltaPitchDeg);
	void AddCameraZoom(float DeltaZoom);
	void ResetCamera();

	UCameraComponent* GetStageCamera() const { return StageCamera; }

private:
	void LoadArtCraftAssets();
	void UpdateCameraTransform();
	void ClearDynamicStageComponents();
	void BuildFallbackBoxMesh(UProceduralMeshComponent* ProcMesh, const FVector& HalfExtents);
	UStaticMesh* ResolveArtCraftMesh(const FString& MeshId) const;
	UMaterialInterface* ResolveMasterShader(const FString& ShaderId, bool bWireframe) const;

	UPROPERTY()
	TObjectPtr<USceneComponent> StageRoot;

	UPROPERTY()
	TObjectPtr<UCameraComponent> StageCamera;

	UPROPERTY()
	TObjectPtr<UDirectionalLightComponent> KeyLight;

	UPROPERTY()
	TObjectPtr<UPointLightComponent> RimLight;

	UPROPERTY()
	TObjectPtr<UPointLightComponent> FillLight;

	UPROPERTY()
	TArray<TObjectPtr<UActorComponent>> SpawnedVisuals;

	UPROPERTY()
	TMap<FString, TObjectPtr<UStaticMesh>> LoadedMeshes;

	UPROPERTY()
	TMap<FString, TObjectPtr<UMaterialInterface>> LoadedShaders;

	UPROPERTY()
	TObjectPtr<UTexture2D> ActiveSimTexture;

	UPROPERTY()
	TObjectPtr<UMaterialInstanceDynamic> SimScreenMid;

	EVuxViewportMode ActiveMode = EVuxViewportMode::Mode3DPerspective;
	FString ActiveChassisMeshId = TEXT("vux_prim_flipper_chassis");
	float OrbitYawDeg = -13.0f;
	float OrbitPitchDeg = -11.0f;
	float CameraDistance = 720.0f;
	bool bAssetsLoaded = false;
};
