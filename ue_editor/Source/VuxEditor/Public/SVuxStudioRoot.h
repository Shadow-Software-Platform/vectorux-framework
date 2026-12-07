#pragma once

#include "CoreMinimal.h"
#include "Widgets/SCompoundWidget.h"
#include "Input/DragAndDrop.h"
#include "Styling/SlateBrush.h"
#include "VuxTypes.h"

class AVuxStageActor;
class SVerticalBox;
class SScrollBox;
class STextBlock;
class SEditableTextBox;
class SImage;
class UTexture2D;

/** True Unreal Slate Drag-and-Drop payload carrying any Atomic, Artifact, Template, or ArtCraft asset. */
class VUXEDITOR_API FVuxLibraryDragDropOp : public FDragDropOperation
{
public:
	DRAG_DROP_OPERATOR_TYPE(FVuxLibraryDragDropOp, FDragDropOperation)

	FString ItemKind; // "atomic", "artifact", "template", "artcraft_mesh", "artcraft_shader"
	FString ItemId;
	FString DisplayTitle;
	FString SpecBadge;
	FString ArtCraftMesh;
	FString ShaderPreset;

	static TSharedRef<FVuxLibraryDragDropOp> New(
		const FString& InKind,
		const FString& InId,
		const FString& InTitle,
		const FString& InSpec,
		const FString& InMesh,
		const FString& InShader);

	virtual TSharedPtr<SWidget> GetDefaultDecorator() const override;
};

/** Interactive 2D/3D Canvas & Drag-Drop Drop-Target Widget with direct drag-move, resize, and 3D camera orbit. */
class VUXEDITOR_API SVuxViewportSurface : public SCompoundWidget
{
public:
	DECLARE_DELEGATE_ThreeParams(FOnDropLibraryItem, const FVuxLibraryDragDropOp&, double /*VuxX*/, double /*VuxY*/);
	DECLARE_DELEGATE_OneParam(FOnSelectNode, int32 /*NodeId*/);
	DECLARE_DELEGATE_ThreeParams(FOnMoveOrResizeNode, int32 /*NodeId*/, FVector2D /*NewXY*/, FVector2D /*NewWH*/);
	DECLARE_DELEGATE_TwoParams(FOnOrbitCamera, float /*DeltaYaw*/, float /*DeltaPitch*/);
	DECLARE_DELEGATE_OneParam(FOnZoomCamera, float /*DeltaZoom*/);

