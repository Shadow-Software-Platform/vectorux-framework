//! Whole-Repo Adversarial Pass — Wave A (`vux-font`) Regressions & Systemic Property Tests.
//!
//! Defects locked:
//! - ADV2-15: `eval_glyph_3d_sdf_f64` conflating non-empty glyph distance overflow `+Inf` with `EMPTY_GLYPH_SDF_EM`
//! - ADV2-16: `VuxFontMetrics` charging `.notdef` advance (`+1.25 em`) for BiDi control chars vs `shaper.rs` zero-width,
//!   and fixed `-1e-12` monotonicity tolerance bypassed at tiny `size_ed = 1e-12`
//! + Systemic coverage: `OverflowPolicy::{Clip, Wrap}`, `measure_text_advance_f64` parity with `VuxFontMetrics`.

use vux_font::{
    CompiledMode1Glyph, CompiledMode2Glyph, EllipsisError, FontMetricSource, FontMode, FontStyle,
    MAX_COMBINING_MARKS, OverflowPolicy, TextDirection, VuxFontMetrics, eval_glyph_3d_sdf_f64,
    eval_glyph_mode1_sdf_f64, eval_glyph_mode2_sdf_f64, lookup_glyph_mode1,
    measure_string_monotonic, measure_text_advance_f64, shape_text_run, truncate_with_ellipsis,
    verify_metric_monotonicity,
};
use vux_math::{Vec2, Vec3, VuxDiagnostic, VuxError, VuxWarningCode};

#[test]
fn adv2_15_eval_glyph_3d_sdf_does_not_mask_distance_overflow_as_empty_glyph() {
    let (idx_a, _, _) = lookup_glyph_mode1('A' as u32);
    let (idx_space, _, _) = lookup_glyph_mode1(' ' as u32);
    let style = FontStyle {
        size_em: 1.0e-300,
        weight: 400,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.0,
        mode: FontMode::Mode1MinkowskiStroke,
        direction: TextDirection::Ltr,
    };

    // Space glyph truly has 0 strokes -> EMPTY_GLYPH_SDF_EM scaled by lip is allowed.
    let space_d = eval_glyph_3d_sdf_f64(idx_space, Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, &style, 0.0)
        .expect("space glyph at finite p_em should succeed");
    assert!(space_d.is_finite());

    // Non-empty glyph 'A' evaluated at extreme finite p_em = (1e308, 1e308) where hypot overflows to +Inf:
    // MUST return Err(VuxError::DomainOverflow), NEVER silently return EMPTY_GLYPH_SDF_EM!
    let style_unit = FontStyle {
        size_em: 1.0,
        weight: 400,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.0,
        mode: FontMode::Mode1MinkowskiStroke,
        direction: TextDirection::Ltr,
    };
    let far_res = eval_glyph_3d_sdf_f64(
        idx_a,
        Vec3::new(1.5e308, 1.5e308, 0.0),
        Vec3::ZERO,
        &style_unit,
        0.0,
    );
    assert_eq!(
        far_res,
        Err(VuxError::DomainOverflow),
        "non-empty glyph distance overflow must return DomainOverflow, not EMPTY_GLYPH_SDF_EM"
    );
}

struct NegKernMock {
    adv: f64,
    kern: f64,
}
impl FontMetricSource for NegKernMock {
    fn glyph_advance_ed(&self, _ch: char) -> Result<f64, EllipsisError> {
        Ok(self.adv)
    }
    fn pair_kern_ed(&self, _prev: char, _next: char) -> Result<f64, EllipsisError> {
        Ok(self.kern)
    }
}

