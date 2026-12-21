//! Whole-Repo Adversarial Pass — Wave A (`vux-math`) Regressions & Systemic Property Tests.
//!
//! Defects locked:
//! - ADV2-09: `Transform3D::{try_inverse, perspective_rh, look_at_rh}` returning `Ok` with `NaN`/`Inf`
//! - ADV2-10: `Vec2::max_abs` / `Vec3::max_abs` / `Vec3::length` swallowing lane-0 `NaN`
//! - ADV2-11: `quantize_primitive_to_q16` swallowing `corner_radius` NaN/Inf/OOB, unchecked `bevel_radius`, silent `id`/`dom_node_id` truncation
//! - ADV2-12: `wang_steps_quad` / `wang_steps_cubic` overflow producing `Ok(0)` or spurious `Ok(u32::MAX)`
//! - ADV2-13: `sdf_superquadric` returning `Ok((NaN, Vec3(NaN, ...)))` on extreme semi-axes / exponents
//! - ADV2-14: `winding_quad_bezier_2d_f64` skipping vertical-extremum split on `a_y` overflow
//! + Systemic coverage: `trace_streamline_rk4`, `sdf_union/intersect/subtract`, `linear_to_srgb_channel` / `srgb_to_linear_channel`.

use vux_math::{
    Aabb3D, CubicBezier3, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, QuadBezier3,
    RenderPrimitive, Transform3D, Vec2, Vec3, VectorField3D, VuxError, linear_to_srgb_channel,
    quantize_primitive_to_q16, sdf_intersect, sdf_subtract, sdf_superquadric, sdf_union,
    srgb_to_linear_channel, trace_streamline_rk4, wang_steps_cubic, wang_steps_quad,
    winding_quad_bezier_2d_f64,
};

#[test]
fn adv2_09_transform3d_never_returns_non_finite_ok() {
    // perspective_rh with tiny fov_y_rad -> f = 1/tan(0.5e-310) = +Inf
    let p_fov = Transform3D::perspective_rh(1.0e-310, 1.0, 0.1, 100.0);
    if let Ok(m) = p_fov {
        assert!(m.is_finite(), "perspective_rh returned non-finite Ok: {m:?}");
    }
    assert!(p_fov.is_err(), "perspective_rh(1e-310) must fail cleanly");

    // perspective_rh with huge z_near/z_far -> 2*z_far*z_near overflows before * inv_nf!
    let p_depth = Transform3D::perspective_rh(1.0, 1.0, 1.0e200, 2.0e200);
    let m_depth = p_depth.expect("perspective_rh(1.0, 1.0, 1e200, 2e200) must stay finite");
    assert!(
        m_depth.is_finite(),
        "perspective_rh(1e200, 2e200) overflowed m[2][3]: {m_depth:?}"
    );
    assert!(
        (m_depth.m[2][3] - (-4.0e200)).abs() / 4.0e200 < 1.0e-12,
        "expected m[2][3] == -4e200, got {}",
        m_depth.m[2][3]
    );

    // perspective_rh with huge aspect or tiny aspect overflowing f/aspect
    let p_asp = Transform3D::perspective_rh(1.0, 1.0e-310, 0.1, 100.0);
    assert!(
        p_asp.is_err(),
        "perspective_rh with f/aspect overflow must return Err, got {p_asp:?}"
    );

    // look_at_rh with extreme eye causing -s.dot(eye) overflow
    let l_huge = Transform3D::look_at_rh(
        Vec3::new(1.5e308, 1.5e308, 1.5e308),
        Vec3::new(1.5e308, 1.5e308, 1.5e308 - 1.0),
        Vec3::Y,
    );
    if let Ok(m) = l_huge {
        assert!(m.is_finite(), "look_at_rh returned non-finite Ok: {m:?}");
    }
    assert!(
        l_huge.is_err(),
        "look_at_rh with overflowing dot(eye) must return Err"
    );

    // try_inverse on extreme scaling matrix & ill-conditioned matrix must never return NaN/Inf
    let tiny_scale = Transform3D::scaling(Vec3::new(1.0e-310, 1.0e-310, 1.0e-310)).unwrap();
    let inv_tiny = tiny_scale.try_inverse();
    assert!(
        inv_tiny.is_err(),
        "1e-310 scaling inverse overflows and must be Err, got {inv_tiny:?}"
    );

    // Matrix whose Gauss-Jordan elimination overflows intermediate entries
    let extreme_mat = Transform3D::from_rows([
        [1.0e-14, 1.0e300, 0.0, 0.0],
        [0.0, 1.0e-14, 1.0e300, 0.0],
        [0.0, 0.0, 1.0e-14, 1.0e300],
        [0.0, 0.0, 0.0, 1.0e-14],
    ]);
    if let Ok(inv) = extreme_mat.try_inverse() {
        assert!(inv.is_finite(), "try_inverse returned non-finite Ok: {inv:?}");
    }
}

