#![forbid(unsafe_code)]
//! Canonical 3D VectorUX Showcase HTML Document & 7-Backend Multi-Display Renderer.
//!
//! Renders the EXACT same rich 3D VectorUX Equation IR compiled from HTML5 + VUX-CSS-3D +
//! SVG 2.0 + MathML Core through all 7 independent "Vector Law" display backends with
//! 0 bytes of hardware Z-buffer (`proofs/renders/`).

use std::path::Path;
use std::time::Instant;

use vux_bsp::{DynamicSlab, RenderBsp3D};
use vux_html::{SceneIr, compile_html_to_scene};
use vux_math::{
    Aabb3D, Camera3D, CubicBezier3, Line3, PI, PrimitiveGeom, QuadBezier3, RationalConicArc3,
    RenderPrimitive, Superellipse3, Transform3D, Vec2, Vec3, Viewport, VuxError, cos_f64, sin_f64,
};
use vux_render::{
    BackendId, BrailleTtyBackend, Canvas2dJsBackend, DisplayBackend, Mono1BitBackend,
    PlotterHpglBackend, RenderInput, RenderOutput, RgbRasterBackend, SvgPathBackend,
    Webgl2SdfBackend, audit_js_banlist,
};

use crate::codec_io::JsonVal;

/// Rich canonical VectorUX HTML5 + VUX-CSS-3D + SVG + MathML showcase document.
pub const SHOWCASE_HTML: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>VectorUX 3D Multi-Display Showcase</title>
  <style>
    body {
      background-color: #0f172a;
      color: #f8fafc;
      font-size: 16px;
      padding: 16px;
    }
    header {
      background-color: #1e293b;
      border-color: #38bdf8;
      border-width: 2px;
      border-radius: 10px;
      padding: 12px;
      margin: 8px;
      --vux-depth: 12px;
    }
    main {
      display: flex;
      gap: 28px;
      padding: 12px;
    }
    section {
      background-color: #1e293b;
      border-color: #818cf8;
      border-width: 1px;
      border-radius: 8px;
      padding: 16px;
      width: 280px;
      --vux-depth: 8px;
    }
    button {
      background-color: #0284c7;
      color: #ffffff;
      border-radius: 6px;
      padding: 6px;
    }
  </style>
</head>
<body>
  <header>
    <h1>VectorUX Equation Architecture</h1>
    <p>Deterministic 3D Analytical UI Across 7 Display Classes — Zero Raster Assets</p>
  </header>
  <main>
    <section>
      <h2>Interactive Vector Form</h2>
      <form>
        <label for="q">Query Vector</label>
        <input id="q" type="text" value="Stiefel V3(R^32)">
        <input type="range" min="0" max="100" value="68">
        <input type="checkbox" checked>
        <input type="color" value="#38bdf8">
        <progress value="78" max="100"></progress>
        <meter value="0.86" min="0" max="1"></meter>
        <button type="submit">Inspect Cell</button>
      </form>
      <table>
        <thead><tr><th>Class</th><th>Backend</th><th>Z-Buf</th></tr></thead>
        <tbody>
          <tr><td>0</td><td>Braille TTY</td><td>0 B</td></tr>
          <tr><td>1A</td><td>Mono 1-bit</td><td>0 B</td></tr>
          <tr><td>3</td><td>WebGL2 SDF</td><td>0 B</td></tr>
        </tbody>
      </table>
    </section>
    <section>
      <h2>Analytical SVG &amp; MathML Core</h2>
      <svg width="240" height="120" viewBox="0 0 240 120">
        <rect x="8" y="8" width="224" height="104" rx="12" fill="#0ea5e9" stroke="#e0f2fe" stroke-width="2"/>
        <circle cx="72" cy="60" r="32" fill="#f59e0b" stroke="#fef3c7" stroke-width="2"/>
        <path d="M 118 90 Q 158 18 214 82" fill="none" stroke="#f8fafc" stroke-width="3"/>
      </svg>
      <math>
        <mrow>
          <mi>J</mi>
          <mo>=</mo>
          <mi>D</mi>
          <mo>+</mo>
          <mi>λ</mi>
          <mi>R</mi>
        </mrow>
      </math>
      <details open>
        <summary>BSP Invariant</summary>
        <p>Strict Painter Order: 0 Occlusion Inversions</p>
      </details>
    </section>
  </main>
