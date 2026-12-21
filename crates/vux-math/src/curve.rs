//! All 8 VUX-EQ parametric 3D curves, exact Wang's formula, adaptive De Casteljau
//! flattening with Wang chunking (`D_max = 16`), Cox-de Boor clamped NURBS with verified
//! partition of unity, superellipse bounded half-octant parameterization, centripetal
//! Catmull-Rom with coincident-point guard, and positive-weight perspective frustum clipping.

#[cfg(feature = "alloc")]
use alloc::vec::Vec;

use crate::det_f64::{
    TAU, abs_f64, ceil_f64, copysign_f64, hypot_f64, pow_f64, require_finite, sincos_f64, sqrt_f64,
};
use crate::error::VuxError;
use crate::vec::Vec3;

/// Maximum fixed-stack subdivision depth for adaptive De Casteljau flattening.
pub const FLATTEN_MAX_DEPTH_F64: u8 = 16;

/// Signed power `spow(x, e) = sgn(x) * |x|^e` with `spow(0, e) = 0`.
#[inline]
pub fn spow_f64(x: f64, e: f64) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    copysign_f64(pow_f64(abs_f64(x), e), x)
}

/// 1. Parametric 3D Line Segment `L(t) = (1-t) P0 + t P1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line3 {
    pub p0: Vec3,
    pub p1: Vec3,
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
pub type Line3D = Line3;

impl Line3 {
    #[inline]
    pub const fn new(p0: Vec3, p1: Vec3) -> Self {
        Self { p0, p1 }
    }

    pub fn evaluate(&self, t: f64) -> Result<Vec3, VuxError> {
        self.p0.require_finite()?;
        self.p1.require_finite()?;
        require_finite(t)?;
        let d = self.p1 - self.p0;
        if d.length() <= 1.0e-15 {
            return Ok(self.p0);
        }
        Ok(self.p0 + d * t)
    }
}

/// 2. Parametric 3D Quadratic Bézier curve `B_2(t)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuadBezier3 {
    pub p0: Vec3,
    pub p1: Vec3,
    pub p2: Vec3,
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
pub type QuadBezier3D = QuadBezier3;

impl QuadBezier3 {
    #[inline]
    pub const fn new(p0: Vec3, p1: Vec3, p2: Vec3) -> Self {
        Self { p0, p1, p2 }
    }

    pub fn evaluate(&self, t: f64) -> Result<Vec3, VuxError> {
        self.p0.require_finite()?;
        self.p1.require_finite()?;
        self.p2.require_finite()?;
        require_finite(t)?;
        let u = 1.0 - t;
        Ok(self.p0 * (u * u) + self.p1 * (2.0 * u * t) + self.p2 * (t * t))
    }

    /// Exact De Casteljau split at parameter `t`.
    #[inline]
    pub fn split(&self, t: f64) -> (Self, Self) {
        let m01 = self.p0.lerp(self.p1, t);
        let m12 = self.p1.lerp(self.p2, t);
        let m012 = m01.lerp(m12, t);
        (
            Self::new(self.p0, m01, m012),
            Self::new(m012, m12, self.p2),
        )
    }

    /// Exact sub-segment on `[t0, t1]` via two De Casteljau splits.
    #[inline]
    pub fn subsegment(&self, t0: f64, t1: f64) -> Self {
        let (_, right) = self.split(t0);
        let denom = 1.0 - t0;
        if denom <= 1.0e-15 {
            return Self::new(self.p2, self.p2, self.p2);
        }
        let u = (t1 - t0) / denom;
        let (seg, _) = right.split(u);
        seg
    }
}

/// 3. Parametric 3D Cubic Bézier curve `B_3(t)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier3 {
    pub p0: Vec3,
    pub p1: Vec3,
    pub p2: Vec3,
    pub p3: Vec3,
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
pub type CubicBezier3D = CubicBezier3;

impl CubicBezier3 {
    #[inline]
    pub const fn new(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3) -> Self {
        Self { p0, p1, p2, p3 }
    }

    pub fn evaluate(&self, t: f64) -> Result<Vec3, VuxError> {
        self.p0.require_finite()?;
        self.p1.require_finite()?;
        self.p2.require_finite()?;
        self.p3.require_finite()?;
        require_finite(t)?;
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        Ok(self.p0 * (u2 * u)
            + self.p1 * (3.0 * u2 * t)
            + self.p2 * (3.0 * u * t2)
            + self.p3 * (t2 * t))
    }

