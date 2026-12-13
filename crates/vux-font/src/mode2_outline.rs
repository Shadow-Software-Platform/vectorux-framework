//! Mode 2 Multi-Master closed analytical quadratic Bézier outlines & Lengyel/Slug GPU band
//! packing (`#[cfg(feature = "font-mode2")]`, `VUX-SPEC-01` §5.1, `VUX-SPEC-03` §3.2.2).
//!
//! Architectural guarantees:
//! - Strictly excluded from Class 1A bare-metal builds (requires `font-mode2 = ["f64","alloc","font-core-ascii-ui"]`).
//! - Primary sharp-cornered typographic glyphs (`E, F, H, I, L, O, T, V`) use
//!   native topologically-matched Multi-Master (`M0` Light `w=100` / `M1` Bold `w=900`) closed
//!   quadratic Bézier outlines preserving exact crisp corners via control-point interpolation
//!   `P_i(w) = (1 - mu) * P_{i,M0} + mu * P_{i,M1}` (zero algebraic parallel-offsetting error!).
//! - All remaining compiled Mode 1 glyphs synthesize closed CCW quadratic Bézier Multi-Master
//!   Minkowski contours (`M0`/`M1`) interpolated identically in control-point space.
//! - Exact non-zero winding + origin-shifted closest-curve signed distance evaluation (`eval_glyph_mode2_sdf_f64`).
//! - Public-domain Lengyel/Slug 2-texel-per-curve `f32` GPU buffers with 8H + 8V sorted bands (`pack_slug_bands_f32`).

extern crate alloc;

use alloc::vec::Vec;
use vux_math::{
    PI, Vec2, VuxError, abs_f64, atan_f64, atan2_f64, cos_f64, sdf_quad_bezier_2d_f64, sin_f64,
    winding_quad_bezier_2d_f64,
};

use crate::kerning::stroke_radius_em;
use crate::metrics::EMPTY_GLYPH_SDF_EM;
use crate::rom_mode1::{StrokeSegmentF64, for_each_stroke_f64, lookup_glyph_by_idx};

/// Number of horizontal and vertical Slug spatial acceleration bands per glyph.
pub const SLUG_BAND_COUNT: usize = 8;

/// Mode 2 glyph contour table metadata (`VUX-SPEC-03` §3.2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode2GlyphMeta {
    pub contour_offset: u32,
    pub contour_count: u16,
    pub curve_count: u16,
}

/// Directed 2D quadratic Bézier segment in em-space (straight lines have `p1 = 0.5*(p0+p2)`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuadCurve2D {
    pub p0: Vec2,
    pub p1: Vec2,
    pub p2: Vec2,
}

impl QuadCurve2D {
    #[inline]
    pub const fn new(p0: Vec2, p1: Vec2, p2: Vec2) -> Self {
        Self { p0, p1, p2 }
    }

    #[inline]
    pub fn line(p0: Vec2, p1: Vec2) -> Self {
        Self {
            p0,
            p1: Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.y + p1.y)),
            p2: p1,
        }
    }

    #[inline]
    pub fn is_degenerate(&self) -> bool {
        let d01 = (self.p1 - self.p0).length_sq();
        let d12 = (self.p2 - self.p1).length_sq();
        let d02 = (self.p2 - self.p0).length_sq();
        d01 <= 1.0e-24 && d12 <= 1.0e-24 && d02 <= 1.0e-24
    }

    #[inline]
    pub fn lerp(&self, other: &Self, mu: f64) -> Self {
        Self {
            p0: self.p0.lerp(other.p0, mu),
            p1: self.p1.lerp(other.p1, mu),
            p2: self.p2.lerp(other.p2, mu),
        }
    }
}

/// Closed directed contour of quadratic Bézier curves (CCW = exterior solid, CW = hole).
#[derive(Debug, Clone, PartialEq)]
pub struct ClosedContour2D {
    pub curves: Vec<QuadCurve2D>,
}

/// Packed GPU-ready Lengyel/Slug quadratic Bézier & spatial band buffers (`VUX-SPEC-03` §3.2.2).
#[derive(Debug, Clone, PartialEq)]
pub struct SlugGlyphBuffers {
    /// Packed quadratic Bézier control points (2 `f32x4` texels per curve: `[p0.x, p0.y, p1.x, p1.y]`
    /// and `[p2.x, p2.y, 0.0, 0.0]`).
    pub curve_texels: Vec<[f32; 4]>,
    /// 8 horizontal + 8 vertical band headers `[indices_offset, curve_count, axis_flag, 0]`.
    pub band_headers: Vec<[u32; 4]>,
    /// Curve indices sorted descending by `max_x` (horizontal bands) or `max_y` (vertical bands).
    pub band_indices: Vec<u32>,
    /// Glyph bounding box `[min_x, min_y, max_x, max_y]` in em-space (`f32`).
    pub bbox_em: [f32; 4],
}

// ============================================================================
// Native Multi-Master Sharp-Cornered Closed Outlines (M0 Light <-> M1 Bold)
// ============================================================================

/// Snaps each curve's `p2` to the exact bit-identical `p0` of the following curve so every
/// closed contour is strictly 0-ULP watertight (eliminating floating-point ray cracks).
fn close_watertight(curves: &mut [QuadCurve2D]) {
    let n = curves.len();
    if n == 0 {
        return;
    }
    for i in 0..n {
        let next_p0 = curves[(i + 1) % n].p0;
        curves[i].p2 = next_p0;
    }
}

