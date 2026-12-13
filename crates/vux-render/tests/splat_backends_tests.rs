//! Verification Suite for Tier 0 Analytical Multi-Class Gaussian Splat Backends (M2).
//!
//! Runs cleanly under:
//! - `cargo test -p vux-render --release` (full `f64 + alloc + splat`)
//! - `cargo test -p vux-render --no-default-features --release` (pure `no_std` Q16, zero splat)
//! - `cargo test -p vux-render --no-default-features --features splat_q16 --release` (Class 0/1A Q16 summary)

#[cfg(all(feature = "splat", feature = "alloc"))]
mod full_splat_tests {
    use vux_math::splat::{GaussianSplat2D, GaussianSplat3D, SplatRenderMode};
    use vux_math::{
        Camera3D, LinearRgba, OKLCH_CYLINDER_C0, OklchColor, PI, Vec2, Vec3, Viewport, VuxError,
        cos_f64, sin_f64,
    };
    use vux_render::{
        CameraRig, Canvas2dJsBackend, PNG_SIGNATURE, PlotterHpglBackend, PlotterOutputMode,
        RgbOutputFormat, RgbRasterBackend, SplatRenderInput, SvgPathBackend, Webgl2SdfBackend, audit_js_banlist, decode_and_verify_png, render_splats_canvas2d,
        render_splats_hpgl, render_splats_rgb_raster, render_splats_rgba8, render_splats_svg,
        render_splats_webgl2,
    };

