#include "SVuxStudioRoot.h"
#include "VuxCatalogLoader.h"
#include "VuxCliBridge.h"
#include "VuxStageActor.h"
#include "VuxEditorModule.h"
#include "Engine/Texture2D.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Rendering/DrawElements.h"
#include "Styling/CoreStyle.h"
#include "Widgets/Images/SImage.h"
#include "Widgets/Input/SButton.h"
#include "Widgets/Input/SEditableTextBox.h"
#include "Widgets/Input/SSpinBox.h"
#include "Widgets/Layout/SBorder.h"
#include "Widgets/Layout/SBox.h"
#include "Widgets/Layout/SScrollBox.h"
#include "Widgets/Layout/SSpacer.h"
#include "Widgets/SBoxPanel.h"
#include "Widgets/SLeafWidget.h"
#include "Widgets/SOverlay.h"
#include "Widgets/Text/STextBlock.h"

/**
 * Carbon-Titanium & Molten-Copper Studio Palette (Approved Prototype v3):
 * Exact sRGB->Linear conversion via FLinearColor::FromSRGBColor so UE 5.8 Slate renders
 * deep smoked obsidian-carbon glass, warm tungsten copper, aerospace vermilion, and jade telemetry
 * with zero flat beige boxes and zero cold navy/cyan/purple clichés.
 */
namespace VuxCarbon
{
	static FLinearColor SRGB(uint8 R, uint8 G, uint8 B, float A = 1.0f)
	{
		FLinearColor C = FLinearColor::FromSRGBColor(FColor(R, G, B, 255));
		C.A = A;
		return C;
	}

	static const FLinearColor Obs0        = SRGB(12,  11,  10);        // #0C0B0A Deep smoked obsidian backdrop
	static const FLinearColor Obs1        = SRGB(20,  18,  16);        // #141210 Primary card body
	static const FLinearColor Obs2        = SRGB(28,  25,  22);        // #1C1916 Elevated titanium surface
	static const FLinearColor Obs3        = SRGB(38,  34,  30);        // #26221E Recessed control / hover
	static const FLinearColor Obs4        = SRGB(49,  44,  39);        // #312C27 Active control
	static const FLinearColor GlassDock   = SRGB(22,  19,  17, 0.93f); // Smoked titanium glass floating panel
	static const FLinearColor BorderSoft  = SRGB(72,  64,  56);        // Warm hairline border
	static const FLinearColor BorderHi    = SRGB(112, 98,  84);        // Specular titanium edge

	static const FLinearColor Ivory0      = SRGB(246, 240, 230);       // #F6F0E6 Ceramic ivory heading
	static const FLinearColor Ivory1      = SRGB(194, 184, 170);       // #C2B8AA Secondary technical label
	static const FLinearColor Ivory2      = SRGB(135, 126, 114);       // #877E72 Muted telemetry

	static const FLinearColor Copper      = SRGB(240, 162, 58);        // #F0A23A Molten Copper / Gold
	static const FLinearColor CopperDim   = SRGB(62,  43,  20);        // Copper tinted pill fill
	static const FLinearColor Vermilion   = SRGB(255, 85,  51);        // #FF5533 Aerospace Vermilion
	static const FLinearColor Jade        = SRGB(50,  201, 130);       // #32C982 Instrument Jade
	static const FLinearColor JadeDim     = SRGB(18,  48,  34);        // Jade badge fill
	static const FLinearColor Steel       = SRGB(127, 164, 200);       // #7FA4C8 Blueprint Steel
	static const FLinearColor Cream       = SRGB(255, 253, 249);       // Pure button ink
	static const FLinearColor PolyShell   = SRGB(234, 228, 217);       // Molded polycarbonate Flipper shell
	static const FLinearColor PolyEdge    = SRGB(154, 145, 130);       // Molded polycarbonate bevel

	static TSharedRef<SWidget> MakeStudioBtn(
		const FString& Label,
		const FLinearColor& Bg,
		const FLinearColor& Fg,
		const FLinearColor& BorderCol,
		int32 FontPt,
		FMargin Pad,
		FOnClicked OnClick)
	{
		return SNew(SButton)
			.ButtonStyle(FCoreStyle::Get(), "NoBorder")
			.ContentPadding(0.0f)
			.OnClicked(OnClick)
			[
				SNew(SBorder)
				.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
				.BorderBackgroundColor(BorderCol)
				.Padding(FMargin(1.0f))
				[
					SNew(SBorder)
					.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
					.BorderBackgroundColor(Bg)
					.Padding(Pad)
					.HAlign(HAlign_Center)
					.VAlign(VAlign_Center)
					[
						SNew(STextBlock)
						.Text(FText::FromString(Label))
						.Font(FCoreStyle::GetDefaultFontStyle("Bold", FontPt))
						.ColorAndOpacity(Fg)
					]
				]
			];
	}
}

// ============================================================================
// Custom Vector Glyph Icon Widget for Floating Left Optical Tool Dock
// ============================================================================

class SVuxDockGlyph : public SLeafWidget
{
public:
	SLATE_BEGIN_ARGS(SVuxDockGlyph) : _Kind(TEXT("2d")), _Tint(VuxCarbon::Ivory1) {}
		SLATE_ARGUMENT(FString, Kind)
		SLATE_ATTRIBUTE(FLinearColor, Tint)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs)
	{
		Kind = InArgs._Kind;
		Tint = InArgs._Tint;
	}

	virtual FVector2D ComputeDesiredSize(float) const override { return FVector2D(18.0f, 18.0f); }

	virtual int32 OnPaint(
		const FPaintArgs& Args, const FGeometry& Geo, const FSlateRect& Cull,
		FSlateWindowElementList& Out, int32 LayerId, const FWidgetStyle&, bool) const override
	{
		const FLinearColor C = Tint.Get(VuxCarbon::Ivory1);
		auto Line = [&](const TArray<FVector2D>& Pts, float W = 1.5f)
		{
			FSlateDrawElement::MakeLines(Out, LayerId, Geo.ToPaintGeometry(), Pts, ESlateDrawEffect::None, C, true, W);
		};

		if (Kind == TEXT("2d"))
		{
			Line({ {2,2}, {16,2}, {16,16}, {2,16}, {2,2} });
			Line({ {9,2}, {9,16} }, 1.1f);
			Line({ {2,9}, {16,9} }, 1.1f);
		}
		else if (Kind == TEXT("3d"))
		{
			Line({ {9,1}, {16,5}, {16,13}, {9,17}, {2,13}, {2,5}, {9,1} });
			Line({ {2,5}, {9,9}, {16,5} }, 1.2f);
			Line({ {9,9}, {9,17} }, 1.2f);
		}
		else if (Kind == TEXT("xr"))
		{
			Line({ {2,6}, {9,4}, {16,6}, {16,13}, {9,11}, {2,13}, {2,6} });
			Line({ {7,8}, {11,8}, {11,10}, {7,10}, {7,8} }, 1.2f);
		}
		else if (Kind == TEXT("wire"))
		{
			Line({ {9,2}, {16,15}, {2,15}, {9,2} });
			Line({ {9,2}, {9,15} }, 1.1f);
			Line({ {5.5f,9}, {12.5f,9} }, 1.1f);
		}
		else if (Kind == TEXT("sim"))
		{
			Line({ {1,4}, {17,4}, {17,14}, {1,14}, {1,4} });
			Line({ {3,6}, {10,6}, {10,12}, {3,12}, {3,6} }, 1.2f);
			Line({ {13,8}, {15,8}, {15,10}, {13,10}, {13,8} }, 1.5f);
		}
		return LayerId + 1;
	}

private:
	FString Kind;
	TAttribute<FLinearColor> Tint;
};

// ============================================================================
// Live Procedural Visual Thumbnail Widget for EVERY Bottom Foundry Card!
// ============================================================================

class SVuxFoundryThumb : public SLeafWidget
{
public:
	SLATE_BEGIN_ARGS(SVuxFoundryThumb) {}
		SLATE_ARGUMENT(FString, Kind)
		SLATE_ARGUMENT(FString, SpecId)
		SLATE_ARGUMENT(FString, MeshId)
		SLATE_ARGUMENT(FLinearColor, Primary)
		SLATE_ARGUMENT(FLinearColor, Accent)
		SLATE_ARGUMENT(FLinearColor, Surface)
		SLATE_ARGUMENT(FLinearColor, Bg)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs)
	{
		Kind = InArgs._Kind;
		SpecId = InArgs._SpecId;
		MeshId = InArgs._MeshId;
		Primary = InArgs._Primary;
		Accent = InArgs._Accent;
		Surface = InArgs._Surface;
		Bg = InArgs._Bg;
	}

	virtual FVector2D ComputeDesiredSize(float) const override { return FVector2D(214.0f, 70.0f); }

	virtual int32 OnPaint(
		const FPaintArgs& Args, const FGeometry& Geo, const FSlateRect& Cull,
		FSlateWindowElementList& Out, int32 LayerId, const FWidgetStyle&, bool) const override
	{
		const FSlateBrush* W = FCoreStyle::Get().GetBrush("WhiteBrush");
		const FVector2D Sz = Geo.GetLocalSize();
		auto Box = [&](float x, float y, float w, float h, const FLinearColor& Col)
		{
			FSlateDrawElement::MakeBox(Out, LayerId, Geo.ToPaintGeometry(FVector2D(w, h), FSlateLayoutTransform(FVector2D(x, y))), W, ESlateDrawEffect::None, Col);
		};
		auto Poly = [&](const TArray<FVector2D>& Pts, const FLinearColor& Col, float Thick = 1.6f)
		{
			FSlateDrawElement::MakeLines(Out, LayerId + 1, Geo.ToPaintGeometry(), Pts, ESlateDrawEffect::None, Col, true, Thick);
		};
		auto Ring = [&](float cx, float cy, float r, const FLinearColor& Col, float Thick = 4.0f)
		{
			TArray<FVector2D> Pts;
			for (int32 i = 0; i <= 24; ++i)
			{
				const float a = (static_cast<float>(i) / 24.0f) * UE_TWO_PI;
				Pts.Add(FVector2D(cx + FMath::Cos(a) * r, cy + FMath::Sin(a) * r));
			}
			Poly(Pts, Col, Thick);
		};

		// Subtle obsidian well backdrop
		Box(0, 0, Sz.X, Sz.Y, VuxCarbon::Obs0);

		if (Kind == TEXT("theme"))
		{
			// 4-Band OKLCH Spectrum Swatch Preview
			Box(0, 0, Sz.X, Sz.Y, Bg);
			const float Pad = 10.0f;
			const float SwW = (Sz.X - Pad * 5.0f) / 4.0f;
			const float SwH = Sz.Y - 22.0f;
			Box(Pad, 11, SwW, SwH, Surface);
			Box(Pad * 2 + SwW, 11, SwW, SwH, Primary);
			Box(Pad * 3 + SwW * 2, 11, SwW, SwH, Accent);
			Box(Pad * 4 + SwW * 3, 11, SwW, SwH, VuxCarbon::Ivory0);
			return LayerId + 2;
		}

		if (Kind == TEXT("artcraft_mesh") || Kind == TEXT("artcraft_shader"))
		{
			// Shaded Isometric CAD / Torus / Flipper / PBR Sphere Preview
			if (MeshId.Contains(TEXT("flipper")))
			{
				Box(20, 8, Sz.X - 40, Sz.Y - 16, VuxCarbon::PolyShell);
				Box(30, 15, 92, Sz.Y - 30, VuxCarbon::Obs0);
				Box(34, 19, 84, Sz.Y - 38, VuxCarbon::SRGB(255, 140, 0));
				Box(40, 24, 72, 7, VuxCarbon::Obs0);
				Box(40, 35, 62, 5, VuxCarbon::Obs0);
				Ring(Sz.X - 52, Sz.Y * 0.5f, 15.0f, VuxCarbon::PolyEdge, 2.5f);
				Box(Sz.X - 57, Sz.Y * 0.5f - 5.0f, 10, 10, VuxCarbon::Vermilion);
			}
			else if (MeshId.Contains(TEXT("torus")) || MeshId.Contains(TEXT("knob")) || MeshId.Contains(TEXT("pedestal")))
			{
				Ring(Sz.X * 0.5f, Sz.Y * 0.5f, 22.0f, VuxCarbon::Copper, 6.0f);
				Ring(Sz.X * 0.5f, Sz.Y * 0.5f, 15.0f, VuxCarbon::Vermilion, 1.5f);
				Box(Sz.X * 0.5f - 3.0f, 8.0f, 6.0f, 6.0f, VuxCarbon::Vermilion);
			}
			else if (Kind == TEXT("artcraft_shader"))
			{
				// Layered radial PBR material disc preview
				Ring(Sz.X * 0.5f, Sz.Y * 0.5f, 22.0f, Primary, 9.0f);
				Ring(Sz.X * 0.5f, Sz.Y * 0.5f, 12.0f, Accent, 6.0f);
				Box(Sz.X * 0.5f - 6.0f, Sz.Y * 0.5f - 10.0f, 7.0f, 7.0f, VuxCarbon::Cream);
			}
			else
			{
				// Isometric 3D SolidCraft CAD Extruded Slab
				const float cx = Sz.X * 0.5f;
				const float cy = Sz.Y * 0.5f;
				Box(cx - 44, cy - 14, 88, 22, VuxCarbon::CopperDim);
				Box(cx - 48, cy - 20, 88, 22, Primary);
				Poly({ {cx - 48, cy - 20}, {cx + 40, cy - 20}, {cx + 40, cy + 2}, {cx - 48, cy + 2}, {cx - 48, cy - 20} }, VuxCarbon::Ivory0, 1.4f);
				Poly({ {cx - 48, cy + 2}, {cx - 44, cy + 8}, {cx + 44, cy + 8}, {cx + 44, cy - 14}, {cx + 40, cy - 20} }, VuxCarbon::Copper, 1.4f);
			}
			return LayerId + 2;
		}

		// Template / Atomic / Artifact Spec-Specific Miniature Composition!
		if (SpecId.Contains(TEXT("flipper")))
		{
			Box(18, 8, Sz.X - 36, Sz.Y - 16, VuxCarbon::PolyShell);
			Box(26, 14, 96, Sz.Y - 28, VuxCarbon::Obs0);
			Box(30, 18, 88, Sz.Y - 36, VuxCarbon::SRGB(255, 140, 0));
			Box(35, 23, 76, 7, VuxCarbon::Obs0);
			Box(35, 34, 70, 5, VuxCarbon::Obs0);
			Ring(Sz.X - 50, Sz.Y * 0.5f, 14.0f, VuxCarbon::PolyEdge, 2.2f);
			Box(Sz.X - 54, Sz.Y * 0.5f - 4.0f, 8, 8, VuxCarbon::Vermilion);
		}
		else if (SpecId.Contains(TEXT("lcars")))
		{
			// Iconic LCARS Swept Elbow + Side Pills + Tactical Torus
			Box(12, 9, Sz.X - 24, 12, VuxCarbon::Copper);
			Box(12, 9, 28, 30, VuxCarbon::Copper);
			Box(12, 42, 28, 9, VuxCarbon::SRGB(196, 146, 232));
			Box(12, 54, 28, 9, VuxCarbon::Vermilion);
			Ring(Sz.X * 0.58f, 44.0f, 15.0f, VuxCarbon::Copper, 4.5f);
			Box(Sz.X - 42, 9, 30, 12, VuxCarbon::SRGB(196, 146, 232));
		}
		else if (SpecId.Contains(TEXT("openxr")) || SpecId.Contains(TEXT("visionos")))
		{
			// Curved 3-Panel Spatial XR Command Deck
			Box(14, 14, 52, 42, VuxCarbon::SRGB(34, 48, 62));
			Poly({ {14,14}, {66,18}, {66,52}, {14,56}, {14,14} }, VuxCarbon::Vermilion, 1.4f);
			Box(Sz.X - 66, 14, 52, 42, VuxCarbon::SRGB(34, 48, 62));
			Poly({ {Sz.X - 66,18}, {Sz.X - 14,14}, {Sz.X - 14,56}, {Sz.X - 66,52}, {Sz.X - 66,18} }, VuxCarbon::Steel, 1.4f);
			Ring(Sz.X * 0.5f, 32.0f, 15.0f, VuxCarbon::Copper, 4.0f);
			Box(Sz.X * 0.5f - 34, 55, 68, 7, VuxCarbon::Vermilion);
		}
		else if (SpecId.Contains(TEXT("vux-linux")))
		{
			// VectorUX OS Linux /dev/fb0 Dual-Pane Compositor + Dock
			Box(10, 7, Sz.X - 20, 9, VuxCarbon::Obs3);
			Box(Sz.X - 48, 9, 34, 5, VuxCarbon::Jade);
			Box(10, 20, 92, 34, VuxCarbon::Obs2);
			Box(14, 24, 54, 5, VuxCarbon::Jade);
			Box(108, 20, 96, 34, VuxCarbon::Obs2);
			Box(112, 24, 54, 5, VuxCarbon::Copper);
			Box(60, 58, 94, 7, VuxCarbon::Obs3);
			Box(68, 59, 20, 5, VuxCarbon::Vermilion);
			Box(96, 59, 20, 5, VuxCarbon::Copper);
			Box(124, 59, 20, 5, VuxCarbon::Jade);
		}
		else if (SpecId.Contains(TEXT("android")) || SpecId.Contains(TEXT("ios")))
		{
			// Handheld Mobile Frame + Dynamic Island + Cards + FAB
			const float cx = Sz.X * 0.5f;
			Box(cx - 24, 5, 48, 60, VuxCarbon::Obs3);
			Poly({ {cx - 24, 5}, {cx + 24, 5}, {cx + 24, 65}, {cx - 24, 65}, {cx - 24, 5} }, Primary, 1.4f);
			Box(cx - 10, 8, 20, 4, VuxCarbon::Obs0);
			Box(cx - 18, 17, 36, 16, Primary);
			Box(cx - 18, 37, 36, 11, VuxCarbon::Obs2);
			Box(cx + 6, 51, 12, 9, Accent);
		}
		else if (SpecId.Contains(TEXT("watch")) || SpecId.Contains(TEXT("automotive")) || SpecId.Contains(TEXT("aviation")))
		{
			// Circular Instrument Gauge / Watch Complication
			Ring(Sz.X * 0.5f, Sz.Y * 0.5f, 24.0f, VuxCarbon::Obs4, 3.0f);
			Ring(Sz.X * 0.5f, Sz.Y * 0.5f, 16.0f, Primary, 5.0f);
			Box(Sz.X * 0.5f - 10, Sz.Y * 0.5f - 3, 20, 6, Accent);
		}
		else
		{
			// Desktop / Web / Windows / macOS / SCADA Multi-Panel Studio Layout
			Box(10, 8, Sz.X - 20, 10, VuxCarbon::Obs3);
			Box(10, 22, 42, 40, VuxCarbon::Obs2);
			Box(14, 27, 34, 7, Primary);
			Box(58, 22, 96, 40, VuxCarbon::Obs2);
			Poly({ {58,22}, {154,22}, {154,62}, {58,62}, {58,22} }, Primary, 1.2f);
			Box(160, 22, 44, 40, VuxCarbon::Obs2);
			Box(164, 27, 36, 8, Accent);
		}

		return LayerId + 2;
	}

