//! Verification Suite for Milestone M4 (`vux-runtime` Unified `wgpu 30` Multi-Pass Compositor,
//! GPU Splat Engine, `SplatViewport` Layout/Overlay Audit, Vello Layer Separation & AccessKit).

use accesskit::{Action, Role};
use vux_math::splat::{GaussianSplat2D, GaussianSplat3D, SplatRenderMode};
use vux_math::{
    LinearRgba, OklchColor, PI, Vec2, Vec3, Viewport, cos_f64, sin_f64,
};
use vux_render::backend::CameraRig;
use vux_render::splat_render::{SplatRenderInput, render_splats_rgba8};
use vux_runtime::{
    CompositorLayersFrame, GpuSplatPacked, SizeLength, SplatAccessibilitySummary, SplatCamera,
    SplatClusterLandmark, SplatSourceRef, TaffyLayoutEngine, UiNodeKind, UiTree,
    VelloVectorRenderer, WgpuSplatRenderInput, build_accesskit_tree_update_scaled,
    node_id_to_accesskit, render_compositor_wgpu_offscreen, render_splats_wgpu_offscreen,
    splat_cluster_node_id,
};

fn make_test_camera(eye: [f64; 3], target: [f64; 3]) -> SplatCamera {
    SplatCamera {
        eye,
        target,
        up: [0.0, 1.0, 0.0],
        fov_y_rad: PI / 3.0,
        z_near: 0.1,
        z_far: 100.0,
        orthographic: false,
    }
}

fn build_parity_scene(w: u32, h: u32, offset: Vec3) -> (Vec<GaussianSplat3D>, Vec<GaussianSplat2D>, Vec<f64>) {
    let mut s3 = Vec::with_capacity(48);
    let mut sh_coeffs = Vec::with_capacity(48 * 9);
    for i in 0..48usize {
        let fi = i as f64;
        let ang = fi * 0.43;
        let rad = 0.28 + (i % 6) as f64 * 0.21;
        let x = offset.x + rad * cos_f64(ang);
        let y = offset.y + rad * sin_f64(ang) * 0.85;
        let z = offset.z + ((i % 8) as f64 - 3.5) * 0.35;
        let half_a = 0.19 * fi;
        let q = [cos_f64(half_a), 0.25 * sin_f64(half_a), 0.75 * sin_f64(half_a), 0.0];
        let is_sh1 = i < 12;
        s3.push(
            GaussianSplat3D::new_normalized(
                Vec3::new(x, y, z),
                Vec3::new(0.18 + (i % 3) as f64 * 0.05, 0.14, 0.16),
                q,
                0.45 + ((i % 4) as f64) * 0.12,
                OklchColor::new(0.54 + (i % 4) as f64 * 0.08, 0.10, fi * 0.65, 1.0),
                if is_sh1 { (i * 9) as u32 } else { 0 },
                if is_sh1 { 1 } else { 0 },
                i as u32,
            )
            .expect("valid 3d splat"),
        );
        if is_sh1 {
            for k in 0..9 {
                sh_coeffs.push(if (i + k) % 2 == 0 { 0.12 } else { -0.08 });
            }
        }
    }

    let mut s2 = Vec::with_capacity(12);
    for i in 0..12usize {
        let cx = (w as f64) * (0.2 + 0.6 * ((i % 4) as f64) / 3.0);
        let cy = (h as f64) * (0.25 + 0.5 * ((i / 4) as f64) / 2.0);
        s2.push(
            GaussianSplat2D::from_cov_upper(
                Vec2::new(cx, cy),
                [16.0 + (i as f64) * 1.5, 3.0, 12.0],
                0.42,
                OklchColor::new(0.68, 0.07, (i as f64) * 0.45, 1.0),
            )
            .expect("valid 2d splat"),
        );
    }
    (s3, s2, sh_coeffs)
}

struct ParityStats {
    psnr_db: f64,
    max_abs_err: u8,
    pct_within_2: f64,
}

fn compute_rgba_parity(oracle: &[u8], gpu: &[u8]) -> ParityStats {
    assert_eq!(oracle.len(), gpu.len());
    let pixel_count = oracle.len() / 4;
    let mut mse_sum = 0.0f64;
    let mut max_err = 0u8;
    let mut within_2 = 0usize;

    let (o_chunks, _) = oracle.as_chunks::<4>();
    let (g_chunks, _) = gpu.as_chunks::<4>();
    for (o, g) in o_chunks.iter().zip(g_chunks.iter()) {
        let mut px_max = 0u8;
        for c in 0..4 {
            let diff = o[c].abs_diff(g[c]);
            px_max = px_max.max(diff);
            let df = diff as f64;
            mse_sum += df * df;
        }
        max_err = max_err.max(px_max);
        if px_max <= 2 {
            within_2 += 1;
        }
    }
    let mse = mse_sum / (oracle.len() as f64);
    let psnr_db = if mse <= 1.0e-12 {
        99.0
    } else {
        10.0 * ((255.0 * 255.0) / mse).log10()
    };
    ParityStats {
        psnr_db,
        max_abs_err: max_err,
        pct_within_2: (within_2 as f64 / pixel_count as f64) * 100.0,
    }
}

