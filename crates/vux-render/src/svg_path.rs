//! Backend 4 (Class 2): Exact Resolution-Independent SVG 2.0 Parametric Path Emitter
//! (`VUX-SPEC-03` §3.5.2).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` and `#![forbid(unsafe_code)]`.
//! - ZERO `<text>` tags anywhere in the output: EVERY glyph is converted strictly into
//!   exact analytical `<path d="M..L..Q..Z" .../>` vector curves from `vux-font` (Mode 1 or Mode 2).
//! - ZERO hardware Z-buffer (`z_buffer_bytes == 0`): uses Tier 2 `RenderBsp3D` Back-to-Front
//!   Painter's order.
//! - Emits `<linearGradient>`, `<radialGradient>`, and `<clipPath>` in `<defs>` for
//!   analytical `PaintStyle` and clip contours.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use vux_bsp::BspTraverseOrder;
use vux_font::{FontMode, StrokeSegmentF64, for_each_stroke_f64, stroke_radius_em};
#[cfg(feature = "font-mode2")]
use vux_font::build_mode2_contours;
use vux_math::{
    ContourSeg2D, DisplayClass, PaintStyle, PrimitiveGeom, RenderPrimitive, TAU, Transform3D, Vec2,
    Vec3, VuxError, abs_f64, cos_f64, linear_srgb_to_srgb8, oklch_to_linear_srgb_clamped, sin_f64,
    tan_f64,
};

use crate::backend::{
    BackendId, CameraRig, DisplayBackend, RenderInput, RenderOutput, arc_to_quads_2d,
    checked_subslice, collect_bsp_order, paint_representative_srgb8, push_f64_fixed, push_srgb_hex,
    validate_render_input_finite,
};

/// Cubic Bézier magic constant `4 * (sqrt(2) - 1) / 3` for quarter-circle silhouettes.
const CIRCLE_KAPPA: f64 = 0.552_284_749_830_793_6;

/// Class 2 Resolution-Independent SVG 2.0 Parametric Path Backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SvgPathBackend {
    /// Decimal digits for coordinate formatting (default `3`).
    pub decimals: u8,
}

impl Default for SvgPathBackend {
    #[inline]
    fn default() -> Self {
        Self { decimals: 3 }
    }
}

impl SvgPathBackend {
    #[inline]
    pub const fn new(decimals: u8) -> Self {
        Self { decimals }
    }
}

/// Projects a 2D convex hull of up to 8 3D points into CCW screen coordinates.
pub(crate) fn convex_hull_2d_f64(pts: &[Vec2]) -> Vec<Vec2> {
    let n = pts.len();
    if n <= 2 {
        return pts.to_vec();
    }
    let mut s = pts.to_vec();
    s.sort_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)));

    let cross = |o: Vec2, a: Vec2, b: Vec2| -> f64 { (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x) };

    let mut hull: Vec<Vec2> = Vec::with_capacity(n * 2);
    for &p in &s {
        while hull.len() >= 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
            hull.pop();
        }
        hull.push(p);
    }
    let lower_len = hull.len() + 1;
    for &p in s.iter().rev().skip(1) {
        while hull.len() >= lower_len && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
        {
            hull.pop();
        }
        hull.push(p);
    }
    if hull.len() > 1 {
        hull.pop();
    }
    hull
}

/// Helper pushing `x y` formatted with `decimals`.
#[inline]
fn push_pt(d: &mut String, p: Vec2, decimals: u8) {
    push_f64_fixed(d, p.x, decimals);
    d.push(' ');
    push_f64_fixed(d, p.y, decimals);
}

/// Projects a rounded rectangle (lying in XY plane at `center.z`) into an exact SVG `M..L..Q..Z` path.
#[allow(clippy::too_many_arguments)]
fn push_rounded_rect_svg_path(
    d: &mut String,
    rig: &CameraRig,
    xf: &Transform3D,
    center: Vec3,
    bx: f64,
    by: f64,
    radius: f64,
    decimals: u8,
) -> bool {
    let bx = bx.max(0.0);
    let by = by.max(0.0);
    let r = radius.clamp(0.0, bx.min(by).max(0.0));
    let proj = |lx: f64, ly: f64| -> Option<Vec2> {
        let wp = xf.transform_point(Vec3::new(center.x + lx, center.y + ly, center.z));
        rig.project_world(wp).map(|(p, _)| p)
    };
    if r <= 1.0e-6 {
        let (Some(p0), Some(p1), Some(p2), Some(p3)) =
            (proj(-bx, -by), proj(bx, -by), proj(bx, by), proj(-bx, by))
        else {
            return false;
        };
        d.push('M');
        push_pt(d, p0, decimals);
        d.push('L');
        push_pt(d, p1, decimals);
        d.push('L');
        push_pt(d, p2, decimals);
        d.push('L');
        push_pt(d, p3, decimals);
        d.push('Z');
        return true;
    }

    // 4 straight edges + 4 exact corner quadratic arcs projected cleanly through camera.
    let pts = [
        proj(-bx + r, -by),
        proj(bx - r, -by),
        proj(bx, -by),
        proj(bx, -by + r),
        proj(bx, by - r),
        proj(bx, by),
        proj(bx - r, by),
        proj(-bx + r, by),
        proj(-bx, by),
        proj(-bx, by - r),
        proj(-bx, -by + r),
        proj(-bx, -by),
    ];
    let mut v = [Vec2::ZERO; 12];
    for (i, opt) in pts.iter().enumerate() {
        let Some(p) = *opt else {
            return false;
        };
        v[i] = p;
    }
    d.push('M');
    push_pt(d, v[0], decimals);
    d.push('L');
    push_pt(d, v[1], decimals);
    d.push('Q');
    push_pt(d, v[2], decimals);
    d.push(' ');
    push_pt(d, v[3], decimals);
    d.push('L');
    push_pt(d, v[4], decimals);
    d.push('Q');
    push_pt(d, v[5], decimals);
    d.push(' ');
    push_pt(d, v[6], decimals);
    d.push('L');
    push_pt(d, v[7], decimals);
    d.push('Q');
    push_pt(d, v[8], decimals);
    d.push(' ');
    push_pt(d, v[9], decimals);
    d.push('L');
    push_pt(d, v[10], decimals);
    d.push('Q');
    push_pt(d, v[11], decimals);
    d.push(' ');
    push_pt(d, v[0], decimals);
    d.push('Z');
    true
}