</body>
</html>
"##;

/// Canonical backend spec selector for CLI `vux render`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendTarget {
    Braille,
    Mono1Bit,
    Png,
    Svg,
    Hpgl,
    Canvas2d,
    Webgl2,
}

impl BackendTarget {
    pub const ALL: [BackendTarget; 7] = [
        Self::Braille,
        Self::Mono1Bit,
        Self::Png,
        Self::Svg,
        Self::Hpgl,
        Self::Canvas2d,
        Self::Webgl2,
    ];

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "braille" | "braille_tty" => Some(Self::Braille),
            "mono1bit" | "mono_1bit" | "pbm" => Some(Self::Mono1Bit),
            "png" | "rgb_raster" | "rgb" => Some(Self::Png),
            "svg" | "svg_path" => Some(Self::Svg),
            "hpgl" | "plotter_hpgl" | "plotter" => Some(Self::Hpgl),
            "canvas2d" | "canvas2d_js" => Some(Self::Canvas2d),
            "webgl2" | "webgl2_sdf" => Some(Self::Webgl2),
            _ => None,
        }
    }

    pub const fn cli_name(self) -> &'static str {
        match self {
            Self::Braille => "braille_tty",
            Self::Mono1Bit => "mono_1bit",
            Self::Png => "rgb_raster",
            Self::Svg => "svg_path",
            Self::Hpgl => "plotter_hpgl",
            Self::Canvas2d => "canvas2d_js",
            Self::Webgl2 => "webgl2_sdf",
        }
    }

    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Braille => "showcase_class0_braille.txt",
            Self::Mono1Bit => "showcase_class1a_mono1bit.pbm",
            Self::Png => "showcase_class1b_rgb_raster.png",
            Self::Svg => "showcase_class2_svg_path.svg",
            Self::Hpgl => "showcase_class2_plotter_hpgl.hpgl",
            Self::Canvas2d => "showcase_class2_canvas2d.js",
            Self::Webgl2 => "showcase_class3_webgl2_sdf.json",
        }
    }

    pub const fn default_viewport(self) -> (u32, u32) {
        match self {
            Self::Braille => (80, 24),
            Self::Mono1Bit => (128, 64),
            Self::Png => (640, 360),
            Self::Svg => (640, 360),
            Self::Hpgl => (640, 360),
            Self::Canvas2d => (640, 360),
            Self::Webgl2 => (640, 360),
        }
    }
}

/// Returns `true` if `pt` falls inside the XY footprint of an opaque `top_layer_primitive`
/// or a strictly nearer opaque static slab (excluding `self_idx`), which would paint over `pt`.
fn is_focal_point_occluded(pt: Vec3, self_idx: usize, scene: &SceneIr) -> bool {
    for tp in &scene.top_layer_primitives {
        if tp.material.opaque
            && pt.x >= tp.aabb.min.x
            && pt.x <= tp.aabb.max.x
            && pt.y >= tp.aabb.min.y
            && pt.y <= tp.aabb.max.y
        {
            return true;
        }
    }
    for (idx, other) in scene.primitives.iter().enumerate() {
        if idx == self_idx || !other.material.opaque {
            continue;
        }
        if other.aabb.min.z > pt.z + 1.0e-3
            && pt.x > other.aabb.min.x + 1.0
            && pt.x < other.aabb.max.x - 1.0
            && pt.y > other.aabb.min.y + 1.0
            && pt.y < other.aabb.max.y - 1.0
        {
            return true;
        }
    }
    false
}