private:
	FString Kind, SpecId, MeshId;
	FLinearColor Primary, Accent, Surface, Bg;
};

// ============================================================================
// Draggable Visual Foundry Card (Bottom Horizontal 14-Spec & ArtCraft Shelf)
// ============================================================================

class SVuxFoundryCard : public SCompoundWidget
{
public:
	DECLARE_DELEGATE(FOnQuickInsert);

	SLATE_BEGIN_ARGS(SVuxFoundryCard) {}
		SLATE_ARGUMENT(FString, Kind)
		SLATE_ARGUMENT(FString, ItemId)
		SLATE_ARGUMENT(FString, Title)
		SLATE_ARGUMENT(FString, Subtitle)
		SLATE_ARGUMENT(FString, Badge)
		SLATE_ARGUMENT(FString, SpecId)
		SLATE_ARGUMENT(FString, MeshId)
		SLATE_ARGUMENT(FString, ShaderId)
		SLATE_ARGUMENT(FLinearColor, PrimaryColor)
		SLATE_ARGUMENT(FLinearColor, AccentColor)
		SLATE_ARGUMENT(FLinearColor, SurfaceColor)
		SLATE_ARGUMENT(FLinearColor, BgColor)
		SLATE_EVENT(FOnQuickInsert, OnQuickInsert)
	SLATE_END_ARGS()

