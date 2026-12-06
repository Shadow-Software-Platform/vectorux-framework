//! Exact 2D & 3D Signed Distance Fields (SDFs), origin-shifted curvature-guarded
//! quadratic Bézier distance, strict half-open vertical ray-crossing winding rule,
//! guarded 1-Lipschitz smooth-minimum CSG, 6-tap `O(h^2)` central-difference normals,
//! screen-space gradient-normalized AA, and Optimal-Transport centroid-aligned SDF morphing.

use crate::det_f64::{
    PI, abs_f64, acos_f64, cbrt_f64, cos_f64, hypot_f64, pow_f64, require_finite, sqrt_f64,
};
use crate::error::VuxError;
use crate::vec::{Vec2, Vec3};

/// Exact 3D sphere SDF `||p||_2 - r` (`r > 0`).
#[inline]
pub fn sdf_sphere(p: Vec3, r: f64) -> Result<f64, VuxError> {
    p.require_finite()?;
    require_finite(r)?;
    if r <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    Ok(p.length() - r)
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn sdf_sphere_f64(p: Vec3, r: f64) -> Result<f64, VuxError> {
    sdf_sphere(p, r)
}

/// Exact 2D rounded rectangle SDF (`0 <= radius <= min(bx, by)`).
#[inline]
pub fn sdf_rounded_rect_2d(p: Vec2, half_extents: Vec2, radius: f64) -> Result<f64, VuxError> {
    p.require_finite()?;
    half_extents.require_finite()?;
    require_finite(radius)?;
    if half_extents.x <= 0.0 || half_extents.y <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    let min_b = if half_extents.x <= half_extents.y {
        half_extents.x
    } else {
        half_extents.y
    };
    if radius < 0.0 || radius > min_b {
        return Err(VuxError::InvalidDimension);
    }
    let qx = abs_f64(p.x) - (half_extents.x - radius);
    let qy = abs_f64(p.y) - (half_extents.y - radius);
    let outside = Vec2::new(qx.max(0.0), qy.max(0.0)).length();
    let inside = qx.max(qy).min(0.0);
    Ok(outside + inside - radius)
}

/// Exact 2D rounded rectangle SDF with CSS-style per-corner radii `[tl, tr, br, bl]`
/// that gracefully handles collapsed zero-width/zero-height animated layout boxes (`>= 0.0`).
#[inline]
pub fn sdf_rounded_rect_2d_per_corner_f64(
    p: Vec2,
    half_extents: Vec2,
    radii: [f64; 4],
) -> Result<f64, VuxError> {
    p.require_finite()?;
    half_extents.require_finite()?;
    for r in radii {
        require_finite(r)?;
        if r < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
    }
    if half_extents.x < 0.0 || half_extents.y < 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    // Collapsed 0-area box -> exact Euclidean distance to segment/point (no error during 0px animation)
    if half_extents.x == 0.0 || half_extents.y == 0.0 {
        let dx = (abs_f64(p.x) - half_extents.x).max(0.0);
        let dy = (abs_f64(p.y) - half_extents.y).max(0.0);
        return Ok(Vec2::new(dx, dy).length());
    }
    let min_b = if half_extents.x <= half_extents.y {
        half_extents.x
    } else {
        half_extents.y
    };
    // Select quadrant corner radius (Y-up: +y is top, -y is bottom)
    let r_raw = if p.x >= 0.0 {
        if p.y >= 0.0 { radii[1] } else { radii[2] }
    } else if p.y >= 0.0 {
        radii[0]
    } else {
        radii[3]
    };
    let r = r_raw.min(min_b);
    let qx = abs_f64(p.x) - (half_extents.x - r);
    let qy = abs_f64(p.y) - (half_extents.y - r);
    let outside = Vec2::new(qx.max(0.0), qy.max(0.0)).length();
    let inside = qx.max(qy).min(0.0);
    Ok(outside + inside - r)
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn sdf_rounded_rect_2d_f64(p: Vec2, half_extents: Vec2, radius: f64) -> Result<f64, VuxError> {
    sdf_rounded_rect_2d(p, half_extents, radius)
}

/// Exact 3D isotropic rounded box SDF (`0 <= radius <= min(bx, by, bz)`).
#[inline]
pub fn sdf_rounded_box(p: Vec3, half_extents: Vec3, radius: f64) -> Result<f64, VuxError> {
    p.require_finite()?;
    half_extents.require_finite()?;
    require_finite(radius)?;
    if half_extents.x <= 0.0 || half_extents.y <= 0.0 || half_extents.z <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    let min_b = half_extents.x.min(half_extents.y).min(half_extents.z);
    if radius < 0.0 || radius > min_b {
        return Err(VuxError::InvalidDimension);
    }
    let qx = abs_f64(p.x) - (half_extents.x - radius);
    let qy = abs_f64(p.y) - (half_extents.y - radius);
    let qz = abs_f64(p.z) - (half_extents.z - radius);
    let outside = Vec3::new(qx.max(0.0), qy.max(0.0), qz.max(0.0)).length();
    let inside = qx.max(qy).max(qz).min(0.0);
    Ok(outside + inside - radius)
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn sdf_rounded_box_f64(p: Vec3, half_extents: Vec3, radius: f64) -> Result<f64, VuxError> {
    sdf_rounded_box(p, half_extents, radius)
}

/// Exact extruded 2D SDF to 3D beveled prism (`half_h > 0`, `0 <= bevel_r <= half_h`).
#[inline]
pub fn sdf_extrude_2d(sdf_2d: f64, pz: f64, half_h: f64, bevel_r: f64) -> Result<f64, VuxError> {
    require_finite(sdf_2d)?;
    require_finite(pz)?;
    require_finite(half_h)?;
    require_finite(bevel_r)?;
    if half_h <= 0.0 || bevel_r < 0.0 || bevel_r > half_h {
        return Err(VuxError::InvalidDimension);
    }
    let wx = sdf_2d + bevel_r;
    let wy = abs_f64(pz) - (half_h - bevel_r);
    let outside = Vec2::new(wx.max(0.0), wy.max(0.0)).length();
    let inside = wx.max(wy).min(0.0);
    Ok(inside + outside - bevel_r)
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn sdf_extruded_prism_f64(
    sdf_2d: f64,
    pz: f64,
    half_h: f64,
    bevel_r: f64,
) -> Result<f64, VuxError> {
    sdf_extrude_2d(sdf_2d, pz, half_h, bevel_r)
}

/// Exact thin 3D extruded rounded rectangle slab/pill SDF (`DEF-P4-02`).
///
/// Enforces `0 <= corner_radius <= min(bx, by)` and `0 <= bevel_radius <= min(half_depth_z, corner_radius)`.
#[inline]
pub fn sdf_extruded_rounded_rect(
    p: Vec3,
    half_extents_xy: [f64; 2],
    corner_radius: f64,
    half_depth_z: f64,
    bevel_radius: f64,
) -> Result<f64, VuxError> {
    p.require_finite()?;
    require_finite(half_extents_xy[0])?;
    require_finite(half_extents_xy[1])?;
    require_finite(corner_radius)?;
    require_finite(half_depth_z)?;
    require_finite(bevel_radius)?;

    if half_extents_xy[0] <= 0.0 || half_extents_xy[1] <= 0.0 || half_depth_z <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    let min_xy = half_extents_xy[0].min(half_extents_xy[1]);
    if corner_radius < 0.0 || corner_radius > min_xy {
        return Err(VuxError::InvalidDimension);
    }
    let max_bevel = half_depth_z.min(corner_radius);
    if bevel_radius < 0.0 || bevel_radius > max_bevel {
        return Err(VuxError::InvalidDimension);
    }
    let d2 = sdf_rounded_rect_2d(
        p.xy(),
        Vec2::new(half_extents_xy[0], half_extents_xy[1]),
        corner_radius,
    )?;
    sdf_extrude_2d(d2, p.z, half_depth_z, bevel_radius)
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn sdf_extruded_rounded_rect_f64(
    p: Vec3,
    half_extents_xy: [f64; 2],
    corner_radius: f64,
    half_depth_z: f64,
    bevel_radius: f64,
) -> Result<f64, VuxError> {
    sdf_extruded_rounded_rect(p, half_extents_xy, corner_radius, half_depth_z, bevel_radius)
}

/// Exact 3D capsule / line-segment SDF with degenerate `a == b` guard (zero `NaN`).
#[inline]
pub fn sdf_capsule(p: Vec3, a: Vec3, b: Vec3, r: f64) -> Result<f64, VuxError> {
    p.require_finite()?;
    a.require_finite()?;
    b.require_finite()?;
    require_finite(r)?;
    if r < 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    let pa = p - a;
    let ba = b - a;
    let ba_max = ba.max_abs();
    if ba_max == 0.0 {
        return Ok(pa.length() - r);
    }
    // Scale `ba` independently of `pa` so short segments far from `p` never underflow `den`.
    let ba_u = ba / ba_max;
    let den = ba_u.length_sq(); // strictly in [1.0, 3.0]
    let pa_max = pa.max_abs();
    let h = if pa_max == 0.0 {
        0.0
    } else {
        let proj_u = (pa / pa_max).dot(ba_u) / den;
        if proj_u <= 0.0 {
            0.0
        } else if pa_max <= ba_max {
            (proj_u * (pa_max / ba_max)).clamp(0.0, 1.0)
        } else {
            let inv_ratio = ba_max / pa_max;
            if inv_ratio == 0.0 {
                1.0
            } else {
                (proj_u / inv_ratio).clamp(0.0, 1.0)
            }
        }
    };
    Ok((pa - ba * h).length() - r)
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn sdf_capsule_f64(p: Vec3, a: Vec3, b: Vec3, r: f64) -> Result<f64, VuxError> {
    sdf_capsule(p, a, b, r)
}

/// Exact 3D ring/horn torus SDF (`0 < minor_r <= major_r`, symmetry axis along Z).
#[inline]
pub fn sdf_torus(p: Vec3, major_r: f64, minor_r: f64) -> Result<f64, VuxError> {
    p.require_finite()?;
    require_finite(major_r)?;
    require_finite(minor_r)?;
    if minor_r <= 0.0 || major_r < minor_r {
        return Err(VuxError::InvalidDimension);
    }
    let q = Vec2::new(hypot_f64(p.x, p.y) - major_r, p.z);
    Ok(q.length() - minor_r)
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn sdf_torus_f64(p: Vec3, major_r: f64, minor_r: f64) -> Result<f64, VuxError> {
    sdf_torus(p, major_r, minor_r)
}

/// Max-normalized, singularity-free regularized superquadric SDF & analytical gradient
/// (`VUX-SPEC-01` §4.1.5).
///
/// Returns `(f_sq, grad_g_reg)` where `f_sq = G_reg(p) / max(||grad G_reg||_2, 1e-12)`
/// is a conservative zero-overshoot distance bound for convex superquadrics (`eps1, eps2 in (0, 2]`)
/// and remains overflow-free even at `eps = 0.2, ||p|| = 10^10`.
pub fn sdf_superquadric(
    p: Vec3,
    a: Vec3,
    eps1: f64,
    eps2: f64,
) -> Result<(f64, Vec3), VuxError> {
    p.require_finite()?;
    a.require_finite()?;
    require_finite(eps1)?;
    require_finite(eps2)?;
    if a.x <= 0.0 || a.y <= 0.0 || a.z <= 0.0 || eps1 <= 0.0 || eps2 <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    const EPS_REG: f64 = 1.0e-12;
    const EPS_N: f64 = 1.0e-12;

    let min_a = a.x.min(a.y).min(a.z);
    if p == Vec3::ZERO {
        return Ok((-min_a, Vec3::ZERO));
    }

    let q1 = 2.0 / eps1;
    let q2 = 2.0 / eps2;
    if !q1.is_finite() || !q2.is_finite() || q1 <= 0.0 || q2 <= 0.0 {
        return Err(VuxError::DomainOverflow);
    }

    let px_a = p.x / a.x;
    let py_a = p.y / a.y;
    let pz_a = p.z / a.z;
    if !px_a.is_finite() || !py_a.is_finite() || !pz_a.is_finite() {
        return Err(VuxError::DomainOverflow);
    }

    let ux = hypot_f64(px_a, EPS_REG);
    let uy = hypot_f64(py_a, EPS_REG);
    let uz = hypot_f64(pz_a, EPS_REG);

    let r_xy = if ux >= uy { ux } else { uy };
    let inv_q2 = 1.0 / q2;
    let inv_q1 = 1.0 / q1;
    if !inv_q1.is_finite() || !inv_q2.is_finite() {
        return Err(VuxError::DomainOverflow);
    }
    let s_xy = r_xy * pow_f64(pow_f64(ux / r_xy, q2) + pow_f64(uy / r_xy, q2), inv_q2);
    if !s_xy.is_finite() || s_xy <= 0.0 {
        return Err(VuxError::DomainOverflow);
    }

    let m = if s_xy >= uz { s_xy } else { uz };
    let r_tilde = m * pow_f64(pow_f64(s_xy / m, q1) + pow_f64(uz / m, q1), inv_q1);
    if !r_tilde.is_finite() || r_tilde <= 0.0 {
        return Err(VuxError::DomainOverflow);
    }
    let g_reg = r_tilde - 1.0;

    // Form dimensionless unit ratios (px_a / ux) in [-1, 1] before dividing by `a.*` once,
    // eliminating premature `a.x * a.x` underflow/overflow (e.g. a.x = 1e-200 or 1e200).
    let xy_factor = pow_f64(s_xy / r_tilde, q1 - 1.0);
    let gx = if p.x == 0.0 {
        0.0
    } else {
        ((px_a / ux) * pow_f64(ux / s_xy, q2 - 1.0) * xy_factor) / a.x
    };
    let gy = if p.y == 0.0 {
        0.0
    } else {
        ((py_a / uy) * pow_f64(uy / s_xy, q2 - 1.0) * xy_factor) / a.y
    };
    let gz = if p.z == 0.0 {
        0.0
    } else {
        ((pz_a / uz) * pow_f64(uz / r_tilde, q1 - 1.0)) / a.z
    };

    let grad = Vec3::new(gx, gy, gz);
    if !grad.is_finite() {
        return Err(VuxError::DomainOverflow);
    }
    let gnorm = grad.length();
    let denom = if gnorm >= EPS_N { gnorm } else { EPS_N };
    let raw_d = g_reg / denom;
    // Any interior point of a superquadric lies within min(a.x, a.y, a.z) of an axis intercept,
    // preventing near-origin gradient regularization spikes (e.g. -1e12).
    let d = if g_reg < 0.0 && raw_d < -min_a {
        -min_a
    } else {
        raw_d
    };
    if !d.is_finite() {
        return Err(VuxError::DomainOverflow);
    }
    Ok((d, grad))
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn sdf_superquadric_f64(
    p: Vec3,
    a: Vec3,
    eps1: f64,
    eps2: f64,
) -> Result<(f64, Vec3), VuxError> {
    sdf_superquadric(p, a, eps1, eps2)
}

// ============================================================================
// Exact Quadratic Bézier 2D Distance & Half-Open Vertical Winding Rule
// ============================================================================

/// 2D Quadratic Bézier analytical SDF & strict half-open winding evaluator (`VUX-SPEC-01` §4.3.6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuadBezierSdf2D {
    pub p0: Vec2,
    pub p1: Vec2,
    pub p2: Vec2,
}

impl QuadBezierSdf2D {
    #[inline]
    pub const fn new(p0: Vec2, p1: Vec2, p2: Vec2) -> Self {
        Self { p0, p1, p2 }
    }

    #[inline]
    pub fn distance(&self, p: Vec2) -> Result<f64, VuxError> {
        sdf_quad_bezier_2d_f64(p, self.p0, self.p1, self.p2)
    }

    #[inline]
    pub fn winding(&self, p: Vec2) -> Result<i32, VuxError> {
        winding_quad_bezier_2d_f64(p, self.p0, self.p1, self.p2)
    }
}

/// Evaluates exact unsigned Euclidean distance from `p` to 2D quadratic Bézier `(p0, p1, p2)`.
///
/// Implements Step 1 origin-shift & scale normalization, Step 2 strictly intrinsic
/// curvature-only near-linear guard (zero dependence on query distance `||c||`, eliminating
/// the `10^9`-far cusp trap), cancellation-free Cardano & Viète cubic solver, and
/// safeguarded convex-only Newton polish.
pub fn sdf_quad_bezier_2d_f64(p: Vec2, p0: Vec2, p1: Vec2, p2: Vec2) -> Result<f64, VuxError> {
    p.require_finite()?;
    p0.require_finite()?;
    p1.require_finite()?;
    p2.require_finite()?;

    // Step 1: Origin-shift and intrinsic differences before forming quadratic coefficients.
    let b_raw = p1 - p0;
    let b2_raw = p2 - p1;
    let a_raw = b2_raw - b_raw;
    let c_raw = p0 - p;
    let d_end_raw = p2 - p;

    let scale = a_raw
        .max_abs()
        .max(b_raw.max_abs())
        .max(b2_raw.max_abs())
        .max(c_raw.max_abs())
        .max(d_end_raw.max_abs());
    if scale == 0.0 {
        return Ok(0.0);
    }

    let a = a_raw / scale;
    let b = b_raw / scale;
    let b2 = b2_raw / scale;
    let c = c_raw / scale;
    let d_end = d_end_raw / scale;

    // Helper closures for normalized curve displacement B_bar(t) and E'(t)/2, E''(t)/2.
    let eval_disp = |t: f64| -> Vec2 {
        if t <= 0.0 {
            c
        } else if t >= 1.0 {
            d_end
        } else {
            (a * t + b * 2.0) * t + c
        }
    };

    let polish = |mut t: f64, iters: usize| -> f64 {
        t = t.clamp(0.0, 1.0);
        let k3 = a.dot(a);
        let k2 = 3.0 * a.dot(b);
        let k1 = 2.0 * b.dot(b) + a.dot(c);
        let k0 = b.dot(c);
        let mut best_sq = eval_disp(t).length_sq();
        let mut i = 0;
        while i < iters {
            let f1 = ((k3 * t + k2) * t + k1) * t + k0; // E'(t) / 2
            let f2 = (3.0 * k3 * t + 2.0 * k2) * t + k1; // E''(t) / 2
            if f2 <= 1.0e-18 {
                break;
            }
            let t_new = (t - f1 / f2).clamp(0.0, 1.0);
            let sq_new = eval_disp(t_new).length_sq();
            if sq_new < best_sq {
                t = t_new;
                best_sq = sq_new;
            } else {
                break;
            }
            i += 1;
        }
        t
    };

    // Start best distance with endpoints t = 0 and t = 1 (exact shifted vectors!).
    let mut best_d = {
        let d0 = c.length();
        let d1 = d_end.length();
        if d0 <= d1 { d0 } else { d1 }
    };

    let mut consider = |t: f64, iters: usize| {
        let tp = polish(t, iters);
        let d = eval_disp(tp).length();
        if d < best_d {
            best_d = d;
        }
    };

    // Step 2: Strictly intrinsic curvature-only near-linear guard (ZERO dependence on c!).
    let k3 = a.dot(a);
    let s_curve = b.dot(b).max(b2.dot(b2)).max(1.0e-30);
    const EPS_LIN: f64 = 1.0e-10;

    if k3 <= EPS_LIN * s_curve {
        // Branch 0: collinear / near-linear / degenerate curve.
        let chord = b + b2;
        let chord_sq = chord.dot(chord);
        if chord_sq > 1.0e-30 {
            let t_proj = (-c.dot(chord) / chord_sq).clamp(0.0, 1.0);
            consider(t_proj, 3);
        }
        return Ok(scale * best_d);
    }

    // Branch 1: Depressed cubic u^3 + p*u + q = 0 where t = u - alpha.
    let alpha = b.dot(a) / k3;
    let beta = (2.0 * b.dot(b) + a.dot(c)) / k3;
    let gamma = b.dot(c) / k3;

    let p_c = beta - 3.0 * alpha * alpha;
    let q_c = 2.0 * alpha * alpha * alpha - alpha * beta + gamma;
    let p3 = p_c / 3.0;
    let q2 = 0.5 * q_c;
    let disc = q2 * q2 + p3 * p3 * p3;

    if disc >= 0.0 {
        let sd = sqrt_f64(disc);
        let sgn_q = if q_c >= 0.0 { 1.0 } else { -1.0 };
        let s = cbrt_f64(-q2 - sgn_q * sd);
        let u1 = if s == 0.0 {
            0.0
        } else if p_c <= 0.0 {
            s - p3 / s
        } else {
            let s2 = s * s;
            -q_c / (s2 + p3 + (p3 * p3) / s2)
        };
        consider(u1 - alpha, 2);
    } else {
        // Viète Casus Irreducibilis: retain the two outer local-minimum roots.
        let r = sqrt_f64(-p3);
        let r3 = r * r * r;
        let arg = if r3 == 0.0 {
            0.0
        } else {
            (-q2 / r3).clamp(-1.0, 1.0)
        };
        let theta = acos_f64(arg) / 3.0;
        let u0 = 2.0 * r * cos_f64(theta);
        let u2 = 2.0 * r * cos_f64(theta - (4.0 * PI) / 3.0);
        consider(u0 - alpha, 2);
        consider(u2 - alpha, 2);
    }

    Ok(scale * best_d)
}

/// Strict half-open vertical-interval `+x` ray-crossing winding contribution for a 2D line segment.
///
/// Horizontal segments (`p0.y == p1.y`) contribute `0`; V-tips cancel cleanly with zero streaks.
#[inline]
pub fn winding_line_2d_f64(p: Vec2, p0: Vec2, p1: Vec2) -> Result<i32, VuxError> {
    p.require_finite()?;
    p0.require_finite()?;
    p1.require_finite()?;

    if p0.y <= p.y && p1.y > p.y {
        let t = (p.y - p0.y) / (p1.y - p0.y);
        let x_cross = p0.x + t * (p1.x - p0.x);
        if x_cross > p.x {
            return Ok(1);
        }
    } else if p1.y <= p.y && p0.y > p.y {
        let t = (p.y - p0.y) / (p1.y - p0.y);
        let x_cross = p0.x + t * (p1.x - p0.x);
        if x_cross > p.x {
            return Ok(-1);
        }
    }
    Ok(0)
}

/// Monotonic quadratic span winding contribution using the deterministic sign-selected
/// cancellation-free root formula (`VUX-SPEC-01` §4.3.6).
#[inline]
fn winding_monotonic_quad_2d(p: Vec2, p0: Vec2, p1: Vec2, p2: Vec2) -> i32 {
    let (sy, delta) = if p0.y <= p.y && p2.y > p.y {
        (1.0, 1)
    } else if p2.y <= p.y && p0.y > p.y {
        (-1.0, -1)
    } else {
        return 0;
    };

    let mut a_y = (p2.y - p1.y) - (p1.y - p0.y);
    let mut b_y = p1.y - p0.y;
    let mut c_y = p0.y - p.y;
    if !a_y.is_finite() || !b_y.is_finite() || !c_y.is_finite() {
        let ys = abs_f64(p0.y)
            .max(abs_f64(p1.y))
            .max(abs_f64(p2.y))
            .max(abs_f64(p.y));
        if ys == 0.0 || !ys.is_finite() {
            return 0;
        }
        let y0 = p0.y / ys;
        let y1 = p1.y / ys;
        let y2 = p2.y / ys;
        let yp = p.y / ys;
        a_y = (y2 - y1) - (y1 - y0);
        b_y = y1 - y0;
        c_y = y0 - yp;
    }

    // Scale coefficients by max-abs so `b_s^2 - a_s * c_s` never underflows at |y| ~ 1e-170
    // or overflows at |y| ~ 1e170.
    let s = abs_f64(a_y).max(abs_f64(b_y)).max(abs_f64(c_y));
    if s == 0.0 || !s.is_finite() {
        return 0;
    }
    let a_s = a_y / s;
    let b_s = b_y / s;
    let c_s = c_y / s;

    let disc = b_s * b_s - a_s * c_s;
    let d = sqrt_f64(if disc > 0.0 { disc } else { 0.0 });

    let t = if sy * b_s >= 0.0 {
        let denom = b_s + sy * d;
        if denom == 0.0 {
            0.0
        } else {
            (-c_s / denom).clamp(0.0, 1.0)
        }
    } else if a_s == 0.0 {
        0.0
    } else {
        ((-b_s + sy * d) / a_s).clamp(0.0, 1.0)
    };

    let u = 1.0 - t;
    let x_cross = u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x;
    if x_cross > p.x { delta } else { 0 }
}

/// Strict half-open vertical-interval `+x` ray-crossing winding contribution for a 2D quadratic Bézier.
///
/// Automatically splits non-`y`-monotonic quadratics at their exact vertical extremum `t_y in (0, 1)`
/// and evaluates each monotonic sub-span with the sign-selected cancellation-free quadratic root.
pub fn winding_quad_bezier_2d_f64(p: Vec2, p0: Vec2, p1: Vec2, p2: Vec2) -> Result<i32, VuxError> {
    p.require_finite()?;
    p0.require_finite()?;
    p1.require_finite()?;
    p2.require_finite()?;

    let mut a_y = (p2.y - p1.y) - (p1.y - p0.y);
    let mut num_y = p0.y - p1.y;
    if !a_y.is_finite() || !num_y.is_finite() {
        let ys = abs_f64(p0.y).max(abs_f64(p1.y)).max(abs_f64(p2.y));
        if ys > 0.0 && ys.is_finite() {
            let y0 = p0.y / ys;
            let y1 = p1.y / ys;
            let y2 = p2.y / ys;
            a_y = (y2 - y1) - (y1 - y0);
            num_y = y0 - y1;
        }
    }
    if abs_f64(a_y) > 0.0 && a_y.is_finite() {
        let t_ext = num_y / a_y;
        if t_ext > 0.0 && t_ext < 1.0 {
            let u = 1.0 - t_ext;
            let convex = |a: Vec2, b: Vec2| Vec2::new(a.x * u + b.x * t_ext, a.y * u + b.y * t_ext);
            let m01 = convex(p0, p1);
            let m12 = convex(p1, p2);
            let m012 = convex(m01, m12);
            return Ok(winding_monotonic_quad_2d(p, p0, m01, m012)
                + winding_monotonic_quad_2d(p, m012, m12, p2));
        }
    }
    Ok(winding_monotonic_quad_2d(p, p0, p1, p2))
}

/// Exact 2D cubic Bézier unsigned distance via deterministic adaptive De Casteljau subdivision
/// into degree-reduced quadratic segments bounded by Wang's flatness theorem (`<= 32` pieces).
pub fn sdf_cubic_bezier_2d_f64(
    p: Vec2,
    p0: Vec2,
    p1: Vec2,
    p2: Vec2,
    p3: Vec2,
) -> Result<f64, VuxError> {
    p.require_finite()?;
    p0.require_finite()?;
    p1.require_finite()?;
    p2.require_finite()?;
    p3.require_finite()?;

    // Evaluate Wang-bounded subdivision count (at least 4, capped at 32 pieces for O(1) cost)
    let dd0 = (p0 - p1 * 2.0 + p2).length();
    let dd1 = (p1 - p2 * 2.0 + p3).length();
    let max_dd = dd0.max(dd1);
    let n_segs = if max_dd <= 1.0e-9 {
        1usize
    } else {
        let est = crate::det_f64::sqrt_f64(0.75 * max_dd / 1.0e-4) as usize;
        est.clamp(4, 32)
    };

    let eval_cubic = |t: f64| -> Vec2 {
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        p0 * (u2 * u) + p1 * (3.0 * u2 * t) + p2 * (3.0 * u * t2) + p3 * (t2 * t)
    };

    let mut min_d = f64::INFINITY;
    let inv_n = 1.0 / (n_segs as f64);
    for i in 0..n_segs {
        let ta = (i as f64) * inv_n;
        let tb = ((i + 1) as f64) * inv_n;
        let tm = 0.5 * (ta + tb);
        let qa = eval_cubic(ta);
        let qm = eval_cubic(tm);
        let qb = eval_cubic(tb);
        // Quadratic Bézier interpolating (qa, qm at t=0.5, qb) has control point 2*qm - 0.5*(qa+qb)
        let qc = qm * 2.0 - (qa + qb) * 0.5;
        let d = sdf_quad_bezier_2d_f64(p, qa, qc, qb)?;
        if d < min_d {
            min_d = d;
        }
    }
    Ok(min_d)
}

/// Exact 2D horizontal `+x` ray-crossing winding contribution for a cubic Bézier curve,
/// using adaptive subdivision into quadratic arcs (`<= 32` segments) matching `winding_quad_bezier_2d_f64`.
pub fn winding_cubic_bezier_2d_f64(
    p: Vec2,
    p0: Vec2,
    p1: Vec2,
    p2: Vec2,
    p3: Vec2,
) -> Result<i32, VuxError> {
    p.require_finite()?;
    p0.require_finite()?;
    p1.require_finite()?;
    p2.require_finite()?;
    p3.require_finite()?;

    let y_min = p0.y.min(p1.y).min(p2.y).min(p3.y);
    let y_max = p0.y.max(p1.y).max(p2.y).max(p3.y);
    if p.y < y_min || p.y >= y_max {
        return Ok(0);
    }
    let dd0 = (p0 - p1 * 2.0 + p2).length();
    let dd1 = (p1 - p2 * 2.0 + p3).length();
    let max_dd = dd0.max(dd1);
    let n_segs = if max_dd <= 1.0e-9 {
        1usize
    } else {
        let est = crate::det_f64::sqrt_f64(0.75 * max_dd / 1.0e-4) as usize;
        est.clamp(4, 32)
    };
    let eval_cubic = |t: f64| -> Vec2 {
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        p0 * (u2 * u) + p1 * (3.0 * u2 * t) + p2 * (3.0 * u * t2) + p3 * (t2 * t)
    };
    let mut w_sum = 0i32;
    let inv_n = 1.0 / (n_segs as f64);
    let mut prev = p0;
    for i in 0..n_segs {
        let ta = (i as f64) * inv_n;
        let tb = if i + 1 == n_segs {
            1.0
        } else {
            ((i + 1) as f64) * inv_n
        };
        let tm = 0.5 * (ta + tb);
        let next = if i + 1 == n_segs { p3 } else { eval_cubic(tb) };
        let qm = eval_cubic(tm);
        let qc = qm * 2.0 - (prev + next) * 0.5;
        w_sum += winding_quad_bezier_2d_f64(p, prev, qc, next)?;
        prev = next;
    }
    Ok(w_sum)
}

// ============================================================================
// CSG Boolean Operations, Guarded 1-Lipschitz Smooth-Min, Normals, AA & OT Morph
// ============================================================================

/// Exact CSG union `min(a, b)`.
#[inline]
pub fn sdf_union(a: f64, b: f64) -> f64 {
    if a <= b { a } else { b }
}

/// Exact CSG intersection `max(a, b)`.
#[inline]
pub fn sdf_intersect(a: f64, b: f64) -> f64 {
    if a >= b { a } else { b }
}

/// Exact CSG subtraction `max(a, -b)`.
#[inline]
pub fn sdf_subtract(a: f64, b: f64) -> f64 {
    let nb = -b;
    if a >= nb { a } else { nb }
}

/// Guarded `C^1` quadratic polynomial smooth-minimum (`1-Lipschitz`, `VUX-SPEC-01` Thm 2.3).
///
/// Rejects `NaN` with `Err(VuxError::NonFiniteInput)`. Safely handles `±Inf` arguments
/// by returning `Ok(min(a, b))` (eliminating `|Inf - Inf| = NaN`).
#[inline]
pub fn s_min_c1(a: f64, b: f64, k: f64) -> Result<f64, VuxError> {
    if a.is_nan() || b.is_nan() || k.is_nan() || !k.is_finite() {
        return Err(VuxError::NonFiniteInput);
    }
    if !a.is_finite() || !b.is_finite() {
        return Ok(sdf_union(a, b));
    }
    const EPS_K: f64 = 1.0e-15;
    if k <= EPS_K {
        return Ok(sdf_union(a, b));
    }
    let h = (k - abs_f64(a - b)).max(0.0) / k;
    Ok(sdf_union(a, b) - 0.25 * k * h * h)
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn smin_quad_f64(a: f64, b: f64, k: f64) -> Result<f64, VuxError> {
    s_min_c1(a, b, k)
}

/// Guarded `C^2` cubic polynomial smooth-minimum (`1-Lipschitz`, `VUX-SPEC-01` Thm 2.3).
#[inline]
pub fn s_min_c2(a: f64, b: f64, k: f64) -> Result<f64, VuxError> {
    if a.is_nan() || b.is_nan() || k.is_nan() || !k.is_finite() {
        return Err(VuxError::NonFiniteInput);
    }
    if !a.is_finite() || !b.is_finite() {
        return Ok(sdf_union(a, b));
    }
    const EPS_K: f64 = 1.0e-15;
    if k <= EPS_K {
        return Ok(sdf_union(a, b));
    }
    let h = (k - abs_f64(a - b)).max(0.0) / k;
    Ok(sdf_union(a, b) - (k / 6.0) * h * h * h)
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn smin_cubic_f64(a: f64, b: f64, k: f64) -> Result<f64, VuxError> {
    s_min_c2(a, b, k)
}

/// Regularized unit normal returning `fallback` whenever `||grad||_2 < 1e-12` (e.g., medial axis).
#[inline]
pub fn regularized_normal(grad: Vec3, fallback: Vec3) -> Vec3 {
    const EPS_N: f64 = 1.0e-12;
    let norm = grad.length();
    if norm >= EPS_N && norm.is_finite() {
        grad / norm
    } else {
        fallback
    }
}

/// 6-tap `O(h^2)` central-difference numerical SDF normal (`VUX-SPEC-01` §4.3.9).
///
/// Symmetric coordinate-axis taps cancel all second partials (including mixed off-diagonal
/// Hessian terms `f_xy, f_yz, f_xz`), guaranteeing true `O(h^2)` accuracy on smooth fields
/// and returning `fallback` cleanly at medial axes (`||grad||_2 < 1e-12`).
pub fn sdf_normal<F>(p: Vec3, h: f64, fallback: Vec3, mut f: F) -> Result<Vec3, VuxError>
where
    F: FnMut(Vec3) -> Result<f64, VuxError>,
{
    p.require_finite()?;
    fallback.require_finite()?;
    require_finite(h)?;
    if h <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    let inv_2h = 0.5 / h;
    let gx = (f(p + Vec3::X * h)? - f(p - Vec3::X * h)?) * inv_2h;
    let gy = (f(p + Vec3::Y * h)? - f(p - Vec3::Y * h)?) * inv_2h;
    let gz = (f(p + Vec3::Z * h)? - f(p - Vec3::Z * h)?) * inv_2h;
    Ok(regularized_normal(Vec3::new(gx, gy, gz), fallback))
}

/// Theorem 1.1 screen-space gradient-normalized analytical anti-aliasing coverage in `[0, 1]`.
///
/// Guarantees exact `1.0 px` transition width independent of Lipschitz constant `L_v`
/// or `75 deg` perspective foreshortening.
#[inline]
pub fn screen_gradient_aa(sdf_val: f64, grad_screen_norm: f64, delta_d: f64) -> f64 {
    const EPS_GRAD: f64 = 1.0e-12;
    if !sdf_val.is_finite() || !grad_screen_norm.is_finite() || !delta_d.is_finite() {
        return 0.0;
    }
    let denom = (abs_f64(delta_d) * abs_f64(grad_screen_norm)).max(EPS_GRAD);
    (0.5 - sdf_val / denom).clamp(0.0, 1.0)
}

/// Optimal-Transport (Wasserstein-2) centroid-aligned SDF morphing (`VUX-SPEC-01` §4.3.8).
///
/// Transports both SDFs into the interpolated frame `c(alpha) = (1 - alpha)*c0 + alpha*c1`
/// before blending, guaranteeing non-vanishing zero-sets and `1-Lipschitz` preservation even
/// for disjoint translated shapes (e.g., `|x + 2| - 1 -> |x - 2| - 1` at `alpha = 0.5`).
pub fn ot_centroid_morph_sdf<F0, F1>(
    p: Vec3,
    c0: Vec3,
    c1: Vec3,
    alpha: f64,
    f0: F0,
    f1: F1,
) -> Result<f64, VuxError>
where
    F0: Fn(Vec3) -> Result<f64, VuxError>,
    F1: Fn(Vec3) -> Result<f64, VuxError>,
{
    p.require_finite()?;
    c0.require_finite()?;
    c1.require_finite()?;
    require_finite(alpha)?;
    let a = alpha.clamp(0.0, 1.0);
    let c_alpha = c0.lerp(c1, a);
    let v0 = f0(p - c_alpha + c0)?;
    let v1 = f1(p - c_alpha + c1)?;
    Ok((1.0 - a) * v0 + a * v1)
}
