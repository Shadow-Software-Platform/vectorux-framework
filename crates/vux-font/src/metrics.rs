//! Analytical typography metrics, fixed Invariant B 3D pullback Lipschitz scaling,
//! Mode 1 2D/3D glyph SDF evaluation, and Theorem 3.2 Nyquist legibility enforcement.

use vux_math::VuxWarningCode;

#[cfg(feature = "f64")]
use vux_math::{
    OklchColor, PI, Transform3D, Vec2, Vec3, VuxError, abs_f64, atan2_f64, hypot_f64,
    require_finite, sdf_extruded_prism_f64, sdf_quad_bezier_2d_f64, sqrt_f64, tan_f64,
};

#[cfg(feature = "f64")]
use crate::kerning::stroke_radius_em;
#[cfg(feature = "f64")]
use crate::rom_mode1::{StrokeSegmentF64, for_each_stroke_f64};

/// Maximum permitted slant magnitude (`|psi| < pi / 3`).
#[cfg(feature = "f64")]
pub const MAX_SLANT_RAD: f64 = PI / 3.0;

/// Large finite exterior sentinel SDF distance (in em) for empty glyphs such as space (`U+0020`).
#[cfg(feature = "f64")]
pub const EMPTY_GLYPH_SDF_EM: f64 = 1000.0;

/// Dual-mode analytical rendering mode (`VUX-SPEC-03` §3.2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontMode {
    Mode1MinkowskiStroke,
    Mode2MultiMasterClosed,
}

/// Paragraph / span text base direction (`VUX-SPEC-03` §3.2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextDirection {
    Ltr,
    Rtl,
    Auto,
}

/// Host `f64` typographic styling descriptor (`VUX-SPEC-03` §3.2.2).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontStyle {
    pub size_em: f64,
    pub weight: u16,
    pub slant_rad: f64,
    pub extrude_depth: f64,
    pub tracking: f64,
    pub mode: FontMode,
    pub direction: TextDirection,
}

#[cfg(feature = "f64")]
impl Default for FontStyle {
    fn default() -> Self {
        Self {
            size_em: 1.0,
            weight: 400,
            slant_rad: 0.0,
            extrude_depth: 0.0,
            tracking: 0.0,
            mode: FontMode::Mode1MinkowskiStroke,
            direction: TextDirection::Auto,
        }
    }
}

/// Lifetime-free `Copy` span referencing a contiguous slice inside `&[PositionedGlyph]`
/// (`VUX-SPEC-03` §3.2.2).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphRunSpan {
    pub start: u32,
    pub len: u32,
    pub style: FontStyle,
    pub transform: Transform3D,
    pub color: OklchColor,
    pub dom_node_id: u32,
}

#[cfg(feature = "f64")]
impl GlyphRunSpan {
    /// Projects this font-layer span into Layer-0 `vux_math::GlyphRunSpan` for renderer interop.
    #[inline]
    pub const fn to_math_span(&self) -> vux_math::GlyphRunSpan {
        vux_math::GlyphRunSpan {
            start: self.start,
            len: self.len,
            size_em: self.style.size_em,
            weight: self.style.weight,
            slant_rad: self.style.slant_rad,
            extrude_depth: self.style.extrude_depth,
            tracking: self.style.tracking,
            transform: self.transform,
            color: self.color,
            dom_node_id: self.dom_node_id,
        }
    }
}

/// Theorem 3.2 Discrete Lattice Typographic Nyquist Legibility Classification (`VUX-SPEC-01` §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NyquistStatus {
    /// `glyph_w_px >= 5 && glyph_h_px >= 7`: Unambiguous full printable ASCII + mixed-case floor.
    FullAsciiLegible,
    /// `glyph_w_px >= 3 && glyph_h_px >= 5` (below `5x7`): Degraded uppercase-only legibility.
    DegradedUppercase,
    /// `< 3x5`: Below minimum typographic Nyquist bound; switch to symbolic Braille fallback.
    SymbolicBrailleFallback,
}