	void Construct(const FArguments& InArgs)
	{
		Kind = InArgs._Kind;
		ItemId = InArgs._ItemId;
		Title = InArgs._Title;
		Badge = InArgs._Badge;
		MeshId = InArgs._MeshId;
		ShaderId = InArgs._ShaderId;
		OnQuickInsert = InArgs._OnQuickInsert;

		ChildSlot
		[
			SNew(SBox).WidthOverride(234.0f).HeightOverride(140.0f)
			[
				SNew(SBorder)
				.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
				.BorderBackgroundColor(VuxCarbon::BorderSoft)
				.Padding(FMargin(1.0f))
				[
					SNew(SBorder)
					.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
					.BorderBackgroundColor(VuxCarbon::Obs2)
					.Padding(FMargin(8.0f, 7.0f))
					[
						SNew(SVerticalBox)
						// Live Visual SVG-Style Miniature Preview!
						+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 0.0f, 0.0f, 7.0f)
						[
							SNew(SBorder)
							.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
							.BorderBackgroundColor(VuxCarbon::BorderSoft)
							.Padding(FMargin(1.0f))
							[
								SNew(SVuxFoundryThumb)
								.Kind(Kind)
								.SpecId(InArgs._SpecId)
								.MeshId(MeshId)
								.Primary(InArgs._PrimaryColor)
								.Accent(InArgs._AccentColor)
								.Surface(InArgs._SurfaceColor)
								.Bg(InArgs._BgColor)
							]
						]
						// Card Title
						+ SVerticalBox::Slot().AutoHeight()
						[
							SNew(STextBlock)
							.Text(FText::FromString(Title))
							.Font(FCoreStyle::GetDefaultFontStyle("Bold", 9))
							.ColorAndOpacity(VuxCarbon::Ivory0)
						]
						+ SVerticalBox::Slot().FillHeight(1.0f) [ SNew(SSpacer) ]
						// Spec Pill + Drag Affordance
						+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 4.0f, 0.0f, 0.0f)
						[
							SNew(SHorizontalBox)
							+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
							[
								SNew(SBorder)
								.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
								.BorderBackgroundColor(VuxCarbon::CopperDim)
								.Padding(FMargin(6.0f, 2.0f))
								[
									SNew(STextBlock)
									.Text(FText::FromString(Badge))
									.Font(FCoreStyle::GetDefaultFontStyle("Bold", 7))
									.ColorAndOpacity(VuxCarbon::Copper)
								]
							]
							+ SHorizontalBox::Slot().FillWidth(1.0f) [ SNew(SSpacer) ]
							+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
							[
								SNew(STextBlock)
								.Text(FText::FromString(TEXT("+ DROP")))
								.Font(FCoreStyle::GetDefaultFontStyle("Bold", 8))
								.ColorAndOpacity(VuxCarbon::Vermilion)
							]
						]
					]
				]
			]
		];
	}

	virtual FReply OnMouseButtonDown(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override
	{
		if (MouseEvent.GetEffectingButton() == EKeys::LeftMouseButton)
		{
			return FReply::Handled().DetectDrag(SharedThis(this), EKeys::LeftMouseButton);
		}
		return FReply::Unhandled();
	}

	virtual FReply OnMouseButtonUp(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override
	{
		if (MouseEvent.GetEffectingButton() == EKeys::LeftMouseButton && OnQuickInsert.IsBound())
		{
			OnQuickInsert.Execute();
			return FReply::Handled();
		}
		return FReply::Unhandled();
	}

	virtual FReply OnDragDetected(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent) override
	{
		return FReply::Handled().BeginDragDrop(
			FVuxLibraryDragDropOp::New(Kind, ItemId, Title, Badge, MeshId, ShaderId));
	}

private:
	FString Kind, ItemId, Title, Badge, MeshId, ShaderId;
	FOnQuickInsert OnQuickInsert;
};

// ============================================================================
// FVuxLibraryDragDropOp
// ============================================================================

TSharedRef<FVuxLibraryDragDropOp> FVuxLibraryDragDropOp::New(
	const FString& InKind,
	const FString& InId,
	const FString& InTitle,
	const FString& InSpec,
	const FString& InMesh,
	const FString& InShader)
{
	TSharedRef<FVuxLibraryDragDropOp> Op = MakeShared<FVuxLibraryDragDropOp>();
	Op->ItemKind = InKind;
	Op->ItemId = InId;
	Op->DisplayTitle = InTitle;
	Op->SpecBadge = InSpec;
	Op->ArtCraftMesh = InMesh;
	Op->ShaderPreset = InShader;
	Op->Construct();
	return Op;
}

TSharedPtr<SWidget> FVuxLibraryDragDropOp::GetDefaultDecorator() const
{
	return SNew(SBorder)
		.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
		.BorderBackgroundColor(VuxCarbon::Copper)
		.Padding(FMargin(1.5f))
		[
			SNew(SBorder)
			.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
			.BorderBackgroundColor(VuxCarbon::Obs1)
			.Padding(FMargin(10.0f, 6.0f))
			[
				SNew(SVerticalBox)
				+ SVerticalBox::Slot().AutoHeight()
				[
					SNew(STextBlock)
					.Text(FText::FromString(FString::Printf(TEXT("+ DROP: %s [%s]"), *DisplayTitle, *SpecBadge)))
					.Font(FCoreStyle::GetDefaultFontStyle("Bold", 10))
					.ColorAndOpacity(VuxCarbon::Ivory0)
				]
				+ SVerticalBox::Slot().AutoHeight()
				[
					SNew(STextBlock)
					.Text(FText::FromString(FString::Printf(TEXT("ArtCraft: %s · %s"), *ArtCraftMesh, *ShaderPreset)))
					.Font(FCoreStyle::GetDefaultFontStyle("Regular", 8))
					.ColorAndOpacity(VuxCarbon::Copper)
				]
			]
		];
}

// ============================================================================
// SVuxViewportSurface (Calibrated Optical Ruler + Carbon Drafting Stage + 3D Orbit)
// ============================================================================

void SVuxViewportSurface::Construct(const FArguments& InArgs)
{
	OnDropLibraryItem = InArgs._OnDropLibraryItem;
	OnSelectNode = InArgs._OnSelectNode;
	OnMoveOrResizeNode = InArgs._OnMoveOrResizeNode;
	OnOrbitCamera = InArgs._OnOrbitCamera;
	OnZoomCamera = InArgs._OnZoomCamera;
}

void SVuxViewportSurface::SetDocumentState(const FVuxSceneDocument* InDoc, EVuxViewportMode InMode)
{
	DocPtr = InDoc;
	Mode = InMode;
}

FVector2D SVuxViewportSurface::LocalToVuxCoords(const FGeometry& Geo, const FVector2D& LocalPos) const
{
	const FVector2D Size = Geo.GetLocalSize();
	// Reserve left floating dock (98px), right floating deck (318px), top ruler+command island (88px)
	const FVector2D Usable(FMath::Max(240.0f, Size.X - 428.0f), FMath::Max(180.0f, Size.Y - 116.0f));
	const float Scale = FMath::Max(4.0f, FMath::Min(Usable.X / 58.0f, Usable.Y / 36.0f));
	const FVector2D Center(104.0f + Usable.X * 0.5f, 92.0f + Usable.Y * 0.5f);
	const double Vx = (LocalPos.X - Center.X) / Scale;
	const double Vy = -(LocalPos.Y - Center.Y) / Scale;
	return FVector2D(Vx, Vy);
}

FVector2D SVuxViewportSurface::VuxToLocalCoords(const FGeometry& Geo, double VuxX, double VuxY) const
{
	const FVector2D Size = Geo.GetLocalSize();
	const FVector2D Usable(FMath::Max(240.0f, Size.X - 428.0f), FMath::Max(180.0f, Size.Y - 116.0f));
	const float Scale = FMath::Max(4.0f, FMath::Min(Usable.X / 58.0f, Usable.Y / 36.0f));
	const FVector2D Center(104.0f + Usable.X * 0.5f, 92.0f + Usable.Y * 0.5f);
	return FVector2D(Center.X + static_cast<float>(VuxX) * Scale, Center.Y - static_cast<float>(VuxY) * Scale);
}

bool SVuxViewportSurface::HitTestNode(const FGeometry& Geo, const FVector2D& LocalPos, int32& OutNodeId, bool& OutResizeCorner) const
{
	if (!DocPtr || Mode != EVuxViewportMode::Mode2DOrtho)
	{
		return false;
	}
	const FVector2D Size = Geo.GetLocalSize();
	const FVector2D Usable(FMath::Max(240.0f, Size.X - 428.0f), FMath::Max(180.0f, Size.Y - 116.0f));
	const float Scale = FMath::Max(4.0f, FMath::Min(Usable.X / 58.0f, Usable.Y / 36.0f));

	for (int32 i = DocPtr->Nodes.Num() - 1; i >= 0; --i)
	{
		const FVuxCanvasNode& N = DocPtr->Nodes[i];
		const FVector2D C = VuxToLocalCoords(Geo, N.X, N.Y);
		const float HalfW = static_cast<float>(N.W) * Scale * 0.5f;
		const float HalfH = static_cast<float>(N.H) * Scale * 0.5f;
		if (LocalPos.X >= C.X - HalfW && LocalPos.X <= C.X + HalfW &&
			LocalPos.Y >= C.Y - HalfH && LocalPos.Y <= C.Y + HalfH)
		{
			OutNodeId = N.Id;
			OutResizeCorner = (LocalPos.X >= C.X + HalfW - 14.0f && LocalPos.Y >= C.Y + HalfH - 14.0f);
			return true;
		}
	}
	return false;
}

int32 SVuxViewportSurface::OnPaint(
	const FPaintArgs& Args,
	const FGeometry& AllottedGeometry,
	const FSlateRect& MyCullingRect,
	FSlateWindowElementList& OutDrawElements,
	int32 LayerId,
	const FWidgetStyle& InWidgetStyle,
	bool bParentEnabled) const
{
	const FSlateBrush* WhiteBrush = FCoreStyle::Get().GetBrush("WhiteBrush");
	const FVector2D Size = AllottedGeometry.GetLocalSize();

	if (Mode == EVuxViewportMode::Mode2DOrtho && DocPtr)
	{
		// Deep smoked obsidian-carbon studio stage
		FSlateDrawElement::MakeBox(
			OutDrawElements, LayerId++,
			AllottedGeometry.ToPaintGeometry(),
			WhiteBrush, ESlateDrawEffect::None,
			VuxCarbon::Obs0);

		// Subtle warm copper-tinted optical studio drafting grid
		const FLinearColor StudioGrid = VuxCarbon::SRGB(44, 38, 32, 0.45f);
		for (float x = 96.0f; x < Size.X - 310.0f; x += 64.0f)
		{
			TArray<FVector2D> Pts = { FVector2D(x, 20.0f), FVector2D(x, Size.Y) };
			FSlateDrawElement::MakeLines(OutDrawElements, LayerId, AllottedGeometry.ToPaintGeometry(), Pts, ESlateDrawEffect::None, StudioGrid, true, 1.0f);
		}
		for (float y = 32.0f; y < Size.Y; y += 64.0f)
		{
			TArray<FVector2D> Pts = { FVector2D(0.0f, y), FVector2D(Size.X, y) };
			FSlateDrawElement::MakeLines(OutDrawElements, LayerId, AllottedGeometry.ToPaintGeometry(), Pts, ESlateDrawEffect::None, StudioGrid, true, 1.0f);
		}
		LayerId++;

		const FVector2D Usable(FMath::Max(240.0f, Size.X - 428.0f), FMath::Max(180.0f, Size.Y - 116.0f));
		const float Scale = FMath::Max(4.0f, FMath::Min(Usable.X / 58.0f, Usable.Y / 36.0f));
		const FVector2D TopLeft = VuxToLocalCoords(AllottedGeometry, -26.0, 16.0);
		const FVector2D ArtSize(52.0f * Scale, 32.0f * Scale);

		// Warm copper outer studio rim frame around the Artboard
		FSlateDrawElement::MakeBox(
			OutDrawElements, LayerId++,
			AllottedGeometry.ToPaintGeometry(ArtSize + FVector2D(4.0f, 4.0f), FSlateLayoutTransform(TopLeft - FVector2D(2.0f, 2.0f))),
			WhiteBrush, ESlateDrawEffect::None,
			VuxCarbon::SRGB(148, 98, 38));

		// Artboard interior canvas
		FSlateDrawElement::MakeBox(
			OutDrawElements, LayerId++,
			AllottedGeometry.ToPaintGeometry(ArtSize, FSlateLayoutTransform(TopLeft)),
			WhiteBrush, ESlateDrawEffect::None,
			DocPtr->Background.Linear);

		// Stage engineering header above Artboard
		FSlateDrawElement::MakeText(
			OutDrawElements, LayerId++,
			AllottedGeometry.ToPaintGeometry(FVector2D(ArtSize.X, 16.0f), FSlateLayoutTransform(TopLeft - FVector2D(0.0f, 18.0f))),
			TEXT("UNREAL ENGINE 5.8 STAGE  ·  Q16.16 DETERMINISTIC BSP  ·  0 B HARDWARE Z-BUFFER"),
			FCoreStyle::GetDefaultFontStyle("Bold", 8),
			ESlateDrawEffect::None, VuxCarbon::Copper);

		// Draw each VectorUX Node in strict BSP/depth order
		for (const FVuxCanvasNode& N : DocPtr->Nodes)
		{
			const FVector2D C = VuxToLocalCoords(AllottedGeometry, N.X, N.Y);
			const FVector2D BoxSz(static_cast<float>(N.W) * Scale, static_cast<float>(N.H) * Scale);
			const FVector2D BoxTL = C - BoxSz * 0.5f;
			const bool bSel = (N.Id == DocPtr->SelectedNodeId);

			// Fill box
			FSlateDrawElement::MakeBox(
				OutDrawElements, LayerId,
				AllottedGeometry.ToPaintGeometry(BoxSz, FSlateLayoutTransform(BoxTL)),
				WhiteBrush, ESlateDrawEffect::None, N.Fill.Linear);

			// Specular top-edge highlight line on every node
			TArray<FVector2D> TopRim = { BoxTL + FVector2D(1, 1), BoxTL + FVector2D(BoxSz.X - 1, 1) };
			FSlateDrawElement::MakeLines(
				OutDrawElements, LayerId + 1, AllottedGeometry.ToPaintGeometry(),
				TopRim, ESlateDrawEffect::None, FLinearColor(1.0f, 0.96f, 0.90f, 0.28f), true, 1.0f);

			// Draw concentric analytical ring if this node uses a Torus Dial primitive!
			if (N.ArtCraftMesh.Contains(TEXT("torus")))
			{
				const float R = FMath::Min(BoxSz.X, BoxSz.Y) * 0.34f;
				TArray<FVector2D> RingPts;
				for (int32 k = 0; k <= 32; ++k)
				{
					const float a = (static_cast<float>(k) / 32.0f) * UE_TWO_PI;
					RingPts.Add(C + FVector2D(FMath::Cos(a) * R, FMath::Sin(a) * R));
				}
				FSlateDrawElement::MakeLines(
					OutDrawElements, LayerId + 1, AllottedGeometry.ToPaintGeometry(),
					RingPts, ESlateDrawEffect::None, VuxCarbon::Copper, true, 5.5f);
			}

			// Border outline (glowing Vermilion when selected)
			TArray<FVector2D> RectPts = {
				BoxTL,
				BoxTL + FVector2D(BoxSz.X, 0.0f),
				BoxTL + BoxSz,
				BoxTL + FVector2D(0.0f, BoxSz.Y),
				BoxTL
			};
			FSlateDrawElement::MakeLines(
				OutDrawElements, LayerId + 1, AllottedGeometry.ToPaintGeometry(),
				RectPts, ESlateDrawEffect::None,
				bSel ? VuxCarbon::Vermilion : N.Stroke.Linear, true, bSel ? 2.6f : 1.25f);

			if (bSel)
			{
				const FVector2D HandlePos = BoxTL + BoxSz - FVector2D(9.0f, 9.0f);
				FSlateDrawElement::MakeBox(
					OutDrawElements, LayerId + 2,
					AllottedGeometry.ToPaintGeometry(FVector2D(9.0f, 9.0f), FSlateLayoutTransform(HandlePos)),
					WhiteBrush, ESlateDrawEffect::None, VuxCarbon::Vermilion);
			}

			// Primary label + Z-depth pill
			const FString DisplayTxt = N.Label.IsEmpty() ? N.Name : N.Label;
			FSlateDrawElement::MakeText(
				OutDrawElements, LayerId + 2,
				AllottedGeometry.ToPaintGeometry(BoxSz, FSlateLayoutTransform(BoxTL + FVector2D(8.0f, 6.0f))),
				DisplayTxt, FCoreStyle::GetDefaultFontStyle("Bold", 9),
				ESlateDrawEffect::None, N.TextColor.Linear);

			if (BoxSz.Y >= 34.0f)
			{
				const FLinearColor SubCol(
					N.TextColor.Linear.R * 0.78f,
					N.TextColor.Linear.G * 0.78f,
					N.TextColor.Linear.B * 0.78f,
					N.TextColor.Linear.A);
				FSlateDrawElement::MakeText(
					OutDrawElements, LayerId + 2,
					AllottedGeometry.ToPaintGeometry(BoxSz, FSlateLayoutTransform(BoxTL + FVector2D(8.0f, BoxSz.Y - 16.0f))),
					FString::Printf(TEXT("%s · Z+%.1f"), *N.ArtCraftMesh.Replace(TEXT("vux_prim_"), TEXT("")), N.ExtrudeDepth),
					FCoreStyle::GetDefaultFontStyle("Regular", 7),
					ESlateDrawEffect::None, SubCol);
			}
		}
		LayerId += 3;
	}
	else if (Mode != EVuxViewportMode::ModeHardwareSim)
	{
		// Transparent pass-through to live Unreal Engine 5.8 GPU 3D Viewport + sleek bottom-center telemetry capsule
		const FString ModeHint = (Mode == EVuxViewportMode::Mode3DSpatialXR)
			? TEXT("UE 5.8 CURVED SPATIAL XR  ·  RIGHT-DRAG ORBIT  ·  SCROLL ZOOM  ·  DRAG VISUAL CARDS UP TO DROP")
			: (Mode == EVuxViewportMode::ModeWireframeXRay)
				? TEXT("UE 5.8 ANALYTICAL WIREFRAME X-RAY (DIR-05)  ·  0 B Z-BUFFER  ·  RIGHT-DRAG ORBIT")
				: TEXT("UE 5.8 3D ARTCRAFT SOLIDCRAFT + PBR STAGE  ·  RIGHT-DRAG ORBIT  ·  SCROLL ZOOM");

		const float PillW = FMath::Max(320.0f, Size.X - 440.0f);
		FSlateDrawElement::MakeBox(
			OutDrawElements, LayerId++,
			AllottedGeometry.ToPaintGeometry(FVector2D(PillW, 26.0f), FSlateLayoutTransform(FVector2D(102.0f, Size.Y - 38.0f))),
			WhiteBrush, ESlateDrawEffect::None, VuxCarbon::GlassDock);

		FSlateDrawElement::MakeText(
			OutDrawElements, LayerId++,
			AllottedGeometry.ToPaintGeometry(FVector2D(PillW - 16.0f, 20.0f), FSlateLayoutTransform(FVector2D(112.0f, Size.Y - 33.0f))),
			ModeHint, FCoreStyle::GetDefaultFontStyle("Bold", 8),
			ESlateDrawEffect::None, VuxCarbon::Copper);
	}

	// Calibrated Precision Millimetre Optical Ruler across top edge (visible across ALL modes!)
	FSlateDrawElement::MakeBox(
		OutDrawElements, LayerId++,
		AllottedGeometry.ToPaintGeometry(FVector2D(Size.X, 18.0f), FSlateLayoutTransform(FVector2D(0.0f, 0.0f))),
		WhiteBrush, ESlateDrawEffect::None, VuxCarbon::SRGB(14, 12, 11, 0.94f));

	static const TCHAR* RulerTicks[] = { TEXT("-24.0"), TEXT("-16.0"), TEXT("-08.0"), TEXT("00.0"), TEXT("+08.0"), TEXT("+16.0"), TEXT("+24.0") };
	for (int32 i = 0; i < 7; ++i)
	{
		const float rx = 104.0f + static_cast<float>(i) * 140.0f;
		if (rx > Size.X - 60.0f) break;
		TArray<FVector2D> Tick = { FVector2D(rx, 11.0f), FVector2D(rx, 18.0f) };
		FSlateDrawElement::MakeLines(OutDrawElements, LayerId, AllottedGeometry.ToPaintGeometry(), Tick, ESlateDrawEffect::None, VuxCarbon::Copper, true, 1.2f);
		FSlateDrawElement::MakeText(
			OutDrawElements, LayerId,
			AllottedGeometry.ToPaintGeometry(FVector2D(44.0f, 14.0f), FSlateLayoutTransform(FVector2D(rx + 4.0f, 2.0f))),
			RulerTicks[i], FCoreStyle::GetDefaultFontStyle("Regular", 7),
			ESlateDrawEffect::None, VuxCarbon::Ivory2);
	}
	LayerId++;

	return SCompoundWidget::OnPaint(Args, AllottedGeometry, MyCullingRect, OutDrawElements, LayerId, InWidgetStyle, bParentEnabled);
}

FReply SVuxViewportSurface::OnDragOver(const FGeometry& MyGeometry, const FDragDropEvent& DragDropEvent)
{
	if (DragDropEvent.GetOperationAs<FVuxLibraryDragDropOp>().IsValid())
	{
		return FReply::Handled();
	}
	return FReply::Unhandled();
}

FReply SVuxViewportSurface::OnDrop(const FGeometry& MyGeometry, const FDragDropEvent& DragDropEvent)
{
	if (TSharedPtr<FVuxLibraryDragDropOp> Op = DragDropEvent.GetOperationAs<FVuxLibraryDragDropOp>())
	{
		const FVector2D LocalPos = MyGeometry.AbsoluteToLocal(DragDropEvent.GetScreenSpacePosition());
		const FVector2D VuxPos = LocalToVuxCoords(MyGeometry, LocalPos);
		if (OnDropLibraryItem.IsBound())
		{
			OnDropLibraryItem.Execute(*Op, VuxPos.X, VuxPos.Y);
		}
		return FReply::Handled();
	}
	return FReply::Unhandled();
}

FReply SVuxViewportSurface::OnMouseButtonDown(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	const FVector2D LocalPos = MyGeometry.AbsoluteToLocal(MouseEvent.GetScreenSpacePosition());
	if (MouseEvent.GetEffectingButton() == EKeys::RightMouseButton)
	{
		bOrbiting3D = true;
		LastOrbitPos = LocalPos;
		return FReply::Handled().CaptureMouse(SharedThis(this));
	}

	if (MouseEvent.GetEffectingButton() == EKeys::LeftMouseButton && Mode == EVuxViewportMode::Mode2DOrtho && DocPtr)
	{
		int32 HitId = -1;
		bool bCorner = false;
		if (HitTestNode(MyGeometry, LocalPos, HitId, bCorner))
		{
			if (OnSelectNode.IsBound())
			{
				OnSelectNode.Execute(HitId);
			}
			if (const FVuxCanvasNode* N = DocPtr->Nodes.FindByPredicate([&](const FVuxCanvasNode& X) { return X.Id == HitId; }))
			{
				DragNodeId = HitId;
				bDraggingNode = !bCorner;
				bResizingNode = bCorner;
				DragStartLocal = LocalPos;
				DragStartVuxPos = FVector2D(N->X, N->Y);
				DragStartVuxSize = FVector2D(N->W, N->H);
				return FReply::Handled().CaptureMouse(SharedThis(this));
			}
		}
	}
	return FReply::Unhandled();
}

FReply SVuxViewportSurface::OnMouseMove(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	const FVector2D LocalPos = MyGeometry.AbsoluteToLocal(MouseEvent.GetScreenSpacePosition());
	if (bOrbiting3D)
	{
		const FVector2D Delta = LocalPos - LastOrbitPos;
		LastOrbitPos = LocalPos;
		if (OnOrbitCamera.IsBound())
		{
			OnOrbitCamera.Execute(Delta.X * 0.35f, Delta.Y * 0.35f);
		}
		return FReply::Handled();
	}

	if ((bDraggingNode || bResizingNode) && DragNodeId >= 0)
	{
		const FVector2D StartVux = LocalToVuxCoords(MyGeometry, DragStartLocal);
		const FVector2D CurVux = LocalToVuxCoords(MyGeometry, LocalPos);
		const FVector2D Delta = CurVux - StartVux;
		FVector2D NewPos = DragStartVuxPos;
		FVector2D NewSize = DragStartVuxSize;
		if (bDraggingNode)
		{
			NewPos.X = FMath::RoundToDouble((DragStartVuxPos.X + Delta.X) * 2.0) * 0.5;
			NewPos.Y = FMath::RoundToDouble((DragStartVuxPos.Y + Delta.Y) * 2.0) * 0.5;
		}
		else if (bResizingNode)
		{
			NewSize.X = FMath::Clamp(DragStartVuxSize.X + Delta.X * 2.0, 4.0, 56.0);
			NewSize.Y = FMath::Clamp(DragStartVuxSize.Y - Delta.Y * 2.0, 2.5, 34.0);
		}
		if (OnMoveOrResizeNode.IsBound())
		{
			OnMoveOrResizeNode.Execute(DragNodeId, NewPos, NewSize);
		}
		return FReply::Handled();
	}
	return FReply::Unhandled();
}

FReply SVuxViewportSurface::OnMouseButtonUp(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	if (bDraggingNode || bResizingNode || bOrbiting3D)
	{
		bDraggingNode = false;
		bResizingNode = false;
		bOrbiting3D = false;
		DragNodeId = -1;
		return FReply::Handled().ReleaseMouseCapture();
	}
	return FReply::Unhandled();
}

FReply SVuxViewportSurface::OnMouseWheel(const FGeometry& MyGeometry, const FPointerEvent& MouseEvent)
{
	if (Mode != EVuxViewportMode::Mode2DOrtho && OnZoomCamera.IsBound())
	{
		OnZoomCamera.Execute(-MouseEvent.GetWheelDelta() * 28.0f);
		return FReply::Handled();
	}
	return FReply::Unhandled();
}

// ============================================================================
// SVuxStudioRoot (Approved Carbon-Titanium & Molten-Copper UE 5.8 Studio)
//   Top (Fill): Full-Bleed Optical Stage + Floating Left Glass Tool Dock +
//               Floating Top Command Capsule + Floating Right Material & SoR Deck +
//               Sculpted Multi-Hardware Simulator Bench
//   Bottom (212px): Horizontal Visual Foundry Shelf with Live Miniature Thumbnails
// ============================================================================

void SVuxStudioRoot::Construct(const FArguments& InArgs)
{
	StageActor = InArgs._StageActor;

	FString LoadErr;
	if (!FVuxCatalogLoader::LoadCatalog(Catalog, LoadErr))
	{
		StatusBanner = FString::Printf(TEXT("Catalog Warning: %s"), *LoadErr);
	}

	SimTextureBrush.DrawAs = ESlateBrushDrawType::Image;
	SimTextureBrush.ImageSize = FVector2D(512.0f, 256.0f);

	TWeakPtr<SVuxStudioRoot> WeakSelf = StaticCastSharedRef<SVuxStudioRoot>(AsShared());

	auto MakeDockModeBtn = [&](const FString& IconKind, const FString& SubLabel, EVuxViewportMode TargetMode) -> TSharedRef<SWidget>
	{
		return SNew(SButton)
			.ButtonStyle(FCoreStyle::Get(), "NoBorder")
			.ContentPadding(0.0f)
			.OnClicked_Lambda([WeakSelf, TargetMode]()
			{
				if (TSharedPtr<SVuxStudioRoot> P = WeakSelf.Pin())
				{
					P->SetViewportMode(TargetMode);
				}
				return FReply::Handled();
			})
			[
				SNew(SHorizontalBox)
				// Glowing 3px Copper Left Active Indicator Bar
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0.0f, 0.0f, 3.0f, 0.0f)
				[
					SNew(SBox).WidthOverride(3.0f).HeightOverride(20.0f)
					[
						SNew(SBorder)
						.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
						.BorderBackgroundColor_Lambda([WeakSelf, TargetMode]()
						{
							TSharedPtr<SVuxStudioRoot> P = WeakSelf.Pin();
							if (!P.IsValid() || P->ActiveMode != TargetMode) return FLinearColor(0, 0, 0, 0);
							return (TargetMode == EVuxViewportMode::ModeHardwareSim) ? VuxCarbon::Vermilion : VuxCarbon::Copper;
						})
					]
				]
				+ SHorizontalBox::Slot().AutoWidth()
				[
					SNew(SBox).WidthOverride(48.0f).HeightOverride(44.0f)
					[
						SNew(SBorder)
						.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
						.BorderBackgroundColor_Lambda([WeakSelf, TargetMode]()
						{
							TSharedPtr<SVuxStudioRoot> P = WeakSelf.Pin();
							if (P.IsValid() && P->ActiveMode == TargetMode)
							{
								return (TargetMode == EVuxViewportMode::ModeHardwareSim) ? VuxCarbon::Vermilion : VuxCarbon::Copper;
							}
							return VuxCarbon::BorderSoft;
						})
						.Padding(FMargin(1.0f))
						[
							SNew(SBorder)
							.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
							.BorderBackgroundColor_Lambda([WeakSelf, TargetMode]()
							{
								TSharedPtr<SVuxStudioRoot> P = WeakSelf.Pin();
								if (P.IsValid() && P->ActiveMode == TargetMode)
								{
									return (TargetMode == EVuxViewportMode::ModeHardwareSim) ? VuxCarbon::Vermilion : VuxCarbon::CopperDim;
								}
								return VuxCarbon::Obs2;
							})
							.HAlign(HAlign_Center)
							.VAlign(VAlign_Center)
							[
								SNew(SVerticalBox)
								+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 0.0f, 0.0f, 2.0f)
								[
									SNew(SVuxDockGlyph)
									.Kind(IconKind)
									.Tint_Lambda([WeakSelf, TargetMode]()
									{
										TSharedPtr<SVuxStudioRoot> P = WeakSelf.Pin();
										if (P.IsValid() && P->ActiveMode == TargetMode)
										{
											return (TargetMode == EVuxViewportMode::ModeHardwareSim) ? VuxCarbon::Cream : VuxCarbon::Copper;
										}
										return VuxCarbon::Ivory1;
									})
								]
								+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center)
								[
									SNew(STextBlock)
									.Text(FText::FromString(SubLabel))
									.Font(FCoreStyle::GetDefaultFontStyle("Bold", 7))
									.ColorAndOpacity_Lambda([WeakSelf, TargetMode]()
									{
										TSharedPtr<SVuxStudioRoot> P = WeakSelf.Pin();
										if (P.IsValid() && P->ActiveMode == TargetMode)
										{
											return FSlateColor((TargetMode == EVuxViewportMode::ModeHardwareSim) ? VuxCarbon::Cream : VuxCarbon::Copper);
										}
										return FSlateColor(VuxCarbon::Ivory2);
									})
								]
							]
						]
					]
				]
			];
	};

	auto MakeDockUtilBtn = [&](const FString& Label, FOnClicked OnClick) -> TSharedRef<SWidget>
	{
		return SNew(SBox).WidthOverride(48.0f).HeightOverride(28.0f)
		[
			VuxCarbon::MakeStudioBtn(Label, VuxCarbon::Obs2, VuxCarbon::Ivory1, VuxCarbon::BorderSoft, 7, FMargin(2.0f), OnClick)
		];
	};

	auto MakeShelfTabBtn = [&](const FString& Label, EVuxLibraryTab Tab) -> TSharedRef<SWidget>
	{
		return SNew(SButton)
			.ButtonStyle(FCoreStyle::Get(), "NoBorder")
			.ContentPadding(0.0f)
			.OnClicked_Lambda([WeakSelf, Tab]()
			{
				if (TSharedPtr<SVuxStudioRoot> P = WeakSelf.Pin())
				{
					P->ActiveTab = Tab;
					P->RebuildLibraryList();
				}
				return FReply::Handled();
			})
			[
				SNew(SBorder)
				.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
				.BorderBackgroundColor_Lambda([WeakSelf, Tab]() { auto P = WeakSelf.Pin(); return (P.IsValid() && P->ActiveTab == Tab) ? VuxCarbon::Copper : VuxCarbon::BorderSoft; })
				.Padding(FMargin(1.0f))
				[
					SNew(SBorder)
					.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
					.BorderBackgroundColor_Lambda([WeakSelf, Tab]() { auto P = WeakSelf.Pin(); return (P.IsValid() && P->ActiveTab == Tab) ? VuxCarbon::CopperDim : VuxCarbon::Obs2; })
					.Padding(FMargin(11.0f, 5.0f))
					[
						SNew(STextBlock)
						.Text(FText::FromString(Label))
						.Font(FCoreStyle::GetDefaultFontStyle("Bold", 8))
						.ColorAndOpacity_Lambda([WeakSelf, Tab]() { auto P = WeakSelf.Pin(); return FSlateColor((P.IsValid() && P->ActiveTab == Tab) ? VuxCarbon::Copper : VuxCarbon::Ivory2); })
					]
				]
			];
	};

	ChildSlot
	[
		SNew(SVerticalBox)

		// ==================== 1. UPPER FULL-BLEED SPATIAL STAGE + FLOATING GLASS DOCKS ====================
		+ SVerticalBox::Slot().FillHeight(1.0f)
		[
			SNew(SOverlay)

			// Layer 0: Full-Bleed Calibrated Optical Stage (2D Drafting / Live UE 5.8 3D GPU Pass-Through)
			+ SOverlay::Slot()
			[
				SAssignNew(ViewportSurface, SVuxViewportSurface)
				.OnDropLibraryItem_Lambda([WeakSelf](const FVuxLibraryDragDropOp& Op, double X, double Y)
				{
					if (auto P = WeakSelf.Pin()) P->DropItemAt(Op.ItemKind, Op.ItemId, X, Y);
				})
				.OnSelectNode_Lambda([WeakSelf](int32 NodeId)
				{
					if (auto P = WeakSelf.Pin())
					{
						P->Document.SelectedNodeId = NodeId;
						P->SyncAllViews();
					}
				})
				.OnMoveOrResizeNode_Lambda([WeakSelf](int32 NodeId, FVector2D NewXY, FVector2D NewWH)
				{
					if (auto P = WeakSelf.Pin())
					{
						if (FVuxCanvasNode* N = P->Document.Nodes.FindByPredicate([&](const FVuxCanvasNode& X) { return X.Id == NodeId; }))
						{
							N->X = NewXY.X;
							N->Y = NewXY.Y;
							N->W = NewWH.X;
							N->H = NewWH.Y;
							P->SyncAllViews();
						}
					}
				})
				.OnOrbitCamera_Lambda([WeakSelf](float DYaw, float DPitch)
				{
					if (auto P = WeakSelf.Pin(); P.IsValid() && P->StageActor.IsValid()) P->StageActor->AddCameraOrbit(DYaw, DPitch);
				})
				.OnZoomCamera_Lambda([WeakSelf](float DZoom)
				{
					if (auto P = WeakSelf.Pin(); P.IsValid() && P->StageActor.IsValid()) P->StageActor->AddCameraZoom(DZoom);
				})
			]

			// Layer 1: Sculpted Multi-Hardware Simulator Bench (Smoked Glass Scrim over 3D Chassis)
			+ SOverlay::Slot().Padding(FMargin(96.0f, 82.0f, 322.0f, 14.0f))
			[
				SNew(SBorder)
				.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
				.BorderBackgroundColor(VuxCarbon::SRGB(14, 12, 10, 0.86f))
				.HAlign(HAlign_Center)
				.VAlign(VAlign_Center)
				.Visibility_Lambda([WeakSelf]()
				{
					auto P = WeakSelf.Pin();
					return (P.IsValid() && P->ActiveMode == EVuxViewportMode::ModeHardwareSim && !P->bSimShow3DChassis)
						? EVisibility::Visible
						: EVisibility::Collapsed;
				})
				[
					SAssignNew(SimOverlayBox, SVerticalBox)
				]
			]

			// Layer 2: Detached Floating Left Optical Tool Dock
			+ SOverlay::Slot().HAlign(HAlign_Left).VAlign(VAlign_Fill).Padding(FMargin(14.0f, 28.0f, 0.0f, 14.0f))
			[
				SNew(SBox).WidthOverride(70.0f)
				[
					SNew(SBorder)
					.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
					.BorderBackgroundColor(VuxCarbon::BorderHi)
					.Padding(FMargin(1.0f))
					[
						SNew(SBorder)
						.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
						.BorderBackgroundColor(VuxCarbon::GlassDock)
						.Padding(FMargin(6.0f, 10.0f))
						[
							SNew(SVerticalBox)
							// Aerospace Vermilion Brand Emblem
							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 0.0f, 0.0f, 10.0f)
							[
								SNew(SBox).WidthOverride(48.0f).HeightOverride(44.0f)
								[
									SNew(SBorder)
									.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
									.BorderBackgroundColor(VuxCarbon::Vermilion)
									.HAlign(HAlign_Center)
									.VAlign(VAlign_Center)
									[
										SNew(SVerticalBox)
										+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center)
										[
											SNew(STextBlock).Text(FText::FromString(TEXT("VUX"))).Font(FCoreStyle::GetDefaultFontStyle("Bold", 11)).ColorAndOpacity(VuxCarbon::Cream)
										]
										+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center)
										[
											SNew(STextBlock).Text(FText::FromString(TEXT("UE5.8"))).Font(FCoreStyle::GetDefaultFontStyle("Bold", 7)).ColorAndOpacity(VuxCarbon::Cream)
										]
									]
								]
							]
							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 3.0f) [ MakeDockModeBtn(TEXT("2d"), TEXT("2D"), EVuxViewportMode::Mode2DOrtho) ]
							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 3.0f) [ MakeDockModeBtn(TEXT("3d"), TEXT("3D PBR"), EVuxViewportMode::Mode3DPerspective) ]
							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 3.0f) [ MakeDockModeBtn(TEXT("xr"), TEXT("XR ARC"), EVuxViewportMode::Mode3DSpatialXR) ]
							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 3.0f) [ MakeDockModeBtn(TEXT("wire"), TEXT("X-RAY"), EVuxViewportMode::ModeWireframeXRay) ]
							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 3.0f) [ MakeDockModeBtn(TEXT("sim"), TEXT("HW SIM"), EVuxViewportMode::ModeHardwareSim) ]

							+ SVerticalBox::Slot().AutoHeight().Padding(6.0f, 8.0f)
							[
								SNew(SBox).HeightOverride(1.0f) [ SNew(SBorder).BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush")).BorderBackgroundColor(VuxCarbon::BorderSoft) ]
							]

							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 2.0f) [ MakeDockUtilBtn(TEXT("UNDO"), FOnClicked::CreateLambda([WeakSelf]() { if (auto P = WeakSelf.Pin()) P->Undo(); return FReply::Handled(); })) ]
							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 2.0f) [ MakeDockUtilBtn(TEXT("REDO"), FOnClicked::CreateLambda([WeakSelf]() { if (auto P = WeakSelf.Pin()) P->Redo(); return FReply::Handled(); })) ]
							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 2.0f) [ MakeDockUtilBtn(TEXT("THEME"), FOnClicked::CreateSP(this, &SVuxStudioRoot::OnCycleThemeClicked)) ]
							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 2.0f) [ MakeDockUtilBtn(TEXT("TARGET"), FOnClicked::CreateSP(this, &SVuxStudioRoot::OnCycleHardwareClicked)) ]

							+ SVerticalBox::Slot().FillHeight(1.0f) [ SNew(SSpacer) ]

							// Glowing Jade 0B Z-Buffer Live Beacon
							+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center)
							[
								SNew(SBorder)
								.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
								.BorderBackgroundColor(VuxCarbon::Jade)
								.Padding(FMargin(1.0f))
								[
									SNew(SBorder)
									.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
									.BorderBackgroundColor(VuxCarbon::JadeDim)
									.Padding(FMargin(6.0f, 4.0f))
									[
										SNew(STextBlock)
										.Text(FText::FromString(TEXT("0B Z")))
										.Font(FCoreStyle::GetDefaultFontStyle("Bold", 8))
										.ColorAndOpacity(VuxCarbon::Jade)
									]
								]
							]
						]
					]
				]
			]

			// Layer 3: Floating Top Command Capsule
			+ SOverlay::Slot().HAlign(HAlign_Fill).VAlign(VAlign_Top).Padding(FMargin(98.0f, 28.0f, 326.0f, 0.0f))
			[
				SNew(SBorder)
				.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
				.BorderBackgroundColor(VuxCarbon::BorderHi)
				.Padding(FMargin(1.0f))
				[
					SNew(SBorder)
					.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
					.BorderBackgroundColor(VuxCarbon::GlassDock)
					.Padding(FMargin(12.0f, 8.0f))
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0.0f, 0.0f, 10.0f, 0.0f)
						[
							SNew(SBorder)
							.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
							.BorderBackgroundColor(VuxCarbon::Copper)
							.Padding(FMargin(1.0f))
							[
								SNew(SBorder)
								.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
								.BorderBackgroundColor(VuxCarbon::CopperDim)
								.Padding(FMargin(8.0f, 3.0f))
								[
									SNew(STextBlock)
									.Text(FText::FromString(TEXT("UE 5.8 · ARTCRAFT")))
									.Font(FCoreStyle::GetDefaultFontStyle("Bold", 8))
									.ColorAndOpacity(VuxCarbon::Copper)
								]
							]
						]
						+ SHorizontalBox::Slot().FillWidth(1.0f).VAlign(VAlign_Center)
						[
							SAssignNew(StageHeaderText, STextBlock)
							.Text(FText::FromString(TEXT("STUDIO STAGE READY")))
							.Font(FCoreStyle::GetDefaultFontStyle("Bold", 9))
							.ColorAndOpacity(VuxCarbon::Ivory0)
						]
						+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(4.0f, 0.0f)
						[
							VuxCarbon::MakeStudioBtn(TEXT("VERIFY .VUX"), VuxCarbon::JadeDim, VuxCarbon::Jade, VuxCarbon::Jade, 8, FMargin(9.0f, 4.0f),
								FOnClicked::CreateSP(this, &SVuxStudioRoot::OnValidateClicked))
						]
						+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(4.0f, 0.0f)
						[
							VuxCarbon::MakeStudioBtn(TEXT("FLIPPER .C"), VuxCarbon::Copper, VuxCarbon::Obs0, VuxCarbon::Ivory0, 8, FMargin(9.0f, 4.0f),
								FOnClicked::CreateSP(this, &SVuxStudioRoot::OnExportFlipperCClicked))
						]
						+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(4.0f, 0.0f, 0.0f, 0.0f)
						[
							VuxCarbon::MakeStudioBtn(TEXT("EXPORT .VUX"), VuxCarbon::Vermilion, VuxCarbon::Cream, VuxCarbon::Ivory0, 8, FMargin(10.0f, 4.0f),
								FOnClicked::CreateSP(this, &SVuxStudioRoot::OnExportVuxClicked))
						]
					]
				]
			]

			// Layer 4: Floating Right Telemetry & Material Inspector Deck
			+ SOverlay::Slot().HAlign(HAlign_Right).VAlign(VAlign_Fill).Padding(FMargin(0.0f, 28.0f, 14.0f, 14.0f))
			[
				SNew(SBox).WidthOverride(296.0f)
				[
					SNew(SBorder)
					.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
					.BorderBackgroundColor(VuxCarbon::BorderHi)
					.Padding(FMargin(1.0f))
					[
						SNew(SBorder)
						.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
						.BorderBackgroundColor(VuxCarbon::GlassDock)
						.Padding(0.0f)
						[
							SNew(SVerticalBox)
							// Copper-to-Vermilion Specular Top Accent Beam
							+ SVerticalBox::Slot().AutoHeight()
							[
								SNew(SHorizontalBox)
								+ SHorizontalBox::Slot().FillWidth(1.0f) [ SNew(SBox).HeightOverride(2.5f) [ SNew(SBorder).BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush")).BorderBackgroundColor(VuxCarbon::Copper) ] ]
								+ SHorizontalBox::Slot().FillWidth(1.0f) [ SNew(SBox).HeightOverride(2.5f) [ SNew(SBorder).BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush")).BorderBackgroundColor(VuxCarbon::Vermilion) ] ]
							]
							+ SVerticalBox::Slot().AutoHeight()
							[
								SNew(SBorder)
								.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
								.BorderBackgroundColor(VuxCarbon::Obs1)
								.Padding(FMargin(12.0f, 9.0f))
								[
									SNew(STextBlock)
									.Text(FText::FromString(TEXT("MATERIAL & SoR DECK  ·  ARTCRAFT 3D")))
									.Font(FCoreStyle::GetDefaultFontStyle("Bold", 8))
									.ColorAndOpacity(VuxCarbon::Ivory0)
								]
							]
							+ SVerticalBox::Slot().AutoHeight()
							[
								SNew(SBox).HeightOverride(1.0f) [ SNew(SBorder).BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush")).BorderBackgroundColor(VuxCarbon::BorderSoft) ]
							]
							+ SVerticalBox::Slot().FillHeight(1.0f).Padding(FMargin(10.0f))
							[
								SAssignNew(InspectorScrollBox, SScrollBox)
							]
						]
					]
				]
			]
		]

		// ==================== 2. BOTTOM HORIZONTAL VISUAL FOUNDRY SHELF (212px) ====================
		+ SVerticalBox::Slot().AutoHeight()
		[
			SNew(SBox).HeightOverride(212.0f)
			[
				SNew(SBorder)
				.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
				.BorderBackgroundColor(VuxCarbon::BorderHi)
				.Padding(FMargin(0.0f, 1.0f, 0.0f, 0.0f))
				[
					SNew(SBorder)
					.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
					.BorderBackgroundColor(VuxCarbon::Obs1)
					.Padding(0.0f)
					[
						SNew(SVerticalBox)
						// Shelf Tabs + Search + Live Jade Telemetry
						+ SVerticalBox::Slot().AutoHeight()
						[
							SNew(SBorder)
							.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
							.BorderBackgroundColor(VuxCarbon::Obs2)
							.Padding(FMargin(14.0f, 7.0f))
							[
								SNew(SHorizontalBox)
								+ SHorizontalBox::Slot().AutoWidth().Padding(0.0f, 0.0f, 5.0f, 0.0f) [ MakeShelfTabBtn(TEXT("24 TEMPLATES"), EVuxLibraryTab::Templates) ]
								+ SHorizontalBox::Slot().AutoWidth().Padding(0.0f, 0.0f, 5.0f, 0.0f) [ MakeShelfTabBtn(TEXT("64 ATOMICS"), EVuxLibraryTab::Atomics) ]
								+ SHorizontalBox::Slot().AutoWidth().Padding(0.0f, 0.0f, 5.0f, 0.0f) [ MakeShelfTabBtn(TEXT("48 ARTIFACTS"), EVuxLibraryTab::Artifacts) ]
								+ SHorizontalBox::Slot().AutoWidth().Padding(0.0f, 0.0f, 5.0f, 0.0f) [ MakeShelfTabBtn(TEXT("18 OKLCH THEMES"), EVuxLibraryTab::Themes) ]
								+ SHorizontalBox::Slot().AutoWidth().Padding(0.0f, 0.0f, 14.0f, 0.0f) [ MakeShelfTabBtn(TEXT("20 ARTCRAFT 3D / PBR"), EVuxLibraryTab::ArtCraft) ]
								+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0.0f, 0.0f, 14.0f, 0.0f)
								[
									SNew(SBox).WidthOverride(230.0f)
									[
										SNew(SEditableTextBox)
										.HintText(FText::FromString(TEXT("Search 14 UI specs, Flipper, VR, LCARS...")))
										.OnTextChanged_Lambda([WeakSelf](const FText& NewText)
										{
											if (auto P = WeakSelf.Pin())
											{
												P->SearchFilter = NewText.ToString();
												P->RebuildLibraryList();
											}
										})
									]
								]
								+ SHorizontalBox::Slot().FillWidth(1.0f).VAlign(VAlign_Center)
								[
									SAssignNew(StatusTextBlock, STextBlock)
									.Text(FText::FromString(StatusBanner))
									.Font(FCoreStyle::GetDefaultFontStyle("Bold", 8))
									.ColorAndOpacity(VuxCarbon::Jade)
								]
							]
						]
						// Horizontal Visual Miniature Card Rail
						+ SVerticalBox::Slot().FillHeight(1.0f).Padding(FMargin(14.0f, 8.0f))
						[
							SAssignNew(LibraryScrollBox, SScrollBox)
							.Orientation(Orient_Horizontal)
						]
					]
				]
			]
		]
	];

	LoadTemplateAndRefresh(TEXT("lcars-bridge-ops"), TEXT("lcars-tng-classic"));
	RebuildLibraryList();
}

SVuxStudioRoot::~SVuxStudioRoot()
{
	if (ViewportSurface.IsValid())
	{
		ViewportSurface->SetDocumentState(nullptr, ActiveMode);
	}
	SimTextureStrong.Reset();
}

void SVuxStudioRoot::PushUndoSnapshot()
{
	UndoStack.Add(Document);
	if (UndoStack.Num() > 64)
	{
		UndoStack.RemoveAt(0);
	}
	RedoStack.Reset();
}

void SVuxStudioRoot::Undo()
{
	if (UndoStack.Num() == 0) return;
	RedoStack.Add(Document);
	Document = UndoStack.Pop();
	StatusBanner = FString::Printf(TEXT("UNDO RESTORED (%d REMAINING)"), UndoStack.Num());
	SyncAllViews();
}

void SVuxStudioRoot::Redo()
{
	if (RedoStack.Num() == 0) return;
	UndoStack.Add(Document);
	Document = RedoStack.Pop();
	StatusBanner = FString::Printf(TEXT("REDO APPLIED (%d REMAINING)"), RedoStack.Num());
	SyncAllViews();
}

void SVuxStudioRoot::DeleteSelectedNode()
{
	if (Document.SelectedNodeId < 0) return;
	PushUndoSnapshot();
	Document.Nodes.RemoveAll([&](const FVuxCanvasNode& N) { return N.Id == Document.SelectedNodeId; });
	Document.SelectedNodeId = Document.Nodes.Num() > 0 ? Document.Nodes[0].Id : -1;
	StatusBanner = TEXT("DELETED SELECTED NODE");
	SyncAllViews();
}

bool SVuxStudioRoot::LoadTemplateAndRefresh(const FString& TemplateId, const FString& ThemeOverride)
{
	FString VuxJson, Err;
	const FVuxTemplateEntry* Tpl = Catalog.FindTemplate(TemplateId);
	const FString UseTheme = !ThemeOverride.IsEmpty() ? ThemeOverride : (Tpl ? Tpl->ThemeId : TEXT("vux-aurora-dark"));

	if (FVuxCliBridge::FetchTemplateVuxJson(TemplateId, UseTheme, VuxJson, Err))
	{
		FVuxSceneDocument NewDoc;
		if (FVuxCatalogLoader::ParseVuxJsonIntoDocument(VuxJson, Catalog, TemplateId, UseTheme, NewDoc, Err))
		{
			if (Document.Nodes.Num() > 0) PushUndoSnapshot();
			Document = MoveTemp(NewDoc);
			if (Tpl)
			{
				Document.LastSorSha256 = Tpl->SorSha256;
			}
			SimStateId = 0;
			SimFocusIndex = 0;
			StatusBanner = FString::Printf(TEXT("LOADED '%s' (%d NODES) · THEME '%s' · TARGET '%s'"),
				*TemplateId.ToUpper(), Document.Nodes.Num(), *UseTheme, *Document.ActiveHardwareId);
			SyncAllViews();
			if (ActiveMode == EVuxViewportMode::ModeHardwareSim)
			{
				RunHardwareSimulatorNow();
			}
			return true;
		}
	}
	StatusBanner = FString::Printf(TEXT("LOAD ERROR: %s"), *Err);
	SyncAllViews();
	return false;
}

void SVuxStudioRoot::SetViewportMode(EVuxViewportMode NewMode)
{
	ActiveMode = NewMode;
	if (ActiveMode == EVuxViewportMode::ModeHardwareSim)
	{
		RunHardwareSimulatorNow();
	}
	SyncAllViews();
}

void SVuxStudioRoot::SetHardwareProfile(const FString& HardwareId)
{
	Document.ActiveHardwareId = HardwareId;
	SimStateId = 0;
	SimFocusIndex = 0;
	StatusBanner = FString::Printf(TEXT("HARDWARE TARGET -> '%s'"), *HardwareId.ToUpper());
	if (ActiveMode == EVuxViewportMode::ModeHardwareSim)
	{
		RunHardwareSimulatorNow();
	}
	SyncAllViews();
}

void SVuxStudioRoot::ApplyTheme(const FString& ThemeId)
{
	if (const FVuxThemeEntry* Th = Catalog.FindTheme(ThemeId))
	{
		PushUndoSnapshot();
		FVuxCatalogLoader::ApplyThemeToDocument(Document, *Th);
		StatusBanner = FString::Printf(TEXT("APPLIED OKLCH THEME '%s' (WCAG %.1f:1 · %s)"),
			*Th->Name, Th->MinWcagRatio, *Th->ShaderPreset);
		SyncAllViews();
		if (ActiveMode == EVuxViewportMode::ModeHardwareSim)
		{
			RunHardwareSimulatorNow();
		}
	}
}

bool SVuxStudioRoot::DropItemAt(const FString& Kind, const FString& ItemId, double VuxX, double VuxY)
{
	if (Kind == TEXT("template"))
	{
		return LoadTemplateAndRefresh(ItemId);
	}
	if (Kind == TEXT("theme"))
	{
		ApplyTheme(ItemId);
		return true;
	}
	if (Kind == TEXT("artcraft_shader"))
	{
		if (FVuxCanvasNode* Sel = Document.Nodes.FindByPredicate([&](const FVuxCanvasNode& X) { return X.Id == Document.SelectedNodeId; }))
		{
			PushUndoSnapshot();
			Sel->ShaderPreset = ItemId;
			StatusBanner = FString::Printf(TEXT("APPLIED ARTCRAFT SHADER '%s' TO '%s'"), *ItemId, *Sel->Name);
			SyncAllViews();
			return true;
		}
		return false;
	}

	const FVuxThemeEntry* Th = Catalog.FindTheme(Document.ActiveThemeId);
	if (!Th && Catalog.Themes.Num() > 0) Th = &Catalog.Themes[0];

	PushUndoSnapshot();
	FVuxCanvasNode N;
	N.Id = Document.NextNodeId++;
	N.X = FMath::Clamp(VuxX, -24.0, 24.0);
	N.Y = FMath::Clamp(VuxY, -14.0, 14.0);
	N.DepthZ = 1.0;

	if (Kind == TEXT("atomic"))
	{
		if (const FVuxAtomicEntry* A = Catalog.FindAtomic(ItemId))
		{
			N.Name = FString::Printf(TEXT("%s_%d"), *A->Id.Replace(TEXT("-"), TEXT("_")), N.Id);
			N.SpecId = A->SpecId;
			N.Role = A->Role;
			N.AriaLabel = A->Name;
			N.Label = A->DefaultLabel;
			N.PrimitiveGeom = A->PrimitiveGeom;
			N.ArtCraftMesh = A->ArtCraftMesh;
			N.ShaderPreset = A->ShaderPreset;
			N.W = A->DefaultW;
			N.H = A->DefaultH;
			N.ExtrudeDepth = A->DefaultDepth;
			N.bFocusable = A->bFocusable;
		}
	}
	else if (Kind == TEXT("artifact"))
	{
		if (const FVuxArtifactEntry* A = Catalog.FindArtifact(ItemId))
		{
			N.Name = FString::Printf(TEXT("%s_%d"), *A->Id.Replace(TEXT("-"), TEXT("_")), N.Id);
			N.SpecId = A->SpecId;
			N.Role = TEXT("region");
			N.AriaLabel = A->Name;
			N.Label = A->Label;
			N.PrimitiveGeom = TEXT("ExtrudedRoundedRect");
			N.ArtCraftMesh = A->ArtCraftMesh;
			N.ShaderPreset = A->ShaderPreset;
			N.W = A->DefaultW;
			N.H = A->DefaultH;
			N.ExtrudeDepth = A->DefaultDepth;
			N.bFocusable = true;
		}
	}
	else if (Kind == TEXT("artcraft_mesh"))
	{
		N.Name = FString::Printf(TEXT("%s_%d"), *ItemId, N.Id);
		N.SpecId = TEXT("artcraft-3d");
		N.Role = TEXT("img");
		N.AriaLabel = ItemId;
		N.Label = ItemId.Replace(TEXT("vux_prim_"), TEXT("")).ToUpper();
		N.PrimitiveGeom = TEXT("ExtrudedRoundedRect");
		N.ArtCraftMesh = ItemId;
		N.ShaderPreset = Th ? Th->ShaderPreset : TEXT("M_VuxMaster_PBR");
		N.W = 16.0;
		N.H = 9.0;
		N.ExtrudeDepth = 1.4;
		N.bFocusable = true;
	}

	if (Th)
	{
		N.Fill = N.bFocusable ? Th->Primary : Th->Surface;
		N.Stroke = Th->Border;
		N.TextColor = N.bFocusable ? Th->Bg : Th->Text;
	}

	Document.Nodes.Add(N);
	Document.SelectedNodeId = N.Id;
	StatusBanner = FString::Printf(TEXT("DROPPED '%s' AT (%.1f, %.1f) · ARTCRAFT '%s'"), *N.Name, N.X, N.Y, *N.ArtCraftMesh);
	SyncAllViews();
	return true;
}

FString SVuxStudioRoot::WriteWorkingVuxFile() const
{
	const FString WorkDir = FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("VuxSim"));
	IFileManager::Get().MakeDirectory(*WorkDir, true);
	const FString VuxFile = FPaths::Combine(WorkDir, TEXT("active_scene.vux"));
	const FString Json = FVuxCatalogLoader::SerializeDocumentToVuxJson(Document);
	FFileHelper::SaveStringToFile(Json, *VuxFile, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
	return VuxFile;
}

bool SVuxStudioRoot::RunHardwareSimulatorNow()
{
	const FString VuxFile = WriteWorkingVuxFile();
	const FString OutDir = FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("VuxSim/out"));
	IFileManager::Get().MakeDirectory(*OutDir, true);

	const bool bOk = FVuxCliBridge::RunHardwareSimulation(
		Document.ActiveHardwareId,
		VuxFile,
		SimStateId,
		SimFocusIndex,
		bSimWireframe,
		OutDir,
		LastSimReceipt);

	if (bOk && FPaths::FileExists(LastSimReceipt.PreviewFile))
	{
		Document.LastSorSha256 = LastSimReceipt.SorSha256;
		const bool bNearest = (Document.ActiveHardwareId == TEXT("flipper-zero"));
		UTexture2D* Tex = FVuxCliBridge::LoadPngToTexture2D(LastSimReceipt.PreviewFile, bNearest);
		if (Tex)
		{
			SimTextureStrong.Reset(Tex);
			SimTextureBrush.SetResourceObject(Tex);
			SimTextureBrush.ImageSize = FVector2D(
				static_cast<float>(LastSimReceipt.PreviewW),
				static_cast<float>(LastSimReceipt.PreviewH));
			if (StageActor.IsValid())
			{
				const FVuxHardwareProfileEntry* Hw = Catalog.FindHardware(Document.ActiveHardwareId);
				StageActor->SetSimulatorScreenTexture(Tex, Hw ? Hw->ChassisMesh : TEXT("vux_prim_flipper_chassis"));
			}
		}
		StatusBanner = FString::Printf(
			TEXT("SIM OK [%s] %dx%d %dbpp · Z-BUF: %d B · FLASH: %d/%d B · SHA: %s"),
			*LastSimReceipt.HardwareId.ToUpper(), LastSimReceipt.NativeW, LastSimReceipt.NativeH,
			LastSimReceipt.BitDepth, LastSimReceipt.ZBufferBytes,
			LastSimReceipt.FlashEstimateBytes, LastSimReceipt.FlashBudgetBytes,
			*LastSimReceipt.PreviewSha256.Left(12));
	}
	else
	{
		StatusBanner = FString::Printf(TEXT("SIM ERROR: %s"), *LastSimReceipt.ErrorMessage);
	}
	RebuildSimPanel();
	return bOk;
}

