//! Permanent Adversarial Boundary, Conditioning & Stress Probes (`GATE2_CHALLENGER`).

use std::process::Command;
use std::time::Instant;

use vux_bsp::StiefelFrame;
use vux_math::splat::GaussianSplat3D;
use vux_math::{
    LambOseenVortexField, MotionProfile, OklchColor, PlummerGravityField, Vec3, VectorField3D,
    WendlandCursorField, trace_streamline_rk4,
};
use vux_present3d::{
    InspectorTab, Present3dApp, Present3dMsg, PresentationChoreographer, PresentationDeckGraph,
    StageRenderParams, render_presentation_stage,
};
use vux_runtime::keymap::{KeyCode, Modifiers};
use vux_runtime::prelude::*;
use vux_runtime::scene::VectorDrawCmd;
use vux_semantic::cinematics::{
    CameraKeyframe, CameraPose3D, CameraTrajectory, CameraTrajectoryKind, ChoreographyClock,
    PerceptualFocusRig,
};
use vux_semantic::dataviz::{
    Analytical3DScene, DataSeriesSpec, IntervalHierarchySpan, project_scene_to_vector_canvas,
};
use vux_semantic::error::SemDiagCode;
use vux_semantic::forms::{
    FieldSpec, FieldValue, FormModel, PatternSpec, SemanticFieldKind, TransitionGuard,
    ValidationRule, WizardFsm, WizardStepSpec, WizardStepStatus, WizardTransition,
};
use vux_semantic::gate::{
    verify_semantic_dataviz, verify_semantic_focus_trap, verify_semantic_form,
    verify_semantic_grid, verify_semantic_motion,
};
use vux_semantic::layout::{
    GridItemSpec, GridSpec, ResponsiveValue, lower_grid_to_element, solve_responsive_grid,
};
use vux_semantic::navigation::{FocusTrapStack, SpatialNodeId, UndoStack};
use vux_semantic::SemError;
use vux_viz3d::{
    AlertSeverity, BigDataChartKind, BigDataPipeline, TelemetrySample, TelemetryServiceNode,
    Viz3dApp, Viz3dMode, Viz3dMsg,
};
use vux_web::{WebMsg, WebReplacementApp};

struct CustomGridApp {
    spec: GridSpec,
    items: Vec<GridItemSpec>,
}

impl VuxApp for CustomGridApp {
    type Message = ();
    fn view(&self, ctx: &ViewContext<'_>) -> Element {
        let children: Vec<Element> = self
            .items
            .iter()
            .map(|it| {
                card()
                    .key(&it.key)
                    .min_size(24.0, it.min_height as f32)
                    .child(text(&it.key))
            })
            .collect();
        lower_grid_to_element(&self.spec, &self.items, children, ctx.viewport_w as f64)
            .expect("custom grid must lower")
    }
    fn update(&mut self, _msg: Self::Message, _cmds: &mut CommandQueue<Self::Message>) {}
}