/// Builds exact SVG `<path d="...">` string and optional `fill_rule_evenodd` for a `PrimitiveGeom`.
fn build_primitive_svg_path(
    geom: &PrimitiveGeom,
    xf: &Transform3D,
    rig: &CameraRig,
    contour_segs: &[ContourSeg2D],
    decimals: u8,
) -> Result<Option<(String, bool, bool)>, VuxError> {
    let mut d = String::new();
    match *geom {
        PrimitiveGeom::Line(line) => {
            let wa = xf.transform_point(line.p0);
            let wb = xf.transform_point(line.p1);
            if let Some((sa, sb)) = rig.clip_and_project_segment(wa, wb) {
                d.push('M');
                push_pt(&mut d, sa, decimals);
                d.push('L');
                push_pt(&mut d, sb, decimals);
                return Ok(Some((d, false, true)));
            }
            Ok(None)
        }
        PrimitiveGeom::QuadBezier(q) => {
            let w0 = xf.transform_point(q.p0);
            let w1 = xf.transform_point(q.p1);
            let w2 = xf.transform_point(q.p2);
            if let (Some((s0, _)), Some((s1, _)), Some((s2, _))) = (
                rig.project_world(w0),
                rig.project_world(w1),
                rig.project_world(w2),
            ) {
                d.push('M');
                push_pt(&mut d, s0, decimals);
                d.push('Q');
                push_pt(&mut d, s1, decimals);
                d.push(' ');
                push_pt(&mut d, s2, decimals);
                return Ok(Some((d, false, true)));
            }
            Ok(None)
        }
        PrimitiveGeom::CubicBezier(c) => {
            let w0 = xf.transform_point(c.p0);
            let w1 = xf.transform_point(c.p1);
            let w2 = xf.transform_point(c.p2);
            let w3 = xf.transform_point(c.p3);
            if let (Some((s0, _)), Some((s1, _)), Some((s2, _)), Some((s3, _))) = (
                rig.project_world(w0),
                rig.project_world(w1),
                rig.project_world(w2),
                rig.project_world(w3),
            ) {
                d.push('M');
                push_pt(&mut d, s0, decimals);
                d.push('C');
                push_pt(&mut d, s1, decimals);
                d.push(' ');
                push_pt(&mut d, s2, decimals);
                d.push(' ');
                push_pt(&mut d, s3, decimals);
                return Ok(Some((d, false, true)));
            }
            Ok(None)
        }
        PrimitiveGeom::RationalArc(arc) => {
            let steps = 16usize;
            let mut first = true;
            for i in 0..=steps {
                let t = (i as f64) / (steps as f64);
                let wp = xf.transform_point(arc.evaluate(t)?);
                if let Some((sp, _)) = rig.project_world(wp) {
                    d.push(if first { 'M' } else { 'L' });
                    push_pt(&mut d, sp, decimals);
                    first = false;
                }
            }
            Ok(if d.is_empty() { None } else { Some((d, false, true)) })
        }
        PrimitiveGeom::Superellipse(se) => {
            let steps = 32usize;
            let mut first = true;
            for i in 0..=steps {
                let t = (i as f64) / (steps as f64);
                let wp = xf.transform_point(se.eval_bounded(t)?);
                if let Some((sp, _)) = rig.project_world(wp) {
                    d.push(if first { 'M' } else { 'L' });
                    push_pt(&mut d, sp, decimals);
                    first = false;
                }
            }
            if d.is_empty() {
                Ok(None)
            } else {
                d.push('Z');
                Ok(Some((d, false, false)))
            }
        }
        PrimitiveGeom::Sphere { center, radius } => {
            let wc = xf.transform_point(center);
            let Some((sc, _)) = rig.project_world(wc) else {
                return Ok(None);
            };
            let wr = xf.transform_point(center + Vec3::X * radius);
            let wu = xf.transform_point(center + Vec3::Y * radius);
            let rx = rig
                .project_world(wr)
                .map(|(p, _)| (p - sc).length())
                .unwrap_or(1.0)
                .max(0.5);
            let ry = rig
                .project_world(wu)
                .map(|(p, _)| (p - sc).length())
                .unwrap_or(rx)
                .max(0.5);
            let kx = rx * CIRCLE_KAPPA;
            let ky = ry * CIRCLE_KAPPA;
            let top = Vec2::new(sc.x, sc.y - ry);
            let right = Vec2::new(sc.x + rx, sc.y);
            let bot = Vec2::new(sc.x, sc.y + ry);
            let left = Vec2::new(sc.x - rx, sc.y);

            d.push('M');
            push_pt(&mut d, top, decimals);
            d.push('C');
            push_pt(&mut d, Vec2::new(sc.x + kx, sc.y - ry), decimals);
            d.push(' ');
            push_pt(&mut d, Vec2::new(sc.x + rx, sc.y - ky), decimals);
            d.push(' ');
            push_pt(&mut d, right, decimals);
            d.push('C');
            push_pt(&mut d, Vec2::new(sc.x + rx, sc.y + ky), decimals);
            d.push(' ');
            push_pt(&mut d, Vec2::new(sc.x + kx, sc.y + ry), decimals);
            d.push(' ');
            push_pt(&mut d, bot, decimals);
            d.push('C');
            push_pt(&mut d, Vec2::new(sc.x - kx, sc.y + ry), decimals);
            d.push(' ');
            push_pt(&mut d, Vec2::new(sc.x - rx, sc.y + ky), decimals);
            d.push(' ');
            push_pt(&mut d, left, decimals);
            d.push('C');
            push_pt(&mut d, Vec2::new(sc.x - rx, sc.y - ky), decimals);
            d.push(' ');
            push_pt(&mut d, Vec2::new(sc.x - kx, sc.y - ry), decimals);
            d.push(' ');
            push_pt(&mut d, top, decimals);
            d.push('Z');
            Ok(Some((d, false, false)))
        }
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            ..
        } => {
            let mut pts = Vec::with_capacity(8);
            for sx in [-1.0, 1.0] {
                for sy in [-1.0, 1.0] {
                    for sz in [-1.0, 1.0] {
                        let c = Vec3::new(
                            center.x + sx * half_extents.x,
                            center.y + sy * half_extents.y,
                            center.z + sz * half_extents.z,
                        );
                        if let Some((sp, _)) = rig.project_world(xf.transform_point(c)) {
                            pts.push(sp);
                        }
                    }
                }
            }
            let hull = convex_hull_2d_f64(&pts);
            if hull.len() < 3 {
                return Ok(None);
            }
            for (i, &p) in hull.iter().enumerate() {
                d.push(if i == 0 { 'M' } else { 'L' });
                push_pt(&mut d, p, decimals);
            }
            d.push('Z');
            Ok(Some((d, false, false)))
        }
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            half_depth_z,
            ..
        } => {
            let front_center = Vec3::new(center.x, center.y, center.z + half_depth_z);
            if push_rounded_rect_svg_path(
                &mut d,
                rig,
                xf,
                front_center,
                half_extents_xy[0],
                half_extents_xy[1],
                corner_radius,
                decimals,
            ) {
                Ok(Some((d, false, false)))
            } else {
                Ok(None)
            }
        }
        PrimitiveGeom::ClosedContour2D {
            seg_offset,
            seg_len,
            z_center,
            fill_rule_evenodd,
            ..
        } => {
            let segs = checked_subslice(contour_segs, seg_offset as usize, seg_len as usize)?;
            if segs.is_empty() {
                return Ok(None);
            }
            let mut pen: Option<Vec2> = None;
            let proj2 = |p: Vec2| -> Option<Vec2> {
                rig.project_world(xf.transform_point(Vec3::new(p.x, p.y, z_center)))
                    .map(|(s, _)| s)
            };
            for &seg in segs {
                match seg {
                    ContourSeg2D::Line { p0, p1 } => {
                        let (Some(s0), Some(s1)) = (proj2(p0), proj2(p1)) else {
                            continue;
                        };
                        if pen.is_none_or(|prev| (prev - s0).length() > 1.0e-3) {
                            d.push('M');
                            push_pt(&mut d, s0, decimals);
                        }
                        d.push('L');
                        push_pt(&mut d, s1, decimals);
                        pen = Some(s1);
                    }
                    ContourSeg2D::Quad { p0, p1, p2 } => {
                        let (Some(s0), Some(s1), Some(s2)) = (proj2(p0), proj2(p1), proj2(p2))
                        else {
                            continue;
                        };
                        if pen.is_none_or(|prev| (prev - s0).length() > 1.0e-3) {
                            d.push('M');
                            push_pt(&mut d, s0, decimals);
                        }
                        d.push('Q');
                        push_pt(&mut d, s1, decimals);
                        d.push(' ');
                        push_pt(&mut d, s2, decimals);
                        pen = Some(s2);
                    }
                    ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                        let (Some(s0), Some(s1), Some(s2), Some(s3)) =
                            (proj2(p0), proj2(p1), proj2(p2), proj2(p3))
                        else {
                            continue;
                        };
                        if pen.is_none_or(|prev| (prev - s0).length() > 1.0e-3) {
                            d.push('M');
                            push_pt(&mut d, s0, decimals);
                        }
                        d.push('C');
                        push_pt(&mut d, s1, decimals);
                        d.push(' ');
                        push_pt(&mut d, s2, decimals);
                        d.push(' ');
                        push_pt(&mut d, s3, decimals);
                        pen = Some(s3);
                    }
                }
            }
            if d.is_empty() {
                Ok(None)
            } else {
                d.push('Z');
                Ok(Some((d, fill_rule_evenodd, false)))
            }
        }
        PrimitiveGeom::QuadPanel {
            corners,
            corner_radius,
            ..
        } => {
            let mut s = [Vec2::ZERO; 4];
            for i in 0..4 {
                let Some((p, _)) = rig.project_world(xf.transform_point(corners[i])) else {
                    return Ok(None);
                };
                s[i] = p;
            }
            if corner_radius <= 1.0e-6 {
                d.push('M');
                push_pt(&mut d, s[0], decimals);
                d.push('L');
                push_pt(&mut d, s[1], decimals);
                d.push('L');
                push_pt(&mut d, s[2], decimals);
                d.push('L');
                push_pt(&mut d, s[3], decimals);
                d.push('Z');
            } else {
                // Rounded quad via quadratic corner blends
                let e_len = (corners[1] - corners[0])
                    .length()
                    .min((corners[3] - corners[0]).length())
                    .max(1.0e-6);
                let frac = (corner_radius / e_len).clamp(0.0, 0.45);
                let mut starts = [Vec2::ZERO; 4];
                let mut ends = [Vec2::ZERO; 4];
                for i in 0..4 {
                    let prev = s[(i + 3) % 4];
                    let curr = s[i];
                    let next = s[(i + 1) % 4];
                    starts[i] = curr.lerp(prev, frac);
                    ends[i] = curr.lerp(next, frac);
                }
                d.push('M');
                push_pt(&mut d, ends[0], decimals);
                for i in 1..=4 {
                    let k = i % 4;
                    d.push('L');
                    push_pt(&mut d, starts[k], decimals);
                    d.push('Q');
                    push_pt(&mut d, s[k], decimals);
                    d.push(' ');
                    push_pt(&mut d, ends[k], decimals);
                }
                d.push('Z');
            }
            Ok(Some((d, false, false)))
        }
        PrimitiveGeom::Capsule { a, b, radius } => {
            let wa = xf.transform_point(a);
            let wb = xf.transform_point(b);
            let (Some((sa, _)), Some((sb, _))) = (rig.project_world(wa), rig.project_world(wb))
            else {
                return Ok(None);
            };
            let wr = xf.transform_point(a + Vec3::X * radius);
            let r_px = rig
                .project_world(wr)
                .map(|(p, _)| (p - sa).length())
                .unwrap_or(2.0)
                .max(1.0);
            let dir = sb - sa;
            let len = dir.length();
            let u = if len > 1.0e-6 { dir / len } else { Vec2::new(1.0, 0.0) };
            let n = Vec2::new(-u.y, u.x) * r_px;
            let u_r = u * r_px;
            d.push('M');
            push_pt(&mut d, sa + n, decimals);
            d.push('L');
            push_pt(&mut d, sb + n, decimals);
            d.push('Q');
            push_pt(&mut d, sb + n + u_r, decimals);
            d.push(' ');
            push_pt(&mut d, sb + u_r, decimals);
            d.push('Q');
            push_pt(&mut d, sb - n + u_r, decimals);
            d.push(' ');
            push_pt(&mut d, sb - n, decimals);
            d.push('L');
            push_pt(&mut d, sa - n, decimals);
            d.push('Q');
            push_pt(&mut d, sa - n - u_r, decimals);
            d.push(' ');
            push_pt(&mut d, sa - u_r, decimals);
            d.push('Q');
            push_pt(&mut d, sa + n - u_r, decimals);
            d.push(' ');
            push_pt(&mut d, sa + n, decimals);
            d.push('Z');
            Ok(Some((d, false, false)))
        }
        PrimitiveGeom::Torus {
            center,
            normal,
            major_r,
            ..
        } => {
            let axis = normal.normalized_or(Vec3::Z);
            let ref_v = if abs_f64(axis.z) < 0.9 { Vec3::Z } else { Vec3::X };
            let u_ax = ref_v.cross(axis).normalized_or(Vec3::X);
            let v_ax = axis.cross(u_ax);
            let steps = 24usize;
            let mut first = true;
            for i in 0..steps {
                let ang = TAU * (i as f64) / (steps as f64);
                let p = center + u_ax * (major_r * cos_f64(ang)) + v_ax * (major_r * sin_f64(ang));
                if let Some((sp, _)) = rig.project_world(xf.transform_point(p)) {
                    d.push(if first { 'M' } else { 'L' });
                    push_pt(&mut d, sp, decimals);
                    first = false;
                }
            }
            if d.is_empty() {
                Ok(None)
            } else {
                d.push('Z');
                Ok(Some((d, false, true)))
            }
        }
        PrimitiveGeom::Superquadric {
            center, semi_axes, ..
        } => {
            let mut pts = Vec::with_capacity(8);
            for sx in [-1.0, 1.0] {
                for sy in [-1.0, 1.0] {
                    for sz in [-1.0, 1.0] {
                        let c = Vec3::new(
                            center.x + sx * semi_axes.x,
                            center.y + sy * semi_axes.y,
                            center.z + sz * semi_axes.z,
                        );
                        if let Some((sp, _)) = rig.project_world(xf.transform_point(c)) {
                            pts.push(sp);
                        }
                    }
                }
            }
            let hull = convex_hull_2d_f64(&pts);
            if hull.len() < 3 {
                return Ok(None);
            }
            for (i, &p) in hull.iter().enumerate() {
                d.push(if i == 0 { 'M' } else { 'L' });
                push_pt(&mut d, p, decimals);
            }
            d.push('Z');
            Ok(Some((d, false, false)))
        }
        PrimitiveGeom::ColorSlice2D {
            center,
            half_extents,
            ..
        } => {
            if push_rounded_rect_svg_path(
                &mut d,
                rig,
                xf,
                center,
                half_extents.x,
                half_extents.y,
                0.0,
                decimals,
            ) {
                Ok(Some((d, false, false)))
            } else {
                Ok(None)
            }
        }
    }
}

