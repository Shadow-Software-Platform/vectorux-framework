//! Feature F6 Verification Suite: Pure-Vector Dual-Audience Visual Screen Builder (`studio_app` + `tessellator`).

use vux_bsp::DynamicSlab;
use vux_font::{FontStyle, GlyphRunSpan};
use vux_math::{
    Aabb3D, MaterialStyle, OklchColor, PI, PaintStyle, PositionedGlyph,
    PrimitiveGeom, RationalConicArc3, RenderPrimitive, Transform3D, Vec2, Vec3,
};
use vux_render::screen_sor::{RuntimeTarget, VuxScreenGraph, preset_app_inspector};
use vux_render::studio_app::{
    HIT_KIND_BUILDER_CRAFT, HIT_KIND_BUILDER_ENGINEER, HIT_KIND_BUILDER_PLAY,
    MAX_BUILDER_SCENE_TRIS, STUDIO_SCENE_COUNT, ScreenBuilderSession, StudioState,
    WIDGET_BUILDER_CRAFT, WIDGET_BUILDER_ENG, WIDGET_BUILDER_PLAY, WIDGET_CANVAS_HANDLE_RESIZE,
    WIDGET_MODE_1, WIDGET_PANEL_LEFT, WIDGET_PANEL_RIGHT, WIDGET_PRESET_0, WIDGET_PRESET_1,
    WIDGET_PRESET_2, WIDGET_PRESET_3, WIDGET_SCENE_0, WIDGET_SCENE_4, WIDGET_SL_ZOOM,
    WIDGET_SNAP_0, WIDGET_STAMP_0,
    WIDGET_STAMP_3, WIDGET_SWATCH_0, WIDGET_SWATCH_3, compute_ui_layout,
    compute_ui_layout_for_state, preset_slug, studio_key_down_with_builder, studio_pointer_down,
    studio_pointer_down_with_builder, studio_pointer_move_with_builder,
    studio_pointer_up_with_builder, studio_render_frame, studio_render_frame_with_builder,
    studio_render_frame_with_html, WIDGET_MOBILE_CLOSE, WIDGET_MOBILE_INSPECT,
    WIDGET_MOBILE_SCENES, widget_label,
};
use vux_render::tessellator::{
    LiveHtmlSceneInput, Scene3DTessellator, TessRenderMode, TriBuffer, tessellate_braille_tty_preview,
    tessellate_live_html_scene, tessellate_mono_1bit_oled_preview, tessellate_plotter_hpgl_preview,
    tessellate_quad_panel_slab_3d, tessellate_rational_arc_3d,
};
use vux_render::vector_foundry::GlyphMeshCache;

#[test]
fn all_4_presets_x_3_builder_modes_x_6_targets_render_deterministically() {
    let mut mode_ui_tris = [0u32; 3];
    let mut preset_frame_shas = [[0u8; 32]; 4];

    for p_idx in 0..4u32 {
        let mut st_p = StudioState::default();
        let mut sess_p = ScreenBuilderSession::apply_preset(&mut st_p, p_idx);
        let out_p = studio_render_frame_with_builder(
            &mut st_p,
            1280.0,
            720.0,
            0.0,
            None,
            Some(&mut sess_p),
        );
        preset_frame_shas[p_idx as usize] = out_p.frame_sha256;
        assert!(out_p.scene.tri_count > 50, "preset {} scene empty", preset_slug(p_idx));
        assert!(out_p.ui.glyph_tris >= 1000, "preset {} missing UI glyphs", preset_slug(p_idx));
        assert_eq!(
            out_p.scene.opaque_tris + out_p.scene.trans_tris,
            out_p.scene.tri_count
        );
        assert!(out_p.scene.data.iter().all(|v| v.is_finite()));
        assert!(out_p.ui.data.iter().all(|v| v.is_finite()));
    }

    for i in 0..4 {
        for j in (i + 1)..4 {
            assert_ne!(
                preset_frame_shas[i], preset_frame_shas[j],
                "presets {} and {} produced identical frameSha256",
                i, j
            );
        }
    }

    for mode in 0..3u32 {
        let mut st = StudioState::default();
        let mut sess = ScreenBuilderSession::apply_preset(&mut st, 0);
        st.builder_mode = mode;
        let f1 = studio_render_frame_with_builder(&mut st, 1280.0, 720.0, 0.0, None, Some(&mut sess));
        let f2 = studio_render_frame_with_builder(&mut st, 1280.0, 720.0, 0.0, None, Some(&mut sess));
        assert_eq!(f1.frame_sha256, f2.frame_sha256, "builder mode {} not deterministic", mode);
        assert!(f1.ui.glyph_tris >= 1000);
        mode_ui_tris[mode as usize] = f1.ui.tri_count;
    }
    assert_ne!(mode_ui_tris[0], mode_ui_tris[1]);
    assert_ne!(mode_ui_tris[1], mode_ui_tris[2]);

    for t_idx in 0..6u32 {
        let mut st = StudioState::default();
        let mut sess = ScreenBuilderSession::apply_preset(&mut st, 3);
        let sha_before = sess.last_sor_sha256;
        st.preview_target = t_idx;
        let out = studio_render_frame_with_builder(&mut st, 1280.0, 720.0, 0.0, None, Some(&mut sess));
        assert!(out.scene.tri_count > 100, "target {} produced too few tris", t_idx);
        assert_eq!(sess.last_sor_sha256, sha_before, "target switch {} mutated SoR", t_idx);
    }
}