/// Selects a genuine unoccluded foreground geometric boundary/feature anchor when zooming deeply
/// (`zoom > 2.0`) so arbitrary scenes frame real analytical geometry rather than empty whitespace.
fn select_zoom_focal_target(
    scene: &SceneIr,
    fallback: Vec3,
    scene_w: f64,
    scene_h: f64,
) -> Vec3 {
    let mut best_curved: Option<(f64, Vec3)> = None;
    let mut best_edge: Option<(f64, Vec3)> = None;

    for (idx, prim) in scene.primitives.iter().enumerate() {
        let z_front = prim.aabb.max.z;
        let pw = (prim.aabb.max.x - prim.aabb.min.x).max(0.0);
        let ph = (prim.aabb.max.y - prim.aabb.min.y).max(0.0);
        let is_backdrop = pw > scene_w * 0.80 && ph > scene_h * 0.80;

        let curved_pt = match prim.geom {
            PrimitiveGeom::Sphere { center, radius } if radius > 0.0 => {
                let d = radius * core::f64::consts::FRAC_1_SQRT_2;
                Some(prim.transform.transform_point(center + Vec3::new(d, d, 0.0)))
            }
            PrimitiveGeom::Torus {
                center,
                normal,
                major_r,
                minor_r,
            } => {
                let ortho = if normal.x.abs() < 0.9 {
                    normal.cross(Vec3::X)
                } else {
                    normal.cross(Vec3::Y)
                };
                let dir = ortho.normalized_or(Vec3::X);
                Some(prim.transform.transform_point(center + dir * (major_r + minor_r)))
            }
            PrimitiveGeom::QuadBezier(q) => q.evaluate(0.5).ok().map(|p| prim.transform.transform_point(p)),
            PrimitiveGeom::CubicBezier(c) => c.evaluate(0.5).ok().map(|p| prim.transform.transform_point(p)),
            PrimitiveGeom::RationalArc(a) => a.evaluate(0.5).ok().map(|p| prim.transform.transform_point(p)),
            PrimitiveGeom::Superellipse(s) => s.eval_bounded(0.25).ok().map(|p| prim.transform.transform_point(p)),
            PrimitiveGeom::Line(l) => Some(prim.transform.transform_point((l.p0 + l.p1) * 0.5)),
            PrimitiveGeom::Capsule { a, b, .. } => Some(prim.transform.transform_point((a + b) * 0.5)),
            PrimitiveGeom::Superquadric {
                center,
                semi_axes,
                ..
            } => Some(prim.transform.transform_point(center + Vec3::new(semi_axes.x, 0.0, 0.0))),
            PrimitiveGeom::ClosedContour2D {
                z_center,
                half_depth_z,
                ..
            } if !is_backdrop => Some(Vec3::new(
                prim.aabb.min.x,
                prim.aabb.center().y,
                z_center + half_depth_z,
            )),
            _ => None,
        };

        if let Some(pt) = curved_pt
            && pt.is_finite()
            && !is_focal_point_occluded(pt, idx, scene)
            && best_curved.is_none_or(|(bz, _)| z_front > bz)
        {
            best_curved = Some((z_front, pt));
        }

        if !is_backdrop {
            let edge_pt = match prim.geom {
                PrimitiveGeom::ExtrudedRoundedRect {
                    center,
                    half_extents_xy,
                    half_depth_z,
                    ..
                } => Some(prim.transform.transform_point(
                    center + Vec3::new(half_extents_xy[0], 0.0, half_depth_z),
                )),
                PrimitiveGeom::RoundedBox {
                    center,
                    half_extents,
                    ..
                } => Some(prim.transform.transform_point(
                    center + Vec3::new(half_extents.x, 0.0, half_extents.z),
                )),
                _ => None,
            };
            if let Some(pt) = edge_pt
                && pt.is_finite()
                && !is_focal_point_occluded(pt, idx, scene)
                && best_edge.is_none_or(|(bz, _)| z_front > bz)
            {
                best_edge = Some((z_front, pt));
            }
        }
    }

    if let Some((_, pt)) = best_curved {
        return pt;
    }
    if let Some((_, pt)) = best_edge {
        return pt;
    }
    if let Some(run) = scene.glyph_runs.first() {
        let idx = run.start as usize;
        if let Some(g) = scene.positioned_glyphs.get(idx) {
            let gp = run.transform.transform_point(Vec3::new(
                g.pen_x + 0.35 * g.scale,
                g.pen_y + 0.35 * g.scale,
                g.pen_z,
            ));
            if gp.is_finite() {
                return gp;
            }
        }
    }
    fallback
}

