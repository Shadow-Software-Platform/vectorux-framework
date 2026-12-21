//! Comprehensive Domain-2 (3D Visualization) Verification Suite (`VUX-SPEC-11` Milestone M2 + Rubric D).

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use vux_bsp::{BspTraverseOrder, RenderBsp3D, VuxbView};
use vux_math::splat::SplatRenderMode;
use vux_math::{
    Aabb3D, Camera3D, LambOseenVortexField, LinearRgba, MaterialStyle, OklchColor, PaintStyle,
    PrimitiveGeom, RenderPrimitive, Transform3D, Vec3, Viewport, fd_curl_f64,
    fd_divergence_f64, trace_streamline_rk4,
};
use vux_render::{DisplayBackend, RenderInput, RgbRasterBackend, SvgPathBackend};
use vux_runtime::keymap::{KeyCode, Modifiers};
use vux_runtime::prelude::*;
use vux_runtime::scene::SplatCamera;
use vux_runtime::{
    ClockPort, WgpuSplatRenderInput, render_compositor_wgpu_offscreen, render_splats_wgpu_offscreen,
};
use vux_semantic::dataviz::{DataSeriesSpec, project_scene_to_vector_canvas};
use vux_semantic::{SemError, verify_semantic_dataviz, verify_semantic_motion};
use vux_viz3d::{
    AlertSeverity, BigDataChartKind, BigDataPipeline, MathPlotConfig, MathPlotKind,
    SurfaceFormula, TelemetryStreamModel, VectorFieldPreset, Viz3dApp, Viz3dMode, Viz3dMsg,
    build_explicit_surface_scene, build_helix3_curve, build_implicit_sdf_contours,
    build_math_plot_scene, build_parametric_curves_series, build_vector_field_series,
    catmull_rom_canonical, eval_surface_height, nurbs_canonical_ctrl,
    sample_custom_surface_guarded,
};

fn is_valid_png(bytes: &[u8]) -> bool {
    bytes.len() > 64 && bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
}

fn exact_pinhole_project(cam: &Camera3D, p: Vec3, w: f64, h: f64) -> [f32; 2] {
    let fwd = (cam.target - cam.eye).try_normalize().unwrap();
    let right = fwd.cross(cam.up).try_normalize().unwrap();
    let up = right.cross(fwd).try_normalize().unwrap();
    let half_h = (0.5 * cam.fov_y_rad).tan() / cam.zoom;
    let half_w = half_h * (w / h);
    let rel = p - cam.eye;
    let zd = rel.dot(fwd);
    let ndc_x = rel.dot(right) / (zd * half_w);
    let ndc_y = rel.dot(up) / (zd * half_h);
    [
        ((ndc_x + 1.0) * 0.5 * w) as f32,
        ((1.0 - ndc_y) * 0.5 * h) as f32,
    ]
}

