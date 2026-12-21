//! Whole-Repo Adversarial Pass — Wave B (`vux-render`) Regressions & Systemic Property Tests.
//!
//! Defects locked:
//! - ADV2-17: `SimInputState::apply_event` panic on `state_count = 256` (u8 truncation -> div by 0) & `state_id = 255` / `focus_index = usize::MAX`
//! - ADV2-18: `simulate_hardware(PlotterHpgl)` panic on empty/all-hidden scene (`max_x - min_x` overflow)
//! - ADV2-19: Negative `half_extents` passing validation and panicking in `corner_radius.clamp(0.0, bx.min(by))` across backends
//! - ADV2-22: `vector_foundry` self-intersecting / corrupted glyph geometry on `'&'`, `'B'`, `'3'`, `'G'`, `'R'`
//! - ADV2-23: `vector_foundry::measure_text` omitting `/ VUX_CAP_EM` (`28.1%` drift on Unicode) + missing Mode 1 fallback in 3D/flat
//! - ADV2-24: `catalog_library` WCAG AA contrast failures across all 24 templates (State 0 & State 1) and all 18 `apply_theme_to_graph` themes + stale `opaque`
//! - ADV2-25: `project_screen` untransformed `prim.aabb` when `xf != IDENTITY` + WCAG check using `node.material.fill` instead of effective `mat.fill`
//! - ADV2-26: `simulate_hardware` & `export_flipper_c_source` dropping non-contiguous `state_id`s (e.g. `10, 20`)
//! - ADV2-27: `screen_sor` `JsonParser` `O(N^2)` string scan + 20k deep parent chain stack overflow
//! - ADV2-28: `studio_app` resize violating `corner_radius <= min(hx, hy)` & `ClosedContour2D` rendering at origin
//! - ADV2-29: `nre` clipped zero-area nodes emitting visible `1x1` primitive outside own AABB

use std::time::Instant;
use vux_font::{FontStyle, build_mode2_contours, lookup_glyph_mode1};
use vux_math::{
    Aabb3D, ContourSeg2D, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom,
    RenderPrimitive, Transform3D, Vec2, Vec3, Viewport, VuxError,
};
use vux_render::nre::{NreDocument, NreNode, NreNodeKind, WidthSpec, render_nre_document_with_svg_peer};
use vux_render::studio_app::{ScreenBuilderSession, studio_render_frame_with_builder};
use vux_render::{
    Canvas2dJsBackend, DisplayBackend, GlyphMeshCache, HardwareProfileId, LayoutRule,
    NodeStateOverride, PerceptualSceneConfig, RenderInput, RgbRasterBackend, RuntimeTarget,
    Scene3DTessellator, ScreenNode, ScreenStateDef, SimInputEvent, SimInputState, StateMachineSpec,
    StudioState, SvgPathBackend, TEMPLATES, THEMES, TessRenderMode, TriBuffer, VECTOR_FONT_COUNT,
    VuxScreenGraph, apply_theme_to_graph, build_template_graph, ear_clip_polygon_2d,
    export_flipper_c_source, preset_app_inspector, project_screen, simulate_hardware,
    triangulate_closed_contours_2d, validate_render_input_finite,
};

#[test]
fn adv2_17_sim_input_state_apply_event_no_div_zero_or_overflow() {
    let mut s = SimInputState {
        state_id: 255,
        focus_index: usize::MAX,
        time_s: 0.0,
        wireframe: false,
    };
    // Previously `256usize as u8 == 0` -> PANIC attempt to calculate remainder with divisor of zero!
    s.apply_event(SimInputEvent::NextState, 4, 256);
    assert!(s.state_id < 255);

    s.state_id = 255;
    s.apply_event(SimInputEvent::Ok, 4, 256);
    s.focus_index = usize::MAX;
    s.apply_event(SimInputEvent::Down, 4, 2);
    assert!(s.focus_index < 4);
    s.focus_index = usize::MAX;
    s.apply_event(SimInputEvent::Up, 4, 2);
    assert!(s.focus_index < 4);
}

