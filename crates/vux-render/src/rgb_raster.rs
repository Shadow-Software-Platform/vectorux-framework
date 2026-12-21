//! Backend 3 (Class 1B): Pure-Rust Software RGBA8 Analytical SDF & 3D Perspective Shaded
//! Rasterizer with Pure-Rust PNG Export (`VUX-SPEC-03` §3.5.2).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` and `#![forbid(unsafe_code)]`.
//! - ZERO OS/bitmap font dependencies — evaluates `vux-font` Mode 1 Minkowski SDF and
//!   Mode 2 Multi-Master closed quadratic Bézier SDF directly per pixel!
//! - ZERO hardware Z-buffer (`z_buffer_bytes == 0`): visibility resolved strictly via
//!   Tier 2 `RenderBsp3D` Back-to-Front Painter's order + linear-sRGB Porter-Duff `source-over`.
//! - Theorem 1.1 screen-space gradient-normalized anti-aliasing (`screen_gradient_aa`).
//! - Full support for `PaintStyle` (`Solid`, `LinearGradient`, `RadialGradient`, `Pattern` via
//!   deterministic `rem_euclid_f64`), `ExtrudedRoundedRect`, `ClosedContour2D`, `QuadPanel`,
//!   `Sphere`, `RoundedBox`, `Capsule`, `Torus`, `Superquadric`, `ColorSlice2D`, and all curves.

use alloc::vec;
use alloc::vec::Vec;

use vux_bsp::BspTraverseOrder;
use vux_font::{CompiledMode1Glyph, FontMode, stroke_radius_em};
#[cfg(feature = "font-mode2")]
use vux_font::CompiledMode2Glyph;
use vux_math::{
    Aabb3D, ContourSeg2D, DisplayClass, LinearRgba, OklchColor, PaintStyle, PrimitiveGeom,
    RenderPrimitive, Transform3D, Vec2, Vec3, VuxError, abs_f64, ceil_f64, flatten_cubic_f64,
    flatten_quad_f64, floor_f64, linear_srgb_to_srgb8, oklch_lc_slice_sdf,
    oklch_to_linear_srgb_clamped, pow_f64, regularized_normal, screen_gradient_aa, sdf_capsule_f64,
    sdf_extruded_rounded_rect_f64, sdf_normal, sdf_quad_bezier_2d_f64, sdf_rounded_box_f64,
    sdf_rounded_rect_2d_f64, sdf_sphere_f64, sdf_superquadric_f64, sdf_torus_f64, sqrt_f64,
    tan_f64, winding_line_2d_f64, winding_quad_bezier_2d_f64,
};

use crate::backend::{
    BackendId, CameraRig, DisplayBackend, RenderInput, RenderOutput, checked_subslice,
    collect_bsp_order, eval_paint_style, validate_render_input_finite,
};
use crate::png_encoder::encode_rgba8_png;

/// Transforms a local-space surface normal into world space via the exact inverse-transpose
/// `(inv_xf^T) * n_local`, preserving orthogonality under arbitrary non-uniform scales (`DEF-RT-12`).
#[inline]
fn transform_normal_inv_transpose(inv_xf: &Transform3D, n_local: Vec3) -> Vec3 {
    let m = &inv_xf.m;
    let nw = Vec3::new(
        m[0][0] * n_local.x + m[1][0] * n_local.y + m[2][0] * n_local.z,
        m[0][1] * n_local.x + m[1][1] * n_local.y + m[2][1] * n_local.z,
        m[0][2] * n_local.x + m[1][2] * n_local.y + m[2][2] * n_local.z,
    );
    nw.normalized_or(n_local)
}

#[inline]
const fn seg_aabb_2d(seg: ContourSeg2D) -> [f64; 4] {
    match seg {
        ContourSeg2D::Line { p0, p1 } => [
            p0.x.min(p1.x),
            p0.y.min(p1.y),
            p0.x.max(p1.x),
            p0.y.max(p1.y),
        ],
        ContourSeg2D::Quad { p0, p1, p2 } => [
            p0.x.min(p1.x).min(p2.x),
            p0.y.min(p1.y).min(p2.y),
            p0.x.max(p1.x).max(p2.x),
            p0.y.max(p1.y).max(p2.y),
        ],
        ContourSeg2D::Cubic { p0, p1, p2, p3 } => [
            p0.x.min(p1.x).min(p2.x).min(p3.x),
            p0.y.min(p1.y).min(p2.y).min(p3.y),
            p0.x.max(p1.x).max(p2.x).max(p3.x),
            p0.y.max(p1.y).max(p2.y).max(p3.y),
        ],
    }
}

#[derive(Clone, Copy)]
struct CachedPaint {
    paint: PaintStyle,
    solid: Option<LinearRgba>,
}

impl CachedPaint {
    #[inline]
    fn new(paint: PaintStyle) -> Result<Self, VuxError> {
        let solid = match paint {
            PaintStyle::Solid(col) => Some(oklch_to_linear_srgb_clamped(col)?),
            _ => None,
        };
        Ok(Self { paint, solid })
    }

    #[inline]
    fn evaluate(&self, uv: Vec2, input: &RenderInput<'_>) -> Result<LinearRgba, VuxError> {
        if let Some(c) = self.solid {
            Ok(c)
        } else {
            eval_paint_style(self.paint, uv, input.gradient_stops, input.pattern_prims)
        }
    }
}

#[derive(Clone, Copy)]
struct RaymarchBounds {
    expanded: Aabb3D,
    hit_eps: f64,
    miss_thresh: f64,
}

impl RaymarchBounds {
    #[inline]
    fn new_with_feather(aabb: Aabb3D, feather: f64) -> Self {
        let diag = (aabb.max - aabb.min).length().max(1.0e-6);
        let f = feather.max(0.0);
        let pad_scalar = diag * 0.05 + f;
        let pad = Vec3::new(pad_scalar, pad_scalar, pad_scalar);
        Self {
            expanded: Aabb3D {
                min: aabb.min - pad,
                max: aabb.max + pad,
            },
            hit_eps: (diag * 1.0e-4).clamp(1.0e-9, 1.0e-3),
            miss_thresh: diag * 0.08 + f,
        }
    }
}

