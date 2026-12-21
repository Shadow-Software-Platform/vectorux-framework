//! Backend 5 (Class 2): HPGL-2 Pen Plotter Stream & XY Analog Oscilloscope DAC Beam Emitter
//! with Mandatory Front-to-Back (`traverse_ftb`) Analytical Hidden-Line Occlusion Clipping
//! (`VUX-SPEC-03` §3.5.2, `NFR-04`).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` and `#![forbid(unsafe_code)]`.
//! - Uses Tier 2 `RenderBsp3D` **Front-to-Back (`BspTraverseOrder::FrontToBack`)** traversal.
//! - Decomposes concave `ClosedContour2D` & star `Superellipse` occluders via ear-clipping
//!   triangulation, checks effective fill opacity (`fill.a > 0.5`), evaluates exact 3D plane
//!   depth at stroke/glyph overlap points for tilted panels, and selects camera-facing faces
//!   for `ExtrudedRoundedRect`/`RoundedBox` (`DEF-RT-06`).
//! - Exports BOTH canonical HPGL-2 (`IN;SP1;PUx,y;PDx,y;...;PU;`) AND XY analog oscilloscope
//!   DAC beam buffers `Vec<(i16, i16, u8)>` (signed X, signed Y, Z-blanking intensity).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write;

use vux_bsp::BspTraverseOrder;
use vux_font::{FontMode, StrokeSegmentF64, for_each_stroke_f64};
#[cfg(feature = "font-mode2")]
use vux_font::build_mode2_contours;
use vux_math::{
    ContourSeg2D, DisplayClass, GradientStop, PaintStyle, PrimitiveGeom, QuadBezier3,
    RenderPrimitive, TAU, Transform3D, Vec2, Vec3, VuxError, abs_f64, cos_f64, flatten_cubic_f64,
    flatten_quad_f64, round_ties_even_f64, sin_f64, tan_f64,
};

use crate::backend::{
    BackendId, CameraRig, DisplayBackend, RenderInput, RenderOutput, arc_to_quads_2d,
    checked_subslice, collect_bsp_order, eval_paint_style, validate_render_input_finite,
};
use crate::svg_path::convex_hull_2d_f64;

/// Output wire mode for `PlotterHpglBackend`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotterOutputMode {
    /// Canonical HPGL-2 ASCII vector pen stream (`IN;SP1;PU...;PD...;PU;`).
    Hpgl2,
    /// Packed 5-byte little-endian XY analog oscilloscope DAC stream (`(i16, i16, u8)`).
    XyOscilloscopeDac,
}

/// Diagnostic occlusion statistics returned by `extract_visible_segments`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HpglClipStats {
    pub input_segments: usize,
    pub visible_segments_emitted: usize,
    pub fully_occluded_culled: usize,
    pub partially_clipped_splits: usize,
    pub opaque_occluders_registered: usize,
}

/// Projected 2D screen stroke segment `(start, end)`.
pub type ScreenSegment2D = (Vec2, Vec2);

/// Result bundle of visible hidden-line-clipped screen segments + diagnostics.
#[derive(Debug, Clone)]
pub struct VisibleSegmentsOutput {
    pub segments: Vec<ScreenSegment2D>,
    pub stats: HpglClipStats,
    pub primitives_drawn: u32,
    pub glyphs_drawn: u32,
    pub max_bsp_depth_visited: u8,
}

/// Class 2 HPGL-2 Pen Plotter & XY Oscilloscope Vector Backend.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlotterHpglBackend {
    pub mode: PlotterOutputMode,
    /// Horizontal plotter coordinate extent (default `10_000.0` HPGL units = 250 mm).
    pub plotter_units_x: f64,
    /// Vertical plotter coordinate extent (default `7_500.0` HPGL units = 187.5 mm).
    pub plotter_units_y: f64,
    /// Maximum chordal flattening tolerance in world/screen units (`<= 0.5 delta_D`).
    pub flatten_tol: f64,
    /// Enables analytical Front-to-Back hidden-line occlusion clipping (default `true`).
    pub enable_hidden_line_clip: bool,
}

impl Default for PlotterHpglBackend {
    #[inline]
    fn default() -> Self {
        Self::hpgl2()
    }
}

impl PlotterHpglBackend {
    /// Standard HPGL-2 pen plotter backend with FTB hidden-line clipping enabled.
    #[inline]
    pub const fn hpgl2() -> Self {
        Self {
            mode: PlotterOutputMode::Hpgl2,
            plotter_units_x: 10_000.0,
            plotter_units_y: 7_500.0,
            flatten_tol: 0.01,
            enable_hidden_line_clip: true,
        }
    }

    /// Analog XY oscilloscope DAC vector beam backend with FTB hidden-line clipping enabled.
    #[inline]
    pub const fn xy_oscilloscope() -> Self {
        Self {
            mode: PlotterOutputMode::XyOscilloscopeDac,
            ..Self::hpgl2()
        }
    }