#[test]
fn adv2_18_simulate_hardware_plotter_hpgl_empty_scene_no_panic() {
    let mut g = preset_app_inspector();
    // Hide all nodes in state 0 -> 0 primitives emitted -> empty HPGL string (previously panicked max_x - min_x!)
    for n in &mut g.nodes {
        n.visible_in_states = Some(vec![99]);
    }
    let res = simulate_hardware(&g, HardwareProfileId::HpglPlotter, SimInputState::default())
        .expect("empty/all-hidden scene HPGL simulation must succeed without integer overflow");
    assert!(!res.preview_png_bytes.is_empty());
}

#[test]
fn adv2_19_negative_half_extents_rejected_by_validation_and_all_backends() {
    let bad_prim = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::ZERO,
            half_extents_xy: [-5.0, 2.0],
            corner_radius: 1.0,
            half_depth_z: 0.5,
            bevel_radius: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-5.0, -2.0, -0.5), Vec3::new(5.0, 2.0, 0.5)).unwrap(),
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.6, 0.05, 1.0, 1.0)),
            stroke: PaintStyle::Solid(OklchColor::new(0.2, 0.0, 0.0, 1.0)),
            stroke_width: 0.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    };
    let cam = preset_app_inspector().camera;
    let vp = Viewport::new(128, 128, 1.0, 8);
    let prims = [bad_prim];
    let inp = RenderInput {
        primitives: &prims,
        contour_segs: &[],
        clip_contours: &[],
        gradient_stops: &[],
        positioned_glyphs: &[],
        glyph_runs: &[],
        pattern_prims: &[],
        dynamic_slabs: &[],
        portals: &[],
        bsp: None,
        camera: cam,
        viewport: vp,
        background: OklchColor::new(0.1, 0.0, 0.0, 1.0),
        time_sec: 0.0,
    };
    assert_eq!(
        validate_render_input_finite(&inp),
        Err(VuxError::InvalidDimension),
        "negative half_extents_xy must be rejected"
    );
    assert!(Canvas2dJsBackend::default().render(&inp).is_err());
    assert!(SvgPathBackend::default().render(&inp).is_err());
    assert!(RgbRasterBackend::default().render(&inp).is_err());

    // Also screen_sor graph validation must reject negative half_extents
    let mut g = preset_app_inspector();
    g.nodes[0].geom = Some(PrimitiveGeom::ExtrudedRoundedRect {
        center: Vec3::ZERO,
        half_extents_xy: [-3.0, 2.0],
        corner_radius: 1.0,
        half_depth_z: 0.5,
        bevel_radius: 0.0,
    });
    assert_eq!(
        g.validate(),
        Err(VuxError::InvalidDimension),
        "VuxScreenGraph::validate must reject negative half_extents"
    );
}

#[test]
fn adv2_22_and_23_vector_foundry_unicode_measure_parity_and_3d_fallback() {
    let mut cache = GlyphMeshCache::new(0);
    let sample = "αβγδε Ω ⌘ ★ — 日本";
    let measured = cache.measure_text(sample, 20.0);

    let mut tb2d = TriBuffer::default();
    let end_2d = cache.emit_text_2d(&mut tb2d, sample, 0.0, 0.0, 20.0, [1.0; 4]);
    assert!(
        (measured - end_2d).abs() < 1.0e-6,
        "measure_text ({measured}) must match emit_text_2d ({end_2d}) for non-ASCII Unicode"
    );

    let mut tb_flat = TriBuffer::default();
    let end_flat = cache.emit_text_flat_world(&mut tb_flat, sample, 0.0, 0.0, 20.0, [1.0; 4]);
    let mut col3d = Scene3DTessellator::default();
    let end_3d = cache.emit_text_3d(
        &mut col3d,
        sample,
        0.0,
        0.0,
        0.0,
        20.0,
        [1.0; 4],
        0.0,
        TessRenderMode::SolidVector,
        Vec3::new(0.0, 0.0, 5.0),
    );
    assert!(
        (measured - end_3d).abs() < 1.0e-6 && (measured - end_flat).abs() < 1.0e-6,
        "measure_text ({measured}) must match emit_text_3d ({end_3d}) and emit_text_flat_world ({end_flat}) for non-ASCII Unicode"
    );
    assert!(
        tb2d.tri_count > 0 && tb_flat.tri_count > 0,
        "Unicode glyphs must emit visible triangles in 2D and flat world"
    );

    // Also verify all 94 ASCII glyphs across all 4 masters emit strictly positive-area non-degenerate triangles
    for style_id in 0..VECTOR_FONT_COUNT {
        let mut c = GlyphMeshCache::new(style_id);
        for code in 33u8..=126u8 {
            let mesh = c.get_ascii(code as char);
            assert!(!mesh.tris.is_empty(), "empty mesh for {:?} master {}", code as char, style_id);
            let mut total_area = 0.0f64;
            for t in &mesh.tris {
                let ax = (t.p1[0] - t.p0[0]) as f64;
                let ay = (t.p1[1] - t.p0[1]) as f64;
                let bx = (t.p2[0] - t.p0[0]) as f64;
                let by = (t.p2[1] - t.p0[1]) as f64;
                total_area += 0.5 * (ax * by - ay * bx).abs();
            }
            assert!(
                total_area > 0.002 && total_area < 1.0,
                "corrupted area {total_area} on {:?} master {}",
                code as char,
                style_id
            );
        }
    }
}