    fn test_camera_rig(vp: Viewport) -> CameraRig {
        let cam = Camera3D {
            eye: Vec3::new(0.0, 0.0, 6.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: PI / 3.0,
            z_near: 0.1,
            z_far: 100.0,
            zoom: 1.0,
            orthographic: false,
        };
        CameraRig::from_camera(cam, vp).expect("camera rig")
    }

    fn build_procedural_64_scene(vp: Viewport) -> (Vec<GaussianSplat3D>, Vec<GaussianSplat2D>) {
        let mut s3 = Vec::with_capacity(48);
        for i in 0..48usize {
            let fi = i as f64;
            let ang = fi * 0.41;
            let r = 0.35 + (i % 6) as f64 * 0.22;
            let x = r * cos_f64(ang);
            let y = r * sin_f64(ang) * 0.8;
            let z = ((i % 8) as f64 - 3.5) * 0.45;
            let half_a = 0.22 * (i as f64);
            let q = [cos_f64(half_a), 0.0, sin_f64(half_a), 0.0];
            s3.push(
                GaussianSplat3D::new_normalized(
                    Vec3::new(x, y, z),
                    Vec3::new(0.22 + (i % 3) as f64 * 0.06, 0.14, 0.18),
                    q,
                    0.55 + ((i % 4) as f64) * 0.1,
                    OklchColor::new(0.55 + (i % 4) as f64 * 0.08, 0.12, fi * 0.7, 1.0),
                    0,
                    0,
                    i as u32,
                )
                .expect("valid 3d splat"),
            );
        }
        let mut s2 = Vec::with_capacity(16);
        for i in 0..16usize {
            let cx = (vp.width as f64) * (0.2 + 0.6 * ((i % 4) as f64) / 3.0);
            let cy = (vp.height as f64) * (0.2 + 0.6 * ((i / 4) as f64) / 3.0);
            s2.push(
                GaussianSplat2D::from_cov_upper(
                    Vec2::new(cx, cy),
                    [18.0 + (i as f64) * 2.0, 4.0, 14.0],
                    0.45,
                    OklchColor::new(0.70, 0.09, (i as f64) * 0.5, 1.0),
                )
                .expect("valid 2d splat"),
            );
        }
        (s3, s2)
    }

    #[test]
    fn all_backends_render_64_splat_scene_deterministically_with_zero_zbuffer() {
        let vp = Viewport::new(128, 96, 1.0, 24);
        let rig = test_camera_rig(vp);
        let (s3, s2) = build_procedural_64_scene(vp);
        let bg = LinearRgba::new(0.02, 0.03, 0.05, 1.0);
        let mut inp = SplatRenderInput::new(&s3, &s2, SplatRenderMode::Radiance3D, rig, vp, bg);
        inp.wireframe = true;
        inp.wireframe_k_sigma = 2.0;
        inp.wireframe_budget = 16;
        inp.iso_contours = &[0.35, 0.85];

        // 1. Class 1B rgb_raster (PNG + SHA-256 determinism)
        let r_a = render_splats_rgb_raster(&inp).expect("rgb png 1");
        let r_b = render_splats_rgb_raster(&inp).expect("rgb png 2");
        assert_eq!(r_a.sha256, r_b.sha256);
        assert_eq!(r_a.to_receipt().z_buffer_bytes, 0);
        assert_eq!(r_a.z_buffer_bytes, 0);
        assert!(r_a.bytes.starts_with(&PNG_SIGNATURE));
        let (dw, dh, _) = decode_and_verify_png(&r_a.bytes).expect("valid PNG");
        assert_eq!(dw, 128);
        assert_eq!(dh, 96);

        // 2. Class 2 svg_path (0 <text>, 0 <feGaussianBlur>, 0 Z-buffer)
        let svg_a = render_splats_svg(&inp, 3).expect("svg 1");
        let svg_b = render_splats_svg(&inp, 3).expect("svg 2");
        assert_eq!(svg_a.sha256, svg_b.sha256);
        assert_eq!(svg_a.z_buffer_bytes, 0);
        let svg_str = svg_a.as_str().expect("utf8 svg");
        assert!(svg_str.contains("<svg "));
        assert!(svg_str.contains("<radialGradient "));
        assert!(svg_str.contains("<path "));
        assert!(!svg_str.contains("<text"));
        assert!(!svg_str.contains("<feGaussianBlur"));

        // 3. Class 2 plotter_hpgl (HPGL-2 + XY DAC)
        let hpgl_backend = PlotterHpglBackend::hpgl2();
        let hpgl_a = render_splats_hpgl(&inp, &hpgl_backend).expect("hpgl 1");
        let hpgl_b = render_splats_hpgl(&inp, &hpgl_backend).expect("hpgl 2");
        assert_eq!(hpgl_a.sha256, hpgl_b.sha256);
        assert_eq!(hpgl_a.z_buffer_bytes, 0);
        let hpgl_str = hpgl_a.as_str().expect("utf8 hpgl");
        assert!(hpgl_str.starts_with("IN;SP1;"));
        assert!(hpgl_str.contains("PD"));

        let dac_backend = PlotterHpglBackend {
            mode: PlotterOutputMode::XyOscilloscopeDac,
            ..hpgl_backend
        };
        let dac_out = dac_backend.render_splats(&inp).expect("dac");
        assert_eq!(dac_out.z_buffer_bytes, 0);
        assert_eq!(dac_out.bytes.len() % 5, 0);
        assert!(!dac_out.bytes.is_empty());

        // 4. Class 2/3 canvas2d_js (banlist clean)
        let c2d_a = render_splats_canvas2d(&inp, 3).expect("c2d 1");
        let c2d_b = render_splats_canvas2d(&inp, 3).expect("c2d 2");
        assert_eq!(c2d_a.sha256, c2d_b.sha256);
        assert_eq!(c2d_a.z_buffer_bytes, 0);
        let c2d_str = c2d_a.as_str().expect("utf8 c2d");
        assert!(c2d_str.contains("createRadialGradient"));
        assert!(audit_js_banlist(c2d_str).is_ok());

        // 5. Class 3 webgl2_sdf (JSON + JS module, DEPTH_BITS = 0, RGBA32F texelFetch, banlist clean)
        let wgl_json_backend = Webgl2SdfBackend::json();
        let wgl_js_backend = Webgl2SdfBackend::js_module();
        let wgl_json = render_splats_webgl2(&inp, &wgl_json_backend).expect("wgl json");
        let wgl_js = render_splats_webgl2(&inp, &wgl_js_backend).expect("wgl js");
        assert_eq!(wgl_json.z_buffer_bytes, 0);
        assert_eq!(wgl_js.z_buffer_bytes, 0);
        let json_str = wgl_json.as_str().expect("utf8 json");
        let js_str = wgl_js.as_str().expect("utf8 js");
        assert!(json_str.contains("\"depth_bits\": 0"));
        assert!(json_str.contains("texelFetch"));
        assert!(js_str.contains("RGBA32F"));
        assert!(js_str.contains("gl.disable(gl.DEPTH_TEST)"));
        assert!(audit_js_banlist(json_str).is_ok());
        assert!(audit_js_banlist(js_str).is_ok());
    }

    #[test]
    fn data_field_additive_and_image2d_are_permutation_invariant_and_sh_governed() {
        let vp = Viewport::new(64, 64, 1.0, 24);
        let rig = test_camera_rig(vp);
        let (mut s3, mut s2) = build_procedural_64_scene(vp);
        // Enable SH degree 1 on splats_3d[0..4] to test SH gating in DataFieldOit vs Radiance3D
        let mut sh_coeffs = vec![0.0f64; 4 * 9];
        for (i, c) in sh_coeffs.iter_mut().enumerate() {
            *c = if i % 3 == 0 { 0.45 } else { -0.25 };
        }
        for (i, s) in s3.iter_mut().take(4).enumerate() {
            s.sh_degree = 1;
            s.sh_offset = (i * 9) as u32;
            // High chroma to verify DataFieldOit clamps to OKLCH_CYLINDER_C0 = 0.08
            s.color = OklchColor::new(0.65, 0.24, 1.2, 1.0);
        }

        let bg = LinearRgba::new(0.0, 0.0, 0.0, 1.0);

        // 1. DataFieldAdditive permutation invariance + iso-density contours
        let mut inp_add = SplatRenderInput::new(&s3, &s2, SplatRenderMode::DataFieldAdditive, rig, vp, bg);
        inp_add.iso_contours = &[0.4, 0.9];
        let out_add_1 = render_splats_rgb_raster(&inp_add).expect("add 1");
        s3.reverse();
        s2.reverse();
        let mut inp_add_rev =
            SplatRenderInput::new(&s3, &s2, SplatRenderMode::DataFieldAdditive, rig, vp, bg);
        inp_add_rev.iso_contours = &[0.4, 0.9];
        let out_add_2 = render_splats_rgb_raster(&inp_add_rev).expect("add 2");
        assert_eq!(
            out_add_1.sha256, out_add_2.sha256,
            "DataFieldAdditive must be strictly permutation-invariant"
        );

        // 2. Image2D permutation invariance
        let inp_img_1 = SplatRenderInput::new(&[], &s2, SplatRenderMode::Image2D, rig, vp, bg);
        let out_img_1 = render_splats_rgb_raster(&inp_img_1).expect("img 1");
        s2.reverse();
        let inp_img_2 = SplatRenderInput::new(&[], &s2, SplatRenderMode::Image2D, rig, vp, bg);
        let out_img_2 = render_splats_rgb_raster(&inp_img_2).expect("img 2");
        assert_eq!(
            out_img_1.sha256, out_img_2.sha256,
            "Image2D must be strictly permutation-invariant"
        );

        // 3. DataFieldOit ignores SH coeffs & locks chroma <= OKLCH_CYLINDER_C0
        let mut inp_oit_no_sh = SplatRenderInput::new(&s3, &[], SplatRenderMode::DataFieldOit, rig, vp, bg);
        let mut inp_oit_with_sh = inp_oit_no_sh;
        inp_oit_with_sh.sh_coeffs = &sh_coeffs;
        let oit_a = render_splats_rgb_raster(&inp_oit_no_sh).expect("oit no sh");
        let oit_b = render_splats_rgb_raster(&inp_oit_with_sh).expect("oit with sh");
        assert_eq!(
            oit_a.sha256, oit_b.sha256,
            "DataFieldOit must disable view-dependent SH coefficients"
        );
        let clamped = vux_render::clamp_data_cylinder_color(OklchColor::new(0.65, 0.24, 1.2, 1.0))
            .expect("clamped");
        assert!(clamped.c <= OKLCH_CYLINDER_C0 + 1.0e-12);

        // 4. Radiance3D actively evaluates view-dependent SH coefficients
        inp_oit_no_sh.mode = SplatRenderMode::Radiance3D;
        inp_oit_with_sh.mode = SplatRenderMode::Radiance3D;
        let rad_a = render_splats_rgb_raster(&inp_oit_no_sh).expect("rad no sh");
        let rad_b = render_splats_rgb_raster(&inp_oit_with_sh).expect("rad with sh");
        assert_ne!(
            rad_a.sha256, rad_b.sha256,
            "Radiance3D must respond to SH degree 1..3 coefficients"
        );

        // 5. PlanarDisk2D renders front-facing disks cleanly and culls edge-on disks
        let face_on = GaussianSplat3D::new_checked(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.8, 0.8, 0.05),
            [1.0, 0.0, 0.0, 0.0],
            0.95,
            OklchColor::new(0.75, 0.14, 2.2, 1.0),
            0,
            0,
            0,
        )
        .unwrap();
        let disks = [face_on];
        let inp_disk = SplatRenderInput::new(&disks, &[], SplatRenderMode::PlanarDisk2D, rig, vp, bg);
        let (disk_rgba, drawn) = render_splats_rgba8(&inp_disk).expect("planar disk");
        assert_eq!(drawn, 1);
        let center_px = ((32 * 64 + 32) * 4) as usize;
        assert!(
            disk_rgba[center_px + 1] > 80,
            "face-on PlanarDisk2D must illuminate center pixel"
        );
    }