#[test]
fn adv_01_grid_offsets_orders_viewport_extremes_and_retained_taffy() {
    let spec = GridSpec {
        columns: 8,
        gutter_x: 16.0,
        gutter_y: 16.0,
        ..GridSpec::default()
    };

    // (a) columns = 8, offset = 7, span = 1 -> valid at col_start = 8
    let items_7_1 = vec![GridItemSpec {
        key: String::from("edge_7_1"),
        span: ResponsiveValue::new(1),
        offset: ResponsiveValue::new(7),
        order: ResponsiveValue::new(0),
        min_height: 40.0,
    }];
    let solved_7_1 =
        solve_responsive_grid(&spec, &items_7_1, 1280.0).expect("offset=7,span=1 valid");
    assert_eq!(solved_7_1[0].col_start, 8);
    assert_eq!(solved_7_1[0].col_span, 1);

    let h71 = AppTestHarness::new(
        CustomGridApp {
            spec: spec.clone(),
            items: items_7_1,
        },
        1280,
        720,
    );
    let r71 = h71.rect_of_key("edge_7_1").expect("edge_7_1 rect");
    assert!((r71.w as f64 - solved_7_1[0].w).abs() <= 0.5);
    assert!((r71.x as f64 - solved_7_1[0].x).abs() <= 0.5);

    // (b) offset = 7, span = 2 -> rejected
    let items_7_2 = vec![GridItemSpec {
        key: String::from("bad_7_2"),
        span: ResponsiveValue::new(2),
        offset: ResponsiveValue::new(7),
        order: ResponsiveValue::new(0),
        min_height: 40.0,
    }];
    assert!(matches!(
        solve_responsive_grid(&spec, &items_7_2, 1280.0),
        Err(SemError::InvalidConstraint { .. })
    ));

    // (c) Negative order & equal order ties + multi-item offset on same row
    let items_order = vec![
        GridItemSpec {
            key: String::from("tie_a"),
            span: ResponsiveValue::new(2),
            offset: ResponsiveValue::new(0),
            order: ResponsiveValue::new(0),
            min_height: 40.0,
        },
        GridItemSpec {
            key: String::from("neg_first"),
            span: ResponsiveValue::new(2),
            offset: ResponsiveValue::new(1),
            order: ResponsiveValue::new(-10),
            min_height: 40.0,
        },
        GridItemSpec {
            key: String::from("tie_b"),
            span: ResponsiveValue::new(2),
            offset: ResponsiveValue::new(1),
            order: ResponsiveValue::new(0),
            min_height: 40.0,
        },
    ];
    let solved_order =
        solve_responsive_grid(&spec, &items_order, 1280.0).expect("negative & tied order");
    assert_eq!(solved_order[0].key, "neg_first");
    assert_eq!(solved_order[0].col_start, 2);
    assert_eq!(solved_order[1].key, "tie_a");
    assert_eq!(solved_order[1].col_start, 4);
    assert_eq!(solved_order[2].key, "tie_b");
    assert_eq!(solved_order[2].col_start, 7);

    let ho = AppTestHarness::new(
        CustomGridApp {
            spec: spec.clone(),
            items: items_order,
        },
        1280,
        720,
    );
    let r_neg = ho.rect_of_key("neg_first").unwrap();
    let r_ta = ho.rect_of_key("tie_a").unwrap();
    let r_tb = ho.rect_of_key("tie_b").unwrap();
    assert!(r_neg.x < r_ta.x && r_ta.x < r_tb.x);
    assert!((r_neg.x as f64 - solved_order[0].x).abs() <= 0.5);
    assert!((r_ta.x as f64 - solved_order[1].x).abs() <= 0.5);
    assert!((r_tb.x as f64 - solved_order[2].x).abs() <= 0.5);

    // (d) viewport_w = 0.0, -0.0, NaN, Inf, -Inf
    for bad_vw in [0.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(solve_responsive_grid(&spec, &items_7_2[..0], bad_vw).is_err());
    }

    // (e) Rapidly toggling 1440 -> 390 -> 1440 with RetainedTaffy (`node_layout_fingerprint`)
    let mut h_web = AppTestHarness::new(WebReplacementApp::new(), 1440, 900);
    let alpha_1440_before = h_web.rect_of_key("kpi_alpha").unwrap();
    let beta_1440_before = h_web.rect_of_key("kpi_beta").unwrap();
    let gamma_1440_before = h_web.rect_of_key("kpi_gamma").unwrap();
    let container_1440_before = h_web.rect_of_key("web_container").unwrap();

    for _ in 0..5 {
        h_web.set_viewport(390, 844);
        let alpha_390 = h_web.rect_of_key("kpi_alpha").unwrap();
        let beta_390 = h_web.rect_of_key("kpi_beta").unwrap();
        assert!((alpha_390.w - 390.0).abs() <= 0.5);
        assert!(alpha_390.y < beta_390.y);

        h_web.set_viewport(1440, 900);
        assert_eq!(alpha_1440_before, h_web.rect_of_key("kpi_alpha").unwrap());
        assert_eq!(beta_1440_before, h_web.rect_of_key("kpi_beta").unwrap());
        assert_eq!(gamma_1440_before, h_web.rect_of_key("kpi_gamma").unwrap());
        assert_eq!(
            container_1440_before,
            h_web.rect_of_key("web_container").unwrap()
        );
    }
}

#[test]
fn adv_02_forms_utf8_emoji_bounds_masking_and_undostack() {
    let mut form = FormModel::new(vec![
        FieldSpec::new(
            "handle",
            "Handle",
            SemanticFieldKind::Text,
            FieldValue::Text(String::new()),
        )
        .rule(ValidationRule::Required)
        .rule(ValidationRule::MinLen(2))
        .rule(ValidationRule::MaxLen(4)),
        FieldSpec::new(
            "secret",
            "Secret",
            SemanticFieldKind::MaskedSecret,
            FieldValue::Text(String::from("P@ss🦀🔥99")),
        )
        .rule(ValidationRule::Required)
        .rule(ValidationRule::MinLen(8))
        .rule(ValidationRule::Pattern(PatternSpec::MinComplexity {
            min_upper: 1,
            min_lower: 1,
            min_digit: 1,
        })),
    ])
    .unwrap();

    form.set_value("handle", FieldValue::Text(String::from("🦀")))
        .unwrap();
    assert!(form.get("handle").unwrap().validity.too_short);
    assert!(!form.is_valid());

    form.set_value("handle", FieldValue::Text(String::from("🦀🔥🚀✨")))
        .unwrap();
    assert!(!form.get("handle").unwrap().validity.too_long);
    assert!(form.is_valid());

    form.set_value("handle", FieldValue::Text(String::from("🦀🔥🚀✨🎯")))
        .unwrap();
    assert!(form.get("handle").unwrap().validity.too_long);

    form.set_value("handle", FieldValue::Text(String::from("ok")))
        .unwrap();
    assert!(verify_semantic_form(&form, None).passed);

    // UndoStack capacity boundaries (min 128)
    let mut undo = UndoStack::new(0);
    assert_eq!(undo.capacity(), 128);
    for i in 0..135 {
        undo.push(i);
    }
    assert_eq!(undo.len(), 128);
    assert_eq!(undo.cursor(), 128);
    let mut count = 0;
    while undo.undo().is_some() {
        count += 1;
    }
    assert_eq!(count, 128);
    assert!(!undo.can_undo());
    assert_eq!(undo.undo(), None);
    assert_eq!(undo.redo(), Some(&7));
    undo.push(999);
    assert!(!undo.can_redo());
    assert_eq!(undo.len(), 2);
}