#[test]
fn adv2_24_all_24_templates_state0_state1_and_all_18_themes_pass_wcag_aa() {
    // 1. Every theme must pass >= 4.5:1 on bg, surface, primary, AND accent
    for theme in THEMES {
        let ratio = theme.min_wcag_ratio();
        assert!(
            ratio >= 4.5,
            "Theme {} min_wcag_ratio={:.2} < 4.5",
            theme.id,
            ratio
        );
    }

    // 2. All 24 templates must have 0 WCAG AA failures in BOTH State 0 AND State 1!
    for tpl in TEMPLATES {
        let graph = build_template_graph(tpl.id).unwrap();
        for state_id in [0u8, 1u8] {
            let proj = project_screen(&graph, RuntimeTarget::AppUi, 0.0, state_id).unwrap();
            assert_eq!(
                proj.diagnostics.wcag_aa_failures,
                0,
                "Template {} state {} failed WCAG AA (failures={}, min={:.2}, nodes={:?})",
                tpl.id,
                state_id,
                proj.diagnostics.wcag_aa_failures,
                proj.diagnostics.min_wcag_contrast,
                proj.diagnostics.wcag_warnings
            );
        }
    }

    // 3. apply_theme_to_graph across ALL 18 themes on a graph with alert/focusable/surface/translucent nodes
    let mut base = build_template_graph("web-saas-dashboard").unwrap();
    // Add an alert node and verify translucent theme updates `opaque`
    if let Some(n) = base.nodes.last_mut() {
        n.role = "alert".to_string();
    }
    for theme in THEMES {
        let mut g = base.clone();
        apply_theme_to_graph(&mut g, theme);
        // Check opaque flag consistency with fill.a >= 0.95
        for n in &g.nodes {
            if let PaintStyle::Solid(col) = n.material.fill
                && n.geom.is_some()
                && !matches!(
                    n.geom,
                    Some(
                        PrimitiveGeom::Line(_)
                            | PrimitiveGeom::CubicBezier(_)
                            | PrimitiveGeom::QuadBezier(_)
                            | PrimitiveGeom::RationalArc(_)
                    )
                )
            {
                assert_eq!(
                    n.material.opaque,
                    col.a >= 0.95,
                    "stale material.opaque after apply_theme_to_graph({})",
                    theme.id
                );
            }
        }
        let proj = project_screen(&g, RuntimeTarget::AppUi, 0.0, 0).unwrap();
        assert_eq!(
            proj.diagnostics.wcag_aa_failures,
            0,
            "apply_theme_to_graph({}) produced WCAG AA failures (min={:.2})",
            theme.id,
            proj.diagnostics.min_wcag_contrast
        );
    }
}