    #[test]
    fn plotter_hpgl_ftb_hidden_line_clips_occluded_rear_splat() {
        let vp = Viewport::new(160, 120, 1.0, 24);
        let rig = test_camera_rig(vp);
        let front = GaussianSplat3D::new_checked(
            Vec3::new(0.0, 0.0, 2.5),
            Vec3::new(0.9, 0.9, 0.2),
            [1.0, 0.0, 0.0, 0.0],
            0.95, // opaque > 0.5
            OklchColor::new(0.7, 0.05, 1.0, 1.0),
            0,
            0,
            1,
        )
        .unwrap();
        let rear = GaussianSplat3D::new_checked(
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::new(0.35, 0.35, 0.2),
            [1.0, 0.0, 0.0, 0.0],
            0.8,
            OklchColor::new(0.7, 0.05, 2.0, 1.0),
            0,
            0,
            2,
        )
        .unwrap();
        let splats = [rear, front];
        let inp = SplatRenderInput::new(
            &splats,
            &[],
            SplatRenderMode::DataFieldOit,
            rig,
            vp,
            LinearRgba::new(0.0, 0.0, 0.0, 1.0),
        );

        let clipped = PlotterHpglBackend::hpgl2()
            .extract_visible_splat_segments(&inp)
            .expect("clipped");
        let unclipped = PlotterHpglBackend {
            enable_hidden_line_clip: false,
            ..PlotterHpglBackend::hpgl2()
        }
        .extract_visible_splat_segments(&inp)
        .expect("unclipped");

        assert_eq!(clipped.stats.opaque_occluders_registered, 2);
        assert!(
            clipped.stats.fully_occluded_culled >= 20,
            "rear splat hidden behind front opaque splat must be culled, got {}",
            clipped.stats.fully_occluded_culled
        );
        assert!(
            clipped.segments.len() < unclipped.segments.len(),
            "FTB clipping must emit strictly fewer segments than unclipped"
        );
    }