    /// Exact De Casteljau split at parameter `t`.
    #[inline]
    pub fn split(&self, t: f64) -> (Self, Self) {
        let m01 = self.p0.lerp(self.p1, t);
        let m12 = self.p1.lerp(self.p2, t);
        let m23 = self.p2.lerp(self.p3, t);
        let m012 = m01.lerp(m12, t);
        let m123 = m12.lerp(m23, t);
        let m0123 = m012.lerp(m123, t);
        (
            Self::new(self.p0, m01, m012, m0123),
            Self::new(m0123, m123, m23, self.p3),
        )
    }

    /// Exact sub-segment on `[t0, t1]` via two De Casteljau splits.
    #[inline]
    pub fn subsegment(&self, t0: f64, t1: f64) -> Self {
        let (_, right) = self.split(t0);
        let denom = 1.0 - t0;
        if denom <= 1.0e-15 {
            return Self::new(self.p3, self.p3, self.p3, self.p3);
        }
        let u = (t1 - t0) / denom;
        let (seg, _) = right.split(u);
        seg
    }
}

/// 4. Rational Quadratic Conic Arc in 3D (`w0, w1, w2 > 0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RationalConicArc3 {
    pub p0: Vec3,
    pub p1: Vec3,
    pub p2: Vec3,
    pub w0: f64,
    pub w1: f64,
    pub w2: f64,
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
pub type RationalArc3D = RationalConicArc3;

impl RationalConicArc3 {
    #[inline]
    pub const fn new(p0: Vec3, p1: Vec3, p2: Vec3, w0: f64, w1: f64, w2: f64) -> Self {
        Self {
            p0,
            p1,
            p2,
            w0,
            w1,
            w2,
        }
    }

    pub fn evaluate(&self, t: f64) -> Result<Vec3, VuxError> {
        self.p0.require_finite()?;
        self.p1.require_finite()?;
        self.p2.require_finite()?;
        require_finite(self.w0)?;
        require_finite(self.w1)?;
        require_finite(self.w2)?;
        require_finite(t)?;
        if self.w0 <= 0.0 || self.w1 <= 0.0 || self.w2 <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        let u = 1.0 - t;
        let b0 = u * u * self.w0;
        let b1 = 2.0 * u * t * self.w1;
        let b2 = t * t * self.w2;
        let denom = b0 + b1 + b2;
        if denom <= 0.0 || !denom.is_finite() {
            return Err(VuxError::SingularTransform);
        }
        Ok((self.p0 * b0 + self.p1 * b1 + self.p2 * b2) / denom)
    }

    /// Conic invariant `sigma = w1^2 / (w0 * w2)` (`< 1` ellipse, `= 1` parabola, `> 1` hyperbola).
    #[inline]
    pub fn conic_invariant(&self) -> Result<f64, VuxError> {
        require_finite(self.w0)?;
        require_finite(self.w1)?;
        require_finite(self.w2)?;
        if self.w0 <= 0.0 || self.w1 <= 0.0 || self.w2 <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok((self.w1 * self.w1) / (self.w0 * self.w2))
    }
}

/// Maximum supported NURBS degree for stack-only `#![no_std]` Cox-de Boor evaluation.
pub const MAX_NURBS_DEGREE: usize = 16;

/// 5. Clamped Rational B-Spline (NURBS) curve slice reference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NurbsCurve3<'a> {
    pub ctrl: &'a [Vec3],
    pub weights: &'a [f64],
    pub knots: &'a [f64],
    pub degree: usize,
}

impl<'a> NurbsCurve3<'a> {
    #[inline]
    pub const fn new(
        ctrl: &'a [Vec3],
        weights: &'a [f64],
        knots: &'a [f64],
        degree: usize,
    ) -> Self {
        Self {
            ctrl,
            weights,
            knots,
            degree,
        }
    }

    #[inline]
    pub fn evaluate(&self, u: f64) -> Result<Vec3, VuxError> {
        eval_nurbs_clamped(self.ctrl, self.weights, self.knots, self.degree, u)
    }
}