    /// Evaluates visible clipped 2D screen segments `(a, b)` in Front-to-Back order plus stats.
    pub fn extract_visible_segments(
        &self,
        input: &RenderInput<'_>,
    ) -> Result<VisibleSegmentsOutput, VuxError> {
        validate_render_input_finite(input)?;
        let rig = CameraRig::from_camera(input.camera, input.viewport)?;
        let (order, max_depth) = collect_bsp_order(input, BspTraverseOrder::FrontToBack);

        let mut occluders: Vec<Occluder2D> = Vec::new();
        let mut visible_segs: Vec<(Vec2, Vec2)> = Vec::new();
        let mut stats = HpglClipStats::default();
        let mut primitives_drawn = 0u32;

        for prim_idx in order {
            let prim = &input.primitives[prim_idx];
            let (raw_segs, prim_occs) =
                extract_primitive_strokes_and_occluders(prim, &rig, input.contour_segs, self.flatten_tol)?;

            for &seg in &raw_segs {
                stats.input_segments += 1;
                if !self.enable_hidden_line_clip || occluders.is_empty() {
                    if let Some(cl) = clip_segment_to_viewport(seg.a, seg.b, rig.width, rig.height) {
                        visible_segs.push(cl);
                        stats.visible_segments_emitted += 1;
                    }
                } else {
                    let mut spans = vec![(0.0f64, 1.0f64)];
                    for occ in &occluders {
                        spans = subtract_intervals_by_occluder_depth(seg, &spans, occ, &rig);
                        if spans.is_empty() {
                            break;
                        }
                    }
                    if spans.is_empty() {
                        stats.fully_occluded_culled += 1;
                    } else {
                        if spans.len() > 1 || spans[0].0 > 1.0e-6 || spans[0].1 < 1.0 - 1.0e-6 {
                            stats.partially_clipped_splits += 1;
                        }
                        for (t0, t1) in spans {
                            let pa = seg.a.lerp(seg.b, t0);
                            let pb = seg.a.lerp(seg.b, t1);
                            if (pb - pa).length() > 1.0e-4
                                && let Some(cl) =
                                    clip_segment_to_viewport(pa, pb, rig.width, rig.height)
                            {
                                visible_segs.push(cl);
                                stats.visible_segments_emitted += 1;
                            }
                        }
                    }
                }
            }

            // Register this primitive's occluder polygon(s) ONLY when BOTH `material.opaque` AND
            // effective fill opacity > 0.5 (`DEF-RT-06`).
            if prim.material.opaque
                && !prim_occs.is_empty()
                && is_fill_opaque(prim.material.fill, input.gradient_stops, input.pattern_prims)?
            {
                occluders.extend(prim_occs);
                stats.opaque_occluders_registered += 1;
            }
            primitives_drawn = primitives_drawn.saturating_add(1);
        }

        // Flatten and clip all vector glyph runs against opaque occluders strictly in front of them
        // using exact per-point 3D plane depth (`DEF-RT-06`)!
        let mut glyphs_drawn = 0u32;
        for run in input.glyph_runs {
            let start = run.start as usize;
            let end = start
                .saturating_add(run.len as usize)
                .min(input.positioned_glyphs.len());
            if start >= end {
                continue;
            }
            let use_mode2 = run.style.mode == FontMode::Mode2MultiMasterClosed;

            for g in &input.positioned_glyphs[start..end] {
                if g.scale <= 0.0 || !g.scale.is_finite() {
                    continue;
                }
                let shear = tan_f64(g.slant_rad.clamp(-1.0, 1.0));

                let mut g_segs: Vec<DepthSegment2D> = Vec::new();
                extract_glyph_screen_segments(
                    &rig,
                    &run.transform,
                    g.glyph_idx,
                    g.weight,
                    g.pen_x,
                    g.pen_y,
                    g.pen_z,
                    g.scale,
                    shear,
                    use_mode2,
                    &mut g_segs,
                );

                for seg in g_segs {
                    stats.input_segments += 1;
                    let mut spans = vec![(0.0f64, 1.0f64)];
                    if self.enable_hidden_line_clip {
                        for occ in &occluders {
                            spans = subtract_intervals_by_occluder_depth(seg, &spans, occ, &rig);
                            if spans.is_empty() {
                                break;
                            }
                        }
                    }
                    if spans.is_empty() {
                        stats.fully_occluded_culled += 1;
                    } else {
                        for (t0, t1) in spans {
                            let pa = seg.a.lerp(seg.b, t0);
                            let pb = seg.a.lerp(seg.b, t1);
                            if (pb - pa).length() > 1.0e-4
                                && let Some(cl) =
                                    clip_segment_to_viewport(pa, pb, rig.width, rig.height)
                            {
                                visible_segs.push(cl);
                                stats.visible_segments_emitted += 1;
                            }
                        }
                    }
                }
                glyphs_drawn = glyphs_drawn.saturating_add(1);
            }
        }

        Ok(VisibleSegmentsOutput {
            segments: visible_segs,
            stats,
            primitives_drawn,
            glyphs_drawn,
            max_bsp_depth_visited: max_depth,
        })
    }

    /// Renders the scene directly into an analog XY oscilloscope DAC vector beam buffer
    /// `Vec<(x: i16, y: i16, z_intensity: u8)>` (`z = 0` blanked slew, `z = 255` beam on).
    pub fn render_xy_dac(&self, input: &RenderInput<'_>) -> Result<Vec<(i16, i16, u8)>, VuxError> {
        validate_render_input_finite(input)?;
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(Vec::new());
        }
        let vis = self.extract_visible_segments(input)?;
        Ok(segments_to_xy_dac(
            &vis.segments,
            input.viewport.width as f64,
            input.viewport.height as f64,
        ))
    }
}

/// Checks whether a primitive's fill paint actually has opaque alpha (`> 0.5`) so transparent
/// wireframe/outline-only primitives never falsely register as opaque occluders (`DEF-RT-06`).
fn is_fill_opaque(
    paint: PaintStyle,
    stops: &[GradientStop],
    pattern_prims: &[RenderPrimitive],
) -> Result<bool, VuxError> {
    match paint {
        PaintStyle::Solid(col) => Ok(col.a > 0.5),
        PaintStyle::LinearGradient { .. } | PaintStyle::RadialGradient { .. } => {
            let c0 = eval_paint_style(paint, Vec2::new(0.0, 0.0), stops, pattern_prims)?;
            let cm = eval_paint_style(paint, Vec2::new(0.5, 0.5), stops, pattern_prims)?;
            let c1 = eval_paint_style(paint, Vec2::new(1.0, 1.0), stops, pattern_prims)?;
            Ok(c0.a > 0.5 && cm.a > 0.5 && c1.a > 0.5)
        }
        PaintStyle::Pattern { .. } => {
            let cm = eval_paint_style(paint, Vec2::new(0.5, 0.5), stops, pattern_prims)?;
            Ok(cm.a > 0.5)
        }
    }
}

/// Projected 2D screen stroke segment tagged with exact camera-space forward endpoint depths.
#[derive(Debug, Clone, Copy)]
struct DepthSegment2D {
    a: Vec2,
    b: Vec2,
    depth_a: f64,
    depth_b: f64,
}

impl DepthSegment2D {
    #[inline]
    const fn new(a: Vec2, b: Vec2, depth_a: f64, depth_b: f64) -> Self {
        Self {
            a,
            b,
            depth_a,
            depth_b,
        }
    }

    /// Evaluates perspective-correct (or linear orthographic) camera forward depth at parameter `t`.
    #[inline]
    fn depth_at(&self, t: f64, orthographic: bool) -> f64 {
        if orthographic {
            self.depth_a + (self.depth_b - self.depth_a) * t
        } else {
            let inv_a = 1.0 / self.depth_a.max(1.0e-9);
            let inv_b = 1.0 / self.depth_b.max(1.0e-9);
            let inv = inv_a + (inv_b - inv_a) * t;
            if inv > 1.0e-12 {
                1.0 / inv
            } else {
                self.depth_a
            }
        }
    }
}

/// Exact depth model for an opaque 2D occluder polygon.
#[derive(Debug, Clone, Copy)]
enum OccluderDepth {
    /// Exact 3D world-space plane `(point_w, unit_normal_w)` evaluated via primary ray intersection.
    Plane {
        point_w: Vec3,
        normal_w: Vec3,
        fallback_depth: f64,
    },
    /// Constant front-most camera depth (curved 3D solids like `Sphere`/`Capsule`).
    Constant(f64),
}

impl OccluderDepth {
    #[inline]
    fn depth_at_screen(&self, s: Vec2, rig: &CameraRig) -> f64 {
        match *self {
            Self::Constant(d) => d,
            Self::Plane {
                point_w,
                normal_w,
                fallback_depth,
            } => {
                let (ro, rd) = rig.ray_for_pixel(s.x, s.y);
                let denom = rd.dot(normal_w);
                if abs_f64(denom) > 1.0e-12 {
                    let t = (point_w - ro).dot(normal_w) / denom;
                    if t > 0.0 {
                        let hit_w = ro + rd * t;
                        return rig.world_to_cam(hit_w).z;
                    }
                }
                fallback_depth
            }
        }
    }
}

/// Projected 2D CCW convex opaque occluder polygon with exact depth model.
#[derive(Debug, Clone)]
pub(crate) struct Occluder2D {
    /// Strictly CCW-oriented vertices (signed area > 0).
    verts: Vec<Vec2>,
    /// Axis-aligned 2D screen bounding box `[min_x, min_y, max_x, max_y]`.
    bbox: [f64; 4],
    /// Exact 3D plane or front-most depth model.
    depth: OccluderDepth,
}

