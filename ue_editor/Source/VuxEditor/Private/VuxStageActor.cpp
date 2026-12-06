#include "VuxStageActor.h"
#include "VuxEditorModule.h"
#include "Camera/CameraComponent.h"
#include "Components/DirectionalLightComponent.h"
#include "Components/PointLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "ProceduralMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "Engine/Texture2D.h"
#include "Materials/MaterialInterface.h"
#include "Materials/MaterialInstanceDynamic.h"

AVuxStageActor::AVuxStageActor()
{
	PrimaryActorTick.bCanEverTick = false;

	StageRoot = CreateDefaultSubobject<USceneComponent>(TEXT("StageRoot"));
	SetRootComponent(StageRoot);

	StageCamera = CreateDefaultSubobject<UCameraComponent>(TEXT("StageCamera"));
	StageCamera->SetupAttachment(StageRoot);
	StageCamera->bConstrainAspectRatio = false;
	StageCamera->FieldOfView = 48.0f;

	KeyLight = CreateDefaultSubobject<UDirectionalLightComponent>(TEXT("KeyLight"));
	KeyLight->SetupAttachment(StageRoot);
	KeyLight->SetRelativeRotation(FRotator(-32.0f, 24.0f, 0.0f));
	KeyLight->SetIntensity(5.4f);
	KeyLight->SetLightColor(FLinearColor(1.0f, 0.97f, 0.92f));

	RimLight = CreateDefaultSubobject<UPointLightComponent>(TEXT("RimLight"));
	RimLight->SetupAttachment(StageRoot);
	RimLight->SetRelativeLocation(FVector(-300.0f, 290.0f, 230.0f));
	RimLight->SetIntensity(22000.0f);
	RimLight->SetLightColor(FLinearColor(0.95f, 0.85f, 0.70f));

	FillLight = CreateDefaultSubobject<UPointLightComponent>(TEXT("FillLight"));
	FillLight->SetupAttachment(StageRoot);
	FillLight->SetRelativeLocation(FVector(-300.0f, -290.0f, 160.0f));
	FillLight->SetIntensity(16000.0f);
	FillLight->SetLightColor(FLinearColor(0.92f, 0.42f, 0.24f));
}

void AVuxStageActor::BeginPlay()
{
	Super::BeginPlay();
	LoadArtCraftAssets();
	UpdateCameraTransform();
}

void AVuxStageActor::LoadArtCraftAssets()
{
	if (bAssetsLoaded)
	{
		return;
	}
	bAssetsLoaded = true;

	static const TCHAR* PrimitiveIds[] = {
		TEXT("vux_prim_beveled_panel"),
		TEXT("vux_prim_lcars_elbow"),
		TEXT("vux_prim_capsule_pill"),
		TEXT("vux_prim_torus_dial"),
		TEXT("vux_prim_holo_pedestal"),
		TEXT("vux_prim_tactile_keycap"),
		TEXT("vux_prim_slider_rail"),
		TEXT("vux_prim_knob_encoder"),
		TEXT("vux_prim_curved_visor"),
		TEXT("vux_prim_flipper_chassis"),
		TEXT("vux_prim_smartphone_chassis"),
		TEXT("vux_prim_monitor_chassis"),
	};

	for (const TCHAR* Id : PrimitiveIds)
	{
		const FString ObjPath = FString::Printf(TEXT("/Game/ArtCraft/Primitives/%s.%s"), Id, Id);
		if (UStaticMesh* Mesh = LoadObject<UStaticMesh>(nullptr, *ObjPath))
		{
			LoadedMeshes.Add(Id, Mesh);
			const FVector Sz = Mesh->GetBoundingBox().GetSize();
			UE_LOG(LogVuxEditor, Log, TEXT("  ArtCraft Mesh '%s' UE BBox Size=(%.1f, %.1f, %.1f)"), Id, Sz.X, Sz.Y, Sz.Z);
		}
	}

	static const TCHAR* ShaderIds[] = {
		TEXT("M_VuxMaster_PBR"),
		TEXT("M_VuxMaster_Glass"),
		TEXT("M_VuxMaster_Hologram"),
		TEXT("M_VuxMaster_LCARS"),
		TEXT("M_VuxMaster_FlipperLCD"),
		TEXT("M_VuxMaster_Wireframe"),
		TEXT("M_VuxSimScreen"),
	};

	for (const TCHAR* Id : ShaderIds)
	{
		const FString ObjPath = FString::Printf(TEXT("/Game/ArtCraft/Shaders/%s.%s"), Id, Id);
		if (UMaterialInterface* Mat = LoadObject<UMaterialInterface>(nullptr, *ObjPath))
		{
			LoadedShaders.Add(Id, Mat);
		}
	}

	UE_LOG(LogVuxEditor, Log, TEXT("AVuxStageActor loaded %d ArtCraft StaticMeshes and %d UE5 Master Shaders"),
		LoadedMeshes.Num(), LoadedShaders.Num());
}

