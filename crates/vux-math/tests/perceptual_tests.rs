//! Comprehensive unit & adversarial verification suite for `vux_math::perceptual`
//! (`VUX-SPEC-06` §1.2, §3.1–§3.5, §4.3; Epic E10 Stories E10.1–E10.4).

use vux_math::{
    AXIOM_E1_TOL, BACK_OUT_DEFAULT_OVERSHOOT, ConformanceTier, DIFFUMINATION_BETA_STILL_CAP,
    DiffuminationParams, DiffuminationParamsQ16, EasingCurve, EffectiveDisplay,
    EffectiveDisplayQ16, EnvelopeCurve, MotionProfile, PARALLAX_EXCESSIVE_ED_LIMIT,
    ParallaxParams, ParallaxParamsQ16, PerceptualDiagCode, Q16, Q16_ONE, Q16_ZERO, R3_MAX_ABS,
    SpringEasing, Vec3, VuxError, beta_from_slider, compute_parallax, compute_parallax_q16,
    effective_beta, exp_f64, exp_neg_q16, format_r3, format_r3_buf, motion_parallax_scale,
    q16_to_f64, quantize_r3, resolve_motion_profile, sample_diffumination,
    sample_diffumination_q16, sample_easing, sample_envelope, sample_spring_easing,
    sample_uniform_cardinal_spline_f64, sample_uniform_cardinal_spline_vec3, theta_arcmin_rad,
};

