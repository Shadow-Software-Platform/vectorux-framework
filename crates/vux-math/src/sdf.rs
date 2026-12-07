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

/// Exact 2D rounded rectangle SDF with CSS Backgrounds & Borders §4.5 per-corner radii
/// `[tl, tr, br, bl]` (proportionally scaled so adjacent corner radii never overlap, and
/// supporting collapsed zero-width/zero-height animated layout boxes `>= 0.0`).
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
    let hx = half_extents.x;
    let hy = half_extents.y;
    // Collapsed 0-area box -> exact Euclidean distance to segment/point (no error during 0px animation)
    if hx == 0.0 || hy == 0.0 {
        let dx = (abs_f64(p.x) - hx).max(0.0);
        let dy = (abs_f64(p.y) - hy).max(0.0);
        return Ok(Vec2::new(dx, dy).length());
    }

    // CSS Backgrounds & Borders Level 3 §4.5 proportional corner-radius scaling
    // computed via half-sums to prevent +inf overflow when radii approach 1e308:
    // f = min(1, hx/((r_tl+r_tr)/2), hx/((r_bl+r_br)/2), hy/((r_tl+r_bl)/2), hy/((r_tr+r_br)/2))
    let mut f = 1.0_f64;
    let half_top = 0.5 * radii[0] + 0.5 * radii[1];
    let half_bot = 0.5 * radii[3] + 0.5 * radii[2];
    let half_left = 0.5 * radii[0] + 0.5 * radii[3];
    let half_right = 0.5 * radii[1] + 0.5 * radii[2];
    if half_top > hx {
        f = f.min(hx / half_top);
    }
    if half_bot > hx {
        f = f.min(hx / half_bot);
    }
    if half_left > hy {
        f = f.min(hy / half_left);
    }
    if half_right > hy {
        f = f.min(hy / half_right);
    }
    let rtl = radii[0] * f;
    let rtr = radii[1] * f;
    let rbr = radii[2] * f;
    let rbl = radii[3] * f;

    // Global scale normalization by direct division `/ scale` (NEVER `1.0 / scale`) so all
    // coordinates live in `[-1, 1]`, eliminating both `1e308` overflow and `1e-40`/subnormal underflow!
    let scale = abs_f64(p.x)
        .max(abs_f64(p.y))
        .max(hx)
        .max(hy)
        .max(rtl)
        .max(rtr)
        .max(rbr)
        .max(rbl);
    let sp = Vec2::new(p.x / scale, p.y / scale);
    let shx = hx / scale;
    let shy = hy / scale;
    let srtl = rtl / scale;
    let srtr = rtr / scale;
    let srbr = rbr / scale;
    let srbl = rbl / scale;

    // Exact interior test (Y-up: +y top, -y bottom).
    // Independent `if` checks are required because opposite diagonal corner boxes
    // (e.g. CSS leaf shape `[20, 0, 20, 0]` on `20x20`) overlap whenever `rtl + rbr > max(2*hx, 2*hy)`.
    let mut inside = abs_f64(p.x) <= hx && abs_f64(p.y) <= hy;
    if inside && srtl > 0.0 && sp.x < -shx + srtl && sp.y > shy - srtl {
        let d = Vec2::new(sp.x - (-shx + srtl), sp.y - (shy - srtl)).length();
        if d > srtl {
            inside = false;
        }
    }
    if inside && srtr > 0.0 && sp.x > shx - srtr && sp.y > shy - srtr {
        let d = Vec2::new(sp.x - (shx - srtr), sp.y - (shy - srtr)).length();
        if d > srtr {
            inside = false;
        }
    }
    if inside && srbr > 0.0 && sp.x > shx - srbr && sp.y < -shy + srbr {
        let d = Vec2::new(sp.x - (shx - srbr), sp.y - (-shy + srbr)).length();
        if d > srbr {
            inside = false;
        }
    }
    if inside && srbl > 0.0 && sp.x < -shx + srbl && sp.y < -shy + srbl {
        let d = Vec2::new(sp.x - (-shx + srbl), sp.y - (-shy + srbl)).length();
        if d > srbl {
            inside = false;
        }
    }

    // Overflow- & NaN-free exact Euclidean distance to the 4 straight edge segments
    // (computes `proj = pa · u` in O(1) normalized coordinates and guards `proj <= 0` / `proj >= denom`
    // before dividing, so `1e300` query vs `1e-20` box never forms `Inf * 0.0 = NaN`!)
    let seg_dist = |a: Vec2, b: Vec2| -> f64 {
        let ab = Vec2::new(b.x - a.x, b.y - a.y);
        let pa = Vec2::new(sp.x - a.x, sp.y - a.y);
        let ab_scale = abs_f64(ab.x).max(abs_f64(ab.y));
        let t = if ab_scale == 0.0 {
            0.0
        } else {
            let u = Vec2::new(ab.x / ab_scale, ab.y / ab_scale);
            let proj = pa.dot(u);
            let denom = ab_scale * u.length_sq();
            if proj <= 0.0 {
                0.0
            } else if proj >= denom {
                1.0
            } else {
                proj / denom
            }
        };
        let dx = pa.x - ab.x * t;
        let dy = pa.y - ab.y * t;
        Vec2::new(dx, dy).length()
    };

    let mut min_d = seg_dist(Vec2::new(-shx + srtl, shy), Vec2::new(shx - srtr, shy));
    min_d = min_d.min(seg_dist(Vec2::new(shx, shy - srtr), Vec2::new(shx, -shy + srbr)));
    min_d = min_d.min(seg_dist(Vec2::new(shx - srbr, -shy), Vec2::new(-shx + srbl, -shy)));
    min_d = min_d.min(seg_dist(Vec2::new(-shx, -shy + srbl), Vec2::new(-shx, shy - srtl)));

    // Scale-invariant quarter-arc exact distances (no hardcoded 1e-30 threshold!)
    let arc_dist = |center: Vec2, r: f64, sx: f64, sy: f64| -> f64 {
        let v = Vec2::new(sp.x - center.x, sp.y - center.y);
        if r <= 0.0 {
            return v.length();
        }
        let qx = if v.x * sx >= 0.0 { v.x } else { 0.0 };
        let qy = if v.y * sy >= 0.0 { v.y } else { 0.0 };
        let q_scale = abs_f64(qx).max(abs_f64(qy));
        if q_scale > 0.0 {
            let ux = qx / q_scale;
            let uy = qy / q_scale;
            let ulen = Vec2::new(ux, uy).length();
            let cx = (ux / ulen) * r;
            let cy = (uy / ulen) * r;
            Vec2::new(v.x - cx, v.y - cy).length()
        } else {
            let d1 = Vec2::new(v.x - sx * r, v.y).length();
            let d2 = Vec2::new(v.x, v.y - sy * r).length();
            d1.min(d2)
        }
    };

    if srtl > 0.0 {
        min_d = min_d.min(arc_dist(Vec2::new(-shx + srtl, shy - srtl), srtl, -1.0, 1.0));
    }
    if srtr > 0.0 {
        min_d = min_d.min(arc_dist(Vec2::new(shx - srtr, shy - srtr), srtr, 1.0, 1.0));
    }
    if srbr > 0.0 {
        min_d = min_d.min(arc_dist(Vec2::new(shx - srbr, -shy + srbr), srbr, 1.0, -1.0));
    }
    if srbl > 0.0 {
        min_d = min_d.min(arc_dist(Vec2::new(-shx + srbl, -shy + srbl), srbl, -1.0, -1.0));
    }

    let signed = (if inside { -min_d } else { min_d }) * scale;
    require_finite(signed)?;
    Ok(signed)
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