UStaticMesh* AVuxStageActor::ResolveArtCraftMesh(const FString& MeshId) const
{
	if (const TObjectPtr<UStaticMesh>* Found = LoadedMeshes.Find(MeshId))
	{
		return Found->Get();
	}
	if (const TObjectPtr<UStaticMesh>* Fallback = LoadedMeshes.Find(TEXT("vux_prim_beveled_panel")))
	{
		return Fallback->Get();
	}
	return nullptr;
}

UMaterialInterface* AVuxStageActor::ResolveMasterShader(const FString& ShaderId, bool bWireframe) const
{
	if (bWireframe)
	{
		if (const TObjectPtr<UMaterialInterface>* Wire = LoadedShaders.Find(TEXT("M_VuxMaster_Wireframe")))
		{
			return Wire->Get();
		}
	}
	if (const TObjectPtr<UMaterialInterface>* Found = LoadedShaders.Find(ShaderId))
	{
		return Found->Get();
	}
	if (const TObjectPtr<UMaterialInterface>* Fallback = LoadedShaders.Find(TEXT("M_VuxMaster_PBR")))
	{
		return Fallback->Get();
	}
	return nullptr;
}

void AVuxStageActor::ClearDynamicStageComponents()
{
	for (UActorComponent* Comp : SpawnedVisuals)
	{
		if (Comp)
		{
			Comp->DestroyComponent();
		}
	}
	SpawnedVisuals.Reset();
	SimScreenMid = nullptr;
}

void AVuxStageActor::BuildFallbackBoxMesh(UProceduralMeshComponent* ProcMesh, const FVector& H)
{
	if (!ProcMesh) return;
	TArray<FVector> V = {
		{-H.X,-H.Y,-H.Z}, {H.X,-H.Y,-H.Z}, {H.X,H.Y,-H.Z}, {-H.X,H.Y,-H.Z},
		{-H.X,-H.Y, H.Z}, {H.X,-H.Y, H.Z}, {H.X,H.Y, H.Z}, {-H.X,H.Y, H.Z},
	};
	TArray<int32> T = {
		0,2,1, 0,3,2, 4,5,6, 4,6,7,
		0,1,5, 0,5,4, 2,3,7, 2,7,6,
		1,2,6, 1,6,5, 3,0,4, 3,4,7,
	};
	TArray<FVector> N;
	N.Init(FVector::UpVector, 8);
	TArray<FVector2D> UV = {
		{0,0},{1,0},{1,1},{0,1},{0,0},{1,0},{1,1},{0,1}
	};
	ProcMesh->CreateMeshSection_LinearColor(0, V, T, N, UV, {}, {}, false);
}