/// Computes a framed 3D orthographic/perspective camera aimed at the scene's bounding center
/// (or foreground analytical geometry boundary when zoomed in) with configurable zoom and tilt.
pub fn camera_for_scene(scene: &SceneIr, zoom: f64, tilt_deg: f64) -> Camera3D {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut min_z = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut max_z = f64::NEG_INFINITY;

    for p in &scene.primitives {
        min_x = min_x.min(p.aabb.min.x);
        min_y = min_y.min(p.aabb.min.y);
        min_z = min_z.min(p.aabb.min.z);
        max_x = max_x.max(p.aabb.max.x);
        max_y = max_y.max(p.aabb.max.y);
        max_z = max_z.max(p.aabb.max.z);
    }

    let (cx, cy, cz, span_x, span_y, span) = if min_x.is_finite() && max_x.is_finite() {
        let sx = (max_x - min_x).max(1.0);
        let sy = (max_y - min_y).max(1.0);
        (
            0.5 * (min_x + max_x),
            0.5 * (min_y + max_y),
            0.5 * (min_z + max_z),
            sx,
            sy,
            sx.max(sy),
        )
    } else {
        (320.0, 180.0, 0.0, 640.0, 360.0, 640.0)
    };

    let eff_zoom = zoom.max(1.0e-3);
    let target = if eff_zoom > 2.0 {
        select_zoom_focal_target(scene, Vec3::new(cx, cy, cz), span_x, span_y)
    } else {
        Vec3::new(cx, cy, cz)
    };

    let dist = (span * 1.15).max(24.0);
    let tilt = tilt_deg * PI / 180.0;
    let eye = Vec3::new(
        target.x + dist * sin_f64(tilt) * 0.4,
        target.y - dist * sin_f64(tilt) * 0.6,
        target.z + dist * cos_f64(tilt).max(0.15),
    );
    let z_near = if eff_zoom > 2.0 {
        (dist / eff_zoom).clamp(0.05, 0.5)
    } else {
        0.5
    };

    Camera3D {
        eye,
        target,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near,
        z_far: dist * 8.0 + 1000.0,
        zoom: eff_zoom,
        orthographic: false,
    }
}

/// Owned buffer resolving `SceneIr::primitives` + `SceneIr::top_layer_primitives` into a
/// single `RenderInput::primitives` index space so `DynamicSlab::prim_index` for `is_top_layer`
/// overlays never aliases `primitives[0..]` (`<html>` / `<body>`).
struct ResolvedRenderBuffers {
    primitives: Vec<RenderPrimitive>,
    dynamic_slabs: Vec<DynamicSlab>,
}

impl ResolvedRenderBuffers {
    fn from_scene(scene: &SceneIr) -> Self {
        let base_len = scene.primitives.len();
        let mut primitives = Vec::with_capacity(base_len + scene.top_layer_primitives.len());
        primitives.extend_from_slice(&scene.primitives);
        primitives.extend_from_slice(&scene.top_layer_primitives);

        let mut dynamic_slabs = Vec::with_capacity(scene.dynamic_slabs.len());
        for slab in &scene.dynamic_slabs {
            if slab.is_top_layer {
                let mut adjusted = *slab;
                adjusted.prim_index = (base_len as u32).saturating_add(slab.prim_index);
                dynamic_slabs.push(adjusted);
            } else {
                dynamic_slabs.push(*slab);
            }
        }
        Self {
            primitives,
            dynamic_slabs,
        }
    }

    fn render_input<'a>(
        &'a self,
        scene: &'a SceneIr,
        camera: Camera3D,
        viewport: Viewport,
    ) -> RenderInput<'a> {
        let mut inp = RenderInput::new(
            &self.primitives,
            &scene.positioned_glyphs,
            &scene.glyph_runs,
            camera,
            viewport,
        );
        inp.gradient_stops = &scene.gradient_stops;
        inp.contour_segs = &scene.contour_segs;
        inp.pattern_prims = &scene.pattern_prims;
        inp.clip_contours = &scene.clip_contours;
        inp.dynamic_slabs = &self.dynamic_slabs;
        inp.portals = &scene.portals;
        inp.background = scene.background;
        inp.bsp = Some(&scene.bsp_static);
        inp.time_sec = scene.time_sec;
        inp
    }
}