/// Validates clamped knot vector preconditions (`VUX-SPEC-01` §4.1.4):
/// - `degree >= 1 && degree <= MAX_NURBS_DEGREE`
/// - `ctrl_len > degree` and `knots.len() == ctrl_len + degree + 1`
/// - All knots finite and non-decreasing
/// - Clamped ends: `u_0 == ... == u_p < u_{n+1} == ... == u_{n+p+1}`
/// - Every interior knot has multiplicity `<= degree`
pub fn validate_clamped_knots(
    ctrl_len: usize,
    knots: &[f64],
    degree: usize,
) -> Result<(), VuxError> {
    if degree == 0 || degree > MAX_NURBS_DEGREE || ctrl_len <= degree {
        return Err(VuxError::InvalidKnotVector);
    }
    let expected_knots = ctrl_len
        .checked_add(degree)
        .and_then(|v| v.checked_add(1))
        .ok_or(VuxError::InvalidKnotVector)?;
    if knots.len() != expected_knots {
        return Err(VuxError::InvalidKnotVector);
    }
    let mut i = 0;
    while i < knots.len() {
        require_finite(knots[i])?;
        if i > 0 && knots[i] < knots[i - 1] {
            return Err(VuxError::InvalidKnotVector);
        }
        i += 1;
    }
    let n = ctrl_len - 1;
    // Clamped start u_0 == ... == u_p
    let u_start = knots[0];
    let mut k = 1;
    while k <= degree {
        if knots[k] != u_start {
            return Err(VuxError::InvalidKnotVector);
        }
        k += 1;
    }
    // Clamped end u_{n+1} == ... == u_{n+p+1}
    let u_end = knots[n + 1];
    if u_end <= u_start {
        return Err(VuxError::InvalidKnotVector);
    }
    let mut k2 = n + 2;
    while k2 <= n + degree + 1 {
        if knots[k2] != u_end {
            return Err(VuxError::InvalidKnotVector);
        }
        k2 += 1;
    }
    // Strict interior knot multiplicity <= degree (and strictly inside (u_start, u_end))
    let mut idx = degree + 1;
    while idx <= n {
        if knots[idx] <= u_start || knots[idx] >= u_end {
            return Err(VuxError::InvalidKnotVector);
        }
        let val = knots[idx];
        let mut mult = 1usize;
        while idx + mult <= n && knots[idx + mult] == val {
            mult += 1;
        }
        if mult > degree {
            return Err(VuxError::InvalidKnotVector);
        }
        idx += mult;
    }
    Ok(())
}

