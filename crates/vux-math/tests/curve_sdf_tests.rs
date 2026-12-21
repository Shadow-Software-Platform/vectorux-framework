//! Integration tests for `vux_math::vec`, `vux_math::curve`, `vux_math::sdf`, and `vux_math::scene_prim`
//! (Stories E1-S3 & E1-S4, Gates V-03, V-04, V-05, V-06, V-07, V-14).

use vux_math::*;

fn assert_copy<T: Copy>() {}

struct XorShift64(u64);
impl XorShift64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn next_range(&mut self, lo: f64, hi: f64) -> f64 {
        let u = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        lo + (hi - lo) * u
    }
}

#[test]
fn nurbs_partition_of_unity_and_invalid_knot_rejection() {
    // V-04: U = [0,0,0,1,1,1], u = 0.3
    let knots1 = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let (_span, basis) = eval_nurbs_basis(3, &knots1, 2, 0.3).unwrap();
    let sum: f64 = basis[0] + basis[1] + basis[2];
    assert!((sum - 1.0).abs() <= 2.22e-16, "partition of unity err {}", (sum - 1.0).abs());

    // Multi-span non-uniform clamped cubic NURBS across 201 points
    let knots2 = [0.0, 0.0, 0.0, 0.0, 0.25, 0.6, 0.6, 1.0, 1.0, 1.0, 1.0];
    let ctrl = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 2.0, 0.5),
        Vec3::new(2.0, -1.0, 1.0),
        Vec3::new(3.0, 1.5, -0.5),
        Vec3::new(4.0, 0.5, 0.2),
        Vec3::new(5.0, 2.5, 1.2),
        Vec3::new(6.0, 0.0, 0.0),
    ];
    let weights = [1.0, 1.5, 0.8, 2.0, 0.9, 1.2, 1.0];
    let nurbs = NurbsCurve3::new(&ctrl, &weights, &knots2, 3);
    let mut max_pou_err = 0.0f64;
    for i in 0..=200 {
        let u = (i as f64) / 200.0;
        let (_s, b) = eval_nurbs_basis(ctrl.len(), &knots2, 3, u).unwrap();
        let s: f64 = b[0] + b[1] + b[2] + b[3];
        max_pou_err = max_pou_err.max((s - 1.0).abs());
        let p = nurbs.evaluate(u).unwrap();
        assert!(p.is_finite());
    }
    assert!(max_pou_err <= f64::EPSILON, "multi-span PoU err {max_pou_err}");
    assert!((nurbs.evaluate(0.0).unwrap() - ctrl[0]).length() <= 1e-15);
    assert!((nurbs.evaluate(1.0).unwrap() - ctrl[6]).length() <= 1e-15);

    // Malformed interior multiplicity > degree rejected
    let bad_knots = [0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0];
    assert_eq!(
        eval_nurbs_basis(6, &bad_knots, 2, 0.4),
        Err(VuxError::InvalidKnotVector)
    );
    // Non-monotonic knots rejected
    let bad_mono = [0.0, 0.0, 0.0, 0.6, 0.4, 1.0, 1.0, 1.0];
    assert_eq!(
        eval_nurbs_basis(5, &bad_mono, 2, 0.5),
        Err(VuxError::InvalidKnotVector)
    );
}