/// Isotropically centers and scales a host `SceneIr` into `[-48, +48]^3` inside Theorem 2.4's
/// `D_Q = [-128, +128]` pre-clipped domain for Class 0 (`braille_tty`) & Class 1A (`mono_1bit`).
fn normalize_scene_for_q16(scene: &SceneIr) -> Result<SceneIr, VuxError> {
    let mut min_v = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max_v = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in &scene.primitives {
        min_v = min_v.min(p.aabb.min);
        max_v = max_v.max(p.aabb.max);
    }
    let (center, scale) = if min_v.is_finite() && max_v.is_finite() {
        let c = Vec3::new(
            0.5 * (min_v.x + max_v.x),
            0.5 * (min_v.y + max_v.y),
            0.5 * (min_v.z + max_v.z),
        );
        let span = (max_v.x - min_v.x)
            .max(max_v.y - min_v.y)
            .max(max_v.z - min_v.z)
            .max(1.0);
        let s = (80.0 / span).min(1.0);
        (c, s)
    } else {
        (Vec3::ZERO, 1.0)
    };

    let map_pt = |p: Vec3| -> Vec3 { (p - center) * scale };
    let map_xf = |xf: Transform3D| -> Transform3D {
        let mut m = xf.m;
        m[0][3] *= scale;
        m[1][3] *= scale;
        m[2][3] *= scale;
        Transform3D { m }
    };

    let map_prim = |p: &RenderPrimitive| -> RenderPrimitive {
        let geom = match p.geom {
            PrimitiveGeom::Line(l) => PrimitiveGeom::Line(Line3 {
                p0: map_pt(l.p0),
                p1: map_pt(l.p1),
            }),
            PrimitiveGeom::QuadBezier(q) => PrimitiveGeom::QuadBezier(QuadBezier3 {
                p0: map_pt(q.p0),
                p1: map_pt(q.p1),
                p2: map_pt(q.p2),
            }),
            PrimitiveGeom::CubicBezier(c) => PrimitiveGeom::CubicBezier(CubicBezier3 {
                p0: map_pt(c.p0),
                p1: map_pt(c.p1),
                p2: map_pt(c.p2),
                p3: map_pt(c.p3),
            }),
            PrimitiveGeom::RationalArc(a) => PrimitiveGeom::RationalArc(RationalConicArc3 {
                p0: map_pt(a.p0),
                p1: map_pt(a.p1),
                p2: map_pt(a.p2),
                w0: a.w0,
                w1: a.w1,
                w2: a.w2,
            }),
            PrimitiveGeom::Superellipse(se) => PrimitiveGeom::Superellipse(Superellipse3 {
                center: map_pt(se.center),
                e1: se.e1,
                e2: se.e2,
                a: se.a * scale,
                b: se.b * scale,
                eps: se.eps,
            }),
            PrimitiveGeom::Sphere { center: c, radius } => PrimitiveGeom::Sphere {
                center: map_pt(c),
                radius: radius * scale,
            },
            PrimitiveGeom::RoundedBox {
                center: c,
                half_extents,
                radius,
            } => PrimitiveGeom::RoundedBox {
                center: map_pt(c),
                half_extents: half_extents * scale,
                radius: radius * scale,
            },
            PrimitiveGeom::ExtrudedRoundedRect {
                center: c,
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            } => PrimitiveGeom::ExtrudedRoundedRect {
                center: map_pt(c),
                half_extents_xy: [half_extents_xy[0] * scale, half_extents_xy[1] * scale],
                corner_radius: corner_radius * scale,
                half_depth_z: half_depth_z * scale,
                bevel_radius: bevel_radius * scale,
            },
            PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                z_center,
                half_depth_z,
                fill_rule_evenodd,
            } => PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                z_center: (z_center - center.z) * scale,
                half_depth_z: half_depth_z * scale,
                fill_rule_evenodd,
            },
            PrimitiveGeom::Capsule { a, b, radius } => PrimitiveGeom::Capsule {
                a: map_pt(a),
                b: map_pt(b),
                radius: radius * scale,
            },
            PrimitiveGeom::Torus {
                center: c,
                normal,
                major_r,
                minor_r,
            } => PrimitiveGeom::Torus {
                center: map_pt(c),
                normal,
                major_r: major_r * scale,
                minor_r: minor_r * scale,
            },
            PrimitiveGeom::Superquadric {
                center: c,
                semi_axes,
                eps1,
                eps2,
                leaf_id,
            } => PrimitiveGeom::Superquadric {
                center: map_pt(c),
                semi_axes: semi_axes * scale,
                eps1,
                eps2,
                leaf_id,
            },
            PrimitiveGeom::QuadPanel {
                corners,
                corner_radius,
                thickness,
            } => PrimitiveGeom::QuadPanel {
                corners: [
                    map_pt(corners[0]),
                    map_pt(corners[1]),
                    map_pt(corners[2]),
                    map_pt(corners[3]),
                ],
                corner_radius: corner_radius * scale,
                thickness: thickness * scale,
            },
            PrimitiveGeom::ColorSlice2D {
                center: c,
                half_extents,
                hue_rad,
            } => PrimitiveGeom::ColorSlice2D {
                center: map_pt(c),
                half_extents: Vec2::new(half_extents.x * scale, half_extents.y * scale),
                hue_rad,
            },
        };
        let mut mat = p.material;
        mat.stroke_width *= scale;
        mat.bevel_radius *= scale;
        RenderPrimitive {
            id: p.id,
            dom_node_id: p.dom_node_id,
            geom,
            transform: map_xf(p.transform),
            aabb: Aabb3D {
                min: map_pt(p.aabb.min),
                max: map_pt(p.aabb.max),
            },
            material: mat,
            portal_id: p.portal_id,
        }
    };

    let mut norm = scene.clone();
    norm.primitives = scene.primitives.iter().map(map_prim).collect();
    norm.top_layer_primitives = scene.top_layer_primitives.iter().map(map_prim).collect();
    for d in &mut norm.dynamic_slabs {
        d.aabb = Aabb3D {
            min: map_pt(d.aabb.min),
            max: map_pt(d.aabb.max),
        };
    }

    for g in &mut norm.positioned_glyphs {
        let p = map_pt(Vec3::new(g.pen_x, g.pen_y, g.pen_z));
        g.pen_x = p.x;
        g.pen_y = p.y;
        g.pen_z = p.z;
        g.scale *= scale;
    }
    for run in &mut norm.glyph_runs {
        run.style.size_em *= scale;
        run.style.extrude_depth *= scale;
        run.transform = map_xf(run.transform);
    }
    norm.bsp_static = RenderBsp3D::build_layered(&norm.primitives, 2.5)?;
    Ok(norm)
}