/// Builds a closed contour from CCW/CW polygon vertices.
fn polygon_contour(pts: &[(f64, f64)]) -> ClosedContour2D {
    let mut curves = Vec::with_capacity(pts.len());
    let n = pts.len();
    for i in 0..n {
        let a = Vec2::new(pts[i].0, pts[i].1);
        let b = Vec2::new(pts[(i + 1) % n].0, pts[(i + 1) % n].1);
        let c = QuadCurve2D::line(a, b);
        if !c.is_degenerate() {
            curves.push(c);
        }
    }
    close_watertight(&mut curves);
    ClosedContour2D { curves }
}

/// Builds an 8-segment smooth analytical oval contour (`ccw = true` outer, `ccw = false` inner hole).
fn oval_contour(cx: f64, cy: f64, rx: f64, ry: f64, ccw: bool) -> ClosedContour2D {
    let mut curves = Vec::with_capacity(8);
    let step = PI / 4.0;
    let inv_cos = 1.0 / cos_f64(step * 0.5);
    let mut pts = [Vec2::ZERO; 8];
    for (i, slot) in pts.iter_mut().enumerate() {
        let a = if ccw {
            (i as f64) * step
        } else {
            -((i as f64) * step)
        };
        *slot = Vec2::new(cx + rx * cos_f64(a), cy + ry * sin_f64(a));
    }
    for i in 0..8 {
        let a0 = if ccw {
            (i as f64) * step
        } else {
            -((i as f64) * step)
        };
        let am = if ccw {
            a0 + 0.5 * step
        } else {
            a0 - 0.5 * step
        };
        let p0 = pts[i];
        let p2 = pts[(i + 1) % 8];
        let p1 = Vec2::new(
            cx + rx * inv_cos * cos_f64(am),
            cy + ry * inv_cos * sin_f64(am),
        );
        curves.push(QuadCurve2D::new(p0, p1, p2));
    }
    close_watertight(&mut curves);
    ClosedContour2D { curves }
}

/// Returns `true` for BMP codepoints authored with native sharp-cornered Multi-Master
/// outer/hole contours (`E, F, H, I, L, O, T, V`).
#[inline]
const fn is_native_sharp_master(cp: u16) -> bool {
    matches!(
        cp,
        0x0045 | 0x0046 | 0x0048 | 0x0049 | 0x004C | 0x004F | 0x0054 | 0x0056
    )
}

/// Constructs native sharp-cornered closed Multi-Master contours for a given radius `r`
/// on canonical uppercase showcase glyphs (`E, F, H, I, L, O, T, V`), topologically invariant
/// across `r_M0` and `r_M1`.
fn build_native_sharp_master(cp: u16, r: f64) -> Option<Vec<ClosedContour2D>> {
    let h = 46.0 / 64.0; // cap height = 0.71875 em
    match cp {
        // 'L': exact 6-vertex CCW sharp-cornered polygon
        0x004C => {
            let x0 = 8.0 / 64.0;
            let x1 = 31.0 / 64.0;
            let y0 = 0.0;
            Some(alloc::vec![polygon_contour(&[
                (x0 - r, y0 - r),
                (x1 + r, y0 - r),
                (x1 + r, y0 + r),
                (x0 + r, y0 + r),
                (x0 + r, h + r),
                (x0 - r, h + r),
            ])])
        }
        // 'T': exact 8-vertex CCW sharp-cornered polygon
        0x0054 => {
            let xl = 5.0 / 64.0;
            let xr = 35.0 / 64.0;
            let xm = 20.0 / 64.0;
            Some(alloc::vec![polygon_contour(&[
                (xm - r, -r),
                (xm + r, -r),
                (xm + r, h - r),
                (xr + r, h - r),
                (xr + r, h + r),
                (xl - r, h + r),
                (xl - r, h - r),
                (xm - r, h - r),
            ])])
        }
        // 'I': exact 12-vertex CCW sharp-cornered serifed polygon
        0x0049 => {
            let xl = 7.0 / 64.0;
            let xr = 19.0 / 64.0;
            let xm = 13.0 / 64.0;
            Some(alloc::vec![polygon_contour(&[
                (xl - r, -r),
                (xr + r, -r),
                (xr + r, r),
                (xm + r, r),
                (xm + r, h - r),
                (xr + r, h - r),
                (xr + r, h + r),
                (xl - r, h + r),
                (xl - r, h - r),
                (xm - r, h - r),
                (xm - r, r),
                (xl - r, r),
            ])])
        }
        // 'F': exact 10-vertex CCW sharp-cornered polygon
        0x0046 => {
            let x0 = 8.0 / 64.0;
            let xm = 27.0 / 64.0;
            let xt = 30.0 / 64.0;
            let ym = 24.0 / 64.0;
            Some(alloc::vec![polygon_contour(&[
                (x0 - r, -r),
                (x0 + r, -r),
                (x0 + r, ym - r),
                (xm + r, ym - r),
                (xm + r, ym + r),
                (x0 + r, ym + r),
                (x0 + r, h - r),
                (xt + r, h - r),
                (xt + r, h + r),
                (x0 - r, h + r),
            ])])
        }
        // 'E': exact 12-vertex CCW sharp-cornered polygon
        0x0045 => {
            let x0 = 8.0 / 64.0;
            let xm = 28.0 / 64.0;
            let x1 = 32.0 / 64.0;
            let ym = 24.0 / 64.0;
            Some(alloc::vec![polygon_contour(&[
                (x0 - r, -r),
                (x1 + r, -r),
                (x1 + r, r),
                (x0 + r, r),
                (x0 + r, ym - r),
                (xm + r, ym - r),
                (xm + r, ym + r),
                (x0 + r, ym + r),
                (x0 + r, h - r),
                (x1 + r, h - r),
                (x1 + r, h + r),
                (x0 - r, h + r),
            ])])
        }
        // 'H': exact 12-vertex CCW sharp-cornered polygon
        0x0048 => {
            let xl = 8.0 / 64.0;
            let xr = 36.0 / 64.0;
            let ym = 24.0 / 64.0;
            Some(alloc::vec![polygon_contour(&[
                (xl - r, -r),
                (xl + r, -r),
                (xl + r, ym - r),
                (xr - r, ym - r),
                (xr - r, -r),
                (xr + r, -r),
                (xr + r, h + r),
                (xr - r, h + r),
                (xr - r, ym + r),
                (xl + r, ym + r),
                (xl + r, h + r),
                (xl - r, h + r),
            ])])
        }
        // 'O': outer CCW oval + inner CW counter oval (exact non-zero winding ring!)
        0x004F => {
            let cx = 23.0 / 64.0;
            let cy = 23.0 / 64.0;
            let rx = 16.0 / 64.0;
            let ry = 23.0 / 64.0;
            let irx = (rx - r).max(0.02);
            let iry = (ry - r).max(0.02);
            Some(alloc::vec![
                oval_contour(cx, cy, rx + r, ry + r, true),
                oval_contour(cx, cy, irx, iry, false),
            ])
        }
        // 'V': sharp mitered 6-vertex CCW V outline
        0x0056 => {
            let xl = 6.0 / 64.0;
            let xm = 22.0 / 64.0;
            let xr = 38.0 / 64.0;
            let sx = r * 1.15;
            Some(alloc::vec![polygon_contour(&[
                (xm - sx * 0.6, -r),
                (xm + sx * 0.6, -r),
                (xr + sx, h + r * 0.5),
                (xr - sx, h + r * 0.5),
                (xm, 2.2 * r),
                (xl + sx, h + r * 0.5),
                (xl - sx, h + r * 0.5),
            ])])
        }
        _ => None,
    }
}