#[test]
fn e10_1_effective_display_angular_unit_responsive_theorem_and_q16_parity() {
    let desktop = EffectiveDisplay::desktop(MotionProfile::Full);
    let t1_rad = desktop.theta_1_rad().unwrap();
    let t1_arc = desktop.theta_1_arcmin().unwrap();
    let r_max = desktop.r_max_ed().unwrap();

    assert!((t1_rad - 4.409_722e-4).abs() < 1.0e-9, "t1_rad={t1_rad}");
    assert!((t1_arc - 1.516_0).abs() < 1.0e-3, "t1_arc={t1_arc}");
    assert!((r_max - 5.277_216).abs() < 1.0e-5, "r_max={r_max}");

    let phone = EffectiveDisplay::phone(MotionProfile::Full);
    assert!((phone.theta_1_rad().unwrap() - 1.840_580e-4).abs() < 1.0e-9);
    assert!((phone.theta_1_arcmin().unwrap() - 0.632_7).abs() < 1.0e-3);

    // Responsive theorem: scaling (W, H) by lambda leaves theta_1 & r_max 0-ULP invariant.
    for &lambda in &[0.25_f64, 0.5, 2.0, 4.0, 10.0] {
        let scaled = desktop.scale_surface(lambda).unwrap();
        assert_eq!(scaled.theta_1_rad().unwrap().to_bits(), t1_rad.to_bits());
        assert_eq!(scaled.r_max_ed().unwrap().to_bits(), r_max.to_bits());
    }

    // Pure-integer Q16 parity across all 5 physical form factors.
    let q16_cases = [
        (EffectiveDisplay::new(128.0, 64.0, 128.0, 250.0, 2.2, MotionProfile::Full).unwrap(), 128u16, 64u16, 128u16, 250u16),
        (EffectiveDisplay::phone(MotionProfile::Full), 390, 844, 460, 300),
        (EffectiveDisplay::desktop(MotionProfile::Full), 1280, 800, 96, 600),
        (EffectiveDisplay::tv(MotionProfile::Full), 1920, 1080, 40, 3000),
        (EffectiveDisplay::xr(MotionProfile::Full), 2048, 2048, 1000, 500),
    ];
    for (ed_f64, w, h, rho, dv) in q16_cases {
        let ed_q16 = EffectiveDisplayQ16 {
            width: w,
            height: h,
            rho_dpi: rho,
            viewing_distance_mm: dv,
            motion_profile: MotionProfile::Full,
        };
        let exact = ed_f64.r_max_ed().unwrap();
        let approx = q16_to_f64(ed_q16.r_max_q16().unwrap());
        let rel_err = (approx - exact).abs() / exact;
        assert!(rel_err <= 3.0e-6, "rho={rho} dv={dv} exact={exact} approx={approx} rel={rel_err}");
    }

    // DEF-S6-02 domain guard: extreme (u16::MAX, u16::MAX) rejects cleanly without i32 wraparound.
    let overflow_ed = EffectiveDisplayQ16 {
        width: 100,
        height: 100,
        rho_dpi: u16::MAX,
        viewing_distance_mm: u16::MAX,
        motion_profile: MotionProfile::Full,
    };
    assert_eq!(overflow_ed.r_max_q16(), Err(VuxError::OutOfDomainQ16));

    // Exact boundary check around rho*dv = 1,397,100 (r_max = 128.0 ED-units).
    let inside = EffectiveDisplayQ16 {
        width: 100,
        height: 100,
        rho_dpi: 1397,
        viewing_distance_mm: 1000,
        motion_profile: MotionProfile::Full,
    };
    assert!(inside.r_max_q16().is_ok());
    let outside = EffectiveDisplayQ16 {
        width: 100,
        height: 100,
        rho_dpi: 1398,
        viewing_distance_mm: 1000,
        motion_profile: MotionProfile::Full,
    };
    assert_eq!(outside.r_max_q16(), Err(VuxError::OutOfDomainQ16));

    // Invalid ED inputs rejected.
    assert_eq!(
        EffectiveDisplay::new(0.0, 800.0, 96.0, 600.0, 2.2, MotionProfile::Full),
        Err(VuxError::InvalidDimension)
    );
    assert_eq!(
        EffectiveDisplay::new(f64::NAN, 800.0, 96.0, 600.0, 2.2, MotionProfile::Full),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(desktop.scale_surface(-1.0), Err(VuxError::InvalidDimension));
    assert_eq!(desktop.scale_surface(f64::INFINITY), Err(VuxError::NonFiniteInput));
    assert!((theta_arcmin_rad(60.0).unwrap() - core::f64::consts::PI / 180.0).abs() < 1.0e-15);
}

#[test]
fn e10_2_beer_lambert_diffumination_f64_and_q16_precision() {
    let ed_full = EffectiveDisplay::desktop(MotionProfile::Full);
    let params = DiffuminationParams::default();
    assert!((beta_from_slider(0.56).unwrap() - 1.9).abs() < 1.0e-15);

    // Focus plane exactness (Delta = 0).
    let at_focus = sample_diffumination(&ed_full, &params, 0.0).unwrap();
    assert_eq!(at_focus.delta, 0.0);
    assert_eq!(at_focus.alpha_air, 1.0);
    assert_eq!(at_focus.r_blur, 0.0);
    assert_eq!(at_focus.sigma_air, 1.0);
    assert!(!at_focus.out_of_scene_depth);

    // Far plane exactness (Delta = 1, beta = 1.9).
    let at_far = sample_diffumination(&ed_full, &params, 100.0).unwrap();
    assert_eq!(at_far.delta, 1.0);
    assert!((at_far.alpha_air - 0.149_568_619_222_635).abs() < 1.0e-12);
    assert!((at_far.sigma_air - 0.659_827_447_689_054).abs() < 1.0e-12);
    assert!((at_far.r_blur - 4.487_910).abs() < 1.0e-5);
    assert!(!at_far.out_of_scene_depth);

    // Out-of-scene depth clamping + L-3002 flag.
    let beyond = sample_diffumination(&ed_full, &params, -250.0).unwrap();
    assert_eq!(beyond.delta, 1.0);
    assert!(beyond.out_of_scene_depth);
    assert_eq!(beyond.alpha_air.to_bits(), at_far.alpha_air.to_bits());

    // Strict monotonicity in depth |z - z_f| and slider t.
    let mid = sample_diffumination(&ed_full, &params, 50.0).unwrap();
    assert!(at_focus.alpha_air > mid.alpha_air && mid.alpha_air > at_far.alpha_air);
    assert!(at_focus.r_blur < mid.r_blur && mid.r_blur < at_far.r_blur);
    assert!(at_focus.sigma_air > mid.sigma_air && mid.sigma_air > at_far.sigma_air);

    // Reduce & Still clamp beta to <= 0.6 (R-02), idempotent, never strengthens beta=0.5.
    for profile in [MotionProfile::Reduce, MotionProfile::Still] {
        assert!((effective_beta(0.56, profile).unwrap() - DIFFUMINATION_BETA_STILL_CAP).abs() < 1.0e-15);
        assert!((effective_beta(0.0, profile).unwrap() - 0.5).abs() < 1.0e-15);
        let ed_r = EffectiveDisplay::desktop(profile);
        let s_r = sample_diffumination(&ed_r, &params, 100.0).unwrap();
        assert!((s_r.beta_eff - 0.6).abs() < 1.0e-15);
        assert!(s_r.alpha_air > 0.54 && s_r.alpha_air < 0.55); // exp(-0.6) ~= 0.5488
    }

    // Exhaustive Q16 exp_neg_q16 sweep across [0, 3] verifying <= 1.0 Q16 LSB (DEF-S6-03).
    let mut max_lsb = 0.0_f64;
    for i in 0..=3000 {
        let x = (i as f64) / 1000.0;
        let x_q16 = Q16((x * 65_536.0 + 0.5) as i32);
        let got = q16_to_f64(exp_neg_q16(x_q16).unwrap());
        let exact = exp_f64(-q16_to_f64(x_q16));
        let lsb = (got - exact).abs() * 65_536.0;
        if lsb > max_lsb {
            max_lsb = lsb;
        }
    }
    assert!(max_lsb <= 1.0, "exp_neg_q16 max error = {max_lsb} LSBs");
    assert_eq!(exp_neg_q16(Q16(-1)), Err(VuxError::InvalidDimension));
    assert_eq!(exp_neg_q16(Q16_ZERO), Ok(Q16_ONE));
    assert_eq!(exp_neg_q16(Q16::from_int(15)), Ok(Q16_ZERO));

    // Q16 diffumination matches f64 closely across depths & motion profiles.
    let ed_q16 = EffectiveDisplayQ16::default();
    let p_q16 = DiffuminationParamsQ16::default();
    for &z_i in &[0, 25, 50, 100, 150] {
        let sq = sample_diffumination_q16(&ed_q16, &p_q16, Q16::from_int(z_i)).unwrap();
        let sf = sample_diffumination(&ed_full, &params, z_i as f64).unwrap();
        assert_eq!(sq.out_of_scene_depth, sf.out_of_scene_depth);
        assert!((q16_to_f64(sq.alpha_air) - sf.alpha_air).abs() < 2.0e-4);
        assert!((q16_to_f64(sq.r_blur) - sf.r_blur).abs() < 1.0e-3);
        assert!((q16_to_f64(sq.sigma_air) - sf.sigma_air).abs() < 2.0e-4);
    }

    // Invalid depth_extent <= 0 rejected.
    assert_eq!(
        sample_diffumination(
            &ed_full,
            &DiffuminationParams {
                depth_extent: 0.0,
                ..params
            },
            10.0
        ),
        Err(VuxError::InvalidDimension)
    );
}

#[test]
fn e10_3_parallax_still_zero_kp4_lattice_and_nausea_diagnostics() {
    // All 8 K-P-4 lattice rows (6 Appendix G rows + 2 closed edge cases).
    let rows = [
        (false, MotionProfile::Full, None, MotionProfile::Full),
        (false, MotionProfile::Reduce, None, MotionProfile::Reduce),
        (false, MotionProfile::Still, None, MotionProfile::Still),
        (true, MotionProfile::Full, None, MotionProfile::Reduce),
        (false, MotionProfile::Full, Some(MotionProfile::Still), MotionProfile::Still),
        (false, MotionProfile::Reduce, Some(MotionProfile::Full), MotionProfile::Full),
        (true, MotionProfile::Full, Some(MotionProfile::Full), MotionProfile::Reduce),
        (true, MotionProfile::Still, None, MotionProfile::Still),
    ];
    for (ua, app, ov, expected) in rows {
        assert_eq!(resolve_motion_profile(ua, app, ov), expected);
    }

    // ADR-15 / CONTRA-01 ratified scale: Full=1.0, Reduce=0.3, Still=0.0.
    assert_eq!(motion_parallax_scale(MotionProfile::Full), 1.0);
    assert_eq!(motion_parallax_scale(MotionProfile::Reduce), 0.3);
    assert_eq!(motion_parallax_scale(MotionProfile::Still), 0.0);

    let ed_full = EffectiveDisplay::desktop(MotionProfile::Full);
    let ed_reduce = EffectiveDisplay::desktop(MotionProfile::Reduce);
    let ed_still = EffectiveDisplay::desktop(MotionProfile::Still);
    let params = ParallaxParams::default(); // z_f=0, z_c=600, k=1

    // Focus invariance: z == z_f => exact (0.0, 0.0) with +0.0 sign bit.
    let at_focus = compute_parallax(&ed_full, &params, 0.0, 300.0, -200.0).unwrap();
    assert_eq!(at_focus.dx.to_bits(), 0.0_f64.to_bits());
    assert_eq!(at_focus.dy.to_bits(), 0.0_f64.to_bits());

    // Depth monotonicity: foreground (z < z_f) positive tracks viewer, background (z > z_f) counter-tracks.
    let fg = compute_parallax(&ed_full, &params, -60.0, 300.0, 100.0).unwrap();
    let bg = compute_parallax(&ed_full, &params, 60.0, 300.0, 100.0).unwrap();
    assert!(fg.dx > 0.0 && bg.dx < 0.0);
    assert!((fg.dx - 30.0).abs() < 1.0e-12); // (0 - (-60))/600 * 300 = 30
    assert!((bg.dx + 30.0).abs() < 1.0e-12);

    // Reduce scales by exact 0.3; Still yields exact 0.0 (ADR-15).
    let fg_red = compute_parallax(&ed_reduce, &params, -60.0, 300.0, 100.0).unwrap();
    let fg_still = compute_parallax(&ed_still, &params, -60.0, 300.0, 100.0).unwrap();
    assert!((fg_red.dx - 9.0).abs() < 1.0e-12);
    assert_eq!(fg_still.dx.to_bits(), 0.0_f64.to_bits());
    assert_eq!(fg_still.dy.to_bits(), 0.0_f64.to_bits());
    assert!(!fg_still.excessive_parallax);

    // Viewer offset caps: |u| <= W (1280), |v| <= H (800).
    let capped = compute_parallax(&ed_full, &params, -60.0, 50_000.0, -50_000.0).unwrap();
    assert!((capped.dx - 128.0).abs() < 1.0e-12); // 0.1 * 1280 = 128
    assert!((capped.dy + 80.0).abs() < 1.0e-12); // 0.1 * -800 = -80
    assert!(!capped.excessive_parallax);

    // L-3003 excessive parallax warning (> 200 ED-units).
    let excessive = compute_parallax(&ed_full, &params, -120.0, 1280.0, 0.0).unwrap();
    assert!(excessive.dx > PARALLAX_EXCESSIVE_ED_LIMIT);
    assert!(excessive.excessive_parallax);

    // L-3004 precondition z_f + z_c <= 0 rejected.
    for &(zf, zc) in &[(0.0, 0.0), (-600.0, 600.0), (-600.001, 600.0)] {
        let bad = ParallaxParams {
            focus_z: zf,
            camera_to_focus_zc: zc,
            ..params
        };
        assert_eq!(compute_parallax(&ed_full, &bad, 10.0, 10.0, 10.0), Err(VuxError::InvalidDimension));
    }

    // Q16 parallax parity & Still=0.0 & L-3004 check.
    let ed_q16_still = EffectiveDisplayQ16 {
        motion_profile: MotionProfile::Still,
        ..EffectiveDisplayQ16::default()
    };
    let pq = ParallaxParamsQ16 {
        focus_z: Q16_ZERO,
        camera_to_focus_zc: Q16::from_int(600),
        gain: Q16_ONE,
    };
    let res_still_q16 =
        compute_parallax_q16(&ed_q16_still, &pq, Q16::from_int(-60), Q16::from_int(300), Q16::from_int(100))
            .unwrap();
    assert_eq!(res_still_q16.dx, Q16_ZERO);
    assert_eq!(res_still_q16.dy, Q16_ZERO);

    let res_full_q16 = compute_parallax_q16(
        &EffectiveDisplayQ16::default(),
        &pq,
        Q16::from_int(-60),
        Q16::from_int(300),
        Q16::from_int(100),
    )
    .unwrap();
    assert!((q16_to_f64(res_full_q16.dx) - 30.0).abs() < 0.02);
    assert_eq!(
        compute_parallax_q16(
            &EffectiveDisplayQ16::default(),
            &ParallaxParamsQ16 {
                focus_z: Q16::from_int(-10),
                camera_to_focus_zc: Q16::from_int(10),
                gain: Q16_ONE,
            },
            Q16_ZERO,
            Q16_ONE,
            Q16_ONE
        ),
        Err(VuxError::InvalidDimension)
    );
}

#[test]
fn e10_4_easings_springs_envelopes_cardinal_spline_and_r3_quantization() {
    // All 7 Axiom E.1 easing curves satisfy |E(0)| <= 2^-45 and |E(1) - 1| <= 2^-45.
    let curves = [
        EasingCurve::Linear,
        EasingCurve::CubicInOut,
        EasingCurve::Cosine,
        EasingCurve::SmootherStep,
        EasingCurve::QuinticHermite { m0: 0.0, m1: 0.0 },
        EasingCurve::QuinticHermite { m0: 1.5, m1: 0.5 },
        EasingCurve::BackOut {
            overshoot: BACK_OUT_DEFAULT_OVERSHOOT,
        },
        EasingCurve::ElasticOut,
    ];
    for c in curves {
        let e0 = sample_easing(c, 0.0).unwrap();
        let e1 = sample_easing(c, 1.0).unwrap();
        assert!(e0.abs() <= AXIOM_E1_TOL, "{c:?} E(0)={e0}");
        assert!((e1 - 1.0).abs() <= AXIOM_E1_TOL, "{c:?} E(1)={e1}");
        assert_eq!(sample_easing(c, f64::NAN), Err(VuxError::NonFiniteInput));
    }

    // Strict monotonicity on non-overshoot curves (Linear, CubicInOut, Cosine, SmootherStep).
    for c in [
        EasingCurve::Linear,
        EasingCurve::CubicInOut,
        EasingCurve::Cosine,
        EasingCurve::SmootherStep,
    ] {
        let mut prev = sample_easing(c, 0.0).unwrap();
        for i in 1..=100 {
            let cur = sample_easing(c, (i as f64) / 100.0).unwrap();
            assert!(cur >= prev, "{c:?} non-monotone at i={i}: {prev} -> {cur}");
            prev = cur;
        }
    }

    // Endpoint-pinned springs (R-19b).
    let s_crit = SpringEasing::Critical {
        omega0: 14.0,
        duration_s: 0.5,
    };
    let s_damp = SpringEasing::Damped {
        omega0: 18.0,
        zeta: 0.5,
        duration_s: 0.6,
    };
    assert_eq!(sample_spring_easing(s_crit, 0.0).unwrap(), 0.0);
    assert_eq!(sample_spring_easing(s_crit, 1.0).unwrap(), 1.0);
    let mid_c = sample_spring_easing(s_crit, 0.5).unwrap();
    assert!(mid_c > 0.5 && mid_c < 1.0, "mid_c={mid_c}");
    assert_eq!(sample_spring_easing(s_damp, 0.0).unwrap(), 0.0);
    assert_eq!(sample_spring_easing(s_damp, 1.0).unwrap(), 1.0);
    assert_eq!(
        sample_spring_easing(
            SpringEasing::Damped {
                omega0: 10.0,
                zeta: 1.0,
                duration_s: 0.5
            },
            0.5
        ),
        Err(VuxError::InvalidDimension)
    );

    // Envelope curves (exempt from E.1: E(0) = E(1) = 0, peak 1 at t = 0.5).
    for env in [EnvelopeCurve::Triangle, EnvelopeCurve::HalfSine] {
        assert_eq!(sample_envelope(env, 0.0).unwrap(), 0.0);
        assert!((sample_envelope(env, 0.5).unwrap() - 1.0).abs() < 1.0e-12);
        assert_eq!(sample_envelope(env, 1.0).unwrap(), 0.0);
    }

    // Uniform cardinal spline (alpha = 0.5, R-19a): exact endpoint interpolation.
    assert_eq!(sample_uniform_cardinal_spline_f64(0.0, 1.0, 3.0, 2.0, 0.0).unwrap(), 1.0);
    assert_eq!(sample_uniform_cardinal_spline_f64(0.0, 1.0, 3.0, 2.0, 1.0).unwrap(), 3.0);
    let v_mid = sample_uniform_cardinal_spline_vec3(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 2.0, 3.0),
        Vec3::new(3.0, 4.0, 5.0),
        Vec3::new(4.0, 6.0, 7.0),
        0.5,
    )
    .unwrap();
    assert!((v_mid.x - 2.0).abs() < 1.0e-12);
    assert!((v_mid.y - 3.0).abs() < 1.0e-12);

    // r3 quantization & formatting (L-4006 guards, RNE ties-to-even, -0.0 -> 0.000).
    assert_eq!(quantize_r3(-0.0001).unwrap().to_bits(), 0.0_f64.to_bits());
    assert_eq!(format_r3(-0.0001).unwrap(), "0.000");
    assert_eq!(format_r3(5.277_216).unwrap(), "5.277");
    assert_eq!(format_r3(0.0025).unwrap(), "0.002"); // IEEE ties-to-even!
    assert_eq!(format_r3(0.0035).unwrap(), "0.004"); // IEEE ties-to-even!
    assert_eq!(format_r3(-12.3456).unwrap(), "-12.346");
    let mut stack_buf = [0u8; 32];
    assert_eq!(format_r3_buf(0.149_569, &mut stack_buf).unwrap(), "0.150");
    assert_eq!(quantize_r3(f64::NAN), Err(VuxError::NonFiniteInput));
    assert_eq!(quantize_r3(f64::INFINITY), Err(VuxError::NonFiniteInput));
    assert_eq!(quantize_r3(R3_MAX_ABS + 1.0), Err(VuxError::DomainOverflow));

    // ConformanceTier & MotionProfile canonical/legacy parsing & diagnostic codes.
    assert!(ConformanceTier::Certified.is_certified());
    assert!(!ConformanceTier::Compat.is_certified());
    assert_eq!(ConformanceTier::Certified.as_str(), "certified");
    assert_eq!(ConformanceTier::Compat.as_str(), "compat");
    assert_eq!(MotionProfile::parse_canonical("still"), Ok(MotionProfile::Still));
    assert_eq!(MotionProfile::parse_canonical("off"), Err(VuxError::ParseFailure));
    assert_eq!(MotionProfile::parse_with_legacy_aliases("off"), Ok(MotionProfile::Still));
    assert_eq!(MotionProfile::parse_with_legacy_aliases("default"), Ok(MotionProfile::Full));
    assert_eq!(MotionProfile::parse_with_legacy_aliases("reduced"), Ok(MotionProfile::Reduce));
    assert_eq!(PerceptualDiagCode::OutOfSceneDepth.code(), "L-3002");
    assert_eq!(PerceptualDiagCode::ParallaxExcessive.code(), "L-3003");
    assert_eq!(PerceptualDiagCode::ParallaxPrecondition.code(), "L-3004");
    assert_eq!(PerceptualDiagCode::QuantizationFailure.code(), "L-4006");
    assert_eq!(PerceptualDiagCode::CompatAdapterActive.code(), "CERT-0001");
}