/// Exact 2D cubic Bézier unsigned distance via origin-shifted, scale-normalized multi-seed
/// safeguarded Newton-Raphson minimization directly on `E'(t) = B(t) · B'(t) = 0`.
/// Overflow-safe up to `1e308` and accurate to `< 1e-13` relative error at all scales.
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

    // Origin-shift via half-differences to prevent `(p_i - p)` overflow at `±1e308`
    let half_shift = |v: Vec2| Vec2::new(0.5 * v.x - 0.5 * p.x, 0.5 * v.y - 0.5 * p.y);
    let h0 = half_shift(p0);
    let h1 = half_shift(p1);
    let h2 = half_shift(p2);
    let h3 = half_shift(p3);
    let max_coord = abs_f64(h0.x)
        .max(abs_f64(h0.y))
        .max(abs_f64(h1.x))
        .max(abs_f64(h1.y))
        .max(abs_f64(h2.x))
        .max(abs_f64(h2.y))
        .max(abs_f64(h3.x))
        .max(abs_f64(h3.y));
    if max_coord == 0.0 {
        return Ok(0.0);
    }
    // Direct division `/ max_coord` avoids `1.0 / max_coord` overflow on subnormal scales (< 5.56e-309)!
    let q0 = Vec2::new(h0.x / max_coord, h0.y / max_coord);
    let q1 = Vec2::new(h1.x / max_coord, h1.y / max_coord);
    let q2 = Vec2::new(h2.x / max_coord, h2.y / max_coord);
    let q3 = Vec2::new(h3.x / max_coord, h3.y / max_coord);

    // Cubic B(t) = ((a*t + b)*t + c)*t + d (origin at query point `p`)
    let a = q3 - q2 * 3.0 + q1 * 3.0 - q0;
    let b = (q2 - q1 * 2.0 + q0) * 3.0;
    let c = (q1 - q0) * 3.0;
    let d = q0;

    let eval_b = |t: f64| -> Vec2 { ((a * t + b) * t + c) * t + d };
    let eval_bp = |t: f64| -> Vec2 { (a * (3.0 * t) + b * 2.0) * t + c };
    let eval_bpp = |t: f64| -> Vec2 { a * (6.0 * t) + b * 2.0 };

    // Exact Bernstein-basis root isolation of the degree-5 derivative polynomial
    // E'(t) = B(t) · B'(t) = c0 + c1*t + c2*t^2 + c3*t^3 + c4*t^4 + c5*t^5 on [0, 1].
    // By the Variation Diminishing Property, zero sign changes in Bernstein control
    // coefficients proves zero roots on (lo, hi), guaranteeing every global minimum is found!
    let p_a = a * 3.0;
    let p_b = b * 2.0;
    let p_c = c;
    let c0 = d.dot(p_c);
    let c1 = d.dot(p_b) + c.dot(p_c);
    let c2 = d.dot(p_a) + c.dot(p_b) + b.dot(p_c);
    let c3 = c.dot(p_a) + b.dot(p_b) + a.dot(p_c);
    let c4 = b.dot(p_a) + a.dot(p_b);
    let c5 = a.dot(p_a);

    // Exact power -> degree-5 Bernstein basis conversion on [0, 1]
    let init_bern = [
        c0,
        c0 + 0.2 * c1,
        c0 + 0.4 * c1 + 0.1 * c2,
        c0 + 0.6 * c1 + 0.3 * c2 + 0.1 * c3,
        c0 + 0.8 * c1 + 0.6 * c2 + 0.4 * c3 + 0.2 * c4,
        c0 + c1 + c2 + c3 + c4 + c5,
    ];

    let mut best_sq = q0.length_sq().min(q3.length_sq());
    let polish_bracket = |mut lo: f64, mut hi: f64, best_sq: &mut f64| {
        let mut flo = eval_b(lo).dot(eval_bp(lo));
        let fhi = eval_b(hi).dot(eval_bp(hi));
        // Require STRICT opposite signs so `flo == 0.0` (e.g. `p0 == p1` cusp) never discards `[lo, mid]`!
        let bracketed = (flo < 0.0 && fhi > 0.0) || (flo > 0.0 && fhi < 0.0);
        let mut t = 0.5 * (lo + hi);
        for _ in 0..56 {
            let p_t = eval_b(t);
            let p1_t = eval_bp(t);
            let p2_t = eval_bpp(t);
            let f = p_t.dot(p1_t);
            let fp = p1_t.length_sq() + p_t.dot(p2_t);
            let tsq = p_t.length_sq();
            if tsq < *best_sq {
                *best_sq = tsq;
            }
            // Scale-invariant cosine-orthogonality tolerance so interior cusps & triple control
            // points with tiny `||B'(t)||` NEVER trigger premature iteration-0 early exit!
            let f_tol = 1.0e-15 * crate::det_f64::sqrt_f64(tsq) * p1_t.length();
            if f == 0.0 || abs_f64(f) <= f_tol || (hi - lo) <= 1.0e-15 {
                break;
            }
            if bracketed {
                if (flo < 0.0 && f < 0.0) || (flo > 0.0 && f > 0.0) {
                    lo = t;
                    flo = f;
                } else {
                    hi = t;
                }
            }
            let next = if abs_f64(fp) > 1.0e-300 {
                t - f / fp
            } else {
                0.5 * (lo + hi)
            };
            if next > lo && next < hi {
                t = next;
            } else if bracketed {
                t = 0.5 * (lo + hi);
            } else {
                break;
            }
        }
        let fsq = eval_b(t.clamp(0.0, 1.0)).length_sq();
        if fsq < *best_sq {
            *best_sq = fsq;
        }
    };

    // Fixed-capacity no_std stack for Bernstein de Casteljau subdivision
    let mut stack = [(0.0_f64, 0.0_f64, [0.0_f64; 6], 0u8); 96];
    let mut sp = 1usize;
    stack[0] = (0.0, 1.0, init_bern, 0);

    while sp > 0 {
        sp -= 1;
        let (lo, hi, bc, depth) = stack[sp];
        // Count sign changes in Bernstein control polygon (ignoring exact zeros).
        // By Bernstein positivity B_{k,5}(t) > 0 on (0, 1), `sign_changes == 0` proves
        // EITHER zero interior roots on (lo, hi) OR `f(t) == 0` identically (all endpoints/mids
        // already evaluated), so we MUST prune immediately without subdividing!
        let mut sign_changes = 0usize;
        let mut prev_sign = 0i8;
        for &v in &bc {
            if v > 0.0 {
                if prev_sign < 0 {
                    sign_changes += 1;
                }
                prev_sign = 1;
            } else if v < 0.0 {
                if prev_sign > 0 {
                    sign_changes += 1;
                }
                prev_sign = -1;
            }
        }
        if sign_changes == 0 {
            continue;
        }
        let mid = 0.5 * (lo + hi);
        let mid_sq = eval_b(mid).length_sq();
        if mid_sq < best_sq {
            best_sq = mid_sq;
        }
        // Only early-polish `sign_changes == 1` when BOTH Bernstein endpoints AND exact Horner
        // endpoint evaluations strictly straddle 0 WITH SAME SIGN AGREEMENT (defeats cancellation
        // noise at `p2 == p3` cusps AND inverted-sign brackets on near-zero sub-interval endpoints!)
        let strict_single_root = if sign_changes == 1
            && ((bc[0] < 0.0 && bc[5] > 0.0) || (bc[0] > 0.0 && bc[5] < 0.0))
        {
            let h_lo = eval_b(lo).dot(eval_bp(lo));
            let h_hi = eval_b(hi).dot(eval_bp(hi));
            (bc[0] < 0.0 && bc[5] > 0.0 && h_lo < 0.0 && h_hi > 0.0)
                || (bc[0] > 0.0 && bc[5] < 0.0 && h_lo > 0.0 && h_hi < 0.0)
        } else {
            false
        };
        if strict_single_root || (hi - lo) <= 1.0e-10 || depth >= 42 || sp + 2 > stack.len() {
            polish_bracket(lo, hi, &mut best_sq);
            continue;
        }
        // De Casteljau midpoint split of degree-5 Bernstein polynomial
        let mut t = bc;
        let mut left = [0.0_f64; 6];
        let mut right = [0.0_f64; 6];
        left[0] = t[0];
        right[5] = t[5];
        for r in 1..6 {
            for k in 0..(6 - r) {
                t[k] = 0.5 * (t[k] + t[k + 1]);
            }
            left[r] = t[0];
            right[5 - r] = t[5 - r];
        }
        stack[sp] = (mid, hi, right, depth + 1);
        stack[sp + 1] = (lo, mid, left, depth + 1);
        sp += 2;
    }

    if best_sq == 0.0 {
        return Ok(0.0);
    }
    let dist = (crate::det_f64::sqrt_f64(best_sq) * max_coord) * 2.0;
    require_finite(dist)?;
    Ok(dist)
}