#[test]
fn all_eight_curves_superellipse_catmull_positive_clip_and_wang_chunking() {
    // 1. Line3 & degenerate line
    let l = Line3::new(Vec3::new(1.0, 2.0, 3.0), Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(l.evaluate(0.5).unwrap(), Vec3::new(1.0, 2.0, 3.0));

    // 2. QuadBezier3 & 3. CubicBezier3 & 4. RationalConicArc3
    let q = QuadBezier3::new(Vec3::ZERO, Vec3::new(1.0, 2.0, 0.0), Vec3::new(2.0, 0.0, 0.0));
    assert_eq!(q.evaluate(0.5).unwrap(), Vec3::new(1.0, 1.0, 0.0));
    let arc = RationalConicArc3::new(
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        1.0,
        sqrt_f64(0.5),
        1.0,
    );
    // Exact circular quarter-arc: ||R(t)|| == 1.0 for all t!
    for i in 0..=20 {
        let p = arc.evaluate(i as f64 / 20.0).unwrap();
        assert!((p.length() - 1.0).abs() <= 1e-14);
    }
    assert!(arc.conic_invariant().unwrap() < 1.0);

    // 6. Superellipse bounded half-octant (V-05): max |dy/du| / (b/a) <= 1.000001 across eps in (0, 2]
    for &eps in &[0.2, 0.5, 1.0, 1.5, 2.0] {
        let se = Superellipse3::new(Vec3::ZERO, Vec3::X, Vec3::Y, 2.5, 1.5, eps);
        let u_max = pow_f64(2.0, -0.5 * eps);
        let steps = 500usize;
        let mut max_slope_ratio = 0.0f64;
        for i in 0..steps {
            let u0 = u_max * (i as f64) / (steps as f64);
            let u1 = u_max * ((i + 1) as f64) / (steps as f64);
            let (x0, y0) = se.eval_half_octant_xy(u0).unwrap();
            let (x1, y1) = se.eval_half_octant_xy(u1).unwrap();
            let slope = ((y1 - y0) / (x1 - x0)).abs();
            // Note: dy/dx = (b/a) * dy_norm/dx_norm <= b/a, Wait: |dy/du| = b * |dy_norm/du| <= b; |dy/dx| <= b/a!
            let ratio = slope / (se.b / se.a);
            max_slope_ratio = max_slope_ratio.max(ratio);
        }
        assert!(
            max_slope_ratio <= 1.000_001,
            "superellipse eps={eps} slope ratio {max_slope_ratio} > 1"
        );
        // Bounded full traversal finite
        for k in 0..=32 {
            assert!(se.eval_bounded(k as f64 / 32.0).unwrap().is_finite());
        }
    }
    // Star superellipse eps = 3.0
    let star = Superellipse3::new(Vec3::ZERO, Vec3::X, Vec3::Y, 1.0, 1.0, 3.0);
    assert!(star.eval_bounded(0.125).unwrap().is_finite());

    // 7. Helix3
    let helix = Helix3 {
        center: Vec3::ZERO,
        u: Vec3::X,
        v: Vec3::Y,
        w: Vec3::Z,
        r0: 1.0,
        r1: 2.0,
        omega: TAU,
        phi0: 0.0,
        h0: 0.0,
        pitch: 3.0,
    };
    assert!(helix.evaluate(0.5).unwrap().is_finite());
    assert!(helix.second_deriv_bound().unwrap() > 0.0);

    // 8. Centripetal Catmull-Rom coincident guards (V-05)
    let p_dup = Vec3::new(1.0, 1.0, 0.0);
    let c_dup = catmull_rom_centripetal(p_dup, p_dup, p_dup, Vec3::new(2.0, 1.0, 0.0)).unwrap();
    assert!(c_dup.p0.is_finite() && c_dup.p1.is_finite() && c_dup.p2.is_finite() && c_dup.p3.is_finite());
    let c_dup_start = catmull_rom_centripetal(p_dup, p_dup, Vec3::new(2.0, 2.0, 0.0), Vec3::new(3.0, 1.0, 0.0)).unwrap();
    assert!(c_dup_start.evaluate(0.5).unwrap().is_finite());

    // V-06: Perspective positive-weight frustum clipping on z_ctrl = [1.0, -0.5, 1.0, 1.0], z_near = 0.25
    let persp_c = CubicBezier3::new(
        Vec3::new(0.0, 0.0, 1.0),
        Vec3::new(1.0, 0.5, -0.5),
        Vec3::new(2.0, 0.5, 1.0),
        Vec3::new(3.0, 0.0, 1.0),
    );
    let clipped = clip_cubic_positive_z_vec(&persp_c, 0.25, 16).unwrap();
    assert!(clipped.len() >= 2);
    for seg in &clipped {
        assert!(seg.p0.z >= 0.25 && seg.p1.z >= 0.25 && seg.p2.z >= 0.25 && seg.p3.z >= 0.25);
    }

    // V-14 & DEF-W0-06: Verify Wang pre-chunking ACTUALLY triggers `chunks > 1` (wang_steps > 65536)
    // on BOTH cubic and quadratic Béziers, preserving contiguity and geometric error <= tol on every segment!
    let huge_c = CubicBezier3::new(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0e10, 0.0),
        Vec3::new(10.0, -1.0e10, 0.0),
        Vec3::new(10.0, 0.0, 0.0),
    );
    let n_wang = wang_steps_cubic(&huge_c, 0.25).unwrap();
    assert!(n_wang > (1u32 << 16), "expected Wang segments > 2^16, got {n_wang}");

    // Linear x(t) = 10*t lets us recover exact t_mid = 0.5 * (a.x + b.x) / 10.0 for every emitted segment!
    let tol = 0.25;
    let chunk_c = CubicBezier3::new(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(10.0 / 3.0, 6.0e8, 0.0),
        Vec3::new(20.0 / 3.0, -6.0e8, 0.0),
        Vec3::new(10.0, 0.0, 0.0),
    );
    let n_wang_chunk_c = wang_steps_cubic(&chunk_c, tol).unwrap();
    assert!(
        n_wang_chunk_c > (1u32 << 16),
        "DEF-W0-06: chunk_c must exceed 65536 Wang steps (got {n_wang_chunk_c})"
    );
    let mut seg_count = 0usize;
    let mut prev_end: Option<Vec3> = None;
    let mut max_cubic_err = 0.0f64;
    let emitted = flatten_cubic_f64(&chunk_c, tol, |a, b| {
        if let Some(pe) = prev_end {
            assert!((pe - a).length() <= 1e-6, "cubic polyline discontinuity: {:?} vs {:?}", pe, a);
        } else {
            assert!((a - chunk_c.p0).length() <= 1e-9);
        }
        prev_end = Some(b);
        let t_mid = (0.5 * (a.x + b.x) / 10.0).clamp(0.0, 1.0);
        let p_mid = chunk_c.evaluate(t_mid).unwrap();
        let ab = b - a;
        let len_sq = ab.length_sq();
        let proj = if len_sq > 0.0 {
            ((p_mid - a).dot(ab) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = (p_mid - (a + ab * proj)).length();
        if d > max_cubic_err {
            max_cubic_err = d;
        }
        seg_count += 1;
    })
    .unwrap();
    assert_eq!(emitted, seg_count);
    assert!(emitted > 1000);
    assert!((prev_end.unwrap() - chunk_c.p3).length() <= 1e-6);
    assert!(
        max_cubic_err <= tol + 1e-6,
        "Wang-chunked cubic flattening error {max_cubic_err} exceeded tol {tol}"
    );

    // Also trigger Wang pre-chunking (`chunks > 1`) on flatten_quad_f64!
    let chunk_q = QuadBezier3::new(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(5.0, 2.5e9, 0.0),
        Vec3::new(10.0, 0.0, 0.0),
    );
    let n_wang_chunk_q = wang_steps_quad(&chunk_q, tol).unwrap();
    assert!(
        n_wang_chunk_q > (1u32 << 16),
        "DEF-W0-06: chunk_q must exceed 65536 Wang steps (got {n_wang_chunk_q})"
    );
    let mut q_prev: Option<Vec3> = None;
    let mut max_quad_err = 0.0f64;
    let q_emitted = flatten_quad_f64(&chunk_q, tol, |a, b| {
        if let Some(pe) = q_prev {
            assert!((pe - a).length() <= 1e-6, "quad polyline discontinuity");
        }
        q_prev = Some(b);
        let t_mid = (0.5 * (a.x + b.x) / 10.0).clamp(0.0, 1.0);
        let p_mid = chunk_q.evaluate(t_mid).unwrap();
        let ab = b - a;
        let len_sq = ab.length_sq();
        let proj = if len_sq > 0.0 {
            ((p_mid - a).dot(ab) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = (p_mid - (a + ab * proj)).length();
        if d > max_quad_err {
            max_quad_err = d;
        }
    })
    .unwrap();
    assert!(q_emitted > 1000);
    assert!((q_prev.unwrap() - chunk_q.p2).length() <= 1e-6);
    assert!(
        max_quad_err <= tol + 1e-6,
        "Wang-chunked quad flattening error {max_quad_err} exceeded tol {tol}"
    );
}

#[test]
fn sdf_extruded_rounded_rect_superquadric_smin_ot_morph_and_copy() {
    // DEF-P4-02: Thin 3D pill half_extents_xy=[0.10, 0.02], corner_radius=0.02, half_depth_z=0.005, bevel_radius=0.002
    let d_in = sdf_extruded_rounded_rect_f64(
        Vec3::new(0.0, 0.015, 0.0),
        [0.10, 0.02],
        0.02,
        0.005,
        0.002,
    )
    .unwrap();
    assert!((d_in - (-0.005)).abs() <= 1e-15, "expected -0.005, got {d_in}");

    let d_bnd = sdf_extruded_rounded_rect_f64(
        Vec3::new(0.0, 0.02, 0.0),
        [0.10, 0.02],
        0.02,
        0.005,
        0.002,
    )
    .unwrap();
    assert!(d_bnd.abs() <= 1e-15, "expected 0.0 at boundary, got {d_bnd}");

    // Deterministic invalid parameter rejection
    assert_eq!(
        sdf_extruded_rounded_rect_f64(Vec3::ZERO, [0.10, 0.02], 0.03, 0.005, 0.002),
        Err(VuxError::InvalidDimension)
    );
    assert_eq!(
        sdf_extruded_rounded_rect_f64(Vec3::ZERO, [0.10, 0.02], 0.02, 0.005, 0.006),
        Err(VuxError::InvalidDimension)
    );

    // Degenerate capsule a == b -> ||p - a|| - r (zero NaN)
    let d_cap = sdf_capsule_f64(
        Vec3::new(3.0, 4.0, 0.0),
        Vec3::ZERO,
        Vec3::ZERO,
        1.0,
    )
    .unwrap();
    assert!((d_cap - 4.0).abs() <= 1e-15);

    // V-05 Superquadric axis singularity (0, 0, 1) with eps=(1.5, 0.5) & huge p=3e10 with eps=0.2
    let (d_sq_ax, g_sq_ax) =
        sdf_superquadric_f64(Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 1.0, 1.0), 1.5, 0.5).unwrap();
    assert!(d_sq_ax.abs() <= 1e-11);
    assert!((g_sq_ax - Vec3::Z).length() <= 1e-11, "axis grad {g_sq_ax:?}");

    let (d_sq_huge, g_sq_huge) = sdf_superquadric_f64(
        Vec3::new(3.0e10, 0.0, 0.0),
        Vec3::new(1.0, 1.0, 1.0),
        0.2,
        0.2,
    )
    .unwrap();
    assert!(d_sq_huge.is_finite() && g_sq_huge.is_finite());

    // V-07 Guarded smin (+Inf, +Inf, 0.5) & NaN rejection & 1-Lipschitz check
    assert_eq!(smin_quad_f64(f64::INFINITY, f64::INFINITY, 0.5), Ok(f64::INFINITY));
    assert_eq!(smin_cubic_f64(f64::INFINITY, 2.0, 0.5), Ok(2.0));
    assert_eq!(smin_quad_f64(f64::NAN, 1.0, 0.5), Err(VuxError::NonFiniteInput));
    assert_eq!(smin_cubic_f64(1.0, 2.0, f64::INFINITY), Err(VuxError::NonFiniteInput));

    // V-07 OT centroid-aligned morph on disjoint balls |x+2|-1 -> |x-2|-1 at alpha = 0.5
    let f0 = |p: Vec3| sdf_sphere(p - Vec3::new(-2.0, 0.0, 0.0), 1.0);
    let f1 = |p: Vec3| sdf_sphere(p - Vec3::new(2.0, 0.0, 0.0), 1.0);
    for &x in &[-2.0, -1.0, 0.0, 1.0, 2.0] {
        let m = ot_centroid_morph_sdf(
            Vec3::new(x, 0.0, 0.0),
            Vec3::new(-2.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            0.5,
            f0,
            f1,
        )
        .unwrap();
        let expected = x.abs() - 1.0;
        assert!((m - expected).abs() <= 1e-15, "OT morph mismatch at x={x}: {m} vs {expected}");
    }

    // 6-tap O(h^2) central-difference normal & actual medial-axis fallback (||grad|| == 0)
    let n_sph = sdf_normal(Vec3::new(3.0, 4.0, 0.0), 1.0e-5, Vec3::Z, |p| sdf_sphere(p, 5.0)).unwrap();
    assert!((n_sph - Vec3::new(0.6, 0.8, 0.0)).length() <= 1.0e-10);
    assert_eq!(regularized_normal(Vec3::ZERO, Vec3::Z), Vec3::Z);
    // Invoke sdf_normal directly AT actual medial axes (sphere center, box center, pill center)
    let fb = Vec3::new(0.0, 1.0, 0.0);
    assert_eq!(sdf_normal(Vec3::ZERO, 1.0e-5, fb, |p| sdf_sphere(p, 5.0)).unwrap(), fb);
    assert_eq!(
        sdf_normal(Vec3::ZERO, 1.0e-5, fb, |p| sdf_rounded_box(p, Vec3::new(2.0, 2.0, 2.0), 0.5)).unwrap(),
        fb
    );
    assert_eq!(
        sdf_normal(Vec3::ZERO, 1.0e-5, fb, |p| sdf_extruded_rounded_rect(p, [0.10, 0.02], 0.02, 0.005, 0.002)).unwrap(),
        fb
    );

    // V-06 Screen-space gradient-normalized AA width == 1.0 px across all slopes
    for &slope in &[0.05, 1.0, 10.0, 3.864] {
        // f(x) = slope * x; transitions from alpha=1 at x = -0.5 to alpha=0 at x = +0.5
        assert!((screen_gradient_aa(-0.5 * slope, slope, 1.0) - 1.0).abs() <= 1e-15);
        assert!((screen_gradient_aa(0.0, slope, 1.0) - 0.5).abs() <= 1e-15);
        assert!((screen_gradient_aa(0.5 * slope, slope, 1.0) - 0.0).abs() <= 1e-15);
    }

    // Compile-time Copy enforcement on all scene primitive types (DEF-P3-06, DEF-P4-04)
    assert_copy::<GradientStop>();
    assert_copy::<ContourSeg2D>();
    assert_copy::<PaintStyle>();
    assert_copy::<MaterialStyle>();
    assert_copy::<PrimitiveGeom>();
    assert_copy::<RenderPrimitive>();
    assert_copy::<Camera3D>();
    assert_copy::<PositionedGlyph>();
    assert_copy::<GlyphRunSpan>();
}

#[test]
fn quad_bezier_sdf_and_winding_adversarial_v03() {
    // 1. 10^9-far cusp trap (NEW-01 / V-03): B(t) = (0, 20*t*(1-t)), max y = 5 at t = 0.5!
    let cusp = QuadBezierSdf2D::new(
        Vec2::new(0.0, 0.0),
        Vec2::new(0.0, 10.0),
        Vec2::new(0.0, 0.0),
    );
    let d_cusp = cusp.distance(Vec2::new(0.0, 1.0e9)).unwrap();
    assert!(
        (d_cusp - (1.0e9 - 5.0)).abs() <= 1e-6,
        "10^9-far cusp trap failed: got {d_cusp}"
    );

    // 2. 10^6-shifted Branch 1 curve
    let shift = Vec2::new(1.0e6, -1.0e6);
    let q_base = QuadBezierSdf2D::new(
        Vec2::new(0.0, 0.0),
        Vec2::new(1.0, 2.0),
        Vec2::new(2.0, 0.0),
    );
    let q_shift = QuadBezierSdf2D::new(
        q_base.p0 + shift,
        q_base.p1 + shift,
        q_base.p2 + shift,
    );
    let p_query = Vec2::new(1.0, 0.5);
    let d_base = q_base.distance(p_query).unwrap();
    let d_shift = q_shift.distance(p_query + shift).unwrap();
    assert!(
        (d_base - d_shift).abs() <= 1e-9,
        "10^6-shift cancellation: base={d_base}, shift={d_shift}"
    );

    // 3. 2,000 5-regime adversarial fuzz curves (normal, near-linear, cusp, 1e50 huge, 1e-50 tiny)
    let mut rng = XorShift64(20261127);
    for idx in 0..2_000 {
        let regime = idx % 5;
        let (p0, p1, p2, q) = match regime {
            0 => (
                Vec2::new(rng.next_range(-10.0, 10.0), rng.next_range(-10.0, 10.0)),
                Vec2::new(rng.next_range(-10.0, 10.0), rng.next_range(-10.0, 10.0)),
                Vec2::new(rng.next_range(-10.0, 10.0), rng.next_range(-10.0, 10.0)),
                Vec2::new(rng.next_range(-15.0, 15.0), rng.next_range(-15.0, 15.0)),
            ),
            1 => {
                // Near-linear
                let a = Vec2::new(rng.next_range(-5.0, 5.0), rng.next_range(-5.0, 5.0));
                let b = Vec2::new(rng.next_range(-5.0, 5.0), rng.next_range(-5.0, 5.0));
                let mid = (a + b) * 0.5 + Vec2::new(rng.next_range(-1e-6, 1e-6), rng.next_range(-1e-6, 1e-6));
                (a, mid, b, Vec2::new(rng.next_range(-8.0, 8.0), rng.next_range(-8.0, 8.0)))
            }
            2 => {
                // Cusp / foldback
                let a = Vec2::new(rng.next_range(-5.0, 5.0), rng.next_range(-5.0, 5.0));
                let b = Vec2::new(rng.next_range(-5.0, 5.0), rng.next_range(-5.0, 5.0));
                (a, b, a, Vec2::new(rng.next_range(-10.0, 10.0), rng.next_range(-10.0, 10.0)))
            }
            3 => {
                // 1e50 huge scale
                let s = 1.0e50;
                (
                    Vec2::new(rng.next_range(-1.0, 1.0) * s, rng.next_range(-1.0, 1.0) * s),
                    Vec2::new(rng.next_range(-1.0, 1.0) * s, rng.next_range(-1.0, 1.0) * s),
                    Vec2::new(rng.next_range(-1.0, 1.0) * s, rng.next_range(-1.0, 1.0) * s),
                    Vec2::new(rng.next_range(-2.0, 2.0) * s, rng.next_range(-2.0, 2.0) * s),
                )
            }
            _ => {
                // 1e-50 tiny scale
                let s = 1.0e-50;
                (
                    Vec2::new(rng.next_range(-1.0, 1.0) * s, rng.next_range(-1.0, 1.0) * s),
                    Vec2::new(rng.next_range(-1.0, 1.0) * s, rng.next_range(-1.0, 1.0) * s),
                    Vec2::new(rng.next_range(-1.0, 1.0) * s, rng.next_range(-1.0, 1.0) * s),
                    Vec2::new(rng.next_range(-2.0, 2.0) * s, rng.next_range(-2.0, 2.0) * s),
                )
            }
        };
        let d = sdf_quad_bezier_2d_f64(q, p0, p1, p2).unwrap();
        assert!(d.is_finite() && d >= 0.0, "non-finite/neg dist at regime {regime}");
        // Two-sided dense sampling bound (K = 128):
        //   min_sample_d - max_speed / (2 * K) <= d <= min_sample_d
        // Defeats both overestimates AND constant-zero theatrical stubs!
        const K: usize = 128;
        let max_leg = (p1 - p0).length().max((p2 - p1).length());
        let sample_half_step = max_leg / (K as f64); // 0.5 * (1/K) * (2 * max_leg)
        let mut min_sample_d = f64::INFINITY;
        for k in 0..=K {
            let t = (k as f64) / (K as f64);
            let u = 1.0 - t;
            let pt = p0 * (u * u) + p1 * (2.0 * u * t) + p2 * (t * t);
            let sample_d = (pt - q).length();
            if sample_d < min_sample_d {
                min_sample_d = sample_d;
            }
        }
        assert!(
            d <= min_sample_d * (1.0 + 1e-12) + 1e-15 * min_sample_d.max(1e-60),
            "SDF {d:e} > min sampled {min_sample_d:e} on regime {regime}"
        );
        let lower_bound = (min_sample_d - sample_half_step * (1.0 + 1e-9)).max(0.0);
        assert!(
            d + 1e-12 * min_sample_d.max(1e-60) >= lower_bound,
            "SDF {d:e} < lower bound {lower_bound:e} (min_sample={min_sample_d:e}) on regime {regime}"
        );
    }

    // 4. V-tip & inverted V-tip half-open winding == 0 (zero streaks!)
    let w_vtip = winding_line_2d_f64(Vec2::new(0.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0)).unwrap()
        + winding_line_2d_f64(Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(2.0, 1.0)).unwrap();
    assert_eq!(w_vtip, 0);

    let w_inv_vtip = winding_line_2d_f64(Vec2::new(0.0, 1.0), Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0)).unwrap()
        + winding_line_2d_f64(Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.0), Vec2::new(2.0, 0.0)).unwrap();
    assert_eq!(w_inv_vtip, 0);

    // 5. NEW-02 / V-03 endpoint overshoot trap: P0=(0,0), P1=(5,0.9437), P2=(10,9.437) at nextafter(9.437, 0)
    let py_just_below = f64::from_bits(9.437_f64.to_bits() - 1);
    let w_trap = winding_quad_bezier_2d_f64(
        Vec2::new(0.0, py_just_below),
        Vec2::new(0.0, 0.0),
        Vec2::new(5.0, 0.9437),
        Vec2::new(10.0, 9.437),
    )
    .unwrap();
    assert_eq!(w_trap, 1, "endpoint overshoot trap must return winding +1");
}

#[test]
fn vec_matrices_aabb_plane_error_display_and_quantize_all_geoms() {
    // Mat3 axis-angle rotation & exact inverse + singular rejection
    let rot = Mat3::from_axis_angle(Vec3::new(1.0, 2.0, 3.0), 0.75).unwrap();
    let rot_inv = rot.try_inverse().unwrap();
    let prod3 = rot.mul_mat(&rot_inv);
    for (r, row) in prod3.m.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            let expected = if r == c { 1.0 } else { 0.0 };
            assert!((val - expected).abs() <= 1e-14);
        }
    }
    let sing3 = Mat3::from_rows([[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [0.0, 0.0, 1.0]]);
    assert_eq!(sing3.try_inverse(), Err(VuxError::SingularTransform));

    // Transform3D look_at, perspective, inverse & singular rejection
    let view = Transform3D::look_at_rh(Vec3::new(0.0, 2.0, 5.0), Vec3::ZERO, Vec3::Y).unwrap();
    let view_inv = view.try_inverse().unwrap();
    let p_world = Vec3::new(1.5, -0.5, 2.0);
    let p_round = view_inv.transform_point(view.transform_point(p_world));
    assert!((p_round - p_world).length() <= 1e-13);

    let proj = Transform3D::perspective_rh(PI / 3.0, 16.0 / 9.0, 0.1, 100.0).unwrap();
    let proj_inv = proj.try_inverse().unwrap();
    let p_ndc = proj.transform_point(Vec3::new(0.2, -0.3, -2.0));
    assert!((proj_inv.transform_point(p_ndc) - Vec3::new(0.2, -0.3, -2.0)).length() <= 1e-12);
    assert_eq!(
        Transform3D::perspective_rh(PI / 3.0, 1.0, 10.0, 5.0),
        Err(VuxError::InvalidDimension)
    );
    assert_eq!(
        Transform3D::scaling(Vec3::new(1.0, 0.0, 1.0)).unwrap().try_inverse(),
        Err(VuxError::SingularTransform)
    );

    // Aabb3 & Plane3D
    let b1 = Aabb3::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)).unwrap();
    let b2 = Aabb3::new(Vec3::new(0.5, 0.5, 0.5), Vec3::new(2.0, 2.0, 2.0)).unwrap();
    assert!(b1.intersects(&b2));
    assert!(b1.contains_point(Vec3::ZERO));
    assert_eq!(b1.union(&b2).max, Vec3::new(2.0, 2.0, 2.0));
    assert_eq!(
        Aabb3::new(Vec3::new(2.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)),
        Err(VuxError::InvalidDimension)
    );
    let pl = Plane3D::new(Vec3::new(0.0, 0.0, 5.0), 2.0).unwrap();
    assert!((pl.signed_distance(Vec3::new(10.0, -3.0, 7.0)) - 5.0).abs() <= 1e-14);

    // VuxError Display formatting across variants
    let errs = [
        VuxError::NonFiniteInput,
        VuxError::OutOfDomainQ16,
        VuxError::DomainOverflow,
        VuxError::InvalidDimension,
        VuxError::InvalidKnotVector,
        VuxError::SingularTransform,
        VuxError::BufferTooSmall { required: 64, provided: 16 },
        VuxError::ResourceLimitExceeded { limit: 100, requested: 200 },
        VuxError::InvalidFormat,
        VuxError::UnsupportedFlags(0xFF00),
        VuxError::ChecksumMismatch,
        VuxError::CorruptStream,
        VuxError::CyclicReference,
        VuxError::MaxNestingExceeded { limit: 64 },
        VuxError::ParseFailure,
        VuxError::BackendDisabled,
    ];
    for e in errs {
        assert!(!format!("{e}").is_empty());
    }

    // quantize_primitive_to_q16 across ALL 14 PrimitiveGeom variants + OOB rejection
    let mat = MaterialStyle {
        fill: PaintStyle::Solid(OklchColor::new(0.6, 0.05, 1.0, 1.0)),
        stroke: PaintStyle::Solid(OklchColor::new(0.2, 0.0, 0.0, 1.0)),
        stroke_width: 0.05,
        bevel_radius: 0.01,
        sdf_feather: 0.01,
        clip_id: None,
        mask_id: None,
        opaque: true,
        zero_thickness_cull: false,
    };
    let geoms = [
        PrimitiveGeom::Line(Line3::new(Vec3::ZERO, Vec3::X)),
        PrimitiveGeom::QuadBezier(QuadBezier3::new(Vec3::ZERO, Vec3::Y, Vec3::X)),
        PrimitiveGeom::CubicBezier(CubicBezier3::new(Vec3::ZERO, Vec3::Y, Vec3::Z, Vec3::X)),
        PrimitiveGeom::RationalArc(RationalConicArc3::new(Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y, 1.0, 0.7, 1.0)),
        PrimitiveGeom::Superellipse(Superellipse3::new(Vec3::ZERO, Vec3::X, Vec3::Y, 1.0, 0.5, 1.0)),
        PrimitiveGeom::Sphere { center: Vec3::ZERO, radius: 1.0 },
        PrimitiveGeom::RoundedBox { center: Vec3::ZERO, half_extents: Vec3::new(1.0, 1.0, 1.0), radius: 0.2 },
        PrimitiveGeom::ExtrudedRoundedRect { center: Vec3::ZERO, half_extents_xy: [1.0, 0.5], corner_radius: 0.1, half_depth_z: 0.05, bevel_radius: 0.02 },
        PrimitiveGeom::ClosedContour2D { seg_offset: 0, seg_len: 4, z_center: 0.0, half_depth_z: 0.05, fill_rule_evenodd: false },
        PrimitiveGeom::Capsule { a: Vec3::ZERO, b: Vec3::X, radius: 0.25 },
        PrimitiveGeom::Torus { center: Vec3::ZERO, normal: Vec3::Z, major_r: 2.0, minor_r: 0.5 },
        PrimitiveGeom::Superquadric { center: Vec3::ZERO, semi_axes: Vec3::new(1.0, 1.0, 1.0), eps1: 1.0, eps2: 1.0, leaf_id: 7 },
        PrimitiveGeom::QuadPanel { corners: [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y], corner_radius: 0.1, thickness: 0.05 },
        PrimitiveGeom::ColorSlice2D { center: Vec3::ZERO, half_extents: Vec2::new(1.0, 1.0), hue_rad: 0.5 },
    ];
    for (idx, geom) in geoms.into_iter().enumerate() {
        let prim = RenderPrimitive {
            id: idx as u32,
            dom_node_id: idx as u32,
            geom,
            transform: Transform3D::IDENTITY,
            aabb: b1,
            material: mat,
            portal_id: 0,
        };
        let q = quantize_primitive_to_q16(&prim).unwrap();
        assert_eq!(q.id, idx as u16);
        assert!(q.material.is_opaque());
    }
    // Out-of-domain coordinate rejected by quantize_primitive_to_q16
    let oob_prim = RenderPrimitive {
        id: 99,
        dom_node_id: 99,
        geom: PrimitiveGeom::Sphere { center: Vec3::new(500.0, 0.0, 0.0), radius: 1.0 },
        transform: Transform3D::IDENTITY,
        aabb: b1,
        material: mat,
        portal_id: 0,
    };
    assert_eq!(quantize_primitive_to_q16(&oob_prim), Err(VuxError::OutOfDomainQ16));
}