// ============================================================================
// General Analytical Closed Minkowski Capsule Contour Builder (All 486 Glyphs)
// ============================================================================

/// Appends `n_seg` CCW quadratic Bézier circular arc segments around `center` with radius `r`
/// from `start_angle` sweeping by `sweep_rad` (strictly positive CCW).
fn push_ccw_arc_quads(
    curves: &mut Vec<QuadCurve2D>,
    center: Vec2,
    r: f64,
    start_angle: f64,
    sweep_rad: f64,
    n_seg: usize,
) {
    let step = sweep_rad / (n_seg as f64);
    let inv_cos = 1.0 / cos_f64(step * 0.5);
    for i in 0..n_seg {
        let a0 = start_angle + (i as f64) * step;
        let a1 = start_angle + ((i + 1) as f64) * step;
        let am = 0.5 * (a0 + a1);
        let p0 = Vec2::new(center.x + r * cos_f64(a0), center.y + r * sin_f64(a0));
        let p2 = Vec2::new(center.x + r * cos_f64(a1), center.y + r * sin_f64(a1));
        let p1 = Vec2::new(
            center.x + r * inv_cos * cos_f64(am),
            center.y + r * inv_cos * sin_f64(am),
        );
        curves.push(QuadCurve2D::new(p0, p1, p2));
    }
}

/// Builds a closed CCW capsule contour around a line segment `p0 -> p1` of half-width `r`.
fn build_line_capsule(p0: Vec2, p1: Vec2, r: f64) -> ClosedContour2D {
    let d = p1 - p0;
    let len = d.length();
    if len <= 1.0e-9 {
        let mut curves = Vec::with_capacity(8);
        push_ccw_arc_quads(&mut curves, p0, r, 0.0, 2.0 * PI, 8);
        return ClosedContour2D { curves };
    }
    let tx = d.x / len;
    let ty = d.y / len;
    let nx = -ty;
    let ny = tx;
    let n = Vec2::new(nx, ny);
    let a_minus_n = atan2_f64(-ny, -nx);
    let a_plus_n = atan2_f64(ny, nx);

    let mut curves = Vec::with_capacity(10);
    // Bottom edge (p0 - r*n -> p1 - r*n)
    curves.push(QuadCurve2D::line(p0 - n * r, p1 - n * r));
    // End cap at p1: -n -> +n CCW (+pi)
    push_ccw_arc_quads(&mut curves, p1, r, a_minus_n, PI, 4);
    // Top edge (p1 + r*n -> p0 + r*n)
    curves.push(QuadCurve2D::line(p1 + n * r, p0 + n * r));
    // Start cap at p0: +n -> -n CCW (+pi)
    push_ccw_arc_quads(&mut curves, p0, r, a_plus_n, PI, 4);
    ClosedContour2D { curves }
}

/// Evaluates point and unit left normal of a quadratic Bézier `(p0, p1, p2)` at `t in [0, 1]`.
#[inline]
fn eval_quad_pt_norm(p0: Vec2, p1: Vec2, p2: Vec2, t: f64, fallback_n: Vec2) -> (Vec2, Vec2) {
    let mt = 1.0 - t;
    let pt = p0 * (mt * mt) + p1 * (2.0 * mt * t) + p2 * (t * t);
    let deriv = (p1 - p0) * (2.0 * mt) + (p2 - p1) * (2.0 * t);
    let dlen = deriv.length();
    let n = if dlen > 1.0e-12 {
        Vec2::new(-deriv.y / dlen, deriv.x / dlen)
    } else {
        fallback_n
    };
    (pt, n)
}