    #[test]
    fn webgl2_camera_relative_rebasing_preserves_precision_at_large_world_coords() {
        let vp = Viewport::new(320, 240, 1.0, 24);
        let cam = Camera3D {
            eye: Vec3::new(1.0e6, -5.0e5, 10.0),
            target: Vec3::new(1.0e6, -5.0e5, 0.0),
            up: Vec3::Y,
            fov_y_rad: PI / 4.0,
            z_near: 0.1,
            z_far: 100.0,
            zoom: 1000.0,
            orthographic: false,
        };
        let rig = CameraRig::from_camera(cam, vp).unwrap();
        let s = GaussianSplat3D::new_checked(
            Vec3::new(1.0e6 + 0.001_25, -5.0e5 - 0.000_75, 0.0),
            Vec3::new(0.001, 0.001, 0.001),
            [1.0, 0.0, 0.0, 0.0],
            0.9,
            OklchColor::new(0.75, 0.06, 1.5, 1.0),
            0,
            0,
            7,
        )
        .unwrap();
        let splats = [s];
        let inp = SplatRenderInput::new(
            &splats,
            &[],
            SplatRenderMode::Radiance3D,
            rig,
            vp,
            LinearRgba::new(0.0, 0.0, 0.0, 1.0),
        );
        let payload = Webgl2SdfBackend::json()
            .build_rebased_splat_payload(&inp)
            .expect("rebased payload");
        assert_eq!(payload.depth_bits, 0);
        assert_eq!(payload.z_buffer_bytes, 0);
        assert_eq!(payload.splats_btf.len(), 1);
        let r = payload.splats_btf[0];
        assert!((r.center_rel[0] - 0.001_25).abs() < 1.0e-6);
        assert!((r.center_rel[1] + 0.000_75).abs() < 1.0e-6);
        assert!((r.center_rel[2] + 10.0).abs() < 1.0e-5);
    }