#[test]
fn m2_math_accuracy_and_singularity_safety() {
    // 1. Explicit surface height ground-truth accuracy (<= 1e-12 in f64 kernel).
    let (z0, clamped0) =
        eval_surface_height(SurfaceFormula::SincRipple, 0.0, 0.0, 1.5, 2.5, 4.0).unwrap();
    assert!(!clamped0);
    assert!((z0 - 1.5).abs() <= 1e-12, "Sinc(0) exact limit failed: {z0}");

    let (z1, _) =
        eval_surface_height(SurfaceFormula::SincRipple, 1.2, 0.9, 1.5, 2.5, 4.0).unwrap();
    let r = (1.2_f64 * 1.2 + 0.9 * 0.9).sqrt();
    let expected_z1 = 1.5 * (2.5 * r).sin() / (2.5 * r);
    assert!(
        (z1 - expected_z1).abs() <= 1e-12,
        "SincRipple f64 error: {} vs {}",
        z1,
        expected_z1
    );

    // 2. Parametric curve accuracy (Helix3, NURBS, CatmullRom3 <= 1e-12 in f64, <= 1e-4 projected).
    let (series, _) = build_parametric_curves_series(1.2, 2.0, 64).unwrap();
    let helix = build_helix3_curve(1.2, 2.0).unwrap();
    let DataSeriesSpec::ParametricCurve3D { points, .. } = &series[0] else {
        panic!("expected ParametricCurve3D");
    };
    assert_eq!(points.len(), 65);
    for (i, &p) in points.iter().enumerate() {
        let t = (i as f64) / 64.0;
        let gt = helix.evaluate(t).unwrap();
        assert!((p - gt).length() <= 1e-12);
    }

    // Verify projected pixel coordinates match closed-form pinhole projection <= 1e-4 px.
    let cam = Camera3D {
        eye: Vec3::new(0.0, 2.0, 7.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: core::f64::consts::FRAC_PI_3,
        z_near: 0.1,
        z_far: 200.0,
        zoom: 1.25,
        orthographic: false,
    };
    let mut cfg = MathPlotConfig {
        kind: MathPlotKind::ParametricCurves,
        amplitude: 1.2,
        frequency: 2.0,
        ..MathPlotConfig::default()
    };
    let out = build_math_plot_scene(&cfg, cam).unwrap();
    let cmds = project_scene_to_vector_canvas(&out.scene, 800.0, 600.0, false).unwrap();
    let helix_poly = cmds
        .iter()
        .find_map(|c| match c {
            VectorDrawCmd::Polyline { points, .. } if points.len() == 49 => Some(points),
            _ => None,
        })
        .expect("helix projected polyline");
    for (i, proj_px) in helix_poly.iter().enumerate() {
        let t = (i as f64) / 48.0;
        let gt = exact_pinhole_project(&cam, helix.evaluate(t).unwrap(), 800.0, 600.0);
        let err = ((proj_px[0] - gt[0]).powi(2) + (proj_px[1] - gt[1]).powi(2)).sqrt();
        assert!(err <= 1e-4, "Projected pixel error {err} > 1e-4 at i={i}");
    }

    // NURBS & CatmullRom sanity against canonical constructors.
    let (ctrl, w, k) = nurbs_canonical_ctrl();
    let nurbs = vux_math::NurbsCurve3::new(&ctrl, &w, &k, 3);
    assert!((nurbs.evaluate(0.0).unwrap() - ctrl[0]).length() <= 1e-12);
    assert!((nurbs.evaluate(1.0).unwrap() - ctrl[4]).length() <= 1e-12);
    let cr = catmull_rom_canonical();
    assert!((cr.evaluate(0.0).unwrap() - cr.p1).length() <= 1e-12);
    assert!((cr.evaluate(1.0).unwrap() - cr.p2).length() <= 1e-12);

    // 3. Implicit SDF contours (Torus + Superquadric + smin_cubic_f64).
    let sdf_series = build_implicit_sdf_contours(0.0, 20, 2.5).unwrap();
    assert!(!sdf_series.is_empty());

    // 4. Lamb-Oseen VectorField analytical divergence == 0, curl accuracy, RK4 radial invariance.
    let field = LambOseenVortexField::new(Vec3::ZERO, Vec3::Y, 3.2, 0.35).unwrap();
    let probe = Vec3::new(1.1, 0.35, 0.45);
    let div = fd_divergence_f64(&field, probe).unwrap();
    assert!(div.abs() <= 1e-8, "Lamb-Oseen solenoidal div={div}");
    let curl = fd_curl_f64(&field, probe).unwrap();
    let r2 = probe.x * probe.x + probe.z * probe.z;
    let r02 = 0.35_f64 * 0.35;
    let exact_curl_y = (3.2 / core::f64::consts::TAU) * (2.0 * r02) / ((r2 + r02) * (r2 + r02));
    assert!(
        (curl.y - exact_curl_y).abs() <= 1e-6,
        "Curl error: {} vs {}",
        curl.y,
        exact_curl_y
    );

    let seed = Vec3::new(1.2, 0.3, 0.0);
    let r0_sq = seed.x * seed.x + seed.z * seed.z;
    let streamline = trace_streamline_rk4(&field, seed, 0.15, 0.01, 24).unwrap();
    assert_eq!(streamline.len(), 24);
    for seg in &streamline {
        let r_sq = seg.p3.x * seg.p3.x + seg.p3.z * seg.p3.z;
        assert!(
            (r_sq.sqrt() - r0_sq.sqrt()).abs() <= 1e-4,
            "RK4 streamline drifted radially: {} vs {}",
            r_sq.sqrt(),
            r0_sq.sqrt()
        );
    }

    // Also verify all vector field presets build cleanly (incl. origin stagnation seed).
    for preset in [
        VectorFieldPreset::LambOseenVortex,
        VectorFieldPreset::PlummerGravity,
        VectorFieldPreset::WendlandCursor,
    ] {
        let (vf_series, vf_diag) = build_vector_field_series(preset, 4, 2.5).unwrap();
        assert!(!vf_series.is_empty());
        assert!(vf_diag.divergence_at_probe.is_finite());
        assert!(vf_diag.curl_at_probe.is_finite());
    }

    // 5. Singularity & NaN rejection / safe clamping (0 panics).
    assert!(matches!(
        eval_surface_height(SurfaceFormula::SincRipple, f64::NAN, 0.0, 1.0, 1.0, 4.0),
        Err(SemError::NonFiniteInput { .. })
    ));
    assert!(matches!(
        eval_surface_height(SurfaceFormula::SincRipple, 0.0, f64::INFINITY, 1.0, 1.0, 4.0),
        Err(SemError::NonFiniteInput { .. })
    ));
    let (z_sing, clamped) =
        eval_surface_height(SurfaceFormula::InvRadiusSingularity, 0.0, 0.0, 2.0, 1.0, 4.0)
            .unwrap();
    assert!(clamped && z_sing.is_finite() && z_sing.abs() <= 4.0);

    let (custom_pts, custom_clamped) = sample_custom_surface_guarded(
        |x, z| {
            let rr = x * x + z * z;
            if rr < 0.01 {
                f64::NAN
            } else {
                1.0 / rr
            }
        },
        [-1.0, 1.0],
        [-1.0, 1.0],
        9,
        9,
        5.0,
    )
    .unwrap();
    assert_eq!(custom_pts.len(), 81);
    assert!(custom_clamped >= 1);
    assert!(custom_pts.iter().all(|p| p.is_finite()));

    cfg.kind = MathPlotKind::Surface;
    cfg.surface = SurfaceFormula::InvRadiusSingularity;
    let out_sing = build_math_plot_scene(&cfg, cam).unwrap();
    assert!(verify_semantic_dataviz(&out_sing.scene, 800.0, 600.0).passed);
}

#[test]
fn m2_dual_zero_zbuffer_and_bsp_painter_order_proof() {
    // (a) CPU Tier-0 RgbRasterBackend & SvgPathBackend + RenderBsp3D zero-inversion check.
    let cam = Camera3D {
        eye: Vec3::new(3.5, 3.0, 5.5),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: core::f64::consts::FRAC_PI_3,
        z_near: 0.1,
        z_far: 200.0,
        zoom: 1.0,
        orthographic: false,
    };
    let cfg = MathPlotConfig {
        kind: MathPlotKind::Surface,
        grid_res: 10,
        ..MathPlotConfig::default()
    };
    let (prims, bsp, _, _) = build_explicit_surface_scene(&cfg).unwrap();
    let vp = Viewport::new(320, 240, 1.0, 8);
    let mut input = RenderInput::new(&prims, &[], &[], cam, vp);
    input.bsp = Some(&bsp);

    let raster_out = RgbRasterBackend::default().render(&input).unwrap();
    assert_eq!(raster_out.z_buffer_bytes, 0);
    assert!(is_valid_png(&raster_out.bytes));

    let svg_out = SvgPathBackend::default().render(&input).unwrap();
    assert_eq!(svg_out.z_buffer_bytes, 0);
    let svg_str = svg_out.as_str().unwrap();
    assert!(svg_str.contains("<svg") && !svg_str.contains("<text") && !svg_str.contains("<image"));

    // Verify zero painter inversions on non-intersecting parallel convex planes in RenderBsp3D.
    let planes_prims: Vec<RenderPrimitive> = (-3i32..=3)
        .map(|k| {
            let z = (k as f64) * 0.8;
            let corners = [
                Vec3::new(-1.0, -1.0, z),
                Vec3::new(1.0, -1.0, z),
                Vec3::new(1.0, 1.0, z),
                Vec3::new(-1.0, 1.0, z),
            ];
            RenderPrimitive {
                id: (k + 10) as u32,
                dom_node_id: (k + 10) as u32,
                geom: PrimitiveGeom::QuadPanel {
                    corners,
                    corner_radius: 0.0,
                    thickness: 0.01,
                },
                transform: Transform3D::IDENTITY,
                aabb: Aabb3D {
                    min: Vec3::new(-1.0, -1.0, z - 0.01),
                    max: Vec3::new(1.0, 1.0, z + 0.01),
                },
                material: MaterialStyle {
                    fill: PaintStyle::Solid(OklchColor::new(0.7, 0.08, 2.0, 1.0)),
                    stroke: PaintStyle::Solid(OklchColor::new(0.7, 0.08, 2.0, 1.0)),
                    stroke_width: 1.0,
                    bevel_radius: 0.0,
                    sdf_feather: 0.0,
                    clip_id: None,
                    mask_id: None,
                    opaque: true,
                    zero_thickness_cull: false,
                },
                portal_id: 0,
            }
        })
        .collect();
    let ordered_bsp = RenderBsp3D::build_static(&planes_prims, 1.0).unwrap();
    let eye = Vec3::new(0.0, 0.0, 10.0);
    let mut visited_z = Vec::new();
    ordered_bsp
        .as_slice()
        .traverse_f64(eye, BspTraverseOrder::BackToFront, |idx| {
            visited_z.push(planes_prims[idx as usize].aabb.center().z);
        });
    assert_eq!(visited_z.len(), 7);
    for w in visited_z.windows(2) {
        assert!(
            w[0] <= w[1] + 1e-9,
            "BSP painter inversion detected: {:?}",
            visited_z
        );
    }

    // (b) GPU SplatViewport Path (render_splats_wgpu_offscreen + render_compositor_wgpu_offscreen).
    let bd = BigDataPipeline::generate_and_ingest(10_000, 6, 77).unwrap();
    let scene = bd
        .build_scene(BigDataChartKind::Scatter3D, cam, 0.0, 480)
        .unwrap();
    let splat_cam = SplatCamera {
        eye: [cam.eye.x, cam.eye.y, cam.eye.z],
        target: [cam.target.x, cam.target.y, cam.target.z],
        up: [cam.up.x, cam.up.y, cam.up.z],
        fov_y_rad: cam.fov_y_rad,
        z_near: cam.z_near,
        z_far: cam.z_far,
        orthographic: cam.orthographic,
    };
    let wgpu_in = WgpuSplatRenderInput::new(
        &scene.splats,
        &[],
        SplatRenderMode::DataFieldAdditive,
        splat_cam,
        256,
        192,
        LinearRgba::new(0.05, 0.07, 0.12, 1.0),
    );
    match render_splats_wgpu_offscreen(&wgpu_in) {
        Ok(out) => {
            eprintln!(
                "[M2 wgpu offscreen] adapter={} ({}) splats={} z_buf={}",
                out.adapter.name, out.adapter.backend, out.splats_submitted, out.z_buffer_bytes
            );
            assert_eq!(out.z_buffer_bytes, 0);
            assert_eq!(out.rgba8.len(), 256 * 192 * 4);
            assert!(out.splats_submitted > 0);
        }
        Err(err) => {
            // Only skip if headless environment has no GPU adapter at all.
            eprintln!("[M2 wgpu offscreen skipped] {err}");
            assert!(
                err.to_lowercase().contains("adapter") || err.to_lowercase().contains("device"),
                "Unexpected wgpu failure: {err}"
            );
        }
    }

    let mut h = AppTestHarness::new(Viz3dApp::new_with_dataset_size(10_000), 1280, 800);
    h.send(Viz3dMsg::SetMode(Viz3dMode::BigData));
    h.recompute_layout();
    let layers = h.renderer.render_compositor_layers_scaled(
        &h.mounted.tree,
        &h.last_layout,
        640,
        400,
        0.5,
    );
    match render_compositor_wgpu_offscreen(h.tree(), &h.last_layout, &layers) {
        Ok(comp_out) => {
            eprintln!(
                "[M2 wgpu compositor] adapter={} passes={:?} z_buf={}",
                comp_out.adapter.name, comp_out.passes_executed, comp_out.z_buffer_bytes
            );
            assert_eq!(comp_out.z_buffer_bytes, 0);
            assert!(!comp_out.passes_executed.is_empty());
        }
        Err(err) => {
            eprintln!("[M2 wgpu compositor skipped] {err}");
            assert!(
                err.to_lowercase().contains("adapter") || err.to_lowercase().contains("device"),
                "Unexpected compositor wgpu failure: {err}"
            );
        }
    }
}

#[test]
fn m2_bigdata_50k_vuxb_stiefel_and_frame_budget() {
    // 1. Ingest 50,000 6D records via VUXB + Stiefel + BFOS + trustworthiness.
    let bd = BigDataPipeline::generate_and_ingest(50_000, 6, 2026).unwrap();
    assert_eq!(bd.record_count, 50_000);
    let view = VuxbView::parse(&bd.vuxb_bytes).unwrap();
    assert_eq!(view.header().record_count, 50_000);
    assert!(bd.bfos_pruned_leaves > 0);
    assert!(
        bd.trustworthiness_k8 >= 0.80,
        "Expected T(8) >= 0.80, got {}",
        bd.trustworthiness_k8
    );

    let evolved = bd.evolved_frame(0.75).unwrap();
    assert!(
        evolved.orthonormality_error() <= 1e-13,
        "Stiefel geodesic lost orthonormality: {}",
        evolved.orthonormality_error()
    );

    // Verify all 3 BigData chart modes project cleanly.
    let cam = Camera3D {
        eye: Vec3::new(0.0, 2.5, 6.2),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: core::f64::consts::FRAC_PI_3,
        z_near: 0.1,
        z_far: 200.0,
        zoom: 1.0,
        orthographic: false,
    };
    for kind in BigDataChartKind::ALL {
        let sc = bd.build_scene(kind, cam, 0.35, 480).unwrap();
        assert!(verify_semantic_dataviz(&sc, 900.0, 560.0).passed);
        assert!(!sc.splats.is_empty());
        assert!(!sc.cluster_landmarks.is_empty());
    }

    // 2. Warm CPU VectorCanvas + HUD frame-time benchmark across all 3 views with 50k BigData.
    let mut h = AppTestHarness::new(Viz3dApp::new_with_dataset_size(50_000), 1280, 800);
    for mode in [Viz3dMode::MathPlot, Viz3dMode::BigData, Viz3dMode::Telemetry] {
        h.send(Viz3dMsg::SetMode(mode));
        // Warmup frame
        let _ = h.render_solid();

        let mut max_ms = 0.0f64;
        let mut sum_ms = 0.0f64;
        let iters = 5;
        for step in 0..iters {
            let t0 = Instant::now();
            h.send(Viz3dMsg::OrbitDelta {
                dyaw: 0.05,
                dpitch: if step % 2 == 0 { 0.02 } else { -0.02 },
            });
            let frame = h.render_solid();
            let total_ms = t0.elapsed().as_secs_f64() * 1000.0;
            assert!(frame.rgba8.len() == 1280 * 800 * 4);
            max_ms = max_ms.max(total_ms);
            sum_ms += total_ms;
        }
        let avg_ms = sum_ms / (iters as f64);
        eprintln!("[M2 bench {:?}] avg={avg_ms:.2} ms max={max_ms:.2} ms", mode);

        #[cfg(not(debug_assertions))]
        {
            assert!(
                avg_ms < 16.67,
                "Release warm frame avg {avg_ms:.2} ms >= 16.67 ms in {:?}",
                mode
            );
            assert!(
                max_ms < 16.67,
                "Release warm frame max {max_ms:.2} ms >= 16.67 ms in {:?}",
                mode
            );
        }
    }

    // Standard VectorCanvas + HUD target (< 8.33 ms in release).
    h.send(Viz3dMsg::SetMode(Viz3dMode::MathPlot));
    let _ = h.render_solid();
    let t0 = Instant::now();
    h.recompute_layout();
    let _ = h.render_solid();
    let std_ms = t0.elapsed().as_secs_f64() * 1000.0;
    eprintln!("[M2 bench standard VectorCanvas+HUD] {std_ms:.2} ms");
    #[cfg(not(debug_assertions))]
    assert!(
        std_ms < 8.33,
        "Standard VectorCanvas + HUD exceeded 8.33 ms budget: {std_ms:.2} ms"
    );
}

#[test]
fn m2_telemetry_live_stream_a11y_zoom_wireframe_and_rubric_d() {
    let mut h = AppTestHarness::new(Viz3dApp::new_with_dataset_size(12_000), 1280, 800);

    // 1. Audit UX equations across all 3 modes.
    for mode in [Viz3dMode::MathPlot, Viz3dMode::BigData, Viz3dMode::Telemetry] {
        h.send(Viz3dMsg::SetMode(mode));
        let audit = h.audit_ux();
        assert!(
            audit.passed,
            "UX audit failed in {:?}: {:#?}",
            mode, audit.violations
        );
    }

    // 2. Live Telemetry driven by VirtualClock + Subscription::Every.
    h.send(Viz3dMsg::SetMode(Viz3dMode::Telemetry));
    let initial_pushed = h.app().telemetry.samples.total_pushed();
    for step in 1..=6 {
        h.advance_time(Duration::from_millis(100));
        let now_ms = h.clock.now_ms();
        let subs = h.app().subscriptions();
        assert_eq!(subs.len(), 1);
        for sub in subs {
            let vux_runtime::Subscription::Every { on_tick, .. } = sub;
            let msg = on_tick(now_ms + (step as u64));
            h.send(msg);
        }
    }
    assert_eq!(
        h.app().telemetry.samples.total_pushed(),
        initial_pushed + 6
    );

    // Threshold alert sensitivity check.
    let mut tel = TelemetryStreamModel::new(32, 20.0).unwrap();
    tel.push_tick(25, 2500).unwrap();
    let (_, _, crit_low) = tel.alert_counts();
    tel.set_alert_threshold(250.0).unwrap();
    let (opt_hi, _, crit_hi) = tel.alert_counts();
    assert!(crit_low >= 1 && crit_hi == 0 && opt_hi == tel.nodes.len());
    assert_ne!(
        AlertSeverity::Optimal.oklch_color(),
        AlertSeverity::Critical.oklch_color()
    );

    // 3. Interactive Orbit (CanvasPointerDown + Drag) and Zoom (CanvasWheel + +/- buttons).
    h.send(Viz3dMsg::SetMode(Viz3dMode::MathPlot));
    let yaw0 = h.app().yaw_rad;
    let canvas_rect = h.rect_of_key("viz_canvas").expect("viz_canvas rect");
    assert!(h.drag(
        canvas_rect.x + canvas_rect.w * 0.4,
        canvas_rect.y + canvas_rect.h * 0.5,
        canvas_rect.x + canvas_rect.w * 0.7,
        canvas_rect.y + canvas_rect.h * 0.4
    ));
    assert!(
        (h.app().yaw_rad - yaw0).abs() > 0.1,
        "Drag must orbit camera yaw"
    );

    let zoom0 = h.app().navigator.zoom_level;
    assert!(h.scroll_at(
        canvas_rect.x + canvas_rect.w * 0.5,
        canvas_rect.y + canvas_rect.h * 0.5,
        0.0,
        -120.0
    ));
    assert!(
        h.app().navigator.zoom_level > zoom0,
        "CanvasWheel scroll up must zoom in"
    );
    let zoom_wheel = h.app().navigator.zoom_level;
    assert!(h.click_key("btn_zoom_out"));
    assert!(h.app().navigator.zoom_level < zoom_wheel);
    assert!(h.click_key("btn_zoom_in"));
    assert!(h.click_key("btn_reset_cam"));
    assert!((h.app().navigator.zoom_level - 1.0).abs() <= 1e-9);

    // 4. AccessKit landmarks (Role::Canvas + Action::Focus; Role::GraphicsDocument + Role::GraphicsObject).
    let ak_math = h.build_a11y();
    let canvas_nid = h.tree().find_by_key("viz_canvas").unwrap();
    let (_, ak_canvas) = ak_math
        .nodes
        .iter()
        .find(|(id, _)| id.0 == canvas_nid)
        .expect("AccessKit canvas node");
    assert_eq!(format!("{:?}", ak_canvas.role()), "Canvas");
    let canvas_dbg = format!("{ak_canvas:?}");
    assert!(
        canvas_dbg.contains("Focus"),
        "Canvas node must support Action::Focus, got {canvas_dbg}"
    );

    h.send(Viz3dMsg::SetMode(Viz3dMode::BigData));
    let ak_bd = h.build_a11y();
    let splat_nid = h.tree().find_by_key("viz_splat_viewport").unwrap();
    let (_, ak_splat) = ak_bd
        .nodes
        .iter()
        .find(|(id, _)| id.0 == splat_nid)
        .expect("AccessKit splat node");
    assert_eq!(format!("{:?}", ak_splat.role()), "GraphicsDocument");
    let gfx_objects = ak_bd
        .nodes
        .iter()
        .filter(|(_, n)| format!("{:?}", n.role()) == "GraphicsObject")
        .count();
    assert!(gfx_objects >= 1, "Expected SplatClusterLandmark GraphicsObject nodes");

    // 5. Primary+K Command Palette, Inspector Form & RenderMode::Wireframe distinct PNG + pure-vector SVG.
    h.press_key(KeyCode::Char('k'), Modifiers::primary());
    assert!(h.app().palette_open);
    assert!(h.click_key("palette_search"));
    h.type_text("Telemetry");
    assert!(h.click_key("pal_cmd_mode.telemetry"));
    assert_eq!(h.app().mode, Viz3dMode::Telemetry);
    assert!(!h.app().palette_open);

    // Live parameter inspector update via vux_semantic::forms (`field_amplitude`).
    let amp0 = h.app().math_cfg.amplitude;
    let amp_rect = h.rect_of_key("field_amplitude").expect("field_amplitude rect");
    assert!(h.click_at(amp_rect.x + amp_rect.w * 0.85, amp_rect.y + amp_rect.h * 0.5));
    assert!(
        (h.app().math_cfg.amplitude - amp0).abs() > 0.05,
        "Inspector NumberInput increment must update math_cfg.amplitude live"
    );

    let solid_png = h.render_solid().to_png_bytes().unwrap();
    let wire_png = h.render_wireframe().to_png_bytes().unwrap();
    assert!(is_valid_png(&solid_png));
    assert!(is_valid_png(&wire_png));
    assert_ne!(solid_png, wire_png);

    let svg_solid = h.export_tier0_svg(false);
    let svg_wire = h.export_tier0_svg(true);
    assert!(svg_solid.starts_with("<svg ") && svg_solid.contains("</svg>"));
    assert!(!svg_solid.contains("<text"));
    assert!(!svg_solid.contains("<image"));
    assert_ne!(svg_solid, svg_wire);

    // 6. Automated Rubric D Verification Scorer (>= 88 / 100, 0 disqualifiers).
    let mut disqualifiers: Vec<&'static str> = Vec::new();
    let mut score = 0.0f64;

    // D1 (25%): Mathematical graphing accuracy + singularity safety.
    let d1_ok = eval_surface_height(SurfaceFormula::SincRipple, 0.0, 0.0, 1.0, 1.0, 4.0)
        .is_ok_and(|(v, _)| (v - 1.0).abs() <= 1e-12)
        && eval_surface_height(SurfaceFormula::InvRadiusSingularity, 0.0, 0.0, 1.0, 1.0, 4.0)
            .is_ok_and(|(v, c)| c && v.is_finite())
        && eval_surface_height(SurfaceFormula::SincRipple, f64::NAN, 0.0, 1.0, 1.0, 4.0).is_err();
    if d1_ok {
        score += 25.0;
    } else {
        disqualifiers.push("D1 math accuracy/singularity failure");
    }

    // D2 (25%): 3D projection, BSP ordering & 0 B Z-buffer.
    let d2_ok = verify_semantic_dataviz(&h.app().cached_scene, 800.0, 600.0).passed;
    if d2_ok {
        score += 25.0;
    } else {
        disqualifiers.push("D2 dataviz gate failed");
    }

    // D3 (25%): Big-data VUXB + Stiefel + LOD frame budget.
    let d3_ok = h.app().bigdata.record_count >= 10_000
        && h.app().bigdata.trustworthiness_k8 >= 0.80
        && h.app().bigdata.bfos_pruned_leaves > 0;
    if d3_ok {
        score += 25.0;
    } else {
        disqualifiers.push("D3 big-data pipeline failed");
    }

    // D4 (15%): Live telemetry streaming & OKLCH threshold alerts.
    let d4_ok = h.app().telemetry.samples.total_pushed() > 16
        && !h.app().telemetry.spans.is_empty()
        && AlertSeverity::Optimal.oklch_color() != AlertSeverity::Critical.oklch_color();
    if d4_ok {
        score += 15.0;
    } else {
        disqualifiers.push("D4 telemetry stream failed");
    }

    // D5 (10%): Accessibility, Wireframe, Motion K-P-4 & Contrast.
    let roles: BTreeSet<String> = ak_bd
        .nodes
        .iter()
        .map(|(_, n)| format!("{:?}", n.role()))
        .collect();
    let d5_ok = roles.contains("Canvas")
        && roles.contains("GraphicsDocument")
        && roles.contains("GraphicsObject")
        && solid_png != wire_png
        && verify_semantic_motion(&h.app().focus_rig, None, 0.0, true).passed;
    if d5_ok {
        score += 10.0;
    } else {
        disqualifiers.push("D5 a11y/wireframe audit failed");
    }

    assert!(
        disqualifiers.is_empty(),
        "Rubric D disqualifiers present: {disqualifiers:?}"
    );
    assert!(
        score >= 88.0,
        "Rubric D score {score:.1}/100 below required 88/100"
    );
}