impl Occluder2D {
    /// Builds a normalized strictly-CCW convex occluder from already-convex vertices, rejecting degenerate.
    fn from_convex_verts(mut verts: Vec<Vec2>, depth: OccluderDepth) -> Option<Self> {
        if verts.len() < 3 {
            return None;
        }
        let mut area2 = 0.0f64;
        for i in 0..verts.len() {
            let a = verts[i];
            let b = verts[(i + 1) % verts.len()];
            area2 += a.x * b.y - b.x * a.y;
        }
        if abs_f64(area2) <= 1.0e-6 {
            return None;
        }
        if area2 < 0.0 {
            verts.reverse();
        }
        let mut mn_x = f64::INFINITY;
        let mut mn_y = f64::INFINITY;
        let mut mx_x = f64::NEG_INFINITY;
        let mut mx_y = f64::NEG_INFINITY;
        for &v in &verts {
            if v.x < mn_x {
                mn_x = v.x;
            }
            if v.y < mn_y {
                mn_y = v.y;
            }
            if v.x > mx_x {
                mx_x = v.x;
            }
            if v.y > mx_y {
                mx_y = v.y;
            }
        }
        Some(Self {
            verts,
            bbox: [mn_x, mn_y, mx_x, mx_y],
            depth,
        })
    }

    /// Builds a normalized strictly-CCW convex hull occluder from a convex point cloud.
    fn from_points(pts: &[Vec2], depth: OccluderDepth) -> Option<Self> {
        let hull = convex_hull_2d_f64(pts);
        Self::from_convex_verts(hull, depth)
    }

    /// Builds a strictly-CCW triangle occluder from ear-clipping output.
    fn from_triangle(tri: [Vec2; 3], depth: OccluderDepth) -> Option<Self> {
        Self::from_convex_verts(vec![tri[0], tri[1], tri[2]], depth)
    }
}

#[inline]
fn cross_2d(o: Vec2, a: Vec2, b: Vec2) -> f64 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

#[inline]
fn point_in_ccw_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    const EPS: f64 = -1.0e-9;
    cross_2d(a, b, p) >= EPS && cross_2d(b, c, p) >= EPS && cross_2d(c, a, p) >= EPS
}

/// Decomposes any simple (convex or concave) 2D closed polygon ring into strictly CCW triangles
/// via ear-clipping (`DEF-RT-06`), ensuring empty concave bays never falsely occlude lines!
fn ear_clip_polygon_2d(raw_pts: &[Vec2]) -> Vec<[Vec2; 3]> {
    let mut ring: Vec<Vec2> = Vec::with_capacity(raw_pts.len());
    for &p in raw_pts {
        if ring
            .last()
            .is_none_or(|&prev| (p - prev).length_sq() > 1.0e-12)
        {
            ring.push(p);
        }
    }
    while ring.len() > 1 && (ring[0] - ring[ring.len() - 1]).length_sq() <= 1.0e-12 {
        ring.pop();
    }
    if ring.len() < 3 {
        return Vec::new();
    }

    let mut area2 = 0.0f64;
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        area2 += a.x * b.y - b.x * a.y;
    }
    if abs_f64(area2) <= 1.0e-6 {
        return Vec::new();
    }
    if area2 < 0.0 {
        ring.reverse();
    }

    let mut tris = Vec::with_capacity(ring.len().saturating_sub(2));
    let max_iters = ring.len().saturating_mul(ring.len()).saturating_add(32);
    let mut iter = 0usize;

    while ring.len() > 3 && iter < max_iters {
        iter += 1;
        let m = ring.len();

        // Prune degenerate collinear vertices first so ear tests remain clean.
        let mut pruned_collinear = false;
        for i in 0..m {
            let a = ring[(i + m - 1) % m];
            let b = ring[i];
            let c = ring[(i + 1) % m];
            if abs_f64(cross_2d(a, b, c)) <= 1.0e-9 && (b - a).dot(c - b) >= -1.0e-9 {
                ring.remove(i);
                pruned_collinear = true;
                break;
            }
        }
        if pruned_collinear {
            continue;
        }

        let mut clipped = false;
        for i in 0..m {
            let i_prev = (i + m - 1) % m;
            let i_next = (i + 1) % m;
            let a = ring[i_prev];
            let b = ring[i];
            let c = ring[i_next];
            if cross_2d(a, b, c) <= 1.0e-9 {
                continue;
            }
            let mut has_inside = false;
            for (j, &q) in ring.iter().enumerate() {
                if j == i_prev || j == i || j == i_next {
                    continue;
                }
                if (q - a).length_sq() <= 1.0e-12
                    || (q - b).length_sq() <= 1.0e-12
                    || (q - c).length_sq() <= 1.0e-12
                {
                    continue;
                }
                if point_in_ccw_triangle(q, a, b, c) {
                    has_inside = true;
                    break;
                }
            }
            if !has_inside {
                tris.push([a, b, c]);
                ring.remove(i);
                clipped = true;
                break;
            }
        }

        if !clipped {
            break;
        }
    }

    if ring.len() == 3 && cross_2d(ring[0], ring[1], ring[2]) > 1.0e-9 {
        tris.push([ring[0], ring[1], ring[2]]);
    }
    tris
}

/// Exact Cyrus-Beck parametric intersection `[t_enter, t_exit] ⊆ [0, 1]` of segment `a -> b`
/// with the interior of CCW convex polygon `occ`.
fn cyrus_beck_occluded_interval(a: Vec2, b: Vec2, occ: &Occluder2D) -> Option<(f64, f64)> {
    // Fast AABB rejection.
    let sx0 = a.x.min(b.x);
    let sx1 = a.x.max(b.x);
    let sy0 = a.y.min(b.y);
    let sy1 = a.y.max(b.y);
    if sx1 < occ.bbox[0] - 1.0e-9
        || sx0 > occ.bbox[2] + 1.0e-9
        || sy1 < occ.bbox[1] - 1.0e-9
        || sy0 > occ.bbox[3] + 1.0e-9
    {
        return None;
    }

    let d = b - a;
    let mut t_enter = 0.0f64;
    let mut t_exit = 1.0f64;
    let n = occ.verts.len();

    for i in 0..n {
        let v0 = occ.verts[i];
        let v1 = occ.verts[(i + 1) % n];
        let edge = v1 - v0;
        // Strictly inward normal for CCW polygon (signed area > 0).
        let n_in = Vec2::new(-edge.y, edge.x);
        let num = (a - v0).dot(n_in);
        let den = d.dot(n_in);

        if abs_f64(den) <= 1.0e-15 {
            if num < -1.0e-9 {
                return None;
            }
        } else {
            let t = -num / den;
            if den > 0.0 {
                if t > t_enter {
                    t_enter = t;
                }
            } else if t < t_exit {
                t_exit = t;
            }
            if t_enter > t_exit + 1.0e-12 {
                return None;
            }
        }
    }

    if t_exit > t_enter + 1.0e-9 {
        Some((t_enter.clamp(0.0, 1.0), t_exit.clamp(0.0, 1.0)))
    } else {
        None
    }
}