#[test]
fn adv_03_3dviz_singularities_zero_variance_stiefel_and_50k_stability() {
    let plummer = PlummerGravityField::new(Vec3::ZERO, 2.4, 0.45).unwrap();
    assert!(plummer.evaluate(Vec3::ZERO).unwrap().is_finite());
    let ps = trace_streamline_rk4(&plummer, Vec3::ZERO, 0.18, 0.02, 16).unwrap();
    assert!(ps.iter().all(|b| b.p0.is_finite() && b.p3.is_finite()));

    let vortex = LambOseenVortexField::new(Vec3::ZERO, Vec3::Y, 3.2, 0.35).unwrap();
    assert!(vortex.evaluate(Vec3::ZERO).unwrap().is_finite());
    let vs = trace_streamline_rk4(&vortex, Vec3::ZERO, 0.18, 0.02, 16).unwrap();
    assert!(vs.iter().all(|b| b.p0.is_finite() && b.p3.is_finite()));

    let wendland = WendlandCursorField::new(Vec3::ZERO, 2.5, 2.5).unwrap();
    assert!(wendland.evaluate(Vec3::ZERO).unwrap().is_finite());

    let const_rows = vec![42.0_f64; 100 * 6];
    let sf_const = StiefelFrame::from_pca(&const_rows, 100, 6).expect("constant PCA fallback");
    assert!(sf_const.orthonormality_error() <= 1e-12);
    let bd_const = BigDataPipeline::ingest_flat_records(&const_rows, 100, 6)
        .expect("BigDataPipeline must handle zero-variance constant columns");
    let sc_const = bd_const
        .build_scene(
            BigDataChartKind::Scatter3D,
            Analytical3DScene::default().camera,
            0.2,
            128,
        )
        .expect("build_scene on zero-variance dataset");
    assert!(verify_semantic_dataviz(&sc_const, 640.0, 480.0).passed);

    let mut h_viz = AppTestHarness::new(Viz3dApp::new_with_dataset_size(50_000), 1280, 800);
    h_viz.send(Viz3dMsg::SetMode(Viz3dMode::BigData));
    let _ = h_viz.render_solid();
    let t0 = Instant::now();
    for _ in 0..20 {
        h_viz.send(Viz3dMsg::OrbitDelta {
            dyaw: 0.08,
            dpitch: 0.01,
        });
        h_viz.recompute_layout();
        let out = h_viz.render_solid();
        assert_eq!(out.rgba8.len(), 1280 * 800 * 4);
    }
    let avg_50k_ms = t0.elapsed().as_secs_f64() * 1000.0 / 20.0;
    assert!(avg_50k_ms.is_finite());
    #[cfg(not(debug_assertions))]
    assert!(
        avg_50k_ms < 16.67,
        "50k 20-frame avg {avg_50k_ms:.2} ms >= 16.67 ms"
    );
}

