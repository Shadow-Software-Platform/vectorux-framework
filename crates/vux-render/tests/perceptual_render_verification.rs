//! Integration & adversarial verification for `vux_render::perceptual`
//! (`VUX-SPEC-06` `CONTRA-01`, `CONTRA-04`, `R-14`, `DIR-07`, `K-P-4`).

#![cfg(all(feature = "f64", feature = "alloc"))]

use vux_math::{
    ConformanceTier, DiffuminationParams, EffectiveDisplay, MotionProfile, OklchColor,
    PaintStyle, ParallaxParams, PerceptualDiagCode, Q16,
};
use vux_render::{
    DisplayBackend, PerceptualConfigQ16, PerceptualSceneConfig, RenderInput, RuntimeTarget,
    SvgPathBackend, preset_app_inspector, preset_gaming_mech_hud, project_screen,
    project_screen_with_perceptual, sample_node_perceptual_q16,
};

#[test]
fn perceptual_svg_zero_fegaussianblur_and_r14_aria_preservation() {
    let graph = preset_app_inspector();
    let sor_before = graph.sha256();
    let base_proj = project_screen(&graph, RuntimeTarget::AppUi, 0.0, 0).unwrap();

    // Place focal plane far away (focus_z = 200.0) so all nodes suffer heavy Beer-Lambert
    // opacity attenuation (alpha_air ~= 0.15) and L-3002 out-of-scene diagnostics.
    let config = PerceptualSceneConfig {
        conformance_tier: ConformanceTier::Certified,
        ed: EffectiveDisplay::desktop(MotionProfile::Full),
        diffumination: DiffuminationParams {
            focus_z: 200.0,
            depth_extent: 100.0,
            slider_t: 0.56,
        },
        parallax: ParallaxParams {
            focus_z: 200.0,
            camera_to_focus_zc: 600.0,
            gain: 1.0,
            z_min: None,
        },
        ua_prefers_reduced: false,
        motion_override: None,
    };

    let (proj, perc) = project_screen_with_perceptual(
        &graph,
        RuntimeTarget::AppUi,
        0.0,
        0,
        &config,
        120.0,
        -60.0,
    )
    .unwrap();

    // Single-SoR immutability preserved.
    assert_eq!(graph.sha256(), sor_before);

    // Every primitive attenuated in alpha & chroma and assigned analytical sdf_feather > 0.
    assert!(!perc.effects.is_empty());
    for (p, eff) in proj.primitives.iter().zip(perc.effects.iter()) {
        assert!(eff.alpha_air < 0.20, "expected strong far-plane attenuation, got {}", eff.alpha_air);
        assert!(eff.r_blur > 4.0, "expected r_blur near desktop far plane, got {}", eff.r_blur);
        assert!(p.material.sdf_feather >= eff.r_blur);
        assert!(!p.material.opaque);
        if let PaintStyle::Solid(OklchColor { a, .. }) = p.material.fill {
            assert!(a <= eff.alpha_air + 1.0e-12);
        }
    }
    assert!(perc.diagnostics.contains(&PerceptualDiagCode::OutOfSceneDepth));
    assert!(!perc.diagnostics.contains(&PerceptualDiagCode::CompatAdapterActive));

    // R-14 Accessibility Invariant: heavy diffumination opacity (~0.15 < 0.5) MUST NEVER remove
    // nodes from ScreenAriaTree or alter focus_order!
    assert_eq!(proj.aria_tree.nodes.len(), base_proj.aria_tree.nodes.len());
    assert_eq!(proj.aria_tree.focus_order, base_proj.aria_tree.focus_order);
    assert_eq!(proj.aria_tree.to_json(), base_proj.aria_tree.to_json());

    // CONTRA-04 / HH-3003 / DIR-01: SVG Class 2 output has 0 <text> and 0 feGaussianBlur tags.
    let mut input = RenderInput::new(
        &proj.primitives,
        &proj.positioned_glyphs,
        &proj.glyph_runs,
        proj.camera,
        proj.viewport,
    );
    input.gradient_stops = &proj.gradient_stops;
    input.contour_segs = &proj.contour_segs;
    let svg_out = SvgPathBackend::default().render(&input).unwrap();
    let svg_text = core::str::from_utf8(&svg_out.bytes).unwrap();
    assert!(svg_text.contains("<svg"), "expected valid SVG output");
    assert!(!svg_text.contains("<text"), "DIR-01 violation: <text> emitted");
    assert!(
        !svg_text.contains("feGaussianBlur"),
        "CONTRA-04 / HH-3003 violation: feGaussianBlur emitted at L-V2"
    );
}

