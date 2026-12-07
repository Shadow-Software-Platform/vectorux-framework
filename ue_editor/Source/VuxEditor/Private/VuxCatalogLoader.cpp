#include "VuxCatalogLoader.h"
#include "VuxEditorModule.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"
#include "Dom/JsonObject.h"

static FVuxColorToken ParseColorTokenObj(const TSharedPtr<FJsonObject>& Obj)
{
	FVuxColorToken Tok;
	if (!Obj.IsValid())
	{
		return Tok;
	}
	Obj->TryGetNumberField(TEXT("l"), Tok.L);
	Obj->TryGetNumberField(TEXT("c"), Tok.C);
	Obj->TryGetNumberField(TEXT("h"), Tok.H);
	Obj->TryGetNumberField(TEXT("alpha"), Tok.Alpha);
	Obj->TryGetStringField(TEXT("hex"), Tok.Hex);

	const TArray<TSharedPtr<FJsonValue>>* RgbaArr = nullptr;
	if (Obj->TryGetArrayField(TEXT("rgba8"), RgbaArr) && RgbaArr && RgbaArr->Num() >= 4)
	{
		const uint8 R = static_cast<uint8>(FMath::Clamp((*RgbaArr)[0]->AsNumber(), 0.0, 255.0));
		const uint8 G = static_cast<uint8>(FMath::Clamp((*RgbaArr)[1]->AsNumber(), 0.0, 255.0));
		const uint8 B = static_cast<uint8>(FMath::Clamp((*RgbaArr)[2]->AsNumber(), 0.0, 255.0));
		const uint8 A = static_cast<uint8>(FMath::Clamp((*RgbaArr)[3]->AsNumber(), 0.0, 255.0));
		Tok.Linear = FLinearColor(FColor(R, G, B, A));
	}
	else
	{
		Tok.Linear = FVuxCatalogLoader::OklchToLinearSrgb(Tok.L, Tok.C, Tok.H, Tok.Alpha);
	}
	return Tok;
}

static FVuxColorToken ParseVuxOklchObj(const TSharedPtr<FJsonObject>& Obj)
{
	FVuxColorToken Tok;
	if (!Obj.IsValid())
	{
		return Tok;
	}
	Obj->TryGetNumberField(TEXT("l"), Tok.L);
	Obj->TryGetNumberField(TEXT("c"), Tok.C);
	Obj->TryGetNumberField(TEXT("h"), Tok.H);
	if (!Obj->TryGetNumberField(TEXT("a"), Tok.Alpha))
	{
		Obj->TryGetNumberField(TEXT("alpha"), Tok.Alpha);
	}
	Tok.Linear = FVuxCatalogLoader::OklchToLinearSrgb(Tok.L, Tok.C, Tok.H, Tok.Alpha);
	const FColor SRgb = Tok.Linear.ToFColor(true);
	Tok.Hex = FString::Printf(TEXT("#%02x%02x%02x"), SRgb.R, SRgb.G, SRgb.B);
	return Tok;
}

FLinearColor FVuxCatalogLoader::OklchToLinearSrgb(double L, double C, double H, double Alpha)
{
	const double A = C * FMath::Cos(H);
	const double B = C * FMath::Sin(H);
	const double l_ = L + 0.3963377774 * A + 0.2158037573 * B;
	const double m_ = L - 0.1055613458 * A - 0.0638541728 * B;
	const double s_ = L - 0.0894841775 * A - 1.2914855480 * B;
	const double l = l_ * l_ * l_;
	const double m = m_ * m_ * m_;
	const double s = s_ * s_ * s_;
	const float R = static_cast<float>(FMath::Clamp(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, 0.0, 1.0));
	const float G = static_cast<float>(FMath::Clamp(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, 0.0, 1.0));
	const float Bl = static_cast<float>(FMath::Clamp(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s, 0.0, 1.0));
	return FLinearColor(R, G, Bl, static_cast<float>(FMath::Clamp(Alpha, 0.0, 1.0)));
}

FString FVuxCatalogLoader::ResolveWorkspaceRoot()
{
	FString ProjDir = FPaths::ConvertRelativePathToFull(FPaths::ProjectDir());
	FPaths::NormalizeDirectoryName(ProjDir);
	FString ParentDir = FPaths::GetPath(ProjDir);
	if (FPaths::FileExists(FPaths::Combine(ParentDir, TEXT("Cargo.toml"))))
	{
		return ParentDir;
	}
	return ProjDir;
}

FString FVuxCatalogLoader::ResolveCatalogJsonPath()
{
	return FPaths::Combine(FPaths::ProjectConfigDir(), TEXT("vux_catalog.json"));
}

FString FVuxCatalogLoader::ResolveArtCraft3DManifestPath()
{
	return FPaths::Combine(FPaths::ProjectDir(), TEXT("ArtCraftAssets/Primitives/artcraft_3d_manifest.json"));
}

FString FVuxCatalogLoader::ResolveArtCraftMaterialsManifestPath()
{
	return FPaths::Combine(FPaths::ProjectDir(), TEXT("ArtCraftAssets/artcraft_materials_manifest.json"));
}

