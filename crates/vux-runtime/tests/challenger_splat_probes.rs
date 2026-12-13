//! Gate 2 Adversarial & Boundary Probes for `vux-runtime` (`wgpu 30` Rebasing, Empty/Culled Viewports,
//! `DataFieldAdditive` SH Injection Lock, and Sliced Additive Compositor Ordering).

#[cfg(feature = "native-window")]
mod challenger_runtime_probes {
    use vux_math::splat::{GaussianSplat3D, SplatRenderMode};
    use vux_math::{LinearRgba, OklchColor, PI, Vec3, Viewport};
    use vux_render::backend::CameraRig;
    use vux_render::splat_render::{SplatRenderInput, render_splats_rgba8};
    use vux_runtime::{
        SizeLength, SplatAccessibilitySummary, SplatCamera, SplatSourceRef, TaffyLayoutEngine,
        UiNodeKind, UiTree, VelloVectorRenderer, WgpuSplatRenderInput,
        render_compositor_wgpu_offscreen, render_splats_wgpu_offscreen,
    };

    fn cam_at(eye: [f64; 3], target: [f64; 3]) -> SplatCamera {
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

    #[test]
    fn large_world_1e7_camera_relative_rebasing_preserves_submillimeter_parity() {
        let w = 96u32;
        let h = 72u32;
        let vp = Viewport::new(w, h, 1.0, 24);
        let bg = LinearRgba::new(0.03, 0.04, 0.07, 1.0);
        // 1e7 world coordinates where naive f32 subtraction loses sub-meter precision (ulp(2e7) = 2.0)
        let origin = Vec3::new(1.0e7, -2.5e7, 1.5e7);
        let cam = cam_at(
            [origin.x, origin.y, origin.z + 4.0],
            [origin.x, origin.y, origin.z],
        );
        let rig = CameraRig::from_camera(cam.to_camera3d(), vp).unwrap();

        let splats = [
            GaussianSplat3D::new_checked(
                origin + Vec3::new(-0.35, 0.15, 0.0),
                Vec3::new(0.18, 0.14, 0.14),
                [1.0, 0.0, 0.0, 0.0],
                0.85,
                OklchColor::new(0.68, 0.10, 0.6, 1.0),
                0,
                0,
                1,
            )
            .unwrap(),
            GaussianSplat3D::new_checked(
                origin + Vec3::new(0.35, -0.15, -0.2),
                Vec3::new(0.22, 0.16, 0.14),
                [1.0, 0.0, 0.0, 0.0],
                0.85,
                OklchColor::new(0.72, 0.10, 3.2, 1.0),
                0,
                0,
                2,
            )
            .unwrap(),
        ];

        for mode in [SplatRenderMode::Radiance3D, SplatRenderMode::DataFieldAdditive] {
            let (oracle, _) =
                render_splats_rgba8(&SplatRenderInput::new(&splats, &[], mode, rig, vp, bg))
                    .unwrap();
            let gpu = render_splats_wgpu_offscreen(&WgpuSplatRenderInput::new(
                &splats, &[], mode, cam, w, h, bg,
            ))
            .unwrap();
            assert_eq!(gpu.z_buffer_bytes, 0);
            let mut max_err = 0u8;
            let mut mse = 0.0f64;
            for (a, b) in oracle.iter().zip(gpu.rgba8.iter()) {
                let d = a.abs_diff(*b);
                max_err = max_err.max(d);
                mse += (d as f64) * (d as f64);
            }
            let psnr = 10.0 * ((255.0 * 255.0) / (mse / oracle.len() as f64).max(1e-12)).log10();
            assert!(
                psnr >= 48.0 && max_err <= 4,
                "1e7 rebasing parity failed for {mode:?}: psnr={psnr:.2} dB, max_err={max_err}"
            );
        }
    }

    #[test]
    fn empty_and_all_culled_viewports_clear_cleanly_without_crash() {
        let w = 64u32;
        let h = 48u32;
        let vp = Viewport::new(w, h, 1.0, 24);
        let bg = LinearRgba::new(0.05, 0.12, 0.22, 1.0);
        let cam = cam_at([0.0, 0.0, 5.0], [0.0, 0.0, 0.0]);
        let rig = CameraRig::from_camera(cam.to_camera3d(), vp).unwrap();

        // Behind camera (z = 10.0 > eye.z = 5.0) -> all culled (z_d = -5.0 < z_near)
        let culled = [
            GaussianSplat3D::new_checked(
                Vec3::new(0.0, 0.0, 10.0),
                Vec3::new(0.5, 0.5, 0.5),
                [1.0, 0.0, 0.0, 0.0],
                0.95,
                OklchColor::new(0.9, 0.1, 1.0, 1.0),
                0,
                0,
                0,
            )
            .unwrap(),
        ];

        for mode in [
            SplatRenderMode::DataFieldAdditive,
            SplatRenderMode::DataFieldOit,
            SplatRenderMode::Radiance3D,
            SplatRenderMode::Image2D,
            SplatRenderMode::PlanarDisk2D,
        ] {
            for splats in [&[][..], &culled[..]] {
                let (oracle, _) =
                    render_splats_rgba8(&SplatRenderInput::new(splats, &[], mode, rig, vp, bg))
                        .unwrap();
                let gpu = render_splats_wgpu_offscreen(&WgpuSplatRenderInput::new(
                    splats, &[], mode, cam, w, h, bg,
                ))
                .unwrap();
                assert_eq!(gpu.z_buffer_bytes, 0);
                for (a, b) in oracle.iter().zip(gpu.rgba8.iter()) {
                    assert!(
                        a.abs_diff(*b) <= 1,
                        "empty/culled mismatch for {mode:?} (len={}): oracle={a} vs gpu={b}",
                        splats.len()
                    );
                }
            }
        }
    }

    #[test]
    fn data_field_additive_and_oit_ignore_sh_injection_and_lock_to_data_cylinder() {
        let w = 80u32;
        let h = 60u32;
        let vp = Viewport::new(w, h, 1.0, 24);
        let bg = LinearRgba::new(0.02, 0.02, 0.04, 1.0);
        let cam = cam_at([0.0, 0.0, 4.0], [0.0, 0.0, 0.0]);
        let rig = CameraRig::from_camera(cam.to_camera3d(), vp).unwrap();

        // Attempt SH degree-3 injection + extreme chroma (c=0.45)
        let injected = [
            GaussianSplat3D::new_checked(
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(0.35, 0.25, 0.25),
                [1.0, 0.0, 0.0, 0.0],
                0.8,
                OklchColor::new(0.99, 0.45, 2.2, 1.0),
                0,
                3,
                1,
            )
            .unwrap(),
        ];
        let extreme_sh = [50.0f64; 45];

        let mut clean_sh0 = injected;
        clean_sh0[0].sh_degree = 0;

        // 1. DataFieldAdditive ignores BOTH SH coeffs AND base color (depends only on scalar density)
        let mut neutral = clean_sh0;
        neutral[0].color = OklchColor::new(0.5, 0.0, 0.0, 1.0);

        let mut inp_inj = WgpuSplatRenderInput::new(
            &injected,
            &[],
            SplatRenderMode::DataFieldAdditive,
            cam,
            w,
            h,
            bg,
        );
        inp_inj.sh_coeffs = &extreme_sh;
        let out_inj = render_splats_wgpu_offscreen(&inp_inj).unwrap();
        let out_clean = render_splats_wgpu_offscreen(&WgpuSplatRenderInput::new(
            &neutral,
            &[],
            SplatRenderMode::DataFieldAdditive,
            cam,
            w,
            h,
            bg,
        ))
        .unwrap();
        assert_eq!(
            out_inj.rgba8, out_clean.rgba8,
            "DataFieldAdditive MUST ignore SH injection and splat color"
        );

        let mut t0_inj = SplatRenderInput::new(&injected, &[], SplatRenderMode::DataFieldAdditive, rig, vp, bg);
        t0_inj.sh_coeffs = &extreme_sh;
        assert_eq!(
            render_splats_rgba8(&t0_inj).unwrap().0,
            render_splats_rgba8(&SplatRenderInput::new(
                &neutral,
                &[],
                SplatRenderMode::DataFieldAdditive,
                rig,
                vp,
                bg,
            ))
            .unwrap()
            .0
        );

        // 2. DataFieldOit ignores SH degree 1..3 injection (identical to sh_degree = 0)
        let mut oit_inj = WgpuSplatRenderInput::new(
            &injected,
            &[],
            SplatRenderMode::DataFieldOit,
            cam,
            w,
            h,
            bg,
        );
        oit_inj.sh_coeffs = &extreme_sh;
        let oit_out_inj = render_splats_wgpu_offscreen(&oit_inj).unwrap();
        let oit_out_clean = render_splats_wgpu_offscreen(&WgpuSplatRenderInput::new(
            &clean_sh0,
            &[],
            SplatRenderMode::DataFieldOit,
            cam,
            w,
            h,
            bg,
        ))
        .unwrap();
        assert_eq!(
            oit_out_inj.rgba8, oit_out_clean.rgba8,
            "DataFieldOit MUST ignore SH degrees 1..3 injection"
        );
    }

    #[test]
    fn compositor_data_field_additive_with_slice_plane_preserves_overlay_pill() {
        // Probe: DataFieldAdditive + slice_plane + overlay child inside SplatViewport.
        // UiLayerPass renders the opaque dark-blue overlay pill; SplatFrontPass must NOT overwrite
        // empty/zero-density front pixels with background_lin!
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let splats = vec![
            GaussianSplat3D::new_checked(
                Vec3::new(0.0, 0.0, -1.5),
                Vec3::new(0.6, 0.6, 0.2),
                [1.0, 0.0, 0.0, 0.0],
                0.9,
                OklchColor::new(0.65, 0.06, 1.0, 1.0),
                0,
                0,
                1,
            )
            .unwrap(),
        ];
        let vp_node = tree.add_node(
            tree.root,
            "additive_sliced_vp",
            UiNodeKind::SplatViewport {
                source: SplatSourceRef::Procedural(splats),
                mode: SplatRenderMode::DataFieldAdditive,
                camera: cam_at([0.0, 0.0, 5.0], [0.0, 0.0, 0.0]),
                wireframe: false,
                wireframe_budget: 2_048,
                max_splats: 10_000,
                slice_plane: Some([0.0, 0.0, 1.0, 0.0]),
                iso_contours: vec![0.35],
                semantics: SplatAccessibilitySummary {
                    summary: "Sliced additive density".into(),
                    peak_luma_upper_bound: 0.85,
                },
                clusters: Vec::new(),
            },
        );
        {
            let vpn = tree.get_mut(vp_node).unwrap();
            vpn.layout.width = SizeLength::Px(320.0);
            vpn.layout.height = SizeLength::Px(240.0);
            vpn.layout.padding = [12.0; 4];
        }
        let pill = tree.add_node(
            vp_node,
            "overlay_pill",
            UiNodeKind::Badge {
                label: "OVERLAY".into(),
            },
        );
        {
            let pn = tree.get_mut(pill).unwrap();
            pn.layout.width = SizeLength::Px(200.0);
            pn.layout.height = SizeLength::Px(60.0);
            pn.paint.background = Some([24, 96, 210, 255]);
            pn.text_style.color = [255, 255, 255, 255];
        }

        let mut eng = TaffyLayoutEngine::new();
        let lay = eng.compute(&tree, 400.0, 320.0);
        let mut vello = VelloVectorRenderer::new();
        let layers = vello.render_compositor_layers_scaled(&tree, &lay, 400, 320, 1.0);
        let out = render_compositor_wgpu_offscreen(&tree, &lay, &layers).unwrap();

        let pr = lay.rects.get(&pill).unwrap();
        let sx = (pr.x + 12.0) as u32;
        let sy = (pr.y + 12.0) as u32;
        let off = ((sy * 400 + sx) * 4) as usize;
        let px = [out.rgba8[off], out.rgba8[off + 1], out.rgba8[off + 2], out.rgba8[off + 3]];
        assert!(
            px[2] > 150 && px[0] < 60,
            "Overlay pill behind empty front-slice DataFieldAdditive must remain blue [24,96,210], got {px:?}"
        );
    }

    #[test]
    fn compositor_image2d_with_slice_plane_preserves_overlay_pill() {
        // Probe: Image2D + slice_plane + overlay child inside SplatViewport.
        // SplatFrontPass (`mode == 3u` in `fs_resolve_additive`) must NOT overwrite
        // empty/zero-weight front pixels of `UiLayerPass` with background_lin!
        let mut tree = UiTree::new([12, 16, 26, 255]);
        let splats = vec![
            GaussianSplat3D::new_checked(
                Vec3::new(0.0, 0.0, -1.5),
                Vec3::new(0.6, 0.6, 0.2),
                [1.0, 0.0, 0.0, 0.0],
                0.9,
                OklchColor::new(0.65, 0.06, 1.0, 1.0),
                0,
                0,
                1,
            )
            .unwrap(),
        ];
        let vp_node = tree.add_node(
            tree.root,
            "image2d_sliced_vp",
            UiNodeKind::SplatViewport {
                source: SplatSourceRef::Procedural(splats),
                mode: SplatRenderMode::Image2D,
                camera: cam_at([0.0, 0.0, 5.0], [0.0, 0.0, 0.0]),
                wireframe: false,
                wireframe_budget: 2_048,
                max_splats: 10_000,
                slice_plane: Some([0.0, 0.0, 1.0, 0.0]),
                iso_contours: Vec::new(),
                semantics: SplatAccessibilitySummary {
                    summary: "Sliced Image2D viewport".into(),
                    peak_luma_upper_bound: 0.85,
                },
                clusters: Vec::new(),
            },
        );
        {
            let vpn = tree.get_mut(vp_node).unwrap();
            vpn.layout.width = SizeLength::Px(320.0);
            vpn.layout.height = SizeLength::Px(240.0);
            vpn.layout.padding = [12.0; 4];
        }
        let pill = tree.add_node(
            vp_node,
            "overlay_pill_img2d",
            UiNodeKind::Badge {
                label: "IMG2D OVERLAY".into(),
            },
        );
        {
            let pn = tree.get_mut(pill).unwrap();
            pn.layout.width = SizeLength::Px(200.0);
            pn.layout.height = SizeLength::Px(60.0);
            pn.paint.background = Some([24, 96, 210, 255]);
            pn.text_style.color = [255, 255, 255, 255];
        }

        let mut eng = TaffyLayoutEngine::new();
        let lay = eng.compute(&tree, 400.0, 320.0);
        let mut vello = VelloVectorRenderer::new();
        let layers = vello.render_compositor_layers_scaled(&tree, &lay, 400, 320, 1.0);
        let out = render_compositor_wgpu_offscreen(&tree, &lay, &layers).unwrap();

        let pr = lay.rects.get(&pill).unwrap();
        let sx = (pr.x + 12.0) as u32;
        let sy = (pr.y + 12.0) as u32;
        let off = ((sy * 400 + sx) * 4) as usize;
        let px = [out.rgba8[off], out.rgba8[off + 1], out.rgba8[off + 2], out.rgba8[off + 3]];
        assert!(
            px[2] > 150 && px[0] < 60,
            "Overlay pill behind empty front-slice Image2D must remain blue [24,96,210], got {px:?}"
        );
    }
}