#[test]
fn play_mode_create_drag_resize_and_snap_block_mutate_sor_cleanly() {
    let mut st = StudioState {
        flatten_2d: true,
        shader_preset: 4,
        auto_orbit: false,
        scene_index: 4,
        ..StudioState::default()
    };
    let mut sess = ScreenBuilderSession::from_preset(0);
    let initial_sha = sess.last_sor_sha256;
    let initial_cnt = sess.graph.nodes.len();

    // Key 'n': create centered primitive and activate builder
    studio_key_down_with_builder(&mut st, b'n' as u32, Some(&mut sess));
    assert!(st.builder_active);
    assert_eq!(st.scene_index, 5);
    assert_eq!(sess.graph.nodes.len(), initial_cnt + 1);
    let sha_after_create = sess.last_sor_sha256;
    assert_ne!(sha_after_create, initial_sha);

    // Drag (640, 360) -> (700, 390) moves selected node
    let cur = studio_pointer_down_with_builder(&mut st, 640.0, 360.0, Some(&mut sess));
    assert_eq!(cur, 1);
    studio_pointer_move_with_builder(&mut st, 700.0, 390.0, Some(&mut sess));
    studio_pointer_up_with_builder(&mut st, Some(&mut sess));
    let sha_after_drag = sess.last_sor_sha256;
    assert_ne!(sha_after_drag, sha_after_create);

    // Key 'b': attach typed SnapBlockOp & compile
    studio_key_down_with_builder(&mut st, b'b' as u32, Some(&mut sess));
    let sha_after_snap = sess.last_sor_sha256;
    assert_ne!(sha_after_snap, sha_after_drag);
    assert!(!sess.graph.snap_blocks.is_empty());

    // Canonical JSON round-trip preserves exact SHA-256
    let json = sess.graph.to_canonical_json().expect("canonical json");
    let parsed = VuxScreenGraph::from_canonical_json(&json).expect("roundtrip parse");
    assert_eq!(parsed.sha256().expect("sha"), sha_after_snap);

    // Stamp via UI button click + Resize
    let zones = compute_ui_layout_for_state(&st, 1280.0, 720.0);
    let z_stamp = zones.iter().find(|z| z.id == WIDGET_STAMP_3).expect("stamp_torus");
    studio_pointer_down_with_builder(&mut st, z_stamp.x + 5.0, z_stamp.y + 5.0, Some(&mut sess));
    assert_eq!(sess.graph.nodes.len(), initial_cnt + 2);

    let z_snap = zones.iter().find(|z| z.id == WIDGET_SNAP_0).expect("snap_melt");
    studio_pointer_down_with_builder(&mut st, z_snap.x + 5.0, z_snap.y + 5.0, Some(&mut sess));
    assert!(sess.graph.validate().is_ok());

    let z_box = zones.iter().find(|z| z.id == WIDGET_STAMP_0).expect("stamp_box");
    studio_pointer_down_with_builder(&mut st, z_box.x + 5.0, z_box.y + 5.0, Some(&mut sess));
    sess.move_or_resize_node(&st, st.selected_node_id, 24.0, 12.0, true);
    assert!(sess.graph.validate().is_ok());
}

#[test]
fn craft_mode_oklch_wcag_state_flip_and_target_invariance() {
    let mut st = StudioState::default();
    let mut sess = ScreenBuilderSession::apply_preset(&mut st, 0);
    st.builder_mode = 1; // Craft

    let zones = compute_ui_layout_for_state(&st, 1280.0, 720.0);
    for z_id in [WIDGET_SWATCH_0, WIDGET_SWATCH_3] {
        let z = zones.iter().find(|hz| hz.id == z_id).expect("swatch zone");
        assert!(widget_label(z.id).contains("oklch"));
        assert!(widget_label(z.id).contains("swatch"));
        studio_pointer_down_with_builder(&mut st, z.x + 5.0, z.y + 5.0, Some(&mut sess));
        assert!(
            sess.last_diagnostics.min_wcag_contrast >= 4.5,
            "swatch {} dropped contrast below AA: {}",
            z_id,
            sess.last_diagnostics.min_wcag_contrast
        );
    }

    let sha_locked = sess.last_sor_sha256;
    for _ in 0..6 {
        let t_prev = st.preview_target;
        studio_key_down_with_builder(&mut st, b't' as u32, Some(&mut sess));
        assert_ne!(st.preview_target, t_prev);
        assert_eq!(sess.last_sor_sha256, sha_locked, "'t' target cycle mutated SoR");
    }

    // Layout rule & state flip
    sess.apply_layout_rule(&mut st, 1);
    sess.apply_layout_rule(&mut st, 2);
    sess.apply_layout_rule(&mut st, 0);
    let s0 = st.active_state_id;
    sess.flip_state(&mut st);
    assert_ne!(st.active_state_id, s0);
}

#[test]
fn gaming_mech_hud_occluded_wire_vs_xray_reveals_backface_geometry() {
    let mut st_occ = StudioState::default();
    let mut sess_occ = ScreenBuilderSession::apply_preset(&mut st_occ, 1); // mech-hud
    st_occ.render_mode = 1; // OCCLUDED WIRE
    let out_occ = studio_render_frame_with_builder(
        &mut st_occ,
        1280.0,
        720.0,
        0.0,
        None,
        Some(&mut sess_occ),
    );

    let mut st_xray = st_occ;
    st_xray.render_mode = 2; // X-RAY WIRE
    let out_xray = studio_render_frame_with_builder(
        &mut st_xray,
        1280.0,
        720.0,
        0.0,
        None,
        Some(&mut sess_occ),
    );

    assert!(out_occ.bsp_max_depth <= 64);
    assert!(
        out_xray.scene.tri_count > out_occ.scene.tri_count,
        "X-RAY ({}) must retain culled back-face triangles vs OCCLUDED ({})",
        out_xray.scene.tri_count,
        out_occ.scene.tri_count
    );
}