/// Registers any gradient paint inside `<defs>` and returns the SVG `fill`/`stroke` paint value.
fn resolve_svg_paint(
    paint: PaintStyle,
    defs: &mut String,
    grad_counter: &mut u32,
    input: &RenderInput<'_>,
    decimals: u8,
) -> Result<(String, f64), VuxError> {
    match paint {
        PaintStyle::Solid(col) => {
            let lin = oklch_to_linear_srgb_clamped(col)?;
            let s = linear_srgb_to_srgb8(lin);
            let mut hex = String::with_capacity(7);
            push_srgb_hex(&mut hex, s);
            Ok((hex, lin.a.clamp(0.0, 1.0)))
        }
        PaintStyle::LinearGradient {
            p0,
            p1,
            stops_offset,
            stops_len,
        } => {
            let id = *grad_counter;
            *grad_counter += 1;
            let _ = write!(defs, "<linearGradient id=\"g{id}\" x1=\"");
            push_f64_fixed(defs, p0.x * 100.0, decimals);
            defs.push_str("%\" y1=\"");
            push_f64_fixed(defs, p0.y * 100.0, decimals);
            defs.push_str("%\" x2=\"");
            push_f64_fixed(defs, p1.x * 100.0, decimals);
            defs.push_str("%\" y2=\"");
            push_f64_fixed(defs, p1.y * 100.0, decimals);
            defs.push_str("%\">");
            emit_svg_gradient_stops(defs, input, stops_offset, stops_len, decimals)?;
            defs.push_str("</linearGradient>");
            let mut url = String::with_capacity(12);
            let _ = write!(url, "url(#g{id})");
            Ok((url, 1.0))
        }
        PaintStyle::RadialGradient {
            c0,
            r0,
            c1,
            r1,
            stops_offset,
            stops_len,
        } => {
            let id = *grad_counter;
            *grad_counter += 1;
            let _ = write!(defs, "<radialGradient id=\"g{id}\" fx=\"");
            push_f64_fixed(defs, c0.x * 100.0, decimals);
            defs.push_str("%\" fy=\"");
            push_f64_fixed(defs, c0.y * 100.0, decimals);
            defs.push_str("%\" fr=\"");
            push_f64_fixed(defs, r0 * 100.0, decimals);
            defs.push_str("%\" cx=\"");
            push_f64_fixed(defs, c1.x * 100.0, decimals);
            defs.push_str("%\" cy=\"");
            push_f64_fixed(defs, c1.y * 100.0, decimals);
            defs.push_str("%\" r=\"");
            push_f64_fixed(defs, r1.max(0.01) * 100.0, decimals);
            defs.push_str("%\">");
            emit_svg_gradient_stops(defs, input, stops_offset, stops_len, decimals)?;
            defs.push_str("</radialGradient>");
            let mut url = String::with_capacity(12);
            let _ = write!(url, "url(#g{id})");
            Ok((url, 1.0))
        }
        PaintStyle::Pattern { .. } => {
            let s = paint_representative_srgb8(paint, input.gradient_stops)?;
            let mut hex = String::with_capacity(7);
            push_srgb_hex(&mut hex, s);
            Ok((hex, (s.a as f64) / 255.0))
        }
    }
}

