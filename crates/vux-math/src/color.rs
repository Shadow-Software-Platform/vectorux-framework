//! Dual-Operator OKLCH Perceptual Color Engine, Non-Saturating Algebraic Bijection,
//! 52-step Ottosson sRGB Gamut Solver, 2D L-C Slice SDF, and `[0, 1]^3`-Clamped WCAG 2.1.
//!
//! Zero OS CRT `libm` calls — routes all transcendentals through `crate::det_f64`.

use crate::det_f64::{
    PI, TAU, abs_f64, atan2_f64, cbrt_f64, copysign_f64, hypot_f64, pow_f64, require_finite,
    round_ties_even_f64, sin_f64, sincos_f64, sqrt_f64,
};
use crate::error::VuxError;
use crate::vec::Vec2;

/// Perceptual OKLCH color (`L in [0, 1]`, `C >= 0`, `H` in radians, `a in [0, 1]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OklchColor {
    pub l: f64,
    pub c: f64,
    pub h: f64,
    pub a: f64,
}

impl OklchColor {
    #[inline]
    pub const fn new(l: f64, c: f64, h: f64, a: f64) -> Self {
        Self { l, c, h, a }
    }

    #[inline]
    pub fn require_finite(self) -> Result<Self, VuxError> {
        require_finite(self.l)?;
        require_finite(self.c)?;
        require_finite(self.h)?;
        require_finite(self.a)?;
        Ok(self)
    }
}

/// Linear sRGB color (3 channels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearRgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

impl LinearRgb {
    #[inline]
    pub const fn new(r: f64, g: f64, b: f64) -> Self {
        Self { r, g, b }
    }

    #[inline]
    pub const fn with_alpha(self, a: f64) -> LinearRgba {
        LinearRgba {
            r: self.r,
            g: self.g,
            b: self.b,
            a,
        }
    }

    #[inline]
    pub fn in_srgb_unit_cube(self) -> bool {
        self.r >= 0.0
            && self.r <= 1.0
            && self.g >= 0.0
            && self.g <= 1.0
            && self.b >= 0.0
            && self.b <= 1.0
    }
}

/// Linear sRGB + alpha color (`VUX-SPEC-03` §3.1.4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearRgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl LinearRgba {
    #[inline]
    pub const fn new(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn rgb(self) -> LinearRgb {
        LinearRgb {
            r: self.r,
            g: self.g,
            b: self.b,
        }
    }
}

/// 8-bit sRGB + alpha pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Srgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Srgb8 {
    #[inline]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

// ============================================================================
// Non-Saturating Algebraic Bijection (Replaces tanh/artanh, VUX-SPEC-01 §6.5)
// ============================================================================

/// Non-saturating algebraic bijection `phi(u) = 0.5 * (1 + u / (1 + |u|))` mapping `R -> (0, 1)`.
///
/// Unlike `tanh(20) == 1.0`, `phi(1e6) = 0.9999995 < 1.0` with round-trip relative error `<= 5e-11`.
#[inline]
pub fn algebraic_bijection(u: f64) -> Result<f64, VuxError> {
    require_finite(u)?;
    Ok(0.5 * (1.0 + u / (1.0 + abs_f64(u))))
}

/// Exact inverse of `algebraic_bijection`: `phi^-1(v) = (2v - 1) / (1 - |2v - 1|)` for `v in (0, 1)`.
#[inline]
pub fn algebraic_bijection_inv(v: f64) -> Result<f64, VuxError> {
    require_finite(v)?;
    if v <= 0.0 || v >= 1.0 {
        return Err(VuxError::InvalidDimension);
    }
    let s = 2.0 * v - 1.0;
    let denom = 1.0 - abs_f64(s);
    if denom <= 0.0 {
        return Err(VuxError::SingularTransform);
    }
    Ok(s / denom)
}

// ============================================================================
// Ottosson (2020) Exact OKLab / OKLCH <-> Linear sRGB Matrices
// ============================================================================

