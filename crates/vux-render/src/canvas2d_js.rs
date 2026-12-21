//! Backend 6 (Class 2/3): Deterministic Browser Canvas 2D Projected 3D Vector Runtime
//! (`VUX-SPEC-03` §3.5.2, `NFR-06`).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` and `#![forbid(unsafe_code)]`.
//! - Emits self-contained deterministic JavaScript using strictly analytical vector path
//!   commands (`beginPath`, `moveTo`, `lineTo`, `quadraticCurveTo`, `bezierCurveTo`, `closePath`,
//!   `fill`, `stroke`, `clip`, `createLinearGradient`, `createRadialGradient`).
//! - Converts ALL glyphs strictly into analytical curve paths from `vux-font` (Mode 1 or Mode 2).
//! - Statically guaranteed ZERO banned raster/OS-font JS tokens (`fillText`, `strokeText`,
//!   `measureText`, `.font`, `drawImage`, `putImageData`, `new Image`, `createImageBitmap`).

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
    checked_subslice, collect_bsp_order, paint_representative_srgb8, push_f64_fixed,
    push_srgb_rgba_css, validate_render_input_finite,
};
use crate::svg_path::convex_hull_2d_f64;

/// Cubic Bézier quarter-circle magic constant.
const CIRCLE_KAPPA: f64 = 0.552_284_749_830_793_6;

/// Static zero-raster / zero-OS-text JavaScript banlist enforced on `canvas2d_js` & `webgl2_sdf` (`NFR-06`).
pub const BANNED_JS_TOKENS: &[&str] = &[
    "fillText",
    "strokeText",
    "measureText",
    ".font",
    "drawImage",
    "putImageData",
    "new Image",
    "createImageBitmap",
];

/// Audits generated JavaScript/GLSL output against `BANNED_JS_TOKENS`, returning `Err(token)`
/// if any prohibited raster or OS text fallback token appears anywhere in `src`.
pub fn audit_js_banlist(src: &str) -> Result<(), &'static str> {
    for &tok in BANNED_JS_TOKENS {
        if src.contains(tok) {
            return Err(tok);
        }
    }
    Ok(())
}

/// Class 2/3 Browser Canvas 2D Analytical Curve Vector Runtime Emitter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Canvas2dJsBackend {
    pub decimals: u8,
}

impl Default for Canvas2dJsBackend {
    #[inline]
    fn default() -> Self {
        Self { decimals: 3 }
    }
}

impl Canvas2dJsBackend {
    #[inline]
    pub const fn new(decimals: u8) -> Self {
        Self { decimals }
    }
}

#[inline]
fn push_xy(out: &mut String, p: Vec2, decimals: u8) {
    push_f64_fixed(out, p.x, decimals);
    out.push(',');
    push_f64_fixed(out, p.y, decimals);
}

fn push_move(out: &mut String, p: Vec2, decimals: u8) {
    out.push_str("  ctx.moveTo(");
    push_xy(out, p, decimals);
    out.push_str(");\n");
}

fn push_line(out: &mut String, p: Vec2, decimals: u8) {
    out.push_str("  ctx.lineTo(");
    push_xy(out, p, decimals);
    out.push_str(");\n");
}

fn push_quad(out: &mut String, c: Vec2, p: Vec2, decimals: u8) {
    out.push_str("  ctx.quadraticCurveTo(");
    push_xy(out, c, decimals);
    out.push(',');
    push_xy(out, p, decimals);
    out.push_str(");\n");
}

fn push_cubic(out: &mut String, c1: Vec2, c2: Vec2, p: Vec2, decimals: u8) {
    out.push_str("  ctx.bezierCurveTo(");
    push_xy(out, c1, decimals);
    out.push(',');
    push_xy(out, c2, decimals);
    out.push(',');
    push_xy(out, p, decimals);
    out.push_str(");\n");
}