#[test]
fn adv_04_present3d_collinear_catmull_kp4_rapid_state_and_wireframe() {
    let p_a = CameraPose3D {
        eye: Vec3::new(0.0, 0.0, 5.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: 1.0,
    };
    let p_b = CameraPose3D {
        eye: Vec3::new(0.0, 0.0, 5.0),
        target: Vec3::new(2.0, 0.0, 0.0),
        up: Vec3::Y,
        fov_y_rad: 1.0,
    };
    let p_c = CameraPose3D {
        eye: Vec3::new(4.0, 0.0, 5.0),
        target: Vec3::new(2.0, 0.0, 0.0),
        up: Vec3::Y,
        fov_y_rad: 1.0,
    };
    let traj = CameraTrajectory::new(
        CameraTrajectoryKind::CatmullRom,
        vec![
            CameraKeyframe::new(0.0, p_a).unwrap(),
            CameraKeyframe::new(0.5, p_b).unwrap(),
            CameraKeyframe::new(1.0, p_c).unwrap(),
        ],
    )
    .unwrap();
    for i in 0..=20 {
        let s = traj
            .sample((i as f64) / 20.0)
            .expect("duplicate-waypoint CatmullRom sample");
        assert!(s.eye.is_finite() && s.target.is_finite() && s.up.is_finite());
    }

    let mut rig = PerceptualFocusRig::default();
    rig.display.motion_profile = MotionProfile::Still;
    assert!(!verify_semantic_motion(&rig, Some(&traj), 0.25, false).passed);
    let mut clock = ChoreographyClock::new(MotionProfile::Full, true);
    clock.override_profile = Some(MotionProfile::Full);
    assert_eq!(clock.effective_profile(), MotionProfile::Reduce);
    assert!(clock.parallax_scale() <= 0.3 + 1e-12);

    let mut choreo = PresentationChoreographer::new(p_a, MotionProfile::Full, false).unwrap();
    choreo.clock.override_profile = Some(MotionProfile::Still);
    assert_eq!(choreo.effective_profile(), MotionProfile::Still);
    assert_eq!(choreo.parallax_scale(), 0.0);

    let mut h = AppTestHarness::new(Present3dApp::new().unwrap(), 1280, 800);
    h.send(Present3dMsg::Next);
    h.send(Present3dMsg::Branch);
    assert_eq!(h.app().navigator.current.as_str(), "branch_telemetry");
    h.send(Present3dMsg::GoBack);
    h.send(Present3dMsg::DrillDown);
    assert_eq!(h.app().navigator.current.as_str(), "detail_bsp_xray");

    h.send(Present3dMsg::SetInspectorTab(InspectorTab::Author));
    assert!(h.click_key("btn_author_add_node"));
    h.send(Present3dMsg::NavigateTo(
        "authored_node".into(),
        vux_semantic::EdgeKind::Branch,
    ));
    assert_eq!(h.app().navigator.current.as_str(), "authored_node");
    h.send(Present3dMsg::UndoAuthor);
    assert!(h.app().graph.node(&h.app().navigator.current).is_some());
    h.send(Present3dMsg::RedoAuthor);
    h.send(Present3dMsg::Overview);
    assert!(h.app().choreographer.overview_mode);
    h.send(Present3dMsg::Overview);
    assert!(!h.app().choreographer.overview_mode);

    let solid = h.render_solid().to_png_bytes().unwrap();
    h.press_key(KeyCode::Char('w'), Modifiers::primary());
    let wire = h.render_wireframe().to_png_bytes().unwrap();
    assert_ne!(solid, wire);

    let cmds_s = render_presentation_stage(
        &h.app().graph,
        &h.app().choreographer,
        &h.app().navigator.current,
        StageRenderParams {
            zoom: 1.0,
            pointer_u: 100.0,
            pointer_v: 100.0,
            width: 800.0,
            height: 600.0,
            wireframe: false,
        },
    )
    .unwrap();
    let cmds_w = render_presentation_stage(
        &h.app().graph,
        &h.app().choreographer,
        &h.app().navigator.current,
        StageRenderParams {
            zoom: 1.0,
            pointer_u: 100.0,
            pointer_v: 100.0,
            width: 800.0,
            height: 600.0,
            wireframe: true,
        },
    )
    .unwrap();
    assert_ne!(cmds_s, cmds_w);
}

#[test]
fn adv_05_p0_cli_demo_dogfood_and_canvas_clip_bounds() {
    // P0-1: Dogfood the compiled `vux` CLI binary (`vux demo <web|viz3d|present3d>`).
    let bin = env!("CARGO_BIN_EXE_vux");
    let tmp = std::env::temp_dir().join("vux_adv_05_demo_proofs");
    let _ = std::fs::create_dir_all(&tmp);

    for (domain, extra_args) in [
        ("web", vec!["--width", "1280", "--height", "800"]),
        (
            "viz3d",
            vec![
                "--mode",
                "bigdata",
                "--dataset-size",
                "1200",
                "--width",
                "1280",
                "--height",
                "800",
            ],
        ),
        (
            "present3d",
            vec!["--mode", "live3d", "--width", "1280", "--height", "800"],
        ),
    ] {
        let png_path = tmp.join(format!("{domain}.png"));
        let svg_path = tmp.join(format!("{domain}.svg"));
        let mut cmd = Command::new(bin);
        cmd.arg("demo").arg(domain);
        for a in extra_args {
            cmd.arg(a);
        }
        cmd.arg("--snapshot")
            .arg(&png_path)
            .arg("--svg")
            .arg(&svg_path);
        let output = cmd.output().expect("spawn vux demo");
        assert!(
            output.status.success(),
            "vux demo {domain} failed: stderr={}",
            String::from_utf8_lossy(&output.stderr)
        );
        let png = std::fs::read(&png_path).expect("read demo png");
        assert!(png.len() > 2048 && &png[..8] == b"\x89PNG\r\n\x1a\n");
        let svg = std::fs::read_to_string(&svg_path).expect("read demo svg");
        assert!(svg.contains("<svg") && !svg.contains("<text") && !svg.contains("<image"));
        let _ = std::fs::remove_file(&png_path);
        let _ = std::fs::remove_file(&svg_path);
    }
    let _ = std::fs::remove_dir(&tmp);

    // P0-2: Verify VectorCanvas SVG clipping & raster border integrity (zero bleed outside canvas rect).
    let mut h_viz = AppTestHarness::new(Viz3dApp::new_with_dataset_size(1_200), 1280, 800);
    h_viz.send(Viz3dMsg::SetMode(Viz3dMode::BigData));
    h_viz.send(Viz3dMsg::ZoomIn);
    h_viz.send(Viz3dMsg::ZoomIn);
    h_viz.send(Viz3dMsg::ZoomIn);
    let canvas_rect = h_viz.rect_of_key("viz_canvas").expect("viz_canvas rect");
    let frame = h_viz.render_solid();

    // Check top border scanline right above canvas interior (`y = canvas_rect.y - 2`):
    // must NOT contain bright cyan/green/yellow data strokes leaking above the canvas.
    let above_y = (canvas_rect.y as i32 - 3).clamp(0, 799) as usize;
    let x0 = (canvas_rect.x as usize + 8).min(1279);
    let x1 = ((canvas_rect.x + canvas_rect.w) as usize).saturating_sub(8).min(1279);
    let mut bright_leak_px = 0usize;
    for x in x0..x1 {
        let idx = (above_y * 1280 + x) * 4;
        let (r, g, b) = (frame.rgba8[idx], frame.rgba8[idx + 1], frame.rgba8[idx + 2]);
        if r > 120 || g > 140 || b > 180 {
            bright_leak_px += 1;
        }
    }
    assert_eq!(
        bright_leak_px, 0,
        "VectorCanvas leaked {bright_leak_px} bright pixels above top border y={above_y}"
    );

    // Verify Tier-0 SVG lowers no coordinates outside viewport bounds [0..1280, 0..800].
    let svg = h_viz.export_tier0_svg(false);
    assert!(!svg.contains("<text") && !svg.contains("<image"));
    assert!(
        !svg.contains("NaN") && !svg.contains("inf"),
        "Tier-0 SVG contains non-finite coordinates"
    );
}

#[test]
fn adv_06_p0_form_labels_wizard_validation_and_custom_rules() {
    // P0-3: SingleChoice and Numeric fields MUST render visible `lbl_<id>` text labels.
    let h_web = AppTestHarness::new(WebReplacementApp::new(), 1280, 800);
    assert!(
        h_web.tree().find_by_key("lbl_plan_tier").is_some(),
        "WebReplacementApp missing visible SingleChoice label lbl_plan_tier"
    );
    let h_viz = AppTestHarness::new(Viz3dApp::new_with_dataset_size(400), 1280, 800);
    for key in ["lbl_amplitude", "lbl_frequency", "lbl_alert_threshold"] {
        assert!(
            h_viz.tree().find_by_key(key).is_some(),
            "Viz3dApp missing visible Numeric label {key}"
        );
    }

    // P0-6: WizardFsm::advance MUST NOT bypass current-step validation when FieldEquals guard matches.
    let mut form = FormModel::new(vec![
        FieldSpec::new(
            "email",
            "Email",
            SemanticFieldKind::Text,
            FieldValue::Text(String::new()),
        )
        .rule(ValidationRule::Required)
        .rule(ValidationRule::Pattern(PatternSpec::EmailShape))
        .step("account"),
        FieldSpec::new(
            "plan_tier",
            "Tier",
            SemanticFieldKind::SingleChoice {
                options: vec![String::from("Starter"), String::from("Enterprise")],
            },
            FieldValue::OptionIndex(Some(1)),
        )
        .step("account"),
        FieldSpec::new(
            "compliance_code",
            "Compliance",
            SemanticFieldKind::Text,
            FieldValue::Text(String::from("iso-27001")),
        )
        .step("compliance"),
    ])
    .unwrap();
    let mut wiz = WizardFsm::new(
        vec![
            WizardStepSpec {
                id: String::from("account"),
                title: String::from("Account"),
                field_ids: vec![String::from("email"), String::from("plan_tier")],
                dependent_steps: vec![String::from("compliance")],
            },
            WizardStepSpec {
                id: String::from("compliance"),
                title: String::from("Compliance"),
                field_ids: vec![String::from("compliance_code")],
                dependent_steps: Vec::new(),
            },
        ],
        vec![WizardTransition {
            from: String::from("account"),
            to: String::from("compliance"),
            guard: TransitionGuard::FieldEquals {
                field_id: String::from("plan_tier"),
                expected: FieldValue::OptionIndex(Some(1)),
            },
        }],
        "account",
    )
    .unwrap();

    // Email is empty (invalid!) even though plan_tier == Enterprise matches FieldEquals guard.
    assert!(
        wiz.advance(&mut form).is_err(),
        "WizardFsm::advance bypassed invalid step"
    );
    assert_eq!(wiz.current_step(), "account");
    assert_eq!(wiz.status("account"), Some(WizardStepStatus::Active));

    // Fix email -> advance now succeeds to compliance!
    form.set_value("email", FieldValue::Text(String::from("ops@vectorux.dev")))
        .unwrap();
    let next = wiz.advance(&mut form).expect("valid step advances");
    assert_eq!(next, "compliance");

    // P1: ValidationRule::Custom evaluates real predicates (not a no-op).
    let mut custom_form = FormModel::new(vec![
        FieldSpec::new(
            "slug",
            "Slug",
            SemanticFieldKind::Text,
            FieldValue::Text(String::from("bad slug")),
        )
        .rule(ValidationRule::Custom {
            code: String::from("no_spaces"),
            message: String::from("Spaces are forbidden"),
        })
        .rule(ValidationRule::Custom {
            code: String::from("prefix:vux-"),
            message: String::from("Must start with vux-"),
        }),
    ])
    .unwrap();
    assert!(!custom_form.is_valid());
    custom_form
        .set_value("slug", FieldValue::Text(String::from("vux-prod")))
        .unwrap();
    assert!(custom_form.is_valid());
}

#[test]
fn adv_07_p0_3d_polygons_splats_nearest_cull_and_cpu_splat_viewport() {
    // P0-4: ExplicitSurface3D, Bar3D, QuadPanel emit filled VectorDrawCmd::Polygon commands.
    let mut scene = Analytical3DScene::default();
    scene.series.push(DataSeriesSpec::ExplicitSurface3D {
        id: String::from("surf"),
        rows: 4,
        cols: 4,
        grid: (0..16)
            .map(|i| {
                let r = (i / 4) as f64 - 1.5;
                let c = (i % 4) as f64 - 1.5;
                Vec3::new(c, 0.25 * (r * c), r)
            })
            .collect(),
        color: OklchColor::new(0.75, 0.14, 2.4, 1.0),
    });
    scene.series.push(DataSeriesSpec::Bar3D {
        id: String::from("bars"),
        bars: vec![(
            Vec3::new(0.0, 0.0, 0.0),
            [0.6, 1.2, 0.6],
            OklchColor::new(0.72, 0.14, 0.9, 1.0),
        )],
    });
    scene.series.push(DataSeriesSpec::IntervalHierarchySpan(vec![
        IntervalHierarchySpan {
            id: String::from("root"),
            label: String::from("gateway"),
            depth: 0,
            start: 1000.0,
            duration: 42.0,
            value: 42.0,
            status_norm: 0.25,
        },
    ]));
    let cmds = project_scene_to_vector_canvas(&scene, 640.0, 480.0, false).unwrap();
    let filled_polys = cmds
        .iter()
        .filter(|c| matches!(c, VectorDrawCmd::Polygon { fill: Some(_), .. }))
        .count();
    assert!(
        filled_polys >= 10,
        "Expected >= 10 filled 3D VectorDrawCmd::Polygon patches, got {filled_polys}"
    );
    assert!(
        cmds.iter().any(|c| matches!(c, VectorDrawCmd::Text { text, .. } if text.contains("gateway"))),
        "Expected IntervalHierarchySpan VectorDrawCmd::Text label"
    );

    // P0-4: Present3dApp renders actual slide title & bullets inside 3D slide cards via VectorDrawCmd::Text.
    let app = Present3dApp::new().unwrap();
    let stage_cmds = render_presentation_stage(
        &app.graph,
        &app.choreographer,
        &app.navigator.current,
        StageRenderParams {
            zoom: 1.0,
            pointer_u: 0.0,
            pointer_v: 0.0,
            width: 900.0,
            height: 600.0,
            wireframe: false,
        },
    )
    .unwrap();
    let text_labels: Vec<&str> = stage_cmds
        .iter()
        .filter_map(|c| match c {
            VectorDrawCmd::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        text_labels
            .iter()
            .any(|t| t.contains("Spatial Graph Architecture"))
            && text_labels.len() >= 10,
        "Present3d stage missing diegetic 3D VectorDrawCmd::Text slide copy: {text_labels:?}"
    );

    // P0-7: Nearest-first splat culling retains ALL 52 foreground splats when > 2048 exist.
    let mut splat_scene = Analytical3DScene::default();
    splat_scene.camera.eye = Vec3::new(0.0, 0.0, 10.0);
    splat_scene.camera.target = Vec3::ZERO;
    // Push 2,048 distant background splats at z = -50.0 (depth = 60.0), colored dark blue.
    for i in 0..2048 {
        splat_scene.splats.push(
            GaussianSplat3D::new_normalized(
                Vec3::new(((i % 64) as f64 - 32.0) * 0.1, ((i / 64) as f64 - 16.0) * 0.1, -50.0),
                Vec3::new(0.08, 0.08, 0.08),
                [1.0, 0.0, 0.0, 0.0],
                0.7,
                OklchColor::new(0.45, 0.08, 4.5, 1.0),
                0,
                0,
                1,
            )
            .unwrap(),
        );
    }
    // Push 52 close foreground splats at z = +5.0 (depth = 5.0), bright red/orange.
    for i in 0..52 {
        splat_scene.splats.push(
            GaussianSplat3D::new_normalized(
                Vec3::new((i as f64 - 26.0) * 0.05, 0.0, 5.0),
                Vec3::new(0.25, 0.25, 0.25),
                [1.0, 0.0, 0.0, 0.0],
                0.95,
                OklchColor::new(0.82, 0.18, 0.5, 1.0),
                0,
                0,
                2,
            )
            .unwrap(),
        );
    }
    let sp_cmds = project_scene_to_vector_canvas(&splat_scene, 800.0, 600.0, false).unwrap();
    // Foreground splats (depth=5.0, scale=0.25) project to large radius (> 12 px),
    // emitting 52 stroked cores + 52 outer translucent halos, whereas background splats
    // (depth=60.0, scale=0.08) project to small radius (< 4 px).
    let fg_cores = sp_cmds
        .iter()
        .filter(|c| matches!(c, VectorDrawCmd::Circle { r, stroke: Some(_), .. } if *r >= 10.0))
        .count();
    let fg_halos = sp_cmds
        .iter()
        .filter(|c| matches!(c, VectorDrawCmd::Circle { r, stroke: None, .. } if *r >= 14.0))
        .count();
    assert_eq!(
        fg_cores, 52,
        "Nearest-first splat cull dropped foreground splat cores: retained {fg_cores}/52"
    );
    assert_eq!(
        fg_halos, 52,
        "Nearest-first splat cull dropped foreground splat halos: retained {fg_halos}/52"
    );

    // P0-5: CPU analytical SplatViewport fallback renders colorful non-black splats in Viz3dApp BigData mode.
    let mut h_viz = AppTestHarness::new(Viz3dApp::new_with_dataset_size(1_200), 1280, 800);
    h_viz.send(Viz3dMsg::SetMode(Viz3dMode::BigData));
    let sp_rect = h_viz
        .rect_of_key("viz_splat_viewport")
        .expect("viz_splat_viewport rect");
    let frame = h_viz.render_solid();
    let mut colorful_px = 0usize;
    let y0 = (sp_rect.y as usize + 6).min(799);
    let y1 = ((sp_rect.y + sp_rect.h) as usize).saturating_sub(6).min(799);
    let x0 = (sp_rect.x as usize + 6).min(1279);
    let x1 = ((sp_rect.x + sp_rect.w) as usize).saturating_sub(6).min(1279);
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = (y * 1280 + x) * 4;
            let (r, g, b) = (frame.rgba8[idx], frame.rgba8[idx + 1], frame.rgba8[idx + 2]);
            let spread = r.max(g).max(b) - r.min(g).min(b);
            if spread >= 25 && (r > 60 || g > 60 || b > 60) {
                colorful_px += 1;
            }
        }
    }
    assert!(
        colorful_px >= 150,
        "SplatViewport CPU fallback rendered blank/monochrome interior (colorful_px={colorful_px})"
    );
}

