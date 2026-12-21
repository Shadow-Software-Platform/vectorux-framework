//! Verification suite for `vux_render::screen_sor` (Milestone M1):
//! - Canonical pure-Rust JSON round-trip & SHA-256 determinism (-0.0 normalization, escaping)
//! - `SnapBlockOp` typed-port validation & deterministic compilation
//! - Stateless `VuxScreenGraph` SoR invariance across all 6 `RuntimeTarget`s
//! - Cross-projection proof invoking all 7 VectorUX display backends
//! - `TargetDiagnostics` adversarial checks (`D_Q`, `5x7` Nyquist, Braille `8192 B`, WCAG, `NaN`/bomb JSON)

use vux_bsp::MAX_RENDER_BSP_DEPTH;
use vux_font::{FontMode, FontStyle, NyquistStatus};
use vux_math::{
    OklchColor, PaintStyle, PrimitiveGeom, Transform3D, Vec2, Vec3, Viewport, ViewportQ16,
    VuxError,
};
use vux_render::{
    BRAILLE_MAX_FRAME_BYTES, BrailleTtyBackend, BuilderMode, Canvas2dJsBackend, DisplayBackend,
    KeyframeChannel, KeyframeEasing, KeyframeSample, KeyframeTrack, LayoutRule, Mono1BitBackend,
    NoStdBackend, NodeStateOverride, PlotterHpglBackend, RgbRasterBackend, RuntimeTarget,
    ScreenAriaTree, ScreenDiagnosticsQ16, ScreenNode, ScreenProjectionQ16, ScreenTextSpec,
    SnapBlockBinding, SnapBlockOp, SnapBlockPortKind, SpringPreset, StateTransition,
    SvgPathBackend, VuxScreenGraph, Webgl2SdfBackend, audit_js_banlist, preset_app_inspector,
    preset_cinematic_pulse, preset_gaming_mech_hud, preset_physical_gauge, project_screen,
};

fn all_presets() -> [VuxScreenGraph; 4] {
    [
        preset_app_inspector(),
        preset_gaming_mech_hud(),
        preset_cinematic_pulse(),
        preset_physical_gauge(),
    ]
}

#[test]
fn canonical_json_round_trip_and_sha256_determinism_for_all_4_presets() {
    for g in all_presets() {
        let json1 = g.to_canonical_json().expect("serialize canonical json");
        let sha1 = g.sha256().expect("sha256");
        let decoded = VuxScreenGraph::from_canonical_json(&json1).expect("parse canonical json");
        let json2 = decoded.to_canonical_json().expect("reserialize");
        let sha2 = decoded.sha256().expect("resha256");

        assert_eq!(json1, json2, "canonical JSON mismatch for {}", g.id);
        assert_eq!(sha1, sha2, "SHA-256 round-trip mismatch for {}", g.id);
        assert_eq!(g, decoded, "graph structural round-trip mismatch for {}", g.id);
    }

    // Negative zero (-0.0) normalization & string escaping round-trip
    let mut g_neg = preset_app_inspector();
    g_neg.title = "Escaped \"Quote\" \\ Slash\nLine2".to_string();
    if let Some(ref mut txt) = g_neg.nodes[0].text {
        txt.offset.z = -0.0;
    }
    let mut g_pos = g_neg.clone();
    if let Some(ref mut txt) = g_pos.nodes[0].text {
        txt.offset.z = 0.0;
    }
    assert_eq!(
        g_neg.to_canonical_json().unwrap(),
        g_pos.to_canonical_json().unwrap()
    );
    assert_eq!(g_neg.sha256().unwrap(), g_pos.sha256().unwrap());
    let rt = VuxScreenGraph::from_canonical_json(&g_neg.to_canonical_json().unwrap()).unwrap();
    assert_eq!(rt.title, g_neg.title);
}

#[test]
fn snap_block_compilation_determinism_and_typed_port_validation() {
    let mut g = preset_app_inspector();
    let sha_before = g.sha256().unwrap();
    g.compile_snap_blocks().expect("re-compile idempotent");
    assert_eq!(g.sha256().unwrap(), sha_before);

    // Valid BounceSpring + SwirlField + MeltGlue compilation
    let mut g2 = preset_cinematic_pulse();
    g2.snap_blocks.push(SnapBlockBinding {
        id: 10,
        target_node_id: 2,
        port: SnapBlockPortKind::MotionKinematics,
        op: SnapBlockOp::BounceSpring(SpringPreset::Bouncy),
    });
    g2.compile_snap_blocks().expect("valid snap block compile");
    let node2 = g2.nodes.iter().find(|n| n.id == 2).unwrap();
    assert_eq!(node2.spring.unwrap().preset, SpringPreset::Bouncy);

    // Port mismatch must be rejected cleanly
    let mut bad_port = preset_app_inspector();
    bad_port.snap_blocks.push(SnapBlockBinding {
        id: 99,
        target_node_id: 3,
        port: SnapBlockPortKind::ContainerLayout,
        op: SnapBlockOp::BounceSpring(SpringPreset::Snappy),
    });
    assert_eq!(bad_port.compile_snap_blocks(), Err(VuxError::InvalidFormat));

    // Missing target node rejected
    let mut bad_node = preset_app_inspector();
    bad_node.snap_blocks.push(SnapBlockBinding {
        id: 99,
        target_node_id: 999,
        port: SnapBlockPortKind::ContainerLayout,
        op: SnapBlockOp::StackRow(2.0),
    });
    assert_eq!(bad_node.compile_snap_blocks(), Err(VuxError::CorruptStream));

    // Invalid MeltGlue parameter rejected
    let mut bad_melt = preset_cinematic_pulse();
    bad_melt.snap_blocks.push(SnapBlockBinding {
        id: 99,
        target_node_id: 1,
        port: SnapBlockPortKind::GeometryFusion,
        op: SnapBlockOp::MeltGlue(-1.0),
    });
    assert_eq!(
        bad_melt.compile_snap_blocks(),
        Err(VuxError::InvalidDimension)
    );

    // Invalid StateFlip target state rejected
    let mut bad_state = preset_app_inspector();
    bad_state.snap_blocks.push(SnapBlockBinding {
        id: 99,
        target_node_id: 5,
        port: SnapBlockPortKind::StateTrigger,
        op: SnapBlockOp::StateFlip(42),
    });
    assert_eq!(bad_state.compile_snap_blocks(), Err(VuxError::InvalidFormat));
}