/// Evaluates the `degree + 1` non-zero Cox-de Boor basis functions `N_{span-p+j, p}(u)`
/// (remediated `N_{i+1, k-1}` second factor, partition of unity `sum N == 1.0`).
///
/// Returns `(span_idx, basis_array)` where `basis_array[j]` corresponds to control point
/// `span_idx - degree + j` for `j in 0..=degree`.
pub fn eval_nurbs_basis(
    ctrl_len: usize,
    knots: &[f64],
    degree: usize,
    u: f64,
) -> Result<(usize, [f64; MAX_NURBS_DEGREE + 1]), VuxError> {
    validate_clamped_knots(ctrl_len, knots, degree)?;
    require_finite(u)?;
    let n = ctrl_len - 1;
    let u_min = knots[degree];
    let u_max = knots[n + 1];
    if u < u_min || u > u_max {
        return Err(VuxError::InvalidKnotVector);
    }

    // Locate unique knot span `s` such that knots[s] <= u < knots[s+1],
    // or `s = n` when `u == u_max` (handling right-endpoint closure cleanly).
    let span = if u == u_max {
        n
    } else {
        let mut lo = degree;
        let mut hi = n + 1;
        let mut mid = (lo + hi) / 2;
        while u < knots[mid] || u >= knots[mid + 1] {
            if u < knots[mid] {
                hi = mid;
            } else {
                lo = mid;
            }
            mid = (lo + hi) / 2;
        }
        mid
    };

    // Standard triangular Cox-de Boor recurrence (equivalent to recursive N_{i,k} with N_{i+1,k-1}).
    let mut basis = [0.0f64; MAX_NURBS_DEGREE + 1];
    let mut left = [0.0f64; MAX_NURBS_DEGREE + 1];
    let mut right = [0.0f64; MAX_NURBS_DEGREE + 1];
    basis[0] = 1.0;

    let mut j = 1usize;
    while j <= degree {
        left[j] = u - knots[span + 1 - j];
        right[j] = knots[span + j] - u;
        let mut saved = 0.0;
        let mut r = 0usize;
        while r < j {
            let denom = right[r + 1] + left[j - r];
            let temp = if denom == 0.0 { 0.0 } else { basis[r] / denom };
            basis[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
            r += 1;
        }
        basis[j] = saved;
        j += 1;
    }

    Ok((span, basis))
}

/// Evaluates a clamped 3D NURBS curve at parameter `u in [knots[p], knots[n+1]]`.
pub fn eval_nurbs_clamped(
    ctrl: &[Vec3],
    weights: &[f64],
    knots: &[f64],
    degree: usize,
    u: f64,
) -> Result<Vec3, VuxError> {
    if ctrl.len() != weights.len() {
        return Err(VuxError::InvalidDimension);
    }
    for (p, &w) in ctrl.iter().zip(weights.iter()) {
        p.require_finite()?;
        require_finite(w)?;
        if w <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
    }
    let (span, basis) = eval_nurbs_basis(ctrl.len(), knots, degree, u)?;

    let mut num = Vec3::ZERO;
    let mut den = 0.0;
    let mut j = 0usize;
    while j <= degree {
        let idx = span - degree + j;
        let bw = basis[j] * weights[idx];
        num = num + ctrl[idx] * bw;
        den += bw;
        j += 1;
    }
    if den <= 0.0 || !den.is_finite() {
        return Err(VuxError::SingularTransform);
    }
    Ok(num / den)
}

/// 6. 3D-Embedded Superellipse Curve in orthonormal frame `(center, e1, e2)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Superellipse3 {
    pub center: Vec3,
    pub e1: Vec3,
    pub e2: Vec3,
    pub a: f64,
    pub b: f64,
    pub eps: f64,
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
pub type Superellipse3D = Superellipse3;

impl Superellipse3 {
    #[inline]
    pub const fn new(center: Vec3, e1: Vec3, e2: Vec3, a: f64, b: f64, eps: f64) -> Self {
        Self {
            center,
            e1,
            e2,
            a,
            b,
            eps,
        }
    }

    fn validate(&self) -> Result<(), VuxError> {
        self.center.require_finite()?;
        self.e1.require_finite()?;
        self.e2.require_finite()?;
        require_finite(self.a)?;
        require_finite(self.b)?;
        require_finite(self.eps)?;
        if self.a <= 0.0 || self.b <= 0.0 || self.eps <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(())
    }

    /// Evaluates the superellipse via angular parameterization `theta in [0, 2*pi]`.
    pub fn eval_angle(&self, theta: f64) -> Result<Vec3, VuxError> {
        self.validate()?;
        require_finite(theta)?;
        let (s, c) = sincos_f64(theta);
        let x = self.a * spow_f64(c, self.eps);
        let y = self.b * spow_f64(s, self.eps);
        Ok(self.center + self.e1 * x + self.e2 * y)
    }

    /// Bounded-derivative half-octant evaluation (`VUX-SPEC-01` §4.1.5):
    ///
    /// - For convex curves `eps in (0, 2]`, parameterizes each of the 8 half-octants over
    ///   `u in [0, 2^(-eps/2)]` with `x = a*u, y = b*(1 - u^(2/eps))^(eps/2)` so
    ///   `|dy/du| <= b/a` uniformly for ALL `eps in (0, 2]` (no axis derivative blow-up!).
    /// - For non-convex star curves `eps > 2`, uses angular parameterization `theta = 2*pi*t`
    ///   which has bounded derivative `<= eps`.
    pub fn eval_bounded(&self, t: f64) -> Result<Vec3, VuxError> {
        self.validate()?;
        require_finite(t)?;
        if self.eps > 2.0 {
            return self.eval_angle(t * TAU);
        }
        // Map t in [0, 1] across 8 symmetric half-octants covering the closed curve counter-clockwise.
        let t_clamped = t.clamp(0.0, 1.0);
        let oct_f = t_clamped * 8.0;
        let oct = if oct_f >= 8.0 { 7usize } else { oct_f as usize };
        let local = oct_f - (oct as f64); // in [0, 1]
        let u_max = pow_f64(2.0, -0.5 * self.eps);
        let u = if (oct & 1) == 0 {
            local * u_max
        } else {
            (1.0 - local) * u_max
        };
        let p = 2.0 / self.eps;
        let inner = 1.0 - pow_f64(u, p);
        let v = if inner <= 0.0 {
            0.0
        } else {
            pow_f64(inner, 0.5 * self.eps)
        };
        // Exact CCW traversal across all 8 half-octants starting at (a, 0):
        // oct 0: (v, u) in Q1 (+x, +y), oct 1: (u, v) in Q1
        // oct 2: (-u, v) in Q2,         oct 3: (-v, u) in Q2
        // oct 4: (-v, -u) in Q3,        oct 5: (-u, -v) in Q3
        // oct 6: (u, -v) in Q4,         oct 7: (v, -u) in Q4
        let (nx, ny) = match oct {
            0 => (v, u),
            1 => (u, v),
            2 => (-u, v),
            3 => (-v, u),
            4 => (-v, -u),
            5 => (-u, -v),
            6 => (u, -v),
            _ => (v, -u),
        };
        Ok(self.center + self.e1 * (self.a * nx) + self.e2 * (self.b * ny))
    }

    /// Evaluates the exact bounded half-octant `(x, y)` pair for `u in [0, 2^(-eps/2)]` (`eps <= 2`).
    pub fn eval_half_octant_xy(&self, u: f64) -> Result<(f64, f64), VuxError> {
        self.validate()?;
        require_finite(u)?;
        if self.eps > 2.0 {
            return Err(VuxError::InvalidDimension);
        }
        let u_max = pow_f64(2.0, -0.5 * self.eps);
        if u < 0.0 || u > u_max + 1.0e-12 {
            return Err(VuxError::InvalidDimension);
        }
        let uc = if u > u_max { u_max } else { u };
        let inner = 1.0 - pow_f64(uc, 2.0 / self.eps);
        let y = if inner <= 0.0 {
            0.0
        } else {
            self.b * pow_f64(inner, 0.5 * self.eps)
        };
        Ok((self.a * uc, y))
    }
}

/// 7. Tapered 3D Circular Helix `H(t)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Helix3 {
    pub center: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub w: Vec3,
    pub r0: f64,
    pub r1: f64,
    pub omega: f64,
    pub phi0: f64,
    pub h0: f64,
    pub pitch: f64,
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
pub type Helix3D = Helix3;

impl Helix3 {
    pub fn evaluate(&self, t: f64) -> Result<Vec3, VuxError> {
        self.center.require_finite()?;
        self.u.require_finite()?;
        self.v.require_finite()?;
        self.w.require_finite()?;
        require_finite(self.r0)?;
        require_finite(self.r1)?;
        require_finite(self.omega)?;
        require_finite(self.phi0)?;
        require_finite(self.h0)?;
        require_finite(self.pitch)?;
        require_finite(t)?;
        if self.r0 < 0.0 || self.r1 < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        let r = self.r0 + (self.r1 - self.r0) * t;
        let (s, c) = sincos_f64(self.omega * t + self.phi0);
        Ok(self.center + (self.u * c + self.v * s) * r + self.w * (self.h0 + self.pitch * t))
    }

    /// Exact analytical second-derivative supremum `sup_{t in [0,1]} ||H''(t)||_2`.
    pub fn second_deriv_bound(&self) -> Result<f64, VuxError> {
        require_finite(self.r0)?;
        require_finite(self.r1)?;
        require_finite(self.omega)?;
        if self.r0 < 0.0 || self.r1 < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        let r_max = if self.r0 >= self.r1 {
            self.r0
        } else {
            self.r1
        };
        let dr = abs_f64(self.r1 - self.r0);
        let aw = abs_f64(self.omega);
        Ok(hypot_f64(r_max * aw * aw, 2.0 * dr * aw))
    }
}

/// 8. Centripetal Catmull-Rom Spline (`alpha = 0.5`, Yuksel et al. 2011) with coincident-point guard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CatmullRom3 {
    pub p0: Vec3,
    pub p1: Vec3,
    pub p2: Vec3,
    pub p3: Vec3,
}