#[test]
fn adv_08_p0_gate_hardening_motion_target_size_and_password_mask() {
    // P0-8: verify_semantic_motion enforces parallax caps for Full (<=200), Reduce (<=60), Still (==0).
    let mut rig = PerceptualFocusRig::default();
    rig.display.motion_profile = MotionProfile::Full;
    assert!(verify_semantic_motion(&rig, None, 150.0, false).passed);
    assert!(!verify_semantic_motion(&rig, None, 9999.0, false).passed);
    rig.display.motion_profile = MotionProfile::Reduce;
    assert!(verify_semantic_motion(&rig, None, 50.0, false).passed);
    assert!(!verify_semantic_motion(&rig, None, 120.0, false).passed);

    // P0-9: verify_semantic_grid emits TargetSizeViolation when min_height < 24 px.
    let spec = GridSpec {
        columns: 8,
        ..GridSpec::default()
    };
    let tiny = vec![GridItemSpec {
        key: String::from("tiny_btn"),
        span: ResponsiveValue::new(4),
        offset: ResponsiveValue::new(0),
        order: ResponsiveValue::new(0),
        min_height: 4.0,
    }];
    let grid_rep = verify_semantic_grid(&spec, &tiny, 1280.0);
    assert!(!grid_rep.passed);
    assert!(
        grid_rep
            .violations
            .iter()
            .any(|v| v.code == SemDiagCode::TargetSizeViolation),
        "Expected TargetSizeViolation, got {:?}",
        grid_rep.violations
    );

    // P0-9: verify_semantic_form enforces MaskedSecret AccessKit bullet masking.
    let form = FormModel::new(vec![FieldSpec::new(
        "pw",
        "Password",
        SemanticFieldKind::MaskedSecret,
        FieldValue::Text(String::from("TopSecret99!")),
    )])
    .unwrap();
    assert!(verify_semantic_form(&form, None).passed);

    // P1: verify_semantic_focus_trap detects open modal without active FocusTrapStack entry.
    let mut h_web = AppTestHarness::new(WebReplacementApp::new(), 1280, 800);
    h_web.send(WebMsg::TogglePalette);
    assert!(verify_semantic_focus_trap(h_web.tree(), &h_web.app().focus_traps).passed);
    let empty_traps = FocusTrapStack::new();
    assert!(!verify_semantic_focus_trap(h_web.tree(), &empty_traps).passed);
}