#[test]
fn regression_def_w0_05_winding_quad_extreme_y_scaling() {
    // Unscaled discriminant b_y^2 - a_y*c_y previously underflowed at |y| ~ 1e-170
    // and overflowed at |y| ~ 1e170, returning wrong winding 0 instead of +1.
    let w_tiny = winding_quad_bezier_2d_f64(
        Vec2::new(2.0, 0.25e-170),
        Vec2::new(0.0, 0.0),
        Vec2::new(10.0, 0.0),
        Vec2::new(0.0, 1.0e-170),
    )
    .unwrap();
    assert_eq!(w_tiny, 1, "DEF-W0-05: 1e-170 quadratic winding must be +1");

    let w_huge = winding_quad_bezier_2d_f64(
        Vec2::new(2.0, 0.25e170),
        Vec2::new(0.0, 0.0),
        Vec2::new(10.0, 0.0),
        Vec2::new(0.0, 1.0e170),
    )
    .unwrap();
    assert_eq!(w_huge, 1, "DEF-W0-05: 1e170 quadratic winding must be +1");

    // Reversed orientation must yield -1 at both extremes.
    let w_tiny_rev = winding_quad_bezier_2d_f64(
        Vec2::new(2.0, 0.25e-170),
        Vec2::new(0.0, 1.0e-170),
        Vec2::new(10.0, 0.0),
        Vec2::new(0.0, 0.0),
    )
    .unwrap();
    assert_eq!(w_tiny_rev, -1);
    let w_huge_rev = winding_quad_bezier_2d_f64(
        Vec2::new(2.0, 0.25e170),
        Vec2::new(0.0, 1.0e170),
        Vec2::new(10.0, 0.0),
        Vec2::new(0.0, 0.0),
    )
    .unwrap();
    assert_eq!(w_huge_rev, -1);
}