impl CatmullRom3 {
    #[inline]
    pub const fn new(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3) -> Self {
        Self { p0, p1, p2, p3 }
    }

    #[inline]
    pub fn to_cubic_bezier(&self) -> Result<CubicBezier3, VuxError> {
        catmull_rom_centripetal(self.p0, self.p1, self.p2, self.p3)
    }

    #[inline]
    pub fn evaluate(&self, t: f64) -> Result<Vec3, VuxError> {
        self.to_cubic_bezier()?.evaluate(t)
    }
}

/// Converts a centripetal Catmull-Rom span `(p0, p1, p2, p3)` into an exact `CubicBezier3`.
///
/// Implements the coincident-point reflection guard (`VUX-SPEC-01` §4.1.7) so duplicate
/// control points (e.g., `p0 == p1 == p2`) never trigger `0 / 0 = NaN`.
pub fn catmull_rom_centripetal(
    mut p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    mut p3: Vec3,
) -> Result<CubicBezier3, VuxError> {
    p0.require_finite()?;
    p1.require_finite()?;
    p2.require_finite()?;
    p3.require_finite()?;

    const EPS0: f64 = 1.0e-12;
    let d2 = sqrt_f64((p2 - p1).length());
    if d2 <= EPS0 {
        return Ok(CubicBezier3::new(p1, p1, p1, p1));
    }

    let mut d1 = sqrt_f64((p1 - p0).length());
    if d1 <= EPS0 {
        p0 = p1 * 2.0 - p2;
        d1 = d2;
    }

    let mut d3 = sqrt_f64((p3 - p2).length());
    if d3 <= EPS0 {
        p3 = p2 * 2.0 - p1;
        d3 = d2;
    }

    let d1_2 = d1 * d1;
    let d2_2 = d2 * d2;
    let d3_2 = d3 * d3;

    let q1 = (p2 * d1_2 - p0 * d2_2 + p1 * (2.0 * d1_2 + 3.0 * d1 * d2 + d2_2))
        / (3.0 * d1 * (d1 + d2));
    let q2 = (p1 * d3_2 - p3 * d2_2 + p2 * (2.0 * d3_2 + 3.0 * d3 * d2 + d2_2))
        / (3.0 * d3 * (d3 + d2));

    Ok(CubicBezier3::new(p1, q1, q2, p2))
}

