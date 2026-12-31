//! Universal VectorUX Law Bridge (`UiTree -> Tier-0 vux_math::RenderPrimitive` Scene).
//!
//! Proves `VUX-SPEC-10` & `DIR-01`/`DIR-05`: EVERY widget built with `vux-runtime`'s ergonomic
//! API and 28-widget library lowers deterministically into Tier-0 `vux_math::RenderPrimitive`
//! equations (`ExtrudedRoundedRect`, `Line3`, `QuadBezier3`, `CubicBezier3`, `Sphere`) in
//! normalized `[-1, 1]^2` space with `0 B` hardware Z-buffer — ready for `SvgPathBackend`,
//! `PlotterHpglBackend`, `Mono1BitBackend` (Flipper Zero), `BrailleTtyBackend`, `RgbRasterBackend`,
//! and `Webgl2SdfBackend`.

use vux_math::{
    Aabb3, CubicBezier3, Line3, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, QuadBezier3,
    RenderPrimitive, Srgb8, Transform3D, Vec3, srgb8_to_oklch,
};

use crate::icons::{IconCmd, icon_commands};
use crate::layout::{ComputedLayout, LayoutRect};
use crate::scene::{UiNodeId, UiNodeKind, UiTree, VectorChartKind, VectorDrawCmd};

/// Deterministic Tier-0 pure-vector scene lowered from a Tier-1 [`UiTree`] + [`ComputedLayout`].
#[derive(Debug, Clone)]
pub struct Tier0VectorScene {
    pub viewport_w: f64,
    pub viewport_h: f64,
    pub background: OklchColor,
    pub primitives: Vec<RenderPrimitive>,
    pub lowered_nodes: usize,
}

impl Tier0VectorScene {
    /// Emits a clean-room, resolution-independent pure-vector SVG 2.0 document containing ONLY
    /// `<path>`, `<rect>`, `<circle>` elements — strictly **0 `<text`**, **0 `<image`** (`DIR-01`).
    pub fn to_pure_vector_svg(&self, wireframe: bool) -> String {
        let w = self.viewport_w.max(1.0);
        let h = self.viewport_h.max(1.0);
        let bg = vux_math::linear_srgb_to_srgb8(
            vux_math::oklch_to_linear_srgb_clamped(self.background).unwrap_or(vux_math::LinearRgba::new(
                0.04, 0.06, 0.1, 1.0,
            )),
        );
        let mut svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {:.1} {:.1}\" width=\"{:.0}\" height=\"{:.0}\" data-vectorux-law=\"pure-vector\" data-zbuffer-bytes=\"0\">\n",
            w, h, w, h
        );
        svg.push_str(&format!(
            "  <rect x=\"0\" y=\"0\" width=\"{:.1}\" height=\"{:.1}\" fill=\"rgb({},{},{})\"/>\n",
            w, h, bg.r, bg.g, bg.b
        ));

        let to_px = |p: Vec3| -> (f64, f64) {
            let x = (p.x + 1.0) * 0.5 * w;
            let y = (1.0 - p.y) * 0.5 * h;
            (x, y)
        };
        let color_str = |ps: PaintStyle| -> Option<String> {
            match ps {
                PaintStyle::Solid(c) if c.a > 0.01 => {
                    let s = vux_math::linear_srgb_to_srgb8(
                        vux_math::oklch_to_linear_srgb_clamped(c).unwrap_or(
                            vux_math::LinearRgba::new(0.5, 0.5, 0.5, 1.0),
                        ),
                    );
                    Some(format!(
                        "rgba({},{},{},{:.3})",
                        s.r,
                        s.g,
                        s.b,
                        (s.a as f64) / 255.0
                    ))
                }
                _ => None,
            }
        };