bool FVuxCatalogLoader::LoadCatalog(FVuxLibraryCatalog& OutCatalog, FString& OutError)
{
	OutCatalog = FVuxLibraryCatalog();
	const FString CatPath = ResolveCatalogJsonPath();
	FString RawJson;
	if (!FFileHelper::LoadFileToString(RawJson, *CatPath))
	{
		OutError = FString::Printf(TEXT("Failed to read catalog JSON: %s"), *CatPath);
		return false;
	}

	TSharedPtr<FJsonObject> Root;
	TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(RawJson);
	if (!FJsonSerializer::Deserialize(Reader, Root) || !Root.IsValid())
	{
		OutError = TEXT("Failed to parse vux_catalog.json");
		return false;
	}

	const TArray<TSharedPtr<FJsonValue>>* Arr = nullptr;
	if (Root->TryGetArrayField(TEXT("specs"), Arr) && Arr)
	{
		for (const auto& V : *Arr)
		{
			const auto Obj = V->AsObject();
			if (!Obj.IsValid()) continue;
			FVuxSpecEntry E;
			Obj->TryGetStringField(TEXT("id"), E.Id);
			Obj->TryGetStringField(TEXT("name"), E.Name);
			Obj->TryGetStringField(TEXT("category"), E.Category);
			Obj->TryGetNumberField(TEXT("min_target_px"), E.MinTargetPx);
			Obj->TryGetNumberField(TEXT("viewport_w"), E.ViewportW);
			Obj->TryGetNumberField(TEXT("viewport_h"), E.ViewportH);
			Obj->TryGetStringField(TEXT("display_class"), E.DisplayClass);
			Obj->TryGetStringField(TEXT("default_shader"), E.DefaultShader);
			Obj->TryGetStringField(TEXT("normative_ref"), E.NormativeRef);
			Obj->TryGetStringField(TEXT("description"), E.Description);
			OutCatalog.Specs.Add(MoveTemp(E));
		}
	}

	if (Root->TryGetArrayField(TEXT("themes"), Arr) && Arr)
	{
		for (const auto& V : *Arr)
		{
			const auto Obj = V->AsObject();
			if (!Obj.IsValid()) continue;
			FVuxThemeEntry T;
			Obj->TryGetStringField(TEXT("id"), T.Id);
			Obj->TryGetStringField(TEXT("name"), T.Name);
			Obj->TryGetStringField(TEXT("spec_id"), T.SpecId);
			Obj->TryGetStringField(TEXT("shader_preset"), T.ShaderPreset);
			Obj->TryGetStringField(TEXT("artcraft_material"), T.ArtCraftMaterial);
			Obj->TryGetNumberField(TEXT("min_wcag_ratio"), T.MinWcagRatio);
			auto ParseColorField = [&Obj](const TCHAR* FieldName) -> FVuxColorToken
			{
				const TSharedPtr<FJsonObject>* FieldObj = nullptr;
				if (Obj->TryGetObjectField(FieldName, FieldObj) && FieldObj)
				{
					return ParseColorTokenObj(*FieldObj);
				}
				return FVuxColorToken();
			};
			T.Bg = ParseColorField(TEXT("bg"));
			T.Surface = ParseColorField(TEXT("surface"));
			T.Primary = ParseColorField(TEXT("primary"));
			T.Accent = ParseColorField(TEXT("accent"));
			T.Text = ParseColorField(TEXT("text"));
			T.Border = ParseColorField(TEXT("border"));
			OutCatalog.Themes.Add(MoveTemp(T));
		}
	}

	if (Root->TryGetArrayField(TEXT("atomics"), Arr) && Arr)
	{
		for (const auto& V : *Arr)
		{
			const auto Obj = V->AsObject();
			if (!Obj.IsValid()) continue;
			FVuxAtomicEntry A;
			Obj->TryGetStringField(TEXT("id"), A.Id);
			Obj->TryGetStringField(TEXT("name"), A.Name);
			Obj->TryGetStringField(TEXT("spec_id"), A.SpecId);
			Obj->TryGetStringField(TEXT("category"), A.Category);
			Obj->TryGetStringField(TEXT("primitive_geom"), A.PrimitiveGeom);
			Obj->TryGetStringField(TEXT("artcraft_mesh"), A.ArtCraftMesh);
			Obj->TryGetStringField(TEXT("shader_preset"), A.ShaderPreset);
			Obj->TryGetNumberField(TEXT("default_w"), A.DefaultW);
			Obj->TryGetNumberField(TEXT("default_h"), A.DefaultH);
			Obj->TryGetNumberField(TEXT("default_depth"), A.DefaultDepth);
			Obj->TryGetStringField(TEXT("role"), A.Role);
			Obj->TryGetStringField(TEXT("default_label"), A.DefaultLabel);
			Obj->TryGetBoolField(TEXT("focusable"), A.bFocusable);
			Obj->TryGetBoolField(TEXT("supports_flipper"), A.bSupportsFlipper);
			OutCatalog.Atomics.Add(MoveTemp(A));
		}
	}

	if (Root->TryGetArrayField(TEXT("artifacts"), Arr) && Arr)
	{
		for (const auto& V : *Arr)
		{
			const auto Obj = V->AsObject();
			if (!Obj.IsValid()) continue;
			FVuxArtifactEntry A;
			Obj->TryGetStringField(TEXT("id"), A.Id);
			Obj->TryGetStringField(TEXT("name"), A.Name);
			Obj->TryGetStringField(TEXT("spec_id"), A.SpecId);
			Obj->TryGetStringField(TEXT("category"), A.Category);
			Obj->TryGetStringField(TEXT("artcraft_mesh"), A.ArtCraftMesh);
			Obj->TryGetStringField(TEXT("shader_preset"), A.ShaderPreset);
			Obj->TryGetNumberField(TEXT("default_w"), A.DefaultW);
			Obj->TryGetNumberField(TEXT("default_h"), A.DefaultH);
			Obj->TryGetNumberField(TEXT("default_depth"), A.DefaultDepth);
			Obj->TryGetStringField(TEXT("label"), A.Label);
			Obj->TryGetBoolField(TEXT("supports_flipper"), A.bSupportsFlipper);
			OutCatalog.Artifacts.Add(MoveTemp(A));
		}
	}

	if (Root->TryGetArrayField(TEXT("templates"), Arr) && Arr)
	{
		for (const auto& V : *Arr)
		{
			const auto Obj = V->AsObject();
			if (!Obj.IsValid()) continue;
			FVuxTemplateEntry T;
			Obj->TryGetStringField(TEXT("id"), T.Id);
			Obj->TryGetStringField(TEXT("name"), T.Name);
			Obj->TryGetStringField(TEXT("spec_id"), T.SpecId);
			Obj->TryGetStringField(TEXT("theme_id"), T.ThemeId);
			Obj->TryGetStringField(TEXT("default_hardware"), T.DefaultHardware);
			Obj->TryGetStringField(TEXT("mode_hint"), T.ModeHint);
			Obj->TryGetBoolField(TEXT("orthographic"), T.bOrthographic);
			Obj->TryGetStringField(TEXT("description"), T.Description);
			Obj->TryGetNumberField(TEXT("node_count"), T.NodeCount);
			Obj->TryGetStringField(TEXT("sor_sha256"), T.SorSha256);
			OutCatalog.Templates.Add(MoveTemp(T));
		}
	}

	if (Root->TryGetArrayField(TEXT("hardware_profiles"), Arr) && Arr)
	{
		for (const auto& V : *Arr)
		{
			const auto Obj = V->AsObject();
			if (!Obj.IsValid()) continue;
			FVuxHardwareProfileEntry H;
			Obj->TryGetStringField(TEXT("id"), H.Id);
			Obj->TryGetStringField(TEXT("name"), H.Name);
			Obj->TryGetStringField(TEXT("category"), H.Category);
			Obj->TryGetStringField(TEXT("display_class"), H.DisplayClass);
			Obj->TryGetStringField(TEXT("runtime_target"), H.RuntimeTarget);
			Obj->TryGetNumberField(TEXT("native_w"), H.NativeW);
			Obj->TryGetNumberField(TEXT("native_h"), H.NativeH);
			Obj->TryGetNumberField(TEXT("preview_w"), H.PreviewW);
			Obj->TryGetNumberField(TEXT("preview_h"), H.PreviewH);
			Obj->TryGetNumberField(TEXT("bit_depth"), H.BitDepth);
			Obj->TryGetNumberField(TEXT("refresh_hz"), H.RefreshHz);
			Obj->TryGetNumberField(TEXT("flash_budget_bytes"), H.FlashBudgetBytes);
			Obj->TryGetNumberField(TEXT("vram_bytes"), H.VramBytes);
			Obj->TryGetNumberField(TEXT("min_touch_target_px"), H.MinTouchTargetPx);
			Obj->TryGetStringField(TEXT("chassis_mesh"), H.ChassisMesh);
			Obj->TryGetStringField(TEXT("shader_preset"), H.ShaderPreset);
			Obj->TryGetStringField(TEXT("input_model"), H.InputModel);
			Obj->TryGetStringField(TEXT("hardware_notes"), H.HardwareNotes);
			OutCatalog.HardwareProfiles.Add(MoveTemp(H));
		}
	}

	// Load ArtCraft 3D SolidCraft Manifest (12 parametric meshes)
	FString Ac3dRaw;
	if (FFileHelper::LoadFileToString(Ac3dRaw, *ResolveArtCraft3DManifestPath()))
	{
		TSharedPtr<FJsonObject> AcRoot;
		TSharedRef<TJsonReader<>> AcReader = TJsonReaderFactory<>::Create(Ac3dRaw);
		if (FJsonSerializer::Deserialize(AcReader, AcRoot) && AcRoot.IsValid())
		{
			if (AcRoot->TryGetArrayField(TEXT("primitives"), Arr) && Arr)
			{
				for (const auto& V : *Arr)
				{
					const auto Obj = V->AsObject();
					if (!Obj.IsValid()) continue;
					FVuxArtCraftAssetEntry A;
					A.Kind = TEXT("3DPrimitive");
					Obj->TryGetStringField(TEXT("id"), A.Id);
					Obj->TryGetStringField(TEXT("title"), A.Title);
					Obj->TryGetStringField(TEXT("category"), A.Category);
					Obj->TryGetStringField(TEXT("glb_path"), A.AssetPath);
					Obj->TryGetNumberField(TEXT("volume_mm3"), A.VolumeMm3);
					Obj->TryGetNumberField(TEXT("faces"), A.Faces);
					Obj->TryGetBoolField(TEXT("closed_manifold"), A.bClosedManifold);
					A.UeObjectPath = FString::Printf(TEXT("/Game/ArtCraft/Primitives/%s.%s"), *A.Id, *A.Id);
					A.ShaderPreset = TEXT("M_VuxMaster_PBR");
					OutCatalog.ArtCraftAssets.Add(MoveTemp(A));
				}
			}
		}
	}

	// Load ArtCraft MaterialCraft PBR Manifest (8 procedural shaders/textures)
	FString AcMatRaw;
	if (FFileHelper::LoadFileToString(AcMatRaw, *ResolveArtCraftMaterialsManifestPath()))
	{
		TSharedPtr<FJsonObject> MatRoot;
		TSharedRef<TJsonReader<>> MatReader = TJsonReaderFactory<>::Create(AcMatRaw);
		if (FJsonSerializer::Deserialize(MatReader, MatRoot) && MatRoot.IsValid())
		{
			if (MatRoot->TryGetArrayField(TEXT("materials"), Arr) && Arr)
			{
				for (const auto& V : *Arr)
				{
					const auto Obj = V->AsObject();
					if (!Obj.IsValid()) continue;
					FVuxArtCraftAssetEntry A;
					A.Kind = TEXT("PBRMaterial");
					A.Category = TEXT("materialcraft_pbr");
					Obj->TryGetStringField(TEXT("id"), A.Id);
					Obj->TryGetStringField(TEXT("title"), A.Title);
					Obj->TryGetStringField(TEXT("sbs_path"), A.AssetPath);
					Obj->TryGetStringField(TEXT("ue_shader"), A.ShaderPreset);
					A.UeObjectPath = FString::Printf(TEXT("/Game/ArtCraft/Shaders/%s.%s"), *A.ShaderPreset, *A.ShaderPreset);
					OutCatalog.ArtCraftAssets.Add(MoveTemp(A));
				}
			}
		}
	}

	UE_LOG(LogVuxEditor, Log, TEXT("Loaded VUX Catalog: %d specs, %d themes, %d atomics, %d artifacts, %d templates, %d hw profiles, %d ArtCraft assets"),
		OutCatalog.Specs.Num(), OutCatalog.Themes.Num(), OutCatalog.Atomics.Num(),
		OutCatalog.Artifacts.Num(), OutCatalog.Templates.Num(), OutCatalog.HardwareProfiles.Num(),
		OutCatalog.ArtCraftAssets.Num());
	return OutCatalog.Specs.Num() > 0 && OutCatalog.Templates.Num() > 0;
}

