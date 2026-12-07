//! Property-based & adversarial mathematical regression verification for Tier-0 `vux-math`
//! (`EPIC-V2-03` + BMAD Party Mode Round 1 mathematical counterexamples).

use proptest::prelude::*;
use vux_math::{
    OklchColor, Vec2, oklch_to_linear_srgb_clamped, sdf_cubic_bezier_2d_f64,
    sdf_rounded_rect_2d_per_corner_f64, wcag_contrast_ratio, winding_cubic_bezier_2d_f64,
};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn prop_per_corner_rounded_rect_global_1_lipschitz_across_seams(
        hx in 0.0f64..100.0f64,
        hy in 0.0f64..100.0f64,
        r0 in 0.0f64..150.0f64,
        r1 in 0.0f64..150.0f64,
        r2 in 0.0f64..150.0f64,
        r3 in 0.0f64..150.0f64,
        px in -150.0f64..150.0f64,
        py in -150.0f64..150.0f64,
        dx in -40.0f64..40.0f64,
        dy in -40.0f64..40.0f64,
    ) {
        let he = Vec2::new(hx, hy);
        let p = Vec2::new(px, py);
        let q = Vec2::new(px + dx, py + dy);
        let radii = [r0, r1, r2, r3];
        let d1 = sdf_rounded_rect_2d_per_corner_f64(p, he, radii).unwrap();
        let d2 = sdf_rounded_rect_2d_per_corner_f64(q, he, radii).unwrap();
        let step = (q - p).length();
        // Global 1-Lipschitz EVERYWHERE including across x=0 / y=0 quadrant seams and CSS §4.5 scaled radii!
        prop_assert!(
            (d1 - d2).abs() <= step + 1e-8,
            "1-Lipschitz violated across seam: |{d1} - {d2}| > {step} (he={he:?}, radii={radii:?}, p={p:?}, q={q:?})"
        );
    }

    #[test]
    fn prop_cubic_bezier_on_curve_exact_machine_precision(
        x0 in -500.0f64..500.0f64, y0 in -500.0f64..500.0f64,
        x1 in -500.0f64..500.0f64, y1 in -500.0f64..500.0f64,
        x2 in -500.0f64..500.0f64, y2 in -500.0f64..500.0f64,
        x3 in -500.0f64..500.0f64, y3 in -500.0f64..500.0f64,
        t in 0.0f64..=1.0f64,
    ) {
        let p0 = Vec2::new(x0, y0);
        let p1 = Vec2::new(x1, y1);
        let p2 = Vec2::new(x2, y2);
        let p3 = Vec2::new(x3, y3);
        let u = 1.0 - t;
        let on_curve = p0 * (u*u*u) + p1 * (3.0*u*u*t) + p2 * (3.0*u*t*t) + p3 * (t*t*t);
        let d = sdf_cubic_bezier_2d_f64(on_curve, p0, p1, p2, p3).unwrap();
        // Tightened from 0.05 -> 1e-9 (exact safeguarded Newton on cubic!)
        prop_assert!((0.0..1e-9).contains(&d), "on-curve cubic distance too large: {d}");
        // Single cubic has at most 2 y-extrema -> strictly in [-2, 2]
        let w = winding_cubic_bezier_2d_f64(on_curve + Vec2::new(-1.0, 0.0), p0, p1, p2, p3).unwrap();
        prop_assert!((-2..=2).contains(&w));
    }

    #[test]
    fn prop_oklch_contrast_symmetric_and_bounded(
        l1 in 0.0f64..=1.0f64,
        c1 in 0.0f64..=0.3f64,
        h1 in 0.0f64..=core::f64::consts::TAU,
        l2 in 0.0f64..=1.0f64,
        c2 in 0.0f64..=0.3f64,
        h2 in 0.0f64..=core::f64::consts::TAU,
    ) {
        let a = OklchColor::new(l1, c1, h1, 1.0);
        let b = OklchColor::new(l2, c2, h2, 1.0);
        let ra = oklch_to_linear_srgb_clamped(a).unwrap();
        let rb = oklch_to_linear_srgb_clamped(b).unwrap();
        prop_assert!((0.0..=1.0).contains(&ra.r) && (0.0..=1.0).contains(&rb.g));
        let cr1 = wcag_contrast_ratio(a, b).unwrap();
        let cr2 = wcag_contrast_ratio(b, a).unwrap();
        prop_assert!((cr1 - cr2).abs() < 1e-9);
        prop_assert!((1.0..=21.0001).contains(&cr1));
    }
}