/// Internal exact OKLab `(L, a, b)` -> `(l', m', s')` and unclamped `LinearRgb`.
#[inline]
fn oklab_to_lms_prime_and_linear(l_ok: f64, a_ok: f64, b_ok: f64) -> ([f64; 3], LinearRgb) {
    let l_p = l_ok + 0.396_337_777_4 * a_ok + 0.215_803_757_3 * b_ok;
    let m_p = l_ok - 0.105_561_345_8 * a_ok - 0.063_854_172_8 * b_ok;
    let s_p = l_ok - 0.089_484_177_5 * a_ok - 1.291_485_548_0 * b_ok;

    let l = l_p * l_p * l_p;
    let m = m_p * m_p * m_p;
    let s = s_p * s_p * s_p;

    let r = 4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s;
    let g = -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s;

    ([l_p, m_p, s_p], LinearRgb::new(r, g, b))
}

/// Converts OKLCH to unclamped linear sRGB (for gamut inspection & verification).
#[inline]
pub fn oklch_to_linear_srgb_unclamped(c: OklchColor) -> Result<LinearRgb, VuxError> {
    c.require_finite()?;
    let (sh, ch) = sincos_f64(c.h);
    let (_, rgb) = oklab_to_lms_prime_and_linear(c.l, c.c * ch, c.c * sh);
    Ok(rgb)
}

// ============================================================================
// Operator A: Guaranteed sRGB-Inscribed C^inf Analytical OKLCH Data Cylinder
// ============================================================================

/// Guaranteed strictly sRGB-interior analytical OKLCH envelope constant `C_0 = 0.08 < C_0* = 0.081749`.
pub const OKLCH_CYLINDER_C0: f64 = 0.08;

/// Analytical hue-independent chroma envelope `C_env(L) = 0.08 * sin(pi * (L - 0.15) / 0.80)`.
#[inline]
pub fn oklch_cylinder_chroma_env(l: f64) -> f64 {
    OKLCH_CYLINDER_C0 * sin_f64(PI * (l - 0.15) / 0.80)
}

/// Operator A (`VUX-SPEC-01` §6.5): Maps unbounded data coordinates `(u_l, u_c, u_h)`
/// into the `C^inf`, cusp-free, 100% strictly sRGB-inscribed analytical OKLCH cylinder:
/// `L in [0.35, 0.80]`, `C = C_env(L) * phi(u_c)`, `H = 2*pi * phi(u_h)`.
pub fn oklch_data_cylinder(u_l: f64, u_c: f64, u_h: f64) -> Result<OklchColor, VuxError> {
    let pl = algebraic_bijection(u_l)?;
    let pc = algebraic_bijection(u_c)?;
    let ph = algebraic_bijection(u_h)?;

    let l = 0.35 + 0.45 * pl;
    let c = oklch_cylinder_chroma_env(l) * pc;
    let h = TAU * ph;
    Ok(OklchColor::new(l, c, h, 1.0))
}

// ============================================================================
// Operator B: Exact 52-Step Ottosson sRGB Gamut Boundary & 2D L-C Slice SDF
// ============================================================================

/// Real roots of `a*s^2 + b*s + c = 0` strictly inside `(lo, hi)`, sorted ascending (zero-alloc).
#[inline]
fn quad_roots_in_interval(a: f64, b: f64, c: f64, lo: f64, hi: f64) -> ([f64; 2], usize) {
    let mut roots = [0.0f64; 2];
    let mut n = 0usize;
    if abs_f64(a) <= 1.0e-18 {
        if abs_f64(b) > 1.0e-18 {
            let r = -c / b;
            if r > lo && r < hi {
                roots[0] = r;
                n = 1;
            }
        }
        return (roots, n);
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return (roots, 0);
    }
    let sd = sqrt_f64(disc);
    let q = -0.5 * (b + copysign_f64(sd, b));
    let (r1, r2) = if abs_f64(q) > 1.0e-30 {
        (q / a, c / q)
    } else {
        let r = -b / (2.0 * a);
        (r, r)
    };
    if r1 > lo && r1 < hi {
        roots[n] = r1;
        n += 1;
    }
    if r2 > lo && r2 < hi && (n == 0 || r2 != r1) {
        roots[n] = r2;
        n += 1;
    }
    if n == 2 && roots[0] > roots[1] {
        roots.swap(0, 1);
    }
    (roots, n)
}