/// Renders a compiled `SceneIr` onto a single concrete backend.
pub fn render_single_backend(
    scene: &SceneIr,
    target: BackendTarget,
    width: u32,
    height: u32,
    zoom: f64,
    tilt_deg: f64,
) -> Result<RenderOutput, VuxError> {
    let vp = Viewport {
        width,
        height,
        dpi_scale: 1.0,
        bit_depth: match target {
            BackendTarget::Braille | BackendTarget::Mono1Bit => 1,
            _ => 8,
        },
    };
    match target {
        BackendTarget::Braille | BackendTarget::Mono1Bit => {
            let qscene = normalize_scene_for_q16(scene)?;
            let cam = camera_for_scene(&qscene, zoom, tilt_deg);
            let bufs = ResolvedRenderBuffers::from_scene(&qscene);
            let inp = bufs.render_input(&qscene, cam, vp);
            if target == BackendTarget::Braille {
                BrailleTtyBackend::mono().render(&inp)
            } else {
                Mono1BitBackend::pbm_p4().render(&inp)
            }
        }
        BackendTarget::Png => {
            let cam = camera_for_scene(scene, zoom, tilt_deg);
            let bufs = ResolvedRenderBuffers::from_scene(scene);
            RgbRasterBackend::png().render(&bufs.render_input(scene, cam, vp))
        }
        BackendTarget::Svg => {
            let cam = camera_for_scene(scene, zoom, tilt_deg);
            let bufs = ResolvedRenderBuffers::from_scene(scene);
            SvgPathBackend::default().render(&bufs.render_input(scene, cam, vp))
        }
        BackendTarget::Hpgl => {
            let cam = camera_for_scene(scene, zoom, tilt_deg);
            let bufs = ResolvedRenderBuffers::from_scene(scene);
            PlotterHpglBackend::hpgl2().render(&bufs.render_input(scene, cam, vp))
        }
        BackendTarget::Canvas2d => {
            let cam = camera_for_scene(scene, zoom, tilt_deg);
            let bufs = ResolvedRenderBuffers::from_scene(scene);
            Canvas2dJsBackend::default().render(&bufs.render_input(scene, cam, vp))
        }
        BackendTarget::Webgl2 => {
            let cam = camera_for_scene(scene, zoom, tilt_deg);
            let bufs = ResolvedRenderBuffers::from_scene(scene);
            Webgl2SdfBackend::json().render(&bufs.render_input(scene, cam, vp))
        }
    }
}