#[test]
fn stateless_sor_invariance_across_all_targets_and_times() {
    for g in all_presets() {
        let baseline_sha = g.sha256().unwrap();
        let baseline_json = g.to_canonical_json().unwrap();
        for target in RuntimeTarget::all() {
            for &t in &[0.0, 0.5, 1.5] {
                for state_id in [0u8, 1u8] {
                    let p1 = project_screen(&g, target, t, state_id).expect("project_screen");
                    let p2 = project_screen(&g, target, t, state_id).expect("project_screen");
                    assert_eq!(p1.sor_sha256, baseline_sha);
                    assert_eq!(p1.projection_sha256, p2.projection_sha256);
                }
            }
        }
        assert_eq!(g.sha256().unwrap(), baseline_sha);
        assert_eq!(g.to_canonical_json().unwrap(), baseline_json);
    }
}

#[test]
fn app_inspector_projects_to_svg_canvas2d_webgl2_and_aria() {
    let g = preset_app_inspector();
    let proj = project_screen(&g, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    assert!(proj.camera.orthographic);
    assert_eq!(proj.diagnostics.wcag_aa_failures, 0);
    assert!(proj.diagnostics.min_wcag_contrast >= 4.5);
    assert_eq!(proj.aria_tree.schema_version, "vux-aria/1.0");
    assert_eq!(proj.focus_order, vec![2, 3, 5]);
    let aria_json = proj.aria_tree.to_json().unwrap();
    assert!(aria_json.contains("\"schema_version\":\"vux-aria/1.0\""));

    let input = proj.as_render_input();
    let svg = SvgPathBackend::new(3).render(&input).expect("svg render");
    let svg_str = svg.as_str().unwrap();
    assert!(svg_str.contains("<svg"));
    assert!(svg_str.contains("<path"));
    assert!(!svg_str.contains("<text"), "DIR-01 violation: <text> tag found");

    let js = Canvas2dJsBackend::new(3).render(&input).expect("canvas2d render");
    audit_js_banlist(js.as_str().unwrap()).expect("canvas2d JS banlist clean");

    let gl = Webgl2SdfBackend::js_module().render(&input).expect("webgl2 render");
    audit_js_banlist(gl.as_str().unwrap()).expect("webgl2 JS banlist clean");

    // Verify state flip changes projected primitives deterministically
    let proj_s1 = project_screen(&g, RuntimeTarget::AppUi, 0.0, 1).unwrap();
    assert_ne!(proj.projection_sha256, proj_s1.projection_sha256);
}

#[test]
fn gaming_mech_hud_uses_bsp_springs_rk4_and_webgl2_rgb_raster() {
    let g = preset_gaming_mech_hud();
    let p0 = project_screen(&g, RuntimeTarget::GamingHud, 0.0, 0).unwrap();
    let p1 = project_screen(&g, RuntimeTarget::GamingHud, 0.25, 0).unwrap();

    assert!(!p0.camera.orthographic);
    assert!(p0.bsp.is_some());
    assert!(p0.diagnostics.bsp_depth_ok);
    assert!(usize::from(p0.diagnostics.bsp_max_depth) <= MAX_RENDER_BSP_DEPTH);
    assert_eq!(p0.focus_order, vec![1, 2, 3]);
    assert_eq!(p0.diagnostics.wcag_aa_failures, 0);

    // Verify spring motion + RK4 streamline emission
    let prims0 = &p0.primitives;
    let prims1 = &p1.primitives;
    assert!(prims0.len() >= 6, "expected RK4 streamline primitive emitted");
    assert_ne!(
        prims0[2].geom, prims1[2].geom,
        "targeting reticle spring must animate across time_s"
    );

    let gl_out = Webgl2SdfBackend::json()
        .render(&p0.as_render_input())
        .expect("webgl2 json");
    assert!(!gl_out.bytes.is_empty());
    let rgb_out = RgbRasterBackend::raw_rgba8()
        .render(&p0.as_render_input())
        .expect("rgb raster");
    assert_eq!(rgb_out.z_buffer_bytes, 0);
    assert_eq!(rgb_out.bytes.len(), (1280 * 720 * 4) as usize);
}

#[test]
fn cinematic_pulse_animates_keyframes_morph_smin_and_png_output() {
    let g = preset_cinematic_pulse();
    let p0 = project_screen(&g, RuntimeTarget::Cinematic, 0.0, 0).unwrap();
    let p2 = project_screen(&g, RuntimeTarget::Cinematic, 2.0, 0).unwrap();

    assert!(!p0.diagnostics.smin_samples.is_empty());
    assert!(!p0.diagnostics.morph_samples.is_empty());
    assert_ne!(p0.diagnostics.morph_samples, p2.diagnostics.morph_samples);
    assert_ne!(p0.glyph_runs[0].style.weight, p2.glyph_runs[0].style.weight);
    assert_eq!(p0.glyph_runs[0].style.weight, 300);
    assert_eq!(p2.glyph_runs[0].style.weight, 850);

    let png0 = RgbRasterBackend::png().render(&p0.as_render_input()).unwrap();
    let png2 = RgbRasterBackend::png().render(&p2.as_render_input()).unwrap();
    assert_ne!(png0.sha256, png2.sha256);
    assert_eq!(png0.z_buffer_bytes, 0);
}

#[test]
fn physical_gauge_satisfies_oled_braille_and_plotter_with_zero_warnings() {
    let g = preset_physical_gauge();

    // 1. PhysicalOled (128x64, Mode 1, Q16.16, 1,024 B, 0 64-bit inner ops)
    let oled = project_screen(&g, RuntimeTarget::PhysicalOled, 0.0, 0).unwrap();
    assert!(oled.diagnostics.dq_in_bounds);
    assert!(oled.diagnostics.out_of_dq_nodes.is_empty());
    assert_eq!(oled.diagnostics.nyquist_worst, NyquistStatus::FullAsciiLegible);
    assert_eq!(oled.diagnostics.nyquist_warnings, 0);
    assert_eq!(oled.diagnostics.wcag_aa_failures, 0);
    assert!(oled.diagnostics.to_q16().is_all_clear());
    assert!(oled.glyph_runs.iter().all(|r| r.style.mode == FontMode::Mode1MinkowskiStroke));

    let q16_oled: ScreenProjectionQ16<'_> = oled.as_q16_projection().expect("q16_input present");
    let mut vram = [0u8; 1024];
    let rep_oled = q16_oled
        .render_with_backend(&Mono1BitBackend::ssd1306(), &mut vram)
        .expect("no_std SSD1306 render");
    assert_eq!(rep_oled.bytes_written, 1024);
    assert_eq!(rep_oled.z_buffer_bytes, 0);
    assert_eq!(rep_oled.inner_loop_64bit_ops, 0);
    assert!(rep_oled.alu_cycles <= 2_000_000);
    assert!(vram.iter().any(|&b| b != 0), "OLED frame must be non-blank");

    // 2. PhysicalBraille (80x24, Mode 1, <= 8,192 B)
    let braille = project_screen(&g, RuntimeTarget::PhysicalBraille, 0.0, 0).unwrap();
    assert!(braille.diagnostics.dq_in_bounds);
    assert_eq!(braille.diagnostics.nyquist_worst, NyquistStatus::FullAsciiLegible);
    assert!(braille.diagnostics.braille_within_cap);
    assert!(braille.diagnostics.braille_estimated_bytes as usize <= BRAILLE_MAX_FRAME_BYTES);

    let q16_braille = braille.as_q16_projection().expect("braille q16");
    let mut tty_buf = [0u8; BRAILLE_MAX_FRAME_BYTES];
    let rep_braille = q16_braille
        .render_with_backend(&BrailleTtyBackend::mono(), &mut tty_buf)
        .expect("no_std braille render");
    assert_eq!(rep_braille.bytes_written, 5784);
    assert!(rep_braille.bytes_written <= BRAILLE_MAX_FRAME_BYTES);
    assert_eq!(rep_braille.z_buffer_bytes, 0);

    // 3. PhysicalPlotter (640x480, HPGL-2 FTB hidden-line clipping)
    let plotter = project_screen(&g, RuntimeTarget::PhysicalPlotter, 0.0, 0).unwrap();
    let p_in = plotter.as_render_input();
    let hpgl_backend = PlotterHpglBackend::hpgl2();
    let vis = hpgl_backend.extract_visible_segments(&p_in).unwrap();
    assert!(vis.stats.opaque_occluders_registered >= 1);
    assert!(
        vis.stats.partially_clipped_splits >= 1 || vis.stats.fully_occluded_culled >= 1,
        "needle behind opaque hub must trigger FTB hidden-line clipping"
    );
    let hpgl_out = hpgl_backend.render(&p_in).unwrap();
    assert!(hpgl_out.as_str().unwrap().contains("IN;"));
}

#[test]
fn full_cross_projection_matrix_4_presets_x_6_targets_renders_cleanly() {
    for g in all_presets() {
        for target in RuntimeTarget::all() {
            let proj = project_screen(&g, target, 0.5, 0).expect("cross projection");
            let input = proj.as_render_input();
            match target {
                RuntimeTarget::AppUi => {
                    assert!(!SvgPathBackend::new(3).render(&input).unwrap().bytes.is_empty());
                }
                RuntimeTarget::GamingHud => {
                    assert!(!Webgl2SdfBackend::json().render(&input).unwrap().bytes.is_empty());
                }
                RuntimeTarget::Cinematic => {
                    assert!(!RgbRasterBackend::raw_rgba8().render(&input).unwrap().bytes.is_empty());
                }
                RuntimeTarget::PhysicalOled => {
                    assert!(proj.q16_input.is_some());
                    assert_eq!(
                        Mono1BitBackend::packed_vram().render(&input).unwrap().bytes.len(),
                        1024
                    );
                }
                RuntimeTarget::PhysicalBraille => {
                    assert!(proj.q16_input.is_some());
                    let b = BrailleTtyBackend::mono().render(&input).unwrap();
                    assert!(b.bytes.len() <= BRAILLE_MAX_FRAME_BYTES);
                }
                RuntimeTarget::PhysicalPlotter => {
                    assert!(!PlotterHpglBackend::hpgl2().render(&input).unwrap().bytes.is_empty());
                }
            }
        }
    }
}

#[test]
fn target_diagnostics_catches_dq_overflow_nyquist_wcag_nan_and_json_bombs() {
    // 1. D_Q = [-128, 128] overflow detected cleanly without panicking
    let mut g_oob = preset_physical_gauge();
    g_oob.nodes[0].geom = Some(PrimitiveGeom::Sphere {
        center: Vec3::new(180.0, 0.0, 0.0),
        radius: 2.0,
    });
    let proj_oob = project_screen(&g_oob, RuntimeTarget::PhysicalOled, 0.0, 0).unwrap();
    assert!(!proj_oob.diagnostics.dq_in_bounds);
    assert!(proj_oob.diagnostics.out_of_dq_nodes.contains(&1));
    assert!(proj_oob.q16_input.is_none());
    assert!(proj_oob.as_q16_projection().is_none());
    // Still renders cleanly on unbounded host SVG!
    assert!(!SvgPathBackend::new(3).render(&proj_oob.as_render_input()).unwrap().bytes.is_empty());

    // 2. 5x7 Nyquist warning triggered on tiny glyph for 128x64 OLED
    let mut g_tiny = preset_physical_gauge();
    if let Some(ref mut txt) = g_tiny.nodes[4].text {
        txt.style = FontStyle {
            size_em: 0.8,
            ..txt.style
        };
    }
    let proj_tiny = project_screen(&g_tiny, RuntimeTarget::PhysicalOled, 0.0, 0).unwrap();
    assert_eq!(
        proj_tiny.diagnostics.nyquist_worst,
        NyquistStatus::SymbolicBrailleFallback
    );
    assert!(proj_tiny.diagnostics.nyquist_warnings > 0);

    // 3. WCAG AA low-contrast warning triggered cleanly
    let mut g_low_c = preset_app_inspector();
    if let Some(ref mut txt) = g_low_c.nodes[0].text {
        txt.color = OklchColor::new(0.82, 0.02, 4.35, 1.0); // close to panel L=0.86
    }
    let proj_low = project_screen(&g_low_c, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    assert!(proj_low.diagnostics.min_wcag_contrast < 4.5);
    assert!(proj_low.diagnostics.wcag_aa_failures >= 1);
    assert!(proj_low.diagnostics.wcag_warnings.contains(&1));

    // 4. NaN / Inf rejection
    assert_eq!(
        project_screen(&g_low_c, RuntimeTarget::AppUi, f64::NAN, 0).err(),
        Some(VuxError::NonFiniteInput)
    );
    assert_eq!(
        project_screen(&g_low_c, RuntimeTarget::AppUi, f64::INFINITY, 0).err(),
        Some(VuxError::NonFiniteInput)
    );
    let mut g_nan = preset_app_inspector();
    g_nan.camera.eye.x = f64::NAN;
    assert_eq!(g_nan.to_canonical_json(), Err(VuxError::NonFiniteInput));

    // 5. Malformed / deep / non-finite JSON bomb defense
    let valid_json = preset_app_inspector().to_canonical_json().unwrap();
    let with_trailing = format!("{valid_json} garbage");
    assert_eq!(
        VuxScreenGraph::from_canonical_json(&with_trailing),
        Err(VuxError::ParseFailure)
    );
    assert_eq!(
        VuxScreenGraph::from_canonical_json("{\"schema_version\":NaN}"),
        Err(VuxError::NonFiniteInput)
    );
    let deep_bomb = format!("{}{}", "[".repeat(70), "]".repeat(70));
    assert_eq!(
        VuxScreenGraph::from_canonical_json(&deep_bomb),
        Err(VuxError::MaxNestingExceeded { limit: 64 })
    );

    // 6. Cyclic parent reference rejected
    let mut g_cyc = preset_app_inspector();
    g_cyc.nodes[0].parent = Some(2);
    g_cyc.nodes[1].parent = Some(1);
    assert_eq!(g_cyc.validate(), Err(VuxError::CyclicReference));

    // 7. Tier A no_std Q16 diagnostics & mode enum contract check
    let q16_diag = ScreenDiagnosticsQ16::default_ok();
    assert!(q16_diag.is_all_clear());
    assert_eq!(BuilderMode::from_name(BuilderMode::Play.as_str()), Some(BuilderMode::Play));
}

#[test]
fn stack_row_col_preserves_origin_and_propagates_parent_child_offsets() {
    let mut g = preset_app_inspector();
    g.compile_snap_blocks().unwrap();

    // Node 3 (property_card) must preserve (x=8.0, y=0.0, depth_z=0.4) after StackColumn compilation.
    assert_eq!(
        g.nodes[2].layout,
        LayoutRule::StackCol {
            x: 8.0,
            y: 0.0,
            gap: 1.5,
            align_x: 0.0,
            depth_z: 0.4,
        }
    );

    let proj = project_screen(&g, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    let sidebar = proj.primitives.iter().find(|p| p.dom_node_id == 2).unwrap();
    let card = proj.primitives.iter().find(|p| p.dom_node_id == 3).unwrap();
    let swatch = proj.primitives.iter().find(|p| p.dom_node_id == 4).unwrap();

    // sidebar_tree: x in [-21, -7]; property_card: x in [-4, 20] -> ZERO overlap
    assert!((sidebar.aabb.min.x - (-21.0)).abs() < 1e-6);
    assert!((sidebar.aabb.max.x - (-7.0)).abs() < 1e-6);
    assert!((card.aabb.min.x - (-4.0)).abs() < 1e-6);
    assert!((card.aabb.max.x - 20.0).abs() < 1e-6);
    assert!(
        sidebar.aabb.max.x < card.aabb.min.x,
        "sidebar_tree {:?} must not overlap property_card {:?}",
        sidebar.aabb,
        card.aabb
    );

    // Child node 4 (oklch_swatch, parent=3) inherits parent x=8.0 -> x in [4, 12], y in [-3.5, 0.5]
    assert!((swatch.aabb.min.x - 4.0).abs() < 1e-6);
    assert!((swatch.aabb.max.x - 12.0).abs() < 1e-6);
    assert!((swatch.aabb.min.y - (-3.5)).abs() < 1e-6);
    assert!((swatch.aabb.max.y - 0.5).abs() < 1e-6);

    // Moving parent property_card shifts child oklch_swatch identically (and StackRow preserves origin)
    let mut g_moved = g.clone();
    g_moved.nodes[2].layout = LayoutRule::Fixed {
        x: 14.0,
        y: 2.0,
        w: 24.0,
        h: 14.0,
        depth_z: 0.4,
    };
    g_moved.snap_blocks[0].op = SnapBlockOp::StackRow(2.0);
    g_moved.compile_snap_blocks().unwrap();
    assert_eq!(
        g_moved.nodes[2].layout,
        LayoutRule::StackRow {
            x: 14.0,
            y: 2.0,
            gap: 2.0,
            align_y: 0.0,
            depth_z: 0.4,
        }
    );
    let proj_moved = project_screen(&g_moved, RuntimeTarget::GamingHud, 0.0, 0).unwrap();
    let swatch_moved = proj_moved
        .primitives
        .iter()
        .find(|p| p.dom_node_id == 4)
        .unwrap();
    assert!((swatch_moved.aabb.min.x - 10.0).abs() < 1e-6);
    assert!((swatch_moved.aabb.max.x - 18.0).abs() < 1e-6);
    assert!((swatch_moved.aabb.min.y - (-1.5)).abs() < 1e-6);
    assert!((swatch_moved.aabb.max.y - 2.5).abs() < 1e-6);
    let swatch_z_center = 0.5 * (swatch_moved.aabb.min.z + swatch_moved.aabb.max.z);
    assert!((swatch_z_center - 0.7).abs() < 1e-6);
}

#[test]
fn canonical_json_rejects_duplicate_object_keys() {
    let valid = preset_app_inspector().to_canonical_json().unwrap();
    let ver_tok = format!("\"schema_version\":{}", vux_render::SCREEN_SOR_SCHEMA_VERSION);
    let dup_top = valid.replacen(
        &ver_tok,
        &format!("{ver_tok},\"schema_version\":999"),
        1,
    );
    assert_eq!(
        VuxScreenGraph::from_canonical_json(&dup_top),
        Err(VuxError::ParseFailure)
    );

    let dup_node = valid.replacen("\"id\":1,", "\"id\":1,\"id\":99,", 1);
    assert_eq!(
        VuxScreenGraph::from_canonical_json(&dup_node),
        Err(VuxError::ParseFailure)
    );

    let dup_nested = valid.replacen("\"zoom\":1,", "\"zoom\":1,\"zoom\":2,", 1);
    assert_eq!(
        VuxScreenGraph::from_canonical_json(&dup_nested),
        Err(VuxError::ParseFailure)
    );
}

#[test]
fn validate_rejects_duplicate_state_ids_and_invalid_fsm_or_slice_refs() {
    // 1. Duplicate ScreenStateDef.id
    let mut g_dup_st = preset_app_inspector();
    let s0 = g_dup_st.state_machine.states[0].clone();
    g_dup_st.state_machine.states.push(s0);
    assert_eq!(g_dup_st.validate(), Err(VuxError::InvalidFormat));

    // 2. StateTransition referencing nonexistent state
    let mut g_bad_tr = preset_app_inspector();
    g_bad_tr.state_machine.transitions.push(StateTransition {
        from_state: 0,
        trigger: "ghost".to_string(),
        to_state: 77,
    });
    assert_eq!(g_bad_tr.validate(), Err(VuxError::InvalidFormat));

    // 3. NodeStateOverride referencing nonexistent node_id
    let mut g_bad_ov = preset_app_inspector();
    g_bad_ov.state_machine.states[0].overrides.push(NodeStateOverride {
        node_id: 9999,
        visible: Some(false),
        offset: None,
        fill_color: None,
        text_color: None,
        scale: None,
    });
    assert_eq!(g_bad_ov.validate(), Err(VuxError::CorruptStream));

    // 4. Out-of-bounds ClosedContour2D slice
    let mut g_bad_contour = preset_app_inspector();
    g_bad_contour.nodes[0].geom = Some(PrimitiveGeom::ClosedContour2D {
        seg_offset: 0,
        seg_len: 3,
        z_center: 0.0,
        half_depth_z: 0.1,
        fill_rule_evenodd: false,
    });
    assert_eq!(g_bad_contour.validate(), Err(VuxError::CorruptStream));

    // 5. Out-of-bounds LinearGradient / RadialGradient stops slice
    let mut g_bad_grad = preset_app_inspector();
    g_bad_grad.nodes[0].material.fill = PaintStyle::LinearGradient {
        p0: Vec2::ZERO,
        p1: Vec2::new(10.0, 0.0),
        stops_offset: 1,
        stops_len: 4,
    };
    assert_eq!(g_bad_grad.validate(), Err(VuxError::CorruptStream));

    let mut g_bad_rgrad = preset_app_inspector();
    g_bad_rgrad.nodes[0].material.stroke = PaintStyle::RadialGradient {
        c0: Vec2::ZERO,
        r0: 1.0,
        c1: Vec2::ZERO,
        r1: 5.0,
        stops_offset: 10,
        stops_len: 1,
    };
    assert_eq!(g_bad_rgrad.validate(), Err(VuxError::CorruptStream));

    // 6. Non-empty Pattern slice (since VuxScreenGraph has no pattern_prims table)
    let mut g_bad_pat = preset_app_inspector();
    g_bad_pat.nodes[0].material.fill = PaintStyle::Pattern {
        tile_w: 4.0,
        tile_h: 4.0,
        prim_offset: 0,
        prim_len: 2,
    };
    assert_eq!(g_bad_pat.validate(), Err(VuxError::CorruptStream));
}

#[test]
fn projection_sha256_digests_projected_output_content() {
    let g_base = preset_app_inspector();
    let p_base = project_screen(&g_base, RuntimeTarget::AppUi, 0.0, 0).unwrap();

    // Same count of primitives & glyphs, but changed fill color -> projection_sha256 must change
    let mut g_color = g_base.clone();
    g_color.nodes[0].material.fill = PaintStyle::Solid(OklchColor::new(0.75, 0.12, 1.2, 1.0));
    let p_color = project_screen(&g_color, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    assert_eq!(p_base.primitives.len(), p_color.primitives.len());
    assert_ne!(p_base.projection_sha256, p_color.projection_sha256);

    // Same count, but changed node position -> projection_sha256 must change
    let mut g_pos = g_base.clone();
    if let LayoutRule::Fixed {
        ref mut x,
        ..
    } = g_pos.nodes[0].layout
    {
        *x = 1.5;
    }
    let p_pos = project_screen(&g_pos, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    assert_ne!(p_base.projection_sha256, p_pos.projection_sha256);

    // Same count, same length text ("TREE" -> "TRAA") -> projection_sha256 must change
    let mut g_text = g_base.clone();
    if let Some(ref mut txt) = g_text.nodes[1].text {
        txt.content = "TRAA".to_string();
    }
    let p_text = project_screen(&g_text, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    assert_eq!(p_base.positioned_glyphs.len(), p_text.positioned_glyphs.len());
    assert_ne!(p_base.projection_sha256, p_text.projection_sha256);
}

fn assert_aria_tree_cleanly_rooted(tree: &ScreenAriaTree) {
    if tree.nodes.is_empty() {
        assert!(tree.root_indices.is_empty());
        return;
    }
    assert!(
        !tree.root_indices.is_empty(),
        "non-empty aria_tree must have root_indices: {:?}",
        tree.nodes
    );
    let mut visited = vec![false; tree.nodes.len()];
    let mut stack: Vec<usize> = tree.root_indices.iter().map(|&i| i as usize).collect();
    while let Some(idx) = stack.pop() {
        assert!(idx < tree.nodes.len(), "aria index {idx} out of bounds");
        assert!(!visited[idx], "duplicate/cyclic aria node visit at {idx}");
        visited[idx] = true;
        for &c in &tree.nodes[idx].children {
            stack.push(c as usize);
        }
    }
    assert!(
        visited.iter().all(|&v| v),
        "unreachable orphaned aria nodes detected: visited={visited:?}, nodes={:?}",
        tree.nodes
    );
}

#[test]
fn hidden_parent_propagates_to_descendants_across_visible_in_states_and_overrides() {
    // 1. Hide parent via `visible_in_states` in `preset_app_inspector` extended to 3 levels.
    let mut g = preset_app_inspector();
    let child_swatch = g.nodes[3].clone(); // id=4, parent=Some(3)
    // Hide parent node 3 (`property_card`) in state 0; visible only in state 1.
    g.nodes[2].visible_in_states = Some(vec![1]);
    // Add grandchild node 6 (`parent: Some(4)`) BEFORE parent/child to verify order independence.
    let grandchild = ScreenNode {
        id: 6,
        name: "swatch_badge".to_string(),
        role: "button".to_string(),
        aria_label: "Swatch Hex".to_string(),
        focusable: true,
        tab_index: Some(4),
        parent: Some(4),
        layout: LayoutRule::Fixed {
            x: 1.0,
            y: 0.5,
            w: 2.0,
            h: 1.0,
            depth_z: 0.2,
        },
        geom: Some(PrimitiveGeom::Sphere {
            center: Vec3::ZERO,
            radius: 0.75,
        }),
        material: child_swatch.material,
        transform: Transform3D::IDENTITY,
        text: Some(ScreenTextSpec {
            content: "HEX".to_string(),
            style: FontStyle {
                size_em: 1.5,
                weight: 600,
                mode: FontMode::Mode1MinkowskiStroke,
                ..FontStyle::default()
            },
            color: OklchColor::new(0.95, 0.01, 0.0, 1.0),
            offset: Vec3::new(0.0, 0.0, 0.2),
        }),
        spring: None,
        field: None,
        smin_k: None,
        morph_target_center: None,
        visible_in_states: None,
        source_node_id: None,
        fractional_order: String::new(),
    };
    g.nodes.insert(0, grandchild);

    // State 0: parent node 3 is hidden -> nodes 3, 4, 6 must ALL be absent.
    let p_s0 = project_screen(&g, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    for hidden_id in [3u32, 4, 6] {
        assert!(
            !p_s0.primitives.iter().any(|p| p.dom_node_id == hidden_id),
            "state 0 leaked primitive for descendant {hidden_id}"
        );
        assert!(
            !p_s0.glyph_runs.iter().any(|r| r.dom_node_id == hidden_id),
            "state 0 leaked glyph run for descendant {hidden_id}"
        );
        assert!(
            !p_s0.focus_order.contains(&hidden_id),
            "state 0 leaked focus_order for descendant {hidden_id}"
        );
        assert!(
            !p_s0
                .aria_tree
                .nodes
                .iter()
                .any(|a| a.dom_node_id == hidden_id),
            "state 0 leaked aria node for descendant {hidden_id}"
        );
    }
    assert_eq!(p_s0.focus_order, vec![2, 5]);
    assert_aria_tree_cleanly_rooted(&p_s0.aria_tree);

    // State 1: parent node 3 is visible -> 3, 4, 6 are all restored cleanly.
    let p_s1 = project_screen(&g, RuntimeTarget::AppUi, 0.0, 1).unwrap();
    for visible_id in [3u32, 4, 6] {
        assert!(p_s1.primitives.iter().any(|p| p.dom_node_id == visible_id));
        assert!(
            p_s1.aria_tree
                .nodes
                .iter()
                .any(|a| a.dom_node_id == visible_id)
        );
    }
    assert!(p_s1.glyph_runs.iter().any(|r| r.dom_node_id == 3));
    assert!(p_s1.glyph_runs.iter().any(|r| r.dom_node_id == 6));
    assert_eq!(p_s1.focus_order, vec![2, 3, 5, 6]);
    assert_aria_tree_cleanly_rooted(&p_s1.aria_tree);

    // 2. Out-of-order 3-level hierarchy hidden via `NodeStateOverride { visible: Some(false) }`
    //    even when child explicitly has `visible: Some(true)` override.
    let mut g_ov = preset_app_inspector();
    let base_mat = g_ov.nodes[0].material;
    let base_text = g_ov.nodes[0].text.clone();
    g_ov.nodes = vec![
        ScreenNode {
            id: 30,
            name: "grandchild".to_string(),
            role: "button".to_string(),
            aria_label: "Grandchild".to_string(),
            focusable: true,
            tab_index: Some(3),
            parent: Some(20),
            layout: LayoutRule::Fixed {
                x: 2.0,
                y: 1.0,
                w: 3.0,
                h: 2.0,
                depth_z: 0.2,
            },
            geom: Some(PrimitiveGeom::Sphere {
                center: Vec3::ZERO,
                radius: 1.0,
            }),
            material: base_mat,
            transform: Transform3D::IDENTITY,
            text: base_text.clone(),
            spring: None,
            field: None,
            smin_k: None,
            morph_target_center: None,
            visible_in_states: None,
            source_node_id: None,
            fractional_order: String::new(),
        },
        ScreenNode {
            id: 20,
            name: "child".to_string(),
            role: "button".to_string(),
            aria_label: "Child".to_string(),
            focusable: true,
            tab_index: Some(2),
            parent: Some(10),
            layout: LayoutRule::StackCol {
                x: 1.0,
                y: -1.0,
                gap: 1.0,
                align_x: 0.0,
                depth_z: 0.2,
            },
            geom: Some(PrimitiveGeom::Sphere {
                center: Vec3::ZERO,
                radius: 1.5,
            }),
            material: base_mat,
            transform: Transform3D::IDENTITY,
            text: base_text.clone(),
            spring: None,
            field: None,
            smin_k: None,
            morph_target_center: None,
            visible_in_states: None,
            source_node_id: None,
            fractional_order: String::new(),
        },
        ScreenNode {
            id: 10,
            name: "parent".to_string(),
            role: "region".to_string(),
            aria_label: "Parent".to_string(),
            focusable: true,
            tab_index: Some(1),
            parent: None,
            layout: LayoutRule::StackRow {
                x: 5.0,
                y: 3.0,
                gap: 1.0,
                align_y: 0.0,
                depth_z: 0.3,
            },
            geom: Some(PrimitiveGeom::Sphere {
                center: Vec3::ZERO,
                radius: 2.0,
            }),
            material: base_mat,
            transform: Transform3D::IDENTITY,
            text: base_text,
            spring: None,
            field: None,
            smin_k: None,
            morph_target_center: None,
            visible_in_states: None,
            source_node_id: None,
            fractional_order: String::new(),
        },
    ];
    g_ov.snap_blocks.clear();
    g_ov.state_machine.transitions.clear();
    g_ov.state_machine.states[0].overrides = vec![
        NodeStateOverride {
            node_id: 10,
            visible: Some(false),
            offset: None,
            fill_color: None,
            text_color: None,
            scale: None,
        },
        NodeStateOverride {
            node_id: 20,
            visible: Some(true),
            offset: None,
            fill_color: None,
            text_color: None,
            scale: None,
        },
    ];
    g_ov.state_machine.states[1].overrides = vec![NodeStateOverride {
        node_id: 10,
        visible: Some(true),
        offset: None,
        fill_color: None,
        text_color: None,
        scale: None,
    }];

    // State 0: parent 10 hidden via override -> 0 primitives, 0 glyph_runs, 0 focus, 0 aria nodes.
    let ov_s0 = project_screen(&g_ov, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    assert!(ov_s0.primitives.is_empty());
    assert!(ov_s0.glyph_runs.is_empty());
    assert!(ov_s0.focus_order.is_empty());
    assert!(ov_s0.aria_tree.nodes.is_empty());
    assert_aria_tree_cleanly_rooted(&ov_s0.aria_tree);

    // State 1: parent 10 visible -> all 3 levels restored cleanly and aria_tree is rooted at 10.
    let ov_s1 = project_screen(&g_ov, RuntimeTarget::AppUi, 0.0, 1).unwrap();
    assert_eq!(ov_s1.primitives.len(), 3);
    assert_eq!(ov_s1.glyph_runs.len(), 3);
    assert_eq!(ov_s1.focus_order, vec![10, 20, 30]);
    assert_eq!(ov_s1.aria_tree.nodes.len(), 3);
    assert_aria_tree_cleanly_rooted(&ov_s1.aria_tree);
    let root_idx = ov_s1.aria_tree.root_indices[0] as usize;
    assert_eq!(ov_s1.aria_tree.nodes[root_idx].dom_node_id, 10);
}

#[test]
fn screen_sor_degenerate_viewports_are_safe_noop() {
    let degenerate_viewports: [(u32, u32); 6] = [
        (0, 0),
        (0, 64),
        (64, 0),
        (1, 1),
        (10_000, 1),
        (1, 10_000),
    ];

    let app_base = preset_app_inspector();
    let app_proj_base = project_screen(&app_base, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    let phys_base = preset_physical_gauge();
    let oled_proj_base = project_screen(&phys_base, RuntimeTarget::PhysicalOled, 0.0, 0).unwrap();

    for &(w, h) in &degenerate_viewports {
        // 1. SoR validation & project_screen strictly reject degenerate design_viewport (<2x2).
        let mut bad_g = app_base.clone();
        bad_g.design_viewport = Viewport::new(w, h, 1.0, 8);
        assert_eq!(bad_g.validate(), Err(VuxError::InvalidDimension));
        assert_eq!(
            project_screen(&bad_g, RuntimeTarget::AppUi, 0.0, 0).err(),
            Some(VuxError::InvalidDimension)
        );

        // 2. ProjectionResult projected onto a degenerate Viewport renders as a safe no-op
        //    across ALL 7 float backends (`semantic_only == true`, empty bytes, 0 Z-buffer).
        let mut proj = app_proj_base.clone();
        proj.viewport = Viewport::new(w, h, 1.0, 8);
        let input = proj.as_render_input();

        let backends: [&dyn DisplayBackend; 7] = [
            &BrailleTtyBackend::mono(),
            &Mono1BitBackend::packed_vram(),
            &RgbRasterBackend::raw_rgba8(),
            &SvgPathBackend::new(3),
            &PlotterHpglBackend::hpgl2(),
            &Canvas2dJsBackend::default(),
            &Webgl2SdfBackend::json(),
        ];
        for b in backends {
            let out = b.render(&input).expect("degenerate float backend safe no-op");
            assert!(out.semantic_only, "expected semantic_only on {} ({w}x{h})", b.backend_id().as_str());
            assert!(out.bytes.is_empty(), "expected empty bytes on {} ({w}x{h})", b.backend_id().as_str());
            assert_eq!(out.z_buffer_bytes, 0);
        }

        // 3. Pure-integer Q16 backends (Mono1Bit + BrailleTty) also return safe semantic_only no-op.
        let mut owned_q16 = oled_proj_base.q16_input.clone().unwrap();
        owned_q16.viewport = ViewportQ16::new(w as u16, h as u16, 1);
        let q16_ref = owned_q16.as_ref();
        let mut buf = [0u8; 64];
        let rep_mono = Mono1BitBackend::ssd1306()
            .render_q16(&q16_ref, None, &mut buf)
            .expect("degenerate Q16 mono1bit safe no-op");
        assert!(rep_mono.semantic_only);
        assert_eq!(rep_mono.bytes_written, 0);
        assert_eq!(rep_mono.z_buffer_bytes, 0);

        let rep_braille = BrailleTtyBackend::mono()
            .render_q16(&q16_ref, None, &mut buf)
            .expect("degenerate Q16 braille safe no-op");
        assert!(rep_braille.semantic_only);
        assert_eq!(rep_braille.bytes_written, 0);
        assert_eq!(rep_braille.z_buffer_bytes, 0);
    }
}

#[test]
fn cinematic_out_of_range_time_and_singular_scale() {
    let base = preset_cinematic_pulse();
    let svg_be = SvgPathBackend::new(3);
    let rgb_be = RgbRasterBackend::raw_rgba8();
    let wgl_be = Webgl2SdfBackend::json();

    // 1. Out-of-range times t < 0 and t >> duration clamp cleanly with finite outputs across backends.
    let p_t0 = project_screen(&base, RuntimeTarget::Cinematic, 0.0, 0).unwrap();
    let p_tneg_small = project_screen(&base, RuntimeTarget::Cinematic, -0.001, 0).unwrap();
    let p_tneg_large = project_screen(&base, RuntimeTarget::Cinematic, -5.0, 0).unwrap();
    assert_eq!(p_tneg_small.primitives.len(), p_t0.primitives.len());
    assert_eq!(p_tneg_large.primitives.len(), p_t0.primitives.len());
    assert!((p_tneg_large.primitives[0].aabb.min.x - p_t0.primitives[0].aabb.min.x).abs() <= 1e-9);

    let p_t100 = project_screen(&base, RuntimeTarget::Cinematic, 100.0, 0).unwrap();
    let p_t10k = project_screen(&base, RuntimeTarget::Cinematic, 10_000.0, 0).unwrap();
    assert!((p_t100.primitives[0].aabb.min.x - p_t10k.primitives[0].aabb.min.x).abs() <= 1e-9);

    for t in [-5.0, -0.001, 0.0, 100.0, 10_000.0] {
        let proj = project_screen(&base, RuntimeTarget::Cinematic, t, 0).unwrap();
        for prim in &proj.primitives {
            assert!(prim.aabb.min.is_finite() && prim.aabb.max.is_finite());
            assert!(prim.transform.is_finite());
        }
        let mut small_proj = proj.clone();
        small_proj.viewport = Viewport::new(64, 36, 1.0, 8);
        let inp = small_proj.as_render_input();
        assert!(!svg_be.render(&inp).unwrap().bytes.is_empty());
        assert!(!rgb_be.render(&inp).unwrap().bytes.is_empty());
        assert!(!wgl_be.render(&inp).unwrap().bytes.is_empty());
    }

    // 2. NodeStateOverride { scale: Some(0.0) } and KeyframeChannel::ScaleUniform(0.0 / -2.0)
    //    clamp total_scale >= 0.05 cleanly with invertible transforms & clean renders.
    let mut g_scale = base.clone();
    g_scale.state_machine.states[0].overrides.push(NodeStateOverride {
        node_id: 1,
        visible: None,
        offset: None,
        fill_color: None,
        text_color: None,
        scale: Some(0.0),
    });
    g_scale.keyframes.push(KeyframeTrack {
        node_id: 2,
        channel: KeyframeChannel::ScaleUniform,
        samples: vec![
            KeyframeSample {
                time_s: 0.0,
                value: -2.0,
                easing: KeyframeEasing::Linear,
            },
            KeyframeSample {
                time_s: 2.0,
                value: 0.0,
                easing: KeyframeEasing::Linear,
            },
        ],
    });
    for t in [-1.0, 0.0, 1.0, 5.0] {
        let mut proj = project_screen(&g_scale, RuntimeTarget::Cinematic, t, 0).unwrap();
        for prim in &proj.primitives {
            assert!(prim.transform.try_inverse().is_ok(), "clamped scale must stay invertible");
            assert!(prim.aabb.min.is_finite() && prim.aabb.max.is_finite());
        }
        proj.viewport = Viewport::new(64, 36, 1.0, 8);
        let inp = proj.as_render_input();
        assert!(!rgb_be.render(&inp).unwrap().bytes.is_empty());
        assert!(!wgl_be.render(&inp).unwrap().bytes.is_empty());
    }

    // 3. Direct singular node transform (Transform3D::scaling(Vec3::ZERO)) is cleanly rejected
    //    with Err(VuxError::SingularTransform) in RgbRasterBackend & Webgl2SdfBackend (no panic/NaN).
    let mut g_sing = base;
    g_sing.nodes[0].transform = Transform3D::scaling(Vec3::ZERO).unwrap();
    let mut proj_sing = project_screen(&g_sing, RuntimeTarget::Cinematic, 0.5, 0).unwrap();
    proj_sing.viewport = Viewport::new(64, 36, 1.0, 8);
    let inp_sing = proj_sing.as_render_input();
    assert_eq!(rgb_be.render(&inp_sing).err(), Some(VuxError::SingularTransform));
    assert_eq!(wgl_be.render(&inp_sing).err(), Some(VuxError::SingularTransform));
}

fn strip_v2_fields_to_v1_json(v2_json: &str) -> String {
    // Convert canonical v2 JSON into an authentic legacy v1 JSON payload by downgrading
    // `schema_version` to 1 and removing v2-only fields (`conformance_tier`,
    // `bsp_occlusion_bound`, `source_node_id`, `fractional_order`).
    let mut s = v2_json.replacen("\"schema_version\":2", "\"schema_version\":1", 1);
    s = s.replace(",\"conformance_tier\":\"certified\"", "");
    s = s.replace(",\"conformance_tier\":\"compat\"", "");
    s = s.replace(",\"bsp_occlusion_bound\":null", "");
    s = s.replace(",\"source_node_id\":null", "");
    // Strip `,"fractional_order":"..."` occurrences
    while let Some(pos) = s.find(",\"fractional_order\":\"") {
        let rest = &s[pos + 21..];
        if let Some(end_q) = rest.find('"') {
            s.replace_range(pos..(pos + 21 + end_q + 1), "");
        } else {
            break;
        }
    }
    s
}

#[test]
fn p1_schema_v2_migration_v1_to_v2_fractional_order_and_negative_controls() {
    use vux_bsp::BspOcclusionBound;
    use vux_math::ConformanceTier;
    use vux_render::{
        SCREEN_SOR_SCHEMA_VERSION, fractional_index_between, migrate_sor_v1_to_v2,
    };

    // 1. All 4 presets emit schema v2, migrate deterministically from authentic v1 JSON,
    //    and match the exact native v2 SHA-256!
    for preset in all_presets() {
        assert_eq!(preset.schema_version, SCREEN_SOR_SCHEMA_VERSION);
        assert_eq!(preset.conformance_tier, ConformanceTier::Certified);
        let native_sha = preset.sha256().expect("v2 sha256");
        let v2_json = preset.to_canonical_json().expect("v2 json");
        let v1_json = strip_v2_fields_to_v1_json(&v2_json);
        assert!(v1_json.contains("\"schema_version\":1"));
        assert!(!v1_json.contains("fractional_order"));
        assert!(!v1_json.contains("conformance_tier"));

        // Strict v2 parser rejects un-migrated v1 JSON cleanly
        assert_eq!(
            VuxScreenGraph::from_canonical_json(&v1_json),
            Err(VuxError::InvalidFormat)
        );

        // Deterministic v1 -> v2 forward migration matches native v2 hash & idempotency
        let mig1 = migrate_sor_v1_to_v2(&v1_json).expect("migrate v1 -> v2");
        let mig2 = migrate_sor_v1_to_v2(&v1_json).expect("migrate v1 -> v2 repeat");
        assert_eq!(mig1.schema_version, 2);
        assert_eq!(mig1.validate(), Ok(()));
        assert_eq!(mig1.sha256().unwrap(), mig2.sha256().unwrap());
        assert_eq!(mig1.sha256().unwrap(), native_sha);

        // Idempotent migration on already-v2 JSON
        let mig_idem = migrate_sor_v1_to_v2(&v2_json).expect("idempotent v2 migration");
        assert_eq!(mig_idem.sha256().unwrap(), native_sha);
    }

    // 2. BspOcclusionBound v2 field round-trips across all 3 variants
    for bound in [
        BspOcclusionBound::ExactPlanarZeroInversion,
        BspOcclusionBound::BoundedConvexProxy {
            non_planar_count: 3,
            thick_slab_count: 1,
            overlapping_pairs: 0,
        },
        BspOcclusionBound::RequiresVolumetricSubdivision {
            offending_prims: vec![2, 5],
        },
    ] {
        let mut g = preset_app_inspector();
        g.bsp_occlusion_bound = Some(bound.clone());
        g.conformance_tier = ConformanceTier::Compat;
        g.nodes[0].source_node_id = Some("main:header_bar".to_string());
        let rt = VuxScreenGraph::from_canonical_json(&g.to_canonical_json().unwrap()).unwrap();
        assert_eq!(rt.bsp_occlusion_bound, Some(bound));
        assert_eq!(rt.conformance_tier, ConformanceTier::Compat);
        assert_eq!(rt.nodes[0].source_node_id.as_deref(), Some("main:header_bar"));
    }

    // 3. Fractional indexing produces strictly ordered midpoints across 200 insertions
    let mut keys = vec!["a0000".to_string(), "a0001".to_string()];
    for _ in 0..200 {
        let mid = fractional_index_between(Some(&keys[0]), Some(&keys[1]));
        assert!(mid > keys[0] && mid < keys[1], "order violated: {} < {} < {}", keys[0], mid, keys[1]);
        keys.insert(1, mid);
    }
    for w in keys.windows(2) {
        assert!(w[0] < w[1]);
    }

    // 4. Mandatory Negative Controls: schema_version 999 & cyclic reparenting A -> B -> A
    let mut g_bad_ver = preset_app_inspector();
    g_bad_ver.schema_version = 999;
    assert_eq!(g_bad_ver.validate(), Err(VuxError::InvalidFormat));
    let bad_ver_json = preset_app_inspector()
        .to_canonical_json()
        .unwrap()
        .replacen("\"schema_version\":2", "\"schema_version\":999", 1);
    assert_eq!(
        VuxScreenGraph::from_canonical_json(&bad_ver_json),
        Err(VuxError::InvalidFormat)
    );
    assert_eq!(
        migrate_sor_v1_to_v2(&bad_ver_json),
        Err(VuxError::InvalidFormat)
    );

    let mut g_cycle = preset_app_inspector();
    g_cycle.nodes[0].parent = Some(g_cycle.nodes[1].id);
    g_cycle.nodes[1].parent = Some(g_cycle.nodes[0].id);
    assert_eq!(g_cycle.validate(), Err(VuxError::CyclicReference));
}