/// Exact 2D horizontal `+x` ray-crossing winding contribution for a cubic Bézier curve,
/// partitioning `[0, 1]` at the exact `<= 2` `y`-extrema (`B'_y(t) = 0`) into `<= 3` strictly
/// `y`-monotonic sub-cubics and solving `B_y(t) = p.y` to machine precision via safeguarded
/// Newton + bisection. Overflow-safe up to `1e308` and exact across extreme aspect ratios.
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
    if p.y < y_min || p.y > y_max {
        return Ok(0);
    }

    // Independently normalize X and Y relative to query point `p` so extreme aspect ratios
    // (e.g. X ~ 1e16, Y ~ 1.0) NEVER shrink Y below machine epsilon!
    let half_shift = |v: Vec2| Vec2::new(0.5 * v.x - 0.5 * p.x, 0.5 * v.y - 0.5 * p.y);
    let h0 = half_shift(p0);
    let h1 = half_shift(p1);
    let h2 = half_shift(p2);
    let h3 = half_shift(p3);
    let max_y = abs_f64(h0.y)
        .max(abs_f64(h1.y))
        .max(abs_f64(h2.y))
        .max(abs_f64(h3.y));
    if max_y == 0.0 {
        return Ok(0);
    }
    let max_x = abs_f64(h0.x)
        .max(abs_f64(h1.x))
        .max(abs_f64(h2.x))
        .max(abs_f64(h3.x));
    let div_x = |v: f64| if max_x > 0.0 { v / max_x } else { 0.0 };
    let q0 = Vec2::new(div_x(h0.x), h0.y / max_y);
    let q1 = Vec2::new(div_x(h1.x), h1.y / max_y);
    let q2 = Vec2::new(div_x(h2.x), h2.y / max_y);
    let q3 = Vec2::new(div_x(h3.x), h3.y / max_y);

    // Cubic B(t) = ((a*t + b)*t + c)*t + d relative to query point p
    let ax = q3.x - 3.0 * q2.x + 3.0 * q1.x - q0.x;
    let bx = 3.0 * (q2.x - 2.0 * q1.x + q0.x);
    let cx = 3.0 * (q1.x - q0.x);
    let dx = q0.x;

    let ay = q3.y - 3.0 * q2.y + 3.0 * q1.y - q0.y;
    let by = 3.0 * (q2.y - 2.0 * q1.y + q0.y);
    let cy = 3.0 * (q1.y - q0.y);
    let dy = q0.y;

    let eval_x = |t: f64| ((ax * t + bx) * t + cx) * t + dx;
    let eval_y = |t: f64| ((ay * t + by) * t + cy) * t + dy;
    let eval_yp = |t: f64| (3.0 * ay * t + 2.0 * by) * t + cy;

    // Split [0, 1] at exact y-extrema roots of 3*ay*t^2 + 2*by*t + cy = 0
    // using cancellation-free Citardauq quadratic formula.
    let mut splits = [0.0_f64; 4];
    let mut n_splits = 1usize;
    splits[0] = 0.0;

    let qa = 3.0 * ay;
    let qb = 2.0 * by;
    let qc = cy;
    let mut roots = [0.0_f64; 2];
    let mut n_roots = 0usize;
    if abs_f64(qa) > 1.0e-15 {
        let disc = qb * qb - 4.0 * qa * qc;
        if disc >= 0.0 {
            let sd = crate::det_f64::sqrt_f64(disc);
            let q = -0.5 * (qb + if qb >= 0.0 { sd } else { -sd });
            let r1 = q / qa;
            if r1 > 0.0 && r1 < 1.0 {
                roots[n_roots] = r1;
                n_roots += 1;
            }
            if abs_f64(q) > 1.0e-30 {
                let r2 = qc / q;
                if r2 > 0.0 && r2 < 1.0 && (n_roots == 0 || abs_f64(r2 - roots[0]) > 1.0e-14) {
                    roots[n_roots] = r2;
                    n_roots += 1;
                }
            }
        }
    } else if abs_f64(qb) > 1.0e-15 {
        let r = -qc / qb;
        if r > 0.0 && r < 1.0 {
            roots[0] = r;
            n_roots = 1;
        }
    }
    if n_roots == 2 && roots[0] > roots[1] {
        roots.swap(0, 1);
    }
    for &r in &roots[..n_roots] {
        splits[n_splits] = r;
        n_splits += 1;
    }
    splits[n_splits] = 1.0;
    n_splits += 1;

    let mut w_sum = 0i32;
    for seg in 0..(n_splits - 1) {
        let ta = splits[seg];
        let tb = splits[seg + 1];
        let ya = if seg == 0 { q0.y } else { eval_y(ta) };
        let yb = if seg + 1 == n_splits - 1 { q3.y } else { eval_y(tb) };

        // Standard half-open Jordan crossing rule on strictly y-monotonic sub-interval:
        // Upward: ya <= 0 < yb (+1); Downward: ya > 0 >= yb (-1).
        let dir = if ya <= 0.0 && yb > 0.0 {
            1i32
        } else if ya > 0.0 && yb <= 0.0 {
            -1i32
        } else {
            continue;
        };

        // Exact monotone root solve for eval_y(t) = 0 on [ta, tb]
        let mut lo = ta;
        let mut hi = tb;
        let mut ylo = ya;
        let mut t = if abs_f64(yb - ya) > 1.0e-30 {
            ta + (tb - ta) * (-ya / (yb - ya))
        } else {
            0.5 * (ta + tb)
        };
        t = t.clamp(lo, hi);
        for _ in 0..56 {
            let yt = eval_y(t);
            if abs_f64(yt) <= 1.0e-15 || (hi - lo) <= 1.0e-15 {
                break;
            }
            if (ylo <= 0.0 && yt <= 0.0) || (ylo > 0.0 && yt > 0.0) {
                lo = t;
                ylo = yt;
            } else {
                hi = t;
            }
            let yp = eval_yp(t);
            let next = if abs_f64(yp) > 1.0e-15 {
                t - yt / yp
            } else {
                0.5 * (lo + hi)
            };
            if next > lo && next < hi {
                t = next;
            } else {
                t = 0.5 * (lo + hi);
            }
        }
        if eval_x(t) > 0.0 {
            w_sum += dir;
        }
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

#[cfg(test)]
mod round3_sdf_tests {
    use super::*;

    #[test]
    fn cubic_bezier_cusp_flo_zero_does_not_discard_interior_minimum() {
        // Exact Round 3 counterexample: p0 == p1 => E'(0) == 0.0, sign_changes == 1.
        // True minimum distance is ~0.44515091 at t ~ 0.2338 (NOT endpoint distance 1.0!).
        let d = sdf_cubic_bezier_2d_f64(
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 1.0),
            Vec2::new(0.0, 1.0),
            Vec2::new(-2.0, -5.0),
            Vec2::new(-10.0, 0.0),
        )
        .expect("cubic bezier sdf");
        assert!(
            (d - 0.44515091).abs() < 1.0e-5,
            "Expected interior minimum ~0.44515091, got {d}"
        );
    }

    #[test]
    fn cubic_bezier_degenerate_zero_bernstein_terminates_immediately() {
        // Constant cubic (p0==p1==p2==p3) produces init_bern = [0; 6] (`sign_changes == 0`).
        // Must prune immediately without exponential 2^42 subdivision!
        let d_pt = sdf_cubic_bezier_2d_f64(
            Vec2::new(3.0, 4.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 0.0),
        )
        .expect("degenerate point cubic bezier sdf");
        assert!((d_pt - 5.0).abs() < 1.0e-12, "Expected distance 5.0, got {d_pt}");

        // Endpoint orthogonal tangent (`bc[0] == 0.0`, all remaining `bc[k] > 0.0`):
        let d_orth = sdf_cubic_bezier_2d_f64(
            Vec2::new(0.0, 5.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(2.0, 0.0),
            Vec2::new(3.0, 0.0),
        )
        .expect("orthogonal tangent cubic bezier sdf");
        assert!((d_orth - 5.0).abs() < 1.0e-12, "Expected distance 5.0, got {d_orth}");
    }

    #[test]
    fn per_corner_rounded_rect_near_1e308_arc_dist_does_not_overflow() {
        // Exact Round 3 counterexample: 1e308 coordinates must not overflow arc_dist to +Inf!
        let d = sdf_rounded_rect_2d_per_corner_f64(
            Vec2::new(0.7e308, 0.7e308),
            Vec2::new(0.9e308, 0.9e308),
            [0.0, 1.75e308, 0.0, 0.0],
        )
        .expect("per-corner rounded rect sdf");
        assert!(d.is_finite() && d > 0.0, "expected finite positive outside distance, got {d}");
        // True distance = (sqrt((0.7 - (-0.85))^2 + (0.7 - (-0.85))^2) - 1.75) * 1e308 ≈ 4.420310e307
        let expected = (1.55_f64 * core::f64::consts::SQRT_2 - 1.75) * 1.0e308;
        let rel_err = abs_f64(d - expected) / expected;
        assert!(
            rel_err < 1.0e-12,
            "Expected ~{expected:.6e}, got {d:.6e} (rel_err={rel_err:.3e})"
        );
    }

    #[test]
    fn round4_sdf_extreme_scales_subnormals_and_cusp_precision() {
        // DEF-R4-01a: 1e300 query vs 1e-20 box must NOT return NaN!
        let d_big = sdf_rounded_rect_2d_per_corner_f64(
            Vec2::new(1.0e300, 1.0e300),
            Vec2::new(1.0e-20, 1.0e-20),
            [0.0; 4],
        )
        .expect("1e300 vs 1e-20 sdf");
        let exp_big = core::f64::consts::SQRT_2 * 1.0e300;
        assert!(d_big.is_finite() && abs_f64(d_big - exp_big) / exp_big < 1.0e-12, "got {d_big}");

        // DEF-R4-01b: 1e-40 scale invariance (no 1e-30 cutoff distortion!)
        let d_tiny = sdf_rounded_rect_2d_per_corner_f64(
            Vec2::ZERO,
            Vec2::new(1.0e-40, 1.0e-40),
            [0.0; 4],
        )
        .expect("1e-40 center sdf");
        assert!(abs_f64(d_tiny - (-1.0e-40)) < 1.0e-52, "Expected -1e-40, got {d_tiny:.6e}");

        let d_tiny_arc = sdf_rounded_rect_2d_per_corner_f64(
            Vec2::new(0.8e-40, 0.8e-40),
            Vec2::new(1.0e-40, 1.0e-40),
            [1.0e-40; 4],
        )
        .expect("1e-40 rounded sdf");
        let exp_arc = (0.8 * core::f64::consts::SQRT_2 - 1.0) * 1.0e-40;
        assert!(abs_f64(d_tiny_arc - exp_arc) / exp_arc < 1.0e-12, "Expected {exp_arc:.6e}, got {d_tiny_arc:.6e}");

        // DEF-R4-02: Subnormal (< 5.56e-309) cubic Bezier SDF & winding must NOT overflow 1.0/s to NaN!
        let d_sub = sdf_cubic_bezier_2d_f64(
            Vec2::ZERO,
            Vec2::new(1.0e-310, 0.0),
            Vec2::new(1.0e-310, 1.0e-310),
            Vec2::new(2.0e-310, 1.0e-310),
            Vec2::new(2.0e-310, 0.0),
        )
        .expect("subnormal cubic sdf");
        assert!(abs_f64(d_sub - 1.0e-310) / 1.0e-310 < 1.0e-10, "Expected 1e-310, got {d_sub:.6e}");
        let w_sub = winding_cubic_bezier_2d_f64(
            Vec2::new(0.5e-310, 0.5e-310),
            Vec2::new(1.0e-310, 0.0),
            Vec2::new(1.0e-310, 0.3e-310),
            Vec2::new(1.0e-310, 0.7e-310),
            Vec2::new(1.0e-310, 1.0e-310),
        )
        .expect("subnormal cubic winding");
        assert_eq!(w_sub, 1, "Expected winding 1 for subnormal curve");

        // DEF-R4-03: Interior semicubical cusp & triple control point converge to machine precision!
        let d_cusp = sdf_cubic_bezier_2d_f64(
            Vec2::new(0.0, 1.0e-10),
            Vec2::new(-1.0, 1.0),
            Vec2::new(1.0, -1.0 / 3.0),
            Vec2::new(-1.0, -1.0 / 3.0),
            Vec2::new(1.0, 1.0),
        )
        .expect("cusp sdf");
        assert!(d_cusp < 2.0e-15, "Interior semicubical cusp distance must be ~1e-15, got {d_cusp:.6e}");

        let d_triple = sdf_cubic_bezier_2d_f64(
            Vec2::new(1.0, 0.0),
            Vec2::ZERO,
            Vec2::ZERO,
            Vec2::ZERO,
            Vec2::new(1.0e11, 0.0),
        )
        .expect("triple control point sdf");
        assert!(d_triple < 1.0e-4, "Point on triple-control-point curve must have ~0 dist, got {d_triple:.6e}");

        // DEF-R5-A2-01: p2 == p3 endpoint cusp with power-basis cancellation noise in init_bern[5]
        let d_end_cusp = sdf_cubic_bezier_2d_f64(
            Vec2::ZERO,
            Vec2::new(3.0, 3.0),
            Vec2::new(-3.0, -3.0),
            Vec2::new(1.0, -5.0),
            Vec2::new(1.0, -5.0),
        )
        .expect("p2==p3 endpoint cusp sdf");
        assert!(
            abs_f64(d_end_cusp - 0.492031) < 1.0e-4,
            "p2==p3 endpoint cusp must find interior minimum ~0.492031, got {d_end_cusp}"
        );

        // Round 6: Inverted Bernstein vs Horner endpoint signs at sub-interval [0.5, 1.0] must NOT
        // early-polish with flipped sign bracket!
        let d_inv_sign = sdf_cubic_bezier_2d_f64(
            Vec2::new(-1.25591342401853, -2.1375425025651085),
            Vec2::new(3.151662182781294, 9.87594307566945),
            Vec2::new(-1.0265528166983895, -9.293310794308745),
            Vec2::new(-0.9769109976778836, -1.5213267509598722),
            Vec2::new(-0.9769109976778836, -1.5213267509598722),
        )
        .expect("inverted sign cusp sdf");
        assert!(
            abs_f64(d_inv_sign - 0.30301890) < 1.0e-5,
            "Inverted Bernstein/Horner sign bracket must subdivide to true minimum ~0.30301890, got {d_inv_sign:.8}"
        );
    }
}