        for prim in &self.primitives {
            let fill = if wireframe {
                String::from("none")
            } else {
                color_str(prim.material.fill).unwrap_or_else(|| String::from("none"))
            };
            let stroke = if wireframe {
                color_str(prim.material.stroke)
                    .or_else(|| color_str(prim.material.fill))
                    .unwrap_or_else(|| String::from("rgb(56,189,248)"))
            } else {
                color_str(prim.material.stroke).unwrap_or_else(|| String::from("none"))
            };
            let sw = if wireframe {
                1.0
            } else {
                prim.material.stroke_width.max(0.0)
            };

            match prim.geom {
                PrimitiveGeom::ExtrudedRoundedRect {
                    center,
                    half_extents_xy,
                    corner_radius,
                    ..
                } => {
                    let (cx, cy) = to_px(center);
                    let rw = half_extents_xy[0] * w;
                    let rh = half_extents_xy[1] * h;
                    let x = cx - rw * 0.5;
                    let y = cy - rh * 0.5;
                    let rx = (corner_radius * w * 0.5).min(rw * 0.5).min(rh * 0.5).max(0.0);
                    svg.push_str(&format!(
                        "  <rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{rw:.2}\" height=\"{rh:.2}\" rx=\"{rx:.2}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw:.2}\"/>\n"
                    ));
                }
                PrimitiveGeom::Line(l) => {
                    let (x0, y0) = to_px(l.p0);
                    let (x1, y1) = to_px(l.p1);
                    svg.push_str(&format!(
                        "  <path d=\"M{x0:.2} {y0:.2} L{x1:.2} {y1:.2}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\"/>\n",
                        sw.max(1.0)
                    ));
                }
                PrimitiveGeom::QuadBezier(q) => {
                    let (x0, y0) = to_px(q.p0);
                    let (x1, y1) = to_px(q.p1);
                    let (x2, y2) = to_px(q.p2);
                    svg.push_str(&format!(
                        "  <path d=\"M{x0:.2} {y0:.2} Q{x1:.2} {y1:.2} {x2:.2} {y2:.2}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\"/>\n",
                        sw.max(1.0)
                    ));
                }
                PrimitiveGeom::CubicBezier(c) => {
                    let (x0, y0) = to_px(c.p0);
                    let (x1, y1) = to_px(c.p1);
                    let (x2, y2) = to_px(c.p2);
                    let (x3, y3) = to_px(c.p3);
                    svg.push_str(&format!(
                        "  <path d=\"M{x0:.2} {y0:.2} C{x1:.2} {y1:.2} {x2:.2} {y2:.2} {x3:.2} {y3:.2}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\"/>\n",
                        sw.max(1.0)
                    ));
                }
                PrimitiveGeom::Sphere { center, radius } => {
                    let (cx, cy) = to_px(center);
                    let r = (radius * w.min(h) * 0.5).max(0.5);
                    svg.push_str(&format!(
                        "  <circle cx=\"{cx:.2}\" cy=\"{cy:.2}\" r=\"{r:.2}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw:.2}\"/>\n"
                    ));
                }
                PrimitiveGeom::QuadPanel { corners, .. } => {
                    let (x0, y0) = to_px(corners[0]);
                    let (x1, y1) = to_px(corners[1]);
                    let (x2, y2) = to_px(corners[2]);
                    let (x3, y3) = to_px(corners[3]);
                    svg.push_str(&format!(
                        "  <path d=\"M{x0:.2} {y0:.2} L{x1:.2} {y1:.2} L{x2:.2} {y2:.2} L{x3:.2} {y3:.2} Z\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{sw:.2}\"/>\n"
                    ));
                }
                _ => {}
            }
        }

        svg.push_str("</svg>\n");
        svg
    }
}

#[inline]
fn srgb_to_ok(c: [u8; 4]) -> OklchColor {
    srgb8_to_oklch(Srgb8::new(c[0], c[1], c[2], c[3]))
}

fn transparent_paint() -> PaintStyle {
    PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0))
}

fn safe_aabb(min: Vec3, max: Vec3) -> Aabb3 {
    let lo = Vec3::new(min.x.min(max.x), min.y.min(max.y), min.z.min(max.z));
    let hi = Vec3::new(min.x.max(max.x), min.y.max(max.y), min.z.max(max.z));
    Aabb3::new(lo, hi)
        .unwrap_or_else(|_| Aabb3::new(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).expect("unit aabb"))
}

struct Tier0Lowerer {
    vw: f64,
    vh: f64,
    prims: Vec<RenderPrimitive>,
    next_pid: u32,
}

impl Tier0Lowerer {
    fn map_pt(&self, px: f64, py: f64, z: f64) -> Vec3 {
        Vec3::new((px / self.vw) * 2.0 - 1.0, 1.0 - (py / self.vh) * 2.0, z)
    }