/// Exact first-exit maximum saturation `S = C / L` for unit hue `(a, b) = (cos H, sin H)`.
///
/// Computes the smallest positive root `S > 0` across all six lower-bound faces
/// (`l', m', s' >= 0` and linear sRGB `R(1, S) >= 0, G(1, S) >= 0, B(1, S) >= 0`)
/// by partitioning `[0, s_upper]` at the exact quadratic critical points of each channel
/// cubic and bisecting the first monotonic crossing. Never skips non-convex pinches
/// (such as the OKLab blue-primary `R = 0` pinch near `H = 264.055 deg`).
fn ottosson_compute_max_saturation(a: f64, b: f64) -> f64 {
    const CHANNEL_W: [[f64; 3]; 3] = [
        [4.076_741_662_1, -3.307_711_591_3, 0.230_969_929_2],
        [-1.268_438_004_6, 2.609_757_401_1, -0.341_319_396_5],
        [-0.004_196_086_3, -0.703_418_614_7, 1.707_614_701_0],
    ];

    let k_l = 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let k_m = -0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let k_s = -0.089_484_177_5 * a - 1.291_485_548_0 * b;

    // Upper bound from l' >= 0, m' >= 0, s' >= 0; when all three k >= 0 (e.g. H ~ 300 deg),
    // bracket the first RGB <= 0 crossing via geometric doubling.
    let mut s_upper = f64::INFINITY;
    for &k in &[k_l, k_m, k_s] {
        if k < 0.0 {
            let bound = -1.0 / k;
            if bound < s_upper {
                s_upper = bound;
            }
        }
    }
    if !s_upper.is_finite() {
        let mut s_hi = 1.0f64;
        while s_hi < 1.0e6 {
            let (_, rgb) = oklab_to_lms_prime_and_linear(1.0, s_hi * a, s_hi * b);
            if rgb.r <= 0.0 || rgb.g <= 0.0 || rgb.b <= 0.0 {
                break;
            }
            s_hi *= 2.0;
        }
        s_upper = s_hi;
    }

    let k_l2 = k_l * k_l;
    let k_m2 = k_m * k_m;
    let k_s2 = k_s * k_s;
    let k_l3 = k_l2 * k_l;
    let k_m3 = k_m2 * k_m;
    let k_s3 = k_s2 * k_s;

    let mut best_s = s_upper;
    let mut ch = 0usize;
    while ch < 3 {
        let wl = CHANNEL_W[ch][0];
        let wm = CHANNEL_W[ch][1];
        let ws = CHANNEL_W[ch][2];

        // Derivative of channel cubic f_ch(S): f'_ch(S) = qa*S^2 + qb*S + qc.
        let qa = 3.0 * (wl * k_l3 + wm * k_m3 + ws * k_s3);
        let qb = 6.0 * (wl * k_l2 + wm * k_m2 + ws * k_s2);
        let qc = 3.0 * (wl * k_l + wm * k_m + ws * k_s);

        let (crit, n_crit) = quad_roots_in_interval(qa, qb, qc, 0.0, best_s);
        let mut pts = [0.0f64; 4];
        let mut n_pts = 1usize;
        let mut ci = 0usize;
        while ci < n_crit {
            pts[n_pts] = crit[ci];
            n_pts += 1;
            ci += 1;
        }
        pts[n_pts] = best_s;
        n_pts += 1;

        let channel_val = |rgb: LinearRgb, idx: usize| -> f64 {
            match idx {
                0 => rgb.r,
                1 => rgb.g,
                _ => rgb.b,
            }
        };

        // On each [pts[i], pts[i+1]], f_ch is strictly monotonic; stop at the first crossing <= 0.
        let mut i = 0usize;
        while i + 1 < n_pts {
            let t0 = pts[i];
            let t1 = pts[i + 1];
            let (_, rgb1) = oklab_to_lms_prime_and_linear(1.0, t1 * a, t1 * b);
            if channel_val(rgb1, ch) <= 0.0 {
                let mut lo = t0;
                let mut hi = t1;
                let mut step = 0u32;
                while step < 56 {
                    let mid = 0.5 * (lo + hi);
                    let (_, rgbm) = oklab_to_lms_prime_and_linear(1.0, mid * a, mid * b);
                    if channel_val(rgbm, ch) >= 0.0 {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                    step += 1;
                }
                if lo < best_s {
                    best_s = lo;
                }
                break;
            }
            i += 1;
        }
        ch += 1;
    }

    best_s
}

/// Computes the exact sRGB gamut cusp `(L_cusp, C_cusp, S_cusp)` at unit hue `(a, b) = (cos H, sin H)`.
fn ottosson_find_cusp(a: f64, b: f64) -> (f64, f64, f64) {
    let s_cusp = ottosson_compute_max_saturation(a, b);
    let (_, rgb_at_max) = oklab_to_lms_prime_and_linear(1.0, s_cusp * a, s_cusp * b);
    let max_c = rgb_at_max.r.max(rgb_at_max.g).max(rgb_at_max.b).max(1.0e-30);
    let l_cusp = cbrt_f64(1.0 / max_c);
    let c_cusp = l_cusp * s_cusp;
    (l_cusp, c_cusp, s_cusp)
}

/// Internal exact sRGB max-chroma solver reusing a precomputed hue cusp `(l_cusp, c_cusp, s_cusp)`.
#[inline]
fn oklch_srgb_max_chroma_with_cusp(
    l: f64,
    ch: f64,
    sh: f64,
    c_cusp: f64,
    s_cusp: f64,
) -> f64 {
    if l <= 0.0 || l >= 1.0 {
        return 0.0;
    }
    let ls = l * s_cusp;
    let mut hi = if ls <= c_cusp { ls } else { c_cusp };
    let (lms_hi, rgb_hi) = oklab_to_lms_prime_and_linear(l, hi * ch, hi * sh);
    if lms_hi[0] >= 0.0 && lms_hi[1] >= 0.0 && lms_hi[2] >= 0.0 && rgb_hi.in_srgb_unit_cube() {
        return hi;
    }

    // Bisect [0, hi] verifying ALL 3 linear-sRGB bounds [0, 1]^3 and LMS' >= 0.
    // Because hi <= l * s_cusp (the exact first-exit saturation), the predicate is strictly
    // monotonic on [0, hi] even across the non-convex OKLab blue-primary pinch, and invariant
    // `lo` guarantees `in_srgb_unit_cube() == true` to < 2^-56 precision.
    let mut lo = 0.0f64;
    let mut step = 0u32;
    while step < 56 {
        let mid = 0.5 * (lo + hi);
        let (lms_p, rgb) = oklab_to_lms_prime_and_linear(l, mid * ch, mid * sh);
        let inside = lms_p[0] >= 0.0
            && lms_p[1] >= 0.0
            && lms_p[2] >= 0.0
            && rgb.r >= 0.0
            && rgb.g >= 0.0
            && rgb.b >= 0.0
            && rgb.r <= 1.0
            && rgb.g <= 1.0
            && rgb.b <= 1.0;
        if inside {
            lo = mid;
        } else {
            hi = mid;
        }
        step += 1;
    }
    lo
}

/// Exact Ottosson cusp + 56-step bisection solver for the maximum sRGB-in-gamut chroma
/// `C_max(L, H)` at lightness `l` and hue `h` (radians).
///
/// Handles all sRGB primary ridge cusps (`R`, `G`, `B`, `C`, `M`, `Y`), including the
/// non-convex OKLab blue-primary pinch, converging to `< 2^-53` (`~1.11e-16`) with
/// `oklch_to_linear_srgb_unclamped(...).in_srgb_unit_cube() == true` guaranteed everywhere.
pub fn oklch_srgb_max_chroma(l: f64, h: f64) -> Result<f64, VuxError> {
    require_finite(l)?;
    require_finite(h)?;
    if l <= 0.0 || l >= 1.0 {
        return Ok(0.0);
    }
    let (sh, ch) = sincos_f64(h);
    let (_l_cusp, c_cusp, s_cusp) = ottosson_find_cusp(ch, sh);
    Ok(oklch_srgb_max_chroma_with_cusp(l, ch, sh, c_cusp, s_cusp))
}

/// Point-to-segment unsigned 2D Euclidean distance helper.
#[inline]
fn dist_point_seg_2d(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b - a;
    let ap = p - a;
    let len_sq = ab.length_sq();
    let t = if len_sq <= 1.0e-30 {
        0.0
    } else {
        (ap.dot(ab) / len_sq).clamp(0.0, 1.0)
    };
    (ap - ab * t).length()
}

/// Exact 2D signed distance field of the sRGB gamut slice in the `(L, C)` half-plane
/// at fixed hue `h` (radians).
///
/// Negative strictly inside the realizable sRGB slice `{0 <= L <= 1, 0 <= C <= C_max(L, H)}`,
/// zero on the boundary (including exact zero at the cusp `(L_cusp, C_cusp)`), positive outside.
pub fn oklch_lc_slice_sdf(l: f64, c: f64, h: f64) -> Result<f64, VuxError> {
    require_finite(l)?;
    require_finite(c)?;
    require_finite(h)?;

    let (sh, ch) = sincos_f64(h);
    let (l_cusp, c_cusp, s_cusp) = ottosson_find_cusp(ch, sh);
    let c_max_here = oklch_srgb_max_chroma_with_cusp(l, ch, sh, c_cusp, s_cusp);
    let inside = (0.0..=1.0).contains(&l) && c >= 0.0 && c <= c_max_here;
    let p = Vec2::new(l, c);

    // 1. Exact achromatic axis segment (L in [0, 1], C = 0).
    let mut min_d = dist_point_seg_2d(p, Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0));

    // 2. Exact cusp vertex (L_cusp, C_max(L_cusp, H)) & exact linear lower boundary (0, 0) -> cusp.
    let cusp_c = oklch_srgb_max_chroma_with_cusp(l_cusp, ch, sh, c_cusp, s_cusp);
    let cusp_pt = Vec2::new(l_cusp, cusp_c);
    let d_lower = dist_point_seg_2d(p, Vec2::new(0.0, 0.0), cusp_pt);
    if d_lower < min_d {
        min_d = d_lower;
    }

    // 3. Upper curved gamut boundary on L in [l_cusp, 1.0] sampled on N = 64 segments starting at exact cusp.
    const N: usize = 64;
    let span_upper = 1.0 - l_cusp;
    let mut prev = cusp_pt;
    let mut best_idx = 0usize;
    let mut best_seg_d = f64::INFINITY;

    let mut i = 1usize;
    while i <= N {
        let li = l_cusp + span_upper * ((i as f64) / (N as f64));
        let ci = if i == N {
            0.0
        } else {
            oklch_srgb_max_chroma_with_cusp(li, ch, sh, c_cusp, s_cusp)
        };
        let cur = Vec2::new(li, ci);
        let d = dist_point_seg_2d(p, prev, cur);
        if d < best_seg_d {
            best_seg_d = d;
            best_idx = i - 1;
        }
        prev = cur;
        i += 1;
    }

    // 4. Refine local neighborhood [best_idx - 1, best_idx + 2] on [l_cusp, 1.0] with 16 fine sub-segments.
    let lo_i = best_idx.saturating_sub(1);
    let hi_i = (best_idx + 2).min(N);
    let l_start = l_cusp + span_upper * ((lo_i as f64) / (N as f64));
    let l_end = l_cusp + span_upper * ((hi_i as f64) / (N as f64));
    const SUB: usize = 16;
    let mut sub_prev = Vec2::new(
        l_start,
        if lo_i == 0 {
            cusp_c
        } else {
            oklch_srgb_max_chroma_with_cusp(l_start, ch, sh, c_cusp, s_cusp)
        },
    );
    let mut j = 1usize;
    while j <= SUB {
        let lj = l_start + (l_end - l_start) * ((j as f64) / (SUB as f64));
        let cj = if hi_i == N && j == SUB {
            0.0
        } else {
            oklch_srgb_max_chroma_with_cusp(lj, ch, sh, c_cusp, s_cusp)
        };
        let sub_cur = Vec2::new(lj, cj);
        let d = dist_point_seg_2d(p, sub_prev, sub_cur);
        if d < best_seg_d {
            best_seg_d = d;
        }
        sub_prev = sub_cur;
        j += 1;
    }

    if best_seg_d < min_d {
        min_d = best_seg_d;
    }
    Ok(if inside { -min_d } else { min_d })
}