/// Analytical Beer-Lambert / C1 smoothstep SDF edge feather coverage (`CONTRA-04`).
/// Bit-identical to `screen_gradient_aa(d, 1.0, delta_d)` when `feather <= 0.0`.
#[inline]
fn sdf_feather_aa(d: f64, delta_d: f64, feather: f64) -> f64 {
    if feather <= 0.0 {
        return screen_gradient_aa(d, 1.0, delta_d);
    }
    let eff_w = sqrt_f64(delta_d * delta_d + feather * feather).max(1.0e-9);
    let u = (0.5 - d / (2.0 * eff_w)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Analytical C1 smoothstep silhouette halo coverage for 3D raymarched SDF misses (`min_d > 0`).
/// Continuous (`1.0` at `min_d == 0`) with solid raymarch hits when `feather > 0.0`.
#[inline]
fn sdf_feather_halo_aa(min_d: f64, delta_d: f64, feather: f64) -> f64 {
    if feather <= 0.0 {
        return screen_gradient_aa(min_d, 1.0, delta_d);
    }
    let eff_w = sqrt_f64(delta_d * delta_d + feather * feather).max(1.0e-9);
    let u = (1.0 - min_d / eff_w).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

#[derive(Clone, Copy)]
enum DrawOp {
    Prim(usize),
    GlyphRun(usize),
}

struct ProjectedScreenSeg {
    sa: Vec2,
    sb: Vec2,
    wa: Vec3,
    wb: Vec3,
    sx0: usize,
    sy0: usize,
    sx1: usize,
    sy1: usize,
}

#[allow(clippy::large_enum_variant)]
enum PreparedPrimKind {
    Empty,
    CurveSegs {
        hw: f64,
        feather: f64,
        col: LinearRgba,
        clip_id: Option<u32>,
        segs: Vec<ProjectedScreenSeg>,
    },
    Boxed {
        x0: u32,
        y0: u32,
        x1: u32,
        y1: u32,
        inv_xf: Transform3D,
        lro_persp: Option<Vec3>,
        fill_paint: CachedPaint,
        stroke_paint: CachedPaint,
        extra: GeomExtra,
    },
}

enum GeomExtra {
    Sphere {
        center: Vec3,
        radius: f64,
    },
    RoundedBox {
        center: Vec3,
        half_extents: Vec3,
        radius: f64,
        rm: RaymarchBounds,
    },
    ExtrudedRoundedRect {
        center: Vec3,
        bx: f64,
        by: f64,
        half_depth_z: f64,
        rm: RaymarchBounds,
        is_thin: bool,
        clamped_r: f64,
        clamped_bevel: f64,
        stroke_hw: f64,
        world_n_flat: Vec3,
    },
    ClosedContour2D {
        seg_offset: usize,
        seg_len: usize,
        z_center: f64,
        fill_rule_evenodd: bool,
        c_min: Vec2,
        span_x: f64,
        span_y: f64,
        n_world: Vec3,
        seg_aabbs: Vec<[f64; 4]>,
    },
    QuadPanel {
        center: Vec3,
        u_axis: Vec3,
        v_axis: Vec3,
        n_local: Vec3,
        n_world: Vec3,
        w_panel: f64,
        h_panel: f64,
        bx: f64,
        by: f64,
        cr: f64,
    },
    Capsule {
        a: Vec3,
        b: Vec3,
        radius: f64,
        rm: RaymarchBounds,
    },
    Torus {
        center: Vec3,
        major_r: f64,
        minor_r: f64,
        axis: Vec3,
        u_ax: Vec3,
        v_ax: Vec3,
        rm: RaymarchBounds,
    },
    Superquadric {
        center: Vec3,
        semi_axes: Vec3,
        eps1: f64,
        eps2: f64,
        rm: RaymarchBounds,
    },
    ColorSlice2D {
        center: Vec3,
        half_extents: Vec2,
        hue_rad: f64,
    },
}

struct PreparedGlyph {
    compiled_idx: usize,
    pen_x: f64,
    pen_y: f64,
    pen_z: f64,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    r_em: f64,
    inv_s: f64,
    shear: f64,
    j_skip: Option<f64>,
}

struct PreparedGlyphRun {
    inv_run: Transform3D,
    lro_persp: Option<Vec3>,
    col: LinearRgba,
    use_mode2: bool,
    compiled_mode1: Vec<(u16, CompiledMode1Glyph)>,
    #[cfg(feature = "font-mode2")]
    compiled_mode2: Vec<(u32, CompiledMode2Glyph)>,
    glyphs: Vec<PreparedGlyph>,
}

#[inline]
const fn aabb_dist_sq_2d(p: Vec2, bb: [f64; 4]) -> f64 {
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

/// Evaluates `PaintStyle` at surface parameters `(uv)`.
#[inline]
fn eval_prim_ray(
    rig: &CameraRig,
    inv_xf: &Transform3D,
    lro_persp: Option<Vec3>,
    px_f: f64,
    py_f: f64,
) -> (Vec3, Vec3, Vec3) {
    let (ro_w, rd_w) = rig.ray_for_pixel(px_f, py_f);
    let lro = lro_persp.unwrap_or_else(|| inv_xf.transform_point(ro_w));
    let lrd = inv_xf.transform_vector(rd_w).normalized_or(rd_w);
    (rd_w, lro, lrd)
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn glyph_ray_to_em_t(
    rig: &CameraRig,
    inv_run: &Transform3D,
    lro_persp: Option<Vec3>,
    pen_x: f64,
    pen_y: f64,
    pen_z: f64,
    inv_s: f64,
    shear: f64,
    px_f: f64,
    py_f: f64,
) -> Option<(Vec2, f64)> {
    let (ro_w, rd_w) = rig.ray_for_pixel(px_f, py_f);
    let lro = lro_persp.unwrap_or_else(|| inv_run.transform_point(ro_w));
    let lrd = inv_run.transform_vector(rd_w).normalized_or(rd_w);
    if abs_f64(lrd.z) <= 1.0e-12 {
        return None;
    }
    let t = (pen_z - lro.z) / lrd.z;
    if t <= 0.0 {
        return None;
    }
    let p = lro + lrd * t;
    let ly = (p.y - pen_y) * inv_s;
    let lx = (p.x - pen_x - shear * (p.y - pen_y)) * inv_s;
    Some((Vec2::new(lx, ly), t))
}

/// Output container format for `RgbRasterBackend`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RgbOutputFormat {
    /// Deterministic RFC 2083 PNG binary stream (default).
    Png,
    /// Raw row-major RGBA8 bytes (`width * height * 4`).
    RawRgba8,
}

/// Class 1B Software RGBA8 Analytical SDF & 3D Shaded Rasterizer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RgbRasterBackend {
    pub format: RgbOutputFormat,
    /// Directional key light direction in world space (normalized internally).
    pub light_dir: Vec3,
    pub ambient: f64,
    pub specular_strength: f64,
    pub shininess: f64,
}

impl Default for RgbRasterBackend {
    #[inline]
    fn default() -> Self {
        Self::png()
    }
}

impl RgbRasterBackend {
    /// Standard Class 1B PNG rasterizer.
    #[inline]
    pub const fn png() -> Self {
        Self {
            format: RgbOutputFormat::Png,
            light_dir: Vec3::new(0.42, 0.68, 0.60),
            ambient: 0.34,
            specular_strength: 0.24,
            shininess: 24.0,
        }
    }

    /// Raw RGBA8 framebuffer rasterizer (skips PNG framing).
    #[inline]
    pub const fn raw_rgba8() -> Self {
        Self {
            format: RgbOutputFormat::RawRgba8,
            ..Self::png()
        }
    }

    /// Renders `input` directly into a raw row-major RGBA8 byte buffer (`width * height * 4`).
    pub fn render_rgba8(&self, input: &RenderInput<'_>) -> Result<(Vec<u8>, u32, u32, u8), VuxError> {
        validate_render_input_finite(input)?;
        let rig = CameraRig::from_camera(input.camera, input.viewport)?;
        let w = input.viewport.width as usize;
        let h = input.viewport.height as usize;
        let pixel_count = w.checked_mul(h).ok_or(VuxError::DomainOverflow)?;
        let bg = oklch_to_linear_srgb_clamped(input.background)?;

        // Linear sRGB framebuffer (0-byte hardware Z-buffer!).
        let mut fb: Vec<LinearRgba> = vec![bg; pixel_count];

        let light = self.light_dir.normalized_or(Vec3::new(0.0, 0.7, 0.7));
        let mut primitives_drawn = 0u32;
        let mut glyphs_drawn = 0u32;

        // Compute world-space centroid & camera depth for every glyph run once.
        let run_meta: Vec<(Vec3, f64, usize)> = input
            .glyph_runs
            .iter()
            .enumerate()
            .map(|(ridx, run)| {
                let start = run.start as usize;
                let end = start
                    .saturating_add(run.len as usize)
                    .min(input.positioned_glyphs.len());
                let sample_w = if start < end {
                    let mut sum = Vec3::ZERO;
                    let cnt = (end - start) as f64;
                    for g in &input.positioned_glyphs[start..end] {
                        sum = sum
                            + run
                                .transform
                                .transform_point(Vec3::new(g.pen_x, g.pen_y, g.pen_z));
                    }
                    Vec3::new(sum.x / cnt, sum.y / cnt, sum.z / cnt)
                } else {
                    run.transform.transform_point(Vec3::ZERO)
                };
                let depth_cam = (sample_w - rig.eye).dot(rig.forward);
                (sample_w, depth_cam, ridx)
            })
            .collect();

        // When a 3D Tier-2 BSP is provided, classify normal `dynamic_slabs` and glyph runs directly
        // into the BSP's coplanar and empty-child leaf slots, deduplicate straddling primitives in
        // BTF order (keeping only the LAST occurrence — matching `backend.rs:1433`), and emit
        // `is_top_layer` dynamic slabs strictly last in ascending `(layer_order, prim_index)` order!
        let (ops, max_depth) = if let Some(bsp) = input.bsp
            && !bsp.nodes.is_empty()
            && bsp.root != vux_bsp::INVALID_NODE_IDX
            && (bsp.root as usize) < bsp.nodes.len()
        {
            let node_count = bsp.nodes.len();
            let mut neg_leaf_runs: Vec<Vec<(f64, usize)>> = vec![Vec::new(); node_count];
            let mut pos_leaf_runs: Vec<Vec<(f64, usize)>> = vec![Vec::new(); node_count];
            let mut coplanar_runs: Vec<Vec<(f64, usize)>> = vec![Vec::new(); node_count];
            let mut neg_leaf_dyns: Vec<Vec<(f64, usize)>> = vec![Vec::new(); node_count];
            let mut pos_leaf_dyns: Vec<Vec<(f64, usize)>> = vec![Vec::new(); node_count];
            let mut coplanar_dyns: Vec<Vec<(f64, usize)>> = vec![Vec::new(); node_count];

            let mut top_dyn: Vec<(u32, usize, u32, vux_math::Aabb3)> = Vec::new();
            for d in input.dynamic_slabs {
                if !d.aabb.min.is_finite() || !d.aabb.max.is_finite() {
                    continue;
                }
                let pidx = d.prim_index as usize;
                if pidx >= input.primitives.len() {
                    continue;
                }
                if d.is_top_layer {
                    top_dyn.push((
                        d.layer_order,
                        pidx,
                        input.primitives[pidx].dom_node_id,
                        d.aabb,
                    ));
                    continue;
                }
                let center = d.aabb.center();
                let depth_cam = (center - rig.eye).dot(rig.forward);
                let mut desc_stack: Vec<(usize, vux_math::Aabb3, u8)> = Vec::with_capacity(16);
                desc_stack.push((bsp.root as usize, d.aabb, 0));
                let mut split_count = 0u8;
                while let Some((ni, cur_aabb, depth)) = desc_stack.pop() {
                    if ni >= node_count || (depth as usize) >= vux_bsp::MAX_RENDER_BSP_DEPTH {
                        continue;
                    }
                    let node = &bsp.nodes[ni];
                    let eps = 1.0e-6 * (1.0 + vux_math::abs_f64(node.plane.dist));
                    let corners = [
                        Vec3::new(cur_aabb.min.x, cur_aabb.min.y, cur_aabb.min.z),
                        Vec3::new(cur_aabb.max.x, cur_aabb.min.y, cur_aabb.min.z),
                        Vec3::new(cur_aabb.min.x, cur_aabb.max.y, cur_aabb.min.z),
                        Vec3::new(cur_aabb.max.x, cur_aabb.max.y, cur_aabb.min.z),
                        Vec3::new(cur_aabb.min.x, cur_aabb.min.y, cur_aabb.max.z),
                        Vec3::new(cur_aabb.max.x, cur_aabb.min.y, cur_aabb.max.z),
                        Vec3::new(cur_aabb.min.x, cur_aabb.max.y, cur_aabb.max.z),
                        Vec3::new(cur_aabb.max.x, cur_aabb.max.y, cur_aabb.max.z),
                    ];
                    let mut s_min = f64::INFINITY;
                    let mut s_max = f64::NEG_INFINITY;
                    for c in corners {
                        let sd = node.plane.signed_distance(c);
                        if sd < s_min {
                            s_min = sd;
                        }
                        if sd > s_max {
                            s_max = sd;
                        }
                    }
                    if s_max <= eps && s_min >= -eps {
                        coplanar_dyns[ni].push((depth_cam, pidx));
                    } else if s_max <= eps {
                        let next = node.neg_child;
                        if next != vux_bsp::INVALID_NODE_IDX && (next as usize) < node_count {
                            desc_stack.push((next as usize, cur_aabb, depth + 1));
                        } else {
                            neg_leaf_dyns[ni].push((depth_cam, pidx));
                        }
                    } else if s_min >= -eps {
                        let next = node.pos_child;
                        if next != vux_bsp::INVALID_NODE_IDX && (next as usize) < node_count {
                            desc_stack.push((next as usize, cur_aabb, depth + 1));
                        } else {
                            pos_leaf_dyns[ni].push((depth_cam, pidx));
                        }
                    } else if split_count < 4 {
                        // Clip straddling AABB to each half-space (matching `RenderBsp3D::traverse_two_level`)
                        // so subsequent center fallbacks at `split_count == 4` use the clipped cell center!
                        split_count += 1;
                        let (naabb, paabb) = Self::clip_aabb_by_plane(&cur_aabb, &node.plane, eps);
                        let n_next = node.neg_child;
                        if n_next != vux_bsp::INVALID_NODE_IDX && (n_next as usize) < node_count {
                            desc_stack.push((n_next as usize, naabb, depth + 1));
                        } else {
                            neg_leaf_dyns[ni].push((depth_cam, pidx));
                        }
                        let p_next = node.pos_child;
                        if p_next != vux_bsp::INVALID_NODE_IDX && (p_next as usize) < node_count {
                            desc_stack.push((p_next as usize, paabb, depth + 1));
                        } else {
                            pos_leaf_dyns[ni].push((depth_cam, pidx));
                        }
                    } else {
                        let sc = node.plane.signed_distance(cur_aabb.center());
                        if sc < 0.0 {
                            let next = node.neg_child;
                            if next != vux_bsp::INVALID_NODE_IDX && (next as usize) < node_count {
                                desc_stack.push((next as usize, cur_aabb, depth + 1));
                            } else {
                                neg_leaf_dyns[ni].push((depth_cam, pidx));
                            }
                        } else {
                            let next = node.pos_child;
                            if next != vux_bsp::INVALID_NODE_IDX && (next as usize) < node_count {
                                desc_stack.push((next as usize, cur_aabb, depth + 1));
                            } else {
                                pos_leaf_dyns[ni].push((depth_cam, pidx));
                            }
                        }
                    }
                }
            }
            top_dyn.sort_by_key(|&(lo, pidx, _, _)| (lo, pidx));

            // Partition top-layer glyph runs (dialog/popover labels) so they emit AFTER their
            // top-layer dialog slab instead of being overpainted by `top_dyn`!
            let mut top_runs: Vec<(u32, f64, usize)> = Vec::new();
            for &(sample_w, depth_cam, ridx) in &run_meta {
                let run_dom = input.glyph_runs[ridx].dom_node_id;
                // Match same-DOM dialog text to highest `layer_order` (card over backdrop scrim).
                // For spatial fallback (child elements with distinct `dom_node_id`), match strictly
                // by front-face Z proximity (`aabb.max.z`) picking minimum `|sample_w.z - aabb.max.z|`
                // (ties broken by highest `layer_order`) so stacked modals never bleed child text!
                let top_match = top_dyn
                    .iter()
                    .rev()
                    .find(|&&(_, _, dom_id, _)| run_dom != 0 && dom_id == run_dom)
                    .map(|&(lo, _, _, _)| lo)
                    .or_else(|| {
                        let mut best: Option<(f64, u32)> = None;
                        for &(lo, _, _, aabb) in &top_dyn {
                            if sample_w.x >= aabb.min.x - 1.0e-3
                                && sample_w.x <= aabb.max.x + 1.0e-3
                                && sample_w.y >= aabb.min.y - 1.0e-3
                                && sample_w.y <= aabb.max.y + 1.0e-3
                                && sample_w.z >= aabb.max.z - 1.0e-3
                                && sample_w.z <= aabb.max.z + 0.25
                            {
                                let dz = vux_math::abs_f64(sample_w.z - aabb.max.z);
                                let replace = match best {
                                    None => true,
                                    Some((best_dz, best_lo)) => {
                                        dz + 1.0e-6 < best_dz
                                            || (vux_math::abs_f64(dz - best_dz) <= 1.0e-6
                                                && lo >= best_lo)
                                    }
                                };
                                if replace {
                                    best = Some((dz, lo));
                                }
                            }
                        }
                        best.map(|(_, lo)| lo)
                    });
                if let Some(lo) = top_match {
                    top_runs.push((lo, depth_cam, ridx));
                    continue;
                }
                let mut cur = bsp.root as usize;
                let mut steps = 0usize;
                while cur < node_count && steps < node_count {
                    steps += 1;
                    let node = &bsp.nodes[cur];
                    let sd = node.plane.signed_distance(sample_w);
                    if vux_math::abs_f64(sd) <= 1.0e-5 {
                        coplanar_runs[cur].push((depth_cam, ridx));
                        break;
                    } else if sd < 0.0 {
                        let next = node.neg_child;
                        if next == vux_bsp::INVALID_NODE_IDX || (next as usize) >= node_count {
                            neg_leaf_runs[cur].push((depth_cam, ridx));
                            break;
                        }
                        cur = next as usize;
                    } else {
                        let next = node.pos_child;
                        if next == vux_bsp::INVALID_NODE_IDX || (next as usize) >= node_count {
                            pos_leaf_runs[cur].push((depth_cam, ridx));
                            break;
                        }
                        cur = next as usize;
                    }
                }
            }
            let sort_desc = |v: &mut Vec<(f64, usize)>| {
                v.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            };
            for v in &mut neg_leaf_runs {
                sort_desc(v);
            }
            for v in &mut pos_leaf_runs {
                sort_desc(v);
            }
            for v in &mut coplanar_runs {
                sort_desc(v);
            }
            for v in &mut neg_leaf_dyns {
                sort_desc(v);
            }
            for v in &mut pos_leaf_dyns {
                sort_desc(v);
            }
            for v in &mut coplanar_dyns {
                sort_desc(v);
            }

            // Iterative BTF BSP traversal collecting draw operations before BTF last-occurrence dedup
            enum BspStep {
                Visit(usize),
                Coplanar(usize),
                LeafSlot(usize, bool), // (node_idx, is_pos_side)
            }
            let mut raw_ops: Vec<DrawOp> = Vec::with_capacity(
                input.primitives.len().saturating_add(input.glyph_runs.len()).saturating_add(16),
            );
            let mut stack: Vec<BspStep> = Vec::with_capacity(node_count.min(64) * 3 + 4);
            let mut visited_nodes = vec![false; node_count];
            stack.push(BspStep::Visit(bsp.root as usize));

            while let Some(step) = stack.pop() {
                match step {
                    BspStep::Visit(ni) => {
                        if ni >= node_count || visited_nodes[ni] {
                            continue;
                        }
                        visited_nodes[ni] = true;
                        let node = &bsp.nodes[ni];
                        let eye_pos_side = node.plane.signed_distance(rig.eye) >= 0.0;
                        // BTF: far side first, then coplanar (prims then runs), then near side.
                        // Push in reverse order onto LIFO stack: near -> coplanar -> far.
                        let (far_child, far_is_pos, near_child, near_is_pos) = if eye_pos_side {
                            (node.neg_child, false, node.pos_child, true)
                        } else {
                            (node.pos_child, true, node.neg_child, false)
                        };
                        if near_child != vux_bsp::INVALID_NODE_IDX
                            && (near_child as usize) < node_count
                        {
                            stack.push(BspStep::Visit(near_child as usize));
                        } else {
                            stack.push(BspStep::LeafSlot(ni, near_is_pos));
                        }
                        stack.push(BspStep::Coplanar(ni));
                        if far_child != vux_bsp::INVALID_NODE_IDX
                            && (far_child as usize) < node_count
                        {
                            stack.push(BspStep::Visit(far_child as usize));
                        } else {
                            stack.push(BspStep::LeafSlot(ni, far_is_pos));
                        }
                    }
                    BspStep::Coplanar(ni) => {
                        let node = &bsp.nodes[ni];
                        let start = node.coplanar_start as usize;
                        let end = start
                            .saturating_add(node.coplanar_count as usize)
                            .min(bsp.coplanar_prim_refs.len());
                        for &raw_idx in &bsp.coplanar_prim_refs[start..end] {
                            let pidx = raw_idx as usize;
                            if pidx < input.primitives.len() {
                                raw_ops.push(DrawOp::Prim(pidx));
                            }
                        }
                        for &(_, pidx) in &coplanar_dyns[ni] {
                            raw_ops.push(DrawOp::Prim(pidx));
                        }
                        for &(_, ridx) in &coplanar_runs[ni] {
                            raw_ops.push(DrawOp::GlyphRun(ridx));
                        }
                    }
                    BspStep::LeafSlot(ni, is_pos) => {
                        let dyns = if is_pos {
                            &pos_leaf_dyns[ni]
                        } else {
                            &neg_leaf_dyns[ni]
                        };
                        let runs = if is_pos {
                            &pos_leaf_runs[ni]
                        } else {
                            &neg_leaf_runs[ni]
                        };
                        let mut di = 0usize;
                        let mut ri = 0usize;
                        while di < dyns.len() || ri < runs.len() {
                            let emit_run = match (dyns.get(di), runs.get(ri)) {
                                (Some(&(dd, _)), Some(&(rd, _))) => rd > dd + 1.0e-6,
                                (None, Some(_)) => true,
                                _ => false,
                            };
                            if emit_run {
                                raw_ops.push(DrawOp::GlyphRun(runs[ri].1));
                                ri += 1;
                            } else {
                                raw_ops.push(DrawOp::Prim(dyns[di].1));
                                di += 1;
                            }
                        }
                    }
                }
            }
            top_runs.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| b.1.total_cmp(&a.1))
                    .then_with(|| a.2.cmp(&b.2))
            });
            // Emit top-layer slabs & their associated top-layer glyph runs interleaved by `layer_order`
            let mut td_i = 0usize;
            let mut tr_i = 0usize;
            while td_i < top_dyn.len() || tr_i < top_runs.len() {
                let next_lo = match (top_dyn.get(td_i), top_runs.get(tr_i)) {
                    (Some(d), Some(r)) => d.0.min(r.0),
                    (Some(d), None) => d.0,
                    (None, Some(r)) => r.0,
                    (None, None) => break,
                };
                while td_i < top_dyn.len() && top_dyn[td_i].0 == next_lo {
                    raw_ops.push(DrawOp::Prim(top_dyn[td_i].1));
                    td_i += 1;
                }
                while tr_i < top_runs.len() && top_runs[tr_i].0 == next_lo {
                    raw_ops.push(DrawOp::GlyphRun(top_runs[tr_i].2));
                    tr_i += 1;
                }
            }

            // BTF last-occurrence deduplication (prevents double Porter-Duff alpha blending & inflated counts!)
            let mut seen_prim = vec![false; input.primitives.len()];
            let mut seen_run = vec![false; input.glyph_runs.len()];
            let mut dedup_rev: Vec<DrawOp> = Vec::with_capacity(raw_ops.len());
            for &op in raw_ops.iter().rev() {
                match op {
                    DrawOp::Prim(pidx) => {
                        if pidx < seen_prim.len() && !seen_prim[pidx] {
                            seen_prim[pidx] = true;
                            dedup_rev.push(op);
                        }
                    }
                    DrawOp::GlyphRun(ridx) => {
                        if ridx < seen_run.len() && !seen_run[ridx] {
                            seen_run[ridx] = true;
                            dedup_rev.push(op);
                        }
                    }
                }
            }
            dedup_rev.reverse();
            (dedup_rev, bsp.max_depth)
        } else {
            let (order, md) = collect_bsp_order(input, BspTraverseOrder::BackToFront);
            let mut sorted_runs: Vec<(f64, usize)> =
                run_meta.iter().map(|&(_, d, ridx)| (d, ridx)).collect();
            sorted_runs.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

            let mut ops: Vec<DrawOp> =
                Vec::with_capacity(order.len().saturating_add(sorted_runs.len()));
            let mut run_cursor = 0usize;
            for prim_idx in order {
                let prim = &input.primitives[prim_idx];
                let prim_depth_cam =
                    (prim.transform.transform_point(prim.aabb.center()) - rig.eye).dot(rig.forward);
                while run_cursor < sorted_runs.len()
                    && sorted_runs[run_cursor].0 > prim_depth_cam + 1.0e-6
                {
                    let ridx = sorted_runs[run_cursor].1;
                    ops.push(DrawOp::GlyphRun(ridx));
                    run_cursor += 1;
                }
                ops.push(DrawOp::Prim(prim_idx));
            }
            while run_cursor < sorted_runs.len() {
                let ridx = sorted_runs[run_cursor].1;
                ops.push(DrawOp::GlyphRun(ridx));
                run_cursor += 1;
            }
            (ops, md)
        };

        // Precompute per-primitive / per-glyph-run transforms, solid paints, segment AABBs & bounds once per frame
        let mut prepared_prims: Vec<Option<PreparedPrimKind>> =
            (0..input.primitives.len()).map(|_| None).collect();
        let mut prepared_runs: Vec<Option<PreparedGlyphRun>> =
            (0..input.glyph_runs.len()).map(|_| None).collect();

        for &op in &ops {
            match op {
                DrawOp::Prim(pidx) => {
                    primitives_drawn = primitives_drawn.saturating_add(1);
                    if prepared_prims[pidx].is_none() {
                        prepared_prims[pidx] = Some(Self::prepare_primitive(
                            w,
                            h,
                            &rig,
                            &input.primitives[pidx],
                            input,
                        )?);
                    }
                }
                DrawOp::GlyphRun(ridx) => {
                    if prepared_runs[ridx].is_none() {
                        prepared_runs[ridx] = Some(Self::prepare_glyph_run(
                            &rig,
                            input,
                            &input.glyph_runs[ridx],
                        )?);
                    }
                    if let Some(ref pr) = prepared_runs[ridx] {
                        glyphs_drawn = glyphs_drawn.saturating_add(pr.glyphs.len() as u32);
                    }
                }
            }
        }

        #[cfg(feature = "std")]
        {
            let workers = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .clamp(1, 12);
            if workers > 1 && pixel_count >= 16_384 && h >= 16 {
                let queue = std::sync::Mutex::new(fb.chunks_mut(4 * w).enumerate());
                std::thread::scope(|scope| -> Result<(), VuxError> {
                    let mut handles = Vec::with_capacity(workers);
                    for _ in 0..workers {
                        let q_ref = &queue;
                        let ops_ref = &ops;
                        let pp_ref = &prepared_prims;
                        let pr_ref = &prepared_runs;
                        let rig_ref = &rig;
                        handles.push(scope.spawn(move || -> Result<(), VuxError> {
                            loop {
                                let next_strip = {
                                    let mut guard = q_ref.lock().map_err(|_| VuxError::ParseFailure)?;
                                    guard.next()
                                };
                                let Some((strip_idx, chunk)) = next_strip else {
                                    break;
                                };
                                let rows_in_band = chunk.len() / w;
                                let by0 = (strip_idx * 4) as i32;
                                let by1 = by0 + (rows_in_band as i32) - 1;
                                self.rasterize_band(
                                    chunk,
                                    w,
                                    by0,
                                    by1,
                                    rig_ref,
                                    input,
                                    light,
                                    ops_ref,
                                    pp_ref,
                                    pr_ref,
                                )?;
                            }
                            Ok(())
                        }));
                    }
                    for handle in handles {
                        match handle.join() {
                            Ok(res) => res?,
                            Err(_) => return Err(VuxError::ParseFailure),
                        }
                    }
                    Ok(())
                })?;
            } else {
                self.rasterize_band(
                    &mut fb,
                    w,
                    0,
                    (h as i32) - 1,
                    &rig,
                    input,
                    light,
                    &ops,
                    &prepared_prims,
                    &prepared_runs,
                )?;
            }
        }

        #[cfg(not(feature = "std"))]
        {
            self.rasterize_band(
                &mut fb,
                w,
                0,
                (h as i32) - 1,
                &rig,
                input,
                light,
                &ops,
                &prepared_prims,
                &prepared_runs,
            )?;
        }

        let byte_len = pixel_count.checked_mul(4).ok_or(VuxError::DomainOverflow)?;
        let mut rgba = Vec::with_capacity(byte_len);
        for px in fb {
            let s = linear_srgb_to_srgb8(px);
            rgba.push(s.r);
            rgba.push(s.g);
            rgba.push(s.b);
            rgba.push(s.a);
        }
        Ok((rgba, primitives_drawn, glyphs_drawn, max_depth))
    }

    /// Clips an AABB cleanly against a splitting plane into `(neg_aabb, pos_aabb)` using the 8 corners
    /// and 12 edge-plane intersection points so straddling dynamic slabs retain exact cell bounds.
    fn clip_aabb_by_plane(
        aabb: &vux_math::Aabb3,
        plane: &vux_math::Plane3D,
        eps: f64,
    ) -> (vux_math::Aabb3, vux_math::Aabb3) {
        let c = [
            Vec3::new(aabb.min.x, aabb.min.y, aabb.min.z),
            Vec3::new(aabb.max.x, aabb.min.y, aabb.min.z),
            Vec3::new(aabb.min.x, aabb.max.y, aabb.min.z),
            Vec3::new(aabb.max.x, aabb.max.y, aabb.min.z),
            Vec3::new(aabb.min.x, aabb.min.y, aabb.max.z),
            Vec3::new(aabb.max.x, aabb.min.y, aabb.max.z),
            Vec3::new(aabb.min.x, aabb.max.y, aabb.max.z),
            Vec3::new(aabb.max.x, aabb.max.y, aabb.max.z),
        ];
        let sd = [
            plane.signed_distance(c[0]),
            plane.signed_distance(c[1]),
            plane.signed_distance(c[2]),
            plane.signed_distance(c[3]),
            plane.signed_distance(c[4]),
            plane.signed_distance(c[5]),
            plane.signed_distance(c[6]),
            plane.signed_distance(c[7]),
        ];
        const EDGES: [(usize, usize); 12] = [
            (0, 1), (2, 3), (4, 5), (6, 7),
            (0, 2), (1, 3), (4, 6), (5, 7),
            (0, 4), (1, 5), (2, 6), (3, 7),
        ];
        let mut n_min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut n_max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut p_min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut p_max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut has_n = false;
        let mut has_p = false;
        for i in 0..8 {
            if sd[i] <= eps {
                n_min = n_min.min(c[i]);
                n_max = n_max.max(c[i]);
                has_n = true;
            }
            if sd[i] >= -eps {
                p_min = p_min.min(c[i]);
                p_max = p_max.max(c[i]);
                has_p = true;
            }
        }
        for (u, v) in EDGES {
            let su = sd[u];
            let sv = sd[v];
            if (su < -eps && sv > eps) || (su > eps && sv < -eps) {
                let denom = su - sv;
                if vux_math::abs_f64(denom) > 1.0e-15 {
                    let t = (su / denom).clamp(0.0, 1.0);
                    let pt = c[u] + (c[v] - c[u]) * t;
                    n_min = n_min.min(pt);
                    n_max = n_max.max(pt);
                    p_min = p_min.min(pt);
                    p_max = p_max.max(pt);
                    has_n = true;
                    has_p = true;
                }
            }
        }
        let naabb = if has_n {
            vux_math::Aabb3::new(n_min, n_max).unwrap_or(*aabb)
        } else {
            *aabb
        };
        let paabb = if has_p {
            vux_math::Aabb3::new(p_min, p_max).unwrap_or(*aabb)
        } else {
            *aabb
        };
        (naabb, paabb)
    }

    /// Applies Lambert diffuse + Blinn-Phong specular lighting to a base linear sRGB color.
    #[inline]
    fn shade_phong(&self, base: LinearRgba, normal: Vec3, view_dir: Vec3, light: Vec3) -> LinearRgba {
        let n = if normal.dot(view_dir) < 0.0 {
            -normal
        } else {
            normal
        };
        let ndotl = n.dot(light).max(0.0);
        let half_v = (light + view_dir).normalized_or(n);
        let spec = pow_f64(n.dot(half_v).max(0.0), self.shininess) * self.specular_strength;
        let diff = self.ambient + (1.0 - self.ambient) * ndotl;
        LinearRgba::new(
            (base.r * diff + spec).clamp(0.0, 1.0),
            (base.g * diff + spec).clamp(0.0, 1.0),
            (base.b * diff + spec).clamp(0.0, 1.0),
            base.a.clamp(0.0, 1.0),
        )
    }

    /// Soft directional shading for flat 2D UI panels preserving WCAG perceptual luminance.
    #[inline]
    fn shade_panel(&self, base: LinearRgba, normal: Vec3, view_dir: Vec3, light: Vec3) -> LinearRgba {
        let n = if normal.dot(view_dir) < 0.0 {
            -normal
        } else {
            normal
        };
        let ndotl = n.dot(light).max(0.0);
        let factor = 0.80 + 0.20 * ndotl;
        LinearRgba::new(
            (base.r * factor).clamp(0.0, 1.0),
            (base.g * factor).clamp(0.0, 1.0),
            (base.b * factor).clamp(0.0, 1.0),
            base.a.clamp(0.0, 1.0),
        )
    }

    fn prepare_curve_segments(
        w: usize,
        h: usize,
        rig: &CameraRig,
        prim: &RenderPrimitive,
        local_pts: &[Vec3],
        input: &RenderInput<'_>,
    ) -> Result<PreparedPrimKind, VuxError> {
        if local_pts.len() < 2 {
            return Ok(PreparedPrimKind::Empty);
        }
        let paint = match prim.material.stroke {
            PaintStyle::Solid(c) if c.a <= 0.0 => prim.material.fill,
            other => other,
        };
        let col = eval_paint_style(
            paint,
            Vec2::new(0.5, 0.5),
            input.gradient_stops,
            input.pattern_prims,
        )?;
        let hw = (prim.material.stroke_width * 0.5).max(0.75);
        let feather = prim.material.sdf_feather.max(0.0);
        let pad = ceil_f64(hw + feather + 1.5) as i32;
        let wm = (w as i32) - 1;
        let hm = (h as i32) - 1;
        let mut segs = Vec::with_capacity(local_pts.len().saturating_sub(1));
        for pair in local_pts.windows(2) {
            let wa = prim.transform.transform_point(pair[0]);
            let wb = prim.transform.transform_point(pair[1]);
            if let Some((sa, sb)) = rig.clip_and_project_segment(wa, wb) {
                let x0 = (floor_f64(sa.x.min(sb.x)) as i32).saturating_sub(pad);
                let y0 = (floor_f64(sa.y.min(sb.y)) as i32).saturating_sub(pad);
                let x1 = (ceil_f64(sa.x.max(sb.x)) as i32).saturating_add(pad);
                let y1 = (ceil_f64(sa.y.max(sb.y)) as i32).saturating_add(pad);
                if x1 >= 0 && y1 >= 0 && x0 <= wm && y0 <= hm {
                    segs.push(ProjectedScreenSeg {
                        sa,
                        sb,
                        wa,
                        wb,
                        sx0: x0.clamp(0, wm) as usize,
                        sy0: y0.clamp(0, hm) as usize,
                        sx1: x1.clamp(0, wm) as usize,
                        sy1: y1.clamp(0, hm) as usize,
                    });
                }
            }
        }
        if segs.is_empty() {
            Ok(PreparedPrimKind::Empty)
        } else {
            Ok(PreparedPrimKind::CurveSegs {
                hw,
                feather,
                col,
                clip_id: prim.material.clip_id,
                segs,
            })
        }
    }

    fn prepare_primitive(
        w: usize,
        h: usize,
        rig: &CameraRig,
        prim: &RenderPrimitive,
        input: &RenderInput<'_>,
    ) -> Result<PreparedPrimKind, VuxError> {
        let inv_xf = prim.transform.try_inverse()?;
        let lro_persp = if rig.orthographic {
            None
        } else {
            Some(inv_xf.transform_point(rig.eye))
        };
        let feather = prim.material.sdf_feather.max(0.0);
        let feather_vec = Vec3::new(feather, feather, feather);
        match prim.geom {
            PrimitiveGeom::Line(line) => {
                let p0 = prim.transform.transform_point(line.p0);
                let p1 = prim.transform.transform_point(line.p1);
                if let Some((sa, sb)) = rig.clip_and_project_segment(p0, p1) {
                    let paint = match prim.material.stroke {
                        PaintStyle::Solid(c) if c.a <= 0.0 => prim.material.fill,
                        other => other,
                    };
                    let stroke_col = eval_paint_style(
                        paint,
                        Vec2::new(0.5, 0.5),
                        input.gradient_stops,
                        input.pattern_prims,
                    )?;
                    let hw = (prim.material.stroke_width * 0.5).max(0.75);
                    let pad = ceil_f64(hw + feather + 1.5) as i32;
                    let wm = (w as i32) - 1;
                    let hm = (h as i32) - 1;
                    let x0 = (floor_f64(sa.x.min(sb.x)) as i32).saturating_sub(pad);
                    let y0 = (floor_f64(sa.y.min(sb.y)) as i32).saturating_sub(pad);
                    let x1 = (ceil_f64(sa.x.max(sb.x)) as i32).saturating_add(pad);
                    let y1 = (ceil_f64(sa.y.max(sb.y)) as i32).saturating_add(pad);
                    if x1 >= 0 && y1 >= 0 && x0 <= wm && y0 <= hm {
                        return Ok(PreparedPrimKind::CurveSegs {
                            hw,
                            feather,
                            col: stroke_col,
                            clip_id: prim.material.clip_id,
                            segs: vec![ProjectedScreenSeg {
                                sa,
                                sb,
                                wa: p0,
                                wb: p1,
                                sx0: x0.clamp(0, wm) as usize,
                                sy0: y0.clamp(0, hm) as usize,
                                sx1: x1.clamp(0, wm) as usize,
                                sy1: y1.clamp(0, hm) as usize,
                            }],
                        });
                    }
                }
                Ok(PreparedPrimKind::Empty)
            }
            PrimitiveGeom::QuadBezier(q) => {
                let mut pts = Vec::with_capacity(32);
                let _ = flatten_quad_f64(&q, 0.005, |a, b| {
                    if pts.is_empty() {
                        pts.push(a);
                    }
                    pts.push(b);
                })?;
                Self::prepare_curve_segments(w, h, rig, prim, &pts, input)
            }
            PrimitiveGeom::CubicBezier(c) => {
                let mut pts = Vec::with_capacity(64);
                let _ = flatten_cubic_f64(&c, 0.005, |a, b| {
                    if pts.is_empty() {
                        pts.push(a);
                    }
                    pts.push(b);
                })?;
                Self::prepare_curve_segments(w, h, rig, prim, &pts, input)
            }
            PrimitiveGeom::RationalArc(arc) => {
                let steps = 24usize;
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let t = (i as f64) / (steps as f64);
                    pts.push(arc.evaluate(t)?);
                }
                Self::prepare_curve_segments(w, h, rig, prim, &pts, input)
            }
            PrimitiveGeom::Superellipse(se) => {
                let steps = 48usize;
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let t = (i as f64) / (steps as f64);
                    pts.push(se.eval_bounded(t)?);
                }
                Self::prepare_curve_segments(w, h, rig, prim, &pts, input)
            }
            PrimitiveGeom::Sphere { center, radius } => {
                if radius <= 0.0 {
                    return Err(VuxError::InvalidDimension);
                }
                let r_ext = radius + feather;
                let local_min = Vec3::new(center.x - r_ext, center.y - r_ext, center.z - r_ext);
                let local_max = Vec3::new(center.x + r_ext, center.y + r_ext, center.z + r_ext);
                let Some((x0, y0, x1, y1)) =
                    rig.project_aabb_screen_bounds(local_min, local_max, &prim.transform, 2)
                else {
                    return Ok(PreparedPrimKind::Empty);
                };
                Ok(PreparedPrimKind::Boxed {
                    x0,
                    y0,
                    x1,
                    y1,
                    inv_xf,
                    lro_persp,
                    fill_paint: CachedPaint::new(prim.material.fill)?,
                    stroke_paint: CachedPaint::new(prim.material.stroke)?,
                    extra: GeomExtra::Sphere { center, radius },
                })
            }
            PrimitiveGeom::RoundedBox {
                center,
                half_extents,
                radius,
            } => {
                let local_aabb = Aabb3D::new(center - half_extents, center + half_extents)?;
                let Some((x0, y0, x1, y1)) = rig.project_aabb_screen_bounds(
                    local_aabb.min - feather_vec,
                    local_aabb.max + feather_vec,
                    &prim.transform,
                    2,
                ) else {
                    return Ok(PreparedPrimKind::Empty);
                };
                Ok(PreparedPrimKind::Boxed {
                    x0,
                    y0,
                    x1,
                    y1,
                    inv_xf,
                    lro_persp,
                    fill_paint: CachedPaint::new(prim.material.fill)?,
                    stroke_paint: CachedPaint::new(prim.material.stroke)?,
                    extra: GeomExtra::RoundedBox {
                        center,
                        half_extents,
                        radius,
                        rm: RaymarchBounds::new_with_feather(local_aabb, feather),
                    },
                })
            }
            PrimitiveGeom::ExtrudedRoundedRect {
                center,
                half_extents_xy,
                corner_radius,
                half_depth_z,
                bevel_radius,
            } => {
                let bx = half_extents_xy[0];
                let by = half_extents_xy[1];
                let pad_z = half_depth_z.max(0.0);
                let local_aabb = Aabb3D::new(
                    Vec3::new(center.x - bx, center.y - by, center.z - pad_z),
                    Vec3::new(center.x + bx, center.y + by, center.z + pad_z),
                )?;
                let pad_px = (ceil_f64(prim.material.stroke_width) as i32).max(2);
                let Some((x0, y0, x1, y1)) = rig.project_aabb_screen_bounds(
                    local_aabb.min - feather_vec,
                    local_aabb.max + feather_vec,
                    &prim.transform,
                    pad_px,
                ) else {
                    return Ok(PreparedPrimKind::Empty);
                };
                let is_thin = half_depth_z <= 1.0e-4;
                let clamped_r = corner_radius.clamp(0.0, bx.min(by).max(0.0));
                let clamped_bevel = bevel_radius.clamp(0.0, half_depth_z.min(clamped_r).max(0.0));
                let stroke_hw = prim.material.stroke_width * 0.5;
                let world_n_flat = transform_normal_inv_transpose(&inv_xf, Vec3::Z);
                Ok(PreparedPrimKind::Boxed {
                    x0,
                    y0,
                    x1,
                    y1,
                    inv_xf,
                    lro_persp,
                    fill_paint: CachedPaint::new(prim.material.fill)?,
                    stroke_paint: CachedPaint::new(prim.material.stroke)?,
                    extra: GeomExtra::ExtrudedRoundedRect {
                        center,
                        bx,
                        by,
                        half_depth_z,
                        rm: RaymarchBounds::new_with_feather(local_aabb, feather),
                        is_thin,
                        clamped_r,
                        clamped_bevel,
                        stroke_hw,
                        world_n_flat,
                    },
                })
            }
            PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                z_center,
                half_depth_z,
                fill_rule_evenodd,
            } => {
                let seg_off = seg_offset as usize;
                let seg_cnt = seg_len as usize;
                let segs = checked_subslice(input.contour_segs, seg_off, seg_cnt)?;
                if segs.is_empty() {
                    return Ok(PreparedPrimKind::Empty);
                }
                let (c_min, c_max) = contour_bounds_2d(segs);
                let hz = half_depth_z.max(0.0);
                let Some((x0, y0, x1, y1)) = rig.project_aabb_screen_bounds(
                    Vec3::new(c_min.x - feather, c_min.y - feather, z_center - hz - feather),
                    Vec3::new(c_max.x + feather, c_max.y + feather, z_center + hz + feather),
                    &prim.transform,
                    2,
                ) else {
                    return Ok(PreparedPrimKind::Empty);
                };
                let span_x = (c_max.x - c_min.x).max(1.0e-6);
                let span_y = (c_max.y - c_min.y).max(1.0e-6);
                let n_world = transform_normal_inv_transpose(&inv_xf, Vec3::Z);
                let seg_aabbs = segs.iter().map(|&s| seg_aabb_2d(s)).collect();
                Ok(PreparedPrimKind::Boxed {
                    x0,
                    y0,
                    x1,
                    y1,
                    inv_xf,
                    lro_persp,
                    fill_paint: CachedPaint::new(prim.material.fill)?,
                    stroke_paint: CachedPaint::new(prim.material.stroke)?,
                    extra: GeomExtra::ClosedContour2D {
                        seg_offset: seg_off,
                        seg_len: seg_cnt,
                        z_center,
                        fill_rule_evenodd,
                        c_min,
                        span_x,
                        span_y,
                        n_world,
                        seg_aabbs,
                    },
                })
            }
            PrimitiveGeom::QuadPanel {
                corners,
                corner_radius,
                ..
            } => {
                let mut l_min = corners[0];
                let mut l_max = corners[0];
                for &c in &corners[1..] {
                    l_min = l_min.min(c);
                    l_max = l_max.max(c);
                }
                let Some((x0, y0, x1, y1)) = rig.project_aabb_screen_bounds(
                    l_min - feather_vec,
                    l_max + feather_vec,
                    &prim.transform,
                    2,
                ) else {
                    return Ok(PreparedPrimKind::Empty);
                };
                let center = (corners[0] + corners[1] + corners[2] + corners[3]) * 0.25;
                let e1_vec = corners[1] - corners[0];
                let e2_vec = corners[3] - corners[0];
                let w_panel = e1_vec.length();
                let h_panel = e2_vec.length();
                if w_panel <= 1.0e-12 || h_panel <= 1.0e-12 {
                    return Ok(PreparedPrimKind::Empty);
                }
                let u_axis = e1_vec / w_panel;
                let v_axis = e2_vec / h_panel;
                let n_local = u_axis.cross(v_axis).normalized_or(Vec3::Z);
                let n_world = transform_normal_inv_transpose(&inv_xf, n_local);
                let bx = 0.5 * w_panel;
                let by = 0.5 * h_panel;
                let cr = corner_radius.clamp(0.0, bx.min(by));
                Ok(PreparedPrimKind::Boxed {
                    x0,
                    y0,
                    x1,
                    y1,
                    inv_xf,
                    lro_persp,
                    fill_paint: CachedPaint::new(prim.material.fill)?,
                    stroke_paint: CachedPaint::new(prim.material.stroke)?,
                    extra: GeomExtra::QuadPanel {
                        center,
                        u_axis,
                        v_axis,
                        n_local,
                        n_world,
                        w_panel,
                        h_panel,
                        bx,
                        by,
                        cr,
                    },
                })
            }
            PrimitiveGeom::Capsule { a, b, radius } => {
                let r_pad = Vec3::new(radius, radius, radius);
                let local_aabb = Aabb3D::new(a.min(b) - r_pad, a.max(b) + r_pad)?;
                let Some((x0, y0, x1, y1)) = rig.project_aabb_screen_bounds(
                    local_aabb.min - feather_vec,
                    local_aabb.max + feather_vec,
                    &prim.transform,
                    2,
                ) else {
                    return Ok(PreparedPrimKind::Empty);
                };
                Ok(PreparedPrimKind::Boxed {
                    x0,
                    y0,
                    x1,
                    y1,
                    inv_xf,
                    lro_persp,
                    fill_paint: CachedPaint::new(prim.material.fill)?,
                    stroke_paint: CachedPaint::new(prim.material.stroke)?,
                    extra: GeomExtra::Capsule {
                        a,
                        b,
                        radius,
                        rm: RaymarchBounds::new_with_feather(local_aabb, feather),
                    },
                })
            }
            PrimitiveGeom::Torus {
                center,
                normal,
                major_r,
                minor_r,
            } => {
                let ext = major_r + minor_r;
                let local_aabb = Aabb3D::new(
                    Vec3::new(center.x - ext, center.y - ext, center.z - ext),
                    Vec3::new(center.x + ext, center.y + ext, center.z + ext),
                )?;
                let Some((x0, y0, x1, y1)) = rig.project_aabb_screen_bounds(
                    local_aabb.min - feather_vec,
                    local_aabb.max + feather_vec,
                    &prim.transform,
                    2,
                ) else {
                    return Ok(PreparedPrimKind::Empty);
                };
                let axis = normal.normalized_or(Vec3::Z);
                let ref_v = if abs_f64(axis.z) < 0.9 { Vec3::Z } else { Vec3::X };
                let u_ax = ref_v.cross(axis).normalized_or(Vec3::X);
                let v_ax = axis.cross(u_ax);
                Ok(PreparedPrimKind::Boxed {
                    x0,
                    y0,
                    x1,
                    y1,
                    inv_xf,
                    lro_persp,
                    fill_paint: CachedPaint::new(prim.material.fill)?,
                    stroke_paint: CachedPaint::new(prim.material.stroke)?,
                    extra: GeomExtra::Torus {
                        center,
                        major_r,
                        minor_r,
                        axis,
                        u_ax,
                        v_ax,
                        rm: RaymarchBounds::new_with_feather(local_aabb, feather),
                    },
                })
            }
            PrimitiveGeom::Superquadric {
                center,
                semi_axes,
                eps1,
                eps2,
                ..
            } => {
                let local_aabb = Aabb3D::new(center - semi_axes, center + semi_axes)?;
                let Some((x0, y0, x1, y1)) = rig.project_aabb_screen_bounds(
                    local_aabb.min - feather_vec,
                    local_aabb.max + feather_vec,
                    &prim.transform,
                    2,
                ) else {
                    return Ok(PreparedPrimKind::Empty);
                };
                Ok(PreparedPrimKind::Boxed {
                    x0,
                    y0,
                    x1,
                    y1,
                    inv_xf,
                    lro_persp,
                    fill_paint: CachedPaint::new(prim.material.fill)?,
                    stroke_paint: CachedPaint::new(prim.material.stroke)?,
                    extra: GeomExtra::Superquadric {
                        center,
                        semi_axes,
                        eps1,
                        eps2,
                        rm: RaymarchBounds::new_with_feather(local_aabb, feather),
                    },
                })
            }
            PrimitiveGeom::ColorSlice2D {
                center,
                half_extents,
                hue_rad,
            } => {
                let local_min = Vec3::new(
                    center.x - half_extents.x,
                    center.y - half_extents.y,
                    center.z,
                );
                let local_max = Vec3::new(
                    center.x + half_extents.x,
                    center.y + half_extents.y,
                    center.z,
                );
                let Some((x0, y0, x1, y1)) =
                    rig.project_aabb_screen_bounds(local_min, local_max, &prim.transform, 1)
                else {
                    return Ok(PreparedPrimKind::Empty);
                };
                Ok(PreparedPrimKind::Boxed {
                    x0,
                    y0,
                    x1,
                    y1,
                    inv_xf,
                    lro_persp,
                    fill_paint: CachedPaint::new(prim.material.fill)?,
                    stroke_paint: CachedPaint::new(prim.material.stroke)?,
                    extra: GeomExtra::ColorSlice2D {
                        center,
                        half_extents,
                        hue_rad,
                    },
                })
            }
        }
    }

    fn prepare_glyph_run(
        rig: &CameraRig,
        input: &RenderInput<'_>,
        run: &vux_font::GlyphRunSpan,
    ) -> Result<PreparedGlyphRun, VuxError> {
        let start = run.start as usize;
        let end = start
            .saturating_add(run.len as usize)
            .min(input.positioned_glyphs.len());
        let inv_run = run.transform.try_inverse()?;
        let lro_persp = if rig.orthographic {
            None
        } else {
            Some(inv_run.transform_point(rig.eye))
        };
        let col = oklch_to_linear_srgb_clamped(run.color)?;
        let use_mode2 = run.style.mode == FontMode::Mode2MultiMasterClosed;
        let mut glyphs = Vec::with_capacity(end.saturating_sub(start));
        let mut compiled_mode1: Vec<(u16, CompiledMode1Glyph)> = Vec::new();
        #[cfg(feature = "font-mode2")]
        let mut compiled_mode2: Vec<(u32, CompiledMode2Glyph)> = Vec::new();

        for g in &input.positioned_glyphs[start..end] {
            if g.scale <= 0.0 || !g.scale.is_finite() {
                continue;
            }
            let s = g.scale;
            let shear = tan_f64(g.slant_rad.clamp(-1.0, 1.0));
            let shear_pad = abs_f64(shear) * s;
            let g_min = Vec3::new(g.pen_x - 0.30 * s - shear_pad, g.pen_y - 0.40 * s, g.pen_z);
            let g_max = Vec3::new(g.pen_x + 1.30 * s + shear_pad, g.pen_y + 1.15 * s, g.pen_z);
            let Some((x0, y0, x1, y1)) =
                rig.project_aabb_screen_bounds(g_min, g_max, &run.transform, 1)
            else {
                continue;
            };
            let r_em = stroke_radius_em(g.weight);
            let inv_s = 1.0 / s;

            // Compute a safe conservative upper bound `j_skip` on the screen Jacobian norm across
            // the glyph quad so completely exterior/interior pixels skip `em_dx`/`em_dy` bit-exactly.
            let sample_j = |px_f: f64, py_f: f64| -> Option<(f64, f64)> {
                let (em, t) = glyph_ray_to_em_t(
                    rig, &inv_run, lro_persp, g.pen_x, g.pen_y, g.pen_z, inv_s, shear, px_f, py_f,
                )?;
                let (em_dx_pt, _) = glyph_ray_to_em_t(
                    rig, &inv_run, lro_persp, g.pen_x, g.pen_y, g.pen_z, inv_s, shear, px_f + 1.0, py_f,
                )?;
                let (em_dy_pt, _) = glyph_ray_to_em_t(
                    rig, &inv_run, lro_persp, g.pen_x, g.pen_y, g.pen_z, inv_s, shear, px_f, py_f + 1.0,
                )?;
                let em_dx = em_dx_pt - em;
                let em_dy = em_dy_pt - em;
                let j_norm = sqrt_f64(0.5 * (em_dx.length_sq() + em_dy.length_sq())).max(1.0e-6);
                Some((j_norm, t))
            };
            let samples = [
                sample_j(x0 as f64 + 0.5, y0 as f64 + 0.5),
                sample_j(x1 as f64 + 0.5, y0 as f64 + 0.5),
                sample_j(x0 as f64 + 0.5, y1 as f64 + 0.5),
                sample_j(x1 as f64 + 0.5, y1 as f64 + 0.5),
                sample_j(0.5 * (x0 + x1) as f64 + 0.5, 0.5 * (y0 + y1) as f64 + 0.5),
            ];
            let mut j_skip = None;
            if let [Some(s0), Some(s1), Some(s2), Some(s3), Some(s4)] = samples {
                let t_min = s0.1.min(s1.1).min(s2.1).min(s3.1).min(s4.1);
                let t_max = s0.1.max(s1.1).max(s2.1).max(s3.1).max(s4.1);
                let j_max = s0.0.max(s1.0).max(s2.0).max(s3.0).max(s4.0);
                if t_min > 0.0 && t_max <= 1.8 * t_min && j_max.is_finite() {
                    j_skip = Some(j_max * 1.5 + 1.0e-5);
                }
            }

            #[cfg(feature = "font-mode2")]
            let compiled_idx = if use_mode2 {
                let key = ((g.glyph_idx as u32) << 16) | (g.weight as u32);
                if let Some(pos) = compiled_mode2.iter().position(|(k, _)| *k == key) {
                    pos
                } else {
                    let pos = compiled_mode2.len();
                    compiled_mode2.push((key, CompiledMode2Glyph::compile(g.glyph_idx, g.weight)));
                    pos
                }
            } else if let Some(pos) = compiled_mode1.iter().position(|(k, _)| *k == g.glyph_idx) {
                pos
            } else {
                let pos = compiled_mode1.len();
                compiled_mode1.push((g.glyph_idx, CompiledMode1Glyph::compile(g.glyph_idx)));
                pos
            };
            #[cfg(not(feature = "font-mode2"))]
            let compiled_idx = if let Some(pos) = compiled_mode1.iter().position(|(k, _)| *k == g.glyph_idx) {
                pos
            } else {
                let pos = compiled_mode1.len();
                compiled_mode1.push((g.glyph_idx, CompiledMode1Glyph::compile(g.glyph_idx)));
                pos
            };

            glyphs.push(PreparedGlyph {
                compiled_idx,
                pen_x: g.pen_x,
                pen_y: g.pen_y,
                pen_z: g.pen_z,
                x0,
                y0,
                x1,
                y1,
                r_em,
                inv_s,
                shear,
                j_skip,
            });
        }
        Ok(PreparedGlyphRun {
            inv_run,
            lro_persp,
            col,
            use_mode2,
            compiled_mode1,
            #[cfg(feature = "font-mode2")]
            compiled_mode2,
            glyphs,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn rasterize_band(
        &self,
        band_fb: &mut [LinearRgba],
        w: usize,
        by0: i32,
        by1: i32,
        rig: &CameraRig,
        input: &RenderInput<'_>,
        light: Vec3,
        ops: &[DrawOp],
        prepared_prims: &[Option<PreparedPrimKind>],
        prepared_runs: &[Option<PreparedGlyphRun>],
    ) -> Result<(), VuxError> {
        for &op in ops {
            match op {
                DrawOp::Prim(pidx) => {
                    if let Some(ref prep) = prepared_prims[pidx] {
                        self.rasterize_prepared_primitive_band(
                            band_fb,
                            w,
                            by0,
                            by1,
                            rig,
                            &input.primitives[pidx],
                            prep,
                            input,
                            light,
                        )?;
                    }
                }
                DrawOp::GlyphRun(ridx) => {
                    if let Some(ref run_prep) = prepared_runs[ridx] {
                        Self::rasterize_prepared_glyph_run_band(
                            band_fb, w, by0, by1, rig, run_prep,
                        )?;
                    }
                }
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn rasterize_prepared_primitive_band(
        &self,
        band_fb: &mut [LinearRgba],
        w: usize,
        by0: i32,
        by1: i32,
        rig: &CameraRig,
        prim: &RenderPrimitive,
        prep: &PreparedPrimKind,
        input: &RenderInput<'_>,
        light: Vec3,
    ) -> Result<(), VuxError> {
        match prep {
            PreparedPrimKind::Empty => Ok(()),
            PreparedPrimKind::CurveSegs {
                hw,
                feather,
                col,
                clip_id,
                segs,
            } => {
                for seg in segs {
                    let py_lo = (seg.sy0 as i32).max(by0);
                    let py_hi = (seg.sy1 as i32).min(by1);
                    if py_lo > py_hi {
                        continue;
                    }
                    let ba = seg.sb - seg.sa;
                    let lsq = ba.length_sq();
                    for py in py_lo..=py_hi {
                        let row_off = ((py - by0) as usize) * w;
                        for px in seg.sx0..=seg.sx1 {
                            let p = Vec2::new(px as f64 + 0.5, py as f64 + 0.5);
                            let h_param = if lsq <= 1.0e-30 {
                                0.0
                            } else {
                                ((p - seg.sa).dot(ba) / lsq).clamp(0.0, 1.0)
                            };
                            let d = (p - seg.sa - ba * h_param).length() - *hw;
                            let mut cov = sdf_feather_aa(d, 1.0, *feather);
                            if cov > 0.0 {
                                if let Some(cid) = clip_id {
                                    let w_pt = seg.wa.lerp(seg.wb, h_param);
                                    let depth = (w_pt - rig.eye).dot(rig.forward).max(rig.z_near);
                                    let delta_d = rig.pixel_footprint_at(depth);
                                    cov *= eval_clip_coverage(Some(*cid), w_pt.xy(), delta_d, input)?;
                                }
                                if cov > 0.0 {
                                    blend_over(&mut band_fb[row_off + px], *col, cov);
                                }
                            }
                        }
                    }
                }
                Ok(())
            }
            PreparedPrimKind::Boxed {
                x0,
                y0,
                x1,
                y1,
                inv_xf,
                lro_persp,
                fill_paint,
                stroke_paint,
                extra,
            } => {
                let py_lo = (*y0 as i32).max(by0);
                let py_hi = (*y1 as i32).min(by1);
                if py_lo > py_hi {
                    return Ok(());
                }
                let feather = prim.material.sdf_feather.max(0.0);
                match extra {
                    &GeomExtra::Sphere { center, radius } => {
                        for py in py_lo..=py_hi {
                            let row_off = ((py - by0) as usize) * w;
                            for px in *x0..=*x1 {
                                let (rd_w, lro, lrd) =
                                    eval_prim_ray(rig, inv_xf, *lro_persp, px as f64 + 0.5, py as f64 + 0.5);
                                let oc = lro - center;
                                let b = oc.dot(lrd);
                                let c = oc.length_sq() - radius * radius;
                                let disc = b * b - c;
                                let t_closest = (-b).max(0.0);
                                let p_closest = lro + lrd * t_closest;
                                let d_perp = sdf_sphere_f64(p_closest - center, radius)?;
                                let depth_cam = (prim.transform.transform_point(p_closest) - rig.eye)
                                    .dot(rig.forward)
                                    .max(rig.z_near);
                                let delta_d = rig.pixel_footprint_at(depth_cam);
                                let cov = if disc >= 0.0 {
                                    let t_hit = -b - sqrt_f64(disc);
                                    let t = if t_hit > 0.0 {
                                        t_hit
                                    } else {
                                        -b + sqrt_f64(disc)
                                    };
                                    if t <= 0.0 {
                                        continue;
                                    }
                                    sdf_feather_aa(d_perp, delta_d, feather)
                                } else {
                                    sdf_feather_aa(d_perp, delta_d, feather)
                                };
                                if cov <= 0.0 {
                                    continue;
                                }
                                let hit_local = if disc >= 0.0 {
                                    let t_hit = (-b - sqrt_f64(disc)).max(0.0);
                                    lro + lrd * t_hit
                                } else {
                                    p_closest
                                };
                                let hit_world = prim.transform.transform_point(hit_local);
                                let n_local = regularized_normal(hit_local - center, Vec3::Z);
                                let n_world = transform_normal_inv_transpose(inv_xf, n_local);
                                let uv = Vec2::new(
                                    0.5 + (hit_local.x - center.x) / (2.0 * radius),
                                    0.5 + (hit_local.y - center.y) / (2.0 * radius),
                                );
                                let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                                if clip_cov <= 0.0 {
                                    continue;
                                }
                                let base = fill_paint.evaluate(uv, input)?;
                                let lit = self.shade_phong(base, n_world, -rd_w, light);
                                blend_over(&mut band_fb[row_off + (px as usize)], lit, cov * clip_cov);
                            }
                        }
                        Ok(())
                    }
                    &GeomExtra::RoundedBox {
                        center,
                        half_extents,
                        radius,
                        rm,
                    } => {
                        for py in py_lo..=py_hi {
                            let row_off = ((py - by0) as usize) * w;
                            for px in *x0..=*x1 {
                                let (rd_w, lro, lrd) =
                                    eval_prim_ray(rig, inv_xf, *lro_persp, px as f64 + 0.5, py as f64 + 0.5);
                                let Some((t_hit, min_d, hit_local)) =
                                    raymarch_sdf_in_aabb_pre(lro, lrd, rm, |q| {
                                        sdf_rounded_box_f64(q - center, half_extents, radius)
                                    })?
                                else {
                                    continue;
                                };
                                let hit_world = prim.transform.transform_point(hit_local);
                                let depth_cam = (hit_world - rig.eye)
                                    .dot(rig.forward)
                                    .max(rig.z_near);
                                let delta_d = rig.pixel_footprint_at(depth_cam);
                                let cov = if t_hit.is_some() {
                                    1.0
                                } else {
                                    sdf_feather_halo_aa(min_d, delta_d, feather)
                                };
                                if cov <= 0.0 {
                                    continue;
                                }
                                let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                                if clip_cov <= 0.0 {
                                    continue;
                                }
                                let eps = (delta_d * 0.25).clamp(1.0e-9, 1.0e-2);
                                let n_local = sdf_normal(hit_local, eps, Vec3::Z, |q| {
                                    sdf_rounded_box_f64(q - center, half_extents, radius)
                                })?;
                                let n_world = transform_normal_inv_transpose(inv_xf, n_local);
                                let uv = Vec2::new(
                                    0.5 + (hit_local.x - center.x) / (2.0 * half_extents.x.max(1.0e-6)),
                                    0.5 + (hit_local.y - center.y) / (2.0 * half_extents.y.max(1.0e-6)),
                                );
                                let base = fill_paint.evaluate(uv, input)?;
                                let lit = self.shade_phong(base, n_world, -rd_w, light);
                                blend_over(&mut band_fb[row_off + (px as usize)], lit, cov * clip_cov);
                            }
                        }
                        Ok(())
                    }
                    &GeomExtra::ExtrudedRoundedRect {
                        center,
                        bx,
                        by,
                        half_depth_z,
                        rm,
                        is_thin,
                        clamped_r,
                        clamped_bevel,
                        stroke_hw,
                        world_n_flat,
                    } => {
                        let half_extents_xy = [bx, by];
                        let z_front = center.z + half_depth_z;
                        for py in py_lo..=py_hi {
                            let row_off = ((py - by0) as usize) * w;
                            for px in *x0..=*x1 {
                                let (rd_w, lro, lrd) =
                                    eval_prim_ray(rig, inv_xf, *lro_persp, px as f64 + 0.5, py as f64 + 0.5);

                                let (hit_local, hit_world, depth_cam, delta_d, fill_cov_raw, n_world, cached_d2) =
                                    if is_thin {
                                        if abs_f64(lrd.z) <= 1.0e-12 {
                                            continue;
                                        }
                                        let t = (center.z - lro.z) / lrd.z;
                                        if t <= 0.0 {
                                            continue;
                                        }
                                        let p = lro + lrd * t;
                                        let d2 = sdf_rounded_rect_2d_f64(
                                            Vec2::new(p.x - center.x, p.y - center.y),
                                            Vec2::new(bx, by),
                                            clamped_r,
                                        )?;
                                        let hw_p = prim.transform.transform_point(p);
                                        let dc = (hw_p - rig.eye).dot(rig.forward).max(rig.z_near);
                                        let dd = rig.pixel_footprint_at(dc);
                                        (p, hw_p, dc, dd, sdf_feather_aa(d2, dd, feather), world_n_flat, Some(d2))
                                    } else {
                                        let flat_front_hit = if half_depth_z - clamped_bevel > 0.02
                                            && lro.z > z_front
                                            && lrd.z < -1.0e-12
                                        {
                                            let t_f = (z_front - lro.z) / lrd.z;
                                            if t_f > 0.0 {
                                                let pf = lro + lrd * t_f;
                                                let d2_f = sdf_rounded_rect_2d_f64(
                                                    Vec2::new(pf.x - center.x, pf.y - center.y),
                                                    Vec2::new(bx, by),
                                                    clamped_r,
                                                )?;
                                                if d2_f <= -clamped_bevel - 0.05 {
                                                    Some((pf, d2_f))
                                                } else {
                                                    None
                                                }
                                            } else {
                                                None
                                            }
                                        } else {
                                            None
                                        };

                                        if let Some((p, d2_f)) = flat_front_hit {
                                            let hw_p = prim.transform.transform_point(p);
                                            let dc = (hw_p - rig.eye).dot(rig.forward).max(rig.z_near);
                                            let dd = rig.pixel_footprint_at(dc);
                                            (p, hw_p, dc, dd, 1.0, world_n_flat, Some(d2_f))
                                        } else {
                                            let Some((t_hit, min_d, p)) =
                                                raymarch_sdf_in_aabb_pre(lro, lrd, rm, |q| {
                                                    sdf_extruded_rounded_rect_f64(
                                                        q - center,
                                                        half_extents_xy,
                                                        clamped_r,
                                                        half_depth_z,
                                                        clamped_bevel,
                                                    )
                                                })?
                                            else {
                                                continue;
                                            };
                                            let hw_p = prim.transform.transform_point(p);
                                            let dc = (hw_p - rig.eye).dot(rig.forward).max(rig.z_near);
                                            let dd = rig.pixel_footprint_at(dc);
                                            let eps = (dd * 0.25).clamp(1.0e-9, 1.0e-2);
                                            let nl = sdf_normal(p, eps, Vec3::Z, |q| {
                                                sdf_extruded_rounded_rect_f64(
                                                    q - center,
                                                    half_extents_xy,
                                                    clamped_r,
                                                    half_depth_z,
                                                    clamped_bevel,
                                                )
                                            })?;
                                            let nw = transform_normal_inv_transpose(inv_xf, nl);
                                            let fcov = if t_hit.is_some() {
                                                1.0
                                            } else {
                                                sdf_feather_halo_aa(min_d, dd, feather)
                                            };
                                            (p, hw_p, dc, dd, fcov, nw, None)
                                        }
                                    };
                                let _ = depth_cam;

                                let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                                if clip_cov <= 0.0 {
                                    continue;
                                }

                                let uv = Vec2::new(
                                    0.5 + (hit_local.x - center.x) / (2.0 * bx.max(1.0e-6)),
                                    0.5 + (hit_local.y - center.y) / (2.0 * by.max(1.0e-6)),
                                );

                                let fill_cov = fill_cov_raw * clip_cov;
                                if fill_cov > 0.0 {
                                    let base = fill_paint.evaluate(uv, input)?;
                                    let lit = if is_thin {
                                        self.shade_panel(base, n_world, -rd_w, light)
                                    } else {
                                        self.shade_phong(base, n_world, -rd_w, light)
                                    };
                                    blend_over(&mut band_fb[row_off + (px as usize)], lit, fill_cov);
                                }

                                if stroke_hw > 0.0 {
                                    let d_2d = match cached_d2 {
                                        Some(d) => d,
                                        None => sdf_rounded_rect_2d_f64(
                                            Vec2::new(hit_local.x - center.x, hit_local.y - center.y),
                                            Vec2::new(bx, by),
                                            clamped_r,
                                        )?,
                                    };
                                    let d_stroke = abs_f64(d_2d) - stroke_hw * delta_d;
                                    let s_cov = screen_gradient_aa(d_stroke, 1.0, delta_d) * clip_cov;
                                    if s_cov > 0.0 {
                                        let sc = stroke_paint.evaluate(uv, input)?;
                                        blend_over(&mut band_fb[row_off + (px as usize)], sc, s_cov);
                                    }
                                }
                            }
                        }
                        Ok(())
                    }
                    GeomExtra::ClosedContour2D {
                        seg_offset,
                        seg_len,
                        z_center,
                        fill_rule_evenodd,
                        c_min,
                        span_x,
                        span_y,
                        n_world,
                        seg_aabbs,
                    } => {
                        let segs = checked_subslice(input.contour_segs, *seg_offset, *seg_len)?;
                        for py in py_lo..=py_hi {
                            let row_off = ((py - by0) as usize) * w;
                            for px in *x0..=*x1 {
                                let (rd_w, lro, lrd) =
                                    eval_prim_ray(rig, inv_xf, *lro_persp, px as f64 + 0.5, py as f64 + 0.5);
                                if abs_f64(lrd.z) <= 1.0e-12 {
                                    continue;
                                }
                                let t = (*z_center - lro.z) / lrd.z;
                                if t <= 0.0 {
                                    continue;
                                }
                                let hit = lro + lrd * t;
                                let hit_world = prim.transform.transform_point(hit);
                                let p2 = hit.xy();
                                let d_contour = eval_closed_contour_2d_sdf_with_aabbs(
                                    p2,
                                    segs,
                                    seg_aabbs,
                                    *fill_rule_evenodd,
                                )?;
                                let depth_cam = (hit_world - rig.eye)
                                    .dot(rig.forward)
                                    .max(rig.z_near);
                                let delta_d = rig.pixel_footprint_at(depth_cam);
                                let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                                let cov = sdf_feather_aa(d_contour, delta_d, feather) * clip_cov;
                                if cov <= 0.0 {
                                    continue;
                                }
                                let uv = Vec2::new((p2.x - c_min.x) / *span_x, (p2.y - c_min.y) / *span_y);
                                let base = fill_paint.evaluate(uv, input)?;
                                let lit = self.shade_panel(base, *n_world, -rd_w, light);
                                blend_over(&mut band_fb[row_off + (px as usize)], lit, cov);
                            }
                        }
                        Ok(())
                    }
                    &GeomExtra::QuadPanel {
                        center,
                        u_axis,
                        v_axis,
                        n_local,
                        n_world,
                        w_panel,
                        h_panel,
                        bx,
                        by,
                        cr,
                    } => {
                        for py in py_lo..=py_hi {
                            let row_off = ((py - by0) as usize) * w;
                            for px in *x0..=*x1 {
                                let (rd_w, lro, lrd) =
                                    eval_prim_ray(rig, inv_xf, *lro_persp, px as f64 + 0.5, py as f64 + 0.5);
                                let denom = lrd.dot(n_local);
                                if abs_f64(denom) <= 1.0e-12 {
                                    continue;
                                }
                                let t = (center - lro).dot(n_local) / denom;
                                if t <= 0.0 {
                                    continue;
                                }
                                let hit = lro + lrd * t;
                                let hit_world = prim.transform.transform_point(hit);
                                let rel = hit - center;
                                let lx = rel.dot(u_axis);
                                let ly = rel.dot(v_axis);
                                let d2 = sdf_rounded_rect_2d_f64(Vec2::new(lx, ly), Vec2::new(bx, by), cr)?;
                                let depth_cam = (hit_world - rig.eye)
                                    .dot(rig.forward)
                                    .max(rig.z_near);
                                let delta_d = rig.pixel_footprint_at(depth_cam);
                                let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                                let cov = sdf_feather_aa(d2, delta_d, feather) * clip_cov;
                                if cov <= 0.0 {
                                    continue;
                                }
                                let uv = Vec2::new(0.5 + lx / w_panel, 0.5 + ly / h_panel);
                                let base = fill_paint.evaluate(uv, input)?;
                                let lit = self.shade_panel(base, n_world, -rd_w, light);
                                blend_over(&mut band_fb[row_off + (px as usize)], lit, cov);
                            }
                        }
                        Ok(())
                    }
                    &GeomExtra::Capsule {
                        a,
                        b,
                        radius,
                        rm,
                    } => {
                        for py in py_lo..=py_hi {
                            let row_off = ((py - by0) as usize) * w;
                            for px in *x0..=*x1 {
                                let (rd_w, lro, lrd) =
                                    eval_prim_ray(rig, inv_xf, *lro_persp, px as f64 + 0.5, py as f64 + 0.5);
                                let Some((t_hit, min_d, hit)) =
                                    raymarch_sdf_in_aabb_pre(lro, lrd, rm, |q| sdf_capsule_f64(q, a, b, radius))?
                                else {
                                    continue;
                                };
                                let hit_world = prim.transform.transform_point(hit);
                                let depth_cam = (hit_world - rig.eye)
                                    .dot(rig.forward)
                                    .max(rig.z_near);
                                let delta_d = rig.pixel_footprint_at(depth_cam);
                                let cov = if t_hit.is_some() {
                                    1.0
                                } else {
                                    sdf_feather_halo_aa(min_d, delta_d, feather)
                                };
                                if cov <= 0.0 {
                                    continue;
                                }
                                let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                                if clip_cov <= 0.0 {
                                    continue;
                                }
                                let eps = (delta_d * 0.25).clamp(1.0e-9, 1.0e-2);
                                let nl = sdf_normal(hit, eps, Vec3::Z, |q| sdf_capsule_f64(q, a, b, radius))?;
                                let nw = transform_normal_inv_transpose(inv_xf, nl);
                                let base = fill_paint.evaluate(Vec2::new(0.5, 0.5), input)?;
                                let lit = self.shade_phong(base, nw, -rd_w, light);
                                blend_over(&mut band_fb[row_off + (px as usize)], lit, cov * clip_cov);
                            }
                        }
                        Ok(())
                    }
                    &GeomExtra::Torus {
                        center,
                        major_r,
                        minor_r,
                        axis,
                        u_ax,
                        v_ax,
                        rm,
                    } => {
                        let torus_sdf = |q: Vec3| -> Result<f64, VuxError> {
                            let r = q - center;
                            let local_t = Vec3::new(r.dot(u_ax), r.dot(v_ax), r.dot(axis));
                            sdf_torus_f64(local_t, major_r, minor_r)
                        };
                        for py in py_lo..=py_hi {
                            let row_off = ((py - by0) as usize) * w;
                            for px in *x0..=*x1 {
                                let (rd_w, lro, lrd) =
                                    eval_prim_ray(rig, inv_xf, *lro_persp, px as f64 + 0.5, py as f64 + 0.5);
                                let Some((t_hit, min_d, hit)) =
                                    raymarch_sdf_in_aabb_pre(lro, lrd, rm, torus_sdf)?
                                else {
                                    continue;
                                };
                                let hit_world = prim.transform.transform_point(hit);
                                let depth_cam = (hit_world - rig.eye)
                                    .dot(rig.forward)
                                    .max(rig.z_near);
                                let delta_d = rig.pixel_footprint_at(depth_cam);
                                let cov = if t_hit.is_some() {
                                    1.0
                                } else {
                                    sdf_feather_halo_aa(min_d, delta_d, feather)
                                };
                                if cov <= 0.0 {
                                    continue;
                                }
                                let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                                if clip_cov <= 0.0 {
                                    continue;
                                }
                                let eps = (delta_d * 0.25).clamp(1.0e-9, 1.0e-2);
                                let nl = sdf_normal(hit, eps, axis, torus_sdf)?;
                                let nw = transform_normal_inv_transpose(inv_xf, nl);
                                let base = fill_paint.evaluate(Vec2::new(0.5, 0.5), input)?;
                                let lit = self.shade_phong(base, nw, -rd_w, light);
                                blend_over(&mut band_fb[row_off + (px as usize)], lit, cov * clip_cov);
                            }
                        }
                        Ok(())
                    }
                    &GeomExtra::Superquadric {
                        center,
                        semi_axes,
                        eps1,
                        eps2,
                        rm,
                    } => {
                        for py in py_lo..=py_hi {
                            let row_off = ((py - by0) as usize) * w;
                            for px in *x0..=*x1 {
                                let (rd_w, lro, lrd) =
                                    eval_prim_ray(rig, inv_xf, *lro_persp, px as f64 + 0.5, py as f64 + 0.5);
                                let Some((t_hit, min_d, hit)) =
                                    raymarch_sdf_in_aabb_pre(lro, lrd, rm, |q| {
                                        sdf_superquadric_f64(q - center, semi_axes, eps1, eps2).map(|(d, _)| d)
                                    })?
                                else {
                                    continue;
                                };
                                let hit_world = prim.transform.transform_point(hit);
                                let depth_cam = (hit_world - rig.eye)
                                    .dot(rig.forward)
                                    .max(rig.z_near);
                                let delta_d = rig.pixel_footprint_at(depth_cam);
                                let cov = if t_hit.is_some() {
                                    1.0
                                } else {
                                    sdf_feather_halo_aa(min_d, delta_d, feather)
                                };
                                if cov <= 0.0 {
                                    continue;
                                }
                                let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                                if clip_cov <= 0.0 {
                                    continue;
                                }
                                let (_, grad) = sdf_superquadric_f64(hit - center, semi_axes, eps1, eps2)?;
                                let nl = regularized_normal(grad, Vec3::Z);
                                let nw = transform_normal_inv_transpose(inv_xf, nl);
                                let base = fill_paint.evaluate(Vec2::new(0.5, 0.5), input)?;
                                let lit = self.shade_phong(base, nw, -rd_w, light);
                                blend_over(&mut band_fb[row_off + (px as usize)], lit, cov * clip_cov);
                            }
                        }
                        Ok(())
                    }
                    &GeomExtra::ColorSlice2D {
                        center,
                        half_extents,
                        hue_rad,
                    } => {
                        for py in py_lo..=py_hi {
                            let row_off = ((py - by0) as usize) * w;
                            for px in *x0..=*x1 {
                                let (_, lro, lrd) =
                                    eval_prim_ray(rig, inv_xf, *lro_persp, px as f64 + 0.5, py as f64 + 0.5);
                                if abs_f64(lrd.z) <= 1.0e-12 {
                                    continue;
                                }
                                let t = (center.z - lro.z) / lrd.z;
                                if t <= 0.0 {
                                    continue;
                                }
                                let hit = lro + lrd * t;
                                let hit_world = prim.transform.transform_point(hit);
                                let u = (hit.x - center.x + half_extents.x) / (2.0 * half_extents.x.max(1.0e-6));
                                let v = (hit.y - center.y + half_extents.y) / (2.0 * half_extents.y.max(1.0e-6));
                                if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                                    continue;
                                }
                                let depth_cam = (hit_world - rig.eye).dot(rig.forward).max(rig.z_near);
                                let delta_d = rig.pixel_footprint_at(depth_cam);
                                let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                                if clip_cov <= 0.0 {
                                    continue;
                                }
                                let l = v;
                                let c = u * 0.40;
                                let sd = oklch_lc_slice_sdf(l, c, hue_rad)?;
                                let cov = screen_gradient_aa(sd, 1.0, 0.005) * clip_cov;
                                if cov > 0.0 {
                                    let col = oklch_to_linear_srgb_clamped(OklchColor::new(l, c, hue_rad, 1.0))?;
                                    blend_over(&mut band_fb[row_off + (px as usize)], col, cov);
                                }
                            }
                        }
                        Ok(())
                    }
                }
            }
        }
    }

    fn rasterize_prepared_glyph_run_band(
        band_fb: &mut [LinearRgba],
        w: usize,
        by0: i32,
        by1: i32,
        rig: &CameraRig,
        run_prep: &PreparedGlyphRun,
    ) -> Result<(), VuxError> {
        let inv_run = &run_prep.inv_run;
        let lro_persp = run_prep.lro_persp;
        let col = run_prep.col;
        let use_mode2 = run_prep.use_mode2;
        for g in &run_prep.glyphs {
            let py_lo = (g.y0 as i32).max(by0);
            let py_hi = (g.y1 as i32).min(by1);
            if py_lo > py_hi {
                continue;
            }
            for py in py_lo..=py_hi {
                let row_off = ((py - by0) as usize) * w;
                let cy = py as f64 + 0.5;
                for px in g.x0..=g.x1 {
                    let cx = px as f64 + 0.5;
                    let Some((em, _)) = glyph_ray_to_em_t(
                        rig, inv_run, lro_persp, g.pen_x, g.pen_y, g.pen_z, g.inv_s, g.shear, cx, cy,
                    ) else {
                        continue;
                    };
                    if em.x < -0.35 || em.x > 1.35 || em.y < -0.45 || em.y > 1.20 {
                        continue;
                    }
                    #[cfg(feature = "font-mode2")]
                    let (bbox_em, r_pad) = if use_mode2 {
                        (run_prep.compiled_mode2[g.compiled_idx].1.bbox_em, 0.0)
                    } else {
                        (run_prep.compiled_mode1[g.compiled_idx].1.bbox_em, g.r_em)
                    };
                    #[cfg(not(feature = "font-mode2"))]
                    let (bbox_em, r_pad) = {
                        let _ = use_mode2;
                        (run_prep.compiled_mode1[g.compiled_idx].1.bbox_em, g.r_em)
                    };
                    if let (Some(jm), Some(bb)) = (g.j_skip, bbox_em) {
                        let lim = r_pad + 0.5 * jm;
                        if aabb_dist_sq_2d(em, bb) >= lim * lim {
                            continue;
                        }
                    }
                    #[cfg(feature = "font-mode2")]
                    let sdf_em = if use_mode2 {
                        run_prep.compiled_mode2[g.compiled_idx].1.eval_sdf(em)?
                    } else {
                        run_prep.compiled_mode1[g.compiled_idx].1.eval_sdf(em, g.r_em)?
                    };
                    #[cfg(not(feature = "font-mode2"))]
                    let sdf_em = run_prep.compiled_mode1[g.compiled_idx].1.eval_sdf(em, g.r_em)?;
                    let cov = if let Some(jm) = g.j_skip {
                        if sdf_em >= 0.5 * jm {
                            continue;
                        }
                        if sdf_em <= -0.5 * jm {
                            1.0
                        } else {
                            let em_dx = glyph_ray_to_em_t(
                                rig, inv_run, lro_persp, g.pen_x, g.pen_y, g.pen_z, g.inv_s, g.shear, cx + 1.0, cy,
                            )
                            .map(|v| v.0)
                            .unwrap_or(em)
                                - em;
                            let em_dy = glyph_ray_to_em_t(
                                rig, inv_run, lro_persp, g.pen_x, g.pen_y, g.pen_z, g.inv_s, g.shear, cx, cy + 1.0,
                            )
                            .map(|v| v.0)
                            .unwrap_or(em)
                                - em;
                            let j_norm = sqrt_f64(0.5 * (em_dx.length_sq() + em_dy.length_sq()))
                                .max(1.0e-6);
                            screen_gradient_aa(sdf_em, 1.0, j_norm)
                        }
                    } else {
                        let em_dx = glyph_ray_to_em_t(
                            rig, inv_run, lro_persp, g.pen_x, g.pen_y, g.pen_z, g.inv_s, g.shear, cx + 1.0, cy,
                        )
                        .map(|v| v.0)
                        .unwrap_or(em)
                            - em;
                        let em_dy = glyph_ray_to_em_t(
                            rig, inv_run, lro_persp, g.pen_x, g.pen_y, g.pen_z, g.inv_s, g.shear, cx, cy + 1.0,
                        )
                        .map(|v| v.0)
                        .unwrap_or(em)
                            - em;
                        let j_norm = sqrt_f64(0.5 * (em_dx.length_sq() + em_dy.length_sq()))
                            .max(1.0e-6);
                        screen_gradient_aa(sdf_em, 1.0, j_norm)
                    };
                    if cov > 0.0 {
                        blend_over(&mut band_fb[row_off + (px as usize)], col, cov);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Linear-sRGB straight-alpha Porter-Duff `source-over` blending (`DEF-RT-09`).
///
/// Unpremultiplies `out_rgb = (src_rgb * sa + dst_rgb * dst_a * (1 - sa)) / out_a` so
/// semi-transparent foreground layers over transparent (`a < 1`) PNG backgrounds decode
/// with exact straight-alpha RFC 2083 luminance and zero dark halos.
#[inline]
pub(crate) fn blend_over(dst: &mut LinearRgba, src: LinearRgba, coverage: f64) {
    let sa = (src.a * coverage).clamp(0.0, 1.0);
    if sa <= 0.0 {
        return;
    }
    if sa >= 1.0 {
        *dst = LinearRgba::new(src.r, src.g, src.b, 1.0);
        return;
    }
    let da = dst.a.clamp(0.0, 1.0);
    let inv = 1.0 - sa;
    let out_a = (sa + da * inv).clamp(0.0, 1.0);
    if out_a <= 1.0e-12 {
        *dst = LinearRgba::new(0.0, 0.0, 0.0, 0.0);
        return;
    }
    let inv_out_a = 1.0 / out_a;
    let dst_w = da * inv;
    dst.r = ((src.r * sa + dst.r * dst_w) * inv_out_a).clamp(0.0, 1.0);
    dst.g = ((src.g * sa + dst.g * dst_w) * inv_out_a).clamp(0.0, 1.0);
    dst.b = ((src.b * sa + dst.b * dst_w) * inv_out_a).clamp(0.0, 1.0);
    dst.a = out_a;
}

/// Ray-AABB slab intersection returning `[t_enter, t_exit]` for `t >= 0`.
fn intersect_ray_aabb(ro: Vec3, rd: Vec3, aabb: Aabb3D) -> Option<(f64, f64)> {
    let mut t_min = 0.0f64;
    let mut t_max = f64::INFINITY;
    for axis in 0..3 {
        let (o, d, bmin, bmax) = match axis {
            0 => (ro.x, rd.x, aabb.min.x, aabb.max.x),
            1 => (ro.y, rd.y, aabb.min.y, aabb.max.y),
            _ => (ro.z, rd.z, aabb.min.z, aabb.max.z),
        };
        if abs_f64(d) <= 1.0e-15 {
            if o < bmin || o > bmax {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t0 = (bmin - o) * inv;
            let mut t1 = (bmax - o) * inv;
            if t0 > t1 {
                core::mem::swap(&mut t0, &mut t1);
            }
            if t0 > t_min {
                t_min = t0;
            }
            if t1 < t_max {
                t_max = t1;
            }
            if t_min > t_max {
                return None;
            }
        }
    }
    Some((t_min, t_max))
}

/// Bounded sphere-tracing inside precomputed `RaymarchBounds`, returning `(Option<t_hit>, min_signed_dist, best_point)`.
fn raymarch_sdf_in_aabb_pre<F>(
    ro: Vec3,
    rd: Vec3,
    rm: RaymarchBounds,
    mut sdf: F,
) -> Result<Option<(Option<f64>, f64, Vec3)>, VuxError>
where
    F: FnMut(Vec3) -> Result<f64, VuxError>,
{
    let Some((t_enter, t_exit)) = intersect_ray_aabb(ro, rd, rm.expanded) else {
        return Ok(None);
    };

    let mut t = t_enter;
    let mut min_d = f64::INFINITY;
    let mut best_p = ro + rd * t;

    for _ in 0..36 {
        if t > t_exit {
            break;
        }
        let p = ro + rd * t;
        let d = sdf(p)?;
        if d < min_d {
            min_d = d;
            best_p = p;
        }
        if d <= rm.hit_eps {
            return Ok(Some((Some(t), d, p)));
        }
        t += d.max(rm.hit_eps);
    }

    if min_d < rm.miss_thresh {
        Ok(Some((None, min_d, best_p)))
    } else {
        Ok(None)
    }
}

/// Evaluates an optional 2D analytical clip contour SDF (`prim.material.clip_id`).
fn eval_clip_coverage(
    clip_id: Option<u32>,
    p2: Vec2,
    delta_d: f64,
    input: &RenderInput<'_>,
) -> Result<f64, VuxError> {
    let Some(cid) = clip_id else {
        return Ok(1.0);
    };
    let Some(clip_geom) = input.clip_contours.get(cid as usize) else {
        return Ok(1.0);
    };
    let d = match *clip_geom {
        PrimitiveGeom::Sphere { center, radius } => (p2 - center.xy()).length() - radius,
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            radius,
        } => sdf_rounded_rect_2d_f64(
            p2 - center.xy(),
            Vec2::new(half_extents.x.max(0.0), half_extents.y.max(0.0)),
            radius.clamp(0.0, half_extents.x.min(half_extents.y).max(0.0)),
        )?,
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            ..
        } => sdf_rounded_rect_2d_f64(
            p2 - center.xy(),
            Vec2::new(half_extents_xy[0].max(0.0), half_extents_xy[1].max(0.0)),
            corner_radius.clamp(0.0, half_extents_xy[0].min(half_extents_xy[1]).max(0.0)),
        )?,
        PrimitiveGeom::ClosedContour2D {
            seg_offset,
            seg_len,
            fill_rule_evenodd,
            ..
        } => {
            let segs = checked_subslice(input.contour_segs, seg_offset as usize, seg_len as usize)?;
            if !segs.is_empty() {
                eval_closed_contour_2d_sdf(p2, segs, fill_rule_evenodd)?
            } else {
                -1.0
            }
        }
        _ => -1.0,
    };
    Ok(screen_gradient_aa(d, 1.0, delta_d))
}

/// Computes tight 2D bounds of a slice of `ContourSeg2D`.
fn contour_bounds_2d(segs: &[ContourSeg2D]) -> (Vec2, Vec2) {
    let mut mn = Vec2::new(f64::INFINITY, f64::INFINITY);
    let mut mx = Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut grow = |p: Vec2| {
        if p.x < mn.x {
            mn.x = p.x;
        }
        if p.y < mn.y {
            mn.y = p.y;
        }
        if p.x > mx.x {
            mx.x = p.x;
        }
        if p.y > mx.y {
            mx.y = p.y;
        }
    };
    for &seg in segs {
        match seg {
            ContourSeg2D::Line { p0, p1 } => {
                grow(p0);
                grow(p1);
            }
            ContourSeg2D::Quad { p0, p1, p2 } => {
                grow(p0);
                grow(p1);
                grow(p2);
            }
            ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                grow(p0);
                grow(p1);
                grow(p2);
                grow(p3);
            }
        }
    }
    if !mn.x.is_finite() {
        (Vec2::ZERO, Vec2::ZERO)
    } else {
        (mn, mx)
    }
}

/// Exact distance from 2D point `p` to segment `p0 -> p1`.
#[inline]
fn dist_line_2d(p: Vec2, p0: Vec2, p1: Vec2) -> f64 {
    let ba = p1 - p0;
    let pa = p - p0;
    let lsq = ba.length_sq();
    if lsq <= 1.0e-30 {
        return pa.length();
    }
    let h = (pa.dot(ba) / lsq).clamp(0.0, 1.0);
    (pa - ba * h).length()
}

/// Evaluates exact analytical signed distance and winding rule (nonzero or even-odd) for `ClosedContour2D`,
/// pruning segments whose 2D AABB lower bound cannot beat `min_dist` or intersect the `+x` winding ray.
fn eval_closed_contour_2d_sdf_core(
    p: Vec2,
    segs: &[ContourSeg2D],
    aabbs: Option<&[[f64; 4]]>,
    fill_rule_evenodd: bool,
) -> Result<f64, VuxError> {
    p.require_finite()?;
    let mut min_dist = f64::INFINITY;
    let mut prune_sq = f64::INFINITY;
    let mut winding = 0i32;

    for (idx, &seg) in segs.iter().enumerate() {
        let bb = match aabbs {
            Some(slice) => slice[idx],
            None => seg_aabb_2d(seg),
        };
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
        let check_dist = (dx * dx + dy * dy) <= prune_sq;
        let check_wind =
            p.y >= bb[1] - 1.0e-12 && p.y <= bb[3] + 1.0e-12 && p.x <= bb[2] + 1.0e-12;

        if !check_dist && !check_wind {
            continue;
        }

        match seg {
            ContourSeg2D::Line { p0, p1 } => {
                if check_dist {
                    let d = dist_line_2d(p, p0, p1);
                    if d < min_dist {
                        min_dist = d;
                        let s = d * (1.0 + 1.0e-12);
                        prune_sq = s * s;
                    }
                }
                if check_wind {
                    winding += winding_line_2d_f64(p, p0, p1)?;
                }
            }
            ContourSeg2D::Quad { p0, p1, p2 } => {
                if check_dist {
                    let d = sdf_quad_bezier_2d_f64(p, p0, p1, p2)?;
                    if d < min_dist {
                        min_dist = d;
                        let s = d * (1.0 + 1.0e-12);
                        prune_sq = s * s;
                    }
                }
                if check_wind {
                    winding += winding_quad_bezier_2d_f64(p, p0, p1, p2)?;
                }
            }
            ContourSeg2D::Cubic { p0, p1, p2, p3 } => {
                // Exact 8-span cubic sampling preserving endpoints for watertight winding.
                let mut prev = p0;
                for i in 1..=8 {
                    let t = (i as f64) / 8.0;
                    let u = 1.0 - t;
                    let curr = if i == 8 {
                        p3
                    } else {
                        p0 * (u * u * u)
                            + p1 * (3.0 * u * u * t)
                            + p2 * (3.0 * u * t * t)
                            + p3 * (t * t * t)
                    };
                    if check_dist {
                        let d = dist_line_2d(p, prev, curr);
                        if d < min_dist {
                            min_dist = d;
                            let s = d * (1.0 + 1.0e-12);
                            prune_sq = s * s;
                        }
                    }
                    if check_wind {
                        winding += winding_line_2d_f64(p, prev, curr)?;
                    }
                    prev = curr;
                }
            }
        }
    }

    let inside = if fill_rule_evenodd {
        (winding & 1) != 0
    } else {
        winding != 0
    };
    Ok(if inside { -min_dist } else { min_dist })
}

#[inline]
pub(crate) fn eval_closed_contour_2d_sdf_with_aabbs(
    p: Vec2,
    segs: &[ContourSeg2D],
    aabbs: &[[f64; 4]],
    fill_rule_evenodd: bool,
) -> Result<f64, VuxError> {
    eval_closed_contour_2d_sdf_core(p, segs, Some(aabbs), fill_rule_evenodd)
}

/// Evaluates exact analytical signed distance and winding rule (nonzero or even-odd) for `ClosedContour2D`.
pub(crate) fn eval_closed_contour_2d_sdf(
    p: Vec2,
    segs: &[ContourSeg2D],
    fill_rule_evenodd: bool,
) -> Result<f64, VuxError> {
    eval_closed_contour_2d_sdf_core(p, segs, None, fill_rule_evenodd)
}

impl DisplayBackend for RgbRasterBackend {
    #[inline]
    fn backend_id(&self) -> BackendId {
        BackendId::RgbRaster
    }

    #[inline]
    fn display_class(&self) -> DisplayClass {
        DisplayClass::Class1BRgbRaster
    }

    fn render(&self, input: &RenderInput<'_>) -> Result<RenderOutput, VuxError> {
        validate_render_input_finite(input)?;
        let mime = match self.format {
            RgbOutputFormat::Png => "image/png",
            RgbOutputFormat::RawRgba8 => "application/octet-stream",
        };
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::RgbRaster,
                mime,
                input.viewport,
            ));
        }

        let (rgba, primitives_drawn, glyphs_drawn, max_depth) = self.render_rgba8(input)?;
        let bytes = match self.format {
            RgbOutputFormat::Png => {
                encode_rgba8_png(&rgba, input.viewport.width, input.viewport.height)?
            }
            RgbOutputFormat::RawRgba8 => rgba,
        };

        Ok(RenderOutput::from_bytes(
            BackendId::RgbRaster,
            mime,
            input.viewport,
            bytes,
            primitives_drawn,
            glyphs_drawn,
            max_depth,
            None,
        ))
    }
}

#[cfg(feature = "splat")]
impl RgbRasterBackend {
    /// Renders a Gaussian splat scene into deterministic RGBA8 bytes using `det_f64` and `0 B` Z-buffer.
    pub fn render_splats_rgba8(
        &self,
        input: &crate::splat_render::SplatRenderInput<'_>,
    ) -> Result<(Vec<u8>, u32), VuxError> {
        crate::splat_render::render_splats_rgba8(input)
    }

    /// Renders a Gaussian splat scene into `RenderOutput` (PNG or raw RGBA8) with `z_buffer_bytes == 0`.
    pub fn render_splats(
        &self,
        input: &crate::splat_render::SplatRenderInput<'_>,
    ) -> Result<RenderOutput, VuxError> {
        crate::splat_render::validate_splat_render_input(input)?;
        let mime = match self.format {
            RgbOutputFormat::Png => "image/png",
            RgbOutputFormat::RawRgba8 => "application/octet-stream",
        };
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::RgbRaster,
                mime,
                input.viewport,
            ));
        }
        let (rgba, drawn) = crate::splat_render::render_splats_rgba8(input)?;
        crate::splat_render::encode_rgb_splat_output(self.format, input.viewport, rgba, drawn)
    }
}

#[cfg(test)]
mod round2_bsp_glyph_order_tests {
    use super::*;
    use vux_bsp::RenderBsp3D;
    use vux_font::{FontStyle, GlyphRunSpan, PositionedGlyph, lookup_glyph_mode1};
    use vux_math::{Camera3D, MaterialStyle, PaintStyle, Viewport};

    #[test]
    fn bsp_traversal_preserves_glyph_run_above_its_own_card_on_x_split() {
        // Two cards side-by-side along X so the BSP splits on X, with Card A closer to camera than Card B.
        // Card A has a bright white glyph run at its front surface (`z = 0.06`).
        // Exact BSP cell classification & emission must keep the white text visible above Card A!
        let dark_mat = MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.18, 0.04, 4.5, 1.0)),
            stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
            stroke_width: 0.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        };
        let red_mat = MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.45, 0.16, 0.5, 1.0)),
            ..dark_mat
        };
        let card_a = RenderPrimitive {
            id: 1,
            dom_node_id: 1,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(-1.0, 0.0, 0.0),
                half_extents_xy: [0.8, 0.8],
                corner_radius: 0.05,
                half_depth_z: 0.05,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-1.8, -0.8, -0.05), Vec3::new(-0.2, 0.8, 0.05)).expect("aabb"),
            material: dark_mat,
            portal_id: 0,
        };
        let card_b = RenderPrimitive {
            id: 2,
            dom_node_id: 2,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(1.0, 0.0, 0.0),
                half_extents_xy: [0.8, 0.8],
                corner_radius: 0.05,
                half_depth_z: 0.05,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(0.2, -0.8, -0.05), Vec3::new(1.8, 0.8, 0.05)).expect("aabb"),
            material: red_mat,
            portal_id: 0,
        };
        let prims = [card_a, card_b];
        let bsp = RenderBsp3D::build_static(&prims, 4.0).expect("bsp build");
        let (h_idx, _, _) = lookup_glyph_mode1('H' as u32);
        let (i_idx, _, _) = lookup_glyph_mode1('I' as u32);
        let positioned = [
            PositionedGlyph {
                codepoint: 'H' as u32,
                glyph_idx: h_idx,
                pen_x: -1.4,
                pen_y: -0.2,
                pen_z: 0.06,
                scale: 0.6,
                weight: 700,
                slant_rad: 0.0,
                is_combining: false,
            },
            PositionedGlyph {
                codepoint: 'I' as u32,
                glyph_idx: i_idx,
                pen_x: -0.85,
                pen_y: -0.2,
                pen_z: 0.06,
                scale: 0.6,
                weight: 700,
                slant_rad: 0.0,
                is_combining: false,
            },
        ];
        let glyph_runs = [GlyphRunSpan {
            start: 0,
            len: 2,
            style: FontStyle {
                size_em: 0.6,
                weight: 700,
                ..FontStyle::default()
            },
            transform: Transform3D::IDENTITY,
            color: OklchColor::new(0.98, 0.0, 0.0, 1.0),
            dom_node_id: 1,
        }];
        let camera = Camera3D {
            eye: Vec3::new(-0.8, 0.0, 3.2),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: 0.85,
            z_near: 0.1,
            z_far: 50.0,
            zoom: 1.0,
            orthographic: false,
        };
        let mut input = RenderInput::new(
            &prims,
            &positioned,
            &glyph_runs,
            camera,
            Viewport::new(128, 128, 1.0, 24),
        );
        input.bsp = Some(&bsp);
        let backend = RgbRasterBackend::raw_rgba8();
        let (rgba, _p, g_drawn, _) = backend.render_rgba8(&input).expect("render");
        assert!(g_drawn > 0, "glyphs must be drawn");
        let mut bright_px = 0usize;
        for py in 0..128 {
            for px in 0..64 {
                let o = (py * 128 + px) * 4;
                if rgba[o] > 180 && rgba[o + 1] > 180 && rgba[o + 2] > 180 {
                    bright_px += 1;
                }
            }
        }
        assert!(
            bright_px >= 10,
            "BSP glyph run on Card A must remain visible above Card A, found only {bright_px} bright pixels"
        );
    }

    #[test]
    fn round3_bsp_draws_dynamic_top_layer_dedups_straddlers_and_transforms_fallback() {
        let mk_mat = |col: OklchColor, opaque: bool| MaterialStyle {
            fill: PaintStyle::Solid(col),
            stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
            stroke_width: 0.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque,
            zero_thickness_cull: false,
        };
        // 1. Static BSP with straddling translucent primitive + top-layer dynamic slab:
        //    - Top-layer dynamic slab MUST be drawn (primitives_drawn includes it!)
        //    - Straddling translucent primitive MUST be drawn EXACTLY ONCE (no double alpha blend!)
        let splitter = RenderPrimitive {
            id: 1,
            dom_node_id: 1,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, 0.0),
                half_extents_xy: [0.05, 1.5],
                corner_radius: 0.01,
                half_depth_z: 0.5,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-0.05, -1.5, -0.5), Vec3::new(0.05, 1.5, 0.5)).expect("aabb"),
            material: mk_mat(OklchColor::new(0.25, 0.05, 4.0, 1.0), true),
            portal_id: 0,
        };
        let straddler = RenderPrimitive {
            id: 2,
            dom_node_id: 2,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, -0.8),
                half_extents_xy: [1.2, 1.2],
                corner_radius: 0.05,
                half_depth_z: 0.04,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-1.2, -1.2, -0.84), Vec3::new(1.2, 1.2, -0.76)).expect("aabb"),
            material: mk_mat(OklchColor::new(0.70, 0.15, 2.0, 0.5), false),
            portal_id: 0,
        };
        let top_dialog = RenderPrimitive {
            id: 3,
            dom_node_id: 3,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, -2.0),
                half_extents_xy: [0.4, 0.4],
                corner_radius: 0.05,
                half_depth_z: 0.04,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-0.4, -0.4, -2.04), Vec3::new(0.4, 0.4, -1.96)).expect("aabb"),
            material: mk_mat(OklchColor::new(0.95, 0.0, 0.0, 1.0), true),
            portal_id: 0,
        };
        let static_prims = [splitter, straddler];
        let bsp = RenderBsp3D::build_static(&static_prims, 4.0).expect("bsp");
        let all_prims = [splitter, straddler, top_dialog];
        let dyn_slabs = [vux_bsp::DynamicSlab {
            prim_index: 2,
            aabb: top_dialog.aabb,
            is_top_layer: true,
            layer_order: 1,
        }];
        let camera = Camera3D {
            eye: Vec3::new(0.0, 0.0, 4.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: 0.85,
            z_near: 0.1,
            z_far: 50.0,
            zoom: 1.0,
            orthographic: false,
        };
        let mut input = RenderInput::new(&all_prims, &[], &[], camera, Viewport::new(64, 64, 1.0, 24));
        input.bsp = Some(&bsp);
        input.dynamic_slabs = &dyn_slabs;
        let backend = RgbRasterBackend::raw_rgba8();
        let (rgba, p_drawn, _, _) = backend.render_rgba8(&input).expect("render");
        assert_eq!(
            p_drawn, 3,
            "BSP must deduplicate straddling primitives AND draw top-layer dynamic_slabs (expected 3, got {p_drawn})"
        );
        // Center pixel MUST be bright white from `top_dialog` despite its deeper z=-2.0!
        let center_o = (32 * 64 + 32) * 4;
        assert!(
            rgba[center_o] > 200 && rgba[center_o + 1] > 200 && rgba[center_o + 2] > 200,
            "Top-layer dynamic slab must paint on top at center, got RGB=({},{},{})",
            rgba[center_o],
            rgba[center_o + 1],
            rgba[center_o + 2]
        );

        // 2. Non-BSP fallback MUST apply `prim.transform` when computing `prim_depth_cam`!
        let card = RenderPrimitive {
            id: 10,
            dom_node_id: 10,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::ZERO,
                half_extents_xy: [1.2, 1.0],
                corner_radius: 0.05,
                half_depth_z: 0.04,
                bevel_radius: 0.0,
            },
            transform: Transform3D::translation(Vec3::new(0.0, 0.0, -2.0)).expect("tx"),
            aabb: Aabb3D::new(Vec3::new(-1.2, -1.0, -0.04), Vec3::new(1.2, 1.0, 0.04)).expect("aabb"),
            material: mk_mat(OklchColor::new(0.15, 0.02, 4.0, 1.0), true),
            portal_id: 0,
        };
        let (h_idx, _, _) = vux_font::lookup_glyph_mode1('H' as u32);
        let pos = [PositionedGlyph {
            codepoint: 'H' as u32,
            glyph_idx: h_idx,
            pen_x: -0.3,
            pen_y: -0.3,
            pen_z: -1.94,
            scale: 1.0,
            weight: 700,
            slant_rad: 0.0,
            is_combining: false,
        }];
        let runs = [GlyphRunSpan {
            start: 0,
            len: 1,
            style: FontStyle {
                size_em: 1.0,
                weight: 700,
                ..FontStyle::default()
            },
            transform: Transform3D::IDENTITY,
            color: OklchColor::new(0.98, 0.0, 0.0, 1.0),
            dom_node_id: 10,
        }];
        let card_arr = [card];
        let fb_input = RenderInput::new(&card_arr, &pos, &runs, camera, Viewport::new(64, 64, 1.0, 24));
        let (fb_rgba, _, g_drawn, _) = backend.render_rgba8(&fb_input).expect("fallback render");
        assert_eq!(g_drawn, 1);
        let bright: usize = fb_rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 180 && px[1] > 180 && px[2] > 180)
            .count();
        assert!(
            bright >= 6,
            "Transformed non-BSP card at z=-2.0 must NOT erase glyph at z=-1.94 (bright={bright})"
        );

        // 3. Round 4: Top-layer dialog glyph run MUST draw AFTER its white top-layer dialog slab!
        let dlg_pos = [PositionedGlyph {
            codepoint: 'H' as u32,
            glyph_idx: h_idx,
            pen_x: -0.18,
            pen_y: -0.18,
            pen_z: -1.94,
            scale: 0.7,
            weight: 700,
            slant_rad: 0.0,
            is_combining: false,
        }];
        let dlg_runs = [GlyphRunSpan {
            start: 0,
            len: 1,
            style: FontStyle {
                size_em: 0.7,
                weight: 700,
                ..FontStyle::default()
            },
            transform: Transform3D::IDENTITY,
            color: OklchColor::new(0.05, 0.0, 0.0, 1.0),
            dom_node_id: 3,
        }];
        let mut dlg_input = RenderInput::new(
            &all_prims,
            &dlg_pos,
            &dlg_runs,
            camera,
            Viewport::new(64, 64, 1.0, 24),
        );
        dlg_input.bsp = Some(&bsp);
        dlg_input.dynamic_slabs = &dyn_slabs;
        let (dlg_rgba, _, dlg_g_drawn, _) = backend.render_rgba8(&dlg_input).expect("top dialog text");
        assert_eq!(dlg_g_drawn, 1);
        // Count dark glyph pixels strictly inside the central dialog region (rows 26..38, cols 26..38)
        let mut dark_on_dialog = 0usize;
        for y in 26..38 {
            for x in 26..38 {
                let o = (y * 64 + x) * 4;
                if dlg_rgba[o] < 80 && dlg_rgba[o + 1] < 80 && dlg_rgba[o + 2] < 80 {
                    dark_on_dialog += 1;
                }
            }
        }
        assert!(
            dark_on_dialog >= 4,
            "Dark glyph on top-layer white dialog must NOT be overpainted by top_dyn (dark={dark_on_dialog})"
        );

        // 4. Round 4: `clip_aabb_by_plane` preserves exact clipped half-space bounds!
        let slab = Aabb3D::new(Vec3::new(-1.0, -1.0, -10.0), Vec3::new(1.0, 1.0, 5.0)).unwrap();
        let pl = vux_math::Plane3D::new(Vec3::Z, 3.0).unwrap();
        let (neg_a, pos_a) = RgbRasterBackend::clip_aabb_by_plane(&slab, &pl, 1.0e-6);
        assert!((neg_a.max.z - 3.0).abs() < 1.0e-6 && (pos_a.min.z - 3.0).abs() < 1.0e-6);
        assert!((pos_a.center().z - 4.0).abs() < 1.0e-6);

        // 5. Round 5: Top-layer dialog scrim (`lo=0`) + card (`lo=1`) sharing `dom_node_id=3`:
        //    dialog text MUST bind to highest matching `layer_order=1` (NOT scrim `lo=0`)!
        let top_scrim = RenderPrimitive {
            id: 4,
            dom_node_id: 3,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, -2.1),
                half_extents_xy: [1.5, 1.5],
                corner_radius: 0.01,
                half_depth_z: 0.02,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-1.5, -1.5, -2.12), Vec3::new(1.5, 1.5, -2.08)).expect("aabb"),
            material: mk_mat(OklchColor::new(0.10, 0.0, 0.0, 0.5), false),
            portal_id: 0,
        };
        let scrim_prims = [splitter, straddler, top_scrim, top_dialog];
        let scrim_slabs = [
            vux_bsp::DynamicSlab {
                prim_index: 2,
                aabb: top_scrim.aabb,
                is_top_layer: true,
                layer_order: 0,
            },
            vux_bsp::DynamicSlab {
                prim_index: 3,
                aabb: top_dialog.aabb,
                is_top_layer: true,
                layer_order: 1,
            },
        ];
        let mut scrim_input = RenderInput::new(
            &scrim_prims,
            &dlg_pos,
            &dlg_runs,
            camera,
            Viewport::new(64, 64, 1.0, 24),
        );
        scrim_input.bsp = Some(&bsp);
        scrim_input.dynamic_slabs = &scrim_slabs;
        let (scrim_rgba, _, scrim_g, _) = backend.render_rgba8(&scrim_input).expect("scrim+card text");
        assert_eq!(scrim_g, 1);
        let mut dark_over_scrim_card = 0usize;
        for y in 26..38 {
            for x in 26..38 {
                let o = (y * 64 + x) * 4;
                if scrim_rgba[o] < 80 && scrim_rgba[o + 1] < 80 && scrim_rgba[o + 2] < 80 {
                    dark_over_scrim_card += 1;
                }
            }
        }
        assert!(
            dark_over_scrim_card >= 4,
            "Dialog glyph must render above topmost lo=1 card (not buried under card at lo=0 scrim; dark={dark_over_scrim_card})"
        );

        // 6. Round 6: Stacked top-layer modals — child glyph (`dom_node_id=11`) on lower modal
        //    (`lo=0`, front `z=-1.0`) must be OCCLUDED by opaque foreground modal (`lo=1`, `z=[-1.5..-0.5]`)!
        let stacked_d1 = RenderPrimitive {
            id: 10,
            dom_node_id: 10,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, -1.5),
                half_extents_xy: [0.8, 0.8],
                corner_radius: 0.05,
                half_depth_z: 0.5,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-0.8, -0.8, -2.0), Vec3::new(0.8, 0.8, -1.0)).expect("aabb"),
            material: mk_mat(OklchColor::new(0.90, 0.0, 0.0, 1.0), true),
            portal_id: 0,
        };
        let stacked_d2 = RenderPrimitive {
            id: 20,
            dom_node_id: 20,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, -1.0),
                half_extents_xy: [0.8, 0.8],
                corner_radius: 0.05,
                half_depth_z: 0.5,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-0.8, -0.8, -1.5), Vec3::new(0.8, 0.8, -0.5)).expect("aabb"),
            material: mk_mat(OklchColor::new(0.95, 0.0, 0.0, 1.0), true),
            portal_id: 0,
        };
        let d1_child_pos = [PositionedGlyph {
            codepoint: 'H' as u32,
            glyph_idx: h_idx,
            pen_x: -0.18,
            pen_y: -0.18,
            pen_z: -0.95,
            scale: 0.7,
            weight: 700,
            slant_rad: 0.0,
            is_combining: false,
        }];
        let d1_child_runs = [GlyphRunSpan {
            start: 0,
            len: 1,
            style: FontStyle {
                size_em: 0.7,
                weight: 700,
                ..FontStyle::default()
            },
            transform: Transform3D::IDENTITY,
            color: OklchColor::new(0.05, 0.0, 0.0, 1.0),
            dom_node_id: 11, // distinct child DOM ID
        }];
        let stacked_prims = [splitter, straddler, stacked_d1, stacked_d2];
        let stacked_slabs = [
            vux_bsp::DynamicSlab {
                prim_index: 2,
                aabb: stacked_d1.aabb,
                is_top_layer: true,
                layer_order: 0,
            },
            vux_bsp::DynamicSlab {
                prim_index: 3,
                aabb: stacked_d2.aabb,
                is_top_layer: true,
                layer_order: 1,
            },
        ];
        let mut stacked_input = RenderInput::new(
            &stacked_prims,
            &d1_child_pos,
            &d1_child_runs,
            camera,
            Viewport::new(64, 64, 1.0, 24),
        );
        stacked_input.bsp = Some(&bsp);
        stacked_input.dynamic_slabs = &stacked_slabs;
        let (stk_rgba, _, _, _) = backend.render_rgba8(&stacked_input).expect("stacked modals");
        let mut leaked_dark = 0usize;
        for y in 26..38 {
            for x in 26..38 {
                let o = (y * 64 + x) * 4;
                if stk_rgba[o] < 120 && stk_rgba[o + 1] < 120 && stk_rgba[o + 2] < 120 {
                    leaked_dark += 1;
                }
            }
        }
        assert_eq!(
            leaked_dark, 0,
            "Child text on lower modal (lo=0) must be occluded by foreground opaque modal (lo=1), leaked {leaked_dark} dark px"
        );

        // 7. Round 7: Thin opaque foreground modal (`aabb.z = [-1.91..-1.89]`, `half_depth_z = 0.01`)
        //    must NOT promote occluded glyph strictly behind it (`pen_z = -1.92`)!
        let thin_d1 = RenderPrimitive {
            id: 30,
            dom_node_id: 30,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, -2.0),
                half_extents_xy: [0.8, 0.8],
                corner_radius: 0.05,
                half_depth_z: 0.04,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-0.8, -0.8, -2.04), Vec3::new(0.8, 0.8, -1.96)).expect("aabb"),
            material: mk_mat(OklchColor::new(0.90, 0.0, 0.0, 1.0), true),
            portal_id: 0,
        };
        let thin_d2 = RenderPrimitive {
            id: 40,
            dom_node_id: 40,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, -1.90),
                half_extents_xy: [0.8, 0.8],
                corner_radius: 0.05,
                half_depth_z: 0.01,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-0.8, -0.8, -1.91), Vec3::new(0.8, 0.8, -1.89)).expect("aabb"),
            material: mk_mat(OklchColor::new(0.95, 0.0, 0.0, 1.0), true),
            portal_id: 0,
        };
        let thin_pos = [PositionedGlyph {
            codepoint: 'H' as u32,
            glyph_idx: h_idx,
            pen_x: -0.18,
            pen_y: -0.18,
            pen_z: -1.92,
            scale: 0.7,
            weight: 700,
            slant_rad: 0.0,
            is_combining: false,
        }];
        let thin_prims = [splitter, straddler, thin_d1, thin_d2];
        let thin_slabs = [
            vux_bsp::DynamicSlab {
                prim_index: 2,
                aabb: thin_d1.aabb,
                is_top_layer: true,
                layer_order: 0,
            },
            vux_bsp::DynamicSlab {
                prim_index: 3,
                aabb: thin_d2.aabb,
                is_top_layer: true,
                layer_order: 1,
            },
        ];
        let mut thin_input = RenderInput::new(
            &thin_prims,
            &thin_pos,
            &d1_child_runs,
            camera,
            Viewport::new(64, 64, 1.0, 24),
        );
        thin_input.bsp = Some(&bsp);
        thin_input.dynamic_slabs = &thin_slabs;
        let (thin_rgba, _, _, _) = backend.render_rgba8(&thin_input).expect("thin stacked modals");
        let mut thin_leaked = 0usize;
        for y in 26..38 {
            for x in 26..38 {
                let o = (y * 64 + x) * 4;
                if thin_rgba[o] < 120 && thin_rgba[o + 1] < 120 && thin_rgba[o + 2] < 120 {
                    thin_leaked += 1;
                }
            }
        }
        assert_eq!(
            thin_leaked, 0,
            "Glyph at z=-1.92 strictly behind thin modal [-1.91..-1.89] must be occluded (leaked={thin_leaked})"
        );
    }

    #[test]
    fn p0_stress05_contra04_sdf_feather_rgb_raster_and_webgl2_parity() {
        use crate::webgl2_sdf::Webgl2SdfBackend;
        use vux_math::{Camera3D, MaterialStyle, OklchColor, PaintStyle, Viewport};

        let make_card = |feather: f64| RenderPrimitive {
            id: 77,
            dom_node_id: 77,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, 0.0),
                half_extents_xy: [0.45, 0.35],
                corner_radius: 0.08,
                half_depth_z: 0.0,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-0.45, -0.35, -0.01), Vec3::new(0.45, 0.35, 0.01))
                .expect("aabb"),
            material: MaterialStyle {
                fill: PaintStyle::Solid(OklchColor::new(0.95, 0.0, 0.0, 1.0)),
                stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
                stroke_width: 0.0,
                bevel_radius: 0.0,
                sdf_feather: feather,
                clip_id: None,
                mask_id: None,
                opaque: feather <= 0.0,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        };

        let camera = Camera3D {
            eye: Vec3::new(0.0, 0.0, 2.5),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
            z_near: 0.1,
            z_far: 20.0,
            zoom: 1.0,
            orthographic: true,
        };
        let vp = Viewport::new(96, 96, 1.0, 8);
        let backend = RgbRasterBackend::raw_rgba8();

        let sharp_prims = [make_card(0.0)];
        let mut sharp_in = RenderInput::new(&sharp_prims, &[], &[], camera, vp);
        sharp_in.background = OklchColor::new(0.0, 0.0, 0.0, 1.0);
        let (sharp_rgba, _, _, _) = backend.render_rgba8(&sharp_in).expect("sharp render");

        let soft_prims = [make_card(0.18)];
        let mut soft_in = RenderInput::new(&soft_prims, &[], &[], camera, vp);
        soft_in.background = OklchColor::new(0.0, 0.0, 0.0, 1.0);
        let (soft_rgba, _, _, _) = backend.render_rgba8(&soft_in).expect("soft render");

        // Count intermediate smoothstep pixels (12 < r < 220) — feathered SDF must have wide smooth halo!
        let count_mid = |buf: &[u8]| -> usize {
            buf.as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[0] > 12 && px[0] < 220)
                .count()
        };
        let sharp_mid = count_mid(&sharp_rgba);
        let soft_mid = count_mid(&soft_rgba);
        assert!(
            soft_mid > sharp_mid + 200,
            "CONTRA-04 sdf_feather=0.18 must produce smooth blurred halo pixels (soft_mid={soft_mid} vs sharp_mid={sharp_mid})"
        );
        assert_ne!(sharp_rgba, soft_rgba, "sdf_feather must visually alter rendered RGBA8 buffer");

        // Verify WebGL2 SDF backend packs sdf_feather into payload, JSON, texel buffer, and GLSL 300 es shader
        let webgl = Webgl2SdfBackend::js_module();
        let payload = webgl.build_rebased_payload(&soft_in).expect("webgl payload");
        assert_eq!(payload.primitives_btf.len(), 1);
        assert!((payload.primitives_btf[0].sdf_feather - 0.18f32).abs() < 1e-5);
        let js_out = webgl.render(&soft_in).expect("webgl js render");
        let js_src = core::str::from_utf8(&js_out.bytes).expect("utf8 js");
        assert!(js_src.contains("\"sdf_feather\":0.18"), "JSON must serialize sdf_feather");
        assert!(js_src.contains("p.sdf_feather || 0.0"), "JS packer must pack sdf_feather into texel base+5.w");
        assert!(js_src.contains("sdfFeatherCov("), "GLSL 300 es fragment shader must evaluate sdfFeatherCov");
    }
}