#[test]
fn adv_09_p0_live_telemetry_ingestion_deck_delete_and_json_roundtrip() {
    // P0-10a: TelemetryStreamModel public external ingestion API + reactive Signal<u64>.
    let mut h_viz = AppTestHarness::new(Viz3dApp::new_with_dataset_size(400), 1280, 800);
    h_viz.send(Viz3dMsg::SetMode(Viz3dMode::Telemetry));
    let v0 = h_viz.app().telemetry.stream_signal.get();
    h_viz.send(Viz3dMsg::IngestTelemetrySample(TelemetrySample {
        tick: 999,
        timestamp_ms: 999_000,
        cpu_pct: 77.5,
        p99_latency_ms: 142.0,
        throughput_rps: 2800.0,
        err_rate_pct: 1.8,
    }));
    let v1 = h_viz.app().telemetry.stream_signal.get();
    assert!(v1 > v0, "IngestTelemetrySample must increment stream_signal");
    assert_eq!(h_viz.app().telemetry.samples.iter().last().unwrap().tick, 999);

    h_viz
        .app_mut()
        .telemetry
        .ingest_spans(vec![
            IntervalHierarchySpan {
                id: String::from("trace_root"),
                label: String::from("rpc.gateway"),
                depth: 0,
                start: 1000.0,
                duration: 85.0,
                value: 85.0,
                status_norm: 0.4,
            },
            IntervalHierarchySpan {
                id: String::from("trace_db"),
                label: String::from("db.query"),
                depth: 1,
                start: 1015.0,
                duration: 55.0,
                value: 55.0,
                status_norm: 0.7,
            },
        ])
        .unwrap();
    assert_eq!(h_viz.app().telemetry.spans.len(), 2);

    h_viz
        .app_mut()
        .telemetry
        .upsert_service_node(TelemetryServiceNode {
            id: String::from("ml_worker"),
            label: String::from("ML Worker"),
            pos: Vec3::new(0.0, 2.2, 0.0),
            load_norm: 0.91,
            latency_ms: 145.0,
            severity: AlertSeverity::Critical,
        })
        .unwrap();
    assert!(h_viz.app().telemetry.nodes.iter().any(|n| n.id == "ml_worker"));

    // P0-10b: PresentationDeckGraph delete node/edge + undo/redo + clean-room JSON SHA-256 parity.
    let mut deck = PresentationDeckGraph::canonical_demo_deck().unwrap();
    let json_before = deck.to_deck_json();
    let parsed = PresentationDeckGraph::from_deck_json(&json_before)
        .expect("from_deck_json roundtrip");
    assert_eq!(
        deck.state_sha256(),
        parsed.state_sha256(),
        "Deck JSON round-trip altered deterministic SHA-256 state hash"
    );

    let count_before = deck.nodes.len();
    let hash_before = deck.state_sha256();
    deck.remove_node(&SpatialNodeId::from("branch_telemetry"))
        .expect("remove_node branch_telemetry");
    assert_eq!(deck.nodes.len(), count_before - 1);
    assert!(deck.undo().unwrap());
    assert_eq!(deck.nodes.len(), count_before);
    assert_eq!(deck.state_sha256(), hash_before);
    assert!(deck.redo().unwrap());
    assert_eq!(deck.nodes.len(), count_before - 1);
}