// ============================================================================
// Exact Wang's Formula & Adaptive De Casteljau Flattening (with Wang Chunking)
// ============================================================================

/// Exact Wang's formula segment count `N_2(tol)` for a quadratic Bézier (`VUX-SPEC-01` Thm 2.1).
pub fn wang_steps_quad(c: &QuadBezier3, tol: f64) -> Result<u32, VuxError> {
    c.p0.require_finite()?;
    c.p1.require_finite()?;
    c.p2.require_finite()?;
    require_finite(tol)?;
    if tol <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    // Quarter-scaled second difference `(p0 - 2*p1 + p2) / 4` never overflows for any finite f64.
    let d2_q = (c.p0 * 0.25 - c.p1 * 0.5) + c.p2 * 0.25;
    let mag_q = d2_q.length();
    if !mag_q.is_finite() {
        return Err(VuxError::DomainOverflow);
    }
    if mag_q == 0.0 {
        return Ok(1);
    }
    let ratio = mag_q / tol;
    if ratio.is_nan() {
        return Err(VuxError::DomainOverflow);
    }
    let n_f = ceil_f64(sqrt_f64(ratio));
    if n_f.is_nan() {
        return Err(VuxError::DomainOverflow);
    }
    if n_f <= 1.0 {
        Ok(1)
    } else if n_f >= u32::MAX as f64 {
        Ok(u32::MAX)
    } else {
        Ok(n_f as u32)
    }
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn wang_segments_quad(c: &QuadBezier3, tol: f64) -> Result<u32, VuxError> {
    wang_steps_quad(c, tol)
}

/// Exact Wang's formula segment count `N_3(tol)` for a cubic Bézier (`VUX-SPEC-01` Thm 2.1).
pub fn wang_steps_cubic(c: &CubicBezier3, tol: f64) -> Result<u32, VuxError> {
    c.p0.require_finite()?;
    c.p1.require_finite()?;
    c.p2.require_finite()?;
    c.p3.require_finite()?;
    require_finite(tol)?;
    if tol <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    // Quarter-scaled second differences never overflow for any finite f64;
    // `(0.75 * m) / tol == 3.0 * (m_q / tol)`.
    let d0_q = ((c.p0 * 0.25 - c.p1 * 0.5) + c.p2 * 0.25).length();
    let d1_q = ((c.p1 * 0.25 - c.p2 * 0.5) + c.p3 * 0.25).length();
    if !d0_q.is_finite() || !d1_q.is_finite() {
        return Err(VuxError::DomainOverflow);
    }
    let m_q = if d0_q >= d1_q { d0_q } else { d1_q };
    if m_q == 0.0 {
        return Ok(1);
    }
    let ratio = 3.0 * (m_q / tol);
    if ratio.is_nan() {
        return Err(VuxError::DomainOverflow);
    }
    let n_f = ceil_f64(sqrt_f64(ratio));
    if n_f.is_nan() {
        return Err(VuxError::DomainOverflow);
    }
    if n_f <= 1.0 {
        Ok(1)
    } else if n_f >= u32::MAX as f64 {
        Ok(u32::MAX)
    } else {
        Ok(n_f as u32)
    }
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn wang_segments_cubic(c: &CubicBezier3, tol: f64) -> Result<u32, VuxError> {
    wang_steps_cubic(c, tol)
}

/// Adaptive De Casteljau quadratic Bézier flattening (`#![no_std]` callback form) with
/// automatic Wang pre-chunking whenever `N_2(tol) > 2^16`.
pub fn flatten_quad_f64<F: FnMut(Vec3, Vec3)>(
    c: &QuadBezier3,
    tol: f64,
    mut emit: F,
) -> Result<usize, VuxError> {
    let n_wang = wang_steps_quad(c, tol)?;
    let max_per_chunk = 1u32 << FLATTEN_MAX_DEPTH_F64;
    let chunks = n_wang.div_ceil(max_per_chunk).max(1);
    let tol_4 = 4.0 * tol;
    let mut emitted = 0usize;

    let mut ci = 0u32;
    while ci < chunks {
        let sub = if chunks == 1 {
            *c
        } else {
            let t0 = (ci as f64) / (chunks as f64);
            let t1 = ((ci + 1) as f64) / (chunks as f64);
            c.subsegment(t0, t1)
        };
        let mut stack: [(QuadBezier3, u8); 17] = [(sub, 0); 17];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let (cur, depth) = stack[sp];
            let err4 = (cur.p0 - cur.p1 * 2.0 + cur.p2).length();
            if err4 <= tol_4 || depth >= FLATTEN_MAX_DEPTH_F64 {
                emit(cur.p0, cur.p2);
                emitted += 1;
            } else {
                let (left, right) = cur.split(0.5);
                stack[sp] = (right, depth + 1);
                sp += 1;
                stack[sp] = (left, depth + 1);
                sp += 1;
            }
        }
        ci += 1;
    }
    Ok(emitted)
}

/// Adaptive De Casteljau cubic Bézier flattening (`#![no_std]` callback form) with
/// automatic Wang pre-chunking whenever `N_3(tol) > 2^16` (preserving Theorem 1.1 error bound
/// even on pathological `10^10`-scale curves requiring `D_req = 19 > 16`).
pub fn flatten_cubic_f64<F: FnMut(Vec3, Vec3)>(
    c: &CubicBezier3,
    tol: f64,
    mut emit: F,
) -> Result<usize, VuxError> {
    let n_wang = wang_steps_cubic(c, tol)?;
    let max_per_chunk = 1u32 << FLATTEN_MAX_DEPTH_F64;
    let chunks = n_wang.div_ceil(max_per_chunk).max(1);
    let tol_4 = 4.0 * tol;
    let mut emitted = 0usize;

    let mut ci = 0u32;
    while ci < chunks {
        let sub = if chunks == 1 {
            *c
        } else {
            let t0 = (ci as f64) / (chunks as f64);
            let t1 = ((ci + 1) as f64) / (chunks as f64);
            c.subsegment(t0, t1)
        };
        let mut stack: [(CubicBezier3, u8); 17] = [(sub, 0); 17];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let (cur, depth) = stack[sp];
            let u = cur.p1 * 3.0 - cur.p0 * 2.0 - cur.p3;
            let v = cur.p2 * 3.0 - cur.p0 - cur.p3 * 2.0;
            let max_uv = {
                let lu = u.length();
                let lv = v.length();
                if lu >= lv { lu } else { lv }
            };
            if max_uv <= tol_4 || depth >= FLATTEN_MAX_DEPTH_F64 {
                emit(cur.p0, cur.p3);
                emitted += 1;
            } else {
                let (left, right) = cur.split(0.5);
                stack[sp] = (right, depth + 1);
                sp += 1;
                stack[sp] = (left, depth + 1);
                sp += 1;
            }
        }
        ci += 1;
    }
    Ok(emitted)
}