#[test]
fn regression_def_w0_09_quantize_stroke_width_out_of_domain() {
    let b1 = Aabb3::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0)).unwrap();
    let make_prim = |stroke_width: f64| RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::Sphere { center: Vec3::ZERO, radius: 1.0 },
        transform: Transform3D::IDENTITY,
        aabb: b1,
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.5, 0.0, 0.0, 1.0)),
            stroke: PaintStyle::Solid(OklchColor::new(0.5, 0.0, 0.0, 1.0)),
            stroke_width,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    };
    let ok128 = quantize_primitive_to_q16(&make_prim(128.0)).unwrap();
    assert_eq!(ok128.material.stroke_width_q16, Q16(Q16_DOMAIN_MAX_RAW));
    assert_eq!(
        quantize_primitive_to_q16(&make_prim(129.0)),
        Err(VuxError::OutOfDomainQ16),
        "DEF-W0-09: stroke_width > 128.0 must return Err(OutOfDomainQ16), never silently collapse to 1.0"
    );
    assert_eq!(
        quantize_primitive_to_q16(&make_prim(128.0001)),
        Err(VuxError::OutOfDomainQ16)
    );
}

#[test]
fn regression_def_w0_10_superquadric_tiny_axis_and_origin_spike() {
    // Counterexample 1: tiny semi-axis a.x = 1e-200 previously underflowed a.x*a.x -> grad.x = +Inf.
    let (d_tiny, g_tiny) = sdf_superquadric(
        Vec3::new(1.0e-200, 0.0, 0.0),
        Vec3::new(1.0e-200, 1.0, 1.0),
        1.0,
        1.0,
    )
    .unwrap();
    assert!(d_tiny.is_finite() && d_tiny.abs() <= 1e-200, "tiny axis d={d_tiny:e}");
    assert!(g_tiny.is_finite(), "tiny axis grad non-finite: {g_tiny:?}");
    assert!(
        ((g_tiny.x / 1.0e200) - 1.0).abs() <= 1e-12,
        "expected grad.x ~= 1e200, got {:e}",
        g_tiny.x
    );

    // Counterexample 2: exact origin previously spiked to -1e12 instead of -min(a.x, a.y, a.z).
    let (d_orig, g_orig) =
        sdf_superquadric(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0), 1.0, 1.0).unwrap();
    assert_eq!(d_orig, -1.0, "DEF-W0-10: unit sphere superquadric at origin must be -1.0");
    assert_eq!(g_orig, Vec3::ZERO);

    let (d_orig_aniso, _) =
        sdf_superquadric(Vec3::ZERO, Vec3::new(3.0, 0.5, 2.0), 0.4, 1.2).unwrap();
    assert_eq!(d_orig_aniso, -0.5);

    // Near-origin interior point must also stay bounded by >= -min(a.x, a.y, a.z) (no -1e12 spike).
    let (d_near, g_near) =
        sdf_superquadric(Vec3::new(1.0e-15, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0), 1.0, 1.0).unwrap();
    assert!(d_near.is_finite() && g_near.is_finite());
    assert!(
        (-1.0..-0.999_999).contains(&d_near),
        "near-origin spike d={d_near:e}"
    );
}