impl NyquistStatus {
    #[inline]
    pub const fn is_full_ascii_legible(self) -> bool {
        matches!(self, Self::FullAsciiLegible)
    }

    #[inline]
    pub const fn is_legible(self) -> bool {
        !matches!(self, Self::SymbolicBrailleFallback)
    }

    #[inline]
    pub const fn warning(self) -> Option<VuxWarningCode> {
        match self {
            Self::FullAsciiLegible => None,
            Self::DegradedUppercase | Self::SymbolicBrailleFallback => {
                Some(VuxWarningCode::NyquistBrailleFallback)
            }
        }
    }

    /// Tuple projection `(is_full_ascii_legible, optional_warning)` matching `VUX-SPEC-03` §3.2.2.
    #[inline]
    pub const fn to_tuple(self) -> (bool, Option<VuxWarningCode>) {
        (self.is_full_ascii_legible(), self.warning())
    }
}

/// Enforces Theorem 3.2 discrete lattice typographic Nyquist bounds (`5x7` full ASCII /
/// `3x5` degraded uppercase / symbolic Braille fallback below `3x5`).
///
/// Unconditionally available in `#![no_std]` with zero floating-point instructions.
#[inline]
pub const fn check_nyquist_legibility_px(glyph_w_px: u16, glyph_h_px: u16) -> NyquistStatus {
    if glyph_w_px >= 5 && glyph_h_px >= 7 {
        NyquistStatus::FullAsciiLegible
    } else if glyph_w_px >= 3 && glyph_h_px >= 5 {
        NyquistStatus::DegradedUppercase
    } else {
        NyquistStatus::SymbolicBrailleFallback
    }
}

/// Tuple convenience adapter returning `(is_full_ascii_legible, Option<VuxWarningCode>)`.
#[inline]
pub const fn check_nyquist_legibility_diag(
    glyph_w_px: u16,
    glyph_h_px: u16,
) -> (bool, Option<VuxWarningCode>) {
    check_nyquist_legibility_px(glyph_w_px, glyph_h_px).to_tuple()
}

/// Computes the exact Invariant B inverse-transform Lipschitz pullback scale (`VUX-SPEC-01` §5.2):
///
/// - For planar 2D (`extrude_depth == 0.0`): returns exact invertible 2x2 scale `s * sigma_min(S_psi)`.
/// - For extruded 3D (`extrude_depth > 0.0`): returns `min(s * sigma_min(S_psi), d)` guaranteeing
///   `||grad f_world||_2 <= 1.0` along all 3 axes (fixing 10x sphere-trace overshoot at `s=10, d=1`!).
#[cfg(feature = "f64")]
pub fn typo_pullback_scale(size: f64, slant_rad: f64, extrude_depth: f64) -> Result<f64, VuxError> {
    require_finite(size)?;
    require_finite(slant_rad)?;
    require_finite(extrude_depth)?;

    if size <= 0.0 || extrude_depth < 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    if abs_f64(slant_rad) >= MAX_SLANT_RAD {
        return Err(VuxError::SingularTransform);
    }

    let t = tan_f64(slant_rad);
    let abs_t = abs_f64(t);
    // Cancellation-free rationalized minimum singular value of shear matrix S_psi = [[1, t], [0, 1]]:
    // sigma_min(S_psi) = 0.5 * (sqrt(4 + t^2) - |t|) = 2 / (sqrt(4 + t^2) + |t|).
    let sigma_min_shear = 2.0 / (sqrt_f64(4.0 + t * t) + abs_t);
    let planar = size * sigma_min_shear;

    if extrude_depth == 0.0 {
        Ok(planar)
    } else {
        Ok(if planar < extrude_depth {
            planar
        } else {
            extrude_depth
        })
    }
}