/// Allocates and returns the flattened polyline vertices for a quadratic Bézier (`alloc`).
#[cfg(feature = "alloc")]
pub fn flatten_quad_to_vec(c: &QuadBezier3, tol: f64) -> Result<Vec<Vec3>, VuxError> {
    let mut pts = Vec::new();
    flatten_quad_f64(c, tol, |a, b| {
        if pts.is_empty() {
            pts.push(a);
        }
        pts.push(b);
    })?;
    Ok(pts)
}

/// Allocates and returns the flattened polyline vertices for a cubic Bézier (`alloc`).
#[cfg(feature = "alloc")]
pub fn flatten_cubic_to_vec(c: &CubicBezier3, tol: f64) -> Result<Vec<Vec3>, VuxError> {
    let mut pts = Vec::new();
    flatten_cubic_f64(c, tol, |a, b| {
        if pts.is_empty() {
            pts.push(a);
        }
        pts.push(b);
    })?;
    Ok(pts)
}

// ============================================================================
// Theorem 1.1 Perspective Positive-Weight Frustum Clipping
// ============================================================================

/// Subdivides a view-space cubic Bézier via De Casteljau until EVERY emitted sub-segment
/// satisfies `min(p0.z, p1.z, p2.z, p3.z) >= z_near > 0`, discarding segments whose entire
/// control-hull lies strictly behind `z_near` (`max_i z_i < z_near`).
///
/// Guarantees strictly positive homogeneous perspective weights `w_i = z_i >= z_near > 0`
/// even on curves where `min_t z(t) >= z_near` yet a control point dips negative
/// (e.g., `z_ctrl = [1.0, -0.5, 1.0, 1.0]`, `z_near = 0.25`).
pub fn clip_cubic_positive_z<F: FnMut(CubicBezier3)>(
    c: &CubicBezier3,
    z_near: f64,
    max_depth: u8,
    mut emit: F,
) -> Result<usize, VuxError> {
    c.p0.require_finite()?;
    c.p1.require_finite()?;
    c.p2.require_finite()?;
    c.p3.require_finite()?;
    require_finite(z_near)?;
    if z_near <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    let cap = if max_depth > 24 { 24 } else { max_depth };
    let mut stack: [(CubicBezier3, u8); 25] = [(*c, 0); 25];
    let mut sp = 1usize;
    let mut count = 0usize;

    while sp > 0 {
        sp -= 1;
        let (cur, depth) = stack[sp];
        let min_z = cur
            .p0
            .z
            .min(cur.p1.z)
            .min(cur.p2.z)
            .min(cur.p3.z);
        let max_z = cur
            .p0
            .z
            .max(cur.p1.z)
            .max(cur.p2.z)
            .max(cur.p3.z);

        if max_z < z_near {
            // Entire convex hull is behind near plane -> cull cleanly.
            continue;
        }
        if min_z >= z_near {
            // All control weights strictly >= z_near > 0!
            emit(cur);
            count += 1;
            continue;
        }
        if depth >= cap {
            // Boundary crossing at max precision: clamp remaining near-plane control points >= z_near
            // only if at least one endpoint/interior is in front.
            let clamped = CubicBezier3::new(
                Vec3::new(cur.p0.x, cur.p0.y, cur.p0.z.max(z_near)),
                Vec3::new(cur.p1.x, cur.p1.y, cur.p1.z.max(z_near)),
                Vec3::new(cur.p2.x, cur.p2.y, cur.p2.z.max(z_near)),
                Vec3::new(cur.p3.x, cur.p3.y, cur.p3.z.max(z_near)),
            );
            emit(clamped);
            count += 1;
            continue;
        }
        let (left, right) = cur.split(0.5);
        stack[sp] = (right, depth + 1);
        sp += 1;
        stack[sp] = (left, depth + 1);
        sp += 1;
    }
    Ok(count)
}

/// Allocates and returns all positive-weight clipped sub-segments of a view-space cubic Bézier.
#[cfg(feature = "alloc")]
pub fn clip_cubic_positive_z_vec(
    c: &CubicBezier3,
    z_near: f64,
    max_depth: u8,
) -> Result<Vec<CubicBezier3>, VuxError> {
    let mut out = Vec::new();
    clip_cubic_positive_z(c, z_near, max_depth, |seg| out.push(seg))?;
    Ok(out)
}
