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
use vux_font::{FontMode, eval_glyph_mode1_sdf_f64, stroke_radius_em};
#[cfg(feature = "font-mode2")]
use vux_font::eval_glyph_mode2_sdf_f64;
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
        let (order, max_depth) = collect_bsp_order(input, BspTraverseOrder::BackToFront);
        let mut primitives_drawn = 0u32;
        let mut glyphs_drawn = 0u32;

        // Z-interleaved Back-to-Front draw list (primitives + glyph runs sorted by camera depth,
        // breaking ties with primitives before glyph runs) so foreground panels & modal scrims
        // cleanly occlude background text instead of text bleeding through foreground cards!
        enum DrawItem {
            Prim { idx: usize, order_rank: usize, depth_cam: f64 },
            GlyphRun { idx: usize, depth_cam: f64 },
        }
        let mut items: Vec<DrawItem> = Vec::with_capacity(order.len() + input.glyph_runs.len());
        for (rank, prim_idx) in order.into_iter().enumerate() {
            let prim = &input.primitives[prim_idx];
            let center_w = prim.transform.transform_point(prim.aabb.center());
            let depth_cam = (center_w - rig.eye).dot(rig.forward);
            items.push(DrawItem::Prim {
                idx: prim_idx,
                order_rank: rank,
                depth_cam,
            });
        }
        for (ridx, run) in input.glyph_runs.iter().enumerate() {
            let origin_w = run.transform.transform_point(Vec3::ZERO);
            let depth_cam = (origin_w - rig.eye).dot(rig.forward);
            items.push(DrawItem::GlyphRun {
                idx: ridx,
                depth_cam,
            });
        }
        // Sort descending by camera depth (farthest first); within 1e-4 tolerance preserve BSP rank
        // and paint primitives before coplanar glyph runs.
        items.sort_by(|a, b| {
            let (da, ka, ra) = match *a {
                DrawItem::Prim { depth_cam, order_rank, .. } => (depth_cam, 0u8, order_rank),
                DrawItem::GlyphRun { depth_cam, idx } => (depth_cam, 1u8, idx),
            };
            let (db, kb, rb) = match *b {
                DrawItem::Prim { depth_cam, order_rank, .. } => (depth_cam, 0u8, order_rank),
                DrawItem::GlyphRun { depth_cam, idx } => (depth_cam, 1u8, idx),
            };
            if abs_f64(da - db) > 1.0e-4 {
                db.total_cmp(&da)
            } else {
                ka.cmp(&kb).then_with(|| ra.cmp(&rb))
            }
        });

        for item in items {
            match item {
                DrawItem::Prim { idx, .. } => {
                    let prim = &input.primitives[idx];
                    self.rasterize_primitive(&mut fb, w, h, &rig, prim, input, light)?;
                    primitives_drawn = primitives_drawn.saturating_add(1);
                }
                DrawItem::GlyphRun { idx, .. } => {
                    glyphs_drawn = glyphs_drawn.saturating_add(
                        self.rasterize_single_glyph_run(&mut fb, w, &rig, input, &input.glyph_runs[idx])?,
                    );
                }
            }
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

    #[allow(clippy::too_many_arguments)]
    fn rasterize_primitive(
        &self,
        fb: &mut [LinearRgba],
        w: usize,
        h: usize,
        rig: &CameraRig,
        prim: &RenderPrimitive,
        input: &RenderInput<'_>,
        light: Vec3,
    ) -> Result<(), VuxError> {
        let inv_xf = prim.transform.try_inverse()?;
        match prim.geom {
            PrimitiveGeom::Line(line) => {
                let p0 = prim.transform.transform_point(line.p0);
                let p1 = prim.transform.transform_point(line.p1);
                if let Some((s0, s1)) = rig.clip_and_project_segment(p0, p1) {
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
                    let clip_ctx = prim.material.clip_id.map(|cid| (cid, p0, p1, rig, input));
                    rasterize_screen_segment(fb, w, h, s0, s1, hw, stroke_col, clip_ctx)?;
                }
                Ok(())
            }
            PrimitiveGeom::QuadBezier(q) => {
                let mut pts = Vec::with_capacity(32);
                let _ = flatten_quad_f64(&q, 0.005, |a, b| {
                    if pts.is_empty() {
                        pts.push(a);
                    }
                    pts.push(b);
                })?;
                rasterize_world_polyline(fb, w, h, rig, prim, &pts, input)
            }
            PrimitiveGeom::CubicBezier(c) => {
                let mut pts = Vec::with_capacity(64);
                let _ = flatten_cubic_f64(&c, 0.005, |a, b| {
                    if pts.is_empty() {
                        pts.push(a);
                    }
                    pts.push(b);
                })?;
                rasterize_world_polyline(fb, w, h, rig, prim, &pts, input)
            }
            PrimitiveGeom::RationalArc(arc) => {
                let steps = 24usize;
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let t = (i as f64) / (steps as f64);
                    pts.push(arc.eval(t)?);
                }
                rasterize_world_polyline(fb, w, h, rig, prim, &pts, input)
            }
            PrimitiveGeom::Superellipse(se) => {
                let steps = 48usize;
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let t = (i as f64) / (steps as f64);
                    pts.push(se.eval_bounded(t)?);
                }
                rasterize_world_polyline(fb, w, h, rig, prim, &pts, input)
            }
            PrimitiveGeom::Sphere { center, radius } => {
                if radius <= 0.0 {
                    return Err(VuxError::InvalidDimension);
                }
                let local_min = Vec3::new(center.x - radius, center.y - radius, center.z - radius);
                let local_max = Vec3::new(center.x + radius, center.y + radius, center.z + radius);
                let Some((x0, y0, x1, y1)) =
                    rig.project_aabb_screen_bounds(local_min, local_max, &prim.transform, 2)
                else {
                    return Ok(());
                };
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (ro_w, rd_w) = rig.ray_for_pixel(px as f64 + 0.5, py as f64 + 0.5);
                        let lro = inv_xf.transform_point(ro_w);
                        let lrd = inv_xf.transform_vector(rd_w).normalized_or(rd_w);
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
                            // Anti-alias exact silhouette edge using closest-approach SDF!
                            screen_gradient_aa(d_perp, 1.0, delta_d)
                        } else {
                            screen_gradient_aa(d_perp, 1.0, delta_d)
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
                        let n_world = transform_normal_inv_transpose(&inv_xf, n_local);
                        let uv = Vec2::new(
                            0.5 + (hit_local.x - center.x) / (2.0 * radius),
                            0.5 + (hit_local.y - center.y) / (2.0 * radius),
                        );
                        let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                        if clip_cov <= 0.0 {
                            continue;
                        }
                        let base = eval_paint_style(
                            prim.material.fill,
                            uv,
                            input.gradient_stops,
                            input.pattern_prims,
                        )?;
                        let lit = self.shade_phong(base, n_world, -rd_w, light);
                        blend_over(&mut fb[(py as usize) * w + (px as usize)], lit, cov * clip_cov);
                    }
                }
                Ok(())
            }
            PrimitiveGeom::RoundedBox {
                center,
                half_extents,
                radius,
            } => {
                let local_aabb = Aabb3D::new(center - half_extents, center + half_extents)?;
                let Some((x0, y0, x1, y1)) =
                    rig.project_aabb_screen_bounds(local_aabb.min, local_aabb.max, &prim.transform, 2)
                else {
                    return Ok(());
                };
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (ro_w, rd_w) = rig.ray_for_pixel(px as f64 + 0.5, py as f64 + 0.5);
                        let lro = inv_xf.transform_point(ro_w);
                        let lrd = inv_xf.transform_vector(rd_w).normalized_or(rd_w);
                        let Some((t_hit, min_d, hit_local)) =
                            raymarch_sdf_in_aabb(lro, lrd, local_aabb, |q| {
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
                            screen_gradient_aa(min_d, 1.0, delta_d)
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
                        let n_world = transform_normal_inv_transpose(&inv_xf, n_local);
                        let uv = Vec2::new(
                            0.5 + (hit_local.x - center.x) / (2.0 * half_extents.x.max(1.0e-6)),
                            0.5 + (hit_local.y - center.y) / (2.0 * half_extents.y.max(1.0e-6)),
                        );
                        let base = eval_paint_style(
                            prim.material.fill,
                            uv,
                            input.gradient_stops,
                            input.pattern_prims,
                        )?;
                        let lit = self.shade_phong(base, n_world, -rd_w, light);
                        blend_over(&mut fb[(py as usize) * w + (px as usize)], lit, cov * clip_cov);
                    }
                }
                Ok(())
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
                    local_aabb.min,
                    local_aabb.max,
                    &prim.transform,
                    pad_px,
                ) else {
                    return Ok(());
                };
                let is_thin = half_depth_z <= 1.0e-4;
                let clamped_r = corner_radius.clamp(0.0, bx.min(by).max(0.0));
                let clamped_bevel = bevel_radius.clamp(0.0, half_depth_z.min(clamped_r).max(0.0));
                let stroke_hw = prim.material.stroke_width * 0.5;
                let world_n_flat = transform_normal_inv_transpose(&inv_xf, Vec3::Z);

                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (ro_w, rd_w) = rig.ray_for_pixel(px as f64 + 0.5, py as f64 + 0.5);
                        let lro = inv_xf.transform_point(ro_w);
                        let lrd = inv_xf.transform_vector(rd_w).normalized_or(rd_w);

                        let (hit_local, hit_world, depth_cam, delta_d, fill_cov_raw, n_world) =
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
                                (p, hw_p, dc, dd, screen_gradient_aa(d2, 1.0, dd), world_n_flat)
                            } else {
                                // Analytical flat-front ray-slab fast path for interior rays:
                                // strictly exact zero-SDF intersection and Vec3::Z normal without sphere tracing.
                                let z_front = center.z + half_depth_z;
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
                                            Some(pf)
                                        } else {
                                            None
                                        }
                                    } else {
                                        None
                                    }
                                } else {
                                    None
                                };

                                if let Some(p) = flat_front_hit {
                                    let hw_p = prim.transform.transform_point(p);
                                    let dc = (hw_p - rig.eye).dot(rig.forward).max(rig.z_near);
                                    let dd = rig.pixel_footprint_at(dc);
                                    (p, hw_p, dc, dd, 1.0, world_n_flat)
                                } else {
                                    let Some((t_hit, min_d, p)) =
                                        raymarch_sdf_in_aabb(lro, lrd, local_aabb, |q| {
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
                                    let nw = transform_normal_inv_transpose(&inv_xf, nl);
                                    let fcov = if t_hit.is_some() {
                                        1.0
                                    } else {
                                        screen_gradient_aa(min_d, 1.0, dd)
                                    };
                                    (p, hw_p, dc, dd, fcov, nw)
                                }
                            };
                        let _ = depth_cam;

                        let uv = Vec2::new(
                            0.5 + (hit_local.x - center.x) / (2.0 * bx.max(1.0e-6)),
                            0.5 + (hit_local.y - center.y) / (2.0 * by.max(1.0e-6)),
                        );
                        let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                        if clip_cov <= 0.0 {
                            continue;
                        }

                        let fill_cov = fill_cov_raw * clip_cov;
                        if fill_cov > 0.0 {
                            let base = eval_paint_style(
                                prim.material.fill,
                                uv,
                                input.gradient_stops,
                                input.pattern_prims,
                            )?;
                            let lit = if is_thin {
                                self.shade_panel(base, n_world, -rd_w, light)
                            } else {
                                self.shade_phong(base, n_world, -rd_w, light)
                            };
                            blend_over(&mut fb[(py as usize) * w + (px as usize)], lit, fill_cov);
                        }

                        if stroke_hw > 0.0 {
                            let d_2d = sdf_rounded_rect_2d_f64(
                                Vec2::new(hit_local.x - center.x, hit_local.y - center.y),
                                Vec2::new(bx, by),
                                clamped_r,
                            )?;
                            // True screen-projected pixel footprint delta_d without 0.01 floor (`DEF-RT-07`)!
                            let d_stroke = abs_f64(d_2d) - stroke_hw * delta_d;
                            let s_cov = screen_gradient_aa(d_stroke, 1.0, delta_d) * clip_cov;
                            if s_cov > 0.0 {
                                let sc = eval_paint_style(
                                    prim.material.stroke,
                                    uv,
                                    input.gradient_stops,
                                    input.pattern_prims,
                                )?;
                                blend_over(&mut fb[(py as usize) * w + (px as usize)], sc, s_cov);
                            }
                        }
                    }
                }
                Ok(())
            }
            PrimitiveGeom::ClosedContour2D {
                seg_offset,
                seg_len,
                z_center,
                half_depth_z,
                fill_rule_evenodd,
            } => {
                let segs = checked_subslice(input.contour_segs, seg_offset as usize, seg_len as usize)?;
                if segs.is_empty() {
                    return Ok(());
                }
                let (c_min, c_max) = contour_bounds_2d(segs);
                let hz = half_depth_z.max(0.0);
                let Some((x0, y0, x1, y1)) = rig.project_aabb_screen_bounds(
                    Vec3::new(c_min.x, c_min.y, z_center - hz),
                    Vec3::new(c_max.x, c_max.y, z_center + hz),
                    &prim.transform,
                    2,
                ) else {
                    return Ok(());
                };
                let span_x = (c_max.x - c_min.x).max(1.0e-6);
                let span_y = (c_max.y - c_min.y).max(1.0e-6);
                let n_world = transform_normal_inv_transpose(&inv_xf, Vec3::Z);

                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (ro_w, rd_w) = rig.ray_for_pixel(px as f64 + 0.5, py as f64 + 0.5);
                        let lro = inv_xf.transform_point(ro_w);
                        let lrd = inv_xf.transform_vector(rd_w).normalized_or(rd_w);
                        if abs_f64(lrd.z) <= 1.0e-12 {
                            continue;
                        }
                        let t = (z_center - lro.z) / lrd.z;
                        if t <= 0.0 {
                            continue;
                        }
                        let hit = lro + lrd * t;
                        let hit_world = prim.transform.transform_point(hit);
                        let p2 = hit.xy();
                        let d_contour = eval_closed_contour_2d_sdf(p2, segs, fill_rule_evenodd)?;
                        let depth_cam = (hit_world - rig.eye)
                            .dot(rig.forward)
                            .max(rig.z_near);
                        let delta_d = rig.pixel_footprint_at(depth_cam);
                        let clip_cov = eval_clip_coverage(prim.material.clip_id, hit_world.xy(), delta_d, input)?;
                        let cov = screen_gradient_aa(d_contour, 1.0, delta_d) * clip_cov;
                        if cov <= 0.0 {
                            continue;
                        }
                        let uv = Vec2::new((p2.x - c_min.x) / span_x, (p2.y - c_min.y) / span_y);
                        let base = eval_paint_style(
                            prim.material.fill,
                            uv,
                            input.gradient_stops,
                            input.pattern_prims,
                        )?;
                        let lit = self.shade_panel(base, n_world, -rd_w, light);
                        blend_over(&mut fb[(py as usize) * w + (px as usize)], lit, cov);
                    }
                }
                Ok(())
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
                let Some((x0, y0, x1, y1)) =
                    rig.project_aabb_screen_bounds(l_min, l_max, &prim.transform, 2)
                else {
                    return Ok(());
                };
                let center = (corners[0] + corners[1] + corners[2] + corners[3]) * 0.25;
                let e1_vec = corners[1] - corners[0];
                let e2_vec = corners[3] - corners[0];
                let w_panel = e1_vec.length();
                let h_panel = e2_vec.length();
                if w_panel <= 1.0e-12 || h_panel <= 1.0e-12 {
                    return Ok(());
                }
                let u_axis = e1_vec / w_panel;
                let v_axis = e2_vec / h_panel;
                let n_local = u_axis.cross(v_axis).normalized_or(Vec3::Z);
                let n_world = transform_normal_inv_transpose(&inv_xf, n_local);
                let bx = 0.5 * w_panel;
                let by = 0.5 * h_panel;
                let cr = corner_radius.clamp(0.0, bx.min(by));

                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (ro_w, rd_w) = rig.ray_for_pixel(px as f64 + 0.5, py as f64 + 0.5);
                        let lro = inv_xf.transform_point(ro_w);
                        let lrd = inv_xf.transform_vector(rd_w).normalized_or(rd_w);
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
                        let cov = screen_gradient_aa(d2, 1.0, delta_d) * clip_cov;
                        if cov <= 0.0 {
                            continue;
                        }
                        let uv = Vec2::new(0.5 + lx / w_panel, 0.5 + ly / h_panel);
                        let base = eval_paint_style(
                            prim.material.fill,
                            uv,
                            input.gradient_stops,
                            input.pattern_prims,
                        )?;
                        let lit = self.shade_panel(base, n_world, -rd_w, light);
                        blend_over(&mut fb[(py as usize) * w + (px as usize)], lit, cov);
                    }
                }
                Ok(())
            }
            PrimitiveGeom::Capsule { a, b, radius } => {
                let r_pad = Vec3::new(radius, radius, radius);
                let local_aabb = Aabb3D::new(a.min(b) - r_pad, a.max(b) + r_pad)?;
                let Some((x0, y0, x1, y1)) =
                    rig.project_aabb_screen_bounds(local_aabb.min, local_aabb.max, &prim.transform, 2)
                else {
                    return Ok(());
                };
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (ro_w, rd_w) = rig.ray_for_pixel(px as f64 + 0.5, py as f64 + 0.5);
                        let lro = inv_xf.transform_point(ro_w);
                        let lrd = inv_xf.transform_vector(rd_w).normalized_or(rd_w);
                        let Some((t_hit, min_d, hit)) =
                            raymarch_sdf_in_aabb(lro, lrd, local_aabb, |q| sdf_capsule_f64(q, a, b, radius))?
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
                            screen_gradient_aa(min_d, 1.0, delta_d)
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
                        let nw = transform_normal_inv_transpose(&inv_xf, nl);
                        let base = eval_paint_style(
                            prim.material.fill,
                            Vec2::new(0.5, 0.5),
                            input.gradient_stops,
                            input.pattern_prims,
                        )?;
                        let lit = self.shade_phong(base, nw, -rd_w, light);
                        blend_over(&mut fb[(py as usize) * w + (px as usize)], lit, cov * clip_cov);
                    }
                }
                Ok(())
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
                let Some((x0, y0, x1, y1)) =
                    rig.project_aabb_screen_bounds(local_aabb.min, local_aabb.max, &prim.transform, 2)
                else {
                    return Ok(());
                };
                let axis = normal.normalized_or(Vec3::Z);
                let ref_v = if abs_f64(axis.z) < 0.9 { Vec3::Z } else { Vec3::X };
                let u_ax = ref_v.cross(axis).normalized_or(Vec3::X);
                let v_ax = axis.cross(u_ax);
                let torus_sdf = |q: Vec3| -> Result<f64, VuxError> {
                    let r = q - center;
                    let local_t = Vec3::new(r.dot(u_ax), r.dot(v_ax), r.dot(axis));
                    sdf_torus_f64(local_t, major_r, minor_r)
                };

                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (ro_w, rd_w) = rig.ray_for_pixel(px as f64 + 0.5, py as f64 + 0.5);
                        let lro = inv_xf.transform_point(ro_w);
                        let lrd = inv_xf.transform_vector(rd_w).normalized_or(rd_w);
                        let Some((t_hit, min_d, hit)) =
                            raymarch_sdf_in_aabb(lro, lrd, local_aabb, torus_sdf)?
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
                            screen_gradient_aa(min_d, 1.0, delta_d)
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
                        let nw = transform_normal_inv_transpose(&inv_xf, nl);
                        let base = eval_paint_style(
                            prim.material.fill,
                            Vec2::new(0.5, 0.5),
                            input.gradient_stops,
                            input.pattern_prims,
                        )?;
                        let lit = self.shade_phong(base, nw, -rd_w, light);
                        blend_over(&mut fb[(py as usize) * w + (px as usize)], lit, cov * clip_cov);
                    }
                }
                Ok(())
            }
            PrimitiveGeom::Superquadric {
                center,
                semi_axes,
                eps1,
                eps2,
                ..
            } => {
                let local_aabb = Aabb3D::new(center - semi_axes, center + semi_axes)?;
                let Some((x0, y0, x1, y1)) =
                    rig.project_aabb_screen_bounds(local_aabb.min, local_aabb.max, &prim.transform, 2)
                else {
                    return Ok(());
                };
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (ro_w, rd_w) = rig.ray_for_pixel(px as f64 + 0.5, py as f64 + 0.5);
                        let lro = inv_xf.transform_point(ro_w);
                        let lrd = inv_xf.transform_vector(rd_w).normalized_or(rd_w);
                        let Some((t_hit, min_d, hit)) =
                            raymarch_sdf_in_aabb(lro, lrd, local_aabb, |q| {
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
                            screen_gradient_aa(min_d, 1.0, delta_d)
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
                        let nw = transform_normal_inv_transpose(&inv_xf, nl);
                        let base = eval_paint_style(
                            prim.material.fill,
                            Vec2::new(0.5, 0.5),
                            input.gradient_stops,
                            input.pattern_prims,
                        )?;
                        let lit = self.shade_phong(base, nw, -rd_w, light);
                        blend_over(&mut fb[(py as usize) * w + (px as usize)], lit, cov * clip_cov);
                    }
                }
                Ok(())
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
                    return Ok(());
                };
                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let (ro_w, rd_w) = rig.ray_for_pixel(px as f64 + 0.5, py as f64 + 0.5);
                        let lro = inv_xf.transform_point(ro_w);
                        let lrd = inv_xf.transform_vector(rd_w).normalized_or(rd_w);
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
                            blend_over(&mut fb[(py as usize) * w + (px as usize)], col, cov);
                        }
                    }
                }
                Ok(())
            }
        }
    }

    /// Evaluates a single `GlyphRunSpan` strictly via analytical `vux-font` Mode 1 / Mode 2 SDFs
    /// with screen-space Jacobian gradient-normalized AA (ZERO OS/bitmap fonts!).
    fn rasterize_single_glyph_run(
        &self,
        fb: &mut [LinearRgba],
        w: usize,
        rig: &CameraRig,
        input: &RenderInput<'_>,
        run: &vux_font::GlyphRunSpan,
    ) -> Result<u32, VuxError> {
        let mut drawn = 0u32;
        for run in core::iter::once(run) {
            let start = run.start as usize;
            let end = start
                .saturating_add(run.len as usize)
                .min(input.positioned_glyphs.len());
            if start >= end {
                continue;
            }
            let inv_run = run.transform.try_inverse()?;
            let col = oklch_to_linear_srgb_clamped(run.color)?;
            let use_mode2 = run.style.mode == FontMode::Mode2MultiMasterClosed;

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

                let ray_to_em = |px_f: f64, py_f: f64| -> Option<Vec2> {
                    let (ro_w, rd_w) = rig.ray_for_pixel(px_f, py_f);
                    let lro = inv_run.transform_point(ro_w);
                    let lrd = inv_run.transform_vector(rd_w).normalized_or(rd_w);
                    if abs_f64(lrd.z) <= 1.0e-12 {
                        return None;
                    }
                    let t = (g.pen_z - lro.z) / lrd.z;
                    if t <= 0.0 {
                        return None;
                    }
                    let p = lro + lrd * t;
                    let ly = (p.y - g.pen_y) * inv_s;
                    let lx = (p.x - g.pen_x - shear * (p.y - g.pen_y)) * inv_s;
                    Some(Vec2::new(lx, ly))
                };

                for py in y0..=y1 {
                    for px in x0..=x1 {
                        let cx = px as f64 + 0.5;
                        let cy = py as f64 + 0.5;
                        let Some(em) = ray_to_em(cx, cy) else {
                            continue;
                        };
                        // Quick em-box rejection before exact Bézier evaluation.
                        if em.x < -0.35 || em.x > 1.35 || em.y < -0.45 || em.y > 1.20 {
                            continue;
                        }
                        let sdf_em = eval_glyph_sdf(g.glyph_idx, g.weight, em, r_em, use_mode2)?;

                        // Theorem 1.1 exact screen-space Jacobian norm in em/pixel (foreshortening-invariant!).
                        let em_dx = ray_to_em(cx + 1.0, cy).unwrap_or(em) - em;
                        let em_dy = ray_to_em(cx, cy + 1.0).unwrap_or(em) - em;
                        let j_norm = sqrt_f64(0.5 * (em_dx.length_sq() + em_dy.length_sq()))
                            .max(1.0e-6);

                        let cov = screen_gradient_aa(sdf_em, 1.0, j_norm);
                        if cov > 0.0 {
                            blend_over(&mut fb[(py as usize) * w + (px as usize)], col, cov);
                        }
                    }
                }
                drawn = drawn.saturating_add(1);
            }
        }
        Ok(drawn)
    }
}