/// Summary artifact produced for each of the 7 showcase renders.
#[derive(Debug, Clone)]
pub struct ShowcaseRenderEntry {
    pub backend: BackendId,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    pub sha256: String,
    pub z_buffer_bytes: usize,
    pub primitives_drawn: u32,
    pub glyphs_drawn: u32,
    pub render_ms: f64,
    pub js_banlist_clean: bool,
}

/// Compiles `html` once and renders it through all 7 display backends into `out_dir`,
/// writing `manifest.json` and returning per-backend receipts.
pub fn render_all_7_backends(
    html: &str,
    out_dir: &Path,
    override_dims: Option<(u32, u32)>,
    zoom: f64,
    tilt_deg: f64,
) -> Result<Vec<ShowcaseRenderEntry>, VuxError> {
    std::fs::create_dir_all(out_dir).map_err(|_| VuxError::ParseFailure)?;
    let layout_vp = Viewport {
        width: 640,
        height: 360,
        dpi_scale: 1.0,
        bit_depth: 8,
    };
    let scene = compile_html_to_scene(html, layout_vp, 0.0)?;
    let mut entries = Vec::with_capacity(7);
    let mut json_entries = Vec::with_capacity(7);

    for target in BackendTarget::ALL {
        let (w, h) = override_dims.unwrap_or_else(|| target.default_viewport());
        let t0 = Instant::now();
        let out = render_single_backend(&scene, target, w, h, zoom, tilt_deg)?;
        let render_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let js_clean = if target == BackendTarget::Canvas2d {
            out.as_str()
                .map(|s| audit_js_banlist(s).is_ok())
                .unwrap_or(false)
        } else {
            true
        };

        let fname = target.file_name().to_string();
        std::fs::write(out_dir.join(&fname), &out.bytes).map_err(|_| VuxError::ParseFailure)?;

        let sha = out.sha256_hex();
        let mut obj = JsonVal::obj();
        obj.insert("backend".into(), JsonVal::str_val(out.backend.as_str()));
        obj.insert("file".into(), JsonVal::str_val(&fname));
        obj.insert("width".into(), JsonVal::Uint(w as u64));
        obj.insert("height".into(), JsonVal::Uint(h as u64));
        obj.insert("bytes".into(), JsonVal::Uint(out.bytes.len() as u64));
        obj.insert("sha256".into(), JsonVal::str_val(&sha));
        obj.insert("z_buffer_bytes".into(), JsonVal::Uint(out.z_buffer_bytes as u64));
        obj.insert("primitives_drawn".into(), JsonVal::Uint(out.primitives_drawn as u64));
        obj.insert("glyphs_drawn".into(), JsonVal::Uint(out.glyphs_drawn as u64));
        obj.insert("max_bsp_depth_visited".into(), JsonVal::Uint(out.max_bsp_depth_visited as u64));
        obj.insert("js_banlist_clean".into(), JsonVal::Bool(js_clean));
        obj.insert("render_ms".into(), JsonVal::Float((render_ms * 1000.0).round() / 1000.0));
        json_entries.push(JsonVal::from_obj(obj));

        entries.push(ShowcaseRenderEntry {
            backend: out.backend,
            file_name: fname,
            width: w,
            height: h,
            bytes: out.bytes.len(),
            sha256: sha,
            z_buffer_bytes: out.z_buffer_bytes,
            primitives_drawn: out.primitives_drawn,
            glyphs_drawn: out.glyphs_drawn,
            render_ms,
            js_banlist_clean: js_clean,
        });
    }

    let mut root = JsonVal::obj();
    root.insert("scene_primitives".into(), JsonVal::Uint(scene.primitives.len() as u64));
    root.insert("scene_glyphs".into(), JsonVal::Uint(scene.positioned_glyphs.len() as u64));
    root.insert("aria_nodes".into(), JsonVal::Uint(scene.aria_tree.nodes.len() as u64));
    root.insert("backends".into(), JsonVal::Arr(json_entries));
    let manifest = JsonVal::from_obj(root).to_pretty_json()?;
    std::fs::write(out_dir.join("manifest.json"), manifest).map_err(|_| VuxError::ParseFailure)?;

    Ok(entries)
}