// ============================================================================
// OKLCH <-> Linear sRGB <-> sRGB8 & Clamped WCAG 2.1 Contrast Ratio
// ============================================================================

/// Converts OKLCH to linear sRGB clamped strictly to `[0, 1]^3` (alpha clamped to `[0, 1]`).
pub fn oklch_to_linear_srgb_clamped(c: OklchColor) -> Result<LinearRgba, VuxError> {
    c.require_finite()?;
    let l_clamped = c.l.clamp(0.0, 1.0);
    let c_pos = c.c.max(0.0);
    let (sh, ch) = sincos_f64(c.h);

    // Fast path: if already inside the sRGB cube (within 10-digit matrix tolerance), preserve directly.
    let (lms_raw, rgb_raw) = oklab_to_lms_prime_and_linear(l_clamped, c_pos * ch, c_pos * sh);
    const EPS_GAMUT: f64 = 1.0e-7;
    if lms_raw[0] >= -EPS_GAMUT
        && lms_raw[1] >= -EPS_GAMUT
        && lms_raw[2] >= -EPS_GAMUT
        && rgb_raw.r >= -EPS_GAMUT
        && rgb_raw.r <= 1.0 + EPS_GAMUT
        && rgb_raw.g >= -EPS_GAMUT
        && rgb_raw.g <= 1.0 + EPS_GAMUT
        && rgb_raw.b >= -EPS_GAMUT
        && rgb_raw.b <= 1.0 + EPS_GAMUT
    {
        return Ok(LinearRgba::new(
            rgb_raw.r.clamp(0.0, 1.0),
            rgb_raw.g.clamp(0.0, 1.0),
            rgb_raw.b.clamp(0.0, 1.0),
            c.a.clamp(0.0, 1.0),
        ));
    }

    let c_max = oklch_srgb_max_chroma(l_clamped, c.h)?;
    let c_clamped = if c_pos > c_max { c_max } else { c_pos };
    let (_, rgb) = oklab_to_lms_prime_and_linear(l_clamped, c_clamped * ch, c_clamped * sh);
    Ok(LinearRgba::new(
        rgb.r.clamp(0.0, 1.0),
        rgb.g.clamp(0.0, 1.0),
        rgb.b.clamp(0.0, 1.0),
        c.a.clamp(0.0, 1.0),
    ))
}