#[test]
fn adv2_10_vec_max_abs_and_length_propagate_nan_symmetrically() {
    assert!(
        Vec2::new(f64::NAN, 1.0).max_abs().is_nan(),
        "Vec2::max_abs swallowed lane-0 NaN"
    );
    assert!(
        Vec2::new(1.0, f64::NAN).max_abs().is_nan(),
        "Vec2::max_abs swallowed lane-1 NaN"
    );
    assert!(
        Vec3::new(f64::NAN, 1.0, 2.0).max_abs().is_nan(),
        "Vec3::max_abs swallowed lane-0 NaN"
    );
    assert!(
        Vec3::new(1.0, f64::NAN, 2.0).max_abs().is_nan(),
        "Vec3::max_abs swallowed lane-1 NaN"
    );
    assert!(
        Vec3::new(1.0, 2.0, f64::NAN).max_abs().is_nan(),
        "Vec3::max_abs swallowed lane-2 NaN"
    );
    assert!(
        Vec3::new(f64::NAN, 3.0, 4.0).length().is_nan(),
        "Vec3::length swallowed lane-0 NaN"
    );
    // IEEE-754 hypot convention: any infinite lane dominates NaN in length -> +Inf
    assert_eq!(Vec3::new(f64::INFINITY, f64::NAN, 0.0).length(), f64::INFINITY);
    assert_eq!(Vec3::new(f64::NAN, f64::NEG_INFINITY, 0.0).length(), f64::INFINITY);
}