#[test]
fn adv2_16_bidi_control_zero_advance_and_scale_invariant_monotonicity() {
    let style = FontStyle {
        size_em: 16.0,
        weight: 400,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.0,
        mode: FontMode::Mode1MinkowskiStroke,
        direction: TextDirection::Ltr,
    };
    let metrics = VuxFontMetrics::new(style, 16.0).unwrap();

    // All BiDi control characters MUST have 0.0 advance and 0.0 kerning (matching shaper.rs)
    for ch in ['\u{061C}', '\u{200E}', '\u{200F}', '\u{202A}', '\u{202E}', '\u{202C}', '\u{2066}', '\u{2069}'] {
        assert_eq!(
            metrics.glyph_advance_ed(ch).unwrap(),
            0.0,
            "BiDi control U+{:04X} must have 0 advance",
            ch as u32
        );
        assert_eq!(
            metrics.pair_kern_ed('A', ch).unwrap(),
            0.0,
            "kern('A', BiDi) must be 0"
        );
        assert_eq!(
            metrics.pair_kern_ed(ch, 'A').unwrap(),
            0.0,
            "kern(BiDi, 'A') must be 0"
        );
    }

    // Measuring "ABC" vs "\u{202E}ABC\u{202C}" must produce identical width in VuxFontMetrics!
    let plain = measure_string_monotonic("ABC", &metrics).unwrap();
    let wrapped = measure_string_monotonic("\u{202E}ABC\u{202C}", &metrics).unwrap();
    assert!(
        (plain - wrapped).abs() < 1.0e-12,
        "BiDi controls polluted width: plain={plain}, wrapped={wrapped}"
    );
    // Parity with shaper's measure_text_advance_f64
    let mut diags: Vec<VuxDiagnostic> = Vec::new();
    let shaper_w = measure_text_advance_f64("ABC", &style, &mut diags).unwrap();
    assert!((plain - shaper_w).abs() < 1.0e-9);

    // Scale-invariant monotonicity check: adv = 1e-13, kern = -5e-13 -> delta = -4e-13 is a 400% violation!
    // Must be REJECTED (previously bypassed fixed -1e-12 threshold!).
    let bad = NegKernMock {
        adv: 1.0e-13,
        kern: -5.0e-13,
    };
    assert_eq!(
        verify_metric_monotonicity(&bad, &['A', 'B'], false),
        Err(EllipsisError::MonotonicityViolation),
        "verify_metric_monotonicity must catch relative violation at tiny scale"
    );
    assert_eq!(
        measure_string_monotonic("AB", &bad),
        Err(EllipsisError::MonotonicityViolation),
        "measure_string_monotonic must catch relative violation at tiny scale"
    );
    assert_eq!(
        truncate_with_ellipsis("AB", 1.0, OverflowPolicy::Ellipsis, &bad),
        Err(EllipsisError::MonotonicityViolation),
        "truncate_with_ellipsis must catch relative violation at tiny scale"
    );
}

#[test]
fn systemic_coverage_overflow_policies_clip_and_wrap() {
    let style = FontStyle {
        size_em: 12.0,
        weight: 400,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.0,
        mode: FontMode::Mode1MinkowskiStroke,
        direction: TextDirection::Ltr,
    };
    let metrics = VuxFontMetrics::new(style, 12.0).unwrap();
    let long = "VECTOR_UX_TYPOGRAPHY_ENGINE";

    let clipped = truncate_with_ellipsis(long, 60.0, OverflowPolicy::Clip, &metrics).unwrap();
    assert!(clipped.truncated);
    assert!(clipped.measured_width_ed <= 60.0 + 1.0e-9);
    assert!(
        !clipped.text.ends_with("..."),
        "OverflowPolicy::Clip must NOT append ellipsis, got {:?}",
        clipped.text
    );

    let wrapped = truncate_with_ellipsis(long, 60.0, OverflowPolicy::Wrap, &metrics).unwrap();
    assert!(wrapped.truncated);
    assert!(
        wrapped.text.contains('\n'),
        "OverflowPolicy::Wrap must emit newline-wrapped lines, got {:?}",
        wrapped.text
    );
    assert!(!wrapped.text.ends_with("..."));
    assert_eq!(wrapped.text.replace('\n', ""), long);

    let ellipsized = truncate_with_ellipsis(long, 60.0, OverflowPolicy::Ellipsis, &metrics).unwrap();
    assert!(ellipsized.truncated);
    assert!(ellipsized.measured_width_ed <= 60.0 + 1.0e-9);
    assert!(ellipsized.text.ends_with("..."));

    assert_eq!(
        truncate_with_ellipsis(long, 60.0, OverflowPolicy::Error, &metrics),
        Err(EllipsisError::TextDoesNotFit)
    );
}