#[inline]
fn eval_glyph_sdf(
    glyph_idx: u16,
    weight: u16,
    em: Vec2,
    r_em: f64,
    use_mode2: bool,
) -> Result<f64, VuxError> {
    #[cfg(feature = "font-mode2")]
    if use_mode2 {
        return eval_glyph_mode2_sdf_f64(glyph_idx, weight, em);
    }
    let _ = (weight, use_mode2);
    eval_glyph_mode1_sdf_f64(glyph_idx, em, r_em)
}

/// Linear-sRGB straight-alpha Porter-Duff `source-over` blending (`DEF-RT-09`).
///
/// Unpremultiplies `out_rgb = (src_rgb * sa + dst_rgb * dst_a * (1 - sa)) / out_a` so
/// semi-transparent foreground layers over transparent (`a < 1`) PNG backgrounds decode
/// with exact straight-alpha RFC 2083 luminance and zero dark halos.
#[inline]
fn blend_over(dst: &mut LinearRgba, src: LinearRgba, coverage: f64) {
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

/// Bounded sphere-tracing inside an inflated AABB, returning `(Option<t_hit>, min_signed_dist, best_point)`.
fn raymarch_sdf_in_aabb<F>(
    ro: Vec3,
    rd: Vec3,
    aabb: Aabb3D,
    mut sdf: F,
) -> Result<Option<(Option<f64>, f64, Vec3)>, VuxError>
where
    F: FnMut(Vec3) -> Result<f64, VuxError>,
{
    let diag = (aabb.max - aabb.min).length().max(1.0e-6);
    let pad = Vec3::new(diag * 0.05, diag * 0.05, diag * 0.05);
    let expanded = Aabb3D {
        min: aabb.min - pad,
        max: aabb.max + pad,
    };
    let Some((t_enter, t_exit)) = intersect_ray_aabb(ro, rd, expanded) else {
        return Ok(None);
    };

    let mut t = t_enter;
    let mut min_d = f64::INFINITY;
    let mut best_p = ro + rd * t;
    let hit_eps = (diag * 1.0e-4).clamp(1.0e-9, 1.0e-3);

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
        if d <= hit_eps {
            return Ok(Some((Some(t), d, p)));
        }
        t += d.max(hit_eps);
    }

    if min_d < diag * 0.08 {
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

/// Evaluates exact analytical signed distance and winding rule (nonzero or even-odd) for `ClosedContour2D`.
pub(crate) fn eval_closed_contour_2d_sdf(
    p: Vec2,
    segs: &[ContourSeg2D],
    fill_rule_evenodd: bool,
) -> Result<f64, VuxError> {
    let mut min_dist = f64::INFINITY;
    let mut winding = 0i32;

    for &seg in segs {
        match seg {
            ContourSeg2D::Line { p0, p1 } => {
                let d = dist_line_2d(p, p0, p1);
                if d < min_dist {
                    min_dist = d;
                }
                winding += winding_line_2d_f64(p, p0, p1)?;
            }
            ContourSeg2D::Quad { p0, p1, p2 } => {
                let d = sdf_quad_bezier_2d_f64(p, p0, p1, p2)?;
                if d < min_dist {
                    min_dist = d;
                }
                winding += winding_quad_bezier_2d_f64(p, p0, p1, p2)?;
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
                    let d = dist_line_2d(p, prev, curr);
                    if d < min_dist {
                        min_dist = d;
                    }
                    winding += winding_line_2d_f64(p, prev, curr)?;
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

/// Rasterizes a 2D anti-aliased stroke segment `(a, b)` with half-width `hw` pixels onto `fb`,
/// enforcing optional analytical `clip_id` masking (`DEF-RT-12`).
#[allow(clippy::too_many_arguments)]
fn rasterize_screen_segment(
    fb: &mut [LinearRgba],
    w: usize,
    h: usize,
    a: Vec2,
    b: Vec2,
    hw: f64,
    col: LinearRgba,
    clip_ctx: Option<(u32, Vec3, Vec3, &CameraRig, &RenderInput<'_>)>,
) -> Result<(), VuxError> {
    let pad = ceil_f64(hw + 1.5) as i32;
    let x0 = (floor_f64(a.x.min(b.x)) as i32).saturating_sub(pad);
    let y0 = (floor_f64(a.y.min(b.y)) as i32).saturating_sub(pad);
    let x1 = (ceil_f64(a.x.max(b.x)) as i32).saturating_add(pad);
    let y1 = (ceil_f64(a.y.max(b.y)) as i32).saturating_add(pad);
    let wm = (w as i32) - 1;
    let hm = (h as i32) - 1;
    if x1 < 0 || y1 < 0 || x0 > wm || y0 > hm {
        return Ok(());
    }
    let sx0 = x0.clamp(0, wm) as usize;
    let sy0 = y0.clamp(0, hm) as usize;
    let sx1 = x1.clamp(0, wm) as usize;
    let sy1 = y1.clamp(0, hm) as usize;
    let ba = b - a;
    let lsq = ba.length_sq();
    for py in sy0..=sy1 {
        for px in sx0..=sx1 {
            let p = Vec2::new(px as f64 + 0.5, py as f64 + 0.5);
            let h_param = if lsq <= 1.0e-30 {
                0.0
            } else {
                ((p - a).dot(ba) / lsq).clamp(0.0, 1.0)
            };
            let d = (p - a - ba * h_param).length() - hw;
            let mut cov = screen_gradient_aa(d, 1.0, 1.0);
            if cov > 0.0 {
                if let Some((cid, wa, wb, rig, input)) = clip_ctx {
                    let w_pt = wa.lerp(wb, h_param);
                    let depth = (w_pt - rig.eye).dot(rig.forward).max(rig.z_near);
                    let delta_d = rig.pixel_footprint_at(depth);
                    cov *= eval_clip_coverage(Some(cid), w_pt.xy(), delta_d, input)?;
                }
                if cov > 0.0 {
                    blend_over(&mut fb[py * w + px], col, cov);
                }
            }
        }
    }
    Ok(())
}

/// Projects and rasterizes a world-space curve polyline with analytical anti-aliased stroke.
fn rasterize_world_polyline(
    fb: &mut [LinearRgba],
    w: usize,
    h: usize,
    rig: &CameraRig,
    prim: &RenderPrimitive,
    local_pts: &[Vec3],
    input: &RenderInput<'_>,
) -> Result<(), VuxError> {
    if local_pts.len() < 2 {
        return Ok(());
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
    for pair in local_pts.windows(2) {
        let wa = prim.transform.transform_point(pair[0]);
        let wb = prim.transform.transform_point(pair[1]);
        if let Some((sa, sb)) = rig.clip_and_project_segment(wa, wb) {
            let clip_ctx = prim.material.clip_id.map(|cid| (cid, wa, wb, rig, input));
            rasterize_screen_segment(fb, w, h, sa, sb, hw, col, clip_ctx)?;
        }
    }
    Ok(())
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