#[test]
fn adv_round1_css_per_corner_proportional_scaling_and_cubic_counterexamples() {
    // 1. CSS §4.5 proportional scaling: 100x100 box (hx=50, hy=50) with radii [80, 0, 0, 0]:
    // Valid radius 80 <= 100 -> top-left arc center is at (-50+80, 50-80) = (30, -30), radius 80!
    // Point at (-50, 50) (top-left corner of bounding box) has distance sqrt(80^2 + 80^2) - 80 = 80*(sqrt(2)-1) = 33.137085
    let d_tl = sdf_rounded_rect_2d_per_corner_f64(
        Vec2::new(-50.0, 50.0),
        Vec2::new(50.0, 50.0),
        [80.0, 0.0, 0.0, 0.0],
    )
    .unwrap();
    let expected = 80.0 * (2.0_f64.sqrt() - 1.0);
    assert!(
        (d_tl - expected).abs() < 1e-9,
        "CSS §4.5 r=80 on 100x100 must NOT clamp to 50: got {d_tl}, expected {expected}"
    );

    // Radii [90, 30, 0, 0] on 100x100 -> f = 100/120 = 5/6 -> scaled [75, 25, 0, 0]
    let d_tr = sdf_rounded_rect_2d_per_corner_f64(
        Vec2::new(50.0, 50.0),
        Vec2::new(50.0, 50.0),
        [90.0, 30.0, 0.0, 0.0],
    )
    .unwrap();
    let expected_tr = 25.0 * (2.0_f64.sqrt() - 1.0);
    assert!(
        (d_tr - expected_tr).abs() < 1e-9,
        "CSS §4.5 proportional scaling must scale [90,30] -> [75,25]: got {d_tr}, expected {expected_tr}"
    );

    // 2. Small S-curve counterexample (`1e-10` scale — previously collapsed to 1 flat segment!)
    let p0 = Vec2::new(0.0, 0.0);
    let p1 = Vec2::new(0.0, 3e-10);
    let p2 = Vec2::new(3e-10, -3e-10);
    let p3 = Vec2::new(3e-10, 0.0);
    let w_small = winding_cubic_bezier_2d_f64(Vec2::new(5e-11, 5e-11), p0, p1, p2, p3).unwrap();
    assert_eq!(w_small, -1, "Small S-curve exact winding must be -1, got {w_small}");

    // 3. Large teardrop closed cubic loop: strictly inside must have winding +1, outside 0!
    let tp0 = Vec2::new(0.0, 0.0);
    let tp1 = Vec2::new(1e5, 1e5);
    let tp2 = Vec2::new(-1e5, 1e5);
    let tp3 = Vec2::new(0.0, 0.0);
    let w_in = winding_cubic_bezier_2d_f64(Vec2::new(1941.7930, 1968.0872), tp0, tp1, tp2, tp3).unwrap();
    assert_eq!(w_in, 1, "Point strictly inside large teardrop cubic loop must have winding +1");
    let w_out = winding_cubic_bezier_2d_f64(Vec2::new(2000.0, 1968.0872), tp0, tp1, tp2, tp3).unwrap();
    assert_eq!(w_out, 0, "Point outside large teardrop cubic loop must have winding 0");

    // 4. Large S-curve on-curve distance & finite 1e308 degenerate point (must NOT overflow!)
    let ls0 = Vec2::new(0.0, 0.0);
    let ls1 = Vec2::new(0.0, 1e5);
    let ls2 = Vec2::new(1e5, -1e5);
    let ls3 = Vec2::new(1e5, 0.0);
    let t = 0.25_f64;
    let u = 1.0 - t;
    let on_ls = ls0 * (u*u*u) + ls1 * (3.0*u*u*t) + ls2 * (3.0*u*t*t) + ls3 * (t*t*t);
    let d_ls = sdf_cubic_bezier_2d_f64(on_ls, ls0, ls1, ls2, ls3).unwrap();
    assert!(d_ls < 1e-8, "Large 1e5 S-curve on-curve distance must be < 1e-8, got {d_ls}");

    let huge = Vec2::new(1e308, 0.0);
    assert_eq!(sdf_cubic_bezier_2d_f64(huge, huge, huge, huge, huge).unwrap(), 0.0);
    assert_eq!(winding_cubic_bezier_2d_f64(huge, huge, huge, huge, huge).unwrap(), 0);
}