#[test]
fn perceptual_still_zero_parallax_kp4_ua_override_and_dir07_compat_tag() {
    let graph = preset_gaming_mech_hud();

    // 1. ADR-15: MotionProfile::Still produces strictly 0.0 parallax even under huge viewer offset.
    let still_cfg = PerceptualSceneConfig {
        conformance_tier: ConformanceTier::Certified,
        ed: EffectiveDisplay::desktop(MotionProfile::Still),
        diffumination: DiffuminationParams::default(),
        parallax: ParallaxParams::default(),
        ua_prefers_reduced: false,
        motion_override: None,
    };
    let (_, still_perc) = project_screen_with_perceptual(
        &graph,
        RuntimeTarget::GamingHud,
        0.0,
        0,
        &still_cfg,
        500.0,
        -400.0,
    )
    .unwrap();
    for eff in &still_perc.effects {
        assert_eq!(eff.parallax_dx.to_bits(), 0.0_f64.to_bits());
        assert_eq!(eff.parallax_dy.to_bits(), 0.0_f64.to_bits());
        assert_eq!(eff.effective_motion_profile, MotionProfile::Still);
    }

    // 2. K-P-4: UA reduced-motion beats app Full + override Full, AND Compat emits CERT-0001.
    let compat_cfg = PerceptualSceneConfig {
        conformance_tier: ConformanceTier::Compat,
        ed: EffectiveDisplay::desktop(MotionProfile::Full),
        diffumination: DiffuminationParams::default(),
        parallax: ParallaxParams::default(),
        ua_prefers_reduced: true,
        motion_override: Some(MotionProfile::Full),
    };
    let (_, compat_perc) = project_screen_with_perceptual(
        &graph,
        RuntimeTarget::GamingHud,
        0.0,
        0,
        &compat_cfg,
        100.0,
        50.0,
    )
    .unwrap();
    assert_eq!(compat_perc.resolved_ed.motion_profile, MotionProfile::Reduce);
    assert_eq!(compat_perc.conformance_tier, ConformanceTier::Compat);
    assert!(compat_perc.diagnostics.contains(&PerceptualDiagCode::CompatAdapterActive));

    // 3. Pure-integer Q16 perceptual bridge works identically with zero floats.
    let q_cfg = PerceptualConfigQ16 {
        ua_prefers_reduced: true,
        motion_override: Some(MotionProfile::Full),
        ..PerceptualConfigQ16::default()
    };
    let q_sample =
        sample_node_perceptual_q16(&q_cfg, Q16::from_int(50), Q16::from_int(100), Q16::from_int(0))
            .unwrap();
    assert_eq!(q_sample.effective_motion_profile, MotionProfile::Reduce);
    assert!(q_sample.diffumination.beta_eff.0 <= 39_322); // <= 0.6 in Q16
    assert_eq!(q_sample.conformance_tier, ConformanceTier::Certified);
}