void AVuxStageActor::SyncFromDocument(
	const FVuxSceneDocument& Doc,
	EVuxViewportMode Mode,
	const FVuxLibraryCatalog& Catalog)
{
	LoadArtCraftAssets();
	ActiveMode = Mode;
	ClearDynamicStageComponents();

	// World-space unit scale: 1 VUX logical unit = 7.5 UE cm (so 48-unit UI = 3.6m spatial stage)
	constexpr float VuxScale = 7.5f;
	const bool bWire = (Mode == EVuxViewportMode::ModeWireframeXRay);
	const bool bSpatialXR = (Mode == EVuxViewportMode::Mode3DSpatialXR);

	// Helper: orient & scale any imported ArtCraft SolidCraft UStaticMesh dynamically from its true UE5 bounding box
	auto ComputeArtCraftPlacement = [](UStaticMesh* Mesh, float TargetW, float TargetH, float TargetT, bool bUniform,
		FRotator& OutRot, FVector& OutScale, FVector& OutCenterOffset)
	{
		const FBox Box = Mesh->GetBoundingBox();
		const FVector Sz = Box.GetSize();
		const FVector Mid = Box.GetCenter();
		const bool bYIsThin = (Sz.Y <= Sz.Z && Sz.Y <= Sz.X);
		if (bYIsThin)
		{
			// UE5 OBJ importer mapped SolidCraft (X=W, Y=H, Z=T) -> UE (X=W, Y=-T, Z=H).
			// Rotate Yaw=+90 deg so Local X -> World +Y (Right), Local Z -> World +Z (Up), Local Y -> World -X (Camera).
			OutRot = FRotator(0.0f, 90.0f, 0.0f);
			if (bUniform)
			{
				const float MaxSpan = FMath::Max(1.0f, FMath::Max(Sz.X, Sz.Z));
				const float U = FMath::Max(TargetW, TargetH) / MaxSpan;
				OutScale = FVector(U, U, U);
			}
			else
			{
				OutScale = FVector(
					FMath::Max(0.05f, TargetW / FMath::Max(1.0f, Sz.X)),
					FMath::Max(0.05f, TargetT / FMath::Max(1.0f, Sz.Y)),
					FMath::Max(0.05f, TargetH / FMath::Max(1.0f, Sz.Z)));
			}
		}
		else
		{
			// Z-up preserved: Local X=W, Local Y=H, Local Z=T
			OutRot = FRotator(0.0f, 90.0f, 90.0f);
			if (bUniform)
			{
				const float MaxSpan = FMath::Max(1.0f, FMath::Max(Sz.X, Sz.Y));
				const float U = FMath::Max(TargetW, TargetH) / MaxSpan;
				OutScale = FVector(U, U, U);
			}
			else
			{
				OutScale = FVector(
					FMath::Max(0.05f, TargetW / FMath::Max(1.0f, Sz.X)),
					FMath::Max(0.05f, TargetH / FMath::Max(1.0f, Sz.Y)),
					FMath::Max(0.05f, TargetT / FMath::Max(1.0f, Sz.Z)));
			}
		}
		OutCenterOffset = OutRot.RotateVector(Mid * OutScale);
	};

	if (Mode == EVuxViewportMode::ModeHardwareSim)
	{
		// Mount physical 3D ArtCraft Hardware Chassis + Live Simulator Screen facing camera on -X!
		if (const FVuxHardwareProfileEntry* Hw = Catalog.FindHardware(Doc.ActiveHardwareId))
		{
			ActiveChassisMeshId = Hw->ChassisMesh;
		}
		const bool bIsFlipper = (Doc.ActiveHardwareId == TEXT("flipper-zero"));
		UStaticMesh* ChassisMesh = ResolveArtCraftMesh(ActiveChassisMeshId);
		if (ChassisMesh)
		{
			FRotator BaseRot;
			FVector Scale3D, CenterOff;
			const float ChassisTarget = bIsFlipper ? 300.0f : 310.0f;
			ComputeArtCraftPlacement(ChassisMesh, ChassisTarget, ChassisTarget, 40.0f, true, BaseRot, Scale3D, CenterOff);

			UStaticMeshComponent* ChassisComp = NewObject<UStaticMeshComponent>(this);
			ChassisComp->SetupAttachment(StageRoot);
			ChassisComp->SetStaticMesh(ChassisMesh);
			ChassisComp->SetRelativeRotation(BaseRot);
			ChassisComp->SetRelativeScale3D(Scale3D);
			ChassisComp->SetRelativeLocation(FVector(24.0f, 0.0f, 0.0f) - CenterOff);
			if (UMaterialInterface* ChassisMat = ResolveMasterShader(TEXT("M_VuxMaster_PBR"), false))
			{
				UMaterialInstanceDynamic* Mid = UMaterialInstanceDynamic::Create(ChassisMat, this);
				Mid->SetVectorParameterValue(TEXT("BaseTint"), bIsFlipper ? FLinearColor(0.92f, 0.94f, 0.97f, 1.0f) : FLinearColor(0.18f, 0.22f, 0.30f, 1.0f));
				Mid->SetScalarParameterValue(TEXT("MetallicMul"), bIsFlipper ? 0.12f : 0.45f);
				Mid->SetScalarParameterValue(TEXT("RoughnessMul"), bIsFlipper ? 0.36f : 0.32f);
				Mid->SetVectorParameterValue(TEXT("EmissiveColor"), FLinearColor(0.10f, 0.24f, 0.40f, 1.0f));
				Mid->SetScalarParameterValue(TEXT("EmissiveStrength"), 0.12f);
				ChassisComp->SetMaterial(0, Mid);
			}
			ChassisComp->RegisterComponent();
			SpawnedVisuals.Add(ChassisComp);
		}

		// Live dynamic framebuffer quad tucked dead-center inside the SolidCraft hardware bezel (facing -X camera)
		UProceduralMeshComponent* ScreenQuad = NewObject<UProceduralMeshComponent>(this);
		ScreenQuad->SetupAttachment(StageRoot);
		const float QuadHalfW = bIsFlipper ? 68.0f : 124.0f;
		const float QuadHalfH = bIsFlipper ? 34.0f : 72.0f;
		const float QuadCenterY = bIsFlipper ? -48.0f : 0.0f;
		const float QuadCenterZ = bIsFlipper ? 0.0f : 6.0f;
		const float QuadX = bIsFlipper ? -38.0f : -20.0f;
		TArray<FVector> Verts = {
			{QuadX, QuadCenterY - QuadHalfW, QuadCenterZ - QuadHalfH},
			{QuadX, QuadCenterY + QuadHalfW, QuadCenterZ - QuadHalfH},
			{QuadX, QuadCenterY + QuadHalfW, QuadCenterZ + QuadHalfH},
			{QuadX, QuadCenterY - QuadHalfW, QuadCenterZ + QuadHalfH},
		};
		TArray<int32> Tris = { 0, 2, 1, 0, 3, 2 };
		TArray<FVector> Normals = { -FVector::ForwardVector, -FVector::ForwardVector, -FVector::ForwardVector, -FVector::ForwardVector };
		TArray<FVector2D> UVs = { {0.0f, 1.0f}, {1.0f, 1.0f}, {1.0f, 0.0f}, {0.0f, 0.0f} };
		ScreenQuad->CreateMeshSection_LinearColor(0, Verts, Tris, Normals, UVs, {}, {}, false);
		if (UMaterialInterface* ScreenMat = ResolveMasterShader(TEXT("M_VuxSimScreen"), false))
		{
			SimScreenMid = UMaterialInstanceDynamic::Create(ScreenMat, this);
			if (ActiveSimTexture)
			{
				SimScreenMid->SetTextureParameterValue(TEXT("ScreenTex"), ActiveSimTexture);
			}
			ScreenQuad->SetMaterial(0, SimScreenMid);
		}
		ScreenQuad->RegisterComponent();
		SpawnedVisuals.Add(ScreenQuad);
		UpdateCameraTransform();
		return;
	}

	// Backdrop stage frame behind all VectorUX UI nodes (+X side, behind camera)
	if (UStaticMesh* PanelMesh = ResolveArtCraftMesh(TEXT("vux_prim_beveled_panel")))
	{
		FRotator BgRot;
		FVector BgScale, BgOff;
		ComputeArtCraftPlacement(PanelMesh, 430.0f, 265.0f, 10.0f, false, BgRot, BgScale, BgOff);

		UStaticMeshComponent* Backdrop = NewObject<UStaticMeshComponent>(this);
		Backdrop->SetupAttachment(StageRoot);
		Backdrop->SetStaticMesh(PanelMesh);
		Backdrop->SetRelativeRotation(BgRot);
		Backdrop->SetRelativeScale3D(BgScale);
		Backdrop->SetRelativeLocation(FVector(26.0f, 0.0f, 0.0f) - BgOff);
		if (UMaterialInterface* BgMat = ResolveMasterShader(bWire ? TEXT("M_VuxMaster_Wireframe") : TEXT("M_VuxMaster_PBR"), bWire))
		{
			UMaterialInstanceDynamic* Mid = UMaterialInstanceDynamic::Create(BgMat, this);
			Mid->SetVectorParameterValue(TEXT("BaseTint"), Doc.Background.Linear);
			Mid->SetVectorParameterValue(TEXT("EmissiveColor"), bWire ? FLinearColor(0.08f, 0.45f, 0.72f) : Doc.Background.Linear * 0.35f);
			Mid->SetScalarParameterValue(TEXT("EmissiveStrength"), bWire ? 0.85f : 0.28f);
			Backdrop->SetMaterial(0, Mid);
		}
		Backdrop->RegisterComponent();
		SpawnedVisuals.Add(Backdrop);
	}

	// Spawn every VectorUX Node as a real 3D ArtCraft StaticMesh (or procedural fallback)
	for (const FVuxCanvasNode& Node : Doc.Nodes)
	{
		const float PosY = static_cast<float>(Node.X) * VuxScale;
		const float PosZ = static_cast<float>(Node.Y) * VuxScale;
		// DepthZ > 0 moves toward -X (closer to camera!)
		float PosX = -static_cast<float>(Node.DepthZ) * 14.0f;
		float ExtraYaw = 0.0f;

		// Curved cylindrical spatial XR projection (+-30 deg ergonomic comfort arc curving around camera on -X)
		float FinalY = PosY;
		if (bSpatialXR)
		{
			constexpr float CurveR = 260.0f;
			const float Theta = FMath::Clamp(PosY / CurveR, -0.75f, 0.75f);
			FinalY = CurveR * FMath::Sin(Theta);
			PosX = -CurveR * (1.0f - FMath::Cos(Theta)) + PosX;
			ExtraYaw = FMath::RadiansToDegrees(Theta);
		}

		const FVector Loc(PosX, FinalY, PosZ);
		const float TargetW = FMath::Max(16.0f, static_cast<float>(Node.W) * VuxScale);
		const float TargetH = FMath::Max(12.0f, static_cast<float>(Node.H) * VuxScale);
		const float TargetT = FMath::Max(4.0f, static_cast<float>(Node.ExtrudeDepth) * (Mode == EVuxViewportMode::Mode2DOrtho ? 3.0f : 12.0f));

		UMaterialInterface* BaseShader = ResolveMasterShader(Node.ShaderPreset, bWire);
		UMaterialInstanceDynamic* Mid = nullptr;
		if (BaseShader)
		{
			Mid = UMaterialInstanceDynamic::Create(BaseShader, this);
			const bool bSel = (Node.Id == Doc.SelectedNodeId);
			const bool bHolo = (Node.ShaderPreset == TEXT("M_VuxMaster_Hologram"));
			Mid->SetVectorParameterValue(TEXT("BaseTint"), Node.Fill.Linear);
			Mid->SetVectorParameterValue(
				TEXT("EmissiveColor"),
				bWire ? FLinearColor::FromSRGBColor(FColor(235, 198, 128))
				      : (bSel ? FLinearColor::FromSRGBColor(FColor(229, 77, 46)) : Node.Fill.Linear));
			Mid->SetScalarParameterValue(TEXT("EmissiveStrength"),
				bWire ? 2.2f : (bHolo ? 1.85f : (bSel ? 1.35f : 0.65f)));
		}

		if (UStaticMesh* ArtMesh = ResolveArtCraftMesh(Node.ArtCraftMesh))
		{
			FRotator BaseRot;
			FVector Scale3D, CenterOff;
			const bool bUniformPrim = (Node.ArtCraftMesh == TEXT("vux_prim_torus_dial") || Node.ArtCraftMesh == TEXT("vux_prim_knob_encoder") || Node.ArtCraftMesh == TEXT("vux_prim_holo_pedestal"));
			ComputeArtCraftPlacement(ArtMesh, TargetW, TargetH, TargetT, bUniformPrim, BaseRot, Scale3D, CenterOff);
			BaseRot.Yaw += ExtraYaw;

			UStaticMeshComponent* MeshComp = NewObject<UStaticMeshComponent>(this);
			MeshComp->SetupAttachment(StageRoot);
			MeshComp->SetStaticMesh(ArtMesh);
			MeshComp->SetRelativeRotation(BaseRot);
			MeshComp->SetRelativeScale3D(Scale3D);
			MeshComp->SetRelativeLocation(Loc - CenterOff);
			if (Mid)
			{
				MeshComp->SetMaterial(0, Mid);
			}
			MeshComp->RegisterComponent();
			SpawnedVisuals.Add(MeshComp);
		}
		else
		{
			UProceduralMeshComponent* Proc = NewObject<UProceduralMeshComponent>(this);
			Proc->SetupAttachment(StageRoot);
			BuildFallbackBoxMesh(Proc, FVector(TargetT * 0.5f, TargetW * 0.5f, TargetH * 0.5f));
			Proc->SetRelativeLocation(Loc);
			if (Mid)
			{
				Proc->SetMaterial(0, Mid);
			}
			Proc->RegisterComponent();
			SpawnedVisuals.Add(Proc);
		}
	}

	UpdateCameraTransform();
}