/// Emits Canvas 2D path commands (`beginPath`..`closePath`) for a `PrimitiveGeom`.
/// Returns `Ok(Some((bbox, fill_rule_evenodd, is_stroke_only)))` if visible.
fn emit_primitive_canvas_path(
    out: &mut String,
    geom: &PrimitiveGeom,
    xf: &Transform3D,
    rig: &CameraRig,
    contour_segs: &[ContourSeg2D],
    decimals: u8,
) -> Result<Option<([f64; 4], bool, bool)>, VuxError> {
    let mut mn_x = f64::INFINITY;
    let mut mn_y = f64::INFINITY;
    let mut mx_x = f64::NEG_INFINITY;
    let mut mx_y = f64::NEG_INFINITY;
    let mut grow = |p: Vec2| {
        if p.x < mn_x {
            mn_x = p.x;
        }
        if p.y < mn_y {
            mn_y = p.y;
        }
        if p.x > mx_x {
            mx_x = p.x;
        }
        if p.y > mx_y {
            mx_y = p.y;
        }
    };

    let mut path_js = String::new();
    let mut evenodd = false;
    let mut stroke_only = false;

    match *geom {
        PrimitiveGeom::Line(line) => {
            if let Some((sa, sb)) =
                rig.clip_and_project_segment(xf.transform_point(line.p0), xf.transform_point(line.p1))
            {
                grow(sa);
                grow(sb);
                path_js.push_str("  ctx.beginPath();\n");
                push_move(&mut path_js, sa, decimals);
                push_line(&mut path_js, sb, decimals);
                stroke_only = true;
            }
        }
        PrimitiveGeom::QuadBezier(q) => {
            if let (Some((s0, _)), Some((s1, _)), Some((s2, _))) = (
                rig.project_world(xf.transform_point(q.p0)),
                rig.project_world(xf.transform_point(q.p1)),
                rig.project_world(xf.transform_point(q.p2)),
            ) {
                grow(s0);
                grow(s1);
                grow(s2);
                path_js.push_str("  ctx.beginPath();\n");
                push_move(&mut path_js, s0, decimals);
                push_quad(&mut path_js, s1, s2, decimals);
                stroke_only = true;
            }
        }
        PrimitiveGeom::CubicBezier(c) => {
            if let (Some((s0, _)), Some((s1, _)), Some((s2, _)), Some((s3, _))) = (
                rig.project_world(xf.transform_point(c.p0)),
                rig.project_world(xf.transform_point(c.p1)),
                rig.project_world(xf.transform_point(c.p2)),
                rig.project_world(xf.transform_point(c.p3)),
            ) {
                grow(s0);
                grow(s1);
                grow(s2);
                grow(s3);
                path_js.push_str("  ctx.beginPath();\n");
                push_move(&mut path_js, s0, decimals);
                push_cubic(&mut path_js, s1, s2, s3, decimals);
                stroke_only = true;
            }
        }
        PrimitiveGeom::RationalArc(arc) => {
            let steps = 16usize;
            let mut first = true;
            for i in 0..=steps {
                let wp = xf.transform_point(arc.evaluate((i as f64) / (steps as f64))?);
                if let Some((sp, _)) = rig.project_world(wp) {
                    grow(sp);
                    if first {
                        path_js.push_str("  ctx.beginPath();\n");
                        push_move(&mut path_js, sp, decimals);
                        first = false;
                    } else {
                        push_line(&mut path_js, sp, decimals);
                    }
                }
            }
            stroke_only = true;
        }
        PrimitiveGeom::Superellipse(se) => {
            let steps = 32usize;
            let mut first = true;
            for i in 0..=steps {
                let wp = xf.transform_point(se.eval_bounded((i as f64) / (steps as f64))?);
                if let Some((sp, _)) = rig.project_world(wp) {
                    grow(sp);
                    if first {
                        path_js.push_str("  ctx.beginPath();\n");
                        push_move(&mut path_js, sp, decimals);
                        first = false;
                    } else {
                        push_line(&mut path_js, sp, decimals);
                    }
                }
            }
            if !first {
                path_js.push_str("  ctx.closePath();\n");
            }
        }
        PrimitiveGeom::Sphere { center, radius } => {
            if let Some((sc, _)) = rig.project_world(xf.transform_point(center)) {
                let rx = rig
                    .project_world(xf.transform_point(center + Vec3::X * radius))
                    .map(|(p, _)| (p - sc).length())
                    .unwrap_or(1.0)
                    .max(0.5);
                let ry = rig
                    .project_world(xf.transform_point(center + Vec3::Y * radius))
                    .map(|(p, _)| (p - sc).length())
                    .unwrap_or(rx)
                    .max(0.5);
                let kx = rx * CIRCLE_KAPPA;
                let ky = ry * CIRCLE_KAPPA;
                let top = Vec2::new(sc.x, sc.y - ry);
                let right = Vec2::new(sc.x + rx, sc.y);
                let bot = Vec2::new(sc.x, sc.y + ry);
                let left = Vec2::new(sc.x - rx, sc.y);
                grow(Vec2::new(sc.x - rx, sc.y - ry));
                grow(Vec2::new(sc.x + rx, sc.y + ry));
                path_js.push_str("  ctx.beginPath();\n");
                push_move(&mut path_js, top, decimals);
                push_cubic(
                    &mut path_js,
                    Vec2::new(sc.x + kx, sc.y - ry),
                    Vec2::new(sc.x + rx, sc.y - ky),
                    right,
                    decimals,
                );
                push_cubic(
                    &mut path_js,
                    Vec2::new(sc.x + rx, sc.y + ky),
                    Vec2::new(sc.x + kx, sc.y + ry),
                    bot,
                    decimals,
                );
                push_cubic(
                    &mut path_js,
                    Vec2::new(sc.x - kx, sc.y + ry),
                    Vec2::new(sc.x - rx, sc.y + ky),
                    left,
                    decimals,
                );
                push_cubic(
                    &mut path_js,
                    Vec2::new(sc.x - rx, sc.y - ky),
                    Vec2::new(sc.x - kx, sc.y - ry),
                    top,
                    decimals,
                );
                path_js.push_str("  ctx.closePath();\n");
            }
        }
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            ..
        }
        | PrimitiveGeom::Superquadric {
            center,
            semi_axes: half_extents,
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
            if hull.len() >= 3 {
                path_js.push_str("  ctx.beginPath();\n");
                for (i, &p) in hull.iter().enumerate() {
                    grow(p);
                    if i == 0 {
                        push_move(&mut path_js, p, decimals);
                    } else {
                        push_line(&mut path_js, p, decimals);
                    }
                }
                path_js.push_str("  ctx.closePath();\n");
            }
        }
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            half_depth_z,
            ..
        } => {
            let bx = half_extents_xy[0].max(0.0);
            let by = half_extents_xy[1].max(0.0);
            let r = corner_radius.clamp(0.0, bx.min(by).max(0.0));
            let fz = center.z + half_depth_z;
            let proj = |lx: f64, ly: f64| -> Option<Vec2> {
                rig.project_world(xf.transform_point(Vec3::new(center.x + lx, center.y + ly, fz)))
                    .map(|(p, _)| p)
            };
            if r <= 1.0e-6 {
                if let (Some(p0), Some(p1), Some(p2), Some(p3)) =
                    (proj(-bx, -by), proj(bx, -by), proj(bx, by), proj(-bx, by))
                {
                    for p in [p0, p1, p2, p3] {
                        grow(p);
                    }
                    path_js.push_str("  ctx.beginPath();\n");
                    push_move(&mut path_js, p0, decimals);
                    push_line(&mut path_js, p1, decimals);
                    push_line(&mut path_js, p2, decimals);
                    push_line(&mut path_js, p3, decimals);
                    path_js.push_str("  ctx.closePath();\n");
                }
            } else {
                let raw = [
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
                let mut ok = true;
                for (i, opt) in raw.iter().enumerate() {
                    if let Some(p) = *opt {
                        v[i] = p;
                        grow(p);
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    path_js.push_str("  ctx.beginPath();\n");
                    push_move(&mut path_js, v[0], decimals);
                    push_line(&mut path_js, v[1], decimals);
                    push_quad(&mut path_js, v[2], v[3], decimals);
                    push_line(&mut path_js, v[4], decimals);
                    push_quad(&mut path_js, v[5], v[6], decimals);
                    push_line(&mut path_js, v[7], decimals);
                    push_quad(&mut path_js, v[8], v[9], decimals);
                    push_line(&mut path_js, v[10], decimals);
                    push_quad(&mut path_js, v[11], v[0], decimals);
                    path_js.push_str("  ctx.closePath();\n");
                }
            }
        }
        PrimitiveGeom::ClosedContour2D {
            seg_offset,
            seg_len,
            z_center,
            fill_rule_evenodd,
            ..
        } => {
            evenodd = fill_rule_evenodd;
            let segs = checked_subslice(contour_segs, seg_offset as usize, seg_len as usize)?;
            let proj2 = |p: Vec2| -> Option<Vec2> {
                rig.project_world(xf.transform_point(Vec3::new(p.x, p.y, z_center)))
                    .map(|(s, _)| s)
            };
            let mut pen: Option<Vec2> = None;
            for &seg in segs {
                match seg {
                    ContourSeg2D::Line { p0, p1 } => {
                        let (Some(s0), Some(s1)) = (proj2(p0), proj2(p1)) else {
                            continue;
                        };
                        grow(s0);
                        grow(s1);
                        if path_js.is_empty() {
                            path_js.push_str("  ctx.beginPath();\n");
                        }
                        if pen.is_none_or(|prev| (prev - s0).length() > 1.0e-3) {
                            push_move(&mut path_js, s0, decimals);
                        }
                        push_line(&mut path_js, s1, decimals);
                        pen = Some(s1);
                    }
                    ContourSeg2D::Quad { p0, p1, p2 } => {
                        let (Some(s0), Some(s1), Some(s2)) = (proj2(p0), proj2(p1), proj2(p2))
                        else {
                            continue;
                        };
                        grow(s0);
                        grow(s1);
                        grow(s2);
                        if path_js.is_empty() {
                            path_js.push_str("  ctx.beginPath();\n");
                        }
                        if pen.is_none_or(|prev| (prev - s0).length() > 1.0e-3) {
                            push_move(&mut path_js, s0, decimals);
                        }
                        push_quad(&mut path_js, s1, s2, decimals);
                        pen = Some(s2);
                    }
                    ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                        let (Some(s0), Some(s1), Some(s2), Some(s3)) =
                            (proj2(p0), proj2(p1), proj2(p2), proj2(p3))
                        else {
                            continue;
                        };
                        grow(s0);
                        grow(s1);
                        grow(s2);
                        grow(s3);
                        if path_js.is_empty() {
                            path_js.push_str("  ctx.beginPath();\n");
                        }
                        if pen.is_none_or(|prev| (prev - s0).length() > 1.0e-3) {
                            push_move(&mut path_js, s0, decimals);
                        }
                        push_cubic(&mut path_js, s1, s2, s3, decimals);
                        pen = Some(s3);
                    }
                }
            }
            if !path_js.is_empty() {
                path_js.push_str("  ctx.closePath();\n");
            }
        }
        PrimitiveGeom::QuadPanel { corners, .. } => {
            let mut s = [Vec2::ZERO; 4];
            let mut ok = true;
            for i in 0..4 {
                if let Some((p, _)) = rig.project_world(xf.transform_point(corners[i])) {
                    s[i] = p;
                    grow(p);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                path_js.push_str("  ctx.beginPath();\n");
                push_move(&mut path_js, s[0], decimals);
                push_line(&mut path_js, s[1], decimals);
                push_line(&mut path_js, s[2], decimals);
                push_line(&mut path_js, s[3], decimals);
                path_js.push_str("  ctx.closePath();\n");
            }
        }
        PrimitiveGeom::Capsule { a, b, radius } => {
            if let (Some((sa, _)), Some((sb, _))) = (
                rig.project_world(xf.transform_point(a)),
                rig.project_world(xf.transform_point(b)),
            ) {
                let r_px = rig
                    .project_world(xf.transform_point(a + Vec3::X * radius))
                    .map(|(p, _)| (p - sa).length())
                    .unwrap_or(2.0)
                    .max(1.0);
                let dir = sb - sa;
                let len = dir.length();
                let u = if len > 1.0e-6 {
                    dir / len
                } else {
                    Vec2::new(1.0, 0.0)
                };
                let n = Vec2::new(-u.y, u.x) * r_px;
                let u_r = u * r_px;
                for p in [sa + n, sb + n, sb - n, sa - n] {
                    grow(p);
                }
                path_js.push_str("  ctx.beginPath();\n");
                push_move(&mut path_js, sa + n, decimals);
                push_line(&mut path_js, sb + n, decimals);
                push_quad(&mut path_js, sb + n + u_r, sb + u_r, decimals);
                push_quad(&mut path_js, sb - n + u_r, sb - n, decimals);
                push_line(&mut path_js, sa - n, decimals);
                push_quad(&mut path_js, sa - n - u_r, sa - u_r, decimals);
                push_quad(&mut path_js, sa + n - u_r, sa + n, decimals);
                path_js.push_str("  ctx.closePath();\n");
            }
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
            let mut first = true;
            for i in 0..steps {
                let ang = TAU * (i as f64) / (steps as f64);
                let p = center + u_ax * (major_r * cos_f64(ang)) + v_ax * (major_r * sin_f64(ang));
                if let Some((sp, _)) = rig.project_world(xf.transform_point(p)) {
                    grow(sp);
                    if first {
                        path_js.push_str("  ctx.beginPath();\n");
                        push_move(&mut path_js, sp, decimals);
                        first = false;
                    } else {
                        push_line(&mut path_js, sp, decimals);
                    }
                }
            }
            if !first {
                path_js.push_str("  ctx.closePath();\n");
            }
            stroke_only = true;
        }
        PrimitiveGeom::ColorSlice2D {
            center,
            half_extents,
            ..
        } => {
            let bx = half_extents.x;
            let by = half_extents.y;
            let proj = |lx: f64, ly: f64| -> Option<Vec2> {
                rig.project_world(xf.transform_point(Vec3::new(
                    center.x + lx,
                    center.y + ly,
                    center.z,
                )))
                .map(|(p, _)| p)
            };
            if let (Some(p0), Some(p1), Some(p2), Some(p3)) =
                (proj(-bx, -by), proj(bx, -by), proj(bx, by), proj(-bx, by))
            {
                for p in [p0, p1, p2, p3] {
                    grow(p);
                }
                path_js.push_str("  ctx.beginPath();\n");
                push_move(&mut path_js, p0, decimals);
                push_line(&mut path_js, p1, decimals);
                push_line(&mut path_js, p2, decimals);
                push_line(&mut path_js, p3, decimals);
                path_js.push_str("  ctx.closePath();\n");
            }
        }
    }

    if path_js.is_empty() || !mn_x.is_finite() {
        return Ok(None);
    }
    out.push_str(&path_js);
    Ok(Some(([mn_x, mn_y, mx_x, mx_y], evenodd, stroke_only)))
}