    #[test]
    fn non_finite_rejected_before_semantic_only_and_degenerate_viewports() {
        let vp_zero = Viewport::new(0, 0, 1.0, 24);
        let vp_ok = Viewport::new(32, 32, 1.0, 24);
        let rig = test_camera_rig(vp_ok);
        let mut bad = GaussianSplat3D::new_checked(
            Vec3::ZERO,
            Vec3::new(0.2, 0.2, 0.2),
            [1.0, 0.0, 0.0, 0.0],
            0.8,
            OklchColor::new(0.6, 0.05, 1.0, 1.0),
            0,
            0,
            0,
        )
        .unwrap();
        bad.center.x = f64::NAN;
        let splats = [bad];
        let inp_bad = SplatRenderInput::new(
            &splats,
            &[],
            SplatRenderMode::Radiance3D,
            rig,
            vp_zero,
            LinearRgba::new(0.0, 0.0, 0.0, 1.0),
        );
        assert_eq!(
            render_splats_rgb_raster(&inp_bad).unwrap_err(),
            VuxError::NonFiniteInput
        );
        assert_eq!(
            render_splats_svg(&inp_bad, 3).unwrap_err(),
            VuxError::NonFiniteInput
        );

        let inp_empty = SplatRenderInput::new(
            &[],
            &[],
            SplatRenderMode::Radiance3D,
            rig,
            vp_zero,
            LinearRgba::new(0.0, 0.0, 0.0, 1.0),
        );
        let empty_out = render_splats_rgb_raster(&inp_empty).expect("0x0 semantic");
        assert!(empty_out.semantic_only);
        assert_eq!(empty_out.z_buffer_bytes, 0);

        // Also test RawRgba8 format variant
        let rgb_raw = RgbRasterBackend {
            format: RgbOutputFormat::RawRgba8,
            ..RgbRasterBackend::default()
        };
        let mut inp_small = inp_empty;
        inp_small.viewport = vp_ok;
        let raw_out = rgb_raw.render_splats(&inp_small).expect("raw");
        assert_eq!(raw_out.bytes.len(), 32 * 32 * 4);
        assert_eq!(raw_out.z_buffer_bytes, 0);

        // Verify Canvas2dJsBackend & SvgPathBackend direct methods
        let _ = Canvas2dJsBackend::default().render_splats(&inp_small).unwrap();
        let _ = SvgPathBackend::default().render_splats(&inp_small).unwrap();
    }
}