/// Builds a closed CCW multi-span offset capsule around a quadratic Bézier `(p0, p1, p2)` of half-width `r`.
fn build_quad_capsule(p0: Vec2, p1: Vec2, p2: Vec2, r: f64) -> ClosedContour2D {
    let chord = p2 - p0;
    let clen = chord.length();
    let fallback_n = if clen > 1.0e-12 {
        Vec2::new(-chord.y / clen, chord.x / clen)
    } else {
        Vec2::new(0.0, 1.0)
    };
    if clen <= 1.0e-9 && (p1 - p0).length() <= 1.0e-9 {
        return build_line_capsule(p0, p0, r);
    }

    const SPANS: usize = 4;
    let mut curves = Vec::with_capacity(SPANS * 2 + 8);

    // Forward (-r * n) side: t = 0 -> 1
    for i in 0..SPANS {
        let t0 = (i as f64) / (SPANS as f64);
        let t1 = ((i + 1) as f64) / (SPANS as f64);
        let tm = 0.5 * (t0 + t1);
        let (a, na) = eval_quad_pt_norm(p0, p1, p2, t0, fallback_n);
        let (m, nm) = eval_quad_pt_norm(p0, p1, p2, tm, fallback_n);
        let (b, nb) = eval_quad_pt_norm(p0, p1, p2, t1, fallback_n);
        let qa = a - na * r;
        let qm = m - nm * r;
        let qb = b - nb * r;
        let ctrl = qm * 2.0 - (qa + qb) * 0.5;
        curves.push(QuadCurve2D::new(qa, ctrl, qb));
    }

    // End cap at t = 1: -n(1) -> +n(1) CCW
    let (end_pt, n_end) = eval_quad_pt_norm(p0, p1, p2, 1.0, fallback_n);
    push_ccw_arc_quads(&mut curves, end_pt, r, atan2_f64(-n_end.y, -n_end.x), PI, 4);

    // Reverse (+r * n) side: t = 1 -> 0
    for i in (0..SPANS).rev() {
        let t0 = (i as f64) / (SPANS as f64);
        let t1 = ((i + 1) as f64) / (SPANS as f64);
        let tm = 0.5 * (t0 + t1);
        let (a, na) = eval_quad_pt_norm(p0, p1, p2, t1, fallback_n);
        let (m, nm) = eval_quad_pt_norm(p0, p1, p2, tm, fallback_n);
        let (b, nb) = eval_quad_pt_norm(p0, p1, p2, t0, fallback_n);
        let qa = a + na * r;
        let qm = m + nm * r;
        let qb = b + nb * r;
        let ctrl = qm * 2.0 - (qa + qb) * 0.5;
        curves.push(QuadCurve2D::new(qa, ctrl, qb));
    }

    // Start cap at t = 0: +n(0) -> -n(0) CCW
    let (start_pt, n_start) = eval_quad_pt_norm(p0, p1, p2, 0.0, fallback_n);
    push_ccw_arc_quads(
        &mut curves,
        start_pt,
        r,
        atan2_f64(n_start.y, n_start.x),
        PI,
        4,
    );

    ClosedContour2D { curves }
}

/// Evaluates point of quadratic Bézier `(p0, p1, p2)` at `t in [0, 1]`.
#[inline]
fn eval_quad_pt(p0: Vec2, p1: Vec2, p2: Vec2, t: f64) -> Vec2 {
    let mt = 1.0 - t;
    p0 * (mt * mt) + p1 * (2.0 * mt * t) + p2 * (t * t)
}

/// Computes exact maximum curvature magnitude `max_{t in [0,1]} |kappa(t)|` of a quadratic
/// Bézier `(p0, p1, p2)` in O(1) operations.
#[inline]
fn quad_max_curvature(p0: Vec2, p1: Vec2, p2: Vec2) -> f64 {
    let a = p1 - p0;
    let b = p2 - p1;
    let c = b - a;
    let cross = abs_f64(a.x * b.y - a.y * b.x);
    let c_sq = c.dot(c);
    if c_sq <= 1.0e-18 || cross <= 1.0e-18 {
        return 0.0;
    }
    let t_star = (-(a.dot(c)) / c_sq).clamp(0.0, 1.0);
    let deriv = a * (2.0 * (1.0 - t_star)) + b * (2.0 * t_star);
    let spd = deriv.length();
    if spd <= 1.0e-12 {
        return f64::INFINITY;
    }
    (4.0 * cross) / (spd * spd * spd)
}

/// Number of strictly-convex chordal line-capsules emitted when a quadratic Bézier exhibits
/// high curvature (`|kappa_max| * r_max >= 0.85`), eliminating inner swallowtail self-intersections
/// across all bold weights `w = 500..=900` while maintaining exact M0/M1 topology parity.
const HIGH_CURVATURE_QUAD_CHORDS: usize = 6;

/// Emits swallowtail-free closed CCW capsule contour(s) for quadratic Bézier `(p0, p1, p2)`.
fn push_quad_capsules(
    contours: &mut Vec<ClosedContour2D>,
    p0: Vec2,
    p1: Vec2,
    p2: Vec2,
    r: f64,
    r_max: f64,
) {
    let kappa_max = quad_max_curvature(p0, p1, p2);
    if kappa_max * r_max >= 0.85 {
        for i in 0..HIGH_CURVATURE_QUAD_CHORDS {
            let t0 = (i as f64) / (HIGH_CURVATURE_QUAD_CHORDS as f64);
            let t1 = ((i + 1) as f64) / (HIGH_CURVATURE_QUAD_CHORDS as f64);
            let a = eval_quad_pt(p0, p1, p2, t0);
            let b = eval_quad_pt(p0, p1, p2, t1);
            contours.push(build_line_capsule(a, b, r));
        }
    } else {
        contours.push(build_quad_capsule(p0, p1, p2, r));
    }
}