/// Subtracts the depth-verified occluded parameter interval of `occ` from all active visible spans
/// on `seg`, evaluating exact 3D occluder plane depth at the overlap (`DEF-RT-06`).
fn subtract_intervals_by_occluder_depth(
    seg: DepthSegment2D,
    spans: &[(f64, f64)],
    occ: &Occluder2D,
    rig: &CameraRig,
) -> Vec<(f64, f64)> {
    let Some((occ_lo, occ_hi)) = cyrus_beck_occluded_interval(seg.a, seg.b, occ) else {
        return spans.to_vec();
    };

    const DEPTH_EPS: f64 = 1.0e-4;
    let eval_margin = |t: f64| -> f64 {
        let s = seg.a.lerp(seg.b, t);
        let occ_d = occ.depth.depth_at_screen(s, rig);
        let seg_d = seg.depth_at(t, rig.orthographic);
        // Negative => occluder is strictly in front of segment at screen point `s`.
        occ_d - seg_d
    };

    let d_lo = eval_margin(occ_lo);
    let d_hi = eval_margin(occ_hi);
    let d_mid = eval_margin(0.5 * (occ_lo + occ_hi));
    let lo_occ = d_lo < -DEPTH_EPS;
    let hi_occ = d_hi < -DEPTH_EPS;

    let (eff_lo, eff_hi) = if lo_occ && hi_occ {
        (occ_lo, occ_hi)
    } else if !lo_occ && !hi_occ && d_mid >= -DEPTH_EPS {
        return spans.to_vec();
    } else if lo_occ != hi_occ {
        let denom = d_hi - d_lo;
        let frac = if abs_f64(denom) > 1.0e-12 {
            ((-DEPTH_EPS - d_lo) / denom).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let t_cross = occ_lo + (occ_hi - occ_lo) * frac;
        if lo_occ {
            (occ_lo, t_cross)
        } else {
            (t_cross, occ_hi)
        }
    } else {
        (occ_lo, occ_hi)
    };

    const EPS: f64 = 1.0e-7;
    if eff_hi <= eff_lo + EPS {
        return spans.to_vec();
    }
    let mut out = Vec::with_capacity(spans.len() + 1);
    for &(s0, s1) in spans {
        if eff_hi <= s0 + EPS || eff_lo >= s1 - EPS {
            out.push((s0, s1));
        } else {
            if eff_lo > s0 + EPS {
                out.push((s0, eff_lo));
            }
            if eff_hi < s1 - EPS {
                out.push((eff_hi, s1));
            }
        }
    }
    out
}

/// Liang-Barsky clip of 2D screen segment `(a, b)` against `[0, w] x [0, h]`.
fn clip_segment_to_viewport(a: Vec2, b: Vec2, w: f64, h: f64) -> Option<(Vec2, Vec2)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let p = [-dx, dx, -dy, dy];
    let q = [a.x, w - a.x, a.y, h - a.y];
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for i in 0..4 {
        if abs_f64(p[i]) <= 1.0e-15 {
            if q[i] < 0.0 {
                return None;
            }
        } else {
            let t = q[i] / p[i];
            if p[i] < 0.0 {
                if t > t0 {
                    t0 = t;
                }
            } else if t < t1 {
                t1 = t;
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    Some((a.lerp(b, t0), a.lerp(b, t1)))
}

/// Extracts front-facing planar faces & edge segments for an oriented 3D box `[center ± (hx,hy,hz)]`
/// so both `+Z` and `-Z` (and oblique) views register exact front-most face occluders (`DEF-RT-06`).
fn extract_box_front_faces_and_occluders(
    center: Vec3,
    hx: f64,
    hy: f64,
    hz: f64,
    xf: &Transform3D,
    rig: &CameraRig,
) -> (Vec<DepthSegment2D>, Vec<Occluder2D>) {
    let mut segs = Vec::new();
    let mut occs = Vec::new();
    let box_center_w = xf.transform_point(center);

    let emit_face = |local_quad: [Vec3; 4],
                     check_front: bool,
                     segs: &mut Vec<DepthSegment2D>,
                     occs: &mut Vec<Occluder2D>| {
        let wc = [
            xf.transform_point(local_quad[0]),
            xf.transform_point(local_quad[1]),
            xf.transform_point(local_quad[2]),
            xf.transform_point(local_quad[3]),
        ];
        let fc_w = (wc[0] + wc[1] + wc[2] + wc[3]) * 0.25;
        let mut n_w = (wc[1] - wc[0]).cross(wc[3] - wc[0]);
        if check_front && (fc_w - box_center_w).dot(n_w) < 0.0 {
            n_w = -n_w;
        }
        let n_unit = n_w.normalized_or(Vec3::Z);
        if check_front {
            let view_dot = if rig.orthographic {
                rig.forward.dot(n_unit)
            } else {
                (fc_w - rig.eye).dot(n_unit)
            };
            if view_dot >= -1.0e-9 {
                return;
            }
        }
        let mut pts = Vec::with_capacity(4);
        let mut depths = Vec::with_capacity(4);
        let mut avg_d = 0.0;
        for &wpt in &wc {
            if let Some((sp, dc)) = rig.project_world(wpt) {
                pts.push(sp);
                depths.push(dc);
                avg_d += dc;
            }
        }
        if pts.len() >= 3 {
            avg_d /= pts.len() as f64;
            for i in 0..pts.len() {
                let j = (i + 1) % pts.len();
                segs.push(DepthSegment2D::new(pts[i], pts[j], depths[i], depths[j]));
            }
            let depth = OccluderDepth::Plane {
                point_w: fc_w,
                normal_w: n_unit,
                fallback_depth: avg_d,
            };
            if let Some(occ) = Occluder2D::from_points(&pts, depth) {
                occs.push(occ);
            }
        }
    };

    if hz <= 1.0e-9 {
        let quad = [
            Vec3::new(center.x - hx, center.y - hy, center.z),
            Vec3::new(center.x + hx, center.y - hy, center.z),
            Vec3::new(center.x + hx, center.y + hy, center.z),
            Vec3::new(center.x - hx, center.y + hy, center.z),
        ];
        emit_face(quad, false, &mut segs, &mut occs);
        return (segs, occs);
    }

    let x0 = center.x - hx;
    let x1 = center.x + hx;
    let y0 = center.y - hy;
    let y1 = center.y + hy;
    let z0 = center.z - hz;
    let z1 = center.z + hz;

    let faces: [[Vec3; 4]; 6] = [
        // +Z
        [
            Vec3::new(x0, y0, z1),
            Vec3::new(x1, y0, z1),
            Vec3::new(x1, y1, z1),
            Vec3::new(x0, y1, z1),
        ],
        // -Z
        [
            Vec3::new(x1, y0, z0),
            Vec3::new(x0, y0, z0),
            Vec3::new(x0, y1, z0),
            Vec3::new(x1, y1, z0),
        ],
        // +X
        [
            Vec3::new(x1, y0, z1),
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y1, z0),
            Vec3::new(x1, y1, z1),
        ],
        // -X
        [
            Vec3::new(x0, y0, z0),
            Vec3::new(x0, y0, z1),
            Vec3::new(x0, y1, z1),
            Vec3::new(x0, y1, z0),
        ],
        // +Y
        [
            Vec3::new(x0, y1, z1),
            Vec3::new(x1, y1, z1),
            Vec3::new(x1, y1, z0),
            Vec3::new(x0, y1, z0),
        ],
        // -Y
        [
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y0, z1),
            Vec3::new(x0, y0, z1),
        ],
    ];

    for face in faces {
        emit_face(face, true, &mut segs, &mut occs);
    }
    (segs, occs)
}

/// Extracts projected depth-tagged stroke polyline segments AND exact opaque occluder polygon(s).
fn extract_primitive_strokes_and_occluders(
    prim: &RenderPrimitive,
    rig: &CameraRig,
    contour_segs: &[ContourSeg2D],
    flatten_tol: f64,
) -> Result<(Vec<DepthSegment2D>, Vec<Occluder2D>), VuxError> {
    let xf = &prim.transform;
    let mut segs = Vec::new();
    let world_center = xf.transform_point(prim.aabb.center());
    let center_depth = rig.world_to_cam(world_center).z;

    match prim.geom {
        PrimitiveGeom::Line(l) => {
            if let Some((sa, sb, da, db)) = rig.clip_and_project_segment_with_depth(
                xf.transform_point(l.p0),
                xf.transform_point(l.p1),
            ) {
                segs.push(DepthSegment2D::new(sa, sb, da, db));
            }
            Ok((segs, Vec::new()))
        }
        PrimitiveGeom::QuadBezier(q) => {
            let _ = flatten_quad_f64(&q, flatten_tol.max(1.0e-4), |a, b| {
                if let Some((sa, sb, da, db)) = rig.clip_and_project_segment_with_depth(
                    xf.transform_point(a),
                    xf.transform_point(b),
                ) {
                    segs.push(DepthSegment2D::new(sa, sb, da, db));
                }
            })?;
            Ok((segs, Vec::new()))
        }
        PrimitiveGeom::CubicBezier(c) => {
            let _ = flatten_cubic_f64(&c, flatten_tol.max(1.0e-4), |a, b| {
                if let Some((sa, sb, da, db)) = rig.clip_and_project_segment_with_depth(
                    xf.transform_point(a),
                    xf.transform_point(b),
                ) {
                    segs.push(DepthSegment2D::new(sa, sb, da, db));
                }
            })?;
            Ok((segs, Vec::new()))
        }
        PrimitiveGeom::RationalArc(arc) => {
            let steps = 20usize;
            let mut prev = xf.transform_point(arc.evaluate(0.0)?);
            for i in 1..=steps {
                let curr = xf.transform_point(arc.evaluate((i as f64) / (steps as f64))?);
                if let Some((sa, sb, da, db)) = rig.clip_and_project_segment_with_depth(prev, curr) {
                    segs.push(DepthSegment2D::new(sa, sb, da, db));
                }
                prev = curr;
            }
            Ok((segs, Vec::new()))
        }
        PrimitiveGeom::Superellipse(se) => {
            let steps = 32usize;
            let mut pts = Vec::with_capacity(steps);
            let mut depths = Vec::with_capacity(steps);
            for i in 0..steps {
                let wp = xf.transform_point(se.eval_bounded((i as f64) / (steps as f64))?);
                if let Some((sp, dc)) = rig.project_world(wp) {
                    pts.push(sp);
                    depths.push(dc);
                }
            }
            for i in 0..pts.len() {
                let j = (i + 1) % pts.len();
                segs.push(DepthSegment2D::new(pts[i], pts[j], depths[i], depths[j]));
            }
            let p_w = xf.transform_point(se.center);
            let e1_w = xf.transform_vector(se.e1);
            let e2_w = xf.transform_vector(se.e2);
            let n_w = e1_w.cross(e2_w).normalized_or(Vec3::Z);
            let depth = OccluderDepth::Plane {
                point_w: p_w,
                normal_w: n_w,
                fallback_depth: center_depth,
            };
            // Ear-clipping triangulation handles BOTH convex ovals and concave stars cleanly (`DEF-RT-06`)!
            let occs = ear_clip_polygon_2d(&pts)
                .into_iter()
                .filter_map(|tri| Occluder2D::from_triangle(tri, depth))
                .collect();
            Ok((segs, occs))
        }
        PrimitiveGeom::Sphere { center, radius } => {
            let wc = xf.transform_point(center);
            let Some((sc, d_cam)) = rig.project_world(wc) else {
                return Ok((segs, Vec::new()));
            };
            let rx = rig
                .project_world(xf.transform_point(center + Vec3::X * radius))
                .map(|(p, _)| (p - sc).length())
                .unwrap_or(1.0);
            let ry = rig
                .project_world(xf.transform_point(center + Vec3::Y * radius))
                .map(|(p, _)| (p - sc).length())
                .unwrap_or(rx);
            let steps = 24usize;
            let mut pts = Vec::with_capacity(steps);
            for i in 0..steps {
                let a = TAU * (i as f64) / (steps as f64);
                pts.push(Vec2::new(sc.x + rx * cos_f64(a), sc.y + ry * sin_f64(a)));
            }
            let front_d = (d_cam - radius).max(rig.z_near);
            for i in 0..steps {
                segs.push(DepthSegment2D::new(pts[i], pts[(i + 1) % steps], front_d, front_d));
            }
            let occs = Occluder2D::from_points(&pts, OccluderDepth::Constant(front_d))
                .into_iter()
                .collect();
            Ok((segs, occs))
        }
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            ..
        } => Ok(extract_box_front_faces_and_occluders(
            center,
            half_extents.x,
            half_extents.y,
            half_extents.z,
            xf,
            rig,
        )),
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            half_depth_z,
            ..
        } => Ok(extract_box_front_faces_and_occluders(
            center,
            half_extents_xy[0],
            half_extents_xy[1],
            half_depth_z.max(0.0),
            xf,
            rig,
        )),
        PrimitiveGeom::QuadPanel { corners, .. } => {
            let wc = [
                xf.transform_point(corners[0]),
                xf.transform_point(corners[1]),
                xf.transform_point(corners[2]),
                xf.transform_point(corners[3]),
            ];
            let fc_w = (wc[0] + wc[1] + wc[2] + wc[3]) * 0.25;
            let n_w = (wc[1] - wc[0])
                .cross(wc[3] - wc[0])
                .normalized_or(Vec3::Z);
            let mut pts = Vec::with_capacity(4);
            let mut depths = Vec::with_capacity(4);
            let mut avg_d = 0.0;
            for &wpt in &wc {
                if let Some((sp, dc)) = rig.project_world(wpt) {
                    pts.push(sp);
                    depths.push(dc);
                    avg_d += dc;
                }
            }
            if pts.len() >= 3 {
                avg_d /= pts.len() as f64;
                for i in 0..pts.len() {
                    let j = (i + 1) % pts.len();
                    segs.push(DepthSegment2D::new(pts[i], pts[j], depths[i], depths[j]));
                }
                let depth = OccluderDepth::Plane {
                    point_w: fc_w,
                    normal_w: n_w,
                    fallback_depth: avg_d,
                };
                let occs = Occluder2D::from_points(&pts, depth).into_iter().collect();
                Ok((segs, occs))
            } else {
                Ok((segs, Vec::new()))
            }
        }
        PrimitiveGeom::ClosedContour2D {
            seg_offset,
            seg_len,
            z_center,
            ..
        } => {
            let sub = checked_subslice(contour_segs, seg_offset as usize, seg_len as usize)?;
            let mut rings: Vec<Vec<Vec2>> = Vec::new();
            let mut cur_ring: Vec<Vec2> = Vec::new();
            let mut push_edge = |sa: Vec2, sb: Vec2, da: f64, db: f64| {
                segs.push(DepthSegment2D::new(sa, sb, da, db));
                if let Some(&last) = cur_ring.last() {
                    if (last - sa).length() > 1.0e-2 {
                        if cur_ring.len() >= 3 {
                            rings.push(core::mem::take(&mut cur_ring));
                        } else {
                            cur_ring.clear();
                        }
                        cur_ring.push(sa);
                    }
                } else {
                    cur_ring.push(sa);
                }
                cur_ring.push(sb);
            };

            for &seg in sub {
                match seg {
                    ContourSeg2D::Line { p0, p1 } => {
                        let wa = xf.transform_point(Vec3::new(p0.x, p0.y, z_center));
                        let wb = xf.transform_point(Vec3::new(p1.x, p1.y, z_center));
                        if let Some((sa, sb, da, db)) = rig.clip_and_project_segment_with_depth(wa, wb) {
                            push_edge(sa, sb, da, db);
                        }
                    }
                    ContourSeg2D::Quad { p0, p1, p2 } => {
                        let q3 = QuadBezier3::new(
                            Vec3::new(p0.x, p0.y, z_center),
                            Vec3::new(p1.x, p1.y, z_center),
                            Vec3::new(p2.x, p2.y, z_center),
                        );
                        let _ = flatten_quad_f64(&q3, flatten_tol.max(1.0e-4), |a, b| {
                            if let Some((sa, sb, da, db)) = rig.clip_and_project_segment_with_depth(
                                xf.transform_point(a),
                                xf.transform_point(b),
                            ) {
                                push_edge(sa, sb, da, db);
                            }
                        })?;
                    }
                    ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                        let c3 = vux_math::CubicBezier3::new(
                            Vec3::new(p0.x, p0.y, z_center),
                            Vec3::new(p1.x, p1.y, z_center),
                            Vec3::new(p2.x, p2.y, z_center),
                            Vec3::new(p3.x, p3.y, z_center),
                        );
                        let _ = flatten_cubic_f64(&c3, flatten_tol.max(1.0e-4), |a, b| {
                            if let Some((sa, sb, da, db)) = rig.clip_and_project_segment_with_depth(
                                xf.transform_point(a),
                                xf.transform_point(b),
                            ) {
                                push_edge(sa, sb, da, db);
                            }
                        })?;
                    }
                }
            }
            if cur_ring.len() >= 3 {
                rings.push(cur_ring);
            }

            let plane_pt_w = xf.transform_point(Vec3::new(0.0, 0.0, z_center));
            let u_w = xf.transform_vector(Vec3::X);
            let v_w = xf.transform_vector(Vec3::Y);
            let n_w = u_w.cross(v_w).normalized_or(Vec3::Z);
            let depth = OccluderDepth::Plane {
                point_w: plane_pt_w,
                normal_w: n_w,
                fallback_depth: center_depth,
            };

            // Decompose every concave/convex contour ring via exact ear-clipping (`DEF-RT-06`)!
            let mut occs = Vec::new();
            for ring in &rings {
                for tri in ear_clip_polygon_2d(ring) {
                    if let Some(occ) = Occluder2D::from_triangle(tri, depth) {
                        occs.push(occ);
                    }
                }
            }
            Ok((segs, occs))
        }
        PrimitiveGeom::Capsule { a, b, radius } => {
            if let Some((sa, sb, da, db)) = rig.clip_and_project_segment_with_depth(
                xf.transform_point(a),
                xf.transform_point(b),
            ) {
                let r_px = rig
                    .project_world(xf.transform_point(a + Vec3::X * radius))
                    .map(|(p, _)| (p - sa).length())
                    .unwrap_or(2.0);
                let dir = sb - sa;
                let len = dir.length();
                let u = if len > 1.0e-6 {
                    dir / len
                } else {
                    Vec2::new(1.0, 0.0)
                };
                let n = Vec2::new(-u.y, u.x) * r_px;
                let quad = [sa + n, sb + n, sb - n, sa - n];
                let d_min = (da.min(db) - radius).max(rig.z_near);
                let qd = [da, db, db, da];
                for i in 0..4 {
                    let j = (i + 1) % 4;
                    segs.push(DepthSegment2D::new(quad[i], quad[j], qd[i], qd[j]));
                }
                let occs = Occluder2D::from_points(&quad, OccluderDepth::Constant(d_min))
                    .into_iter()
                    .collect();
                return Ok((segs, occs));
            }
            Ok((segs, Vec::new()))
        }
        PrimitiveGeom::Torus {
            center,
            normal,
            major_r,
            ..
        } => {
            let axis = normal.normalized_or(Vec3::Z);
            let ref_v = if abs_f64(axis.z) < 0.9 {
                Vec3::Z
            } else {
                Vec3::X
            };
            let u_ax = ref_v.cross(axis).normalized_or(Vec3::X);
            let v_ax = axis.cross(u_ax);
            let steps = 24usize;
            let mut pts = Vec::with_capacity(steps);
            let mut depths = Vec::with_capacity(steps);
            for i in 0..steps {
                let ang = TAU * (i as f64) / (steps as f64);
                let p = center + u_ax * (major_r * cos_f64(ang)) + v_ax * (major_r * sin_f64(ang));
                if let Some((sp, dc)) = rig.project_world(xf.transform_point(p)) {
                    pts.push(sp);
                    depths.push(dc);
                }
            }
            for i in 0..pts.len() {
                let j = (i + 1) % pts.len();
                segs.push(DepthSegment2D::new(pts[i], pts[j], depths[i], depths[j]));
            }
            Ok((segs, Vec::new()))
        }
        PrimitiveGeom::Superquadric {
            center, semi_axes, ..
        } => {
            let mut pts = Vec::with_capacity(8);
            let mut min_d = center_depth;
            for sx in [-1.0, 1.0] {
                for sy in [-1.0, 1.0] {
                    for sz in [-1.0, 1.0] {
                        let wp = xf.transform_point(Vec3::new(
                            center.x + sx * semi_axes.x,
                            center.y + sy * semi_axes.y,
                            center.z + sz * semi_axes.z,
                        ));
                        if let Some((sp, dc)) = rig.project_world(wp) {
                            pts.push(sp);
                            if dc < min_d {
                                min_d = dc;
                            }
                        }
                    }
                }
            }
            let occ = Occluder2D::from_points(&pts, OccluderDepth::Constant(min_d));
            if let Some(ref h) = occ {
                for i in 0..h.verts.len() {
                    segs.push(DepthSegment2D::new(
                        h.verts[i],
                        h.verts[(i + 1) % h.verts.len()],
                        min_d,
                        min_d,
                    ));
                }
            }
            Ok((segs, occ.into_iter().collect()))
        }
        PrimitiveGeom::ColorSlice2D {
            center,
            half_extents,
            ..
        } => {
            let bx = half_extents.x;
            let by = half_extents.y;
            let corners = [
                Vec3::new(center.x - bx, center.y - by, center.z),
                Vec3::new(center.x + bx, center.y - by, center.z),
                Vec3::new(center.x + bx, center.y + by, center.z),
                Vec3::new(center.x - bx, center.y + by, center.z),
            ];
            let wc = [
                xf.transform_point(corners[0]),
                xf.transform_point(corners[1]),
                xf.transform_point(corners[2]),
                xf.transform_point(corners[3]),
            ];
            let fc_w = (wc[0] + wc[1] + wc[2] + wc[3]) * 0.25;
            let n_w = (wc[1] - wc[0])
                .cross(wc[3] - wc[0])
                .normalized_or(Vec3::Z);
            let mut pts = Vec::with_capacity(4);
            let mut depths = Vec::with_capacity(4);
            for &wpt in &wc {
                if let Some((sp, dc)) = rig.project_world(wpt) {
                    pts.push(sp);
                    depths.push(dc);
                }
            }
            for i in 0..pts.len() {
                let j = (i + 1) % pts.len();
                segs.push(DepthSegment2D::new(pts[i], pts[j], depths[i], depths[j]));
            }
            let depth = OccluderDepth::Plane {
                point_w: fc_w,
                normal_w: n_w,
                fallback_depth: center_depth,
            };
            let occs = Occluder2D::from_points(&pts, depth).into_iter().collect();
            Ok((segs, occs))
        }
    }
}