#[test]
fn adv_10_p1_spring_continuity_focus_restore_palette_guard_and_wireframe() {
    // P1: SpringDriven camera trajectory has zero teleport discontinuity at t = 0.5.
    let p_a = CameraPose3D {
        eye: Vec3::new(0.0, 0.0, 6.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: 1.0,
    };
    let p_b = CameraPose3D {
        eye: Vec3::new(4.0, 1.0, 6.0),
        target: Vec3::new(4.0, 0.0, 0.0),
        up: Vec3::Y,
        fov_y_rad: 1.0,
    };
    let p_c = CameraPose3D {
        eye: Vec3::new(8.0, 0.0, 6.0),
        target: Vec3::new(8.0, 0.0, 0.0),
        up: Vec3::Y,
        fov_y_rad: 1.0,
    };
    let spring_traj = CameraTrajectory::new(
        CameraTrajectoryKind::SpringDriven {
            omega0: 12.0,
            zeta: 0.9,
        },
        vec![
            CameraKeyframe::new(0.0, p_a).unwrap(),
            CameraKeyframe::new(0.5, p_b).unwrap(),
            CameraKeyframe::new(1.0, p_c).unwrap(),
        ],
    )
    .unwrap();
    let s_pre = spring_traj.sample(0.4999).unwrap();
    let s_mid = spring_traj.sample(0.5).unwrap();
    let s_post = spring_traj.sample(0.5001).unwrap();
    assert!(
        (s_mid.eye - s_pre.eye).length() < 0.05 && (s_post.eye - s_mid.eye).length() < 0.05,
        "SpringDriven trajectory teleported across t=0.5: pre={:?} mid={:?} post={:?}",
        s_pre.eye,
        s_mid.eye,
        s_post.eye
    );

    // P1: Real UiTree::focused_node restoration on Escape across all 3 apps.
    let mut h_web = AppTestHarness::new(WebReplacementApp::new(), 1280, 800);
    h_web.click_key("btn_palette");
    assert!(h_web.app().palette_open);
    h_web.press_key(KeyCode::Escape, Modifiers::NONE);
    assert!(!h_web.app().palette_open);
    assert_eq!(
        h_web.tree().focused_node,
        h_web.tree().find_by_key("btn_palette"),
        "WebReplacementApp did not restore real UiTree::focused_node"
    );

    let mut h_viz = AppTestHarness::new(Viz3dApp::new_with_dataset_size(400), 1280, 800);
    h_viz.click_key("btn_palette");
    assert!(h_viz.app().palette_open);
    h_viz.press_key(KeyCode::Escape, Modifiers::NONE);
    assert!(!h_viz.app().palette_open);
    assert_eq!(
        h_viz.tree().focused_node,
        h_viz.tree().find_by_key("btn_palette"),
        "Viz3dApp did not restore real UiTree::focused_node"
    );

    let mut h_pres = AppTestHarness::new(Present3dApp::new().unwrap(), 1280, 800);
    h_pres.click_key("btn_palette");
    assert!(h_pres.app().palette_open);
    // P1: While palette is open, ArrowRight MUST NOT advance slides behind modal!
    let slide_before = h_pres.app().navigator.current.clone();
    h_pres.press_key(KeyCode::ArrowRight, Modifiers::NONE);
    assert_eq!(
        h_pres.app().navigator.current,
        slide_before,
        "Present3dApp leaked ArrowRight navigation while command palette was open"
    );
    h_pres.press_key(KeyCode::Escape, Modifiers::NONE);
    assert!(!h_pres.app().palette_open);
    assert_eq!(
        h_pres.tree().focused_node,
        h_pres.tree().find_by_key("btn_palette"),
        "Present3dApp did not restore real UiTree::focused_node"
    );

    // P1: UndoAuthor prunes deleted node from NavigatorState::history (no dangling stale IDs).
    h_pres.send(Present3dMsg::SetInspectorTab(InspectorTab::Author));
    assert!(h_pres.click_key("btn_author_add_node"));
    h_pres.send(Present3dMsg::NavigateTo(
        "authored_node".into(),
        vux_semantic::EdgeKind::Branch,
    ));
    h_pres.send(Present3dMsg::UndoAuthor);
    assert!(
        !h_pres
            .app()
            .navigator
            .history
            .iter()
            .any(|id| id.as_str() == "authored_node"),
        "UndoAuthor left dangling 'authored_node' inside NavigatorState::history"
    );

    // P1: AppTestHarness::render_wireframe() propagates ctx.wireframe=true without mutating app.wireframe.
    let mut h_wf = AppTestHarness::new(Present3dApp::new().unwrap(), 1280, 800);
    assert!(!h_wf.app().wireframe);
    let f_solid = h_wf.render_solid().to_png_bytes().unwrap();
    let f_wire = h_wf.render_wireframe().to_png_bytes().unwrap();
    assert!(!h_wf.app().wireframe);
    assert_ne!(
        f_solid, f_wire,
        "render_wireframe() failed to propagate ctx.wireframe=true"
    );
}