fn emit_svg_gradient_stops(
    defs: &mut String,
    input: &RenderInput<'_>,
    stops_offset: u32,
    stops_len: u16,
    decimals: u8,
) -> Result<(), VuxError> {
    let stops = checked_subslice(input.gradient_stops, stops_offset as usize, stops_len as usize)?;
    for stop in stops {
        let lin = oklch_to_linear_srgb_clamped(stop.color)?;
        let s = linear_srgb_to_srgb8(lin);
        defs.push_str("<stop offset=\"");
        push_f64_fixed(defs, stop.offset.clamp(0.0, 1.0) * 100.0, decimals);
        defs.push_str("%\" stop-color=\"");
        push_srgb_hex(defs, s);
        defs.push_str("\" stop-opacity=\"");
        push_f64_fixed(defs, lin.a.clamp(0.0, 1.0), decimals);
        defs.push_str("\"/>");
    }
    Ok(())
}

/// Projects a single em-space point of a positioned glyph into screen space.
#[inline]
#[allow(clippy::too_many_arguments)]
fn project_glyph_em_pt(
    rig: &CameraRig,
    run_xf: &Transform3D,
    pen_x: f64,
    pen_y: f64,
    pen_z: f64,
    scale: f64,
    shear: f64,
    em: Vec2,
) -> Option<Vec2> {
    let lx = pen_x + (em.x + shear * em.y) * scale;
    let ly = pen_y + em.y * scale;
    let wp = run_xf.transform_point(Vec3::new(lx, ly, pen_z));
    rig.project_world(wp).map(|(p, _)| p)
}