void SVuxStudioRoot::HandleSimKey(const FString& KeyName)
{
	const int32 FocusCnt = FMath::Max(1, LastSimReceipt.FocusOrder.Num());
	if (KeyName == TEXT("UP") || KeyName == TEXT("LEFT"))
	{
		SimFocusIndex = (SimFocusIndex + FocusCnt - 1) % FocusCnt;
	}
	else if (KeyName == TEXT("DOWN") || KeyName == TEXT("RIGHT"))
	{
		SimFocusIndex = (SimFocusIndex + 1) % FocusCnt;
	}
	else if (KeyName == TEXT("OK"))
	{
		SimStateId = (SimStateId + 1) % 2;
	}
	else if (KeyName == TEXT("BACK"))
	{
		SimStateId = 0;
		SimFocusIndex = 0;
	}
	else if (KeyName == TEXT("WIRE"))
	{
		bSimWireframe = !bSimWireframe;
	}
	RunHardwareSimulatorNow();
	SyncAllViews();
}

void SVuxStudioRoot::SetSimShow3DChassis(bool bShow)
{
	bSimShow3DChassis = bShow;
	SyncAllViews();
}

void SVuxStudioRoot::SyncAllViews()
{
	if (ViewportSurface.IsValid())
	{
		ViewportSurface->SetDocumentState(&Document, ActiveMode);
	}
	if (StageActor.IsValid())
	{
		StageActor->SyncFromDocument(Document, ActiveMode, Catalog);
	}
	if (StageHeaderText.IsValid())
	{
		const TCHAR* ModeStr = TEXT("2D ORTHO");
		if (ActiveMode == EVuxViewportMode::Mode3DPerspective) ModeStr = TEXT("3D PBR");
		else if (ActiveMode == EVuxViewportMode::Mode3DSpatialXR) ModeStr = TEXT("CURVED XR");
		else if (ActiveMode == EVuxViewportMode::ModeWireframeXRay) ModeStr = TEXT("WIREFRAME X-RAY");
		else if (ActiveMode == EVuxViewportMode::ModeHardwareSim) ModeStr = bSimShow3DChassis ? TEXT("3D CHASSIS SIM") : TEXT("13-HW SIMULATOR");

		StageHeaderText->SetText(FText::FromString(FString::Printf(
			TEXT("%s  [%s]  ·  %d NODES  ·  %s"),
			*Document.Title, ModeStr, Document.Nodes.Num(), *Document.ActiveHardwareId.ToUpper())));
	}
	if (StatusTextBlock.IsValid())
	{
		StatusTextBlock->SetText(FText::FromString(StatusBanner));
	}
	RebuildInspector();
	if (ActiveMode == EVuxViewportMode::ModeHardwareSim)
	{
		RebuildSimPanel();
	}
}