#[test]
fn round2_batch_a_math_counterexamples() {
    // 1. Opposite-corner leaf shape `[rtl=20, rtr=0, rbr=20, rbl=0]` on 20x20 box (`he = (10,10)`)
    // Both TL (-9.5, 9.5) and BR (9.5, -9.5) are rounded (OUTSIDE > 0), while TR (9.5, 9.5) and BL (-9.5, -9.5) are sharp (INSIDE < 0)!
    let he = Vec2::new(10.0, 10.0);
    let d_br_outside = sdf_rounded_rect_2d_per_corner_f64(Vec2::new(9.5, -9.5), he, [20.0, 0.0, 20.0, 0.0]).unwrap();
    assert!(
        d_br_outside > 0.0,
        "BR rounded corner (9.5,-9.5) of [20,0,20,0] leaf must be outside (>0), got {d_br_outside}"
    );
    let d_tr_inside = sdf_rounded_rect_2d_per_corner_f64(Vec2::new(9.5, 9.5), he, [20.0, 0.0, 20.0, 0.0]).unwrap();
    assert!(
        d_tr_inside < 0.0,
        "TR sharp corner (9.5,9.5) of [20,0,20,0] leaf must be inside (<0), got {d_tr_inside}"
    );
    let d_bl_inside = sdf_rounded_rect_2d_per_corner_f64(Vec2::new(-9.5, -9.5), he, [20.0, 0.0, 20.0, 0.0]).unwrap();
    assert!(
        d_bl_inside < 0.0,
        "BL sharp corner (-9.5,-9.5) of [20,0,20,0] leaf must be inside (<0), got {d_bl_inside}"
    );
    let d_tl_outside = sdf_rounded_rect_2d_per_corner_f64(Vec2::new(-9.5, 9.5), he, [20.0, 0.0, 20.0, 0.0]).unwrap();
    assert!(
        d_tl_outside > 0.0,
        "TL rounded corner (-9.5,9.5) of [20,0,20,0] leaf must be outside (>0), got {d_tl_outside}"
    );
    // Overflow-safe large half-extents (no +inf)
    let d_huge_rect =
        sdf_rounded_rect_2d_per_corner_f64(Vec2::new(0.0, 0.0), Vec2::new(1e307, 1e307), [1e307; 4]).unwrap();
    assert!(d_huge_rect.is_finite() && d_huge_rect < 0.0);

    // 2. Exact degree-5 Bernstein root isolation for tight sharp cubic loop (missed by 24-sample grid)
    let lp0 = Vec2::new(0.0, 0.0);
    let lp1 = Vec2::new(0.0, 10_000.0);
    let lp2 = Vec2::new(10.0, -10_000.0);
    let lp3 = Vec2::new(10.0, 0.0);
    // Sample mid-point at t = 0.5: B(0.5) = 0.125*p0 + 0.375*p1 + 0.375*p2 + 0.125*p3 = (5.0, 0.0)
    let d_mid = sdf_cubic_bezier_2d_f64(Vec2::new(5.0, 0.0), lp0, lp1, lp2, lp3).unwrap();
    assert!(d_mid < 1e-9, "Sharp loop midpoint distance must be < 1e-9, got {d_mid}");
    // Huge non-coincident cubic at 1e308 must return Ok(0.0) without overflow
    let d_huge_cubic = sdf_cubic_bezier_2d_f64(
        Vec2::new(1e308, 0.0),
        Vec2::new(1e308, 0.0),
        Vec2::new(-1e308, 1e308),
        Vec2::new(1e308, -1e308),
        Vec2::new(-1e308, 0.0),
    )
    .unwrap();
    assert_eq!(d_huge_cubic, 0.0);

    // 3. High-aspect-ratio cubic winding (independent X/Y scaling) + Citardauq near-degenerate quadratic
    let w_hi = winding_cubic_bezier_2d_f64(
        Vec2::new(0.0, 0.0),
        Vec2::new(1e12, -1e-4),
        Vec2::new(1e12, 0.0),
        Vec2::new(1e12, 0.0),
        Vec2::new(1e12, 1e-4),
    )
    .unwrap();
    assert_eq!(w_hi, 1, "High-aspect-ratio upward crossing to the right must give +1 winding");
    // Near-linear quadratic crossing (a = 1e-12, b = 1.0, c = -0.5)
    let w_quad = winding_cubic_bezier_2d_f64(
        Vec2::new(0.0, 0.0),
        Vec2::new(5.0, -0.5),
        Vec2::new(5.0, -0.166666666667),
        Vec2::new(5.0, 0.166666666667),
        Vec2::new(5.0, 0.5 + 1e-12),
    )
    .unwrap();
    assert_eq!(w_quad, 1);
}