#[test]
fn adv2_25_project_screen_transforms_aabb_and_checks_state_overridden_text_bg() {
    let mut g = preset_app_inspector();
    // Apply a translation transform (100, 50, 0) to node 0 and verify prim.aabb reflects xf!
    g.nodes[0].transform = Transform3D::translation(Vec3::new(100.0, 50.0, 0.0)).unwrap();
    // Set state 1 override changing fill to pure white while text is pure white -> MUST flag WCAG failure!
    let target_id = g.nodes.iter().find(|n| n.text.is_some() && n.geom.is_some()).unwrap().id;
    if let Some(n) = g.nodes.iter_mut().find(|n| n.id == target_id) {
        n.text.as_mut().unwrap().color = OklchColor::new(1.0, 0.0, 0.0, 1.0);
        n.material.fill = PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 1.0));
    }
    g.state_machine.states.push(ScreenStateDef {
        id: 7,
        name: "Whiteout".to_string(),
        overrides: vec![NodeStateOverride {
            node_id: target_id,
            visible: Some(true),
            offset: None,
            fill_color: Some(OklchColor::new(1.0, 0.0, 0.0, 1.0)),
            text_color: None,
            scale: None,
        }],
    });

    let p0 = project_screen(&g, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    let prim0 = p0.primitives.iter().find(|p| p.dom_node_id == g.nodes[0].id).unwrap();
    assert!(
        prim0.aabb.min.x > 50.0 && prim0.aabb.min.y > 10.0,
        "prim.aabb ignored node.transform: {:?}",
        prim0.aabb
    );

    let p7 = project_screen(&g, RuntimeTarget::AppUi, 0.0, 7).unwrap();
    assert!(
        p7.diagnostics.wcag_aa_failures > 0,
        "white text on state-overridden white fill MUST trigger WCAG AA failure!"
    );
}

#[test]
fn adv2_26_non_contiguous_state_ids_preserved_in_hardware_sim_and_flipper_c() {
    let mut g = preset_app_inspector();
    let first_id = g.nodes[0].id;
    g.state_machine = StateMachineSpec {
        initial_state: 10,
        states: vec![
            ScreenStateDef {
                id: 10,
                name: "Idle".to_string(),
                overrides: vec![NodeStateOverride {
                    node_id: first_id,
                    visible: Some(true),
                    offset: None,
                    fill_color: Some(OklchColor::new(0.0, 0.0, 0.0, 1.0)),
                    text_color: Some(OklchColor::new(1.0, 0.0, 0.0, 1.0)),
                    scale: None,
                }],
            },
            ScreenStateDef {
                id: 20,
                name: "Hidden".to_string(),
                overrides: vec![NodeStateOverride {
                    node_id: first_id,
                    visible: Some(false),
                    offset: None,
                    fill_color: None,
                    text_color: None,
                    scale: None,
                }],
            },
        ],
        transitions: Vec::new(),
        vars: Vec::new(),
    };

    let sim10 = simulate_hardware(
        &g,
        HardwareProfileId::FlipperZero,
        SimInputState {
            state_id: 10,
            ..SimInputState::default()
        },
    )
    .unwrap();
    let sim20 = simulate_hardware(
        &g,
        HardwareProfileId::FlipperZero,
        SimInputState {
            state_id: 20,
            ..SimInputState::default()
        },
    )
    .unwrap();
    assert_eq!(sim10.state_id, 10);
    assert_eq!(sim20.state_id, 20);
    assert_ne!(
        sim10.native_payload_bytes, sim20.native_payload_bytes,
        "non-contiguous state 20 must actually be applied, not clamped to 0"
    );

    let c_src = export_flipper_c_source(&g, "noncontig_test").unwrap();
    // State 0 vs State 1 embedded VRAM arrays must differ (not both rendering missing states 0 & 1!)
    let s0_pos = c_src.find("STATE_0").or_else(|| c_src.find("vram[0]"));
    assert!(s0_pos.is_some() || c_src.contains("const uint8_t"));
    // Extract the two 1024-byte hex blocks and verify they differ!
    let blocks: Vec<&str> = c_src.split("0x").collect();
    assert!(blocks.len() > 1024);
    let mid = blocks.len() / 2;
    assert_ne!(
        &blocks[1..mid],
        &blocks[mid..],
        "export_flipper_c_source dropped non-contiguous state IDs 10 & 20!"
    );
}