/// Builds a closed CCW capsule contour around a circular arc `(p0, p1, bulge = tan(sweep/4))`.
///
/// Uses `r_max = stroke_radius_em(900)` to select topology identically for both `M0` (`w=100`)
/// and `M1` (`w=900`), preventing curve-index topology mismatch on small dot/circle glyphs.
fn build_arc_capsule(p0: Vec2, p1: Vec2, bulge: f64, r: f64, r_max: f64) -> ClosedContour2D {
    let d = p1 - p0;
    let chord = d.length();
    if chord <= 1.0e-9 || abs_f64(bulge) <= 1.0e-9 {
        return build_line_capsule(p0, p1, r);
    }
    let mid = Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.y + p1.y));
    let n = Vec2::new(-d.y / chord, d.x / chord);
    let h = chord * (1.0 - bulge * bulge) / (4.0 * bulge);
    let center = mid + n * h;
    let rad = (p0 - center).length();
    let a0 = atan2_f64(p0.y - center.y, p0.x - center.x);
    let sweep = 4.0 * atan_f64(bulge);

    // Whenever `rad <= r_max` (i.e. `chord <= 2 * r_max` for semicircles) and the arc is a
    // semicircle/large arc, BOTH M0 (`w=100`) and M1 (`w=900`) emit the exact same concentric
    // 8-quad-arc CCW circular disk of radius `rad + r` starting at angle `0.0`.
    // Linear M0->M1 interpolation therefore yields exact concentric circles with zero notch!
    if rad <= r_max && abs_f64(sweep) >= 0.95 * PI {
        let mut curves = Vec::with_capacity(8);
        push_ccw_arc_quads(&mut curves, center, rad + r, 0.0, 2.0 * PI, 8);
        close_watertight(&mut curves);
        return ClosedContour2D { curves };
    }

    let eval_arc_sides = |u: f64| -> (Vec2, Vec2, Vec2, Vec2) {
        let ang = a0 + sweep * u;
        let ca = cos_f64(ang);
        let sa = sin_f64(ang);
        let pt = Vec2::new(center.x + rad * ca, center.y + rad * sa);
        let sgn = if sweep >= 0.0 { 1.0 } else { -1.0 };
        let ln = Vec2::new(-sgn * ca, -sgn * sa);
        // Guard inner curvature inversion: when stroke half-width `r >= rad`, clamp the inner
        // radial offset to `0` (center of curvature) instead of crossing past `center` and
        // creating an inverted CW false pinhole on bold dots/rings!
        let inner_r = if rad > r { rad - r } else { 0.0 };
        let outer_r = rad + r;
        let (minus_pt, plus_pt) = if sweep >= 0.0 {
            // CCW: -ln points outward (rad + r), +ln points inward (rad - r)
            (
                Vec2::new(center.x + outer_r * ca, center.y + outer_r * sa),
                Vec2::new(center.x + inner_r * ca, center.y + inner_r * sa),
            )
        } else {
            // CW: -ln points inward (rad - r), +ln points outward (rad + r)
            (
                Vec2::new(center.x + inner_r * ca, center.y + inner_r * sa),
                Vec2::new(center.x + outer_r * ca, center.y + outer_r * sa),
            )
        };
        (pt, ln, minus_pt, plus_pt)
    };

    const SPANS: usize = 4;
    let mut curves = Vec::with_capacity(SPANS * 2 + 8);

    for i in 0..SPANS {
        let t0 = (i as f64) / (SPANS as f64);
        let t1 = ((i + 1) as f64) / (SPANS as f64);
        let tm = 0.5 * (t0 + t1);
        let (_, _, qa, _) = eval_arc_sides(t0);
        let (_, _, qm, _) = eval_arc_sides(tm);
        let (_, _, qb, _) = eval_arc_sides(t1);
        let ctrl = qm * 2.0 - (qa + qb) * 0.5;
        curves.push(QuadCurve2D::new(qa, ctrl, qb));
    }

    let (end_pt, n_end, _, _) = eval_arc_sides(1.0);
    push_ccw_arc_quads(&mut curves, end_pt, r, atan2_f64(-n_end.y, -n_end.x), PI, 4);

    for i in (0..SPANS).rev() {
        let t0 = (i as f64) / (SPANS as f64);
        let t1 = ((i + 1) as f64) / (SPANS as f64);
        let tm = 0.5 * (t0 + t1);
        let (_, _, _, qa) = eval_arc_sides(t1);
        let (_, _, _, qm) = eval_arc_sides(tm);
        let (_, _, _, qb) = eval_arc_sides(t0);
        let ctrl = qm * 2.0 - (qa + qb) * 0.5;
        curves.push(QuadCurve2D::new(qa, ctrl, qb));
    }

    let (start_pt, n_start, _, _) = eval_arc_sides(0.0);
    push_ccw_arc_quads(
        &mut curves,
        start_pt,
        r,
        atan2_f64(n_start.y, n_start.x),
        PI,
        4,
    );

    close_watertight(&mut curves);
    ClosedContour2D { curves }
}

/// Builds a single master (`r`) set of closed contours for any `glyph_idx` using `r_max`
/// for topology selection so `M0` (`w=100`) and `M1` (`w=900`) are strictly isomorphic.
fn build_master_contours(glyph_idx: u16, r: f64, r_max: f64) -> Vec<ClosedContour2D> {
    let (cp, _, _) = lookup_glyph_by_idx(glyph_idx);
    if let Some(native) = build_native_sharp_master(cp, r) {
        return native;
    }
    let mut contours = Vec::new();
    for_each_stroke_f64(glyph_idx, |seg| match seg {
        StrokeSegmentF64::Line { p0, p1 } => contours.push(build_line_capsule(p0, p1, r)),
        StrokeSegmentF64::Quad { p0, p1, p2 } => {
            push_quad_capsules(&mut contours, p0, p1, p2, r, r_max)
        }
        StrokeSegmentF64::Arc { p0, p1, bulge } => {
            contours.push(build_arc_capsule(p0, p1, bulge, r, r_max))
        }
    });
    contours
}