/// Flattens a single analytical vector glyph into depth-tagged 2D projected screen stroke segments.
#[allow(clippy::too_many_arguments)]
fn extract_glyph_screen_segments(
    rig: &CameraRig,
    run_xf: &Transform3D,
    glyph_idx: u16,
    weight: u16,
    pen_x: f64,
    pen_y: f64,
    pen_z: f64,
    scale: f64,
    shear: f64,
    use_mode2: bool,
    out: &mut Vec<DepthSegment2D>,
) {
    let proj_em = |em: Vec2| -> Option<(Vec2, f64)> {
        let lx = pen_x + (em.x + shear * em.y) * scale;
        let ly = pen_y + em.y * scale;
        rig.project_world(run_xf.transform_point(Vec3::new(lx, ly, pen_z)))
    };

    let emit_quad_em = |q0: Vec2, q1: Vec2, q2: Vec2, out: &mut Vec<DepthSegment2D>| {
        let mut prev = proj_em(q0);
        for i in 1..=6 {
            let t = (i as f64) / 6.0;
            let u = 1.0 - t;
            let p = q0 * (u * u) + q1 * (2.0 * u * t) + q2 * (t * t);
            let curr = proj_em(p);
            if let (Some((a, da)), Some((b, db))) = (prev, curr) {
                out.push(DepthSegment2D::new(a, b, da, db));
            }
            prev = curr;
        }
    };

    #[cfg(feature = "font-mode2")]
    if use_mode2 {
        let contours = build_mode2_contours(glyph_idx, weight);
        for contour in &contours {
            for curve in &contour.curves {
                emit_quad_em(curve.p0, curve.p1, curve.p2, out);
            }
        }
        return;
    }

    let _ = (weight, use_mode2);
    for_each_stroke_f64(glyph_idx, |seg| match seg {
        StrokeSegmentF64::Line { p0, p1 } => {
            if let (Some((a, da)), Some((b, db))) = (proj_em(p0), proj_em(p1)) {
                out.push(DepthSegment2D::new(a, b, da, db));
            }
        }
        StrokeSegmentF64::Quad { p0, p1, p2 } => emit_quad_em(p0, p1, p2, out),
        StrokeSegmentF64::Arc { p0, p1, bulge } => {
            arc_to_quads_2d(p0, p1, bulge, |q0, q1, q2| emit_quad_em(q0, q1, q2, out));
        }
    });
}