/// Exact unsigned Euclidean distance from 2D point `p` to line segment `p0 -> p1`.
#[cfg(feature = "f64")]
#[inline]
pub(crate) fn dist_segment_2d_f64(p: Vec2, p0: Vec2, p1: Vec2) -> f64 {
    let ba = p1 - p0;
    let pa = p - p0;
    let ba_sq = ba.dot(ba);
    if ba_sq <= 1.0e-30 {
        return pa.length();
    }
    let h = (pa.dot(ba) / ba_sq).clamp(0.0, 1.0);
    (pa - ba * h).length()
}

/// Exact unsigned Euclidean distance from 2D point `p` to circular arc `(p0, p1, bulge = tan(sweep/4))`.
#[cfg(feature = "f64")]
pub(crate) fn dist_arc_2d_f64(p: Vec2, p0: Vec2, p1: Vec2, bulge: f64) -> f64 {
    let d = p1 - p0;
    let chord = d.length();
    if chord <= 1.0e-12 || abs_f64(bulge) <= 1.0e-9 {
        return dist_segment_2d_f64(p, p0, p1);
    }
    let mid = Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.y + p1.y));
    let n = Vec2::new(-d.y / chord, d.x / chord);
    let h = chord * (1.0 - bulge * bulge) / (4.0 * bulge);
    let center = mid + n * h;
    let radius = (p0 - center).length();

    // Check whether query angle lies within directed sweep from a0 to a0 + sweep
    let a0 = atan2_f64(p0.y - center.y, p0.x - center.x);
    let ap = atan2_f64(p.y - center.y, p.x - center.x);
    // sweep = 4 * atan(bulge) in (-2*pi, 2*pi)
    let sweep = 4.0 * vux_math::atan_f64(bulge);
    let tau = 2.0 * PI;
    let in_sector = if sweep >= 0.0 {
        let mut da = ap - a0;
        while da < 0.0 {
            da += tau;
        }
        while da >= tau {
            da -= tau;
        }
        da <= sweep
    } else {
        let mut da = a0 - ap;
        while da < 0.0 {
            da += tau;
        }
        while da >= tau {
            da -= tau;
        }
        da <= -sweep
    };

    if in_sector {
        abs_f64((p - center).length() - radius)
    } else {
        let d0 = (p - p0).length();
        let d1 = (p - p1).length();
        if d0 < d1 { d0 } else { d1 }
    }
}

/// Evaluates the exact exterior / 1-Lipschitz interior Mode 1 Minkowski 2D glyph SDF
/// in normalized em-space (`VUX-SPEC-01` §5.1, `VUX-SPEC-03` §3.2.2).
#[cfg(feature = "f64")]
pub fn eval_glyph_mode1_sdf_f64(
    glyph_idx: u16,
    p: Vec2,
    radius_em: f64,
) -> Result<f64, VuxError> {
    p.require_finite()?;
    require_finite(radius_em)?;
    if radius_em < 0.0 {
        return Err(VuxError::InvalidDimension);
    }

    let mut d_min = f64::INFINITY;
    let mut has_stroke = false;
    let mut err: Option<VuxError> = None;

    for_each_stroke_f64(glyph_idx, |seg| {
        if err.is_some() {
            return;
        }
        has_stroke = true;
        let d = match seg {
            StrokeSegmentF64::Line { p0, p1 } => dist_segment_2d_f64(p, p0, p1),
            StrokeSegmentF64::Quad { p0, p1, p2 } => match sdf_quad_bezier_2d_f64(p, p0, p1, p2) {
                Ok(v) => v,
                Err(e) => {
                    err = Some(e);
                    return;
                }
            },
            StrokeSegmentF64::Arc { p0, p1, bulge } => dist_arc_2d_f64(p, p0, p1, bulge),
        };
        if d < d_min {
            d_min = d;
        }
    });

    if let Some(e) = err {
        return Err(e);
    }
    if !has_stroke {
        return Ok(f64::INFINITY);
    }
    Ok(d_min - radius_em)
}