/// Synthesizes Mode 2 Multi-Master closed contours at arbitrary CSS weight `w in [100, 900]`
/// via strict control-point interpolation between `M0` (`w = 100`) and `M1` (`w = 900`).
pub fn build_mode2_contours(glyph_idx: u16, weight: u16) -> Vec<ClosedContour2D> {
    let mu = ((weight.clamp(100, 900) as f64) - 100.0) / 800.0;
    let r_min = stroke_radius_em(100);
    let r_max = stroke_radius_em(900);
    let m0 = build_master_contours(glyph_idx, r_min, r_max);
    let m1 = build_master_contours(glyph_idx, r_max, r_max);

    let mut out = Vec::with_capacity(m0.len());
    for (c0, c1) in m0.iter().zip(m1.iter()) {
        let mut curves = Vec::with_capacity(c0.curves.len());
        for (q0, q1) in c0.curves.iter().zip(c1.curves.iter()) {
            let q = q0.lerp(q1, mu);
            if !q.is_degenerate() {
                curves.push(q);
            }
        }
        if !curves.is_empty() {
            close_watertight(&mut curves);
            out.push(ClosedContour2D { curves });
        }
    }
    out
}

/// Returns Mode 2 structural metadata (`contour_count`, `curve_count`) for `glyph_idx`.
pub fn mode2_glyph_meta(glyph_idx: u16) -> Mode2GlyphMeta {
    let contours = build_mode2_contours(glyph_idx, 400);
    let curve_count: usize = contours.iter().map(|c| c.curves.len()).sum();
    Mode2GlyphMeta {
        contour_offset: glyph_idx as u32,
        contour_count: contours.len() as u16,
        curve_count: curve_count as u16,
    }
}

/// Evaluates the Mode 2 closed-contour exact non-zero winding signed distance field at `p`
/// in em-space for CSS weight `w in [100, 900]` (`VUX-SPEC-03` §3.2.2).
///
/// Native sharp Multi-Master glyphs (`E, F, H, I, L, O, T, V`) evaluate pooled outer+hole winding.
/// Synthesized Mode 2 capsule glyphs evaluate exact CSG union (`min_i sdf_contour_i(p)`) so
/// overlapping stroke crossings never introduce interior zero-crossing seams or 3D bevel cracks.
pub fn eval_glyph_mode2_sdf_f64(glyph_idx: u16, weight: u16, p: Vec2) -> Result<f64, VuxError> {
    p.require_finite()?;
    let (cp, _, _) = lookup_glyph_by_idx(glyph_idx);
    let contours = build_mode2_contours(glyph_idx, weight);
    if contours.is_empty() {
        return Ok(EMPTY_GLYPH_SDF_EM);
    }

    if is_native_sharp_master(cp) {
        let mut min_dist = f64::INFINITY;
        let mut total_winding = 0i32;

        for contour in &contours {
            for curve in &contour.curves {
                let d = sdf_quad_bezier_2d_f64(p, curve.p0, curve.p1, curve.p2)?;
                if d < min_dist {
                    min_dist = d;
                }
                total_winding += winding_quad_bezier_2d_f64(p, curve.p0, curve.p1, curve.p2)?;
            }
        }

        return if total_winding != 0 {
            Ok(-min_dist)
        } else {
            Ok(min_dist)
        };
    }

    let mut union_sdf = f64::INFINITY;
    for contour in &contours {
        let mut c_min_dist = f64::INFINITY;
        let mut c_winding = 0i32;
        for curve in &contour.curves {
            let d = sdf_quad_bezier_2d_f64(p, curve.p0, curve.p1, curve.p2)?;
            if d < c_min_dist {
                c_min_dist = d;
            }
            c_winding += winding_quad_bezier_2d_f64(p, curve.p0, curve.p1, curve.p2)?;
        }
        let c_sdf = if c_winding != 0 {
            -c_min_dist
        } else {
            c_min_dist
        };
        if c_sdf < union_sdf {
            union_sdf = c_sdf;
        }
    }

    Ok(union_sdf)
}