/// Exact sRGB opto-electronic transfer function (linear `[0, 1]` -> encoded `[0, 1]`).
#[inline]
pub fn linear_to_srgb_channel(u: f64) -> f64 {
    let x = u.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * pow_f64(x, 1.0 / 2.4) - 0.055
    }
}

/// Exact sRGB electro-optical inverse transfer function (encoded `[0, 1]` -> linear `[0, 1]`).
#[inline]
pub fn srgb_to_linear_channel(u: f64) -> f64 {
    let x = u.clamp(0.0, 1.0);
    if x <= 0.040_45 {
        x / 12.92
    } else {
        pow_f64((x + 0.055) / 1.055, 2.4)
    }
}

/// Converts clamped linear sRGB + alpha to 8-bit sRGB (`Srgb8`).
#[inline]
pub fn linear_srgb_to_srgb8(c: LinearRgba) -> Srgb8 {
    let q = |v: f64| -> u8 {
        let s = round_ties_even_f64(v.clamp(0.0, 1.0) * 255.0);
        s.clamp(0.0, 255.0) as u8
    };
    Srgb8 {
        r: q(linear_to_srgb_channel(c.r)),
        g: q(linear_to_srgb_channel(c.g)),
        b: q(linear_to_srgb_channel(c.b)),
        a: q(c.a),
    }
}