/// Evaluates the analytical 3D glyph SDF with fixed Invariant B Lipschitz pullback scaling
/// (`min(s * sigma_min(S_psi), d)` for `d > 0`, and safe invertible 2D branch for `d == 0.0`).
///
/// Guarantees `||grad_world f||_2 <= 1.0` across all 3 spatial axes (zero sphere-trace overshoot).
#[cfg(feature = "f64")]
pub fn eval_glyph_3d_sdf_f64(
    glyph_idx: u16,
    world_p: Vec3,
    pen_origin: Vec3,
    style: &FontStyle,
    bevel_em: f64,
) -> Result<f64, VuxError> {
    world_p.require_finite()?;
    pen_origin.require_finite()?;
    require_finite(style.size_em)?;
    require_finite(style.slant_rad)?;
    require_finite(style.extrude_depth)?;
    require_finite(bevel_em)?;
    if bevel_em < 0.0 {
        return Err(VuxError::InvalidDimension);
    }

    let lip = typo_pullback_scale(style.size_em, style.slant_rad, style.extrude_depth)?;
    require_finite(lip)?;
    let q = world_p - pen_origin;
    q.require_finite()?;
    let t = tan_f64(style.slant_rad);
    // Pullback through M_2D^{-1} = (1/s) * [[1, -tan(psi)], [0, 1]]
    let y_em = q.y / style.size_em;
    let x_em = (q.x - t * q.y) / style.size_em;
    let p_em = Vec2::new(x_em, y_em);
    p_em.require_finite()?;

    let f_2d_em = match style.mode {
        FontMode::Mode1MinkowskiStroke => {
            eval_glyph_mode1_sdf_f64(glyph_idx, p_em, stroke_radius_em(style.weight))?
        }
        FontMode::Mode2MultiMasterClosed => {
            #[cfg(feature = "font-mode2")]
            {
                crate::mode2_outline::eval_glyph_mode2_sdf_f64(glyph_idx, style.weight, p_em)?
            }
            #[cfg(not(feature = "font-mode2"))]
            {
                eval_glyph_mode1_sdf_f64(glyph_idx, p_em, stroke_radius_em(style.weight))?
            }
        }
    };
    let is_empty_glyph = crate::rom_mode1::glyph_commands(glyph_idx).is_empty();
    let f_2d_safe = if is_empty_glyph {
        EMPTY_GLYPH_SDF_EM
    } else if !f_2d_em.is_finite() {
        return Err(VuxError::DomainOverflow);
    } else {
        f_2d_em
    };

    let res = if style.extrude_depth == 0.0 {
        // Safe planar 2D sheet in 3D: exact 1-Lipschitz Euclidean distance to the z = 0 sheet
        // (||grad_world f||_2 <= 1.0 everywhere, including across q.z == 0.0!).
        let d_xy = f_2d_safe * lip;
        let d_ext = if d_xy > 0.0 { d_xy } else { 0.0 };
        hypot_f64(d_ext, q.z)
    } else {
        // 3D Extruded Invariant B pullback: cached local glyph occupies z_local in [-0.5, +0.5].
        let z_local = q.z / style.extrude_depth;
        require_finite(z_local)?;
        let bevel_clamped = if bevel_em > 0.5 { 0.5 } else { bevel_em };
        let f_local_3d = sdf_extruded_prism_f64(f_2d_safe, z_local, 0.5, bevel_clamped)?;
        lip * f_local_3d
    };
    require_finite(res)?;
    Ok(res)
}