	SLATE_BEGIN_ARGS(SVuxViewportSurface) {}
		SLATE_EVENT(FOnDropLibraryItem, OnDropLibraryItem)
		SLATE_EVENT(FOnSelectNode, OnSelectNode)
		SLATE_EVENT(FOnMoveOrResizeNode, OnMoveOrResizeNode)
		SLATE_EVENT(FOnOrbitCamera, OnOrbitCamera)
		SLATE_EVENT(FOnZoomCamera, OnZoomCamera)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs);
	void SetDocumentState(const FVuxSceneDocument* InDoc, EVuxViewportMode InMode);

	virtual int32 OnPaint(
		const FPaintArgs& Args,
		const FGeometry& AllottedGeometry,
		const FSlateRect& MyCullingRect,
		FSlateWindowElementList& OutDrawElements,
		int32 LayerId,
		const FWidgetStyle& InWidgetStyle,
		bool bParentEnabled) const override;

	virtual FReply OnDragOver(const FGeometry& MyGeometry, const FDragDropEvent& DragDropEvent) override;
	virtual FReply OnDrop(const FGeometry& MyGeometry, const FDragDropEvent& DragDropEvent) override;
	virtual FReply OnMouseButtonDown(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual FReply OnMouseMove(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual FReply OnMouseButtonUp(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;
	virtual FReply OnMouseWheel(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override;

private:
	FVector2D LocalToVuxCoords(const FGeometry& Geo, const FVector2D& LocalPos) const;
	FVector2D VuxToLocalCoords(const FGeometry& Geo, double VuxX, double VuxY) const;
	bool HitTestNode(const FGeometry& Geo, const FVector2D& LocalPos, int32& OutNodeId, bool& OutResizeCorner) const;

	const FVuxSceneDocument* DocPtr = nullptr;
	EVuxViewportMode Mode = EVuxViewportMode::Mode2DOrtho;
	FOnDropLibraryItem OnDropLibraryItem;
	FOnSelectNode OnSelectNode;
	FOnMoveOrResizeNode OnMoveOrResizeNode;
	FOnOrbitCamera OnOrbitCamera;
	FOnZoomCamera OnZoomCamera;

	bool bDraggingNode = false;
	bool bResizingNode = false;
	bool bOrbiting3D = false;
	int32 DragNodeId = -1;
	FVector2D DragStartLocal = FVector2D::ZeroVector;
	FVector2D DragStartVuxPos = FVector2D::ZeroVector;
	FVector2D DragStartVuxSize = FVector2D::ZeroVector;
	FVector2D LastOrbitPos = FVector2D::ZeroVector;
};

/** Main Unreal Engine 5.8 VectorUX Comprehensive Editor & Multi-Hardware Simulator Studio Widget. */
class VUXEDITOR_API SVuxStudioRoot : public SCompoundWidget
{
public:
	SLATE_BEGIN_ARGS(SVuxStudioRoot) : _StageActor(nullptr) {}
		SLATE_ARGUMENT(AVuxStageActor*, StageActor)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs);
	virtual ~SVuxStudioRoot();

	// Programmatic & Automation API (also called by UE5 Automation Tests and GameMode capture)
	bool LoadTemplateAndRefresh(const FString& TemplateId, const FString& ThemeOverride = TEXT(""));
	void SetViewportMode(EVuxViewportMode NewMode);
	void SetHardwareProfile(const FString& HardwareId);
	void ApplyTheme(const FString& ThemeId);
	bool DropItemAt(const FString& Kind, const FString& ItemId, double VuxX, double VuxY);
	void Undo();
	void Redo();
	void DeleteSelectedNode();
	bool RunHardwareSimulatorNow();
	void HandleSimKey(const FString& KeyName);
	void SetSimShow3DChassis(bool bShow);

	const FVuxLibraryCatalog& GetCatalog() const { return Catalog; }
	const FVuxSceneDocument& GetDocument() const { return Document; }
	const FVuxSimReceipt& GetLastSimReceipt() const { return LastSimReceipt; }
	EVuxViewportMode GetViewportMode() const { return ActiveMode; }

private:
	void PushUndoSnapshot();
	void SyncAllViews();
	void RequestDeferredSync();
	void RebuildLibraryList();
	void RebuildInspector();
	void RebuildSimPanel();
	FString WriteWorkingVuxFile() const;
	FReply OnValidateClicked();
	FReply OnExportVuxClicked();
	FReply OnExportFlipperCClicked();
	FReply OnExportAllBackendsClicked();
	FReply OnCycleThemeClicked();
	FReply OnCycleHardwareClicked();
	FReply OnResetCameraClicked();

	bool bDeferredSyncScheduled = false;

	TWeakObjectPtr<AVuxStageActor> StageActor;
	FVuxLibraryCatalog Catalog;
	FVuxSceneDocument Document;
	TArray<FVuxSceneDocument> UndoStack;
	TArray<FVuxSceneDocument> RedoStack;

	EVuxViewportMode ActiveMode = EVuxViewportMode::Mode2DOrtho;
	EVuxLibraryTab ActiveTab = EVuxLibraryTab::Templates;
	FString SearchFilter;
	FString ActiveSpecFilter = TEXT("ALL");
	FString StatusBanner = TEXT("Unreal Engine 5.8 VectorUX Editor ready.");

	int32 SimStateId = 0;
	int32 SimFocusIndex = 0;
	bool bSimWireframe = false;
	bool bSimShow3DChassis = false;
	FVuxSimReceipt LastSimReceipt;

	TStrongObjectPtr<UTexture2D> SimTextureStrong;
	FSlateBrush SimTextureBrush;

	TSharedPtr<SVuxViewportSurface> ViewportSurface;
	TSharedPtr<SScrollBox> LibraryScrollBox;
	TSharedPtr<SScrollBox> InspectorScrollBox;
	TSharedPtr<SVerticalBox> SimOverlayBox;
	TSharedPtr<SImage> SimFrameImage;
	TSharedPtr<STextBlock> StatusTextBlock;
	TSharedPtr<STextBlock> StageHeaderText;
	TSharedPtr<STextBlock> SimMetricsText;
};