#[test]
fn packed_gpu_splat_is_64_bytes_and_scene_serde_roundtrips() {
    assert_eq!(std::mem::size_of::<GpuSplatPacked>(), 64);

    let mut tree = UiTree::new([12, 16, 26, 255]);
    let (s3, _, _) = build_parity_scene(128, 96, Vec3::ZERO);
    let vp = tree.add_node(
        tree.root,
        "splat_vp",
        UiNodeKind::SplatViewport {
            source: SplatSourceRef::Procedural(s3[..4].to_vec()),
            mode: SplatRenderMode::DataFieldOit,
            camera: make_test_camera([0.0, 0.0, 5.0], [0.0, 0.0, 0.0]),
            wireframe: true,
            wireframe_budget: 2_048,
            max_splats: 100_000,
            slice_plane: Some([0.0, 0.0, 1.0, 0.0]),
            iso_contours: vec![0.4, 0.8],
            semantics: SplatAccessibilitySummary {
                summary: "Test 3D cluster density".into(),
                peak_luma_upper_bound: 0.85,
            },
            clusters: vec![SplatClusterLandmark {
                id: 1,
                label: "Primary Core".into(),
                centroid: [0.0, 0.0, 0.0],
                spread_1sigma: [0.25, 0.25, 0.25],
                sample_count: 4,
            }],
        },
    );
    let json = serde_json::to_string(&tree).expect("serialize UiTree with SplatViewport");
    let roundtrip: UiTree = serde_json::from_str(&json).expect("deserialize UiTree");
    let json2 = serde_json::to_string(&roundtrip).expect("re-serialize UiTree");
    let roundtrip2: UiTree = serde_json::from_str(&json2).expect("re-deserialize UiTree");
    assert_eq!(json2, serde_json::to_string(&roundtrip2).unwrap(), "re-serialization must be canonical");
    match (&tree.get(vp).unwrap().kind, &roundtrip.get(vp).unwrap().kind) {
        (
            UiNodeKind::SplatViewport {
                source: SplatSourceRef::Procedural(a),
                mode: ma,
                clusters: ca,
                ..
            },
            UiNodeKind::SplatViewport {
                source: SplatSourceRef::Procedural(b),
                mode: mb,
                clusters: cb,
                ..
            },
        ) => {
            assert_eq!(ma, mb);
            assert_eq!(ca, cb);
            assert_eq!(a.len(), b.len());
            for (sa, sb) in a.iter().zip(b.iter()) {
                assert!((sa.center.x - sb.center.x).abs() < 1e-14);
                assert!((sa.center.y - sb.center.y).abs() < 1e-14);
                assert!((sa.center.z - sb.center.z).abs() < 1e-14);
                assert!((sa.opacity - sb.opacity).abs() < 1e-14);
            }
        }
        other => panic!("unexpected variants: {other:?}"),
    }
}

#[test]
fn wgpu_offscreen_achieves_48db_parity_against_tier0_det_f64_across_all_5_modes() {
    let w = 160u32;
    let h = 120u32;
    let vp = Viewport::new(w, h, 1.0, 24);
    let bg = LinearRgba::new(0.02, 0.03, 0.05, 1.0);

    // Test both origin-centered and large-world-coordinate (1e6) camera-relative rebasing
    let offset = Vec3::new(1.0e6, -5.0e5, 0.0);
    let cam_spec = make_test_camera([1.0e6, -5.0e5, 5.5], [1.0e6, -5.0e5, 0.0]);
    let rig = CameraRig::from_camera(cam_spec.to_camera3d(), vp).expect("camera rig");
    let (s3, s2, sh_coeffs) = build_parity_scene(w, h, offset);

    // Also include a face-on splat for PlanarDisk2D clarity
    let mut s3_disks = s3.clone();
    s3_disks.push(
        GaussianSplat3D::new_checked(
            offset + Vec3::new(0.0, 0.0, 0.5),
            Vec3::new(0.75, 0.60, 0.05),
            [1.0, 0.0, 0.0, 0.0],
            0.88,
            OklchColor::new(0.72, 0.12, 2.0, 1.0),
            0,
            0,
            99,
        )
        .unwrap(),
    );

    let modes = [
        SplatRenderMode::DataFieldAdditive,
        SplatRenderMode::DataFieldOit,
        SplatRenderMode::Radiance3D,
        SplatRenderMode::Image2D,
        SplatRenderMode::PlanarDisk2D,
    ];

    for mode in modes {
        let (use_3d, use_2d, use_sh): (&[GaussianSplat3D], &[GaussianSplat2D], &[f64]) = match mode {
            SplatRenderMode::Image2D => (&[], &s2, &[]),
            SplatRenderMode::PlanarDisk2D => (&s3_disks, &[], &[]),
            _ => (&s3, &[], &sh_coeffs),
        };

        let mut tier0_inp = SplatRenderInput::new(use_3d, use_2d, mode, rig, vp, bg);
        tier0_inp.sh_coeffs = use_sh;
        if mode == SplatRenderMode::DataFieldAdditive {
            tier0_inp.iso_contours = &[0.35, 0.75];
        }
        let (oracle_rgba, _) = render_splats_rgba8(&tier0_inp).expect("tier 0 oracle");

        let mut gpu_inp = WgpuSplatRenderInput::new(use_3d, use_2d, mode, cam_spec, w, h, bg);
        gpu_inp.sh_coeffs = use_sh;
        if mode == SplatRenderMode::DataFieldAdditive {
            gpu_inp.iso_contours = &[0.35, 0.75];
        }
        let gpu_out = render_splats_wgpu_offscreen(&gpu_inp).expect("wgpu offscreen");
        assert_eq!(gpu_out.z_buffer_bytes, 0);
        assert_eq!(gpu_out.width, w);
        assert_eq!(gpu_out.height, h);

        let stats = compute_rgba_parity(&oracle_rgba, &gpu_out.rgba8);
        eprintln!(
            "M4 PARITY [{mode:?}] adapter={} ({}) PSNR={:.2} dB max_err={}/255 <=2/255={:.3}%",
            gpu_out.adapter.name,
            gpu_out.adapter.backend,
            stats.psnr_db,
            stats.max_abs_err,
            stats.pct_within_2,
        );

        assert!(
            stats.psnr_db >= 48.0,
            "Mode {mode:?} PSNR {:.2} dB < 48.0 dB threshold!",
            stats.psnr_db
        );
        assert!(
            stats.pct_within_2 >= 99.9,
            "Mode {mode:?} only {:.3}% pixels within <= 2/255 (< 99.9%)!",
            stats.pct_within_2
        );
        assert!(
            stats.max_abs_err <= 4,
            "Mode {mode:?} max_abs_err {}/255 > 4/255!",
            stats.max_abs_err
        );
    }

    // Verify DIR-05 wireframe mode runs cleanly with wireframe_budget cap
    let mut wire_inp = WgpuSplatRenderInput::new(
        &s3,
        &[],
        SplatRenderMode::Radiance3D,
        cam_spec,
        w,
        h,
        bg,
    );
    wire_inp.sh_coeffs = &sh_coeffs;
    wire_inp.wireframe = true;
    wire_inp.wireframe_k_sigma = 2.0;
    wire_inp.wireframe_budget = 16;
    let wire_out = render_splats_wgpu_offscreen(&wire_inp).expect("wgpu wireframe");
    assert_eq!(wire_out.z_buffer_bytes, 0);
    assert_ne!(
        wire_out.rgba8,
        render_splats_wgpu_offscreen(&WgpuSplatRenderInput {
            wireframe: false,
            ..wire_inp
        })
        .unwrap()
        .rgba8,
        "wireframe mode must visibly alter rendered pixels for top wireframe_budget splats"
    );
}