#[cfg(all(feature = "f64", feature = "alloc"))]
#[inline]
fn stroke_segment_aabb_em(seg: StrokeSegmentF64) -> [f64; 4] {
    match seg {
        StrokeSegmentF64::Line { p0, p1 } => [
            p0.x.min(p1.x),
            p0.y.min(p1.y),
            p0.x.max(p1.x),
            p0.y.max(p1.y),
        ],
        StrokeSegmentF64::Quad { p0, p1, p2 } => [
            p0.x.min(p1.x).min(p2.x),
            p0.y.min(p1.y).min(p2.y),
            p0.x.max(p1.x).max(p2.x),
            p0.y.max(p1.y).max(p2.y),
        ],
        StrokeSegmentF64::Arc { p0, p1, bulge } => {
            let d = p1 - p0;
            let chord = d.length();
            if chord <= 1.0e-12 || abs_f64(bulge) <= 1.0e-9 {
                [
                    p0.x.min(p1.x),
                    p0.y.min(p1.y),
                    p0.x.max(p1.x),
                    p0.y.max(p1.y),
                ]
            } else {
                let mid = Vec2::new(0.5 * (p0.x + p1.x), 0.5 * (p0.y + p1.y));
                let n = Vec2::new(-d.y / chord, d.x / chord);
                let h = chord * (1.0 - bulge * bulge) / (4.0 * bulge);
                let center = mid + n * h;
                let r = (p0 - center).length();
                [
                    p0.x.min(p1.x).min(center.x - r),
                    p0.y.min(p1.y).min(center.y - r),
                    p0.x.max(p1.x).max(center.x + r),
                    p0.y.max(p1.y).max(center.y + r),
                ]
            }
        }
    }
}

/// Precompiled per-glyph Mode 1 stroke table with exact conservative 2D segment AABBs,
/// accelerating repeated pixel evaluations without per-pixel ROM decoding or redundant curve solves.
#[cfg(all(feature = "f64", feature = "alloc"))]
#[derive(Debug, Clone)]
pub struct CompiledMode1Glyph {
    pub bbox_em: Option<[f64; 4]>,
    strokes: alloc::vec::Vec<(StrokeSegmentF64, [f64; 4])>,
}

#[cfg(all(feature = "f64", feature = "alloc"))]
impl CompiledMode1Glyph {
    /// Decodes and caches all Mode 1 centerline segments and tight AABBs for `glyph_idx`.
    pub fn compile(glyph_idx: u16) -> Self {
        let mut strokes = alloc::vec::Vec::new();
        let mut bb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for_each_stroke_f64(glyph_idx, |seg| {
            let sbb = stroke_segment_aabb_em(seg);
            bb[0] = bb[0].min(sbb[0]);
            bb[1] = bb[1].min(sbb[1]);
            bb[2] = bb[2].max(sbb[2]);
            bb[3] = bb[3].max(sbb[3]);
            strokes.push((seg, sbb));
        });
        let bbox_em = if strokes.is_empty() { None } else { Some(bb) };
        Self { bbox_em, strokes }
    }

    /// Evaluates exact Mode 1 2D SDF at em-space `p` with segment AABB lower-bound pruning.
    pub fn eval_sdf(&self, p: Vec2, radius_em: f64) -> Result<f64, VuxError> {
        p.require_finite()?;
        require_finite(radius_em)?;
        if radius_em < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        if self.strokes.is_empty() {
            return Ok(f64::INFINITY);
        }
        let mut d_min = f64::INFINITY;
        let mut prune_sq = f64::INFINITY;
        for &(seg, sbb) in &self.strokes {
            let dx = if p.x < sbb[0] {
                sbb[0] - p.x
            } else if p.x > sbb[2] {
                p.x - sbb[2]
            } else {
                0.0
            };
            let dy = if p.y < sbb[1] {
                sbb[1] - p.y
            } else if p.y > sbb[3] {
                p.y - sbb[3]
            } else {
                0.0
            };
            if dx * dx + dy * dy > prune_sq {
                continue;
            }
            let d = match seg {
                StrokeSegmentF64::Line { p0, p1 } => dist_segment_2d_f64(p, p0, p1),
                StrokeSegmentF64::Quad { p0, p1, p2 } => sdf_quad_bezier_2d_f64(p, p0, p1, p2)?,
                StrokeSegmentF64::Arc { p0, p1, bulge } => dist_arc_2d_f64(p, p0, p1, bulge),
            };
            if d < d_min {
                d_min = d;
                let s = d * (1.0 + 1.0e-12);
                prune_sq = s * s;
            }
        }
        Ok(d_min - radius_em)
    }
}