/// Emits Canvas 2D style assignment (`ctx.fillStyle = ...` or `ctx.strokeStyle = ...`).
fn emit_canvas_paint(
    out: &mut String,
    prop: &str,
    paint: PaintStyle,
    bbox: [f64; 4],
    input: &RenderInput<'_>,
    decimals: u8,
) -> Result<(), VuxError> {
    let bw = (bbox[2] - bbox[0]).max(1.0);
    let bh = (bbox[3] - bbox[1]).max(1.0);
    match paint {
        PaintStyle::Solid(col) => {
            let s = linear_srgb_to_srgb8(oklch_to_linear_srgb_clamped(col)?);
            let _ = write!(out, "  ctx.{prop} = \"");
            push_srgb_rgba_css(out, s);
            out.push_str("\";\n");
        }
        PaintStyle::LinearGradient {
            p0,
            p1,
            stops_offset,
            stops_len,
        } => {
            let x0 = bbox[0] + p0.x * bw;
            let y0 = bbox[1] + p0.y * bh;
            let x1 = bbox[0] + p1.x * bw;
            let y1 = bbox[1] + p1.y * bh;
            out.push_str("  { const g = ctx.createLinearGradient(");
            push_f64_fixed(out, x0, decimals);
            out.push(',');
            push_f64_fixed(out, y0, decimals);
            out.push(',');
            push_f64_fixed(out, x1, decimals);
            out.push(',');
            push_f64_fixed(out, y1, decimals);
            out.push_str(");\n");
            emit_canvas_stops(out, input, stops_offset, stops_len, decimals)?;
            let _ = writeln!(out, "    ctx.{prop} = g; }}");
        }
        PaintStyle::RadialGradient {
            c0,
            r0,
            c1,
            r1,
            stops_offset,
            stops_len,
        } => {
            let x0 = bbox[0] + c0.x * bw;
            let y0 = bbox[1] + c0.y * bh;
            let x1 = bbox[0] + c1.x * bw;
            let y1 = bbox[1] + c1.y * bh;
            let rad_scale = bw.max(bh);
            out.push_str("  { const g = ctx.createRadialGradient(");
            push_f64_fixed(out, x0, decimals);
            out.push(',');
            push_f64_fixed(out, y0, decimals);
            out.push(',');
            push_f64_fixed(out, (r0 * rad_scale).max(0.0), decimals);
            out.push(',');
            push_f64_fixed(out, x1, decimals);
            out.push(',');
            push_f64_fixed(out, y1, decimals);
            out.push(',');
            push_f64_fixed(out, (r1 * rad_scale).max(0.5), decimals);
            out.push_str(");\n");
            emit_canvas_stops(out, input, stops_offset, stops_len, decimals)?;
            let _ = writeln!(out, "    ctx.{prop} = g; }}");
        }
        PaintStyle::Pattern { .. } => {
            let s = paint_representative_srgb8(paint, input.gradient_stops)?;
            let _ = write!(out, "  ctx.{prop} = \"");
            push_srgb_rgba_css(out, s);
            out.push_str("\";\n");
        }
    }
    Ok(())
}