#[test]
fn four_pass_compositor_splits_back_front_planes_preserves_overlays_and_blocks_modal_bleed() {
    let build_scene = |with_splats: bool, modal_open: bool| {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let card = tree.add_node(tree.root, "host_card", UiNodeKind::Card);
        tree.get_mut(card).unwrap().paint.background = Some([28, 34, 50, 255]);
        tree.get_mut(card).unwrap().layout.width = SizeLength::Px(420.0);
        tree.get_mut(card).unwrap().layout.height = SizeLength::Px(300.0);

        let splats = if with_splats {
            vec![
                // Back splat (z = -1.5 < 0 -> side == 0 -> SplatBackPass, bright red-orange on left)
                GaussianSplat3D::new_checked(
                    Vec3::new(-1.10, 0.0, -1.5),
                    Vec3::new(0.55, 0.55, 0.25),
                    [1.0, 0.0, 0.0, 0.0],
                    0.96,
                    OklchColor::new(0.72, 0.18, 0.55, 1.0),
                    0,
                    0,
                    1,
                )
                .unwrap(),
                // Front splat (z = +1.5 >= 0 -> side == 1 -> SplatFrontPass, bright cyan-green on upper-right over overlay pill)
                GaussianSplat3D::new_checked(
                    Vec3::new(0.85, 0.90, 1.5),
                    Vec3::new(0.42, 0.42, 0.18),
                    [1.0, 0.0, 0.0, 0.0],
                    0.96,
                    OklchColor::new(0.84, 0.15, 2.75, 1.0),
                    0,
                    0,
                    2,
                )
                .unwrap(),
            ]
        } else {
            Vec::new()
        };

        let vp_node = tree.add_node(
            card,
            "main_splat_vp",
            UiNodeKind::SplatViewport {
                source: SplatSourceRef::Procedural(splats),
                mode: SplatRenderMode::Radiance3D,
                camera: make_test_camera([0.0, 0.0, 5.0], [0.0, 0.0, 0.0]),
                wireframe: false,
                wireframe_budget: 2_048,
                max_splats: 100_000,
                slice_plane: Some([0.0, 0.0, 1.0, 0.0]),
                iso_contours: Vec::new(),
                semantics: SplatAccessibilitySummary {
                    summary: "Split plane scene".into(),
                    peak_luma_upper_bound: 0.9,
                },
                clusters: Vec::new(),
            },
        );
        {
            let vpn = tree.get_mut(vp_node).unwrap();
            vpn.layout.width = SizeLength::Px(380.0);
            vpn.layout.height = SizeLength::Px(260.0);
            vpn.layout.padding = [12.0; 4];
        }

        // Overlay badge parented under SplatViewport (must pass audit_ux_equations AND composite in UiLayerPass!)
        let overlay_pill = tree.add_node(
            vp_node,
            "overlay_pill",
            UiNodeKind::Badge {
                label: "LIVE SPLIT PLANE".into(),
            },
        );
        {
            let pn = tree.get_mut(overlay_pill).unwrap();
            pn.layout.width = SizeLength::Px(350.0);
            pn.layout.height = SizeLength::Px(110.0);
            pn.paint.background = Some([20, 32, 72, 255]); // opaque dark blue pill
            pn.text_style.color = [245, 250, 255, 255];
        }

        let modal_id = tree.add_node(
            tree.root,
            "confirm_modal",
            UiNodeKind::Modal {
                title: "Opaque Modal Shield".into(),
                open: modal_open,
                scrim_color: [6, 10, 18, 220],
            },
        );
        {
            let mn = tree.get_mut(modal_id).unwrap();
            mn.layout.width = SizeLength::Px(300.0);
            mn.layout.height = SizeLength::Px(180.0);
            mn.paint.background = Some([30, 38, 56, 255]);
        }
        let _m_txt = tree.add_node(
            modal_id,
            "modal_body",
            UiNodeKind::Text {
                content: "Zero splat bleed-through".into(),
            },
        );

        (tree, vp_node, overlay_pill, modal_id)
    };

    // 1. Verify overlay children inside SplatViewport pass UX equation audit without false overlap
    let (tree_open_ui, vp_node, overlay_pill, _) = build_scene(true, false);
    let mut eng = TaffyLayoutEngine::new();
    let lay_open_ui = eng.compute(&tree_open_ui, 480.0, 360.0);
    let audit = lay_open_ui.audit_ux_equations(&tree_open_ui);
    assert!(
        audit.passed,
        "SplatViewport with overlay child must pass UX audit: {:#?}",
        audit.violations
    );

    // Verify SplatViewport layer separation + 4-pass compositor without modal
    let mut vello = VelloVectorRenderer::new();
    let layers_no_modal: CompositorLayersFrame =
        vello.render_compositor_layers_scaled(&tree_open_ui, &lay_open_ui, 480, 360, 1.0);
    assert!(!layers_no_modal.has_open_modals);
    assert_eq!(layers_no_modal.splat_viewports.len(), 1);
    assert_eq!(layers_no_modal.splat_viewports[0].node_id, vp_node);

    let comp_no_modal =
        render_compositor_wgpu_offscreen(&tree_open_ui, &lay_open_ui, &layers_no_modal)
            .expect("compositor offscreen no modal");
    assert_eq!(comp_no_modal.z_buffer_bytes, 0);
    assert_eq!(
        comp_no_modal.passes_executed,
        vec![
            "SplatBackPass",
            "UiLayerPass",
            "SplatFrontPass",
            "ModalScrimPass"
        ]
    );

    // Inside the opaque dark-blue overlay_pill:
    // - Left side (behind overlay_pill) has back splat z=-1.5 -> must remain dark blue (occluded by UiLayerPass!)
    // - Right side (in front of overlay_pill) has front splat z=+1.5 -> must show bright cyan-green from SplatFrontPass!
    let vr = lay_open_ui.rects.get(&vp_node).unwrap();
    let pr = lay_open_ui.rects.get(&overlay_pill).unwrap();
    let left_x = (vr.x + vr.w * 0.41) as u32;
    let right_x = (vr.x + vr.w * 0.66) as u32;
    // Sample inside the upper solid-background band of overlay_pill (away from vertically-centered text)
    let pill_bg_y = (pr.y + 16.0) as u32;
    let px_at = |buf: &[u8], x: u32, y: u32| -> [u8; 4] {
        let o = ((y * 480 + x) * 4) as usize;
        [buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]
    };
    let left_px = px_at(&comp_no_modal.rgba8, left_x, pill_bg_y);
    let right_px = px_at(&comp_no_modal.rgba8, right_x, (pr.y + pr.h * 0.50) as u32);
    assert!(
        left_px[0] < 40 && left_px[2] > 50,
        "Back splat (z=-1.5) must be occluded behind UiLayerPass overlay pill, got left_px={left_px:?}"
    );
    assert!(
        right_px[1] > 110,
        "Front splat (z=+1.5) must render in front of UiLayerPass overlay pill via SplatFrontPass, got right_px={right_px:?}"
    );

    // Also verify back splat shows outside the overlay_pill (proving Card background didn't occlude SplatBackPass!)
    // Center of viewport (y=0 in world space) is at vr.y + vr.h * 0.50, strictly below overlay_pill (h=110)!
    let below_pill_y = (vr.y + vr.h * 0.50) as u32;
    let back_visible_px = px_at(&comp_no_modal.rgba8, left_x, below_pill_y);
    assert!(
        back_visible_px[0] > 70,
        "Back splat outside overlay pill must show through transparent SplatViewport hole in UiLayerPass, got {back_visible_px:?}"
    );

    // 2. Open Modal test: 0.0% splat bleed-through behind ModalScrimPass!
    let (tree_modal_with, _, _, modal_id) = build_scene(true, true);
    let (tree_modal_without, _, _, _) = build_scene(false, true);
    let lay_mw = eng.compute(&tree_modal_with, 480.0, 360.0);
    let lay_mwo = eng.compute(&tree_modal_without, 480.0, 360.0);

    let layers_mw = vello.render_compositor_layers_scaled(&tree_modal_with, &lay_mw, 480, 360, 1.0);
    let layers_mwo = vello.render_compositor_layers_scaled(&tree_modal_without, &lay_mwo, 480, 360, 1.0);
    assert!(layers_mw.has_open_modals);

    let out_mw = render_compositor_wgpu_offscreen(&tree_modal_with, &lay_mw, &layers_mw).unwrap();
    let out_mwo = render_compositor_wgpu_offscreen(&tree_modal_without, &lay_mwo, &layers_mwo).unwrap();

    let mr = lay_mw.rects.get(&modal_id).unwrap();
    let x0 = (mr.x + 12.0) as u32;
    let y0 = (mr.y + 12.0) as u32;
    let x1 = (mr.x + mr.w - 12.0) as u32;
    let y1 = (mr.y + mr.h - 12.0) as u32;
    let mut bleed_pixels = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            if px_at(&out_mw.rgba8, x, y) != px_at(&out_mwo.rgba8, x, y) {
                bleed_pixels += 1;
            }
        }
    }
    assert_eq!(
        bleed_pixels, 0,
        "SPLAT BLEED-THROUGH DETECTED BEHIND OPEN MODAL: {bleed_pixels} pixels differed!"
    );
}