#[test]
fn tessellator_new_pure_vector_primitives_and_physical_previews_produce_finite_tris() {
    let eye = Vec3::new(0.0, 0.0, 5.4);
    let mut col = Scene3DTessellator::with_capacity(1024);
    let arc = RationalConicArc3::new(
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.2, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        1.0,
        core::f64::consts::FRAC_1_SQRT_2,
        1.0,
    );
    tessellate_rational_arc_3d(
        &mut col, None, arc.p0, arc.p1, arc.p2, arc.w0, arc.w1, arc.w2, 16, 0.04,
        [0.2, 0.8, 1.0, 1.0], true, 0.1, TessRenderMode::SolidVector, eye,
    );
    tessellate_quad_panel_slab_3d(
        &mut col,
        None,
        [
            Vec3::new(-1.0, -0.5, 0.0),
            Vec3::new(1.0, -0.5, 0.0),
            Vec3::new(1.0, 0.5, 0.0),
            Vec3::new(-1.0, 0.5, 0.0),
        ],
        0.12,
        [0.1, 0.3, 0.7, 1.0],
        Some([0.9, 0.9, 1.0, 1.0]),
        true,
        true,
        0.2,
        TessRenderMode::SolidVector,
        eye,
    );
    let mut buf = TriBuffer::with_capacity_tris(256);
    col.flush_back_to_front_with_eye_z(eye.z, &mut buf);
    assert!(buf.tri_count >= 20);
    assert!(buf.data.iter().all(|f| f.is_finite()));

    // Physical OLED / Braille / Plotter pure-vector previews
    let mut oled_buf = TriBuffer::with_capacity_tris(512);
    let mut vram = [0u8; 1024];
    vram[0] = 0b1010_1010;
    vram[512] = 0b1111_0000;
    tessellate_mono_1bit_oled_preview(
        &mut col, Some(&mut oled_buf), &vram, 128, 64, TessRenderMode::SolidVector, eye,
    );
    assert!(oled_buf.tri_count >= 18);

    let mut br_buf = TriBuffer::with_capacity_tris(512);
    tessellate_braille_tty_preview(
        &mut col, Some(&mut br_buf), "\u{28FF}\u{280F}\n\u{28F0}".as_bytes(), 80, 24, TessRenderMode::SolidVector, eye,
    );
    assert!(br_buf.tri_count >= 24);

    let mut hp_buf = TriBuffer::with_capacity_tris(512);
    tessellate_plotter_hpgl_preview(
        &mut col, Some(&mut hp_buf), &[(Vec2::new(10.0, 10.0), Vec2::new(100.0, 80.0))], 640.0, 480.0, TessRenderMode::SolidVector, eye,
    );
    assert!(hp_buf.tri_count >= 4);
}

#[test]
fn adversarial_oob_nan_pointer_and_rapid_mode_fuzz_never_traps_or_corrupts() {
    let mut st = StudioState::default();
    let mut sess = ScreenBuilderSession::apply_preset(&mut st, 0);

    for (x, y) in [
        (-50.0f32, -50.0f32),
        (99999.0, 99999.0),
        (f32::NAN, 360.0),
        (640.0, f32::INFINITY),
        (-1.0e9, 1.0e9),
    ] {
        studio_pointer_down_with_builder(&mut st, x, y, Some(&mut sess));
        studio_pointer_move_with_builder(&mut st, x + 50.0, y - 50.0, Some(&mut sess));
        studio_pointer_up_with_builder(&mut st, Some(&mut sess));
    }

    for ascii in [b'1', b'2', b'3', b'1', b'2', b'3', b't', b'w', b'f', 255] {
        studio_key_down_with_builder(&mut st, ascii as u32, Some(&mut sess));
    }

    assert!(sess.graph.validate().is_ok());
    let out = studio_render_frame_with_builder(&mut st, 1280.0, 720.0, 0.0, None, Some(&mut sess));
    assert!(out.scene.data.iter().all(|v| v.is_finite()));
    assert!(out.ui.data.iter().all(|v| v.is_finite()));
}

#[test]
fn legacy_layout_and_mode_hitzone_contracts_preserved() {
    let zones = compute_ui_layout(1280.0, 720.0);
    let left = zones.iter().find(|z| z.id == WIDGET_PANEL_LEFT).expect("left");
    let right = zones.iter().find(|z| z.id == WIDGET_PANEL_RIGHT).expect("right");
    assert!(left.x + left.w < 640.0);
    assert!(right.x > 640.0);

    let play = zones.iter().find(|z| z.id == WIDGET_BUILDER_PLAY).expect("play");
    let craft = zones.iter().find(|z| z.id == WIDGET_BUILDER_CRAFT).expect("craft");
    let eng = zones.iter().find(|z| z.id == WIDGET_BUILDER_ENG).expect("eng");
    assert_eq!(play.kind, HIT_KIND_BUILDER_PLAY);
    assert_eq!(craft.kind, HIT_KIND_BUILDER_CRAFT);
    assert_eq!(eng.kind, HIT_KIND_BUILDER_ENGINEER);
    assert_eq!(widget_label(play.id), "Play");
    assert_eq!(widget_label(craft.id), "Craft");
    assert_eq!(widget_label(eng.id), "Engineer");

    // Preset labels match CLI slugs
    assert_eq!(widget_label(WIDGET_PRESET_0), "app-inspector");
    assert_eq!(widget_label(WIDGET_PRESET_1), "mech-hud");
    assert_eq!(widget_label(WIDGET_PRESET_2), "cinema-pulse");
    assert_eq!(widget_label(WIDGET_PRESET_3), "physical-gauge");

    // Scenes 0..6 (including 07 LUMINA 3DGS) render cleanly
    let mut st = StudioState::default();
    assert_eq!(STUDIO_SCENE_COUNT, 7);
    let z_m1 = zones.iter().find(|z| z.id == WIDGET_MODE_1).expect("m1");
    studio_pointer_down(&mut st, z_m1.x + 5.0, z_m1.y + 5.0);
    assert_eq!(st.render_mode, 1);
    assert!(!st.builder_active);

    let z_s4 = zones.iter().find(|z| z.id == WIDGET_SCENE_4).expect("s4");
    studio_pointer_down(&mut st, z_s4.x + 5.0, z_s4.y + 5.0);
    assert_eq!(st.scene_index, 4);
    assert!(!st.builder_active);

    let out = studio_render_frame(&mut st, 1280.0, 720.0, 0.0);
    assert!(out.scene.tri_count > 100);

    // Ensure preset_app_inspector canonical SHA matches ScreenBuilderSession initial SHA
    let s0 = ScreenBuilderSession::from_preset(0);
    assert_eq!(s0.last_sor_sha256, preset_app_inspector().sha256().unwrap());
    let _ = WIDGET_SCENE_0;
    let _ = RuntimeTarget::AppUi;
    let _ = PI;
}