fn emit_canvas_stops(
    out: &mut String,
    input: &RenderInput<'_>,
    stops_offset: u32,
    stops_len: u16,
    decimals: u8,
) -> Result<(), VuxError> {
    let stops = checked_subslice(input.gradient_stops, stops_offset as usize, stops_len as usize)?;
    for stop in stops {
        let s = linear_srgb_to_srgb8(oklch_to_linear_srgb_clamped(stop.color)?);
        out.push_str("    g.addColorStop(");
        push_f64_fixed(out, stop.offset.clamp(0.0, 1.0), decimals);
        out.push_str(",\"");
        push_srgb_rgba_css(out, s);
        out.push_str("\");\n");
    }
    Ok(())
}

impl DisplayBackend for Canvas2dJsBackend {
    #[inline]
    fn backend_id(&self) -> BackendId {
        BackendId::Canvas2dJs
    }

    #[inline]
    fn display_class(&self) -> DisplayClass {
        DisplayClass::Class2Vector
    }

    fn render(&self, input: &RenderInput<'_>) -> Result<RenderOutput, VuxError> {
        validate_render_input_finite(input)?;
        let mime = "text/javascript; charset=utf-8";
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::Canvas2dJs,
                mime,
                input.viewport,
            ));
        }

        let rig = CameraRig::from_camera(input.camera, input.viewport)?;
        let bg_s = linear_srgb_to_srgb8(oklch_to_linear_srgb_clamped(input.background)?);

        let vw = input.viewport.width;
        let vh = input.viewport.height;
        let mut js = String::with_capacity(1024);
        js.push_str("// VectorUX Canvas2D Analytical Vector Runtime (100% Vector Curves, Zero Z-Buffer)\n");
        let _ = writeln!(js, "export const VUX_VIEWPORT = {{ width: {vw}, height: {vh} }};");
        js.push_str("export function renderVectorUX(ctx) {\n");
        js.push_str("  ctx.save();\n");
        js.push_str("  ctx.lineCap = \"round\";\n");
        js.push_str("  ctx.lineJoin = \"round\";\n");
        js.push_str("  ctx.fillStyle = \"");
        push_srgb_rgba_css(&mut js, bg_s);
        js.push_str("\";\n");
        let _ = writeln!(js, "  ctx.fillRect(0, 0, {vw}, {vh});");

        let (order, max_depth) = collect_bsp_order(input, BspTraverseOrder::BackToFront);
        let mut primitives_drawn = 0u32;

        for prim_idx in order {
            let prim: &RenderPrimitive = &input.primitives[prim_idx];
            let has_clip = prim
                .material
                .clip_id
                .is_some_and(|cid| (cid as usize) < input.clip_contours.len());
            let mut clip_js = String::new();
            if has_clip {
                let cid = prim.material.clip_id.unwrap() as usize;
                let Some((_, clip_eo, _)) = emit_primitive_canvas_path(
                    &mut clip_js,
                    &input.clip_contours[cid],
                    &Transform3D::IDENTITY,
                    &rig,
                    input.contour_segs,
                    self.decimals,
                )?
                else {
                    // Clip contour projected off-frustum: clipped primitive is empty.
                    continue;
                };
                js.push_str("  ctx.save();\n");
                js.push_str(&clip_js);
                if clip_eo {
                    js.push_str("  ctx.clip(\"evenodd\");\n");
                } else {
                    js.push_str("  ctx.clip();\n");
                }
            }

            if let Some((bbox, evenodd, stroke_only)) = emit_primitive_canvas_path(
                &mut js,
                &prim.geom,
                &prim.transform,
                &rig,
                input.contour_segs,
                self.decimals,
            )? {
                if !stroke_only {
                    emit_canvas_paint(
                        &mut js,
                        "fillStyle",
                        prim.material.fill,
                        bbox,
                        input,
                        self.decimals,
                    )?;
                    if evenodd {
                        js.push_str("  ctx.fill(\"evenodd\");\n");
                    } else {
                        js.push_str("  ctx.fill();\n");
                    }
                }
                if stroke_only || prim.material.stroke_width > 0.0 {
                    let sp = match prim.material.stroke {
                        PaintStyle::Solid(c) if c.a <= 0.0 && stroke_only => prim.material.fill,
                        other => other,
                    };
                    emit_canvas_paint(&mut js, "strokeStyle", sp, bbox, input, self.decimals)?;
                    js.push_str("  ctx.lineWidth = ");
                    push_f64_fixed(&mut js, prim.material.stroke_width.max(1.0), self.decimals);
                    js.push_str(";\n  ctx.stroke();\n");
                }
                primitives_drawn = primitives_drawn.saturating_add(1);
            }

            if has_clip {
                js.push_str("  ctx.restore();\n");
            }
        }

        // Emit ALL glyphs strictly via analytical vector curves (zero OS glyph APIs!).
        let mut glyphs_drawn = 0u32;
        for run in input.glyph_runs {
            let start = run.start as usize;
            let end = start
                .saturating_add(run.len as usize)
                .min(input.positioned_glyphs.len());
            if start >= end {
                continue;
            }
            let col_s = linear_srgb_to_srgb8(oklch_to_linear_srgb_clamped(run.color)?);
            let use_mode2 = run.style.mode == FontMode::Mode2MultiMasterClosed;

            for g in &input.positioned_glyphs[start..end] {
                if g.scale <= 0.0 || !g.scale.is_finite() {
                    continue;
                }
                let shear = tan_f64(g.slant_rad.clamp(-1.0, 1.0));
                let proj_em = |em: Vec2| -> Option<Vec2> {
                    let lx = g.pen_x + (em.x + shear * em.y) * g.scale;
                    let ly = g.pen_y + em.y * g.scale;
                    rig.project_world(run.transform.transform_point(Vec3::new(lx, ly, g.pen_z)))
                        .map(|(p, _)| p)
                };

                let mut g_cmds = String::new();
                let mut filled = false;

                #[cfg(feature = "font-mode2")]
                if use_mode2 {
                    let contours = build_mode2_contours(g.glyph_idx, g.weight);
                    for contour in &contours {
                        let mut first = true;
                        for curve in &contour.curves {
                            let (Some(s0), Some(s1), Some(s2)) =
                                (proj_em(curve.p0), proj_em(curve.p1), proj_em(curve.p2))
                            else {
                                continue;
                            };
                            if first {
                                push_move(&mut g_cmds, s0, self.decimals);
                                first = false;
                            }
                            push_quad(&mut g_cmds, s1, s2, self.decimals);
                        }
                        if !first {
                            g_cmds.push_str("  ctx.closePath();\n");
                        }
                    }
                    filled = true;
                }

                if !filled {
                    let _ = use_mode2;
                    for_each_stroke_f64(g.glyph_idx, |seg| match seg {
                        StrokeSegmentF64::Line { p0, p1 } => {
                            if let (Some(s0), Some(s1)) = (proj_em(p0), proj_em(p1)) {
                                push_move(&mut g_cmds, s0, self.decimals);
                                push_line(&mut g_cmds, s1, self.decimals);
                            }
                        }
                        StrokeSegmentF64::Quad { p0, p1, p2 } => {
                            if let (Some(s0), Some(s1), Some(s2)) =
                                (proj_em(p0), proj_em(p1), proj_em(p2))
                            {
                                push_move(&mut g_cmds, s0, self.decimals);
                                push_quad(&mut g_cmds, s1, s2, self.decimals);
                            }
                        }
                        StrokeSegmentF64::Arc { p0, p1, bulge } => {
                            arc_to_quads_2d(p0, p1, bulge, |q0, q1, q2| {
                                if let (Some(s0), Some(s1), Some(s2)) =
                                    (proj_em(q0), proj_em(q1), proj_em(q2))
                                {
                                    push_move(&mut g_cmds, s0, self.decimals);
                                    push_quad(&mut g_cmds, s1, s2, self.decimals);
                                }
                            });
                        }
                    });
                }

                if g_cmds.is_empty() {
                    continue;
                }
                js.push_str("  ctx.beginPath();\n");
                js.push_str(&g_cmds);
                if filled {
                    js.push_str("  ctx.fillStyle = \"");
                    push_srgb_rgba_css(&mut js, col_s);
                    js.push_str("\";\n  ctx.fill(\"nonzero\");\n");
                } else {
                    let r_em = stroke_radius_em(g.weight);
                    let sw_px = if let (Some(s0), Some(s1)) =
                        (proj_em(Vec2::ZERO), proj_em(Vec2::new(2.0 * r_em, 0.0)))
                    {
                        (s1 - s0).length().max(0.75)
                    } else {
                        1.25
                    };
                    js.push_str("  ctx.strokeStyle = \"");
                    push_srgb_rgba_css(&mut js, col_s);
                    js.push_str("\";\n  ctx.lineWidth = ");
                    push_f64_fixed(&mut js, sw_px, self.decimals);
                    js.push_str(";\n  ctx.stroke();\n");
                }
                glyphs_drawn = glyphs_drawn.saturating_add(1);
            }
        }

        js.push_str("  ctx.restore();\n");
        js.push_str("}\n");

        // Self-verify static banlist invariant prior to returning!
        debug_assert!(audit_js_banlist(&js).is_ok());

        Ok(RenderOutput::from_bytes(
            BackendId::Canvas2dJs,
            mime,
            input.viewport,
            js.into_bytes(),
            primitives_drawn,
            glyphs_drawn,
            max_depth,
            None,
        ))
    }
}