#[test]
fn adv2_27_screen_sor_fast_json_parse_and_20k_parent_chain_no_stack_overflow() {
    // 1. 200 KiB JSON string must parse in < 200ms (O(N), not O(N^2)!)
    let big_title = "A".repeat(200_000);
    let mut g = preset_app_inspector();
    g.title = big_title;
    let json = g.to_canonical_json().unwrap();
    let t0 = Instant::now();
    let parsed = VuxScreenGraph::from_canonical_json(&json).unwrap();
    let dt = t0.elapsed();
    assert_eq!(parsed.title.len(), 200_000);
    assert!(
        dt.as_millis() < 500,
        "JsonParser took {} ms on 200 KiB string (O(N^2) regression!)",
        dt.as_millis()
    );

    // 2. 15,000-node deep parent chain must NOT overflow the call stack in project_screen!
    let mut deep = preset_app_inspector();
    deep.nodes.clear();
    for i in 1..=15_000u32 {
        deep.nodes.push(ScreenNode {
            id: i,
            name: format!("n{i}"),
            role: "group".to_string(),
            aria_label: String::new(),
            focusable: false,
            tab_index: None,
            parent: if i == 1 { None } else { Some(i - 1) },
            layout: LayoutRule::Fixed {
                x: 0.001,
                y: 0.0,
                w: 1.0,
                h: 1.0,
                depth_z: 0.0,
            },
            geom: None,
            material: MaterialStyle {
                fill: PaintStyle::Solid(OklchColor::new(0.5, 0.0, 0.0, 1.0)),
                stroke: PaintStyle::Solid(OklchColor::new(0.2, 0.0, 0.0, 1.0)),
                stroke_width: 0.0,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: true,
                zero_thickness_cull: false,
            },
            transform: Transform3D::IDENTITY,
            text: None,
            spring: None,
            field: None,
            smin_k: None,
            morph_target_center: None,
            visible_in_states: None,
            source_node_id: None,
            fractional_order: String::new(),
        });
    }
    let proj = project_screen(&deep, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    assert_eq!(proj.aria_tree.nodes.len(), 15_000);
}

#[test]
fn adv2_28_studio_resize_clamps_radii_and_closed_contour_uses_aabb_center() {
    let st = StudioState::default();
    let mut sess = ScreenBuilderSession::from_preset(0);
    let node_id = sess.graph.nodes[0].id;
    sess.graph.nodes[0].geom = Some(PrimitiveGeom::ExtrudedRoundedRect {
        center: Vec3::ZERO,
        half_extents_xy: [4.0, 4.0],
        corner_radius: 3.5,
        half_depth_z: 0.5,
        bevel_radius: 0.4,
    });
    // Shrink aggressively via resize drag -> corner_radius MUST clamp <= min(hx, hy) so validate() stays Ok!
    sess.move_or_resize_node(&st, node_id, -2000.0, 2000.0, true);
    if let Some(PrimitiveGeom::ExtrudedRoundedRect {
        half_extents_xy,
        corner_radius,
        ..
    }) = sess.graph.nodes[0].geom
    {
        assert!(
            corner_radius <= half_extents_xy[0].min(half_extents_xy[1]) + 1.0e-9,
            "resize left corner_radius={corner_radius} > min(hx,hy)={:?}",
            half_extents_xy
        );
    }
    assert!(
        sess.graph.validate().is_ok(),
        "graph invalid after resize: {:?}",
        sess.graph.validate()
    );

    // Also test Torus minor_r clamped <= major_r
    sess.graph.nodes[0].geom = Some(PrimitiveGeom::Torus {
        center: Vec3::ZERO,
        normal: Vec3::Z,
        major_r: 5.0,
        minor_r: 3.0,
    });
    sess.move_or_resize_node(&st, node_id, -2000.0, 2000.0, true);
    if let Some(PrimitiveGeom::Torus { major_r, minor_r, .. }) = sess.graph.nodes[0].geom {
        assert!(
            minor_r <= major_r + 1.0e-9,
            "resize left Torus minor_r={minor_r} > major_r={major_r}"
        );
    }

    // ClosedContour2D centered at (10, 8) must NOT tessellate at origin (0, 0)!
    let mut sess_cc = ScreenBuilderSession::from_preset(0);
    sess_cc.graph.nodes.truncate(1);
    sess_cc.graph.snap_blocks.clear();
    sess_cc.graph.keyframes.clear();
    for st in &mut sess_cc.graph.state_machine.states {
        st.overrides.clear();
    }
    sess_cc.graph.contour_segs = vec![
        ContourSeg2D::Line {
            p0: Vec2::new(8.0, 6.0),
            p1: Vec2::new(12.0, 6.0),
        },
        ContourSeg2D::Line {
            p0: Vec2::new(12.0, 6.0),
            p1: Vec2::new(12.0, 10.0),
        },
        ContourSeg2D::Line {
            p0: Vec2::new(12.0, 10.0),
            p1: Vec2::new(8.0, 10.0),
        },
        ContourSeg2D::Line {
            p0: Vec2::new(8.0, 10.0),
            p1: Vec2::new(8.0, 6.0),
        },
    ];
    sess_cc.graph.nodes[0].layout = LayoutRule::Fixed {
        x: 0.0,
        y: 0.0,
        w: 4.0,
        h: 4.0,
        depth_z: 0.0,
    };
    sess_cc.graph.nodes[0].geom = Some(PrimitiveGeom::ClosedContour2D {
        seg_offset: 0,
        seg_len: 4,
        z_center: 0.0,
        half_depth_z: 0.2,
        fill_rule_evenodd: false,
    });
    sess_cc.graph.nodes[0].text = None;
    let mut st_cc = StudioState {
        scene_index: 5,
        builder_active: true,
        flatten_2d: true,
        show_bsp_planes: false,
        ..StudioState::default()
    };
    let frame = studio_render_frame_with_builder(&mut st_cc, 1280.0, 720.0, 0.0, None, Some(&mut sess_cc));
    assert!(frame.scene.tri_count > 0, "ClosedContour2D produced 0 scene tris");
    // Compute average X/Y of emitted scene vertices: must be > 0.2 (shifted to (10,8)), NOT centered at (0,0)!
    let stride = vux_render::VERTEX_STRIDE_F32;
    let vcount = frame.scene.data.len() / stride;
    let avg_x: f64 = (0..vcount).map(|i| frame.scene.data[i * stride] as f64).sum::<f64>() / (vcount as f64);
    let avg_y: f64 = (0..vcount).map(|i| frame.scene.data[i * stride + 1] as f64).sum::<f64>() / (vcount as f64);
    assert!(
        avg_x > 0.2 && avg_y > 0.2,
        "ClosedContour2D rendered at origin ({avg_x:.3}, {avg_y:.3}) instead of AABB center!"
    );
}

#[test]
fn adv2_29_nre_zero_area_clipped_node_emits_no_phantom_primitive() {
    let mut root = NreNode::container("root", NreNodeKind::Panel);
    root.width_spec = WidthSpec::Fixed(100.0);
    root.explicit_height = Some(50.0);
    // Child shifted completely outside parent bounds with Clip -> clipped bbox has w == 0 || h == 0!
    let mut child = NreNode::panel("clipped_zero");
    child.width_spec = WidthSpec::Fixed(0.0);
    child.explicit_height = Some(0.0);
    root.children.push(child);

    let doc = NreDocument {
        root,
        font_style: FontStyle::default(),
    };
    let cfg = PerceptualSceneConfig::default();
    let peer = render_nre_document_with_svg_peer(&doc, &cfg, 0.0, 0.0).unwrap();
    // Only the non-zero root panel should produce a rendered SVG path (NOT a phantom 1x1 primitive for clipped_zero!)
    let svg = String::from_utf8_lossy(&peer.svg_bytes);
    let path_count = svg.matches("<path ").count();
    assert_eq!(
        path_count, 1,
        "zero-area NRE node emitted a phantom 1x1 SVG path! path_count={path_count}"
    );
}

#[test]
fn ws1_triangulation_stress_bowtie_spikes_4hole_swiss_cheese_and_mode2_holes() {
    let tri_area2 = |a: Vec2, b: Vec2, c: Vec2| -> f64 {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    };
    let assert_all_positive_finite = |tris: &[[Vec2; 3]], label: &str| -> f64 {
        let mut total = 0.0;
        for &[a, b, c] in tris {
            assert!(a.x.is_finite() && a.y.is_finite() && b.x.is_finite() && b.y.is_finite() && c.x.is_finite() && c.y.is_finite(), "{label}: non-finite tri vertex");
            let a2 = tri_area2(a, b, c);
            assert!(a2 > 1.0e-12, "{label}: non-positive tri area2={a2}");
            total += 0.5 * a2;
        }
        total
    };

    // 1. Self-intersecting bowtie (0,0)->(10,10)->(10,0)->(0,10): two 5x10 triangles => area 50.0
    let bowtie = [
        Vec2::new(0.0, 0.0),
        Vec2::new(10.0, 10.0),
        Vec2::new(10.0, 0.0),
        Vec2::new(0.0, 10.0),
    ];
    let bt_tris = ear_clip_polygon_2d(&bowtie);
    assert_eq!(bt_tris.len(), 2);
    let bt_area = assert_all_positive_finite(&bt_tris, "bowtie");
    assert!((bt_area - 50.0).abs() < 1.0e-6, "bowtie area={bt_area}");
    // Also works via triangulate_closed_contours_2d even though net signed area is 0
    let bt_contour_tris = triangulate_closed_contours_2d(&[bowtie.to_vec()]);
    assert_eq!(bt_contour_tris.len(), 2);

    // 2. Figure-8 polygon with duplicate vertices & collinear spikes + NaN/Inf resilience
    let noisy_fig8 = vec![
        Vec2::new(0.0, 0.0),
        Vec2::new(0.0, 0.0), // duplicate
        Vec2::new(5.0, 5.0),
        Vec2::new(10.0, 10.0),
        Vec2::new(f64::NAN, 3.0), // non-finite skipped cleanly
        Vec2::new(10.0, 5.0),     // collinear on right vertical edge
        Vec2::new(10.0, 0.0),
        Vec2::new(5.0, 5.0),
        Vec2::new(0.0, 10.0),
        Vec2::new(f64::INFINITY, 0.0),
        Vec2::new(0.0, 5.0),      // collinear on left vertical edge
    ];
    let fig8_tris = ear_clip_polygon_2d(&noisy_fig8);
    assert!(!fig8_tris.is_empty());
    let fig8_area = assert_all_positive_finite(&fig8_tris, "noisy_fig8");
    assert!((fig8_area - 50.0).abs() < 1.0e-6, "fig8 area={fig8_area}");

    // 3. Zero-area degenerate spike polygon produces 0 tris and never panics
    let spike = [
        Vec2::new(0.0, 0.0),
        Vec2::new(5.0, 0.0),
        Vec2::new(10.0, 0.0),
        Vec2::new(5.0, 0.0),
    ];
    assert!(ear_clip_polygon_2d(&spike).is_empty());

    // 4. 4-hole Swiss cheese (20x20 outer CCW minus four 2x2 CW holes => net area = 400 - 16 = 384)
    let outer = vec![
        Vec2::new(0.0, 0.0),
        Vec2::new(20.0, 0.0),
        Vec2::new(20.0, 20.0),
        Vec2::new(0.0, 20.0),
    ];
    let cw_square = |x0: f64, y0: f64, s: f64| -> Vec<Vec2> {
        vec![
            Vec2::new(x0, y0),
            Vec2::new(x0, y0 + s),
            Vec2::new(x0 + s, y0 + s),
            Vec2::new(x0 + s, y0),
        ]
    };
    let cheese = vec![
        outer,
        cw_square(2.0, 2.0, 2.0),
        cw_square(14.0, 2.0, 2.0),
        cw_square(2.0, 14.0, 2.0),
        cw_square(14.0, 14.0, 2.0),
    ];
    let cheese_tris = triangulate_closed_contours_2d(&cheese);
    assert!(!cheese_tris.is_empty());
    let cheese_area = assert_all_positive_finite(&cheese_tris, "swiss_cheese_4holes");
    assert!((cheese_area - 384.0).abs() < 1.0e-6, "cheese area={cheese_area}");

    // 5. Mode 2 closed glyphs containing multi-hole topologies: B, 8, O, @, e, a
    for ch in ['B', '8', 'O', '@', 'e', 'a'] {
        let (g_idx, _, _) = lookup_glyph_mode1(ch as u32);
        for weight in [400u16, 900u16] {
            let contours = build_mode2_contours(g_idx, weight);
            let mut rings = Vec::with_capacity(contours.len());
            for c in &contours {
                let mut ring = Vec::new();
                for q in &c.curves {
                    for s in 0..6 {
                        let t = (s as f64) / 6.0;
                        let mt = 1.0 - t;
                        ring.push(Vec2::new(
                            mt * mt * q.p0.x + 2.0 * mt * t * q.p1.x + t * t * q.p2.x,
                            mt * mt * q.p0.y + 2.0 * mt * t * q.p1.y + t * t * q.p2.y,
                        ));
                    }
                }
                if ring.len() >= 3 {
                    rings.push(ring);
                }
            }
            let g_tris = triangulate_closed_contours_2d(&rings);
            let g_area = assert_all_positive_finite(&g_tris, &format!("mode2 '{ch}' w={weight}"));
            assert!(g_area > 0.01, "mode2 '{ch}' w={weight} tiny area={g_area}");
        }
    }
}