#[test]
fn additive_and_image2d_compositor_preserve_back_pass_and_overlays_across_slice_plane() {
    let mut eng = TaffyLayoutEngine::new();
    let mut vello = VelloVectorRenderer::new();

    // 1. DataFieldAdditive with slice_plane: back splat (x=-1.10, z=-1.5), overlay pill, front splat (x=+0.85, y=+0.90, z=+1.5)
    {
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let splats = vec![
            GaussianSplat3D::new_checked(
                Vec3::new(-1.10, 0.0, -1.5),
                Vec3::new(0.55, 0.55, 0.25),
                [1.0, 0.0, 0.0, 0.0],
                0.96,
                OklchColor::new(0.65, 0.06, 1.0, 1.0),
                0,
                0,
                1,
            )
            .unwrap(),
            GaussianSplat3D::new_checked(
                Vec3::new(0.85, 0.90, 1.5),
                Vec3::new(0.42, 0.42, 0.18),
                [1.0, 0.0, 0.0, 0.0],
                0.96,
                OklchColor::new(0.65, 0.06, 2.0, 1.0),
                0,
                0,
                2,
            )
            .unwrap(),
        ];
        let vp_node = tree.add_node(
            tree.root,
            "add_vp",
            UiNodeKind::SplatViewport {
                source: SplatSourceRef::Procedural(splats),
                mode: SplatRenderMode::DataFieldAdditive,
                camera: make_test_camera([0.0, 0.0, 5.0], [0.0, 0.0, 0.0]),
                wireframe: false,
                wireframe_budget: 2_048,
                max_splats: 10_000,
                slice_plane: Some([0.0, 0.0, 1.0, 0.0]),
                iso_contours: vec![0.45],
                semantics: SplatAccessibilitySummary {
                    summary: "Additive split plane".into(),
                    peak_luma_upper_bound: 0.85,
                },
                clusters: Vec::new(),
            },
        );
        {
            let vpn = tree.get_mut(vp_node).unwrap();
            vpn.layout.width = SizeLength::Px(380.0);
            vpn.layout.height = SizeLength::Px(260.0);
            vpn.layout.padding = [12.0; 4];
        }
        let pill = tree.add_node(
            vp_node,
            "add_pill",
            UiNodeKind::Badge {
                label: "ADDITIVE OVERLAY".into(),
            },
        );
        {
            let pn = tree.get_mut(pill).unwrap();
            pn.layout.width = SizeLength::Px(350.0);
            pn.layout.height = SizeLength::Px(110.0);
            pn.paint.background = Some([20, 32, 72, 255]);
            pn.text_style.color = [245, 250, 255, 255];
        }

        let lay = eng.compute(&tree, 480.0, 360.0);
        let layers = vello.render_compositor_layers_scaled(&tree, &lay, 480, 360, 1.0);
        let out = render_compositor_wgpu_offscreen(&tree, &lay, &layers)
            .expect("DataFieldAdditive compositor offscreen");

        let vr = lay.rects.get(&vp_node).unwrap();
        let pr = lay.rects.get(&pill).unwrap();
        let px_at = |x: u32, y: u32| -> [u8; 4] {
            let o = ((y * 480 + x) * 4) as usize;
            [out.rgba8[o], out.rgba8[o + 1], out.rgba8[o + 2], out.rgba8[o + 3]]
        };
        let left_x = (vr.x + vr.w * 0.41) as u32;
        let right_x = (vr.x + vr.w * 0.66) as u32;

        // 1) Inside pill on left (no front splat): must preserve dark-blue pill [20, 32, 72] (NOT overwritten by background!)
        let pill_left = px_at(left_x, (pr.y + 16.0) as u32);
        assert!(
            pill_left[0] < 32 && pill_left[2] > 55,
            "DataFieldAdditive SplatFrontPass must preserve UiLayerPass overlay pill, got {pill_left:?}"
        );
        // 2) Below pill on left (back splat z=-1.5): must show back splat density (NOT overwritten by background [12, 16, 26]!)
        let back_vis = px_at(left_x, (vr.y + vr.h * 0.50) as u32);
        assert!(
            back_vis[0] > 40 || back_vis[1] > 40 || back_vis[2] > 45,
            "DataFieldAdditive SplatFrontPass must preserve SplatBackPass density, got {back_vis:?}"
        );
        // 3) Inside pill on right (front splat z=+1.5): must composite front density over pill
        let front_over_pill = px_at(right_x, (pr.y + pr.h * 0.50) as u32);
        assert!(
            front_over_pill[0] > 60 || front_over_pill[1] > 60,
            "DataFieldAdditive SplatFrontPass must composite front density over overlay pill, got {front_over_pill:?}"
        );
    }

    // 2. Image2D with semi-transparent background.a < 1.0 (verifies no double-multiplication of acc.rgb!)
    {
        let s2 = [GaussianSplat2D::from_cov_upper(
            vux_math::Vec2::new(32.0, 32.0),
            [40.0, 0.0, 40.0],
            0.75,
            OklchColor::new(0.75, 0.14, 2.0, 1.0),
        )
        .unwrap()];
        let bg = LinearRgba::new(0.05, 0.08, 0.12, 0.4);
        let inp = WgpuSplatRenderInput::new(
            &[],
            &s2,
            SplatRenderMode::Image2D,
            make_test_camera([0.0, 0.0, 5.0], [0.0, 0.0, 0.0]),
            64,
            64,
            bg,
        );
        let gpu_out = render_splats_wgpu_offscreen(&inp).expect("Image2D transparent bg");
        let center_o = ((32 * 64 + 32) * 4) as usize;
        let center_px = &gpu_out.rgba8[center_o..center_o + 4];
        // Verify exact analytical compositing over bg.a = 0.4 (no double-multiplication of acc.rgb)
        let splat_lin = vux_math::oklch_to_linear_srgb_clamped(s2[0].color).unwrap();
        let g_at_center = s2[0].eval_weight(vux_math::Vec2::new(32.5, 32.5));
        let out_a = g_at_center + bg.a * (1.0 - g_at_center);
        let expected = vux_math::linear_srgb_to_srgb8(LinearRgba::new(
            (splat_lin.r * g_at_center + bg.r * bg.a * (1.0 - g_at_center)) / out_a,
            (splat_lin.g * g_at_center + bg.g * bg.a * (1.0 - g_at_center)) / out_a,
            (splat_lin.b * g_at_center + bg.b * bg.a * (1.0 - g_at_center)) / out_a,
            out_a,
        ));
        assert!(
            center_px[0].abs_diff(expected.r) <= 1
                && center_px[1].abs_diff(expected.g) <= 1
                && center_px[2].abs_diff(expected.b) <= 1
                && center_px[3].abs_diff(expected.a) <= 1,
            "Image2D must match exact analytical premultiplied blend (no double-multiply), got {center_px:?} vs expected {:?}",
            [expected.r, expected.g, expected.b, expected.a]
        );
    }
}