void AVuxStageActor::SetSimulatorScreenTexture(UTexture2D* InTexture, const FString& ChassisMeshId)
{
	ActiveSimTexture = InTexture;
	if (!ChassisMeshId.IsEmpty())
	{
		ActiveChassisMeshId = ChassisMeshId;
	}
	if (SimScreenMid && ActiveSimTexture)
	{
		SimScreenMid->SetTextureParameterValue(TEXT("ScreenTex"), ActiveSimTexture);
	}
}

void AVuxStageActor::AddCameraOrbit(float DeltaYawDeg, float DeltaPitchDeg)
{
	OrbitYawDeg = FMath::Clamp(OrbitYawDeg + DeltaYawDeg, -75.0f, 75.0f);
	OrbitPitchDeg = FMath::Clamp(OrbitPitchDeg + DeltaPitchDeg, -55.0f, 55.0f);
	UpdateCameraTransform();
}

void AVuxStageActor::AddCameraZoom(float DeltaZoom)
{
	CameraDistance = FMath::Clamp(CameraDistance + DeltaZoom, 180.0f, 950.0f);
	UpdateCameraTransform();
}

void AVuxStageActor::ResetCamera()
{
	OrbitYawDeg = -13.0f;
	OrbitPitchDeg = -11.0f;
	CameraDistance = 720.0f;
	UpdateCameraTransform();
}