/// Packs Mode 2 Multi-Master closed quadratic Bézier curves into public-domain Lengyel/Slug
/// `f32` GPU curve texels and sorted 8-horizontal + 8-vertical spatial acceleration bands
/// (`VUX-SPEC-03` §3.2.2).
pub fn pack_slug_bands_f32(glyph_idx: u16, weight: u16) -> Result<SlugGlyphBuffers, VuxError> {
    let contours = build_mode2_contours(glyph_idx, weight);
    let total_curves: usize = contours.iter().map(|c| c.curves.len()).sum();

    if total_curves == 0 {
        let mut band_headers = Vec::with_capacity(SLUG_BAND_COUNT * 2);
        for _ in 0..SLUG_BAND_COUNT {
            band_headers.push([0u32, 0, 0, 0]);
        }
        for _ in 0..SLUG_BAND_COUNT {
            band_headers.push([0u32, 0, 1, 0]);
        }
        return Ok(SlugGlyphBuffers {
            curve_texels: Vec::new(),
            band_headers,
            band_indices: Vec::new(),
            bbox_em: [0.0, 0.0, 0.0, 0.0],
        });
    }

    let mut curve_texels = Vec::with_capacity(total_curves * 2);
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    // Collect quantized f32 curves and exact f32 per-curve bounding boxes so band binning
    // matches GPU shader f32 coordinates with zero boundary misses.
    let mut flat_bounds: Vec<(u32, f32, f32, f32, f32)> = Vec::with_capacity(total_curves);
    let mut c_idx = 0u32;
    for contour in &contours {
        for c in &contour.curves {
            let p0x = c.p0.x as f32;
            let p0y = c.p0.y as f32;
            let p1x = c.p1.x as f32;
            let p1y = c.p1.y as f32;
            let p2x = c.p2.x as f32;
            let p2y = c.p2.y as f32;

            let x0 = p0x.min(p1x).min(p2x);
            let x1 = p0x.max(p1x).max(p2x);
            let y0 = p0y.min(p1y).min(p2y);
            let y1 = p0y.max(p1y).max(p2y);
            if x0 < min_x {
                min_x = x0;
            }
            if x1 > max_x {
                max_x = x1;
            }
            if y0 < min_y {
                min_y = y0;
            }
            if y1 > max_y {
                max_y = y1;
            }
            curve_texels.push([p0x, p0y, p1x, p1y]);
            curve_texels.push([p2x, p2y, 0.0, 0.0]);
            flat_bounds.push((c_idx, x0, y0, x1, y1));
            c_idx += 1;
        }
    }

    const BAND_EPS: f32 = 1.0e-5;
    let span_x = (max_x - min_x).max(1.0e-6);
    let span_y = (max_y - min_y).max(1.0e-6);
    let mut band_headers = Vec::with_capacity(SLUG_BAND_COUNT * 2);
    let mut band_indices = Vec::new();

    // 8 Horizontal bands (axis = 0): sorted strictly descending by f32 max_x for Slug early-exit
    for b in 0..SLUG_BAND_COUNT {
        let by0 = min_y + span_y * (b as f32) / (SLUG_BAND_COUNT as f32) - BAND_EPS;
        let by1 = min_y + span_y * ((b + 1) as f32) / (SLUG_BAND_COUNT as f32) + BAND_EPS;
        let mut list: Vec<(u32, f32)> = Vec::new();
        for &(idx, _x0, y0, x1, y1) in &flat_bounds {
            // Skip strictly horizontal f32 curves (zero vertical ray-crossing contribution)
            if (y1 - y0) > 0.0 && y1 >= by0 && y0 <= by1 {
                list.push((idx, x1));
            }
        }
        list.sort_by(|a, b_item| {
            b_item
                .1
                .total_cmp(&a.1)
                .then_with(|| a.0.cmp(&b_item.0))
        });
        let offset = band_indices.len() as u32;
        let count = list.len() as u32;
        for (idx, _) in list {
            band_indices.push(idx);
        }
        band_headers.push([offset, count, 0, 0]);
    }

    // 8 Vertical bands (axis = 1): sorted strictly descending by f32 max_y
    for b in 0..SLUG_BAND_COUNT {
        let bx0 = min_x + span_x * (b as f32) / (SLUG_BAND_COUNT as f32) - BAND_EPS;
        let bx1 = min_x + span_x * ((b + 1) as f32) / (SLUG_BAND_COUNT as f32) + BAND_EPS;
        let mut list: Vec<(u32, f32)> = Vec::new();
        for &(idx, x0, _y0, x1, y1) in &flat_bounds {
            if (x1 - x0) > 0.0 && x1 >= bx0 && x0 <= bx1 {
                list.push((idx, y1));
            }
        }
        list.sort_by(|a, b_item| {
            b_item
                .1
                .total_cmp(&a.1)
                .then_with(|| a.0.cmp(&b_item.0))
        });
        let offset = band_indices.len() as u32;
        let count = list.len() as u32;
        for (idx, _) in list {
            band_indices.push(idx);
        }
        band_headers.push([offset, count, 1, 0]);
    }

    Ok(SlugGlyphBuffers {
        curve_texels,
        band_headers,
        band_indices,
        bbox_em: [min_x, min_y, max_x, max_y],
    })
}

#[inline]
const fn quad_aabb_2d(c: QuadCurve2D) -> [f64; 4] {
    [
        c.p0.x.min(c.p1.x).min(c.p2.x),
        c.p0.y.min(c.p1.y).min(c.p2.y),
        c.p0.x.max(c.p1.x).max(c.p2.x),
        c.p0.y.max(c.p1.y).max(c.p2.y),
    ]
}

#[inline]
const fn box_dist_sq_2d(p: Vec2, bb: [f64; 4]) -> f64 {
    let dx = if p.x < bb[0] {
        bb[0] - p.x
    } else if p.x > bb[2] {
        p.x - bb[2]
    } else {
        0.0
    };
    let dy = if p.y < bb[1] {
        bb[1] - p.y
    } else if p.y > bb[3] {
        p.y - bb[3]
    } else {
        0.0
    };
    dx * dx + dy * dy
}

/// Precompiled contour with per-curve and whole-contour 2D AABBs for zero-allocation Mode 2 SDF evaluation.
#[derive(Debug, Clone)]
pub struct CompiledMode2Contour {
    pub curves: Vec<QuadCurve2D>,
    pub curve_aabbs: Vec<[f64; 4]>,
    pub bbox: [f64; 4],
}

/// Precompiled per-`(glyph_idx, weight)` Mode 2 Multi-Master contour cache, eliminating per-pixel
/// heap allocations in CPU analytical SDF rasterization while preserving exact bit-for-bit parity
/// with `eval_glyph_mode2_sdf_f64`.
#[derive(Debug, Clone)]
pub struct CompiledMode2Glyph {
    pub sharp_master: bool,
    pub bbox_em: Option<[f64; 4]>,
    pub contours: Vec<CompiledMode2Contour>,
}