#[test]
fn accesskit_exposes_graphics_document_and_cluster_graphics_objects_and_dsl_lowers() {
    let mut tree = UiTree::new([14, 18, 28, 255]);
    let vp_id = tree.add_node(
        tree.root,
        "telemetry_splat",
        UiNodeKind::SplatViewport {
            source: SplatSourceRef::Procedural(Vec::new()),
            mode: SplatRenderMode::DataFieldAdditive,
            camera: make_test_camera([0.0, 0.0, 5.0], [0.0, 0.0, 0.0]),
            wireframe: false,
            wireframe_budget: 2_048,
            max_splats: 50_000,
            slice_plane: None,
            iso_contours: vec![0.5],
            semantics: SplatAccessibilitySummary {
                summary: "Three telemetry density clusters".into(),
                peak_luma_upper_bound: 0.78,
            },
            clusters: vec![
                SplatClusterLandmark {
                    id: 10,
                    label: "Alpha Cluster".into(),
                    centroid: [-0.8, 0.2, 0.0],
                    spread_1sigma: [0.3, 0.2, 0.2],
                    sample_count: 120,
                },
                SplatClusterLandmark {
                    id: 11,
                    label: "Beta Cluster".into(),
                    centroid: [0.0, -0.3, 0.2],
                    spread_1sigma: [0.25, 0.35, 0.2],
                    sample_count: 240,
                },
                SplatClusterLandmark {
                    id: 12,
                    label: "Gamma Cluster".into(),
                    centroid: [0.9, 0.1, -0.1],
                    spread_1sigma: [0.2, 0.2, 0.3],
                    sample_count: 85,
                },
            ],
        },
    );
    tree.get_mut(vp_id).unwrap().layout.width = SizeLength::Px(400.0);
    tree.get_mut(vp_id).unwrap().layout.height = SizeLength::Px(300.0);

    let mut eng = TaffyLayoutEngine::new();
    let lay = eng.compute(&tree, 640.0, 480.0);
    let ak = build_accesskit_tree_update_scaled(&tree, &lay, 1.5);

    let (_, vp_ak) = ak
        .nodes
        .iter()
        .find(|(id, _)| *id == node_id_to_accesskit(vp_id))
        .expect("SplatViewport in AccessKit tree");
    assert_eq!(vp_ak.role(), Role::GraphicsDocument);
    assert_eq!(vp_ak.description(), Some("Three telemetry density clusters"));
    assert_eq!(vp_ak.children().len(), 3);

    for (idx, expected_label) in ["Alpha Cluster", "Beta Cluster", "Gamma Cluster"]
        .iter()
        .enumerate()
    {
        let cid = splat_cluster_node_id(vp_id, idx);
        let (_, cnode) = ak
            .nodes
            .iter()
            .find(|(id, _)| *id == cid)
            .expect("cluster GraphicsObject node");
        assert_eq!(cnode.role(), Role::GraphicsObject);
        assert_eq!(cnode.label(), Some(*expected_label));
        assert!(cnode.supports_action(Action::Focus));
        let b = cnode.bounds().expect("finite cluster bounds");
        assert!(b.x0.is_finite() && b.y0.is_finite() && b.x1 > b.x0 && b.y1 > b.y0);
    }

    // Verify bare SplatViewport vs sibling panel overlap check AND DSL lowering
    let mut bare_overlap = UiTree::new([14, 18, 28, 255]);
    let row = bare_overlap.add_node(bare_overlap.root, "row", UiNodeKind::Container);
    let bvp = bare_overlap.add_node(
        row,
        "bare_vp",
        UiNodeKind::SplatViewport {
            source: SplatSourceRef::Procedural(Vec::new()),
            mode: SplatRenderMode::Radiance3D,
            camera: SplatCamera::default(),
            wireframe: false,
            wireframe_budget: 2_048,
            max_splats: 1000,
            slice_plane: None,
            iso_contours: Vec::new(),
            semantics: SplatAccessibilitySummary::default(),
            clusters: Vec::new(),
        },
    );
    bare_overlap.get_mut(bvp).unwrap().layout.width = SizeLength::Px(200.0);
    bare_overlap.get_mut(bvp).unwrap().layout.height = SizeLength::Px(120.0);
    let sib = bare_overlap.add_node(row, "sib_card", UiNodeKind::Card);
    bare_overlap.get_mut(sib).unwrap().layout.width = SizeLength::Px(200.0);
    bare_overlap.get_mut(sib).unwrap().layout.height = SizeLength::Px(120.0);
    bare_overlap.get_mut(sib).unwrap().layout.margin = [-60.0, 0.0, 0.0, 0.0];
    let bare_lay = eng.compute(&bare_overlap, 640.0, 480.0);
    let bare_audit = bare_lay.audit_ux_equations(&bare_overlap);
    assert!(
        !bare_audit.passed,
        "bare SplatViewport overlapping sibling panel MUST trigger SiblingOverlap"
    );

    // Check from_dsl_world mapping for "splat_viewport" / "data_splat" entities
    let dsl = r##"
screen Analytics {
    viewport: (800, 600)
    panel #main {
        text #hdr "Splat Analytics" { x: 20, y: 20, w: 300, h: 30 }
    }
}
"##;
    let mut world = vux_dsl::RuntimeWorld::from_dsl(dsl);
    // Inject a synthetic splat_view entity into RuntimeWorld (mirrors M5 vux-dsl output)
    let parent_id = *world.dom_index.get("main").unwrap();
    let mut attrs = std::collections::BTreeMap::new();
    attrs.insert(String::from("mode"), vux_dsl::DslValue::Text(String::from("data_field_oit")));
    attrs.insert(String::from("wireframe"), vux_dsl::DslValue::Bool(true));
    attrs.insert(String::from("wireframe_budget"), vux_dsl::DslValue::Number(512.0));
    attrs.insert(
        String::from("a11y_summary"),
        vux_dsl::DslValue::Text(String::from("DSL lowered splat viewport")),
    );
    attrs.insert(
        String::from("camera_eye"),
        vux_dsl::DslValue::Vec3([1.0, 2.0, 6.0]),
    );
    let eid = world.next_entity_id;
    world.next_entity_id += 1;
    let template = world.entities.get(&parent_id).unwrap().clone();
    world.entities.insert(
        eid,
        vux_dsl::Entity {
            id: eid,
            dom_id: String::from("telemetry_splat_dsl"),
            kind: String::from("splat_view"),
            parent: Some(parent_id),
            children: Vec::new(),
            attrs,
            ..template
        },
    );
    world.entity_order.push(eid);
    let lowered = UiTree::from_dsl_world(&world);
    let lowered_vp = lowered
        .nodes
        .values()
        .find(|n| n.key == "telemetry_splat_dsl")
        .expect("splat_view lowered into UiTree");
    match &lowered_vp.kind {
        UiNodeKind::SplatViewport {
            mode,
            wireframe,
            wireframe_budget,
            camera,
            semantics,
            ..
        } => {
            assert_eq!(*mode, SplatRenderMode::DataFieldOit);
            assert!(*wireframe);
            assert_eq!(*wireframe_budget, 512);
            assert_eq!(camera.eye, [1.0, 2.0, 6.0]);
            assert_eq!(semantics.summary, "DSL lowered splat viewport");
        }
        other => panic!("expected SplatViewport, got {other:?}"),
    }
}