#[test]
fn ws1_multiscript_bidi_cjk_zalgo_and_tilt75_determinism() {
    let style_auto = FontStyle {
        size_em: 18.0,
        weight: 400,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.0,
        mode: FontMode::Mode1MinkowskiStroke,
        direction: TextDirection::Auto,
    };

    // 1. Mixed Latin + Hebrew + Arabic + Digits BiDi run
    let mixed = "Hello שלום مرحبا 123";
    let mut g1 = Vec::new();
    let mut d1 = Vec::new();
    let (_, len1) = shape_text_run(mixed, &style_auto, &mut g1, &mut d1).unwrap();
    let mut g2 = Vec::new();
    let mut d2 = Vec::new();
    let (_, len2) = shape_text_run(mixed, &style_auto, &mut g2, &mut d2).unwrap();
    assert_eq!(len1, len2);
    assert_eq!(g1, g2, "Mixed BiDi shaping must be bit-exact deterministic");
    assert!(len1 >= 15);
    assert!(g1.iter().all(|g| g.pen_x.is_finite() && g.pen_y.is_finite()));

    // 2. CJK + Hiragana + Katakana shaping
    let cjk = "漢字日本語東京あいうカタカナ";
    let mut gc = Vec::new();
    let mut dc = Vec::new();
    let (_, len_c) = shape_text_run(cjk, &style_auto, &mut gc, &mut dc).unwrap();
    assert_eq!(len_c, 14);
    assert!(gc.windows(2).all(|w| w[1].pen_x > w[0].pen_x));

    // 3. Zalgo combining mark clamping (100 marks -> max 1 base + 8 marks = 9 glyphs)
    let mut zalgo = String::from("Z");
    for i in 0..100u32 {
        zalgo.push(char::from_u32(0x0300 + (i % 16)).unwrap());
    }
    let mut gz = Vec::new();
    let mut dz = Vec::new();
    let (_, len_z) = shape_text_run(&zalgo, &style_auto, &mut gz, &mut dz).unwrap();
    assert_eq!(len_z, (1 + MAX_COMBINING_MARKS) as u32);
    assert!(
        dz.iter()
            .any(|d| d.code == VuxWarningCode::ZalgoCombiningClamped)
    );

    // 4. 75-degree oblique 3D glyph SDF evaluation at heavy weight
    let mut bold_style = style_auto;
    bold_style.weight = 900;
    let (idx_e, _, _) = lookup_glyph_mode1('é' as u32);
    let tilt = 75.0_f64.to_radians();
    let ray_dir = Vec3::new(0.0, tilt.sin(), -tilt.cos());
    let d_tilt = eval_glyph_3d_sdf_f64(idx_e, Vec3::new(0.25, 0.35, 0.0), ray_dir, &bold_style, 0.0)
        .expect("75-deg glyph SDF valid");
    assert!(d_tilt.is_finite());
}

#[test]
fn compiled_mode1_and_mode2_glyph_caches_match_direct_sdf_bit_for_bit() {
    let cps = ['A', 'E', 'L', 'O', 'V', '8', '@', 'a', 'e', 'g', ' '];
    let weights = [100u16, 400, 700, 900];
    let pts = [
        Vec2::new(-0.25, -0.25),
        Vec2::new(0.15, 0.35),
        Vec2::new(0.45, 0.50),
        Vec2::new(0.72, 0.18),
        Vec2::new(1.15, 1.05),
    ];
    for ch in cps {
        let (idx, _, _) = lookup_glyph_mode1(ch as u32);
        let c1 = CompiledMode1Glyph::compile(idx);
        for &p in &pts {
            let direct = eval_glyph_mode1_sdf_f64(idx, p, 0.045).unwrap();
            let cached = c1.eval_sdf(p, 0.045).unwrap();
            assert_eq!(direct.to_bits(), cached.to_bits(), "Mode1 mismatch for {:?} at {:?}", ch, p);
        }
        for &w in &weights {
            let c2 = CompiledMode2Glyph::compile(idx, w);
            for &p in &pts {
                let direct = eval_glyph_mode2_sdf_f64(idx, w, p).unwrap();
                let cached = c2.eval_sdf(p).unwrap();
                assert_eq!(direct.to_bits(), cached.to_bits(), "Mode2 mismatch for {:?} w={} at {:?}", ch, w, p);
            }
        }
    }
}