/// Converts visible 2D screen segments into canonical HPGL-2 pen plotter commands.
fn segments_to_hpgl2(
    segs: &[(Vec2, Vec2)],
    vw: f64,
    vh: f64,
    units_x: f64,
    units_y: f64,
) -> String {
    let mut hpgl = String::with_capacity(32 + segs.len() * 24);
    hpgl.push_str("IN;SP1;");

    let map_pt = |p: Vec2| -> (i32, i32) {
        let hx = round_ties_even_f64((p.x / vw).clamp(0.0, 1.0) * units_x) as i32;
        let hy = round_ties_even_f64((1.0 - (p.y / vh).clamp(0.0, 1.0)) * units_y) as i32;
        (hx, hy)
    };

    let mut cur_pen: Option<(i32, i32)> = None;
    for &(a, b) in segs {
        let p0 = map_pt(a);
        let p1 = map_pt(b);
        if p0 == p1 {
            continue;
        }
        if cur_pen != Some(p0) {
            let _ = write!(hpgl, "PU{},{};", p0.0, p0.1);
        }
        let _ = write!(hpgl, "PD{},{};", p1.0, p1.1);
        cur_pen = Some(p1);
    }

    hpgl.push_str("PU;");
    hpgl
}

/// Converts visible 2D screen segments into signed 16-bit XY analog oscilloscope DAC samples
/// `(x: i16, y: i16, z_blank: u8)` (`z = 0` blanked slew, `z = 255` active electron beam).
fn segments_to_xy_dac(segs: &[(Vec2, Vec2)], vw: f64, vh: f64) -> Vec<(i16, i16, u8)> {
    let mut out = Vec::with_capacity(segs.len() * 4);
    let map_dac = |p: Vec2| -> (i16, i16) {
        let nx = (2.0 * (p.x / vw).clamp(0.0, 1.0) - 1.0) * 32_767.0;
        let ny = (1.0 - 2.0 * (p.y / vh).clamp(0.0, 1.0)) * 32_767.0;
        (
            round_ties_even_f64(nx).clamp(-32_767.0, 32_767.0) as i16,
            round_ties_even_f64(ny).clamp(-32_767.0, 32_767.0) as i16,
        )
    };

    for &(a, b) in segs {
        let (x0, y0) = map_dac(a);
        let (x1, y1) = map_dac(b);
        if x0 == x1 && y0 == y1 {
            continue;
        }
        out.push((x0, y0, 0));   // Blanked beam slew to start
        out.push((x0, y0, 255)); // Unblank beam at start
        out.push((x1, y1, 255)); // Vector stroke to end
        out.push((x1, y1, 0));   // Blank beam at end
    }
    out
}