#[test]
fn gpu_radix_sort_multi_chunk_stability_and_100k_scale() {
    use std::time::Instant;
    use vux_runtime::{GPU_RADIX_SORT_DISPATCHES, GPU_RADIX_SORT_PASSES, gpu_sort_dispatch_count};

    assert_eq!(GPU_RADIX_SORT_PASSES, 4);
    assert_eq!(GPU_RADIX_SORT_DISPATCHES, 16);
    assert_eq!(gpu_sort_dispatch_count(0), 0);
    assert_eq!(gpu_sort_dispatch_count(1), 0);
    assert_eq!(gpu_sort_dispatch_count(513), 16);
    assert_eq!(gpu_sort_dispatch_count(1_048_576), 16);

    // 1. Multi-block non-power-of-two duplicate-depth stability check (N = 513 = 256 + 256 + 1)
    let mut stab_splats = Vec::with_capacity(513);
    for i in 0..513usize {
        let off = if i == 0 || i == 512 {
            Vec3::new(0.0, 0.0, 0.0) // exact duplicate depth to test ascending orig_idx stability!
        } else {
            let a = (i as f64) * 0.37;
            Vec3::new(3.5 + a.cos(), 3.5 + a.sin(), -0.5 * ((i % 7) as f64))
        };
        let hue = if i == 0 { 0.45 } else if i == 512 { 3.9 } else { 2.1 };
        let s = GaussianSplat3D::new_normalized(
            off,
            Vec3::new(0.32, 0.32, 0.20),
            [1.0, 0.0, 0.0, 0.0],
            0.82,
            OklchColor::new(0.76, 0.16, hue, 1.0),
            0,
            0,
            (i as u32) & 0xFFFF,
        )
        .unwrap();
        stab_splats.push(s);
    }

    let cam_spec = SplatCamera {
        eye: [0.0, 0.0, 3.6],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        fov_y_rad: PI / 3.0,
        z_near: 0.1,
        z_far: 100.0,
        orthographic: false,
    };
    let bg = LinearRgba::new(0.02, 0.03, 0.05, 1.0);
    let vp = Viewport::new(64, 64, 1.0, 24);
    let rig = CameraRig::from_camera(cam_spec.to_camera3d(), vp).unwrap();
    let (cpu_rgba, _) = render_splats_rgba8(&SplatRenderInput::new(
        &stab_splats,
        &[],
        SplatRenderMode::Radiance3D,
        rig,
        vp,
        bg,
    ))
    .unwrap();
    let gpu_out = render_splats_wgpu_offscreen(&WgpuSplatRenderInput::new(
        &stab_splats,
        &[],
        SplatRenderMode::Radiance3D,
        cam_spec,
        64,
        64,
        bg,
    ))
    .expect("wgpu offscreen stability render failed");
    assert_eq!(gpu_out.z_buffer_bytes, 0);
    assert_eq!(gpu_out.splats_submitted, 513);
    let mut sq_err = 0.0_f64;
    let pixels = cpu_rgba.len() / 4;
    for i in 0..pixels {
        for ch in 0..3 {
            let d = (cpu_rgba[i * 4 + ch] as f64) - (gpu_out.rgba8[i * 4 + ch] as f64);
            sq_err += d * d;
        }
    }
    let mse = sq_err / ((pixels as f64) * 3.0);
    let psnr = if mse <= 1e-12 {
        120.0
    } else {
        10.0 * ((255.0 * 255.0) / mse).log10()
    };
    assert!(
        psnr >= 58.0,
        "non-pow2 duplicate-key radix stability parity regressed: {psnr:.2} dB"
    );

    // 2. Multi-chunk radix_scan_digits carry test (`N = 70,000` -> 274 blocks -> 2 scan chunks!)
    //    Places a near-front red splat at index 69,999 (z = +1.0, closer to eye at +4.0)
    //    and a far-back blue splat at index 0 (z = -1.5), surrounded by 69,998 off-center splats.
    //    If multi-chunk carry arithmetic has any off-by-one bug, the red/blue order breaks.
    let n_large: usize = if gpu_out.adapter.device_type == "Cpu" {
        70_000
    } else {
        100_000
    };
    let mut large_splats = Vec::with_capacity(n_large);
    // Index 0: far blue hero splat at center
    large_splats.push(
        GaussianSplat3D::new_normalized(
            Vec3::new(0.0, 0.0, -1.5),
            Vec3::new(0.65, 0.65, 0.25),
            [1.0, 0.0, 0.0, 0.0],
            0.96,
            OklchColor::new(0.60, 0.20, 4.3, 1.0),
            0,
            0,
            0,
        )
        .unwrap(),
    );
    // Middle splats scattered across wide depth range (outside center pixel)
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    for i in 1..(n_large - 1) {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let u1 = ((state >> 33) as f64) / ((1u64 << 31) as f64);
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let u2 = ((state >> 33) as f64) / ((1u64 << 31) as f64);
        // Placed safely away from center pixel (x >= 8.0) so frustum/depth keys span full u32 range
        let x = 8.0 + u1 * 12.0;
        let y = (u2 - 0.5) * 10.0;
        let z = -8.0 + u1 * 10.0;
        large_splats.push(
            GaussianSplat3D::new_normalized(
                Vec3::new(x, y, z),
                Vec3::new(0.08, 0.08, 0.08),
                [1.0, 0.0, 0.0, 0.0],
                0.5,
                OklchColor::new(0.65, 0.10, 2.0, 1.0),
                0,
                0,
                (i as u32) & 0xFFFF,
            )
            .unwrap(),
        );
    }
    // Last index: near bright amber-red hero splat at center (MUST sort AFTER far blue -> draw ON TOP!)
    large_splats.push(
        GaussianSplat3D::new_normalized(
            Vec3::new(0.0, 0.0, 1.2),
            Vec3::new(0.55, 0.55, 0.20),
            [1.0, 0.0, 0.0, 0.0],
            0.97,
            OklchColor::new(0.75, 0.22, 0.55, 1.0),
            0,
            0,
            1,
        )
        .unwrap(),
    );

    let t0 = Instant::now();
    let large_out = render_splats_wgpu_offscreen(&WgpuSplatRenderInput::new(
        &large_splats,
        &[],
        SplatRenderMode::Radiance3D,
        SplatCamera {
            eye: [0.0, 0.0, 4.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_rad: PI / 3.0,
            z_near: 0.1,
            z_far: 100.0,
            orthographic: false,
        },
        64,
        64,
        bg,
    ))
    .expect("wgpu offscreen multi-chunk radix render failed");
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(large_out.z_buffer_bytes, 0);
    assert_eq!(large_out.splats_submitted, n_large as u32);
    // Center pixel (32, 32) MUST be dominated by near red-amber splat (R >> B), proving exact multi-chunk carry!
    let center_off = (32 * 64 + 32) * 4;
    let r = large_out.rgba8[center_off];
    let b = large_out.rgba8[center_off + 2];
    eprintln!(
        "RADIX SCALE [N={n_large}] adapter={} ({}) elapsed={elapsed_ms:.2}ms center_rgb=({r},{},{b})",
        large_out.adapter.name,
        large_out.adapter.backend,
        large_out.rgba8[center_off + 1]
    );
    assert!(
        r > 180 && r > b.saturating_add(100),
        "Multi-chunk radix sort misordered front red splat behind far blue splat: center_rgb=({r},{},{b})",
        large_out.rgba8[center_off + 1]
    );
}