void SVuxStudioRoot::RebuildLibraryList()
{
	if (!LibraryScrollBox.IsValid()) return;
	LibraryScrollBox->ClearChildren();
	TWeakPtr<SVuxStudioRoot> WeakSelf = StaticCastSharedRef<SVuxStudioRoot>(AsShared());

	const FString FilterLower = SearchFilter.ToLower();
	auto Matches = [&](const FString& A, const FString& B, const FString& C) -> bool
	{
		if (FilterLower.IsEmpty()) return true;
		return A.ToLower().Contains(FilterLower) || B.ToLower().Contains(FilterLower) || C.ToLower().Contains(FilterLower);
	};

	if (ActiveTab == EVuxLibraryTab::Templates)
	{
		// Place emblematic multi-domain showcase templates first so the horizontal shelf pops immediately!
		TArray<const FVuxTemplateEntry*> Ordered;
		static const TCHAR* FeaturedIds[] = {
			TEXT("lcars-bridge-ops"),
			TEXT("flipper-zero-launcher"),
			TEXT("vux-linux-desktop"),
			TEXT("vr-openxr-command-deck"),
			TEXT("windows-fluent-studio"),
			TEXT("ios-hig-control-center"),
			TEXT("android-m3-home"),
		};
		for (const TCHAR* Fid : FeaturedIds)
		{
			if (const FVuxTemplateEntry* F = Catalog.FindTemplate(Fid))
			{
				Ordered.Add(F);
			}
		}
		for (const FVuxTemplateEntry& T : Catalog.Templates)
		{
			if (!Ordered.Contains(&T)) Ordered.Add(&T);
		}

		for (const FVuxTemplateEntry* TPtr : Ordered)
		{
			const FVuxTemplateEntry& T = *TPtr;
			if (!Matches(T.Name, T.SpecId, T.DefaultHardware)) continue;
			const FVuxThemeEntry* Th = Catalog.FindTheme(T.ThemeId);
			LibraryScrollBox->AddSlot().Padding(0.0f, 0.0f, 12.0f, 0.0f)
			[
				SNew(SVuxFoundryCard)
				.Kind(TEXT("template")).ItemId(T.Id).Title(T.Name)
				.Subtitle(FString::Printf(TEXT("%d nodes · %s"), T.NodeCount, *T.DefaultHardware))
				.Badge(T.SpecId.ToUpper()).SpecId(T.SpecId)
				.MeshId(TEXT("template")).ShaderId(T.ThemeId)
				.PrimaryColor(Th ? Th->Primary.Linear : VuxCarbon::Copper)
				.AccentColor(Th ? Th->Accent.Linear : VuxCarbon::Vermilion)
				.SurfaceColor(Th ? Th->Surface.Linear : VuxCarbon::Obs2)
				.BgColor(Th ? Th->Bg.Linear : VuxCarbon::Obs0)
				.OnQuickInsert_Lambda([WeakSelf, Id = T.Id]() { if (auto P = WeakSelf.Pin()) P->LoadTemplateAndRefresh(Id); })
			];
		}
	}
	else if (ActiveTab == EVuxLibraryTab::Atomics)
	{
		for (const FVuxAtomicEntry& A : Catalog.Atomics)
		{
			if (!Matches(A.Name, A.SpecId, A.ArtCraftMesh)) continue;
			LibraryScrollBox->AddSlot().Padding(0.0f, 0.0f, 12.0f, 0.0f)
			[
				SNew(SVuxFoundryCard)
				.Kind(TEXT("atomic")).ItemId(A.Id).Title(A.Name)
				.Subtitle(FString::Printf(TEXT("%s · %s"), *A.PrimitiveGeom, *A.ArtCraftMesh))
				.Badge(A.SpecId.ToUpper()).SpecId(A.SpecId)
				.MeshId(A.ArtCraftMesh).ShaderId(A.ShaderPreset)
				.PrimaryColor(A.bSupportsFlipper ? VuxCarbon::Copper : VuxCarbon::Steel)
				.AccentColor(VuxCarbon::Vermilion)
				.SurfaceColor(VuxCarbon::Obs2).BgColor(VuxCarbon::Obs0)
				.OnQuickInsert_Lambda([WeakSelf, Id = A.Id]() { if (auto P = WeakSelf.Pin()) P->DropItemAt(TEXT("atomic"), Id, 0.0, 0.0); })
			];
		}
	}
	else if (ActiveTab == EVuxLibraryTab::Artifacts)
	{
		for (const FVuxArtifactEntry& A : Catalog.Artifacts)
		{
			if (!Matches(A.Name, A.SpecId, A.Category)) continue;
			LibraryScrollBox->AddSlot().Padding(0.0f, 0.0f, 12.0f, 0.0f)
			[
				SNew(SVuxFoundryCard)
				.Kind(TEXT("artifact")).ItemId(A.Id).Title(A.Name)
				.Subtitle(FString::Printf(TEXT("%s · %s"), *A.Category, *A.ArtCraftMesh))
				.Badge(A.SpecId.ToUpper()).SpecId(A.SpecId)
				.MeshId(A.ArtCraftMesh).ShaderId(A.ShaderPreset)
				.PrimaryColor(VuxCarbon::Copper).AccentColor(VuxCarbon::Jade)
				.SurfaceColor(VuxCarbon::Obs2).BgColor(VuxCarbon::Obs0)
				.OnQuickInsert_Lambda([WeakSelf, Id = A.Id]() { if (auto P = WeakSelf.Pin()) P->DropItemAt(TEXT("artifact"), Id, 0.0, 0.0); })
			];
		}
	}
	else if (ActiveTab == EVuxLibraryTab::Themes)
	{
		for (const FVuxThemeEntry& T : Catalog.Themes)
		{
			if (!Matches(T.Name, T.SpecId, T.ShaderPreset)) continue;
			LibraryScrollBox->AddSlot().Padding(0.0f, 0.0f, 12.0f, 0.0f)
			[
				SNew(SVuxFoundryCard)
				.Kind(TEXT("theme")).ItemId(T.Id).Title(T.Name)
				.Subtitle(FString::Printf(TEXT("WCAG %.1f:1 · %s"), T.MinWcagRatio, *T.ArtCraftMaterial))
				.Badge(T.SpecId.ToUpper()).SpecId(T.SpecId)
				.MeshId(T.ArtCraftMaterial).ShaderId(T.ShaderPreset)
				.PrimaryColor(T.Primary.Linear).AccentColor(T.Accent.Linear)
				.SurfaceColor(T.Surface.Linear).BgColor(T.Bg.Linear)
				.OnQuickInsert_Lambda([WeakSelf, Id = T.Id]() { if (auto P = WeakSelf.Pin()) P->ApplyTheme(Id); })
			];
		}
	}
	else
	{
		for (const FVuxArtCraftAssetEntry& A : Catalog.ArtCraftAssets)
		{
			if (!Matches(A.Title, A.Id, A.Kind)) continue;
			const bool bIsMesh = (A.Kind == TEXT("3DPrimitive"));
			LibraryScrollBox->AddSlot().Padding(0.0f, 0.0f, 12.0f, 0.0f)
			[
				SNew(SVuxFoundryCard)
				.Kind(bIsMesh ? TEXT("artcraft_mesh") : TEXT("artcraft_shader"))
				.ItemId(bIsMesh ? A.Id : A.ShaderPreset)
				.Title(A.Title)
				.Subtitle(bIsMesh
					? FString::Printf(TEXT("SolidCraft %.0f mm3 · %d faces"), A.VolumeMm3, A.Faces)
					: FString::Printf(TEXT("MaterialCraft PBR · %s"), *A.ShaderPreset))
				.Badge(bIsMesh ? TEXT("SOLIDCRAFT 3D") : TEXT("MATERIALCRAFT"))
				.SpecId(TEXT("artcraft"))
				.MeshId(A.Id).ShaderId(A.ShaderPreset)
				.PrimaryColor(bIsMesh ? VuxCarbon::Copper : VuxCarbon::Vermilion)
				.AccentColor(VuxCarbon::Steel)
				.SurfaceColor(VuxCarbon::Obs2).BgColor(VuxCarbon::Obs0)
				.OnQuickInsert_Lambda([WeakSelf, bIsMesh, Id = bIsMesh ? A.Id : A.ShaderPreset]()
				{
					if (auto P = WeakSelf.Pin()) P->DropItemAt(bIsMesh ? TEXT("artcraft_mesh") : TEXT("artcraft_shader"), Id, 0.0, 0.0);
				})
			];
		}
	}
}