impl DisplayBackend for SvgPathBackend {
    #[inline]
    fn backend_id(&self) -> BackendId {
        BackendId::SvgPath
    }

    #[inline]
    fn display_class(&self) -> DisplayClass {
        DisplayClass::Class2Vector
    }

    fn render(&self, input: &RenderInput<'_>) -> Result<RenderOutput, VuxError> {
        validate_render_input_finite(input)?;
        let mime = "image/svg+xml";
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::SvgPath,
                mime,
                input.viewport,
            ));
        }

        let rig = CameraRig::from_camera(input.camera, input.viewport)?;
        let bg_lin = oklch_to_linear_srgb_clamped(input.background)?;
        let bg_s = linear_srgb_to_srgb8(bg_lin);

        let mut defs = String::new();
        let mut body = String::new();
        let mut grad_counter = 0u32;

        // Emit <clipPath> definitions for all clip contours and track which IDs are defined (`DEF-RT-12`).
        let mut clip_defined = alloc::vec![false; input.clip_contours.len()];
        for (cid, clip_geom) in input.clip_contours.iter().enumerate() {
            if let Some((path_d, evenodd, _)) = build_primitive_svg_path(
                clip_geom,
                &Transform3D::IDENTITY,
                &rig,
                input.contour_segs,
                self.decimals,
            )? {
                let _ = write!(defs, "<clipPath id=\"c{cid}\"><path d=\"{path_d}\"");
                if evenodd {
                    defs.push_str(" clip-rule=\"evenodd\"");
                }
                defs.push_str("/></clipPath>");
                clip_defined[cid] = true;
            }
        }

        let (order, max_depth) = collect_bsp_order(input, BspTraverseOrder::BackToFront);
        let mut primitives_drawn = 0u32;

        for prim_idx in order {
            let prim: &RenderPrimitive = &input.primitives[prim_idx];
            // If primitive references a known clip contour that was culled off-frustum, skip emitting it
            // so we never emit a dangling `clip-path="url(#cN)"` (`DEF-RT-12`).
            if let Some(cid) = prim.material.clip_id
                && (cid as usize) < clip_defined.len()
                && !clip_defined[cid as usize]
            {
                continue;
            }
            let Some((path_d, evenodd, is_stroke_only)) = build_primitive_svg_path(
                &prim.geom,
                &prim.transform,
                &rig,
                input.contour_segs,
                self.decimals,
            )?
            else {
                continue;
            };

            let (fill_attr, fill_op) = if is_stroke_only {
                (String::from("none"), 0.0)
            } else {
                resolve_svg_paint(
                    prim.material.fill,
                    &mut defs,
                    &mut grad_counter,
                    input,
                    self.decimals,
                )?
            };

            let has_stroke = is_stroke_only || prim.material.stroke_width > 0.0;
            let (stroke_attr, stroke_op) = if has_stroke {
                let sp = match prim.material.stroke {
                    PaintStyle::Solid(c) if c.a <= 0.0 && is_stroke_only => prim.material.fill,
                    other => other,
                };
                resolve_svg_paint(sp, &mut defs, &mut grad_counter, input, self.decimals)?
            } else {
                (String::from("none"), 0.0)
            };

            body.push_str("<path d=\"");
            body.push_str(&path_d);
            body.push_str("\" fill=\"");
            body.push_str(&fill_attr);
            body.push('"');
            if !is_stroke_only && fill_op < 0.999 {
                body.push_str(" fill-opacity=\"");
                push_f64_fixed(&mut body, fill_op, self.decimals);
                body.push('"');
            }
            if evenodd {
                body.push_str(" fill-rule=\"evenodd\"");
            }
            if has_stroke {
                body.push_str(" stroke=\"");
                body.push_str(&stroke_attr);
                body.push_str("\" stroke-width=\"");
                push_f64_fixed(&mut body, prim.material.stroke_width.max(1.0), self.decimals);
                body.push_str("\" stroke-linecap=\"round\" stroke-linejoin=\"round\"");
                if stroke_op < 0.999 {
                    body.push_str(" stroke-opacity=\"");
                    push_f64_fixed(&mut body, stroke_op, self.decimals);
                    body.push('"');
                }
            }
            if let Some(cid) = prim.material.clip_id
                && (cid as usize) < clip_defined.len()
                && clip_defined[cid as usize]
            {
                let _ = write!(body, " clip-path=\"url(#c{cid})\"");
            }
            body.push_str("/>\n");
            primitives_drawn = primitives_drawn.saturating_add(1);
        }

        // Convert EVERY glyph strictly to parametric <path d="..."/> curves — ZERO <text> tags!
        let mut glyphs_drawn = 0u32;
        for run in input.glyph_runs {
            let start = run.start as usize;
            let end = start
                .saturating_add(run.len as usize)
                .min(input.positioned_glyphs.len());
            if start >= end {
                continue;
            }
            let lin = oklch_to_linear_srgb_clamped(run.color)?;
            let col_s = linear_srgb_to_srgb8(lin);
            let mut hex = String::with_capacity(7);
            push_srgb_hex(&mut hex, col_s);
            let use_mode2 = run.style.mode == FontMode::Mode2MultiMasterClosed;

            for g in &input.positioned_glyphs[start..end] {
                if g.scale <= 0.0 || !g.scale.is_finite() {
                    continue;
                }
                let shear = tan_f64(g.slant_rad.clamp(-1.0, 1.0));
                let mut gd = String::new();
                let mut is_filled_contour = false;

                #[cfg(feature = "font-mode2")]
                if use_mode2 {
                    let contours = build_mode2_contours(g.glyph_idx, g.weight);
                    for contour in &contours {
                        let mut first = true;
                        for curve in &contour.curves {
                            let (Some(s0), Some(s1), Some(s2)) = (
                                project_glyph_em_pt(
                                    &rig,
                                    &run.transform,
                                    g.pen_x,
                                    g.pen_y,
                                    g.pen_z,
                                    g.scale,
                                    shear,
                                    curve.p0,
                                ),
                                project_glyph_em_pt(
                                    &rig,
                                    &run.transform,
                                    g.pen_x,
                                    g.pen_y,
                                    g.pen_z,
                                    g.scale,
                                    shear,
                                    curve.p1,
                                ),
                                project_glyph_em_pt(
                                    &rig,
                                    &run.transform,
                                    g.pen_x,
                                    g.pen_y,
                                    g.pen_z,
                                    g.scale,
                                    shear,
                                    curve.p2,
                                ),
                            ) else {
                                continue;
                            };
                            if first {
                                gd.push('M');
                                push_pt(&mut gd, s0, self.decimals);
                                first = false;
                            }
                            gd.push('Q');
                            push_pt(&mut gd, s1, self.decimals);
                            gd.push(' ');
                            push_pt(&mut gd, s2, self.decimals);
                        }
                        if !first {
                            gd.push('Z');
                        }
                    }
                    is_filled_contour = true;
                }

                if !is_filled_contour {
                    let _ = use_mode2;
                    for_each_stroke_f64(g.glyph_idx, |seg| match seg {
                        StrokeSegmentF64::Line { p0, p1 } => {
                            if let (Some(s0), Some(s1)) = (
                                project_glyph_em_pt(
                                    &rig,
                                    &run.transform,
                                    g.pen_x,
                                    g.pen_y,
                                    g.pen_z,
                                    g.scale,
                                    shear,
                                    p0,
                                ),
                                project_glyph_em_pt(
                                    &rig,
                                    &run.transform,
                                    g.pen_x,
                                    g.pen_y,
                                    g.pen_z,
                                    g.scale,
                                    shear,
                                    p1,
                                ),
                            ) {
                                gd.push('M');
                                push_pt(&mut gd, s0, self.decimals);
                                gd.push('L');
                                push_pt(&mut gd, s1, self.decimals);
                            }
                        }
                        StrokeSegmentF64::Quad { p0, p1, p2 } => {
                            if let (Some(s0), Some(s1), Some(s2)) = (
                                project_glyph_em_pt(
                                    &rig,
                                    &run.transform,
                                    g.pen_x,
                                    g.pen_y,
                                    g.pen_z,
                                    g.scale,
                                    shear,
                                    p0,
                                ),
                                project_glyph_em_pt(
                                    &rig,
                                    &run.transform,
                                    g.pen_x,
                                    g.pen_y,
                                    g.pen_z,
                                    g.scale,
                                    shear,
                                    p1,
                                ),
                                project_glyph_em_pt(
                                    &rig,
                                    &run.transform,
                                    g.pen_x,
                                    g.pen_y,
                                    g.pen_z,
                                    g.scale,
                                    shear,
                                    p2,
                                ),
                            ) {
                                gd.push('M');
                                push_pt(&mut gd, s0, self.decimals);
                                gd.push('Q');
                                push_pt(&mut gd, s1, self.decimals);
                                gd.push(' ');
                                push_pt(&mut gd, s2, self.decimals);
                            }
                        }
                        StrokeSegmentF64::Arc { p0, p1, bulge } => {
                            arc_to_quads_2d(p0, p1, bulge, |q0, q1, q2| {
                                if let (Some(s0), Some(s1), Some(s2)) = (
                                    project_glyph_em_pt(
                                        &rig,
                                        &run.transform,
                                        g.pen_x,
                                        g.pen_y,
                                        g.pen_z,
                                        g.scale,
                                        shear,
                                        q0,
                                    ),
                                    project_glyph_em_pt(
                                        &rig,
                                        &run.transform,
                                        g.pen_x,
                                        g.pen_y,
                                        g.pen_z,
                                        g.scale,
                                        shear,
                                        q1,
                                    ),
                                    project_glyph_em_pt(
                                        &rig,
                                        &run.transform,
                                        g.pen_x,
                                        g.pen_y,
                                        g.pen_z,
                                        g.scale,
                                        shear,
                                        q2,
                                    ),
                                ) {
                                    gd.push('M');
                                    push_pt(&mut gd, s0, self.decimals);
                                    gd.push('Q');
                                    push_pt(&mut gd, s1, self.decimals);
                                    gd.push(' ');
                                    push_pt(&mut gd, s2, self.decimals);
                                }
                            });
                        }
                    });
                }

                if gd.is_empty() {
                    continue;
                }
                if is_filled_contour {
                    body.push_str("<path d=\"");
                    body.push_str(&gd);
                    body.push_str("\" fill=\"");
                    body.push_str(&hex);
                    body.push_str("\" fill-rule=\"nonzero\"");
                    if lin.a < 0.999 {
                        body.push_str(" fill-opacity=\"");
                        push_f64_fixed(&mut body, lin.a, self.decimals);
                        body.push('"');
                    }
                    body.push_str("/>\n");
                } else {
                    // Project Mode 1 stroke diameter accurately into screen pixels.
                    let r_em = stroke_radius_em(g.weight);
                    let sw_px = if let (Some(s0), Some(s1)) = (
                        project_glyph_em_pt(
                            &rig,
                            &run.transform,
                            g.pen_x,
                            g.pen_y,
                            g.pen_z,
                            g.scale,
                            shear,
                            Vec2::ZERO,
                        ),
                        project_glyph_em_pt(
                            &rig,
                            &run.transform,
                            g.pen_x,
                            g.pen_y,
                            g.pen_z,
                            g.scale,
                            shear,
                            Vec2::new(2.0 * r_em, 0.0),
                        ),
                    ) {
                        (s1 - s0).length().max(0.75)
                    } else {
                        1.25
                    };
                    body.push_str("<path d=\"");
                    body.push_str(&gd);
                    body.push_str("\" fill=\"none\" stroke=\"");
                    body.push_str(&hex);
                    body.push_str("\" stroke-width=\"");
                    push_f64_fixed(&mut body, sw_px, self.decimals);
                    body.push_str("\" stroke-linecap=\"round\" stroke-linejoin=\"round\"");
                    if lin.a < 0.999 {
                        body.push_str(" stroke-opacity=\"");
                        push_f64_fixed(&mut body, lin.a, self.decimals);
                        body.push('"');
                    }
                    body.push_str("/>\n");
                }
                glyphs_drawn = glyphs_drawn.saturating_add(1);
            }
        }

        let vw = input.viewport.width;
        let vh = input.viewport.height;
        let mut svg = String::with_capacity(256 + defs.len() + body.len());
        let _ = writeln!(
            svg,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{vw}\" height=\"{vh}\" viewBox=\"0 0 {vw} {vh}\">"
        );
        if !defs.is_empty() {
            svg.push_str("<defs>");
            svg.push_str(&defs);
            svg.push_str("</defs>\n");
        }
        svg.push_str("<rect x=\"0\" y=\"0\" width=\"");
        let _ = write!(svg, "{vw}\" height=\"{vh}\" fill=\"");
        push_srgb_hex(&mut svg, bg_s);
        svg.push('"');
        if bg_lin.a < 0.999 {
            svg.push_str(" fill-opacity=\"");
            push_f64_fixed(&mut svg, bg_lin.a, self.decimals);
            svg.push('"');
        }
        svg.push_str("/>\n");
        svg.push_str(&body);
        svg.push_str("</svg>\n");

        Ok(RenderOutput::from_bytes(
            BackendId::SvgPath,
            mime,
            input.viewport,
            svg.into_bytes(),
            primitives_drawn,
            glyphs_drawn,
            max_depth,
            None,
        ))
    }
}