void AVuxStageActor::UpdateCameraTransform()
{
	if (!StageCamera)
	{
		return;
	}
	if (ActiveMode == EVuxViewportMode::Mode2DOrtho)
	{
		StageCamera->SetProjectionMode(ECameraProjectionMode::Orthographic);
		StageCamera->SetOrthoWidth(640.0f);
		StageCamera->SetRelativeLocation(FVector(-460.0f, 0.0f, 0.0f));
		StageCamera->SetRelativeRotation(FRotator(0.0f, 0.0f, 0.0f));
	}
	else
	{
		StageCamera->SetProjectionMode(ECameraProjectionMode::Perspective);
		const float YawRad = FMath::DegreesToRadians(OrbitYawDeg);
		const float PitchRad = FMath::DegreesToRadians(OrbitPitchDeg);
		// Keep generous framing so 3D panels & ArtCraft hardware chassis sit cleanly inside the Atelier viewport
		const float Dist = (ActiveMode == EVuxViewportMode::ModeHardwareSim) ? 580.0f : FMath::Max(640.0f, CameraDistance);
		// Shift look target slightly right (+Y) and down (-Z) to center neatly inside the open stage left of the Floating Spec Sheet & above the Bottom Foundry Tray
		const FVector LookTarget(0.0f, 45.0f, -26.0f);
		const FVector CamOffset(
			-Dist * FMath::Cos(PitchRad) * FMath::Cos(YawRad),
			 Dist * FMath::Cos(PitchRad) * FMath::Sin(YawRad),
			 Dist * FMath::Sin(-PitchRad));
		const FVector CamPos = LookTarget + CamOffset;
		StageCamera->SetRelativeLocation(CamPos);
		StageCamera->SetRelativeRotation((LookTarget - CamPos).Rotation());
	}
}