void SVuxStudioRoot::RequestDeferredSync()
{
	if (bDeferredSyncScheduled)
	{
		return;
	}
	bDeferredSyncScheduled = true;
	TWeakPtr<SVuxStudioRoot> WeakSelf = StaticCastSharedRef<SVuxStudioRoot>(AsShared());
	RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([WeakSelf](double, float)
	{
		if (TSharedPtr<SVuxStudioRoot> Pinned = WeakSelf.Pin())
		{
			Pinned->bDeferredSyncScheduled = false;
			Pinned->SyncAllViews();
		}
		return EActiveTimerReturnType::Stop;
	}));
}

void SVuxStudioRoot::RebuildSimPanel()
{
	if (!SimOverlayBox.IsValid()) return;
	SimOverlayBox->ClearChildren();
	TWeakPtr<SVuxStudioRoot> WeakSelf = StaticCastSharedRef<SVuxStudioRoot>(AsShared());

	const FVuxHardwareProfileEntry* Hw = Catalog.FindHardware(Document.ActiveHardwareId);
	const bool bLightShell = (Document.ActiveHardwareId == TEXT("flipper-zero") || Document.ActiveHardwareId == TEXT("eink-slate"));
	const FLinearColor ShellBg   = bLightShell ? VuxCarbon::PolyShell : VuxCarbon::Obs2;
	const FLinearColor ShellEdge = bLightShell ? VuxCarbon::PolyEdge  : VuxCarbon::BorderHi;
	const FLinearColor ShellInk  = bLightShell ? VuxCarbon::Obs0      : VuxCarbon::Ivory0;
	const FLinearColor KeyBg     = bLightShell ? VuxCarbon::Cream     : VuxCarbon::Obs3;
	const FLinearColor KeyFg     = bLightShell ? VuxCarbon::Obs0      : VuxCarbon::Ivory0;

	TSharedRef<SHorizontalBox> HwStrip = SNew(SHorizontalBox);
	for (int32 i = 0; i < FMath::Min(7, Catalog.HardwareProfiles.Num()); ++i)
	{
		const FVuxHardwareProfileEntry& P = Catalog.HardwareProfiles[i];
		const bool bAct = (P.Id == Document.ActiveHardwareId);
		HwStrip->AddSlot().AutoWidth().Padding(2.5f)
		[
			VuxCarbon::MakeStudioBtn(
				P.Id.ToUpper(),
				bAct ? VuxCarbon::Copper : VuxCarbon::Obs2,
				bAct ? VuxCarbon::Obs0 : VuxCarbon::Ivory1,
				bAct ? VuxCarbon::Ivory0 : VuxCarbon::BorderSoft,
				7, FMargin(8.0f, 4.0f),
				FOnClicked::CreateLambda([WeakSelf, Id = P.Id]()
				{
					if (TSharedPtr<SVuxStudioRoot> Pinned = WeakSelf.Pin())
					{
						Pinned->RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([WeakSelf, Id](double, float)
						{
							if (auto Deferred = WeakSelf.Pin())
							{
								Deferred->SetHardwareProfile(Id);
							}
							return EActiveTimerReturnType::Stop;
						}));
					}
					return FReply::Handled();
				}))
		];
	}

	TSharedRef<SHorizontalBox> HwStrip2 = SNew(SHorizontalBox);
	for (int32 i = 7; i < Catalog.HardwareProfiles.Num(); ++i)
	{
		const FVuxHardwareProfileEntry& P = Catalog.HardwareProfiles[i];
		const bool bAct = (P.Id == Document.ActiveHardwareId);
		HwStrip2->AddSlot().AutoWidth().Padding(2.5f)
		[
			VuxCarbon::MakeStudioBtn(
				P.Id.ToUpper(),
				bAct ? VuxCarbon::Copper : VuxCarbon::Obs2,
				bAct ? VuxCarbon::Obs0 : VuxCarbon::Ivory1,
				bAct ? VuxCarbon::Ivory0 : VuxCarbon::BorderSoft,
				7, FMargin(8.0f, 4.0f),
				FOnClicked::CreateLambda([WeakSelf, Id = P.Id]()
				{
					if (TSharedPtr<SVuxStudioRoot> Pinned = WeakSelf.Pin())
					{
						Pinned->RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([WeakSelf, Id](double, float)
						{
							if (auto Deferred = WeakSelf.Pin())
							{
								Deferred->SetHardwareProfile(Id);
							}
							return EActiveTimerReturnType::Stop;
						}));
					}
					return FReply::Handled();
				}))
		];
	}

	// Smoked titanium hardware selector dock
	SimOverlayBox->AddSlot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 0.0f, 0.0f, 12.0f)
	[
		SNew(SBorder)
		.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
		.BorderBackgroundColor(VuxCarbon::BorderHi)
		.Padding(FMargin(1.0f))
		[
			SNew(SBorder)
			.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
			.BorderBackgroundColor(VuxCarbon::Obs1)
			.Padding(FMargin(8.0f, 6.0f))
			[
				SNew(SVerticalBox)
				+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center) [ HwStrip ]
				+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center) [ HwStrip2 ]
			]
		]
	];

	const float DispW = FMath::Clamp(static_cast<float>(LastSimReceipt.PreviewW), 280.0f, 520.0f);
	const float DispH = FMath::Clamp(static_cast<float>(LastSimReceipt.PreviewH), 196.0f, 320.0f);
	const float FlashFrac = FMath::Clamp(
		LastSimReceipt.FlashBudgetBytes > 0
			? static_cast<float>(LastSimReceipt.FlashEstimateBytes) / static_cast<float>(LastSimReceipt.FlashBudgetBytes)
			: 0.2f,
		0.06f, 1.0f);

	// Contoured Physical Hardware Enclosure (Molded Polycarbonate for Flipper/E-Ink, Machined Carbon for Desktop/XR)
	SimOverlayBox->AddSlot().AutoHeight().HAlign(HAlign_Center)
	[
		SNew(SBorder)
		.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
		.BorderBackgroundColor(ShellEdge)
		.Padding(FMargin(2.5f))
		[
			SNew(SBorder)
			.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
			.BorderBackgroundColor(ShellBg)
			.Padding(FMargin(20.0f, 16.0f))
			[
				SNew(SHorizontalBox)
				// Deep Recessed Display Housing
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
				[
					SNew(SBorder)
					.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
					.BorderBackgroundColor(VuxCarbon::Obs3)
					.Padding(FMargin(2.0f))
					[
						SNew(SBorder)
						.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
						.BorderBackgroundColor(VuxCarbon::Obs0)
						.Padding(FMargin(10.0f))
						[
							SNew(SBox).WidthOverride(DispW).HeightOverride(DispH)
							[
								SAssignNew(SimFrameImage, SImage)
								.Image(&SimTextureBrush)
							]
						]
					]
				]
				// Tactile 5-Way Directional Rocker + Flash Budget Bar + 3D Chassis Mount Switch
				+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(20.0f, 0.0f, 0.0f, 0.0f)
				[
					SNew(SVerticalBox)
					+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 0.0f, 0.0f, 8.0f)
					[
						SNew(STextBlock)
						.Text(FText::FromString(Hw ? Hw->Name : Document.ActiveHardwareId))
						.Font(FCoreStyle::GetDefaultFontStyle("Bold", 9))
						.ColorAndOpacity(ShellInk)
						.WrapTextAt(224.0f)
					]
					+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 3.0f)
					[
						VuxCarbon::MakeStudioBtn(TEXT("  UP  "), KeyBg, KeyFg, ShellEdge, 8, FMargin(9.0f, 5.0f),
							FOnClicked::CreateLambda([WeakSelf]() { if (auto P = WeakSelf.Pin()) P->RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([WeakSelf](double, float) { if (auto D = WeakSelf.Pin()) D->HandleSimKey(TEXT("UP")); return EActiveTimerReturnType::Stop; })); return FReply::Handled(); }))
					]
					+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 2.0f)
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().AutoWidth().Padding(2.0f)
						[
							VuxCarbon::MakeStudioBtn(TEXT("LEFT"), KeyBg, KeyFg, ShellEdge, 8, FMargin(9.0f, 5.0f),
								FOnClicked::CreateLambda([WeakSelf]() { if (auto P = WeakSelf.Pin()) P->RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([WeakSelf](double, float) { if (auto D = WeakSelf.Pin()) D->HandleSimKey(TEXT("LEFT")); return EActiveTimerReturnType::Stop; })); return FReply::Handled(); }))
						]
						+ SHorizontalBox::Slot().AutoWidth().Padding(2.0f)
						[
							VuxCarbon::MakeStudioBtn(TEXT(" OK "), VuxCarbon::Vermilion, VuxCarbon::Cream, VuxCarbon::Obs0, 9, FMargin(11.0f, 5.0f),
								FOnClicked::CreateLambda([WeakSelf]() { if (auto P = WeakSelf.Pin()) P->RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([WeakSelf](double, float) { if (auto D = WeakSelf.Pin()) D->HandleSimKey(TEXT("OK")); return EActiveTimerReturnType::Stop; })); return FReply::Handled(); }))
						]
						+ SHorizontalBox::Slot().AutoWidth().Padding(2.0f)
						[
							VuxCarbon::MakeStudioBtn(TEXT("RIGHT"), KeyBg, KeyFg, ShellEdge, 8, FMargin(9.0f, 5.0f),
								FOnClicked::CreateLambda([WeakSelf]() { if (auto P = WeakSelf.Pin()) P->RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([WeakSelf](double, float) { if (auto D = WeakSelf.Pin()) D->HandleSimKey(TEXT("RIGHT")); return EActiveTimerReturnType::Stop; })); return FReply::Handled(); }))
						]
					]
					+ SVerticalBox::Slot().AutoHeight().HAlign(HAlign_Center).Padding(0.0f, 2.0f, 0.0f, 8.0f)
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().AutoWidth().Padding(2.0f)
						[
							VuxCarbon::MakeStudioBtn(TEXT("DOWN"), KeyBg, KeyFg, ShellEdge, 8, FMargin(9.0f, 5.0f),
								FOnClicked::CreateLambda([WeakSelf]() { if (auto P = WeakSelf.Pin()) P->RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([WeakSelf](double, float) { if (auto D = WeakSelf.Pin()) D->HandleSimKey(TEXT("DOWN")); return EActiveTimerReturnType::Stop; })); return FReply::Handled(); }))
						]
						+ SHorizontalBox::Slot().AutoWidth().Padding(2.0f)
						[
							VuxCarbon::MakeStudioBtn(TEXT("BACK"), KeyBg, KeyFg, ShellEdge, 8, FMargin(8.0f, 5.0f),
								FOnClicked::CreateLambda([WeakSelf]() { if (auto P = WeakSelf.Pin()) P->RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([WeakSelf](double, float) { if (auto D = WeakSelf.Pin()) D->HandleSimKey(TEXT("BACK")); return EActiveTimerReturnType::Stop; })); return FReply::Handled(); }))
						]
						+ SHorizontalBox::Slot().AutoWidth().Padding(2.0f)
						[
							VuxCarbon::MakeStudioBtn(
								TEXT("F2 WIRE"),
								bSimWireframe ? VuxCarbon::Steel : KeyBg,
								bSimWireframe ? VuxCarbon::Obs0 : KeyFg,
								ShellEdge, 8, FMargin(7.0f, 5.0f),
								FOnClicked::CreateLambda([WeakSelf]() { if (auto P = WeakSelf.Pin()) P->RegisterActiveTimer(0.0f, FWidgetActiveTimerDelegate::CreateLambda([WeakSelf](double, float) { if (auto D = WeakSelf.Pin()) D->HandleSimKey(TEXT("WIRE")); return EActiveTimerReturnType::Stop; })); return FReply::Handled(); }))
						]
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 4.0f)
					[
						VuxCarbon::MakeStudioBtn(
							TEXT("MOUNT ON 3D ARTCRAFT CHASSIS"),
							VuxCarbon::Copper, VuxCarbon::Obs0, VuxCarbon::Obs0, 8, FMargin(10.0f, 6.0f),
							FOnClicked::CreateLambda([WeakSelf]()
							{
								if (auto P = WeakSelf.Pin())
								{
									P->bSimShow3DChassis = !P->bSimShow3DChassis;
									P->RequestDeferredSync();
								}
								return FReply::Handled();
							}))
					]
					// Live Flash Meter Bar + Tabular Telemetry Readout
					+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 8.0f, 0.0f, 0.0f)
					[
						SNew(SBorder)
						.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
						.BorderBackgroundColor(bLightShell ? VuxCarbon::SRGB(212, 205, 192) : VuxCarbon::Obs1)
						.Padding(FMargin(8.0f, 7.0f))
						[
							SNew(SVerticalBox)
							+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 0.0f, 0.0f, 5.0f)
							[
								SNew(SBox).HeightOverride(6.0f)
								[
									SNew(SBorder)
									.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
									.BorderBackgroundColor(VuxCarbon::Obs3)
									.Padding(0.0f)
									[
										SNew(SHorizontalBox)
										+ SHorizontalBox::Slot().FillWidth(FlashFrac)
										[
											SNew(SBorder).BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
											.BorderBackgroundColor(FlashFrac > 0.75f ? VuxCarbon::Copper : VuxCarbon::Jade)
										]
										+ SHorizontalBox::Slot().FillWidth(FMath::Max(0.01f, 1.0f - FlashFrac)) [ SNew(SSpacer) ]
									]
								]
							]
							+ SVerticalBox::Slot().AutoHeight()
							[
								SAssignNew(SimMetricsText, STextBlock)
								.Text(FText::FromString(FString::Printf(
									TEXT("Native: %dx%d · %d-bit · %d Hz\nZ-Buffer: %d B | State: %d | Focus: #%d\nFlash: %d / %d B\nVRAM: %d B | Prims: %d | Glyphs: %d\nNyquist: %s | SoR: %s"),
									LastSimReceipt.NativeW, LastSimReceipt.NativeH, LastSimReceipt.BitDepth, LastSimReceipt.RefreshHz,
									LastSimReceipt.ZBufferBytes, LastSimReceipt.StateId, LastSimReceipt.FocusedNodeId,
									LastSimReceipt.FlashEstimateBytes, LastSimReceipt.FlashBudgetBytes,
									LastSimReceipt.VramUsedBytes, LastSimReceipt.PrimitivesDrawn, LastSimReceipt.GlyphsDrawn,
									*LastSimReceipt.NyquistStatus, *LastSimReceipt.SorSha256.Left(12))))
								.Font(FCoreStyle::GetDefaultFontStyle("Regular", 8))
								.ColorAndOpacity(bLightShell ? VuxCarbon::Obs1 : VuxCarbon::Ivory1)
							]
						]
					]
				]
			]
		]
	];
}