static TSharedRef<FJsonObject> MakeOklchJson(const FVuxColorToken& C)
{
	TSharedRef<FJsonObject> Obj = MakeShared<FJsonObject>();
	Obj->SetNumberField(TEXT("l"), FMath::Clamp(C.L, 0.0, 1.0));
	Obj->SetNumberField(TEXT("c"), FMath::Clamp(C.C, 0.0, 0.4));
	Obj->SetNumberField(TEXT("h"), C.H);
	Obj->SetNumberField(TEXT("a"), FMath::Clamp(C.Alpha, 0.0, 1.0));
	return Obj;
}

static TSharedRef<FJsonValueArray> MakeVec3Arr(double X, double Y, double Z)
{
	TArray<TSharedPtr<FJsonValue>> Arr;
	Arr.Add(MakeShared<FJsonValueNumber>(X));
	Arr.Add(MakeShared<FJsonValueNumber>(Y));
	Arr.Add(MakeShared<FJsonValueNumber>(Z));
	return MakeShared<FJsonValueArray>(Arr);
}

FString FVuxCatalogLoader::SerializeDocumentToVuxJson(const FVuxSceneDocument& Doc)
{
	TSharedRef<FJsonObject> Root = MakeShared<FJsonObject>();
	Root->SetNumberField(TEXT("schema_version"), 1);
	Root->SetStringField(TEXT("id"), Doc.Id.IsEmpty() ? TEXT("vux_ue_scene") : Doc.Id);
	Root->SetStringField(TEXT("title"), Doc.Title.IsEmpty() ? TEXT("VectorUX UE 5.8 Scene") : Doc.Title);
	Root->SetStringField(TEXT("mode_hint"), TEXT("craft"));

	// Camera3D
	TSharedRef<FJsonObject> Cam = MakeShared<FJsonObject>();
	Cam->SetField(TEXT("eye"), MakeVec3Arr(0.0, 0.0, 36.0));
	Cam->SetField(TEXT("target"), MakeVec3Arr(0.0, 0.0, 0.0));
	Cam->SetField(TEXT("up"), MakeVec3Arr(0.0, 1.0, 0.0));
	Cam->SetNumberField(TEXT("fov_y_rad"), 0.9272952180016122);
	Cam->SetNumberField(TEXT("z_near"), 0.5);
	Cam->SetNumberField(TEXT("z_far"), 200.0);
	Cam->SetNumberField(TEXT("zoom"), 1.0);
	Cam->SetBoolField(TEXT("orthographic"), Doc.bOrthographic);
	Root->SetObjectField(TEXT("camera"), Cam);

	Root->SetObjectField(TEXT("background"), MakeOklchJson(Doc.Background));

	TSharedRef<FJsonObject> Vp = MakeShared<FJsonObject>();
	Vp->SetNumberField(TEXT("width"), FMath::Max(64, Doc.ViewportW));
	Vp->SetNumberField(TEXT("height"), FMath::Max(64, Doc.ViewportH));
	Vp->SetNumberField(TEXT("dpi_scale"), 1.0);
	Vp->SetNumberField(TEXT("bit_depth"), Doc.ActiveHardwareId == TEXT("flipper-zero") ? 1 : 8);
	Root->SetObjectField(TEXT("design_viewport"), Vp);

	TArray<TSharedPtr<FJsonValue>> NodesArr;
	int32 FirstFocusId = 1;
	bool bFoundFocus = false;

	for (const FVuxCanvasNode& N : Doc.Nodes)
	{
		if (N.bFocusable && !bFoundFocus)
		{
			FirstFocusId = N.Id;
			bFoundFocus = true;
		}
		TSharedRef<FJsonObject> JNode = MakeShared<FJsonObject>();
		JNode->SetNumberField(TEXT("id"), N.Id);
		JNode->SetStringField(TEXT("name"), N.Name);
		JNode->SetStringField(TEXT("role"), N.Role.IsEmpty() ? TEXT("region") : N.Role);
		JNode->SetStringField(TEXT("aria_label"), N.AriaLabel.IsEmpty() ? N.Name : N.AriaLabel);
		JNode->SetBoolField(TEXT("focusable"), N.bFocusable);
		if (N.bFocusable)
		{
			JNode->SetNumberField(TEXT("tab_index"), N.Id);
		}
		else
		{
			JNode->SetField(TEXT("tab_index"), MakeShared<FJsonValueNull>());
		}
		JNode->SetField(TEXT("parent"), MakeShared<FJsonValueNull>());

		// LayoutRule::Fixed
		TSharedRef<FJsonObject> Lay = MakeShared<FJsonObject>();
		Lay->SetStringField(TEXT("kind"), TEXT("fixed"));
		Lay->SetNumberField(TEXT("x"), FMath::Clamp(N.X, -110.0, 110.0));
		Lay->SetNumberField(TEXT("y"), FMath::Clamp(N.Y, -110.0, 110.0));
		Lay->SetNumberField(TEXT("w"), FMath::Clamp(N.W, 1.0, 120.0));
		Lay->SetNumberField(TEXT("h"), FMath::Clamp(N.H, 1.0, 120.0));
		Lay->SetNumberField(TEXT("depth_z"), FMath::Clamp(N.DepthZ, -40.0, 40.0));
		JNode->SetObjectField(TEXT("layout"), Lay);

		// Geometry matching `screen_sor.rs` JSON format
		const double Hw = FMath::Max(0.5, N.W * 0.5);
		const double Hh = FMath::Max(0.5, N.H * 0.5);
		const double Hd = FMath::Max(0.15, N.ExtrudeDepth * 0.5);
		if (N.PrimitiveGeom == TEXT("TextOnly"))
		{
			JNode->SetField(TEXT("geom"), MakeShared<FJsonValueNull>());
		}
		else if (N.PrimitiveGeom == TEXT("Torus"))
		{
			TSharedRef<FJsonObject> G = MakeShared<FJsonObject>();
			G->SetStringField(TEXT("kind"), TEXT("torus"));
			G->SetField(TEXT("center"), MakeVec3Arr(0.0, 0.0, 0.0));
			G->SetField(TEXT("normal"), MakeVec3Arr(0.0, 0.0, 1.0));
			const double Maj = FMath::Max(1.5, FMath::Min(Hw, Hh) * 0.78);
			G->SetNumberField(TEXT("major_r"), Maj);
			G->SetNumberField(TEXT("minor_r"), FMath::Max(0.4, Maj * 0.18));
			JNode->SetObjectField(TEXT("geom"), G);
		}
		else if (N.PrimitiveGeom == TEXT("Sphere"))
		{
			TSharedRef<FJsonObject> G = MakeShared<FJsonObject>();
			G->SetStringField(TEXT("kind"), TEXT("sphere"));
			G->SetField(TEXT("center"), MakeVec3Arr(0.0, 0.0, 0.0));
			G->SetNumberField(TEXT("radius"), FMath::Max(1.0, FMath::Min(Hw, Hh)));
			JNode->SetObjectField(TEXT("geom"), G);
		}
		else if (N.PrimitiveGeom == TEXT("Capsule"))
		{
			TSharedRef<FJsonObject> G = MakeShared<FJsonObject>();
			G->SetStringField(TEXT("kind"), TEXT("capsule"));
			const double Span = FMath::Max(0.25, Hw - Hh);
			G->SetField(TEXT("a"), MakeVec3Arr(-Span, 0.0, 0.0));
			G->SetField(TEXT("b"), MakeVec3Arr(Span, 0.0, 0.0));
			G->SetNumberField(TEXT("radius"), FMath::Max(0.6, Hh));
			JNode->SetObjectField(TEXT("geom"), G);
		}
		else
		{
			TSharedRef<FJsonObject> G = MakeShared<FJsonObject>();
			G->SetStringField(TEXT("kind"), TEXT("extruded_rounded_rect"));
			G->SetField(TEXT("center"), MakeVec3Arr(0.0, 0.0, 0.0));
			G->SetNumberField(TEXT("hx"), Hw);
			G->SetNumberField(TEXT("hy"), Hh);
			G->SetNumberField(TEXT("corner_radius"), FMath::Clamp(N.CornerRadius, 0.0, Hh * 0.9));
			G->SetNumberField(TEXT("half_depth_z"), Hd);
			G->SetNumberField(TEXT("bevel_radius"), 0.08);
			JNode->SetObjectField(TEXT("geom"), G);
		}

		// MaterialStyle
		TSharedRef<FJsonObject> Mat = MakeShared<FJsonObject>();
		TSharedRef<FJsonObject> FillPaint = MakeShared<FJsonObject>();
		FillPaint->SetStringField(TEXT("kind"), TEXT("solid"));
		FillPaint->SetObjectField(TEXT("color"), MakeOklchJson(N.Fill));
		TSharedRef<FJsonObject> StrokePaint = MakeShared<FJsonObject>();
		StrokePaint->SetStringField(TEXT("kind"), TEXT("solid"));
		StrokePaint->SetObjectField(TEXT("color"), MakeOklchJson(N.Stroke));
		Mat->SetObjectField(TEXT("fill"), FillPaint);
		Mat->SetObjectField(TEXT("stroke"), StrokePaint);
		Mat->SetNumberField(TEXT("stroke_width"), 0.28);
		Mat->SetNumberField(TEXT("bevel_radius"), 0.12);
		Mat->SetNumberField(TEXT("sdf_feather"), 0.05);
		Mat->SetField(TEXT("clip_id"), MakeShared<FJsonValueNull>());
		Mat->SetField(TEXT("mask_id"), MakeShared<FJsonValueNull>());
		Mat->SetBoolField(TEXT("opaque"), N.Fill.Alpha >= 0.95);
		Mat->SetBoolField(TEXT("zero_thickness_cull"), false);
		JNode->SetObjectField(TEXT("material"), Mat);

		// Identity 4x4 Transform3D (canonical flat 16-float row-major array)
		TArray<TSharedPtr<FJsonValue>> MatFlat;
		MatFlat.Reserve(16);
		for (int32 R = 0; R < 4; ++R)
		{
			for (int32 C = 0; C < 4; ++C)
			{
				MatFlat.Add(MakeShared<FJsonValueNumber>(R == C ? 1.0 : 0.0));
			}
		}
		JNode->SetArrayField(TEXT("transform"), MatFlat);

		if (!N.Label.IsEmpty())
		{
			TSharedRef<FJsonObject> Txt = MakeShared<FJsonObject>();
			const double SizeEm = Doc.ActiveHardwareId == TEXT("flipper-zero") ? 4.2 : FMath::Clamp(N.H * 0.36, 1.6, 2.8);
			Txt->SetStringField(TEXT("content"), N.Label);
			Txt->SetNumberField(TEXT("size_em"), SizeEm);
			Txt->SetNumberField(TEXT("weight"), 700);
			Txt->SetNumberField(TEXT("slant_rad"), 0.0);
			Txt->SetNumberField(TEXT("extrude_depth"), 0.2);
			Txt->SetNumberField(TEXT("tracking"), 0.0);
			Txt->SetStringField(TEXT("mode"), Doc.ActiveHardwareId == TEXT("flipper-zero") ? TEXT("mode1") : TEXT("mode2"));
			Txt->SetStringField(TEXT("direction"), TEXT("auto"));
			Txt->SetObjectField(TEXT("color"), MakeOklchJson(N.TextColor));
			Txt->SetField(TEXT("offset"), MakeVec3Arr(-Hw * 0.78, -SizeEm * 0.28, Hd + 0.15));
			JNode->SetObjectField(TEXT("text"), Txt);
		}
		else
		{
			JNode->SetField(TEXT("text"), MakeShared<FJsonValueNull>());
		}

		JNode->SetField(TEXT("spring"), MakeShared<FJsonValueNull>());
		JNode->SetField(TEXT("field"), MakeShared<FJsonValueNull>());
		JNode->SetField(TEXT("smin_k"), MakeShared<FJsonValueNull>());
		JNode->SetField(TEXT("morph_target_center"), MakeShared<FJsonValueNull>());
		JNode->SetField(TEXT("visible_in_states"), MakeShared<FJsonValueNull>());
		NodesArr.Add(MakeShared<FJsonValueObject>(JNode));
	}
	Root->SetArrayField(TEXT("nodes"), NodesArr);
	Root->SetArrayField(TEXT("gradient_stops"), {});
	Root->SetArrayField(TEXT("contour_segs"), {});
	Root->SetArrayField(TEXT("snap_blocks"), {});

	// State Machine (Nominal + Active/Alert)
	TSharedRef<FJsonObject> Sm = MakeShared<FJsonObject>();
	Sm->SetNumberField(TEXT("initial_state"), 0);
	TArray<TSharedPtr<FJsonValue>> States;
	{
		TSharedRef<FJsonObject> S0 = MakeShared<FJsonObject>();
		S0->SetNumberField(TEXT("id"), 0);
		S0->SetStringField(TEXT("name"), TEXT("Nominal"));
		S0->SetArrayField(TEXT("overrides"), {});
		States.Add(MakeShared<FJsonValueObject>(S0));
	}
	{
		TSharedRef<FJsonObject> S1 = MakeShared<FJsonObject>();
		S1->SetNumberField(TEXT("id"), 1);
		S1->SetStringField(TEXT("name"), TEXT("Active"));
		TArray<TSharedPtr<FJsonValue>> Ovs;
		if (Doc.Nodes.Num() > 0)
		{
			TSharedRef<FJsonObject> Ov = MakeShared<FJsonObject>();
			Ov->SetNumberField(TEXT("node_id"), FirstFocusId);
			Ov->SetBoolField(TEXT("visible"), true);
			Ov->SetField(TEXT("offset"), MakeVec3Arr(0.0, 0.5, 0.6));
			Ov->SetField(TEXT("fill_color"), MakeShared<FJsonValueNull>());
			Ov->SetField(TEXT("text_color"), MakeShared<FJsonValueNull>());
			Ov->SetNumberField(TEXT("scale"), 1.04);
			Ovs.Add(MakeShared<FJsonValueObject>(Ov));
		}
		S1->SetArrayField(TEXT("overrides"), Ovs);
		States.Add(MakeShared<FJsonValueObject>(S1));
	}
	Sm->SetArrayField(TEXT("states"), States);
	Sm->SetArrayField(TEXT("transitions"), {});
	Sm->SetArrayField(TEXT("vars"), {});
	Root->SetObjectField(TEXT("state_machine"), Sm);
	Root->SetArrayField(TEXT("keyframes"), {});

	FString OutputStr;
	TSharedRef<TJsonWriter<>> Writer = TJsonWriterFactory<>::Create(&OutputStr);
	FJsonSerializer::Serialize(Root, Writer);
	return OutputStr;
}