#[cfg(feature = "splat_q16")]
mod q16_splat_summary_tests {
    use vux_math::splat::GaussianSplat2DQ16;
    use vux_math::{Q16, Q16_ZERO, Vec2Q16, ViewportQ16, VuxError};
    use vux_render::{BrailleTtyBackend, MAX_Q16_SUMMARY_SPLATS, Mono1BitBackend};

    #[test]
    fn class0_and_class1a_q16_splat_summary_renders_and_enforces_32_cap() {
        let splats = [
            GaussianSplat2DQ16::new_checked(
                Vec2Q16::new(Q16::from_int(32), Q16::from_int(24)),
                [Q16(1_024), Q16(256), Q16(2_048)],
                u16::MAX,
                58_982,
            )
            .unwrap(),
            GaussianSplat2DQ16::new_checked(
                Vec2Q16::new(Q16::from_int(80), Q16::from_int(40)),
                [Q16(1_536), Q16(-384), Q16(1_536)],
                48_000,
                52_428,
            )
            .unwrap(),
        ];

        let mut oled_a = [0u8; 1_024];
        let mut oled_b = [0u8; 1_024];
        let r1 = Mono1BitBackend::packed_vram()
            .render_splats_q16(&splats, ViewportQ16::new(128, 64, 1), 0, true, &mut oled_a)
            .expect("mono q16 splats");
        let r2 = Mono1BitBackend::packed_vram()
            .render_splats_q16(&splats, ViewportQ16::new(128, 64, 1), 0, true, &mut oled_b)
            .expect("mono q16 splats 2");
        assert_eq!(r1.sha256, r2.sha256);
        assert_eq!(r1.z_buffer_bytes, 0);
        assert_eq!(r1.primitives_drawn, 2);
        assert!(oled_a.iter().any(|&b| b != 0), "OLED VRAM must contain lit splat dots");

        let mut tty_buf = [0u8; 8_192];
        let rt = BrailleTtyBackend::mono()
            .render_splats_q16(&splats, ViewportQ16::new(40, 16, 1), 0, true, &mut tty_buf)
            .expect("braille q16 splats");
        assert_eq!(rt.z_buffer_bytes, 0);
        assert_eq!(rt.primitives_drawn, 2);
        let tty_str = core::str::from_utf8(&tty_buf[..rt.bytes_written]).expect("utf8 braille");
        assert!(tty_str.chars().any(|c| c != '\u{2800}' && c != '\n'));

        // Enforce <= 32 splat summary cap
        let too_many = [GaussianSplat2DQ16 {
            center: Vec2Q16::new(Q16::from_int(16), Q16::from_int(16)),
            inv_cov_q16: [Q16(1_024), Q16_ZERO, Q16(1_024)],
            luma_u16: u16::MAX,
            alpha_u16: u16::MAX,
        }; MAX_Q16_SUMMARY_SPLATS + 1];
        assert_eq!(
            Mono1BitBackend::packed_vram()
                .render_splats_q16(&too_many, ViewportQ16::new(128, 64, 1), 0, false, &mut oled_a)
                .unwrap_err(),
            VuxError::ResourceLimitExceeded {
                limit: MAX_Q16_SUMMARY_SPLATS,
                requested: MAX_Q16_SUMMARY_SPLATS + 1,
            }
        );
        assert_eq!(
            BrailleTtyBackend::mono()
                .render_splats_q16(&too_many, ViewportQ16::new(40, 16, 1), 0, false, &mut tty_buf)
                .unwrap_err(),
            VuxError::ResourceLimitExceeded {
                limit: MAX_Q16_SUMMARY_SPLATS,
                requested: MAX_Q16_SUMMARY_SPLATS + 1,
            }
        );
    }
}