#[test]
fn adversarial_regression_pass4_bug_adv4_03_still_extreme_zmin_and_extreme_spring() {
    // Still mode short-circuits strictly before worst_case_excessive (no 0.0 * Inf NaN intermediate).
    let ed_still = EffectiveDisplay::desktop(MotionProfile::Still);
    let extreme_params = ParallaxParams {
        focus_z: 1.0e308,
        camera_to_focus_zc: 600.0,
        gain: 1.0e308,
        z_min: Some(-1.0e308),
    };
    let s = compute_parallax(&ed_still, &extreme_params, -50.0, 500.0, -500.0).unwrap();
    assert_eq!(s.dx.to_bits(), 0.0_f64.to_bits());
    assert_eq!(s.dy.to_bits(), 0.0_f64.to_bits());
    assert!(!s.excessive_parallax);

    // Extreme finite spring parameters stay strictly finite and pinned cleanly.
    let v = sample_spring_easing(
        SpringEasing::Damped {
            omega0: 1.0e300,
            zeta: 0.5,
            duration_s: 1.0e300,
        },
        0.5,
    )
    .unwrap();
    assert!(v.is_finite());
    assert_eq!(v, 1.0);
}

#[test]
fn adversarial_regression_pass5_bug_adv5_01_fmod_f64_bit_exact() {
    use vux_math::fmod_f64;

    let pairs: [(f64, f64); 18] = [
        (1.0, 0.1),
        (-1.0, 0.1),
        (2.9, 0.1),
        (0.3, 0.1),
        (10.0, 3.0),
        (-10.0, 3.0),
        (10.0, -3.0),
        (1.0e17, 3.0),
        (2.0e17 + 32.0, 3.0),
        (1.0e20, 3.0),
        (1.0e308, 1.0e-308),
        (f64::MAX, f64::MIN_POSITIVE),
        (f64::MAX, 5.0e-324),
        (5.0e-324, 5.0e-324),
        (1.5e-323, 5.0e-324),
        (-0.0, 1.0),
        (3.5, f64::INFINITY),
        (-3.5, -3.5),
    ];
    for (a, b) in pairs {
        let got = fmod_f64(a, b);
        let expected = a % b;
        assert_eq!(
            got.to_bits(),
            expected.to_bits(),
            "fmod_f64({a:?}, {b:?})={got:?} != {expected:?}"
        );
    }
    assert!(fmod_f64(1.0, 0.0).is_nan());
    assert!(fmod_f64(f64::INFINITY, 1.0).is_nan());
    assert!(fmod_f64(f64::NAN, 1.0).is_nan());
    assert!(fmod_f64(1.0, f64::NAN).is_nan());
}