impl CompiledMode2Glyph {
    /// Builds and caches all Mode 2 closed quadratic Bézier contours and AABBs once per `(glyph_idx, weight)`.
    pub fn compile(glyph_idx: u16, weight: u16) -> Self {
        let (cp, _, _) = lookup_glyph_by_idx(glyph_idx);
        let sharp_master = is_native_sharp_master(cp);
        let raw = build_mode2_contours(glyph_idx, weight);
        let mut g_bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut contours = Vec::with_capacity(raw.len());
        for c in raw {
            let mut c_bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
            let mut curve_aabbs = Vec::with_capacity(c.curves.len());
            for &cv in &c.curves {
                let qbb = quad_aabb_2d(cv);
                c_bb[0] = c_bb[0].min(qbb[0]);
                c_bb[1] = c_bb[1].min(qbb[1]);
                c_bb[2] = c_bb[2].max(qbb[2]);
                c_bb[3] = c_bb[3].max(qbb[3]);
                curve_aabbs.push(qbb);
            }
            if !c.curves.is_empty() {
                g_bb[0] = g_bb[0].min(c_bb[0]);
                g_bb[1] = g_bb[1].min(c_bb[1]);
                g_bb[2] = g_bb[2].max(c_bb[2]);
                g_bb[3] = g_bb[3].max(c_bb[3]);
            }
            contours.push(CompiledMode2Contour {
                curves: c.curves,
                curve_aabbs,
                bbox: c_bb,
            });
        }
        let bbox_em = if contours.is_empty() || !g_bb[0].is_finite() {
            None
        } else {
            Some(g_bb)
        };
        Self {
            sharp_master,
            bbox_em,
            contours,
        }
    }

    /// Evaluates exact Mode 2 Multi-Master signed distance at `p` using AABB distance & winding pruning.
    pub fn eval_sdf(&self, p: Vec2) -> Result<f64, VuxError> {
        p.require_finite()?;
        if self.contours.is_empty() {
            return Ok(EMPTY_GLYPH_SDF_EM);
        }

        if self.sharp_master {
            let mut min_dist = f64::INFINITY;
            let mut prune_sq = f64::INFINITY;
            let mut total_winding = 0i32;

            for contour in &self.contours {
                let c_dbox_sq = box_dist_sq_2d(p, contour.bbox);
                let check_c_dist = c_dbox_sq <= prune_sq;
                let check_c_wind = p.y >= contour.bbox[1] - 1.0e-12
                    && p.y <= contour.bbox[3] + 1.0e-12
                    && p.x <= contour.bbox[2] + 1.0e-12;
                if !check_c_dist && !check_c_wind {
                    continue;
                }
                for (ci, &curve) in contour.curves.iter().enumerate() {
                    let qbb = contour.curve_aabbs[ci];
                    let check_dist = check_c_dist && box_dist_sq_2d(p, qbb) <= prune_sq;
                    let check_wind = check_c_wind
                        && p.y >= qbb[1] - 1.0e-12
                        && p.y <= qbb[3] + 1.0e-12
                        && p.x <= qbb[2] + 1.0e-12;
                    if !check_dist && !check_wind {
                        continue;
                    }
                    if check_dist {
                        let d = sdf_quad_bezier_2d_f64(p, curve.p0, curve.p1, curve.p2)?;
                        if d < min_dist {
                            min_dist = d;
                            let s = d * (1.0 + 1.0e-12);
                            prune_sq = s * s;
                        }
                    }
                    if check_wind {
                        total_winding += winding_quad_bezier_2d_f64(p, curve.p0, curve.p1, curve.p2)?;
                    }
                }
            }

            return if total_winding != 0 {
                Ok(-min_dist)
            } else {
                Ok(min_dist)
            };
        }

        let mut union_sdf = f64::INFINITY;
        for contour in &self.contours {
            let c_dbox_sq = box_dist_sq_2d(p, contour.bbox);
            if c_dbox_sq > 1.0e-18 {
                let u_lim = union_sdf * (1.0 + 1.0e-12);
                if union_sdf <= 0.0 || (union_sdf.is_finite() && c_dbox_sq > u_lim * u_lim) {
                    continue;
                }
            }
            let mut c_min_dist = f64::INFINITY;
            let mut c_prune_sq = f64::INFINITY;
            let mut c_winding = 0i32;
            for (ci, &curve) in contour.curves.iter().enumerate() {
                let qbb = contour.curve_aabbs[ci];
                let check_dist = box_dist_sq_2d(p, qbb) <= c_prune_sq;
                let check_wind = p.y >= qbb[1] - 1.0e-12
                    && p.y <= qbb[3] + 1.0e-12
                    && p.x <= qbb[2] + 1.0e-12;
                if !check_dist && !check_wind {
                    continue;
                }
                if check_dist {
                    let d = sdf_quad_bezier_2d_f64(p, curve.p0, curve.p1, curve.p2)?;
                    if d < c_min_dist {
                        c_min_dist = d;
                        let s = d * (1.0 + 1.0e-12);
                        c_prune_sq = s * s;
                    }
                }
                if check_wind {
                    c_winding += winding_quad_bezier_2d_f64(p, curve.p0, curve.p1, curve.p2)?;
                }
            }
            let c_sdf = if c_winding != 0 {
                -c_min_dist
            } else {
                c_min_dist
            };
            if c_sdf < union_sdf {
                union_sdf = c_sdf;
            }
        }

        Ok(union_sdf)
    }
}
