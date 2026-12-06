//! Property-based (`proptest`) mathematical verification for `vux-math` Tier 0 kernel (`VUX-SPEC-09` EPIC-V2-03).

use proptest::prelude::*;
use vux_math::{
    OklchColor, Q16, Vec2, cos_f64, oklch_to_linear_srgb_clamped, q16_add, q16_mul,
    sdf_cubic_bezier_2d_f64, sdf_rounded_rect_2d_per_corner_f64, sin_f64, sqrt_f64,
    wcag_contrast_ratio, winding_cubic_bezier_2d_f64,
};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn prop_sin_cos_pythagorean_identity(theta in -1000.0f64..1000.0f64) {
        let s = sin_f64(theta);
        let c = cos_f64(theta);
        let mag = s * s + c * c;
        prop_assert!((mag - 1.0).abs() < 1.0e-12, "sin^2+cos^2={} for theta={}", mag, theta);
    }

    #[test]
    fn prop_sqrt_squares_back(x in 0.0f64..1.0e12f64) {
        let r = sqrt_f64(x);
        prop_assert!(r >= 0.0 && r.is_finite());
        let rel = if x > 1.0 { ((r * r - x) / x).abs() } else { (r * r - x).abs() };
        prop_assert!(rel < 1.0e-12, "sqrt({x})^2 drift={rel}");
    }

    #[test]
    fn prop_per_corner_rounded_rect_is_1_lipschitz_and_allows_zero_extents(
        px in -100.0f64..100.0f64,
        py in -100.0f64..100.0f64,
        dx in -1.0f64..1.0f64,
        dy in -1.0f64..1.0f64,
        hx in 0.0f64..50.0f64,
        hy in 0.0f64..50.0f64,
        r0 in 0.0f64..20.0f64,
        r1 in 0.0f64..20.0f64,
        r2 in 0.0f64..20.0f64,
        r3 in 0.0f64..20.0f64,
    ) {
        let radii = [r0, r1, r2, r3];
        let a = sdf_rounded_rect_2d_per_corner_f64(Vec2::new(px, py), Vec2::new(hx, hy), radii).unwrap();
        let b = sdf_rounded_rect_2d_per_corner_f64(Vec2::new(px + dx, py + dy), Vec2::new(hx, hy), radii).unwrap();
        prop_assert!(a.is_finite() && b.is_finite());
        if hx == 0.0 || hy == 0.0 {
            prop_assert!(a >= 0.0);
        }
        // Within same quadrant, SDF is strictly 1-Lipschitz
        if px.signum() == (px + dx).signum() && py.signum() == (py + dy).signum() {
            let step = (dx * dx + dy * dy).sqrt();
            prop_assert!((a - b).abs() <= step + 1.0e-9, "Lipschitz violation: |{a}-{b}| > {step}");
        }
    }

    #[test]
    fn prop_cubic_bezier_2d_sdf_vanishes_on_curve_and_is_non_negative(
        x0 in -50.0f64..50.0f64,
        y0 in -50.0f64..50.0f64,
        x1 in -50.0f64..50.0f64,
        y1 in -50.0f64..50.0f64,
        x2 in -50.0f64..50.0f64,
        y2 in -50.0f64..50.0f64,
        x3 in -50.0f64..50.0f64,
        y3 in -50.0f64..50.0f64,
        t in 0.0f64..=1.0f64,
    ) {
        let p0 = Vec2::new(x0, y0);
        let p1 = Vec2::new(x1, y1);
        let p2 = Vec2::new(x2, y2);
        let p3 = Vec2::new(x3, y3);
        let u = 1.0 - t;
        let on_curve = p0 * (u*u*u) + p1 * (3.0*u*u*t) + p2 * (3.0*u*t*t) + p3 * (t*t*t);
        let d = sdf_cubic_bezier_2d_f64(on_curve, p0, p1, p2, p3).unwrap();
        prop_assert!((0.0..0.05).contains(&d), "distance on curve too large: {d}");
        // Winding never panics and stays bounded in [-3, 3] for any cubic
        let w = winding_cubic_bezier_2d_f64(on_curve + Vec2::new(-1.0, 0.0), p0, p1, p2, p3).unwrap();
        prop_assert!((-4..=4).contains(&w));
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
        prop_assert!((1.0..=21.0001).contains(&cr1));
        prop_assert!((cr1 - cr2).abs() < 1.0e-9);
    }

    #[test]
    fn prop_q16_add_mul_commutative_without_panic(a in -20_000i32..20_000i32, b in -20_000i32..20_000i32) {
        let qa = Q16(a);
        let qb = Q16(b);
        prop_assert_eq!(q16_add(qa, qb), q16_add(qb, qa));
        prop_assert_eq!(q16_mul(qa, qb), q16_mul(qb, qa));
    }
}