    #[allow(clippy::too_many_arguments)]
    fn push_rect(
        &mut self,
        dom_id: u32,
        r: LayoutRect,
        rad: f32,
        fill: Option<[u8; 4]>,
        stroke: Option<[u8; 4]>,
        sw: f32,
        z: f64,
    ) {
        if !r.is_finite() || r.w <= 0.25 || r.h <= 0.25 {
            return;
        }
        let cx = r.x as f64 + r.w as f64 * 0.5;
        let cy = r.y as f64 + r.h as f64 * 0.5;
        let hx = (r.w as f64 / self.vw).max(1.0e-5);
        let hy = (r.h as f64 / self.vh).max(1.0e-5);
        let cr = ((rad.max(0.0) as f64 * 2.0) / self.vw.min(self.vh)).min(hx.min(hy));
        let center = self.map_pt(cx, cy, z);
        let min = Vec3::new(center.x - hx, center.y - hy, z - 1.0e-4);
        let max = Vec3::new(center.x + hx, center.y + hy, z + 1.0e-4);
        let fill_style = fill.map_or_else(transparent_paint, |c| PaintStyle::Solid(srgb_to_ok(c)));
        let stroke_style =
            stroke.map_or_else(transparent_paint, |c| PaintStyle::Solid(srgb_to_ok(c)));
        self.prims.push(RenderPrimitive {
            id: self.next_pid,
            dom_node_id: dom_id,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy: [hx, hy],
                corner_radius: cr,
                half_depth_z: 1.0e-4,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: safe_aabb(min, max),
            material: MaterialStyle {
                fill: fill_style,
                stroke: stroke_style,
                stroke_width: sw.max(0.0) as f64,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: fill.is_some_and(|c| c[3] == 255),
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
        self.next_pid = self.next_pid.saturating_add(1);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_line(
        &mut self,
        dom_id: u32,
        x0: f64,
        y0: f64,
        x1: f64,
        y1: f64,
        col: [u8; 4],
        sw: f32,
        z: f64,
    ) {
        let p0 = self.map_pt(x0, y0, z);
        let p1 = self.map_pt(x1, y1, z);
        let min = p0.min(p1);
        let max = p0.max(p1);
        self.prims.push(RenderPrimitive {
            id: self.next_pid,
            dom_node_id: dom_id,
            geom: PrimitiveGeom::Line(Line3::new(p0, p1)),
            transform: Transform3D::IDENTITY,
            aabb: safe_aabb(min, max),
            material: MaterialStyle {
                fill: transparent_paint(),
                stroke: PaintStyle::Solid(srgb_to_ok(col)),
                stroke_width: sw.max(0.5) as f64,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: false,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
        self.next_pid = self.next_pid.saturating_add(1);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_circle(
        &mut self,
        dom_id: u32,
        cx: f64,
        cy: f64,
        r_px: f64,
        fill: Option<[u8; 4]>,
        stroke: Option<[u8; 4]>,
        sw: f32,
        z: f64,
    ) {
        let center = self.map_pt(cx, cy, z);
        let rn = (r_px * 2.0 / self.vw.min(self.vh)).max(1.0e-4);
        let ext = Vec3::new(rn, rn, rn);
        self.prims.push(RenderPrimitive {
            id: self.next_pid,
            dom_node_id: dom_id,
            geom: PrimitiveGeom::Sphere { center, radius: rn },
            transform: Transform3D::IDENTITY,
            aabb: safe_aabb(center - ext, center + ext),
            material: MaterialStyle {
                fill: fill.map_or_else(transparent_paint, |c| PaintStyle::Solid(srgb_to_ok(c))),
                stroke: stroke.map_or_else(transparent_paint, |c| PaintStyle::Solid(srgb_to_ok(c))),
                stroke_width: sw.max(0.0) as f64,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: fill.is_some_and(|c| c[3] == 255),
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
        self.next_pid = self.next_pid.saturating_add(1);
    }

    fn push_quad(
        &mut self,
        dom_id: u32,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        col: [u8; 4],
        sw: f32,
    ) {
        let min = p0.min(p1).min(p2);
        let max = p0.max(p1).max(p2);
        self.prims.push(RenderPrimitive {
            id: self.next_pid,
            dom_node_id: dom_id,
            geom: PrimitiveGeom::QuadBezier(QuadBezier3::new(p0, p1, p2)),
            transform: Transform3D::IDENTITY,
            aabb: safe_aabb(min, max),
            material: MaterialStyle {
                fill: transparent_paint(),
                stroke: PaintStyle::Solid(srgb_to_ok(col)),
                stroke_width: sw.max(0.5) as f64,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: false,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
        self.next_pid = self.next_pid.saturating_add(1);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_cubic(
        &mut self,
        dom_id: u32,
        c0: Vec3,
        c1: Vec3,
        c2: Vec3,
        c3: Vec3,
        col: [u8; 4],
        sw: f32,
    ) {
        let min = c0.min(c1).min(c2).min(c3);
        let max = c0.max(c1).max(c2).max(c3);
        self.prims.push(RenderPrimitive {
            id: self.next_pid,
            dom_node_id: dom_id,
            geom: PrimitiveGeom::CubicBezier(CubicBezier3::new(c0, c1, c2, c3)),
            transform: Transform3D::IDENTITY,
            aabb: safe_aabb(min, max),
            material: MaterialStyle {
                fill: transparent_paint(),
                stroke: PaintStyle::Solid(srgb_to_ok(col)),
                stroke_width: sw.max(0.5) as f64,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: false,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
        self.next_pid = self.next_pid.saturating_add(1);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_quad_panel(
        &mut self,
        dom_id: u32,
        pts: [[f64; 2]; 4],
        fill: Option<[u8; 4]>,
        stroke: Option<[u8; 4]>,
        sw: f32,
        z: f64,
    ) {
        let c = [
            self.map_pt(pts[0][0], pts[0][1], z),
            self.map_pt(pts[1][0], pts[1][1], z),
            self.map_pt(pts[2][0], pts[2][1], z),
            self.map_pt(pts[3][0], pts[3][1], z),
        ];
        let min = c[0].min(c[1]).min(c[2]).min(c[3]);
        let max = c[0].max(c[1]).max(c[2]).max(c[3]);
        self.prims.push(RenderPrimitive {
            id: self.next_pid,
            dom_node_id: dom_id,
            geom: PrimitiveGeom::QuadPanel {
                corners: c,
                corner_radius: 0.0,
                thickness: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: safe_aabb(min, max),
            material: MaterialStyle {
                fill: fill.map_or_else(transparent_paint, |col| PaintStyle::Solid(srgb_to_ok(col))),
                stroke: stroke
                    .map_or_else(transparent_paint, |col| PaintStyle::Solid(srgb_to_ok(col))),
                stroke_width: sw.max(0.0) as f64,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: fill.is_some_and(|col| col[3] == 255),
                zero_thickness_cull: false,
            },
            portal_id: 0,
        });
        self.next_pid = self.next_pid.saturating_add(1);
    }
}

/// Liang-Barsky exact 2D segment clipping against `[x_min, x_max] x [y_min, y_max]`.
#[allow(clippy::too_many_arguments)]
fn clip_segment_rect(
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    x_min: f64,
    y_min: f64,
    x_max: f64,
    y_max: f64,
) -> Option<(f64, f64, f64, f64)> {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    let checks = [
        (-dx, x0 - x_min),
        (dx, x_max - x0),
        (-dy, y0 - y_min),
        (dy, y_max - y0),
    ];
    for (p, q) in checks {
        if p.abs() <= 1.0e-12 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some((x0 + t0 * dx, y0 + t0 * dy, x0 + t1 * dx, y0 + t1 * dy))
}

/// Sutherland-Hodgman 2D polygon clipping against `[x_min, x_max] x [y_min, y_max]`.
fn clip_polygon_rect(
    poly: &[[f64; 2]],
    x_min: f64,
    y_min: f64,
    x_max: f64,
    y_max: f64,
) -> Vec<[f64; 2]> {
    let mut cur = poly.to_vec();
    let clip_edge = |pts: &[[f64; 2]],
                     inside: fn([f64; 2], f64) -> bool,
                     intersect: fn([f64; 2], [f64; 2], f64) -> [f64; 2],
                     bound: f64|
     -> Vec<[f64; 2]> {
        if pts.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(pts.len() + 2);
        let mut prev = pts[pts.len() - 1];
        let mut prev_in = inside(prev, bound);
        for &curr in pts {
            let curr_in = inside(curr, bound);
            if curr_in {
                if !prev_in {
                    out.push(intersect(prev, curr, bound));
                }
                out.push(curr);
            } else if prev_in {
                out.push(intersect(prev, curr, bound));
            }
            prev = curr;
            prev_in = curr_in;
        }
        out
    };
    fn ix(a: [f64; 2], b: [f64; 2], bx: f64) -> [f64; 2] {
        let d = b[0] - a[0];
        let t = if d.abs() > 1.0e-12 { (bx - a[0]) / d } else { 0.0 };
        [bx, a[1] + t * (b[1] - a[1])]
    }
    fn iy(a: [f64; 2], b: [f64; 2], by: f64) -> [f64; 2] {
        let d = b[1] - a[1];
        let t = if d.abs() > 1.0e-12 { (by - a[1]) / d } else { 0.0 };
        [a[0] + t * (b[0] - a[0]), by]
    }
    cur = clip_edge(&cur, |p, b| p[0] >= b, ix, x_min);
    cur = clip_edge(&cur, |p, b| p[0] <= b, ix, x_max);
    cur = clip_edge(&cur, |p, b| p[1] >= b, iy, y_min);
    cur = clip_edge(&cur, |p, b| p[1] <= b, iy, y_max);
    cur
}

/// Lowers any laid-out [`UiTree`] into a pure Tier-0 [`Tier0VectorScene`] (`0 B` Z-buffer).
pub fn lower_ui_tree_to_tier0(tree: &UiTree, layout: &ComputedLayout) -> Tier0VectorScene {
    let vw = layout.viewport_w.max(1.0) as f64;
    let vh = layout.viewport_h.max(1.0) as f64;
    let mut b = Tier0Lowerer {
        vw,
        vh,
        prims: Vec::with_capacity(tree.nodes.len() * 2),
        next_pid: 1,
    };
    let mut z_cursor = -0.80f64;

    let mut ordered: Vec<UiNodeId> = layout.normal_paint_order.clone();
    for &mid in &layout.modal_roots {
        ordered.push(mid);
    }

    let mut lowered_nodes = 0usize;
    for nid in ordered {
        let Some(node) = tree.get(nid) else {
            continue;
        };
        if !node.visible {
            continue;
        }
        let Some(&rect) = layout.rects.get(&nid) else {
            continue;
        };
        if !rect.is_finite() {
            continue;
        }
        lowered_nodes += 1;
        z_cursor += 1.0e-4;
        let z = z_cursor;
        let dom = (nid & 0xFFFF_FFFF) as u32;

        let fill = node
            .paint
            .gradient
            .map(|g| g.start)
            .or(node.paint.background);
        if fill.is_some() || node.paint.border_color.is_some() {
            b.push_rect(
                dom,
                rect,
                node.paint.corner_radius,
                fill,
                node.paint.border_color,
                node.paint.border_width,
                z,
            );
        }

        match &node.kind {
            UiNodeKind::VectorIcon {
                icon,
                size,
                stroke_width,
                color,
                ..
            } => {
                let s = (*size as f64) / 24.0;
                let ox = rect.x as f64 + (rect.w as f64 - *size as f64) * 0.5;
                let oy = rect.y as f64 + (rect.h as f64 - *size as f64) * 0.5;
                let mut cur = (ox, oy);
                let mut start = cur;
                for &cmd in icon_commands(*icon) {
                    match cmd {
                        IconCmd::MoveTo(x, y) => {
                            cur = (ox + x * s, oy + y * s);
                            start = cur;
                        }
                        IconCmd::LineTo(x, y) => {
                            let nxt = (ox + x * s, oy + y * s);
                            b.push_line(dom, cur.0, cur.1, nxt.0, nxt.1, *color, *stroke_width, z + 2.0e-5);
                            cur = nxt;
                        }
                        IconCmd::QuadTo(cx, cy, x, y) => {
                            let p0 = b.map_pt(cur.0, cur.1, z + 2.0e-5);
                            let p1 = b.map_pt(ox + cx * s, oy + cy * s, z + 2.0e-5);
                            let p2 = b.map_pt(ox + x * s, oy + y * s, z + 2.0e-5);
                            b.push_quad(dom, p0, p1, p2, *color, *stroke_width);
                            cur = (ox + x * s, oy + y * s);
                        }
                        IconCmd::Circle(cx, cy, r) => {
                            b.push_circle(
                                dom,
                                ox + cx * s,
                                oy + cy * s,
                                r * s,
                                None,
                                Some(*color),
                                *stroke_width,
                                z + 2.0e-5,
                            );
                        }
                        IconCmd::Close => {
                            b.push_line(dom, cur.0, cur.1, start.0, start.1, *color, *stroke_width, z + 2.0e-5);
                            cur = start;
                        }
                    }
                }
            }
            UiNodeKind::VectorChart {
                kind,
                series,
                accent,
                ..
            } if !series.is_empty() => {
                let min_v = series.iter().copied().fold(f64::INFINITY, f64::min);
                let max_v = series.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let span = (max_v - min_v).max(1.0e-6);
                let px0 = rect.x as f64 + 12.0;
                let py0 = rect.y as f64 + 26.0;
                let pw = (rect.w as f64 - 24.0).max(10.0);
                let ph = (rect.h as f64 - 38.0).max(10.0);
                match kind {
                    VectorChartKind::Bar => {
                        let bw = (pw / (series.len() as f64)).max(2.0);
                        for (i, &v) in series.iter().enumerate() {
                            let t = ((v - min_v) / span).clamp(0.05, 1.0);
                            let bh = ph * t;
                            b.push_rect(
                                dom,
                                LayoutRect {
                                    x: (px0 + (i as f64) * bw + 1.0) as f32,
                                    y: (py0 + ph - bh) as f32,
                                    w: (bw - 2.0).max(1.0) as f32,
                                    h: bh as f32,
                                },
                                2.0,
                                Some(*accent),
                                None,
                                0.0,
                                z + 2.0e-5,
                            );
                        }
                    }
                    VectorChartKind::Sparkline | VectorChartKind::Line | VectorChartKind::Gauge => {
                        let step = pw / (series.len().saturating_sub(1).max(1) as f64);
                        for i in 1..series.len() {
                            let t0 = ((series[i - 1] - min_v) / span).clamp(0.0, 1.0);
                            let t1 = ((series[i] - min_v) / span).clamp(0.0, 1.0);
                            b.push_line(
                                dom,
                                px0 + ((i - 1) as f64) * step,
                                py0 + ph * (1.0 - t0),
                                px0 + (i as f64) * step,
                                py0 + ph * (1.0 - t1),
                                *accent,
                                2.0,
                                z + 2.0e-5,
                            );
                        }
                    }
                }
            }
            UiNodeKind::VectorCanvas { commands } => {
                let cx0 = rect.x as f64 + 1.0;
                let cy0 = rect.y as f64 + 1.0;
                let cx1 = (rect.x + rect.w) as f64 - 1.0;
                let cy1 = (rect.y + rect.h) as f64 - 1.0;
                if cx1 <= cx0 || cy1 <= cy0 {
                    continue;
                }
                for cmd in commands {
                    match cmd {
                        VectorDrawCmd::Line {
                            x0,
                            y0,
                            x1,
                            y1,
                            color,
                            width,
                        } => {
                            if let Some((ax, ay, bx, by)) = clip_segment_rect(
                                rect.x as f64 + *x0 as f64,
                                rect.y as f64 + *y0 as f64,
                                rect.x as f64 + *x1 as f64,
                                rect.y as f64 + *y1 as f64,
                                cx0,
                                cy0,
                                cx1,
                                cy1,
                            ) {
                                b.push_line(dom, ax, ay, bx, by, *color, *width, z + 2.0e-5);
                            }
                        }
                        VectorDrawCmd::Rect {
                            x,
                            y,
                            w,
                            h,
                            radius,
                            fill,
                            stroke,
                            stroke_width,
                        } => {
                            let rx0 = (rect.x as f64 + *x as f64).max(cx0);
                            let ry0 = (rect.y as f64 + *y as f64).max(cy0);
                            let rx1 = (rect.x as f64 + (*x + *w) as f64).min(cx1);
                            let ry1 = (rect.y as f64 + (*y + *h) as f64).min(cy1);
                            if rx1 > rx0 + 0.25 && ry1 > ry0 + 0.25 {
                                b.push_rect(
                                    dom,
                                    LayoutRect {
                                        x: rx0 as f32,
                                        y: ry0 as f32,
                                        w: (rx1 - rx0) as f32,
                                        h: (ry1 - ry0) as f32,
                                    },
                                    *radius,
                                    *fill,
                                    *stroke,
                                    *stroke_width,
                                    z + 2.0e-5,
                                );
                            }
                        }
                        VectorDrawCmd::Circle {
                            cx,
                            cy,
                            r,
                            fill,
                            stroke,
                            stroke_width,
                        } => {
                            let px = rect.x as f64 + *cx as f64;
                            let py = rect.y as f64 + *cy as f64;
                            let rad = (*r as f64).max(0.5);
                            if px + rad >= cx0 && px - rad <= cx1 && py + rad >= cy0 && py - rad <= cy1 {
                                let clamped_r = rad
                                    .min((px - cx0).max(0.5))
                                    .min((cx1 - px).max(0.5))
                                    .min((py - cy0).max(0.5))
                                    .min((cy1 - py).max(0.5));
                                if px >= cx0 && px <= cx1 && py >= cy0 && py <= cy1 {
                                    b.push_circle(
                                        dom,
                                        px,
                                        py,
                                        clamped_r,
                                        *fill,
                                        *stroke,
                                        *stroke_width,
                                        z + 2.0e-5,
                                    );
                                }
                            }
                        }
                        VectorDrawCmd::Polyline {
                            points,
                            color,
                            width,
                            closed,
                        } if points.len() >= 2 => {
                            for wpair in points.windows(2) {
                                if let Some((ax, ay, bx, by)) = clip_segment_rect(
                                    rect.x as f64 + wpair[0][0] as f64,
                                    rect.y as f64 + wpair[0][1] as f64,
                                    rect.x as f64 + wpair[1][0] as f64,
                                    rect.y as f64 + wpair[1][1] as f64,
                                    cx0,
                                    cy0,
                                    cx1,
                                    cy1,
                                ) {
                                    b.push_line(dom, ax, ay, bx, by, *color, *width, z + 2.0e-5);
                                }
                            }
                            if *closed {
                                let a = points[points.len() - 1];
                                let c = points[0];
                                if let Some((ax, ay, bx, by)) = clip_segment_rect(
                                    rect.x as f64 + a[0] as f64,
                                    rect.y as f64 + a[1] as f64,
                                    rect.x as f64 + c[0] as f64,
                                    rect.y as f64 + c[1] as f64,
                                    cx0,
                                    cy0,
                                    cx1,
                                    cy1,
                                ) {
                                    b.push_line(dom, ax, ay, bx, by, *color, *width, z + 2.0e-5);
                                }
                            }
                        }
                        VectorDrawCmd::CubicBezier {
                            p0,
                            p1,
                            p2,
                            p3,
                            color,
                            width,
                        } => {
                            let c0 = b.map_pt(
                                (rect.x as f64 + p0[0] as f64).clamp(cx0, cx1),
                                (rect.y as f64 + p0[1] as f64).clamp(cy0, cy1),
                                z + 2.0e-5,
                            );
                            let c1 = b.map_pt(
                                (rect.x as f64 + p1[0] as f64).clamp(cx0, cx1),
                                (rect.y as f64 + p1[1] as f64).clamp(cy0, cy1),
                                z + 2.0e-5,
                            );
                            let c2 = b.map_pt(
                                (rect.x as f64 + p2[0] as f64).clamp(cx0, cx1),
                                (rect.y as f64 + p2[1] as f64).clamp(cy0, cy1),
                                z + 2.0e-5,
                            );
                            let c3 = b.map_pt(
                                (rect.x as f64 + p3[0] as f64).clamp(cx0, cx1),
                                (rect.y as f64 + p3[1] as f64).clamp(cy0, cy1),
                                z + 2.0e-5,
                            );
                            b.push_cubic(dom, c0, c1, c2, c3, *color, *width);
                        }
                        VectorDrawCmd::Polygon {
                            points,
                            fill,
                            stroke,
                            stroke_width,
                        } if points.len() >= 3 => {
                            let abs_pts: Vec<[f64; 2]> = points
                                .iter()
                                .filter(|p| p[0].is_finite() && p[1].is_finite())
                                .map(|p| [rect.x as f64 + p[0] as f64, rect.y as f64 + p[1] as f64])
                                .collect();
                            let clipped = clip_polygon_rect(&abs_pts, cx0, cy0, cx1, cy1);
                            if clipped.len() >= 3 {
                                if fill.is_some() {
                                    if clipped.len() == 4 {
                                        b.push_quad_panel(
                                            dom,
                                            [clipped[0], clipped[1], clipped[2], clipped[3]],
                                            *fill,
                                            None,
                                            0.0,
                                            z + 1.8e-5,
                                        );
                                    } else {
                                        for i in 1..(clipped.len() - 1) {
                                            b.push_quad_panel(
                                                dom,
                                                [clipped[0], clipped[i], clipped[i + 1], clipped[i + 1]],
                                                *fill,
                                                None,
                                                0.0,
                                                z + 1.8e-5,
                                            );
                                        }
                                    }
                                }
                                if let Some(sc) = stroke {
                                    for i in 0..clipped.len() {
                                        let a = clipped[i];
                                        let c = clipped[(i + 1) % clipped.len()];
                                        b.push_line(
                                            dom,
                                            a[0],
                                            a[1],
                                            c[0],
                                            c[1],
                                            *sc,
                                            *stroke_width,
                                            z + 2.2e-5,
                                        );
                                    }
                                }
                            }
                        }
                        VectorDrawCmd::Text {
                            x,
                            y,
                            text,
                            font_size,
                            color,
                            align_center,
                        } if !text.is_empty() => {
                            // Pure-vector glyph bar underline/indicator in Tier-0 (`0 <text>` per DIR-01).
                            let est_w = (text.chars().count() as f64) * (*font_size as f64 * 0.52);
                            let px0 = rect.x as f64 + *x as f64
                                - if *align_center { est_w * 0.5 } else { 0.0 };
                            let py = rect.y as f64 + *y as f64 + *font_size as f64 * 0.55;
                            if let Some((ax, ay, bx, by)) =
                                clip_segment_rect(px0, py, px0 + est_w, py, cx0, cy0, cx1, cy1)
                            {
                                b.push_line(dom, ax, ay, bx, by, *color, 1.2, z + 2.4e-5);
                            }
                        }
                        _ => {}
                    }
                }
            }
            UiNodeKind::Checkbox { checked, .. } => {
                let bx = rect.x + rect.w.min(8.0);
                let by = rect.y + (rect.h - 18.0) * 0.5;
                b.push_rect(
                    dom,
                    LayoutRect { x: bx, y: by, w: 18.0, h: 18.0 },
                    4.0,
                    Some(if *checked { [58, 134, 255, 255] } else { [28, 36, 52, 255] }),
                    Some([112, 136, 178, 255]),
                    1.5,
                    z + 1.0e-5,
                );
                if *checked {
                    b.push_line(dom, bx as f64 + 4.0, by as f64 + 9.5, bx as f64 + 7.5, by as f64 + 13.0, [255, 255, 255, 255], 2.0, z + 2.0e-5);
                    b.push_line(dom, bx as f64 + 7.5, by as f64 + 13.0, bx as f64 + 14.0, by as f64 + 5.5, [255, 255, 255, 255], 2.0, z + 2.0e-5);
                } else if tree.indeterminate_checkboxes.contains(&nid) {
                    b.push_line(dom, bx as f64 + 4.5, by as f64 + 9.0, bx as f64 + 13.5, by as f64 + 9.0, [255, 255, 255, 255], 2.0, z + 2.0e-5);
                }
            }
            UiNodeKind::Switch { checked, .. } => {
                let sx = rect.x + 6.0;
                let sy = rect.y + (rect.h - 20.0) * 0.5;
                b.push_rect(
                    dom,
                    LayoutRect { x: sx, y: sy, w: 36.0, h: 20.0 },
                    10.0,
                    Some(if *checked { [44, 184, 132, 255] } else { [54, 64, 86, 255] }),
                    None,
                    0.0,
                    z + 1.0e-5,
                );
                let kx = if *checked { sx as f64 + 26.0 } else { sx as f64 + 10.0 };
                b.push_circle(dom, kx, sy as f64 + 10.0, 7.5, Some([255, 255, 255, 255]), None, 0.0, z + 2.0e-5);
            }
            UiNodeKind::RadioGroup { options, selected, horizontal, .. } => {
                let n = options.len().max(1);
                for i in 0..n {
                    let (cx, cy) = if *horizontal {
                        (rect.x as f64 + (i as f64) * (rect.w as f64 / n as f64) + 12.0, rect.y as f64 + rect.h as f64 * 0.5)
                    } else {
                        (rect.x as f64 + 14.0, rect.y as f64 + (i as f64 + 0.5) * (rect.h as f64 / n as f64))
                    };
                    b.push_circle(dom, cx, cy, 7.5, None, Some([116, 134, 168, 255]), 1.6, z + 1.0e-5);
                    if i == *selected {
                        b.push_circle(dom, cx, cy, 3.8, Some([76, 152, 255, 255]), None, 0.0, z + 2.0e-5);
                    }
                }
            }
            UiNodeKind::ColorPicker { l, c, h_deg, alpha, .. } => {
                let swatch_col = crate::scene::oklch_to_srgb_u8(OklchColor::new(*l, *c, h_deg.to_radians(), *alpha));
                b.push_rect(
                    dom,
                    LayoutRect { x: rect.x + 10.0, y: rect.y + 8.0, w: 26.0, h: 26.0 },
                    6.0,
                    Some(swatch_col),
                    Some([160, 178, 212, 220]),
                    1.0,
                    z + 1.0e-5,
                );
                for by in [rect.y + 48.0, rect.y + 72.0, rect.y + 96.0] {
                    b.push_line(
                        dom,
                        rect.x as f64 + 12.0,
                        by as f64,
                        (rect.x + rect.w - 12.0).max(rect.x + 24.0) as f64,
                        by as f64,
                        [112, 152, 220, 255],
                        4.0,
                        z + 2.0e-5,
                    );
                }
            }
            UiNodeKind::Tabs { tabs, active } if !tabs.is_empty() => {
                let seg = rect.w / (tabs.len() as f32);
                let ax = rect.x + (*active.min(&(tabs.len() - 1)) as f32) * seg;
                b.push_rect(
                    dom,
                    LayoutRect { x: ax + 4.0, y: rect.y + rect.h - 3.0, w: (seg - 8.0).max(4.0), h: 3.0 },
                    1.0,
                    Some([86, 162, 255, 255]),
                    None,
                    0.0,
                    z + 2.0e-5,
                );
            }
            UiNodeKind::Table { rows, row_height, .. } => {
                b.push_line(dom, rect.x as f64, rect.y as f64 + 32.0, (rect.x + rect.w) as f64, rect.y as f64 + 32.0, [86, 108, 148, 255], 1.2, z + 1.0e-5);
                let rh = row_height.max(18.0);
                let vis = (((rect.h - 32.0).max(0.0) / rh).ceil() as usize).min(rows.len()).min(12);
                for i in 1..=vis {
                    let y = rect.y as f64 + 32.0 + (i as f64) * rh as f64;
                    if y < (rect.y + rect.h) as f64 {
                        b.push_line(dom, rect.x as f64 + 4.0, y, (rect.x + rect.w - 4.0) as f64, y, [56, 68, 92, 180], 0.8, z + 1.5e-5);
                    }
                }
            }
            UiNodeKind::NumberInput { .. } | UiNodeKind::Select { .. } | UiNodeKind::Combobox { .. } | UiNodeKind::Accordion { .. } => {
                b.push_line(
                    dom,
                    (rect.x + rect.w - 22.0) as f64,
                    (rect.y + rect.h * 0.45) as f64,
                    (rect.x + rect.w - 14.0) as f64,
                    (rect.y + rect.h * 0.62) as f64,
                    [192, 210, 240, 255],
                    1.6,
                    z + 2.0e-5,
                );
            }
            UiNodeKind::Spinner { .. } => {
                b.push_circle(dom, rect.x as f64 + 14.0, rect.y as f64 + rect.h as f64 * 0.5, 8.5, None, Some([92, 180, 255, 255]), 2.2, z + 2.0e-5);
            }
            UiNodeKind::SplitPane { horizontal, ratio, .. } => {
                let f = ratio.clamp(0.1, 0.9);
                if *horizontal {
                    let sx = (rect.x + rect.w * f) as f64;
                    b.push_line(dom, sx, rect.y as f64 + 6.0, sx, (rect.y + rect.h - 6.0) as f64, [86, 114, 168, 220], 2.0, z + 2.0e-5);
                } else {
                    let sy = (rect.y + rect.h * f) as f64;
                    b.push_line(dom, rect.x as f64 + 6.0, sy, (rect.x + rect.w - 6.0) as f64, sy, [86, 114, 168, 220], 2.0, z + 2.0e-5);
                }
            }
            UiNodeKind::Slider { value, min, max, .. } => {
                let t = if *max > *min {
                    ((*value - *min) / (*max - *min)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let tx0 = rect.x as f64 + 10.0;
                let tx1 = (rect.x + rect.w - 10.0).max(rect.x + 20.0) as f64;
                let ty = (rect.y + rect.h - 9.0) as f64;
                b.push_line(dom, tx0, ty, tx1, ty, [60, 74, 98, 255], 4.0, z + 1.0e-5);
                let kx = tx0 + (tx1 - tx0) * t;
                b.push_line(dom, tx0, ty, kx, ty, [56, 189, 248, 255], 4.0, z + 2.0e-5);
                b.push_circle(dom, kx, ty, 6.5, Some([245, 248, 255, 255]), None, 0.0, z + 3.0e-5);
            }
            UiNodeKind::SlideToConfirm {
                progress,
                confirmed,
                ..
            } => {
                let p = if *confirmed {
                    1.0
                } else if progress.is_finite() {
                    progress.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let thumb_d = (rect.h - 8.0).clamp(36.0, rect.h.max(36.0));
                let span = (rect.w - thumb_d - 8.0).max(1.0);
                let tx = rect.x + 4.0 + span * p;
                let ty = rect.y + (rect.h - thumb_d) * 0.5;
                let fill_col = if *confirmed {
                    [44, 184, 132, 255]
                } else {
                    [58, 134, 255, 255]
                };
                if p > 0.01 {
                    b.push_rect(
                        dom,
                        LayoutRect {
                            x: rect.x + 2.0,
                            y: rect.y + 2.0,
                            w: ((tx - rect.x) + thumb_d * 0.5).clamp(thumb_d * 0.5, rect.w - 4.0),
                            h: (rect.h - 4.0).max(4.0),
                        },
                        (rect.h * 0.5).max(8.0),
                        Some(fill_col),
                        None,
                        0.0,
                        z + 1.0e-5,
                    );
                }
                b.push_rect(
                    dom,
                    LayoutRect {
                        x: tx,
                        y: ty,
                        w: thumb_d,
                        h: thumb_d,
                    },
                    thumb_d * 0.5,
                    Some([242, 246, 255, 255]),
                    Some(fill_col),
                    1.5,
                    z + 2.0e-5,
                );
            }
            UiNodeKind::Progress { value, max } => {
                let t = if *max > 0.0 {
                    (*value / *max).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                b.push_rect(
                    dom,
                    LayoutRect {
                        x: rect.x,
                        y: rect.y,
                        w: (rect.w as f64 * t) as f32,
                        h: rect.h,
                    },
                    node.paint.corner_radius,
                    Some([52, 199, 146, 255]),
                    None,
                    0.0,
                    z + 2.0e-5,
                );
            }
            _ => {}
        }
    }

    Tier0VectorScene {
        viewport_w: vw,
        viewport_h: vh,
        background: srgb_to_ok(tree.background),
        primitives: b.prims,
        lowered_nodes,
    }
}