#[test]
fn adv2_11_quantize_primitive_rejects_bad_radii_and_id_truncation() {
    let base_mat = MaterialStyle {
        fill: PaintStyle::Solid(OklchColor::new(0.5, 0.0, 0.0, 1.0)),
        stroke: PaintStyle::Solid(OklchColor::new(0.2, 0.0, 0.0, 1.0)),
        stroke_width: 0.05,
        bevel_radius: 0.0,
        sdf_feather: 0.0,
        clip_id: None,
        mask_id: None,
        opaque: true,
        zero_thickness_cull: false,
    };
    let make_rect = |corner_radius: f64, bevel_radius: f64, id: u32, dom_id: u32| RenderPrimitive {
        id,
        dom_node_id: dom_id,
        geom: PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::ZERO,
            half_extents_xy: [2.0, 1.0],
            corner_radius,
            half_depth_z: 0.5,
            bevel_radius,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-2.0, -1.0, -0.5), Vec3::new(2.0, 1.0, 0.5)).unwrap(),
        material: base_mat,
        portal_id: 0,
    };

    // NaN / +Inf / OOB corner_radius must NEVER be masked by `.min(half_depth_z)`
    assert_eq!(
        quantize_primitive_to_q16(&make_rect(f64::NAN, 0.0, 1, 1)),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(
        quantize_primitive_to_q16(&make_rect(f64::INFINITY, 0.0, 1, 1)),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(
        quantize_primitive_to_q16(&make_rect(500.0, 0.0, 1, 1)),
        Err(VuxError::OutOfDomainQ16)
    );

    // Non-finite bevel_radius must be rejected
    assert_eq!(
        quantize_primitive_to_q16(&make_rect(0.1, f64::NAN, 1, 1)),
        Err(VuxError::NonFiniteInput)
    );

    // ID / dom_node_id > u16::MAX must be rejected rather than silently truncated mod 65536
    assert_eq!(
        quantize_primitive_to_q16(&make_rect(0.1, 0.0, 70_000, 1)),
        Err(VuxError::OutOfDomainQ16)
    );
    assert_eq!(
        quantize_primitive_to_q16(&make_rect(0.1, 0.0, 1, 70_000)),
        Err(VuxError::OutOfDomainQ16)
    );
}

#[test]
fn adv2_12_wang_steps_extreme_coordinates_never_return_zero_or_spurious_max() {
    // Constant degenerate curve at 1e308 has zero curvature -> exact 1 segment, NOT u32::MAX!
    let p = Vec3::new(1.0e308, 1.0e308, 1.0e308);
    let q_const = QuadBezier3::new(p, p, p);
    assert_eq!(
        wang_steps_quad(&q_const, 1.0),
        Ok(1),
        "constant quad at 1e308 must have 0 curvature -> 1 segment"
    );

    let c_const = CubicBezier3::new(p, p, p, p);
    assert_eq!(
        wang_steps_cubic(&c_const, 1.0),
        Ok(1),
        "constant cubic at 1e308 must have 0 curvature -> 1 segment"
    );

    // Huge opposing endpoints with huge tol: must NEVER produce NaN -> Ok(0)!
    let q_huge = QuadBezier3::new(
        Vec3::new(1.0e308, 0.0, 0.0),
        Vec3::new(-1.0e308, 0.0, 0.0),
        Vec3::new(1.0e308, 0.0, 0.0),
    );
    let n_q = wang_steps_quad(&q_huge, 1.0e308);
    assert!(
        matches!(n_q, Ok(n) if n >= 1) || matches!(n_q, Err(VuxError::DomainOverflow)),
        "wang_steps_quad must never return Ok(0): got {n_q:?}"
    );
    // Exact mathematical value: d2 = 4e308, mag/(4*tol) = 1.0 -> sqrt(1.0) = 1!
    assert_eq!(n_q, Ok(1));

    let c_huge = CubicBezier3::new(
        Vec3::new(1.0e308, 0.0, 0.0),
        Vec3::new(-1.0e308, 0.0, 0.0),
        Vec3::new(1.0e308, 0.0, 0.0),
        Vec3::new(-1.0e308, 0.0, 0.0),
    );
    let n_c = wang_steps_cubic(&c_huge, 1.0e308);
    assert!(
        matches!(n_c, Ok(n) if n >= 1) || matches!(n_c, Err(VuxError::DomainOverflow)),
        "wang_steps_cubic must never return Ok(0): got {n_c:?}"
    );
}

#[test]
fn adv2_13_sdf_superquadric_never_returns_nan_or_inf_ok() {
    // Subnormal semi-axis causing p.x / a.x = +Inf
    let r1 = sdf_superquadric(
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(1.0e-310, 1.0, 1.0),
        1.0,
        1.0,
    );
    if let Ok((d, g)) = r1 {
        assert!(d.is_finite() && g.is_finite(), "non-finite Ok: ({d}, {g:?})");
    }
    assert!(r1.is_err(), "overflowing p.x/a.x must return Err");

    // Extreme eps2 = 1e308 -> q2 underflows to 0 -> 1/q2 = +Inf
    let r2 = sdf_superquadric(
        Vec3::new(0.5, 0.5, 0.5),
        Vec3::new(1.0, 1.0, 1.0),
        1.0,
        1.0e308,
    );
    if let Ok((d, g)) = r2 {
        assert!(d.is_finite() && g.is_finite(), "non-finite Ok: ({d}, {g:?})");
    }
    assert!(r2.is_err(), "extreme eps2=1e308 must return Err");

    // Tiny eps1 = 1e-310 -> q1 = +Inf
    let r3 = sdf_superquadric(
        Vec3::new(0.5, 0.5, 0.5),
        Vec3::new(1.0, 1.0, 1.0),
        1.0e-310,
        1.0,
    );
    if let Ok((d, g)) = r3 {
        assert!(d.is_finite() && g.is_finite(), "non-finite Ok: ({d}, {g:?})");
    }
    assert!(r3.is_err(), "tiny eps1=1e-310 must return Err");
}

#[test]
fn adv2_14_winding_quad_bezier_extreme_y_splits_at_extremum() {
    // Parabolic arch opening downward with y_min/y_max at +-1e308:
    // p0=(0, -1e308), p1=(10, +1e308), p2=(0, -1e308) -> a_y = (-2e308) - (2e308) overflows to -Inf!
    // Vertical extremum is at t = 0.5 where y(0.5) = 0.0, x(0.5) = 5.0.
    // Query point p = (-1.0, -5.0e307): strictly to the LEFT of the arch, crossing the
    // rising branch (p0->peak, winding +1) and falling branch (peak->p2, winding -1) -> net 0;
    // Query point p = (2.5, -5.0e307): between the rising branch (x < 2.5? Wait: at t where y=-5e307:
    // y(t) = (1-t)^2*(-1e308) + 2t(1-t)*(1e308) + t^2*(-1e308) = (-1 + 4t - 4t^2)*1e308.
    // Setting y(t) = -0.5e308 => 4t(1-t) = 0.5 => t = 0.5 +- sqrt(0.125) = {0.14645, 0.85355}.
    // Wait: make x asymmetric so rising branch is at x=0 and falling branch is at x=10!
    // p0 = (0, -1e308), p1 = (5, +1e308), p2 = (10, -1e308):
    // x(t) = 10*t -> rising branch crosses at x = 1.4645 (+1), falling branch crosses at x = 8.5355 (-1).
    // Query p = (5.0, -0.5e308) lies strictly INSIDE the arch -> ONLY falling branch is to the right -> winding == -1!
    let p0 = Vec2::new(0.0, -1.0e308);
    let p1 = Vec2::new(5.0, 1.0e308);
    let p2 = Vec2::new(10.0, -1.0e308);
    let w = winding_quad_bezier_2d_f64(Vec2::new(5.0, -0.5e308), p0, p1, p2).unwrap();
    assert_eq!(
        w, -1,
        "extreme-y quadratic arch must split at vertical extremum and yield winding -1"
    );
}

struct SwirlField;
impl VectorField3D for SwirlField {
    fn evaluate(&self, p: Vec3) -> Result<Vec3, VuxError> {
        Ok(Vec3::new(-p.y, p.x, 0.25))
    }
}

#[test]
fn systemic_coverage_streamline_csg_and_srgb_channels() {
    // trace_streamline_rk4 helical swirl conservation
    let segs = trace_streamline_rk4(&SwirlField, Vec3::new(1.0, 0.0, 0.0), 0.2, 1.0e-4, 32).unwrap();
    assert_eq!(segs.len(), 32);
    for w in segs.windows(2) {
        assert!((w[0].p3 - w[1].p0).length() < 1.0e-12);
    }
    let end = segs.last().unwrap().p3;
    let r = Vec2::new(end.x, end.y).length();
    assert!((r - 1.0).abs() < 1.0e-3, "radius drift {r}");
    assert!(end.z > 0.0, "expected positive z progress along swirl, got {}", end.z);

    // CSG exact boolean primitives
    assert_eq!(sdf_union(-2.0, 3.0), -2.0);
    assert_eq!(sdf_intersect(-2.0, 3.0), 3.0);
    assert_eq!(sdf_subtract(-2.0, -5.0), 5.0);
    assert_eq!(sdf_subtract(1.0, 0.5), 1.0);

    // sRGB <-> Linear round-trip across linear toe and power segment
    for i in 0..=100 {
        let s = (i as f64) / 100.0;
        let lin = srgb_to_linear_channel(s);
        let back = linear_to_srgb_channel(lin);
        assert!(
            (back - s).abs() < 1.0e-9,
            "sRGB round-trip drift at {s}: got {back}"
        );
    }
}