void SVuxStudioRoot::RebuildInspector()
{
	if (!InspectorScrollBox.IsValid()) return;
	InspectorScrollBox->ClearChildren();
	TWeakPtr<SVuxStudioRoot> WeakSelf = StaticCastSharedRef<SVuxStudioRoot>(AsShared());

	// 1. Hardware Simulator Return button if viewing live 3D SolidCraft Chassis
	if (ActiveMode == EVuxViewportMode::ModeHardwareSim && bSimShow3DChassis)
	{
		InspectorScrollBox->AddSlot().Padding(0.0f, 0.0f, 0.0f, 8.0f)
		[
			VuxCarbon::MakeStudioBtn(
				TEXT("RETURN TO 2D DEVICE CONTROLS"),
				VuxCarbon::Vermilion, VuxCarbon::Cream, VuxCarbon::Ivory0, 8, FMargin(8.0f, 6.0f),
				FOnClicked::CreateLambda([WeakSelf]()
				{
					if (auto P = WeakSelf.Pin())
					{
						P->bSimShow3DChassis = false;
						P->RequestDeferredSync();
					}
					return FReply::Handled();
				}))
		];
	}

	// 2. Selected Node Specification Card + Clickable OKLCH Quick Swatches
	FVuxCanvasNode* Sel = Document.Nodes.FindByPredicate([&](const FVuxCanvasNode& X) { return X.Id == Document.SelectedNodeId; });
	if (Sel)
	{
		const int32 SelId = Sel->Id;
		TSharedRef<SHorizontalBox> SwatchBar = SNew(SHorizontalBox);
		const FLinearColor Swatches[5] = {
			VuxCarbon::Copper, VuxCarbon::Vermilion, VuxCarbon::Jade, VuxCarbon::Steel, VuxCarbon::Obs3
		};
		for (int32 s = 0; s < 5; ++s)
		{
			const FLinearColor SwCol = Swatches[s];
			SwatchBar->AddSlot().FillWidth(1.0f).Padding(2.0f, 0.0f)
			[
				SNew(SButton)
				.ButtonStyle(FCoreStyle::Get(), "NoBorder")
				.ContentPadding(0.0f)
				.OnClicked_Lambda([WeakSelf, SelId, SwCol]()
				{
					TSharedPtr<SVuxStudioRoot> P = WeakSelf.Pin();
					if (!P.IsValid()) return FReply::Handled();
					if (FVuxCanvasNode* N = P->Document.Nodes.FindByPredicate([&](const FVuxCanvasNode& X) { return X.Id == SelId; }))
					{
						P->PushUndoSnapshot();
						N->Fill.Linear = SwCol;
						// Convert linear sRGB swatch -> exact Ottosson OKLab/OKLCH so save/export/hardware-sim persists the edit!
						const double l_c = 0.4122214708 * SwCol.R + 0.5363325363 * SwCol.G + 0.0514459929 * SwCol.B;
						const double m_c = 0.2119034982 * SwCol.R + 0.6806995451 * SwCol.G + 0.1073969566 * SwCol.B;
						const double s_c = 0.0883024619 * SwCol.R + 0.2817188376 * SwCol.G + 0.6299787005 * SwCol.B;
						const double l_ = FMath::Pow(FMath::Max(0.0, l_c), 1.0 / 3.0);
						const double m_ = FMath::Pow(FMath::Max(0.0, m_c), 1.0 / 3.0);
						const double s_ = FMath::Pow(FMath::Max(0.0, s_c), 1.0 / 3.0);
						const double okL = 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_;
						const double okA = 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_;
						const double okB = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_;
						N->Fill.L = FMath::Clamp(okL, 0.0, 1.0);
						N->Fill.C = FMath::Sqrt(okA * okA + okB * okB);
						double hRad = FMath::Atan2(okB, okA);
						if (hRad < 0.0) hRad += 2.0 * PI;
						N->Fill.H = hRad;
						N->Fill.Alpha = SwCol.A;
						P->RequestDeferredSync();
					}
					return FReply::Handled();
				})
				[
					SNew(SBox).HeightOverride(18.0f)
					[
						SNew(SBorder).BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush")).BorderBackgroundColor(VuxCarbon::BorderHi).Padding(1.0f)
						[
							SNew(SBorder).BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush")).BorderBackgroundColor(SwCol)
						]
					]
				]
			];
		}

		InspectorScrollBox->AddSlot().Padding(0.0f, 0.0f, 0.0f, 8.0f)
		[
			SNew(SBorder)
			.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
			.BorderBackgroundColor(VuxCarbon::BorderSoft)
			.Padding(FMargin(1.0f))
			[
				SNew(SBorder)
				.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
				.BorderBackgroundColor(VuxCarbon::Obs2)
				.Padding(FMargin(9.0f))
				[
					SNew(SVerticalBox)
					+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 0.0f, 0.0f, 4.0f)
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().FillWidth(1.0f)
						[
							SNew(STextBlock)
							.Text(FText::FromString(FString::Printf(TEXT("NODE #%d · %s"), Sel->Id, *Sel->Name.Left(16))))
							.Font(FCoreStyle::GetDefaultFontStyle("Bold", 8))
							.ColorAndOpacity(VuxCarbon::Copper)
						]
						+ SHorizontalBox::Slot().AutoWidth()
						[
							SNew(STextBlock)
							.Text_Lambda([TextCol = Sel->TextColor.Linear, FillCol = Sel->Fill.Linear]()
							{
								const double L1 = 0.2126 * FMath::Max(0.0f, TextCol.R) + 0.7152 * FMath::Max(0.0f, TextCol.G) + 0.0722 * FMath::Max(0.0f, TextCol.B);
								const double L2 = 0.2126 * FMath::Max(0.0f, FillCol.R) + 0.7152 * FMath::Max(0.0f, FillCol.G) + 0.0722 * FMath::Max(0.0f, FillCol.B);
								const double cr = (FMath::Max(L1, L2) + 0.05) / (FMath::Min(L1, L2) + 0.05);
								const TCHAR* tier = (cr >= 7.0) ? TEXT("WCAG AAA") : ((cr >= 4.5) ? TEXT("WCAG AA") : TEXT("FAIL WCAG"));
								return FText::FromString(FString::Printf(TEXT("%s %.1f:1"), tier, cr));
							})
							.Font(FCoreStyle::GetDefaultFontStyle("Bold", 8))
							.ColorAndOpacity_Lambda([TextCol = Sel->TextColor.Linear, FillCol = Sel->Fill.Linear]() -> FSlateColor
							{
								const double L1 = 0.2126 * FMath::Max(0.0f, TextCol.R) + 0.7152 * FMath::Max(0.0f, TextCol.G) + 0.0722 * FMath::Max(0.0f, TextCol.B);
								const double L2 = 0.2126 * FMath::Max(0.0f, FillCol.R) + 0.7152 * FMath::Max(0.0f, FillCol.G) + 0.0722 * FMath::Max(0.0f, FillCol.B);
								const double cr = (FMath::Max(L1, L2) + 0.05) / (FMath::Min(L1, L2) + 0.05);
								return (cr >= 4.5) ? FSlateColor(VuxCarbon::Jade) : FSlateColor(VuxCarbon::Copper);
							})
						]
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 2.0f)
					[
						SNew(STextBlock)
						.Text(FText::FromString(FString::Printf(TEXT("Spec: %s | Role: %s"), *Sel->SpecId, *Sel->Role)))
						.Font(FCoreStyle::GetDefaultFontStyle("Regular", 8))
						.ColorAndOpacity(VuxCarbon::Ivory2)
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 2.0f)
					[
						SNew(STextBlock)
						.Text(FText::FromString(FString::Printf(TEXT("CAD: %s\nShader: %s"), *Sel->ArtCraftMesh, *Sel->ShaderPreset)))
						.Font(FCoreStyle::GetDefaultFontStyle("Bold", 8))
						.ColorAndOpacity(VuxCarbon::Ivory1)
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 5.0f)
					[
						SNew(SEditableTextBox)
						.Text(FText::FromString(Sel->Label))
						.OnTextCommitted_Lambda([WeakSelf, SelId](const FText& NewTxt, ETextCommit::Type)
						{
							if (auto P = WeakSelf.Pin())
							{
								if (FVuxCanvasNode* N = P->Document.Nodes.FindByPredicate([&](const FVuxCanvasNode& X) { return X.Id == SelId; }))
								{
									P->PushUndoSnapshot();
									N->Label = NewTxt.ToString();
									P->RequestDeferredSync();
								}
							}
						})
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 3.0f)
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().FillWidth(1.0f).Padding(0.0f, 0.0f, 4.0f, 0.0f)
						[
							SNew(SSpinBox<double>).Value(Sel->X).MinValue(-40.0).MaxValue(40.0)
							.OnValueChanged_Lambda([WeakSelf, SelId](double V)
							{
								if (auto P = WeakSelf.Pin())
								{
									if (FVuxCanvasNode* N = P->Document.Nodes.FindByPredicate([&](const FVuxCanvasNode& X) { return X.Id == SelId; }))
									{
										N->X = V;
										if (P->StageActor.IsValid()) P->StageActor->SyncFromDocument(P->Document, P->ActiveMode, P->Catalog);
									}
								}
							})
						]
						+ SHorizontalBox::Slot().FillWidth(1.0f)
						[
							SNew(SSpinBox<double>).Value(Sel->Y).MinValue(-24.0).MaxValue(24.0)
							.OnValueChanged_Lambda([WeakSelf, SelId](double V)
							{
								if (auto P = WeakSelf.Pin())
								{
									if (FVuxCanvasNode* N = P->Document.Nodes.FindByPredicate([&](const FVuxCanvasNode& X) { return X.Id == SelId; }))
									{
										N->Y = V;
										if (P->StageActor.IsValid()) P->StageActor->SyncFromDocument(P->Document, P->ActiveMode, P->Catalog);
									}
								}
							})
						]
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 3.0f)
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().FillWidth(1.0f).Padding(0.0f, 0.0f, 4.0f, 0.0f)
						[
							SNew(SSpinBox<double>).Value(Sel->ExtrudeDepth).MinValue(0.1).MaxValue(12.0)
							.OnValueChanged_Lambda([WeakSelf, SelId](double V)
							{
								if (auto P = WeakSelf.Pin())
								{
									if (FVuxCanvasNode* N = P->Document.Nodes.FindByPredicate([&](const FVuxCanvasNode& X) { return X.Id == SelId; }))
									{
										N->ExtrudeDepth = V;
										if (P->StageActor.IsValid()) P->StageActor->SyncFromDocument(P->Document, P->ActiveMode, P->Catalog);
									}
								}
							})
						]
						+ SHorizontalBox::Slot().AutoWidth()
						[
							VuxCarbon::MakeStudioBtn(TEXT("DEL"), VuxCarbon::Vermilion, VuxCarbon::Cream, VuxCarbon::Obs0, 8, FMargin(8.0f, 3.0f),
								FOnClicked::CreateLambda([WeakSelf]()
								{
									if (auto P = WeakSelf.Pin())
									{
										if (P->Document.SelectedNodeId >= 0)
										{
											P->PushUndoSnapshot();
											P->Document.Nodes.RemoveAll([&](const FVuxCanvasNode& N) { return N.Id == P->Document.SelectedNodeId; });
											P->Document.SelectedNodeId = P->Document.Nodes.Num() > 0 ? P->Document.Nodes[0].Id : -1;
											P->StatusBanner = TEXT("DELETED SELECTED NODE");
											P->RequestDeferredSync();
										}
									}
									return FReply::Handled();
								}))
						]
					]
					+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 6.0f, 0.0f, 0.0f) [ SwatchBar ]
				]
			]
		];
	}

	// 3. Multi-Target Build & Camera Controls
	InspectorScrollBox->AddSlot().Padding(0.0f, 0.0f, 0.0f, 8.0f)
	[
		SNew(SVerticalBox)
		+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 2.0f)
		[
			VuxCarbon::MakeStudioBtn(TEXT("RENDER ALL 7 VECTOR BACKENDS"), VuxCarbon::Obs3, VuxCarbon::Copper, VuxCarbon::Copper, 8, FMargin(8.0f, 5.0f),
				FOnClicked::CreateSP(this, &SVuxStudioRoot::OnExportAllBackendsClicked))
		]
		+ SVerticalBox::Slot().AutoHeight().Padding(0.0f, 3.0f)
		[
			VuxCarbon::MakeStudioBtn(TEXT("RESET 3D CAMERA ORBIT"), VuxCarbon::Obs2, VuxCarbon::Ivory1, VuxCarbon::BorderSoft, 8, FMargin(8.0f, 5.0f),
				FOnClicked::CreateSP(this, &SVuxStudioRoot::OnResetCameraClicked))
		]
	];

	// 4. BSP Layer Stack (Painter Order) with Color-Coded Status Dots
	InspectorScrollBox->AddSlot().Padding(0.0f, 2.0f, 0.0f, 5.0f)
	[
		SNew(SHorizontalBox)
		+ SHorizontalBox::Slot().FillWidth(1.0f)
		[
			SNew(STextBlock)
			.Text(FText::FromString(FString::Printf(TEXT("BSP LAYER STACK (%d)"), Document.Nodes.Num())))
			.Font(FCoreStyle::GetDefaultFontStyle("Bold", 8))
			.ColorAndOpacity(VuxCarbon::Copper)
		]
		+ SHorizontalBox::Slot().AutoWidth()
		[
			SNew(STextBlock)
			.Text(FText::FromString(TEXT("PAINTER ORDER")))
			.Font(FCoreStyle::GetDefaultFontStyle("Regular", 7))
			.ColorAndOpacity(VuxCarbon::Ivory2)
		]
	];

	for (const FVuxCanvasNode& N : Document.Nodes)
	{
		const bool bSel = (N.Id == Document.SelectedNodeId);
		const FLinearColor DotCol = bSel ? VuxCarbon::Vermilion : (N.ArtCraftMesh.Contains(TEXT("torus")) ? VuxCarbon::Copper : VuxCarbon::Jade);
		InspectorScrollBox->AddSlot().Padding(0.0f, 2.0f)
		[
			SNew(SButton)
			.ButtonStyle(FCoreStyle::Get(), "NoBorder")
			.ContentPadding(0.0f)
			.OnClicked_Lambda([WeakSelf, Id = N.Id]()
			{
				if (auto P = WeakSelf.Pin())
				{
					P->Document.SelectedNodeId = Id;
					P->RequestDeferredSync();
				}
				return FReply::Handled();
			})
			[
				SNew(SBorder)
				.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
				.BorderBackgroundColor(bSel ? VuxCarbon::Copper : VuxCarbon::BorderSoft)
				.Padding(FMargin(1.0f))
				[
					SNew(SBorder)
					.BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush"))
					.BorderBackgroundColor(bSel ? VuxCarbon::CopperDim : VuxCarbon::Obs2)
					.Padding(FMargin(7.0f, 5.0f))
					[
						SNew(SHorizontalBox)
						+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center).Padding(0.0f, 0.0f, 7.0f, 0.0f)
						[
							SNew(SBox).WidthOverride(6.0f).HeightOverride(6.0f)
							[
								SNew(SBorder).BorderImage(FCoreStyle::Get().GetBrush("WhiteBrush")).BorderBackgroundColor(DotCol)
							]
						]
						+ SHorizontalBox::Slot().FillWidth(1.0f).VAlign(VAlign_Center)
						[
							SNew(STextBlock)
							.Text(FText::FromString(FString::Printf(TEXT("#%d %s"), N.Id, *N.Name.Left(16))))
							.Font(FCoreStyle::GetDefaultFontStyle(bSel ? "Bold" : "Regular", 8))
							.ColorAndOpacity(bSel ? VuxCarbon::Ivory0 : VuxCarbon::Ivory1)
						]
						+ SHorizontalBox::Slot().AutoWidth().VAlign(VAlign_Center)
						[
							SNew(STextBlock)
							.Text(FText::FromString(N.ArtCraftMesh.Replace(TEXT("vux_prim_"), TEXT(""))))
							.Font(FCoreStyle::GetDefaultFontStyle("Regular", 7))
							.ColorAndOpacity(VuxCarbon::Ivory2)
						]
					]
				]
			]
		];
	}
}