impl DisplayBackend for PlotterHpglBackend {
    #[inline]
    fn backend_id(&self) -> BackendId {
        BackendId::PlotterHpgl
    }

    #[inline]
    fn display_class(&self) -> DisplayClass {
        DisplayClass::Class2Vector
    }

    fn render(&self, input: &RenderInput<'_>) -> Result<RenderOutput, VuxError> {
        validate_render_input_finite(input)?;
        let mime = match self.mode {
            PlotterOutputMode::Hpgl2 => "application/vnd.hp-hpgl",
            PlotterOutputMode::XyOscilloscopeDac => "application/octet-stream",
        };
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::PlotterHpgl,
                mime,
                input.viewport,
            ));
        }

        let vis = self.extract_visible_segments(input)?;
        let vw = input.viewport.width as f64;
        let vh = input.viewport.height as f64;

        let bytes = match self.mode {
            PlotterOutputMode::Hpgl2 => {
                segments_to_hpgl2(&vis.segments, vw, vh, self.plotter_units_x, self.plotter_units_y)
                    .into_bytes()
            }
            PlotterOutputMode::XyOscilloscopeDac => {
                let samples = segments_to_xy_dac(&vis.segments, vw, vh);
                let mut raw = Vec::with_capacity(samples.len() * 5);
                for (x, y, z) in samples {
                    raw.extend_from_slice(&x.to_le_bytes());
                    raw.extend_from_slice(&y.to_le_bytes());
                    raw.push(z);
                }
                raw
            }
        };

        Ok(RenderOutput::from_bytes(
            BackendId::PlotterHpgl,
            mime,
            input.viewport,
            bytes,
            vis.primitives_drawn,
            vis.glyphs_drawn,
            vis.max_bsp_depth_visited,
            None,
        ))
    }
}