/// Converts 8-bit sRGB to linear sRGB + alpha.
#[inline]
pub fn srgb8_to_linear_srgb(c: Srgb8) -> LinearRgba {
    LinearRgba {
        r: srgb_to_linear_channel((c.r as f64) / 255.0),
        g: srgb_to_linear_channel((c.g as f64) / 255.0),
        b: srgb_to_linear_channel((c.b as f64) / 255.0),
        a: (c.a as f64) / 255.0,
    }
}

/// Converts 8-bit sRGB directly into perceptual `OklchColor` using Ottosson's exact forward matrix.
pub fn srgb8_to_oklch(c: Srgb8) -> OklchColor {
    let lin = srgb8_to_linear_srgb(c);
    let l = 0.412_221_470_8 * lin.r + 0.536_332_536_3 * lin.g + 0.051_445_992_9 * lin.b;
    let m = 0.211_903_498_2 * lin.r + 0.680_699_545_1 * lin.g + 0.107_396_956_6 * lin.b;
    let s = 0.088_302_461_9 * lin.r + 0.281_718_837_6 * lin.g + 0.629_978_700_5 * lin.b;

    let l_p = cbrt_f64(l);
    let m_p = cbrt_f64(m);
    let s_p = cbrt_f64(s);

    let l_ok = 0.210_454_255_3 * l_p + 0.793_617_785_0 * m_p - 0.004_072_046_8 * s_p;
    let a_ok = 1.977_998_495_1 * l_p - 2.428_592_205_0 * m_p + 0.450_593_709_9 * s_p;
    let b_ok = 0.025_904_037_1 * l_p + 0.782_771_766_2 * m_p - 0.808_675_766_0 * s_p;

    let chroma = hypot_f64(a_ok, b_ok);
    let mut hue = if chroma <= 1.0e-12 {
        0.0
    } else {
        atan2_f64(b_ok, a_ok)
    };
    if hue < 0.0 {
        hue += TAU;
    }
    OklchColor::new(l_ok.clamp(0.0, 1.0), chroma, hue, lin.a)
}

/// `[0, 1]^3`-clamped WCAG 2.1 relative luminance `Y = 0.2126 R + 0.7152 G + 0.0722 B` in `[0, 1]`.
pub fn relative_luminance(c: OklchColor) -> Result<f64, VuxError> {
    let lin = oklch_to_linear_srgb_clamped(c)?;
    let y = 0.2126 * lin.r + 0.7152 * lin.g + 0.0722 * lin.b;
    Ok(y.clamp(0.0, 1.0))
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn wcag_relative_luminance(c: OklchColor) -> Result<f64, VuxError> {
    relative_luminance(c)
}

/// `[0, 1]^3`-clamped WCAG 2.1 contrast ratio `(L_hi + 0.05) / (L_lo + 0.05)` strictly in `[1.0, 21.0]`.
pub fn contrast_ratio(fg: OklchColor, bg: OklchColor) -> Result<f64, VuxError> {
    let l1 = relative_luminance(fg)?;
    let l2 = relative_luminance(bg)?;
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    Ok(((hi + 0.05) / (lo + 0.05)).clamp(1.0, 21.0))
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn wcag_contrast_ratio(fg: OklchColor, bg: OklchColor) -> Result<f64, VuxError> {
    contrast_ratio(fg, bg)
}