bool FVuxCatalogLoader::ParseVuxJsonIntoDocument(
	const FString& VuxJson,
	const FVuxLibraryCatalog& Catalog,
	const FString& TemplateId,
	const FString& ThemeId,
	FVuxSceneDocument& OutDoc,
	FString& OutError)
{
	TSharedPtr<FJsonObject> Root;
	TSharedRef<TJsonReader<>> Reader = TJsonReaderFactory<>::Create(VuxJson);
	if (!FJsonSerializer::Deserialize(Reader, Root) || !Root.IsValid())
	{
		OutError = TEXT("Invalid canonical .vux JSON");
		return false;
	}

	OutDoc = FVuxSceneDocument();
	OutDoc.ActiveTemplateId = TemplateId;
	OutDoc.ActiveThemeId = ThemeId;
	Root->TryGetStringField(TEXT("id"), OutDoc.Id);
	Root->TryGetStringField(TEXT("title"), OutDoc.Title);

	if (const FVuxTemplateEntry* Tpl = Catalog.FindTemplate(TemplateId))
	{
		OutDoc.ActiveHardwareId = Tpl->DefaultHardware;
	}
	if (const TSharedPtr<FJsonObject>* BgObj = nullptr; Root->TryGetObjectField(TEXT("background"), BgObj) && BgObj)
	{
		OutDoc.Background = ParseVuxOklchObj(*BgObj);
	}
	if (const TSharedPtr<FJsonObject>* CamObj = nullptr; Root->TryGetObjectField(TEXT("camera"), CamObj) && CamObj)
	{
		(*CamObj)->TryGetBoolField(TEXT("orthographic"), OutDoc.bOrthographic);
	}
	if (const TSharedPtr<FJsonObject>* VpObj = nullptr; Root->TryGetObjectField(TEXT("design_viewport"), VpObj) && VpObj)
	{
		(*VpObj)->TryGetNumberField(TEXT("width"), OutDoc.ViewportW);
		(*VpObj)->TryGetNumberField(TEXT("height"), OutDoc.ViewportH);
	}

	const FVuxThemeEntry* Theme = Catalog.FindTheme(ThemeId);
	const FString DefaultShader = Theme ? Theme->ShaderPreset : TEXT("M_VuxMaster_PBR");

	int32 MaxId = 0;
	const TArray<TSharedPtr<FJsonValue>>* NodesArr = nullptr;
	if (Root->TryGetArrayField(TEXT("nodes"), NodesArr) && NodesArr)
	{
		for (const auto& V : *NodesArr)
		{
			const auto Obj = V->AsObject();
			if (!Obj.IsValid()) continue;

			FVuxCanvasNode N;
			Obj->TryGetNumberField(TEXT("id"), N.Id);
			MaxId = FMath::Max(MaxId, N.Id);
			Obj->TryGetStringField(TEXT("name"), N.Name);
			Obj->TryGetStringField(TEXT("role"), N.Role);
			Obj->TryGetStringField(TEXT("aria_label"), N.AriaLabel);
			Obj->TryGetBoolField(TEXT("focusable"), N.bFocusable);
			N.SpecId = Theme ? Theme->SpecId : TEXT("web-w3c");
			N.ShaderPreset = DefaultShader;

			if (const TSharedPtr<FJsonObject>* LayObj = nullptr; Obj->TryGetObjectField(TEXT("layout"), LayObj) && LayObj)
			{
				(*LayObj)->TryGetNumberField(TEXT("x"), N.X);
				(*LayObj)->TryGetNumberField(TEXT("y"), N.Y);
				(*LayObj)->TryGetNumberField(TEXT("w"), N.W);
				(*LayObj)->TryGetNumberField(TEXT("h"), N.H);
				(*LayObj)->TryGetNumberField(TEXT("depth_z"), N.DepthZ);
			}

			N.PrimitiveGeom = TEXT("ExtrudedRoundedRect");
			N.ArtCraftMesh = TEXT("vux_prim_beveled_panel");
			if (const TSharedPtr<FJsonObject>* GeomObj = nullptr; Obj->TryGetObjectField(TEXT("geom"), GeomObj) && GeomObj)
			{
				FString Kind;
				(*GeomObj)->TryGetStringField(TEXT("kind"), Kind);
				if (Kind == TEXT("torus"))
				{
					N.PrimitiveGeom = TEXT("Torus");
					N.ArtCraftMesh = TEXT("vux_prim_torus_dial");
				}
				else if (Kind == TEXT("capsule"))
				{
					N.PrimitiveGeom = TEXT("Capsule");
					N.ArtCraftMesh = TEXT("vux_prim_capsule_pill");
				}
				else if (Kind == TEXT("sphere"))
				{
					N.PrimitiveGeom = TEXT("Sphere");
					N.ArtCraftMesh = TEXT("vux_prim_holo_pedestal");
				}
				else if (Kind == TEXT("cubic_bezier") || Kind == TEXT("line") || Kind == TEXT("rational_arc"))
				{
					N.PrimitiveGeom = TEXT("CubicBezier");
					N.ArtCraftMesh = TEXT("vux_prim_slider_rail");
				}
				else if (N.Name.Contains(TEXT("lcars")) && N.Name.Contains(TEXT("top")))
				{
					N.ArtCraftMesh = TEXT("vux_prim_lcars_elbow");
				}
				else if (N.SpecId == TEXT("openxr-vr") || N.SpecId == TEXT("visionos-ar"))
				{
					N.ArtCraftMesh = TEXT("vux_prim_curved_visor");
				}
				double CornerR = 0.8;
				if ((*GeomObj)->TryGetNumberField(TEXT("corner_radius"), CornerR))
				{
					N.CornerRadius = CornerR;
				}
			}
			else
			{
				N.PrimitiveGeom = TEXT("TextOnly");
			}

			if (const TSharedPtr<FJsonObject>* MatObj = nullptr; Obj->TryGetObjectField(TEXT("material"), MatObj) && MatObj)
			{
				if (const TSharedPtr<FJsonObject>* FillObj = nullptr; (*MatObj)->TryGetObjectField(TEXT("fill"), FillObj) && FillObj)
				{
					if (const TSharedPtr<FJsonObject>* ColObj = nullptr; (*FillObj)->TryGetObjectField(TEXT("color"), ColObj) && ColObj)
					{
						N.Fill = ParseVuxOklchObj(*ColObj);
					}
				}
				if (const TSharedPtr<FJsonObject>* StrokeObj = nullptr; (*MatObj)->TryGetObjectField(TEXT("stroke"), StrokeObj) && StrokeObj)
				{
					if (const TSharedPtr<FJsonObject>* ColObj = nullptr; (*StrokeObj)->TryGetObjectField(TEXT("color"), ColObj) && ColObj)
					{
						N.Stroke = ParseVuxOklchObj(*ColObj);
					}
				}
			}

			if (const TSharedPtr<FJsonObject>* TxtObj = nullptr; Obj->TryGetObjectField(TEXT("text"), TxtObj) && TxtObj)
			{
				(*TxtObj)->TryGetStringField(TEXT("content"), N.Label);
				if (const TSharedPtr<FJsonObject>* ColObj = nullptr; (*TxtObj)->TryGetObjectField(TEXT("color"), ColObj) && ColObj)
				{
					N.TextColor = ParseVuxOklchObj(*ColObj);
				}
			}
			else
			{
				N.Label = TEXT("");
				N.TextColor = Theme ? Theme->Text : FVuxColorToken();
			}

			OutDoc.Nodes.Add(MoveTemp(N));
		}
	}

	OutDoc.NextNodeId = MaxId + 1;
	OutDoc.SelectedNodeId = OutDoc.Nodes.Num() > 0 ? OutDoc.Nodes[0].Id : -1;
	return true;
}

void FVuxCatalogLoader::ApplyThemeToDocument(FVuxSceneDocument& Doc, const FVuxThemeEntry& Theme)
{
	Doc.ActiveThemeId = Theme.Id;
	Doc.Background = Theme.Bg;
	for (int32 i = 0; i < Doc.Nodes.Num(); ++i)
	{
		FVuxCanvasNode& N = Doc.Nodes[i];
		N.ShaderPreset = Theme.ShaderPreset;
		const bool bPrimary = (N.bFocusable && (i % 2 == 0));
		N.Fill = bPrimary ? Theme.Primary : Theme.Surface;
		N.Stroke = Theme.Border;
		N.TextColor = bPrimary ? Theme.Bg : Theme.Text;
	}
}