#[test]
fn adversarial_regression_bug_adv_13_gradient_stops_u32_max_overflow_guard() {
    use vux_math::{
        Aabb3D, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, RenderPrimitive,
        Transform3D, Vec3,
    };
    use vux_render::apply_perceptual_scene_to_primitives;

    let mut prim = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::Sphere {
            center: Vec3::new(0.0, 0.0, 50.0),
            radius: 10.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D {
            min: Vec3::new(-10.0, -10.0, 40.0),
            max: Vec3::new(10.0, 10.0, 60.0),
        },
        material: MaterialStyle {
            fill: PaintStyle::LinearGradient {
                p0: vux_math::Vec2::new(0.0, 0.0),
                p1: vux_math::Vec2::new(1.0, 0.0),
                stops_offset: u32::MAX,
                stops_len: 16,
            },
            stroke: PaintStyle::Solid(OklchColor::new(0.8, 0.02, 0.0, 1.0)),
            stroke_width: 1.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    };
    let cfg = PerceptualSceneConfig::default();
    // On 32-bit wasm32, `u32::MAX as usize + 16` overflows usize without checked_add!
    let proj = apply_perceptual_scene_to_primitives(&[prim], &[], &cfg, 0.0, 0.0).unwrap();
    assert_eq!(proj.primitives.len(), 1);
    prim.material.fill = PaintStyle::RadialGradient {
        c0: vux_math::Vec2::new(0.0, 0.0),
        r0: 0.0,
        c1: vux_math::Vec2::new(0.0, 0.0),
        r1: 1.0,
        stops_offset: u32::MAX,
        stops_len: 8,
    };
    let proj2 = apply_perceptual_scene_to_primitives(&[prim], &[], &cfg, 0.0, 0.0).unwrap();
    assert_eq!(proj2.primitives.len(), 1);
}

#[test]
fn adversarial_regression_pass3_bug_adv3_01_02_empty_nan_viewer_stroke_grad_and_consistent_projection() {
    use vux_math::{
        Aabb3D, GradientStop, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom,
        RenderPrimitive, Transform3D, Vec2, Vec3, VuxError,
    };
    use vux_render::apply_perceptual_scene_to_primitives;

    let cfg = PerceptualSceneConfig::default();

    // BUG-ADV3-01a: Empty primitives slice MUST still reject non-finite viewer_u / viewer_v.
    assert_eq!(
        apply_perceptual_scene_to_primitives(&[], &[], &cfg, f64::NAN, 0.0),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(
        apply_perceptual_scene_to_primitives(&[], &[], &cfg, 0.0, f64::INFINITY),
        Err(VuxError::NonFiniteInput)
    );

    // BUG-ADV3-01b: Non-finite sdf_feather or AABB MUST be rejected (never silently survive).
    let bad_prim = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::Sphere {
            center: Vec3::new(0.0, 0.0, 50.0),
            radius: 10.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D {
            min: Vec3::new(-10.0, -10.0, 40.0),
            max: Vec3::new(10.0, 10.0, 60.0),
        },
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.8, 0.1, 1.0, 1.0)),
            stroke: PaintStyle::Solid(OklchColor::new(0.8, 0.1, 1.0, 1.0)),
            stroke_width: 1.0,
            bevel_radius: 0.0,
            sdf_feather: f64::NAN,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    };
    assert_eq!(
        apply_perceptual_scene_to_primitives(&[bad_prim], &[], &cfg, 0.0, 0.0),
        Err(VuxError::NonFiniteInput)
    );

    // BUG-ADV3-02a: Gradient strokes MUST be attenuated identically to gradient fills.
    let stops = vec![
        GradientStop {
            offset: 0.0,
            color: OklchColor::new(0.7, 0.2, 2.0, 1.0),
        },
        GradientStop {
            offset: 1.0,
            color: OklchColor::new(0.4, 0.15, 2.0, 1.0),
        },
    ];
    let mut stroke_grad_prim = bad_prim;
    stroke_grad_prim.material.sdf_feather = 0.0;
    stroke_grad_prim.material.stroke = PaintStyle::LinearGradient {
        p0: Vec2::new(0.0, 0.0),
        p1: Vec2::new(10.0, 0.0),
        stops_offset: 0,
        stops_len: 2,
    };
    let out = apply_perceptual_scene_to_primitives(&[stroke_grad_prim], &stops, &cfg, 0.0, 0.0)
        .unwrap();
    let new_off = match out.primitives[0].material.stroke {
        PaintStyle::LinearGradient { stops_offset, .. } => stops_offset as usize,
        _ => panic!("expected linear gradient stroke"),
    };
    assert_eq!(new_off, 2, "stroke gradient stops must be cloned & attenuated");
    assert!(out.gradient_stops[new_off].color.a < 0.5);
    assert!(out.gradient_stops[new_off].color.c < 0.2);

    // BUG-ADV3-02b: project_screen_with_perceptual updates projection_sha256 & rebuilds BSP.
    let graph = preset_app_inspector();
    let base = project_screen(&graph, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    let full_cfg = PerceptualSceneConfig {
        conformance_tier: ConformanceTier::Certified,
        ed: EffectiveDisplay::desktop(MotionProfile::Full),
        diffumination: DiffuminationParams {
            focus_z: 100.0,
            depth_extent: 100.0,
            slider_t: 0.56,
        },
        parallax: ParallaxParams {
            focus_z: 100.0,
            camera_to_focus_zc: 600.0,
            gain: 1.0,
            z_min: None,
        },
        ua_prefers_reduced: false,
        motion_override: None,
    };
    let still_cfg = PerceptualSceneConfig {
        ed: EffectiveDisplay::desktop(MotionProfile::Still),
        ..full_cfg
    };
    let (p_full, _) = project_screen_with_perceptual(
        &graph,
        RuntimeTarget::AppUi,
        0.0,
        0,
        &full_cfg,
        150.0,
        -75.0,
    )
    .unwrap();
    let (p_still, _) = project_screen_with_perceptual(
        &graph,
        RuntimeTarget::AppUi,
        0.0,
        0,
        &still_cfg,
        150.0,
        -75.0,
    )
    .unwrap();
    assert_ne!(p_full.projection_sha256, base.projection_sha256);
    assert_ne!(p_full.projection_sha256, p_still.projection_sha256);
    assert!(p_full.bsp.is_some());
}