#[test]
fn regression_def_w0_12_capsule_short_far_normal_o_h2_and_mat3_scale_invariant() {
    // 1. sdf_capsule short segment far from query point: p=(1e14,0,0), a=0, b=(1e-2,0,0), r=0.
    let d_far = sdf_capsule(
        Vec3::new(1.0e14, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::new(1.0e-2, 0.0, 0.0),
        0.0,
    )
    .unwrap();
    let exact_far = (Vec3::new(1.0e14, 0.0, 0.0) - Vec3::new(1.0e-2, 0.0, 0.0)).length();
    assert_eq!(
        d_far, exact_far,
        "DEF-W0-12: short-far capsule erred by {:e}",
        (d_far - exact_far).abs()
    );
    // Also verify perpendicular far point projecting to interior midpoint h = 0.5.
    let d_perp = sdf_capsule(
        Vec3::new(0.005, 1.0e8, 0.0),
        Vec3::ZERO,
        Vec3::new(0.01, 0.0, 0.0),
        0.0,
    )
    .unwrap();
    assert!((d_perp - 1.0e8).abs() <= 1e-7);

    // 2. sdf_normal true O(h^2) on mixed-partial fields (e.g., f(x,y,z) = y*z at (0,1,0)).
    let n_yz = sdf_normal(Vec3::new(0.0, 1.0, 0.0), 1.0e-3, Vec3::X, |p| Ok(p.y * p.z)).unwrap();
    assert!(
        (n_yz - Vec3::Z).length() <= 1e-14,
        "DEF-W0-12: 6-tap central difference must be exact on quadratic y*z, got {n_yz:?}"
    );
    // Verify genuine O(h^2) error ratio (~100x per 10x h reduction) on cubic + mixed-partial field.
    let f_cubic = |p: Vec3| Ok(p.x * p.y + p.y * p.z + p.x * p.x * p.x + 0.5 * p.z * p.z * p.z);
    let pt = Vec3::new(0.4, 0.7, -0.3);
    let exact_g = Vec3::new(pt.y + 3.0 * pt.x * pt.x, pt.x + pt.z, pt.y + 1.5 * pt.z * pt.z)
        .try_normalize()
        .unwrap();
    let e_1e2 = (sdf_normal(pt, 1.0e-2, Vec3::Z, f_cubic).unwrap() - exact_g).length();
    let e_1e3 = (sdf_normal(pt, 1.0e-3, Vec3::Z, f_cubic).unwrap() - exact_g).length();
    let ratio = e_1e2 / e_1e3;
    assert!(
        (95.0..=105.0).contains(&ratio),
        "DEF-W0-12: sdf_normal empirical convergence ratio {ratio} not O(h^2) (~100)"
    );

    // 3. Mat3::try_inverse scale-invariant threshold accepts 1e-6*I, 1e-100*I, 1e100*I
    // while still rejecting singular and severely ill-conditioned matrices.
    for &s in &[1.0e-6, 1.0e-100, 1.0e100] {
        let m = Mat3::from_rows([[s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]]);
        let inv = m.try_inverse().expect("well-conditioned scaled Mat3 must invert");
        let prod = m.mul_mat(&inv);
        for (r, row) in prod.m.iter().enumerate() {
            for (c, &val) in row.iter().enumerate() {
                let exp = if r == c { 1.0 } else { 0.0 };
                assert!((val - exp).abs() <= 1e-14);
            }
        }
    }
    let ill = Mat3::from_rows([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0e-16]]);
    assert_eq!(ill.try_inverse(), Err(VuxError::SingularTransform));
}