#[cfg(feature = "splat")]
impl Canvas2dJsBackend {
    /// Renders a Gaussian splat scene into deterministic Canvas 2D JavaScript using strictly
    /// analytical Bezier ellipses & radial Gaussian gradients (`0` banned JS tokens, `0 B` Z-buffer).
    pub fn render_splats(
        &self,
        input: &crate::splat_render::SplatRenderInput<'_>,
    ) -> Result<RenderOutput, VuxError> {
        use vux_math::splat::{SplatRenderMode, wireframe_ellipsoid_polylines};
        use vux_math::{atan2_f64, exp_f64};

        crate::splat_render::validate_splat_render_input(input)?;
        let mime = "text/javascript; charset=utf-8";
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::Canvas2dJs,
                mime,
                input.viewport,
            ));
        }

        let projected = crate::splat_render::project_and_sort_splats(input, false)?;
        let bg_s = linear_srgb_to_srgb8(input.background);
        let vw = input.viewport.width;
        let vh = input.viewport.height;

        let mut js = String::with_capacity(2048);
        js.push_str("// VectorUX Canvas2D Analytical Gaussian Splat Runtime (Zero Z-Buffer)\n");
        let _ = writeln!(js, "export const VUX_VIEWPORT = {{ width: {vw}, height: {vh} }};");
        js.push_str("export function renderVectorUX(ctx) {\n");
        js.push_str("  ctx.save();\n");
        js.push_str("  ctx.lineCap = \"round\";\n");
        js.push_str("  ctx.lineJoin = \"round\";\n");
        js.push_str("  ctx.fillStyle = \"");
        push_srgb_rgba_css(&mut js, bg_s);
        js.push_str("\";\n");
        let _ = writeln!(js, "  ctx.fillRect(0, 0, {vw}, {vh});");

        if matches!(
            input.mode,
            SplatRenderMode::DataFieldAdditive | SplatRenderMode::Image2D
        ) {
            js.push_str("  ctx.globalCompositeOperation = \"lighter\";\n");
        }

        let mut drawn = 0u32;
        for item in &projected {
            let p = &item.splat_2d;
            let s2 = p.to_splat_2d();
            let ([ax1, ax2], _) = s2.eigen_ellipse_axes(3.0);
            let r1 = ax1.length().max(0.5);
            let r2 = ax2.length().max(0.5);
            let angle = atan2_f64(ax1.y, ax1.x);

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

            js.push_str("  ctx.save();\n");
            js.push_str("  ctx.translate(");
            push_f64_fixed(&mut js, p.center_px.x, self.decimals);
            js.push(',');
            push_f64_fixed(&mut js, p.center_px.y, self.decimals);
            js.push_str(");\n");
            js.push_str("  ctx.rotate(");
            push_f64_fixed(&mut js, angle, 5);
            js.push_str(");\n");
            js.push_str("  ctx.scale(");
            push_f64_fixed(&mut js, r1, self.decimals);
            js.push(',');
            push_f64_fixed(&mut js, r2, self.decimals);
            js.push_str(");\n");
            js.push_str("  { const g = ctx.createRadialGradient(0,0,0,0,0,1);\n");
            for (stop_idx, offset) in [0.0f64, 0.25, 0.5, 0.75, 1.0].iter().enumerate() {
                let a_stop = if stop_idx == 4 {
                    0.0
                } else {
                    let q = 0.5 * (3.0 * offset) * (3.0 * offset);
                    eff_a * exp_f64(-q)
                };
                let _ = write!(
                    js,
                    "    g.addColorStop({offset}, \"rgba({},{},{},",
                    col.r, col.g, col.b
                );
                push_f64_fixed(&mut js, a_stop, 4);
                js.push_str(")\");\n");
            }
            js.push_str("    ctx.fillStyle = g;\n");
            js.push_str("    ctx.beginPath();\n");
            js.push_str("    ctx.moveTo(1,0);\n");
            let k = CIRCLE_KAPPA;
            js.push_str("    ctx.bezierCurveTo(1,");
            push_f64_fixed(&mut js, k, 5);
            js.push(',');
            push_f64_fixed(&mut js, k, 5);
            js.push_str(",1,0,1);\n");
            js.push_str("    ctx.bezierCurveTo(-");
            push_f64_fixed(&mut js, k, 5);
            js.push_str(",1,-1,");
            push_f64_fixed(&mut js, k, 5);
            js.push_str(",-1,0);\n");
            js.push_str("    ctx.bezierCurveTo(-1,-");
            push_f64_fixed(&mut js, k, 5);
            js.push_str(",-");
            push_f64_fixed(&mut js, k, 5);
            js.push_str(",-1,0,-1);\n");
            js.push_str("    ctx.bezierCurveTo(");
            push_f64_fixed(&mut js, k, 5);
            js.push_str(",-1,1,-");
            push_f64_fixed(&mut js, k, 5);
            js.push_str(",1,0);\n");
            js.push_str("    ctx.closePath();\n");
            js.push_str("    ctx.fill();\n  }\n");
            js.push_str("  ctx.restore();\n");
            drawn = drawn.saturating_add(1);
        }

        if matches!(
            input.mode,
            SplatRenderMode::DataFieldAdditive | SplatRenderMode::Image2D
        ) {
            js.push_str("  ctx.globalCompositeOperation = \"source-over\";\n");
        }

        // Analytical iso-density vector contours.
        let iso_segs = crate::splat_render::extract_iso_contour_segments(input, &projected);
        if !iso_segs.is_empty() {
            js.push_str("  ctx.beginPath();\n");
            for &(a, b) in &iso_segs {
                push_move(&mut js, a, self.decimals);
                push_line(&mut js, b, self.decimals);
            }
            js.push_str("  ctx.strokeStyle = \"rgba(245,247,250,0.95)\";\n");
            js.push_str("  ctx.lineWidth = 1.2;\n");
            js.push_str("  ctx.stroke();\n");
        }

        // DIR-05 wireframe meridian ellipses capped by `wireframe_budget`.
        if input.wireframe {
            let selected = crate::splat_render::select_wireframe_3d_indices(
                input.splats_3d,
                input.wireframe_budget,
            );
            let mut has_wire = false;
            let mut wire_js = String::new();
            for &idx in &selected {
                wireframe_ellipsoid_polylines(
                    &input.splats_3d[idx],
                    input.wireframe_k_sigma,
                    24,
                    |seg| {
                        if let Some((sa, sb)) =
                            input.camera.clip_and_project_segment(seg[0], seg[1])
                        {
                            has_wire = true;
                            push_move(&mut wire_js, sa, self.decimals);
                            push_line(&mut wire_js, sb, self.decimals);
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
                has_wire = true;
                push_move(&mut wire_js, c0, self.decimals);
                push_cubic(
                    &mut wire_js,
                    c0 + ax2 * CIRCLE_KAPPA,
                    c1 + ax1 * CIRCLE_KAPPA,
                    c1,
                    self.decimals,
                );
                push_cubic(
                    &mut wire_js,
                    c1 - ax1 * CIRCLE_KAPPA,
                    c2 + ax2 * CIRCLE_KAPPA,
                    c2,
                    self.decimals,
                );
                push_cubic(
                    &mut wire_js,
                    c2 - ax2 * CIRCLE_KAPPA,
                    c3 - ax1 * CIRCLE_KAPPA,
                    c3,
                    self.decimals,
                );
                push_cubic(
                    &mut wire_js,
                    c3 + ax1 * CIRCLE_KAPPA,
                    c0 - ax2 * CIRCLE_KAPPA,
                    c0,
                    self.decimals,
                );
            }
            if has_wire {
                js.push_str("  ctx.beginPath();\n");
                js.push_str(&wire_js);
                js.push_str("  ctx.strokeStyle = \"rgba(242,247,255,0.85)\";\n");
                js.push_str("  ctx.lineWidth = 1;\n");
                js.push_str("  ctx.stroke();\n");
            }
        }

        js.push_str("  ctx.restore();\n");
        js.push_str("}\n");

        debug_assert!(audit_js_banlist(&js).is_ok());

        Ok(RenderOutput::from_bytes(
            BackendId::Canvas2dJs,
            mime,
            input.viewport,
            js.into_bytes(),
            drawn,
            0,
            0,
            None,
        ))
    }
}