#[cfg(feature = "splat")]
impl PlotterHpglBackend {
    /// Extracts Front-to-Back hidden-line clipped $2\sigma$ ellipse segments & iso-contours
    /// for a Gaussian splat scene (`0 B` hardware Z-buffer).
    pub fn extract_visible_splat_segments(
        &self,
        input: &crate::splat_render::SplatRenderInput<'_>,
    ) -> Result<VisibleSegmentsOutput, VuxError> {
        crate::splat_render::validate_splat_render_input(input)?;
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(VisibleSegmentsOutput {
                segments: Vec::new(),
                stats: HpglClipStats::default(),
                primitives_drawn: 0,
                glyphs_drawn: 0,
                max_bsp_depth_visited: 0,
            });
        }

        let rig = &input.camera;
        let ftb_items = crate::splat_render::project_and_sort_splats(input, true)?;
        let k_sigma = if input.wireframe && input.wireframe_k_sigma > 0.0 {
            input.wireframe_k_sigma
        } else {
            2.0
        };

        let mut occluders: Vec<Occluder2D> = Vec::new();
        let mut visible_segs: Vec<ScreenSegment2D> = Vec::new();
        let mut stats = HpglClipStats::default();
        let mut drawn = 0u32;

        let steps = 24usize;
        let budget_cap = if input.wireframe {
            input.wireframe_budget
        } else {
            usize::MAX
        };

        for item in ftb_items.iter().take(budget_cap) {

            let p = &item.splat_2d;
            let s2 = p.to_splat_2d();
            let ([ax1, ax2], _) = s2.eigen_ellipse_axes(k_sigma);
            let mut ring_pts = Vec::with_capacity(steps);
            for step in 0..steps {
                let theta = (step as f64) * TAU / (steps as f64);
                ring_pts.push(p.center_px + ax1 * cos_f64(theta) + ax2 * sin_f64(theta));
            }

            for i in 0..steps {
                let a = ring_pts[i];
                let b = ring_pts[(i + 1) % steps];
                let seg = DepthSegment2D::new(a, b, p.depth_view, p.depth_view);
                stats.input_segments += 1;

                if !self.enable_hidden_line_clip || occluders.is_empty() {
                    if let Some(cl) = clip_segment_to_viewport(seg.a, seg.b, rig.width, rig.height) {
                        visible_segs.push(cl);
                        stats.visible_segments_emitted += 1;
                    }
                } else {
                    let mut spans = vec![(0.0f64, 1.0f64)];
                    for occ in &occluders {
                        spans = subtract_intervals_by_occluder_depth(seg, &spans, occ, rig);
                        if spans.is_empty() {
                            break;
                        }
                    }
                    if spans.is_empty() {
                        stats.fully_occluded_culled += 1;
                    } else {
                        if spans.len() > 1 || spans[0].0 > 1.0e-6 || spans[0].1 < 1.0 - 1.0e-6 {
                            stats.partially_clipped_splits += 1;
                        }
                        for (t0, t1) in spans {
                            let pa = seg.a.lerp(seg.b, t0);
                            let pb = seg.a.lerp(seg.b, t1);
                            if (pb - pa).length() > 1.0e-4
                                && let Some(cl) =
                                    clip_segment_to_viewport(pa, pb, rig.width, rig.height)
                            {
                                visible_segs.push(cl);
                                stats.visible_segments_emitted += 1;
                            }
                        }
                    }
                }
            }

            if (p.opacity * item.linear_color.a) > 0.5
                && let Some(occ) =
                    Occluder2D::from_points(&ring_pts, OccluderDepth::Constant(p.depth_view))
            {
                occluders.push(occ);
                stats.opaque_occluders_registered += 1;
            }
            drawn = drawn.saturating_add(1);
        }

        // Append analytical iso-density vector contour segments.
        let iso_segs = crate::splat_render::extract_iso_contour_segments(input, &ftb_items);
        for (a, b) in iso_segs {
            stats.input_segments += 1;
            if let Some(cl) = clip_segment_to_viewport(a, b, rig.width, rig.height) {
                visible_segs.push(cl);
                stats.visible_segments_emitted += 1;
            }
        }

        Ok(VisibleSegmentsOutput {
            segments: visible_segs,
            stats,
            primitives_drawn: drawn,
            glyphs_drawn: 0,
            max_bsp_depth_visited: 0,
        })
    }

    /// Renders a Gaussian splat scene into HPGL-2 pen plotter commands or XY oscilloscope DAC
    /// samples with Front-to-Back hidden-line clipping (`z_buffer_bytes == 0`).
    pub fn render_splats(
        &self,
        input: &crate::splat_render::SplatRenderInput<'_>,
    ) -> Result<RenderOutput, VuxError> {
        crate::splat_render::validate_splat_render_input(input)?;
        let mime = match self.mode {
            PlotterOutputMode::Hpgl2 => "application/vnd.hp-hpgl",
            PlotterOutputMode::XyOscilloscopeDac => "application/octet-stream",
        };
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::PlotterHpgl,
                mime,
                input.viewport,
            ));
        }

        let vis = self.extract_visible_splat_segments(input)?;
        let vw = input.viewport.width as f64;
        let vh = input.viewport.height as f64;
        let bytes = match self.mode {
            PlotterOutputMode::Hpgl2 => {
                segments_to_hpgl2(&vis.segments, vw, vh, self.plotter_units_x, self.plotter_units_y)
                    .into_bytes()
            }
            PlotterOutputMode::XyOscilloscopeDac => {
                let samples = segments_to_xy_dac(&vis.segments, vw, vh);
                let mut raw = Vec::with_capacity(samples.len() * 5);
                for (x, y, z) in samples {
                    raw.extend_from_slice(&x.to_le_bytes());
                    raw.extend_from_slice(&y.to_le_bytes());
                    raw.push(z);
                }
                raw
            }
        };

        Ok(RenderOutput::from_bytes(
            BackendId::PlotterHpgl,
            mime,
            input.viewport,
            bytes,
            vis.primitives_drawn,
            0,
            0,
            None,
        ))
    }
}