FReply SVuxStudioRoot::OnValidateClicked()
{
	const FString VuxFile = WriteWorkingVuxFile();
	FString Sha, Err;
	if (FVuxCliBridge::ValidateVuxFile(VuxFile, Sha, Err))
	{
		Document.LastSorSha256 = Sha;
		StatusBanner = FString::Printf(TEXT("VALIDATED CANONICAL .VUX SoR · SHA256: %s"), *Sha.Left(16));
	}
	else
	{
		StatusBanner = FString::Printf(TEXT("VALIDATE FAILED: %s"), *Err);
	}
	SyncAllViews();
	return FReply::Handled();
}

static FString SanitizeExportDocumentId(const FString& RawId)
{
	FString Out;
	Out.Reserve(FMath::Min(64, RawId.Len()));
	for (TCHAR Ch : RawId)
	{
		if ((Ch >= TEXT('a') && Ch <= TEXT('z'))
			|| (Ch >= TEXT('A') && Ch <= TEXT('Z'))
			|| (Ch >= TEXT('0') && Ch <= TEXT('9'))
			|| Ch == TEXT('_') || Ch == TEXT('-'))
		{
			if (Out.IsEmpty() && Ch == TEXT('-'))
			{
				continue;
			}
			Out.AppendChar(Ch);
			if (Out.Len() >= 64)
			{
				break;
			}
		}
	}
	return Out.IsEmpty() ? TEXT("vux_scene") : Out;
}

FReply SVuxStudioRoot::OnExportVuxClicked()
{
	const FString ExportDir = FPaths::ConvertRelativePathToFull(FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("VuxExports")));
	IFileManager::Get().MakeDirectory(*ExportDir, true);
	const FString SafeId = SanitizeExportDocumentId(Document.Id);
	const FString OutPath = FPaths::ConvertRelativePathToFull(FPaths::Combine(ExportDir, FString::Printf(TEXT("%s.vux"), *SafeId)));
	if (!FPaths::IsUnderDirectory(OutPath, ExportDir))
	{
		StatusBanner = TEXT("EXPORT BLOCKED: path escapes VuxExports directory");
		SyncAllViews();
		return FReply::Handled();
	}
	FFileHelper::SaveStringToFile(FVuxCatalogLoader::SerializeDocumentToVuxJson(Document), *OutPath, FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
	FString Sha, Err;
	if (FVuxCliBridge::ValidateVuxFile(OutPath, Sha, Err))
	{
		Document.LastSorSha256 = Sha;
		StatusBanner = FString::Printf(TEXT("EXPORTED & VERIFIED %s · SHA: %s"), *FPaths::GetCleanFilename(OutPath), *Sha.Left(16));
	}
	else
	{
		StatusBanner = FString::Printf(TEXT("EXPORT WARNING: %s"), *Err);
	}
	SyncAllViews();
	return FReply::Handled();
}

FReply SVuxStudioRoot::OnExportFlipperCClicked()
{
	const FString ExportDir = FPaths::ConvertRelativePathToFull(FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("VuxExports")));
	IFileManager::Get().MakeDirectory(*ExportDir, true);
	const FString SafeId = SanitizeExportDocumentId(Document.Id);
	const FString VuxFile = WriteWorkingVuxFile();
	const FString OutC = FPaths::ConvertRelativePathToFull(FPaths::Combine(ExportDir, FString::Printf(TEXT("%s_flipper.c"), *SafeId)));
	if (!FPaths::IsUnderDirectory(OutC, ExportDir))
	{
		StatusBanner = TEXT("FLIPPER EXPORT BLOCKED: path escapes VuxExports directory");
		SyncAllViews();
		return FReply::Handled();
	}
	FString Err;
	if (FVuxCliBridge::ExportFlipperC(VuxFile, SafeId, OutC, Err))
	{
		StatusBanner = FString::Printf(TEXT("EXPORTED FLIPPER ZERO CLASS 1A C -> %s"), *FPaths::GetCleanFilename(OutC));
	}
	else
	{
		StatusBanner = FString::Printf(TEXT("FLIPPER EXPORT ERROR: %s"), *Err);
	}
	SyncAllViews();
	return FReply::Handled();
}

FReply SVuxStudioRoot::OnExportAllBackendsClicked()
{
	const FString VuxFile = WriteWorkingVuxFile();
	const FString OutDir = FPaths::Combine(FPaths::ProjectSavedDir(), TEXT("VuxExports/all_7_backends"));
	FString Err;
	if (FVuxCliBridge::ExportAll7Backends(VuxFile, OutDir, Err))
	{
		StatusBanner = TEXT("RENDERED ALL 7 VECTORUX BACKENDS (0 B Z-BUFFER)");
	}
	else
	{
		StatusBanner = FString::Printf(TEXT("7-BACKEND RENDER ERROR: %s"), *Err);
	}
	RequestDeferredSync();
	return FReply::Handled();
}

FReply SVuxStudioRoot::OnCycleThemeClicked()
{
	if (Catalog.Themes.Num() == 0) return FReply::Handled();
	int32 Idx = Catalog.Themes.IndexOfByPredicate([&](const FVuxThemeEntry& T) { return T.Id == Document.ActiveThemeId; });
	Idx = (Idx + 1) % Catalog.Themes.Num();
	ApplyTheme(Catalog.Themes[Idx].Id);
	return FReply::Handled();
}

FReply SVuxStudioRoot::OnCycleHardwareClicked()
{
	if (Catalog.HardwareProfiles.Num() == 0) return FReply::Handled();
	int32 Idx = Catalog.HardwareProfiles.IndexOfByPredicate([&](const FVuxHardwareProfileEntry& H) { return H.Id == Document.ActiveHardwareId; });
	Idx = (Idx + 1) % Catalog.HardwareProfiles.Num();
	SetHardwareProfile(Catalog.HardwareProfiles[Idx].Id);
	return FReply::Handled();
}

FReply SVuxStudioRoot::OnResetCameraClicked()
{
	if (StageActor.IsValid())
	{
		StageActor->ResetCamera();
	}
	StatusBanner = TEXT("3D CAMERA ORBIT RESET");
	RequestDeferredSync();
	return FReply::Handled();
}