#[cfg(feature = "splat")]
impl SvgPathBackend {
    /// Renders a Gaussian splat scene into resolution-independent SVG 2.0 `<path>` +
    /// `<radialGradient>` primitives (`0` `<text>` tags, `0` `<feGaussianBlur>` tags, `0 B` Z-buffer).
    pub fn render_splats(
        &self,
        input: &crate::splat_render::SplatRenderInput<'_>,
    ) -> Result<RenderOutput, VuxError> {
        use vux_math::splat::{SplatRenderMode, wireframe_ellipsoid_polylines};
        use vux_math::{atan2_f64, exp_f64};

        crate::splat_render::validate_splat_render_input(input)?;
        let mime = "image/svg+xml; charset=utf-8";
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::SvgPath,
                mime,
                input.viewport,
            ));
        }

        let projected = crate::splat_render::project_and_sort_splats(input, false)?;
        let bg_s = linear_srgb_to_srgb8(input.background);
        let vw = input.viewport.width;
        let vh = input.viewport.height;

        let mut defs = String::new();
        let mut body = String::new();
        let mut drawn = 0u32;
        const RAD_TO_DEG: f64 = 180.0 / vux_math::PI;

        for (i, item) in projected.iter().enumerate() {
            let p = &item.splat_2d;
            let s2 = p.to_splat_2d();
            let ([ax1, ax2], _) = s2.eigen_ellipse_axes(3.0);
            let r1 = ax1.length().max(0.5);
            let r2 = ax2.length().max(0.5);
            let angle_deg = atan2_f64(ax1.y, ax1.x) * RAD_TO_DEG;

            let col = if input.mode == SplatRenderMode::DataFieldAdditive {
                let d_ok = crate::splat_render::map_density_to_data_cylinder(p.opacity)?;
                linear_srgb_to_srgb8(oklch_to_linear_srgb_clamped(d_ok)?)
            } else {
                linear_srgb_to_srgb8(item.linear_color)
            };
            let eff_a = (p.opacity * item.linear_color.a).clamp(0.0, 1.0);
            if eff_a <= 0.0 {
                continue;
            }

            let mut hex = String::with_capacity(7);
            push_srgb_hex(&mut hex, col);

            let _ = write!(
                defs,
                "<radialGradient id=\"sg{i}\" cx=\"0\" cy=\"0\" r=\"1\" gradientUnits=\"userSpaceOnUse\">"
            );
            for (stop_idx, offset) in [0.0f64, 0.25, 0.5, 0.75, 1.0].iter().enumerate() {
                let g = if stop_idx == 4 {
                    0.0
                } else {
                    let q = 0.5 * (3.0 * offset) * (3.0 * offset);
                    eff_a * exp_f64(-q)
                };
                defs.push_str("<stop offset=\"");
                push_f64_fixed(&mut defs, *offset, self.decimals);
                defs.push_str("\" stop-color=\"");
                defs.push_str(&hex);
                defs.push_str("\" stop-opacity=\"");
                push_f64_fixed(&mut defs, g, 4);
                defs.push_str("\"/>");
            }
            defs.push_str("</radialGradient>");

            body.push_str("<path transform=\"translate(");
            push_f64_fixed(&mut body, p.center_px.x, self.decimals);
            body.push(' ');
            push_f64_fixed(&mut body, p.center_px.y, self.decimals);
            body.push_str(") rotate(");
            push_f64_fixed(&mut body, angle_deg, self.decimals);
            body.push_str(") scale(");
            push_f64_fixed(&mut body, r1, self.decimals);
            body.push(' ');
            push_f64_fixed(&mut body, r2, self.decimals);
            body.push_str(")\" d=\"M1 0C1 ");
            push_f64_fixed(&mut body, CIRCLE_KAPPA, self.decimals);
            body.push(' ');
            push_f64_fixed(&mut body, CIRCLE_KAPPA, self.decimals);
            body.push_str(" 1 0 1C-");
            push_f64_fixed(&mut body, CIRCLE_KAPPA, self.decimals);
            body.push_str(" 1 -1 ");
            push_f64_fixed(&mut body, CIRCLE_KAPPA, self.decimals);
            body.push_str(" -1 0C-1 -");
            push_f64_fixed(&mut body, CIRCLE_KAPPA, self.decimals);
            body.push_str(" -");
            push_f64_fixed(&mut body, CIRCLE_KAPPA, self.decimals);
            body.push_str(" -1 0 -1C");
            push_f64_fixed(&mut body, CIRCLE_KAPPA, self.decimals);
            body.push_str(" -1 1 -");
            push_f64_fixed(&mut body, CIRCLE_KAPPA, self.decimals);
            body.push_str(" 1 0Z\" fill=\"url(#sg");
            let _ = writeln!(body, "{i})\"/>");
            drawn = drawn.saturating_add(1);
        }

        // Analytical iso-density vector contour paths.
        let iso_segs = crate::splat_render::extract_iso_contour_segments(input, &projected);
        if !iso_segs.is_empty() {
            body.push_str("<path d=\"");
            for &(a, b) in &iso_segs {
                body.push('M');
                push_pt(&mut body, a, self.decimals);
                body.push('L');
                push_pt(&mut body, b, self.decimals);
            }
            body.push_str("\" fill=\"none\" stroke=\"#f5f7fa\" stroke-width=\"1.2\" stroke-linecap=\"round\"/>\n");
        }

        // DIR-05 wireframe meridian ellipses capped by `wireframe_budget`.
        if input.wireframe {
            let selected = crate::splat_render::select_wireframe_3d_indices(
                input.splats_3d,
                input.wireframe_budget,
            );
            let mut wd = String::new();
            for &idx in &selected {
                wireframe_ellipsoid_polylines(
                    &input.splats_3d[idx],
                    input.wireframe_k_sigma,
                    24,
                    |seg| {
                        if let Some((sa, sb)) =
                            input.camera.clip_and_project_segment(seg[0], seg[1])
                        {
                            wd.push('M');
                            push_pt(&mut wd, sa, self.decimals);
                            wd.push('L');
                            push_pt(&mut wd, sb, self.decimals);
                        }
                    },
                );
            }
            let rem = input.wireframe_budget.saturating_sub(selected.len());
            for s in input.splats_2d.iter().take(rem) {
                let ([ax1, ax2], _) = s.eigen_ellipse_axes(input.wireframe_k_sigma);
                let c0 = s.center + ax1;
                let c1 = s.center + ax2;
                let c2 = s.center - ax1;
                let c3 = s.center - ax2;
                wd.push('M');
                push_pt(&mut wd, c0, self.decimals);
                wd.push('C');
                push_pt(&mut wd, c0 + ax2 * CIRCLE_KAPPA, self.decimals);
                wd.push(' ');
                push_pt(&mut wd, c1 + ax1 * CIRCLE_KAPPA, self.decimals);
                wd.push(' ');
                push_pt(&mut wd, c1, self.decimals);
                wd.push('C');
                push_pt(&mut wd, c1 - ax1 * CIRCLE_KAPPA, self.decimals);
                wd.push(' ');
                push_pt(&mut wd, c2 + ax2 * CIRCLE_KAPPA, self.decimals);
                wd.push(' ');
                push_pt(&mut wd, c2, self.decimals);
                wd.push('C');
                push_pt(&mut wd, c2 - ax2 * CIRCLE_KAPPA, self.decimals);
                wd.push(' ');
                push_pt(&mut wd, c3 - ax1 * CIRCLE_KAPPA, self.decimals);
                wd.push(' ');
                push_pt(&mut wd, c3, self.decimals);
                wd.push('C');
                push_pt(&mut wd, c3 + ax1 * CIRCLE_KAPPA, self.decimals);
                wd.push(' ');
                push_pt(&mut wd, c0 - ax2 * CIRCLE_KAPPA, self.decimals);
                wd.push(' ');
                push_pt(&mut wd, c0, self.decimals);
                wd.push('Z');
            }
            if !wd.is_empty() {
                body.push_str("<path d=\"");
                body.push_str(&wd);
                body.push_str("\" fill=\"none\" stroke=\"#f2f7ff\" stroke-opacity=\"0.85\" stroke-width=\"1\"/>\n");
            }
        }

        let mut svg = String::with_capacity(256 + defs.len() + body.len());
        let _ = writeln!(
            svg,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{vw}\" height=\"{vh}\" viewBox=\"0 0 {vw} {vh}\">"
        );
        if !defs.is_empty() {
            svg.push_str("<defs>");
            svg.push_str(&defs);
            svg.push_str("</defs>\n");
        }
        svg.push_str("<rect x=\"0\" y=\"0\" width=\"");
        let _ = write!(svg, "{vw}\" height=\"{vh}\" fill=\"");
        push_srgb_hex(&mut svg, bg_s);
        svg.push('"');
        if input.background.a < 0.999 {
            svg.push_str(" fill-opacity=\"");
            push_f64_fixed(&mut svg, input.background.a, self.decimals);
            svg.push('"');
        }
        svg.push_str("/>\n");
        svg.push_str(&body);
        svg.push_str("</svg>\n");

        Ok(RenderOutput::from_bytes(
            BackendId::SvgPath,
            mime,
            input.viewport,
            svg.into_bytes(),
            drawn,
            0,
            0,
            None,
        ))
    }
}