#[test]
fn extreme_small_and_non_finite_viewports_produce_finite_frames_without_panic() {
    let viewports = [
        (320.0f32, 240.0f32, 0.0f32),
        (480.0, 720.0, 0.016),
        (517.0, 720.0, 0.016),
        (518.0, 720.0, 0.016),
        (0.0, 0.0, 0.0),
        (f32::NAN, f32::NAN, f32::NAN),
        (f32::INFINITY, 720.0, 0.0),
        (1280.0, f32::INFINITY, 0.0),
        (f32::NEG_INFINITY, -100.0, f32::INFINITY),
        (1.0, 10000.0, -100.0),
    ];

    for (w, h, dt) in viewports {
        for mode in 0..3u32 {
            let mut st = StudioState::default();
            let mut sess = ScreenBuilderSession::apply_preset(&mut st, 0);
            st.builder_mode = mode;
            let out = studio_render_frame_with_builder(&mut st, w, h, dt, None, Some(&mut sess));
            assert!(st.viewport_w >= 320.0 && st.viewport_w <= 8192.0 && st.viewport_w.is_finite());
            assert!(st.viewport_h >= 240.0 && st.viewport_h <= 8192.0 && st.viewport_h.is_finite());
            assert!(out.mvp_3d.iter().all(|v| v.is_finite()), "non-finite mvp_3d for ({w}, {h}, {dt})");
            assert!(out.mvp_ui.iter().all(|v| v.is_finite()), "non-finite mvp_ui for ({w}, {h}, {dt})");
            assert!(out.scene.data.iter().all(|v| v.is_finite()), "non-finite scene for ({w}, {h}, {dt})");
            assert!(out.ui.data.iter().all(|v| v.is_finite()), "non-finite ui for ({w}, {h}, {dt})");
        }
        let mut st_leg = StudioState::default();
        let out_leg = studio_render_frame(&mut st_leg, w, h, dt);
        assert!(out_leg.scene.data.iter().all(|v| v.is_finite()));
        assert!(out_leg.ui.data.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn hitzone_bounds_stay_within_viewport_at_320x240_800x600_and_1280x720() {
    for &(vw, vh) in &[(320.0f64, 240.0f64), (800.0, 600.0), (1280.0, 720.0)] {
        for in_builder in [false, true] {
            let modes = if in_builder { vec![0u32, 1, 2] } else { vec![0u32] };
            for bm in modes {
                let mut st = StudioState {
                    builder_active: in_builder,
                    scene_index: if in_builder { 5 } else { 0 },
                    builder_mode: bm,
                    ..StudioState::default()
                };
                let mut sess = ScreenBuilderSession::from_preset(0);
                let out = studio_render_frame_with_builder(
                    &mut st,
                    vw as f32,
                    vh as f32,
                    0.0,
                    None,
                    if in_builder { Some(&mut sess) } else { None },
                );
                let layout_zones = compute_ui_layout_for_state(&st, vw, vh);
                for z in out.hit_zones.iter().chain(layout_zones.iter()) {
                    assert!(
                        z.x.is_finite() && z.y.is_finite() && z.w.is_finite() && z.h.is_finite(),
                        "non-finite hitZone id={} at {}x{}",
                        z.id,
                        vw,
                        vh
                    );
                    assert!(
                        z.x >= 0.0
                            && z.y >= 0.0
                            && z.w > 0.0
                            && z.h > 0.0
                            && (z.x + z.w) <= (vw as f32) + 1.0e-3
                            && (z.y + z.h) <= (vh as f32) + 1.0e-3,
                        "OOB hitZone id={} rect=({},{},{},{}) at {}x{} builder={} mode={}",
                        z.id,
                        z.x,
                        z.y,
                        z.w,
                        z.h,
                        vw,
                        vh,
                        in_builder,
                        bm
                    );
                }
            }
        }
    }

    // Verify 1280x720 docked CAD panel coordinates (top bar 46px, bottom status 26px) and 800x600 stays <= 600
    let z720 = compute_ui_layout(1280.0, 720.0);
    let left720 = z720.iter().find(|z| z.id == WIDGET_PANEL_LEFT).expect("left 720");
    assert_eq!(left720.y, 46.0);
    assert_eq!(left720.h, 648.0);

    let z600 = compute_ui_layout(800.0, 600.0);
    let left600 = z600.iter().find(|z| z.id == WIDGET_PANEL_LEFT).expect("left 600");
    let right600 = z600.iter().find(|z| z.id == WIDGET_PANEL_RIGHT).expect("right 600");
    assert!(left600.y + left600.h <= 600.0);
    assert!(right600.y + right600.h <= 600.0);
}

#[test]
fn large_graph_180_plus_nodes_capacity_safety_and_canonical_json() {
    let mut st = StudioState {
        flatten_2d: true,
        auto_orbit: false,
        ..StudioState::default()
    };
    let mut sess = ScreenBuilderSession::apply_preset(&mut st, 0);
    let base_count = sess.graph.nodes.len();
    for _ in 0..185 {
        studio_key_down_with_builder(&mut st, b'n' as u32, Some(&mut sess));
    }
    studio_key_down_with_builder(&mut st, b'b' as u32, Some(&mut sess));
    assert_eq!(sess.graph.nodes.len(), base_count + 185);
    assert!(sess.graph.validate().is_ok());

    let json = sess.graph.to_canonical_json().expect("large graph canonical json");
    let parsed = VuxScreenGraph::from_canonical_json(&json).expect("large graph roundtrip parse");
    assert_eq!(parsed.nodes.len(), sess.graph.nodes.len());
    assert_eq!(parsed.sha256().expect("sha"), sess.last_sor_sha256);

    let out = studio_render_frame_with_builder(&mut st, 1280.0, 720.0, 0.0, None, Some(&mut sess));
    assert!(out.scene.tri_count > 100);
    assert!(out.scene.data.iter().all(|v| v.is_finite()));
    assert!(out.ui.data.iter().all(|v| v.is_finite()));
}

#[test]
fn small_extruded_rounded_rect_and_non_finite_state_render_safely() {
    let mut st = StudioState {
        zoom: f32::NAN,
        yaw: f32::INFINITY,
        pitch: f32::NEG_INFINITY,
        anim_time: f32::NAN,
        z_explode: f32::NAN,
        stiefel_t: f32::INFINITY,
        wire_width: f32::NAN,
        fps: f32::NAN,
        flatten_2d: false,
        auto_orbit: true,
        ..StudioState::default()
    };
    let mut sess = ScreenBuilderSession::apply_preset(&mut st, 0);
    st.flatten_2d = false;
    // Shrink node to test rw.min(rh) * 0.42 < 0.02 corner_radius clamp safety
    if let Some(node) = sess.graph.nodes.iter_mut().find(|n| n.geom.is_some()) {
        node.geom = Some(vux_math::PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::ZERO,
            half_extents_xy: [0.05, 0.05],
            corner_radius: 0.01,
            half_depth_z: 0.02,
            bevel_radius: 0.0,
        });
    }
    let out = studio_render_frame_with_builder(&mut st, 640.0, 480.0, 0.016, None, Some(&mut sess));
    assert!(out.mvp_3d.iter().all(|v| v.is_finite()));
    assert!(out.mvp_ui.iter().all(|v| v.is_finite()));
    assert!(out.scene.data.iter().all(|v| v.is_finite()));
    assert!(out.ui.data.iter().all(|v| v.is_finite()));
}

#[test]
fn capacity_218_plus_nodes_in_3d_mode_tess_4_bounds_triangles_and_stays_finite() {
    for preset_idx in 0..=1u32 {
        let mut st = StudioState::default();
        let mut sess = ScreenBuilderSession::apply_preset(&mut st, preset_idx);
        st.builder_mode = 2; // Engineer
        st.flatten_2d = false;
        st.tess_level = 4;
        st.show_bsp_planes = true;

        while sess.graph.nodes.len() < 220 {
            studio_key_down_with_builder(&mut st, b'n' as u32, Some(&mut sess));
        }
        assert!(sess.graph.nodes.len() >= 218);

        for render_mode in 0..=2u32 {
            st.render_mode = render_mode;
            let out = studio_render_frame_with_builder(
                &mut st,
                1280.0,
                720.0,
                0.016,
                None,
                Some(&mut sess),
            );
            assert!(
                out.scene.tri_count > 1000,
                "preset {} mode {} produced too few tris ({})",
                preset_idx,
                render_mode,
                out.scene.tri_count
            );
            assert!(
                out.scene.tri_count <= 48_545 && (out.scene.tri_count as usize) <= MAX_BUILDER_SCENE_TRIS,
                "preset {} mode {} exceeded scene triangle budget: {}",
                preset_idx,
                render_mode,
                out.scene.tri_count
            );
            assert!(out.scene.data.iter().all(|v| v.is_finite()));
            assert!(out.ui.data.iter().all(|v| v.is_finite()));
        }
    }
}

#[test]
fn live_html_top_layer_primitives_emit_after_body_in_2d_flatten_and_3d_bsp() {
    let make_box_prim = |id: u32, cx: f64, cy: f64, cz: f64, hx: f64, hy: f64, hz: f64, fill: OklchColor| -> RenderPrimitive {
        RenderPrimitive {
            id,
            dom_node_id: id + 1,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(cx, cy, cz),
                half_extents_xy: [hx, hy],
                corner_radius: 4.0,
                half_depth_z: hz,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(
                Vec3::new(cx - hx, cy - hy, cz - hz),
                Vec3::new(cx + hx, cy + hy, cz + hz),
            )
            .expect("aabb"),
            material: MaterialStyle {
                fill: PaintStyle::Solid(fill),
                stroke: PaintStyle::Solid(OklchColor::new(0.85, 0.05, 4.0, 1.0)),
                stroke_width: 1.0,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: fill.a >= 0.99,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        }
    };

    let body_col = OklchColor::new(0.20, 0.02, 4.4, 1.0);
    let modal_col = OklchColor::new(0.65, 0.20, 0.5, 1.0);
    let normal_prims = [
        make_box_prim(0, 360.0, 220.0, 0.0, 360.0, 220.0, 0.25, body_col),
        make_box_prim(1, 360.0, 220.0, 4.0, 280.0, 140.0, 1.0, OklchColor::new(0.95, 0.01, 4.0, 1.0)),
    ];
    let top_prims = [
        // <title> HUD bezel + <dialog open> scrim & modal card at z ~ 100+
        make_box_prim(2, 160.0, 410.0, 100.0, 140.0, 14.0, 1.5, OklchColor::new(0.28, 0.04, 4.2, 1.0)),
        make_box_prim(3, 360.0, 220.0, 99.0, 340.0, 200.0, 0.5, OklchColor::new(0.10, 0.01, 4.0, 0.65)),
        make_box_prim(4, 360.0, 220.0, 105.0, 160.0, 90.0, 2.0, modal_col),
    ];
    let slabs = [
        DynamicSlab { prim_index: 0, aabb: top_prims[0].aabb, is_top_layer: true, layer_order: 0 },
        DynamicSlab { prim_index: 1, aabb: top_prims[1].aabb, is_top_layer: true, layer_order: 1 },
        DynamicSlab { prim_index: 2, aabb: top_prims[2].aabb, is_top_layer: true, layer_order: 2 },
    ];
    let glyphs_pos = [
        PositionedGlyph { codepoint: 'M' as u32, glyph_idx: 0, pen_x: 340.0, pen_y: 220.0, pen_z: 107.2, scale: 16.0, weight: 400, slant_rad: 0.0, is_combining: false },
    ];
    let glyph_runs = [
        GlyphRunSpan {
            start: 0,
            len: 1,
            style: FontStyle::default(),
            transform: Transform3D::IDENTITY,
            color: OklchColor::new(0.96, 0.01, 4.0, 1.0),
            dom_node_id: 10,
        },
    ];

    let base_in = LiveHtmlSceneInput {
        primitives: &normal_prims,
        top_layer_primitives: &[],
        dynamic_slabs: &[],
        positioned_glyphs: &glyphs_pos,
        glyph_runs: &glyph_runs,
        gradient_stops: &[],
        contour_segs: &[],
        background: body_col,
        layout_width: 720.0,
        layout_height: 440.0,
        bsp_max_depth: 4,
        dom_node_count: 6,
        aria_node_count: 3,
        rev: 1,
    };
    let with_top_in = LiveHtmlSceneInput {
        top_layer_primitives: &top_prims,
        dynamic_slabs: &slabs,
        ..base_in
    };

    for flatten_2d in [true, false] {
        let mut st_base = StudioState {
            scene_index: 4,
            flatten_2d,
            auto_orbit: false,
            ..StudioState::default()
        };
        let mut st_top = st_base;
        let out_base = studio_render_frame_with_html(&mut st_base, 1280.0, 720.0, 0.0, Some(&base_in));
        let out_top = studio_render_frame_with_html(&mut st_top, 1280.0, 720.0, 0.0, Some(&with_top_in));
        assert!(
            out_top.scene.tri_count > out_base.scene.tri_count,
            "flatten_2d={flatten_2d}: top_layer_primitives must emit additional triangles ({} <= {})",
            out_top.scene.tri_count,
            out_base.scene.tri_count
        );
        assert!(out_top.scene.data.iter().all(|v| v.is_finite()));

        // Direct tessellator order check: in 2D Flatten, body slab is emitted before modal slab and glyph is last;
        // in 3D BSP, all top-layer + glyph Z positions remain strictly in front of camera near plane and behind eye.z = 5.4.
        let eye = Vec3::new(0.0, 0.0, 5.4);
        let mut col3d = Scene3DTessellator::with_capacity(512);
        let mut gcache = GlyphMeshCache::new(0);
        if flatten_2d {
            let mut flat = TriBuffer::with_capacity_tris(512);
            tessellate_live_html_scene(
                &with_top_in, &mut col3d, Some(&mut flat), &mut gcache, 1.35, false, false, true,
                TessRenderMode::SolidVector, eye,
            );
            assert!(flat.tri_count >= 50);
            // Modal card red channel dominates body's low-L blue/gray; verify modal color appears AFTER body triangles.
            let body_r = vux_math::oklch_to_linear_srgb_clamped(body_col).unwrap().r as f32;
            let modal_r = vux_math::oklch_to_linear_srgb_clamped(modal_col).unwrap().r as f32;
            let mut last_body_tri = None;
            let mut first_modal_tri = None;
            for t in 0..(flat.tri_count as usize) {
                let r = flat.data[t * 54 + 6];
                if (r - body_r).abs() < 0.01 {
                    last_body_tri = Some(t);
                }
                if (r - modal_r).abs() < 0.01 && first_modal_tri.is_none() {
                    first_modal_tri = Some(t);
                }
            }
            let lb = last_body_tri.expect("body triangles present");
            let fm = first_modal_tri.expect("modal top-layer triangles present");
            assert!(fm > lb, "top-layer modal tri ({fm}) must paint AFTER body tri ({lb})");
        } else {
            let mut out_buf = TriBuffer::with_capacity_tris(512);
            tessellate_live_html_scene(
                &with_top_in, &mut col3d, None, &mut gcache, 1.35, false, false, true,
                TessRenderMode::SolidVector, eye,
            );
            col3d.flush_back_to_front_with_eye_z(eye.z, &mut out_buf);
            assert!(out_buf.tri_count >= 60);
            for t in 0..(out_buf.tri_count as usize) {
                let vz = out_buf.data[t * 54 + 2];
                assert!(vz.is_finite() && vz < eye.z as f32, "vertex z {vz} must stay behind eye.z");
            }
        }
    }
}

#[test]
fn round3_studio_wcag22_targets_keyboard_activation_and_focus_ring_contrast() {
    use vux_render::studio_app::{WIDGET_NONE, studio_key_down};
    let mut st = StudioState {
        shader_preset: 4, // 05 WEB UI light theme
        ..StudioState::default()
    };
    let zones = compute_ui_layout_for_state(&st, 1280.0, 800.0);
    let interactive: Vec<_> = zones
        .iter()
        .filter(|z| z.id != WIDGET_NONE && z.id < 100)
        .collect();
    assert!(interactive.len() >= 30, "expected >=30 interactive Scene 01 controls");
    for z in &interactive {
        assert!(
            z.w >= 24.0 && z.h >= 24.0,
            "WCAG 2.2 SC 2.5.8 requires >=24x24px target on widget id={}, got {}x{}",
            z.id,
            z.w,
            z.h
        );
    }

    // Tab cycles forward, Shift+Tab (0x19) cycles backward, Enter activates focused widget!
    studio_key_down(&mut st, b'\t' as u32);
    let first_id = st.focused_id;
    assert_ne!(first_id, WIDGET_NONE);
    studio_key_down(&mut st, b'\t' as u32);
    let second_id = st.focused_id;
    assert_ne!(second_id, first_id);
    studio_key_down(&mut st, 0x19); // Shift+Tab returns to first_id
    assert_eq!(st.focused_id, first_id);

    // Focus WIDGET_MODE_1 and press Enter -> render_mode must switch to 1!
    st.focused_id = WIDGET_MODE_1;
    assert_eq!(st.render_mode, 0);
    studio_key_down(&mut st, b'\r' as u32);
    assert_eq!(st.render_mode, 1, "Enter must activate Tab-focused Studio widget");

    // Verify light 05 WEB UI focus ring renders deep cobalt (#1d4ed8) with contrast >= 3.0:1 on white!
    st.render_mode = 0;
    let out_light = studio_render_frame(&mut st, 1280.0, 800.0, 0.0);
    // Focus ring triangles are emitted on LAYER_BSP_ACCENT with deep cobalt linear RGB (b > 0.5, r < 0.05)
    let mut found_high_contrast_ring = false;
    for t in 0..(out_light.ui.tri_count as usize) {
        let base = t * 54;
        let r = out_light.ui.data[base + 6] as f64;
        let g = out_light.ui.data[base + 7] as f64;
        let b = out_light.ui.data[base + 8] as f64;
        if b > 0.5 && r < 0.05 && g < 0.15 {
            let y_ring = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let contrast_on_white = 1.05 / (y_ring + 0.05);
            if contrast_on_white >= 6.0 {
                found_high_contrast_ring = true;
                break;
            }
        }
    }
    assert!(
        found_high_contrast_ring,
        "Light 05 WEB UI theme must draw a WCAG >= 3.0:1 cobalt focus ring (not 1.18:1 yellow!)"
    );

    // Round 4: ALL 3 Scene 06 Builder modes (Play/Craft/Engineer) + resize handle satisfy >=24x24px,
    // AND focused sliders respond to keyboard ArrowRight/ArrowLeft/Enter (WCAG 2.1 SC 2.1.1)!
    for bm in 0u32..3 {
        let mut bst = StudioState {
            scene_index: 5,
            builder_active: true,
            builder_mode: bm,
            ..StudioState::default()
        };
        let mut sess = ScreenBuilderSession::apply_preset(&mut bst, 0);
        let bzones = compute_ui_layout_for_state(&bst, 1280.0, 720.0);
        for z in bzones.iter().filter(|z| z.id != WIDGET_NONE && z.id < 100) {
            assert!(
                z.w >= 24.0 && z.h >= 24.0,
                "Builder mode {bm} widget id={} must be >=24x24px, got {}x{}",
                z.id,
                z.w,
                z.h
            );
        }
        let bout = studio_render_frame_with_builder(&mut bst, 1280.0, 720.0, 0.0, None, Some(&mut sess));
        if let Some(rz) = bout.hit_zones.iter().find(|z| z.id == WIDGET_CANVAS_HANDLE_RESIZE) {
            assert!(
                rz.w >= 24.0 && rz.h >= 24.0,
                "Canvas resize handle must be >=24x24px, got {}x{}",
                rz.w,
                rz.h
            );
        }
    }

    // Keyboard slider adjustment: ArrowRight (0x1D), ArrowLeft (0x1C), and Enter on WIDGET_SL_ZOOM
    let mut sl_st = StudioState {
        focused_id: WIDGET_SL_ZOOM,
        ..StudioState::default()
    };
    let z0 = sl_st.zoom;
    studio_key_down(&mut sl_st, 0x1D);
    assert!(sl_st.zoom > z0 + 0.1, "ArrowRight (0x1D) must increment focused zoom slider");
    let z1 = sl_st.zoom;
    studio_key_down(&mut sl_st, 0x1C);
    assert!(sl_st.zoom < z1 - 0.1, "ArrowLeft (0x1C) must decrement focused zoom slider");
    let z2 = sl_st.zoom;
    studio_key_down(&mut sl_st, b'\r' as u32);
    assert!(sl_st.zoom > z2 + 0.1, "Enter must advance focused zoom slider");

    // Round 5: Keyboard `WIDGET_SL_EXPLODE` clears `flatten_2d` (parity with pointer drag) AND
    // Engineer right-dock `WIDGET_BTN_RESET` / `WIDGET_SCENE_0` hit-zones align exactly with drawn y!
    use vux_render::studio_app::{WIDGET_BTN_RESET, WIDGET_SL_EXPLODE};
    let mut exp_st = StudioState {
        flatten_2d: true,
        focused_id: WIDGET_SL_EXPLODE,
        z_explode: 1.0,
        ..StudioState::default()
    };
    studio_key_down(&mut exp_st, 0x1D); // ArrowRight
    assert!(
        !exp_st.flatten_2d && exp_st.z_explode > 1.1,
        "Keyboard adjustment of WIDGET_SL_EXPLODE must clear flatten_2d and advance z_explode"
    );

    let eng_st = StudioState {
        scene_index: 5,
        builder_active: true,
        builder_mode: 2, // Engineer
        ..StudioState::default()
    };
    let eng_zones = compute_ui_layout_for_state(&eng_st, 1280.0, 720.0);
    let z_reset = eng_zones.iter().find(|z| z.id == WIDGET_BTN_RESET).expect("eng reset");
    let z_scenes = eng_zones.iter().find(|z| z.id == WIDGET_SCENE_0).expect("eng scenes");
    assert!(
        (z_reset.y - 202.0).abs() < 0.01 && (z_scenes.y - 230.0).abs() < 0.01,
        "Engineer right dock hit-zones must match drawn y (202.0, 230.0), got ({}, {})",
        z_reset.y,
        z_scenes.y
    );
}

#[test]
fn mobile_phone_studio_layout_disjoints_bars_toggles_drawers_and_preserves_words() {
    for (vw, vh) in [(390.0f64, 844.0f64), (360.0f64, 800.0f64)] {
        let mut st = StudioState::default();
        assert_eq!(st.mobile_drawer, 0);
        let f_closed = studio_render_frame(&mut st, vw as f32, vh as f32, 0.0);
        assert!(f_closed.scene.tri_count > 100);
        assert!(f_closed.ui.data.iter().all(|v| v.is_finite()));
        assert!(
            !f_closed
                .hit_zones
                .iter()
                .any(|z| z.id == WIDGET_PANEL_LEFT || z.id == WIDGET_PANEL_RIGHT),
            "Closed mobile drawer must leave 3D canvas unobstructed at {}x{}",
            vw,
            vh
        );

        let check_bounds_and_disjoint = |zones: &[vux_render::studio_app::UiHitZone], tag: &str| {
            let clickables: Vec<_> = zones
                .iter()
                .filter(|z| z.id != WIDGET_PANEL_LEFT && z.id != WIDGET_PANEL_RIGHT)
                .collect();
            for z in zones {
                assert!(
                    z.x >= -0.01
                        && z.y >= -0.01
                        && (z.x + z.w) <= (vw as f32) + 0.5
                        && (z.y + z.h) <= (vh as f32) + 0.5
                        && z.w >= 16.0
                        && z.h >= 16.0,
                    "{tag}: OOB/tiny zone id={} rect=({},{},{},{}) in {}x{}",
                    z.id,
                    z.x,
                    z.y,
                    z.w,
                    z.h,
                    vw,
                    vh
                );
            }
            for i in 0..clickables.len() {
                for j in (i + 1)..clickables.len() {
                    let a = clickables[i];
                    let b = clickables[j];
                    let ox = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
                    let oy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
                    assert!(
                        ox <= 0.5 || oy <= 0.5,
                        "{tag}: clickable overlap id={} ({:?}) vs id={} ({:?}) at {}x{}",
                        a.id,
                        (a.x, a.y, a.w, a.h),
                        b.id,
                        (b.x, b.y, b.w, b.h),
                        vw,
                        vh
                    );
                }
            }
        };

        check_bounds_and_disjoint(&f_closed.hit_zones, "mobile_closed");

        // Open SCENES drawer via real pointer tap on WIDGET_MOBILE_SCENES
        let z_scenes = f_closed
            .hit_zones
            .iter()
            .find(|z| z.id == WIDGET_MOBILE_SCENES)
            .expect("WIDGET_MOBILE_SCENES");
        assert_eq!(
            studio_pointer_down(&mut st, z_scenes.x + z_scenes.w * 0.5, z_scenes.y + z_scenes.h * 0.5),
            1
        );
        assert_eq!(st.mobile_drawer, 1);
        let f_left = studio_render_frame(&mut st, vw as f32, vh as f32, 0.0);
        assert!(f_left.hit_zones.iter().any(|z| z.id == WIDGET_PANEL_LEFT));
        assert!(f_left.hit_zones.iter().any(|z| z.id == WIDGET_SCENE_4));
        check_bounds_and_disjoint(&f_left.hit_zones, "mobile_drawer_1");

        // Switch into Craft Builder while mobile_drawer == 1
        let mut sess = ScreenBuilderSession::from_preset(0);
        let z_craft = f_left
            .hit_zones
            .iter()
            .find(|z| z.id == WIDGET_BUILDER_CRAFT)
            .expect("WIDGET_BUILDER_CRAFT");
        assert_eq!(
            studio_pointer_down_with_builder(
                &mut st,
                z_craft.x + z_craft.w * 0.5,
                z_craft.y + z_craft.h * 0.5,
                Some(&mut sess)
            ),
            1
        );
        let f_left_builder =
            studio_render_frame_with_builder(&mut st, vw as f32, vh as f32, 0.0, None, Some(&mut sess));
        check_bounds_and_disjoint(&f_left_builder.hit_zones, "mobile_drawer_1_craft");

        // Close drawer via top-right "X" button
        let z_close = f_left_builder
            .hit_zones
            .iter()
            .find(|z| z.id == WIDGET_MOBILE_CLOSE)
            .expect("WIDGET_MOBILE_CLOSE");
        assert_eq!(
            studio_pointer_down_with_builder(
                &mut st,
                z_close.x + z_close.w * 0.5,
                z_close.y + z_close.h * 0.5,
                Some(&mut sess)
            ),
            1
        );
        assert_eq!(st.mobile_drawer, 0);

        // Open INSPECT drawer via WIDGET_MOBILE_INSPECT and verify word round-trip
        st.builder_active = false;
        st.scene_index = 0;
        let f_back = studio_render_frame(&mut st, vw as f32, vh as f32, 0.0);
        let z_insp = f_back
            .hit_zones
            .iter()
            .find(|z| z.id == WIDGET_MOBILE_INSPECT)
            .expect("WIDGET_MOBILE_INSPECT");
        assert_eq!(
            studio_pointer_down(&mut st, z_insp.x + z_insp.w * 0.5, z_insp.y + z_insp.h * 0.5),
            1
        );
        assert_eq!(st.mobile_drawer, 2);
        let words = st.to_words();
        assert_eq!(StudioState::from_words(&words).mobile_drawer, 2);

        let f_right = studio_render_frame(&mut st, vw as f32, vh as f32, 0.0);
        assert!(f_right.hit_zones.iter().any(|z| z.id == WIDGET_PANEL_RIGHT));
        assert!(f_right.hit_zones.iter().any(|z| z.id == WIDGET_SL_ZOOM));
        check_bounds_and_disjoint(&f_right.hit_zones, "mobile_drawer_2");
    }
}
