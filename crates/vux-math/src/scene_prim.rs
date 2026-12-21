//! Frozen full-precision `f64` dual-representation scene primitives, paint/material
//! descriptors, camera, glyph spans, and verified `f64 -> Q16.16` quantization bridges
//! (`VUX-SPEC-03` §3.1.4, `DEF-P3-06`, `DEF-P4-04`).
//!
//! All inner geometric and material types strictly derive `Debug, Clone, Copy, PartialEq`.

pub use crate::error::{Viewport, ViewportSpec};
use crate::color::{OklchColor, relative_luminance};
use crate::curve::{CubicBezier3, Line3, QuadBezier3, RationalConicArc3, Superellipse3};
use crate::det_f64::{abs_f64, require_finite, round_ties_even_f64, sqrt_f64};
use crate::error::{VuxDiagnostic, VuxError, VuxWarningCode};
use crate::fixed::{Mat3Q30, Q16, Q30, Transform3DQ30, Vec3Q16};
use crate::scene_prim_q16::{MaterialStyleQ16, PrimitiveGeomQ16, RenderPrimitiveQ16};
use crate::vec::{Aabb3, Transform3D, Vec2, Vec3};

/// Bounded affine domain-rebasing transform `(p - origin) * inv_scale` mapping arbitrary
/// deep-world coordinates (`±1e6+`) or ultra-deep-zoom extents (`<< 1.0`) into `D_Q = [-128, +128]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Q16RebaseTransform {
    pub origin: Vec3,
    pub scale: f64,
    pub inv_scale: f64,
}

impl Q16RebaseTransform {
    pub const IDENTITY: Self = Self {
        origin: Vec3::ZERO,
        scale: 1.0,
        inv_scale: 1.0,
    };

    /// Computes a lossless Q16 rebasing transform for scene `aabb` and camera `eye`.
    ///
    /// Returns [`Self::IDENTITY`] whenever coordinates already sit well-conditioned inside
    /// `[-64, +64]` with span `>= 1.0`.
    pub fn from_bounds(aabb: Aabb3, eye: Vec3) -> Result<Self, VuxError> {
        aabb.min.require_finite()?;
        aabb.max.require_finite()?;
        eye.require_finite()?;

        let min_all = aabb.min.min(eye);
        let max_all = aabb.max.max(eye);
        let max_abs = min_all
            .x
            .abs()
            .max(min_all.y.abs())
            .max(min_all.z.abs())
            .max(max_all.x.abs())
            .max(max_all.y.abs())
            .max(max_all.z.abs());
        let span = (aabb.max.x - aabb.min.x)
            .max(aabb.max.y - aabb.min.y)
            .max(aabb.max.z - aabb.min.z);
        let eye_span = (max_all.x - min_all.x)
            .max(max_all.y - min_all.y)
            .max(max_all.z - min_all.z);

        if max_abs <= 64.0 && (span >= 1.0 || eye_span >= 1.0 || eye_span <= 1.0e-12) {
            return Ok(Self::IDENTITY);
        }

        let origin = aabb.center();
        let r_box = Vec3::new(
            (aabb.max.x - origin.x).abs().max((aabb.min.x - origin.x).abs()),
            (aabb.max.y - origin.y).abs().max((aabb.min.y - origin.y).abs()),
            (aabb.max.z - origin.z).abs().max((aabb.min.z - origin.z).abs()),
        );
        let r_eye = Vec3::new(
            (eye.x - origin.x).abs(),
            (eye.y - origin.y).abs(),
            (eye.z - origin.z).abs(),
        );
        let max_half = r_box
            .x
            .max(r_box.y)
            .max(r_box.z)
            .max(r_eye.x)
            .max(r_eye.y)
            .max(r_eye.z)
            .max(1.0e-9);
        let scale = max_half / 64.0;
        let inv_scale = 64.0 / max_half;
        require_finite(scale)?;
        require_finite(inv_scale)?;
        Ok(Self {
            origin,
            scale,
            inv_scale,
        })
    }

    #[inline]
    pub fn transform_point(&self, p: Vec3) -> Vec3 {
        (p - self.origin) * self.inv_scale
    }
}

/// Analytical gradient color stop (`offset in [0, 1]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradientStop {
    pub offset: f64,
    pub color: OklchColor,
}

/// 2D contour curve segment for filled SVG `<path>`/`<polygon>`/`<clipPath>`/`<mask>`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ContourSeg2D {
    Line {
        p0: Vec2,
        p1: Vec2,
    },
    Quad {
        p0: Vec2,
        p1: Vec2,
        p2: Vec2,
    },
    Cubic {
        p0: Vec2,
        p1: Vec2,
        p2: Vec2,
        p3: Vec2,
    },
}

/// Analytical paint server descriptor (100% `Copy`, zero per-primitive heap allocations).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PaintStyle {
    Solid(OklchColor),
    LinearGradient {
        p0: Vec2,
        p1: Vec2,
        stops_offset: u32,
        stops_len: u16,
    },
    RadialGradient {
        c0: Vec2,
        r0: f64,
        c1: Vec2,
        r1: f64,
        stops_offset: u32,
        stops_len: u16,
    },
    Pattern {
        tile_w: f64,
        tile_h: f64,
        prim_offset: u32,
        prim_len: u16,
    },
}

/// Analytical surface material & optical descriptor (`Copy`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialStyle {
    pub fill: PaintStyle,
    pub stroke: PaintStyle,
    pub stroke_width: f64,
    pub bevel_radius: f64,
    pub sdf_feather: f64,
    pub clip_id: Option<u32>,
    pub mask_id: Option<u32>,
    pub opaque: bool,
    pub zero_thickness_cull: bool,
}

/// Unified dual-representation 3D scene primitive geometry (`Copy`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PrimitiveGeom {
    Line(Line3),
    QuadBezier(QuadBezier3),
    CubicBezier(CubicBezier3),
    RationalArc(RationalConicArc3),
    Superellipse(Superellipse3),
    Sphere {
        center: Vec3,
        radius: f64,
    },
    /// Isotropic 3D rounded box (`0 <= radius <= min(bx, by, bz)`).
    RoundedBox {
        center: Vec3,
        half_extents: Vec3,
        radius: f64,
    },
    /// Thin 3D UI slab/pill (`0 <= corner_radius <= min(bx, by)`, `0 <= bevel_radius <= min(hz, corner_radius)`).
    ExtrudedRoundedRect {
        center: Vec3,
        half_extents_xy: [f64; 2],
        corner_radius: f64,
        half_depth_z: f64,
        bevel_radius: f64,
    },
    /// Filled 2D analytical contour extruded in Z (SVG `<path>`, `<polygon>`, `<clipPath>`, `<mask>`).
    ClosedContour2D {
        seg_offset: u32,
        seg_len: u32,
        z_center: f64,
        half_depth_z: f64,
        fill_rule_evenodd: bool,
    },
    Capsule {
        a: Vec3,
        b: Vec3,
        radius: f64,
    },
    Torus {
        center: Vec3,
        normal: Vec3,
        major_r: f64,
        minor_r: f64,
    },
    Superquadric {
        center: Vec3,
        semi_axes: Vec3,
        eps1: f64,
        eps2: f64,
        leaf_id: u32,
    },
    QuadPanel {
        corners: [Vec3; 4],
        corner_radius: f64,
        thickness: f64,
    },
    ColorSlice2D {
        center: Vec3,
        half_extents: Vec2,
        hue_rad: f64,
    },
}

/// Complete host `f64` render primitive (`Copy`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderPrimitive {
    pub id: u32,
    pub dom_node_id: u32,
    pub geom: PrimitiveGeom,
    pub transform: Transform3D,
    pub aabb: Aabb3,
    pub material: MaterialStyle,
    pub portal_id: u16,
}

/// Full-precision 3D camera descriptor (`+Y` up, `z_near > 0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera3D {
    pub eye: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub fov_y_rad: f64,
    pub z_near: f64,
    pub z_far: f64,
    pub zoom: f64,
    pub orthographic: bool,
}

/// Full-precision positioned glyph inside flat SoA glyph buffers (`Copy`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionedGlyph {
    pub codepoint: u32,
    pub glyph_idx: u16,
    pub pen_x: f64,
    pub pen_y: f64,
    pub pen_z: f64,
    pub scale: f64,
    pub weight: u16,
    pub slant_rad: f64,
    pub is_combining: bool,
}

/// Lifetime-free `Copy` span referencing a contiguous slice inside `&[PositionedGlyph]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphRunSpan {
    pub start: u32,
    pub len: u32,
    pub size_em: f64,
    pub weight: u16,
    pub slant_rad: f64,
    pub extrude_depth: f64,
    pub tracking: f64,
    pub transform: Transform3D,
    pub color: OklchColor,
    pub dom_node_id: u32,
}

// ============================================================================
// Checked f64 -> Q16.16 / Q2.30 Quantization Bridge (D_Q = [-128.0, +128.0])
// ============================================================================

/// Converts a finite `f64` strictly inside `D_Q = [-128.0, +128.0]` into `Q16` via RNE rounding.
///
/// Rejects `NaN`/`±Inf` with `Err(VuxError::NonFiniteInput)` and `|v| > 128.0` with
/// `Err(VuxError::OutOfDomainQ16)`.
#[inline]
pub fn q16_from_f64_checked(v: f64) -> Result<Q16, VuxError> {
    require_finite(v)?;
    if !(-128.0..=128.0).contains(&v) {
        return Err(VuxError::OutOfDomainQ16);
    }
    let scaled = round_ties_even_f64(v * 65_536.0);
    Ok(Q16(scaled as i32))
}

/// Converts a `Q16` back to exact `f64`.
#[inline]
pub const fn q16_to_f64(q: Q16) -> f64 {
    (q.0 as f64) / 65_536.0
}

/// Converts a finite `f64` inside `[-2.0, +2.0)` into `Q30` via RNE rounding.
#[inline]
pub fn q30_from_f64_checked(v: f64) -> Result<Q30, VuxError> {
    require_finite(v)?;
    if !(-2.0..2.0).contains(&v) {
        return Err(VuxError::DomainOverflow);
    }
    let scaled = round_ties_even_f64(v * ((1u64 << 30) as f64));
    let clamped = scaled.clamp(i32::MIN as f64, i32::MAX as f64);
    Ok(Q30(clamped as i32))
}

/// Converts a `Vec3` inside `D_Q = [-128, +128]` into `Vec3Q16`.
#[inline]
pub fn vec3_to_q16_checked(v: Vec3) -> Result<Vec3Q16, VuxError> {
    Ok(Vec3Q16::new(
        q16_from_f64_checked(v.x)?,
        q16_from_f64_checked(v.y)?,
        q16_from_f64_checked(v.z)?,
    ))
}

fn paint_to_luma_u16(paint: PaintStyle) -> Result<u16, VuxError> {
    let luma = match paint {
        PaintStyle::Solid(col) => relative_luminance(col)?,
        PaintStyle::LinearGradient { .. }
        | PaintStyle::RadialGradient { .. }
        | PaintStyle::Pattern { .. } => 0.5,
    };
    let q = round_ties_even_f64(luma.clamp(0.0, 1.0) * 65_535.0);
    Ok(q.clamp(0.0, 65_535.0) as u16)
}

/// Classification of the 3x3 linear submatrix of a `Transform3D` for Q16/Q30 domain rebasing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Linear3x3Rigidity {
    /// Orthonormal rigid rotation/reflection (`A^T A == I`, exact in `Q30` without rescaling).
    Orthonormal,
    /// Uniformly scaled orthonormal matrix (`A^T A == scale^2 * I`, exact after factoring `scale` into geometry).
    UniformScaleOrthonormal { scale: f64 },
    /// Anisotropic scaling or shear (`A^T A != scale^2 * I`) that cannot preserve exact rigid Q30 SDF distances.
    NonRigid {
        max_col_norm: f64,
        anisotropy_ratio: f64,
    },
}

/// Classifies whether `xf`'s upper-left 3x3 linear matrix is orthonormal, uniformly scaled orthonormal,
/// or non-rigid (sheared / anisotropically scaled).
pub fn classify_linear_3x3_rigidity(xf: &Transform3D) -> Linear3x3Rigidity {
    let m = &xf.m;
    let c0 = Vec3::new(m[0][0], m[1][0], m[2][0]);
    let c1 = Vec3::new(m[0][1], m[1][1], m[2][1]);
    let c2 = Vec3::new(m[0][2], m[1][2], m[2][2]);

    let n0 = c0.length_sq();
    let n1 = c1.length_sq();
    let n2 = c2.length_sq();
    let max_sq = n0.max(n1).max(n2);
    let min_sq = n0.min(n1).min(n2);
    let max_col_norm = sqrt_f64(max_sq.max(0.0));
    let min_col_norm = sqrt_f64(min_sq.max(0.0));
    let anisotropy_ratio = if min_col_norm > 1.0e-15 {
        max_col_norm / min_col_norm
    } else if max_col_norm <= 1.0e-15 {
        1.0
    } else {
        f64::INFINITY
    };

    let d01 = c0.dot(c1);
    let d02 = c0.dot(c2);
    let d12 = c1.dot(c2);

    const ORTHO_EPS: f64 = 1.0e-9;
    if abs_f64(n0 - 1.0) <= ORTHO_EPS
        && abs_f64(n1 - 1.0) <= ORTHO_EPS
        && abs_f64(n2 - 1.0) <= ORTHO_EPS
        && abs_f64(d01) <= ORTHO_EPS
        && abs_f64(d02) <= ORTHO_EPS
        && abs_f64(d12) <= ORTHO_EPS
    {
        return Linear3x3Rigidity::Orthonormal;
    }

    if max_sq > 1.0e-24 {
        let tol = 1.0e-8 * max_sq;
        if abs_f64(n0 - n1) <= tol
            && abs_f64(n0 - n2) <= tol
            && abs_f64(d01) <= tol
            && abs_f64(d02) <= tol
            && abs_f64(d12) <= tol
        {
            return Linear3x3Rigidity::UniformScaleOrthonormal {
                scale: max_col_norm,
            };
        }
    }

    Linear3x3Rigidity::NonRigid {
        max_col_norm,
        anisotropy_ratio,
    }
}

/// Rebases a full-precision host `RenderPrimitive` into `D_Q = [-128, +128]` using `xf`,
/// factoring uniform rigid scales into primitive geometry so `Q30` stays orthonormal, and
/// returning an explicit diagnostic whenever non-rigid 3x3 affine transforms (shear/anisotropy)
/// or external `ClosedContour2D` segments cannot be losslessly rebased without extra metadata.
pub fn rebase_primitive_to_q16_checked(
    p: &RenderPrimitive,
    xf: &Q16RebaseTransform,
) -> Result<(RenderPrimitive, Option<VuxDiagnostic>), VuxError> {
    p.transform.require_finite()?;
    require_finite(xf.inv_scale)?;
    let s = xf.inv_scale;
    if s <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }

    let rigidity = classify_linear_3x3_rigidity(&p.transform);
    let mut diag: Option<VuxDiagnostic> = None;
    let mut uniform_factor = 1.0f64;
    let mut transform = p.transform;

    match rigidity {
        Linear3x3Rigidity::Orthonormal => {}
        Linear3x3Rigidity::UniformScaleOrthonormal { scale } => {
            if scale > 1.0e-12 && abs_f64(scale - 1.0) > 1.0e-9 {
                uniform_factor = scale;
                let inv_k = 1.0 / scale;
                for row in transform.m.iter_mut().take(3) {
                    for cell in row.iter_mut().take(3) {
                        *cell *= inv_k;
                    }
                }
            }
        }
        Linear3x3Rigidity::NonRigid {
            max_col_norm,
            anisotropy_ratio,
        } => {
            diag = Some(VuxDiagnostic {
                code: VuxWarningCode::NonRigidQ16Transform,
                node_id: p.id,
                metric_a: max_col_norm,
                metric_b: if anisotropy_ratio.is_finite() {
                    anisotropy_ratio
                } else {
                    f64::MAX
                },
            });
        }
    }

    if *xf == Q16RebaseTransform::IDENTITY && abs_f64(uniform_factor - 1.0) <= 1.0e-12 {
        return Ok((*p, diag));
    }

    let is_identity = p.transform == Transform3D::IDENTITY;
    let local_s = s * uniform_factor;
    let rebase_pt = |v: Vec3| -> Vec3 { (v - xf.origin) * s };
    let rebase_local = |v: Vec3| -> Vec3 {
        if is_identity {
            (v - xf.origin) * s
        } else {
            v * local_s
        }
    };

    if let PrimitiveGeom::ClosedContour2D { seg_len, .. } = p.geom
        && (*xf != Q16RebaseTransform::IDENTITY || abs_f64(uniform_factor - 1.0) > 1.0e-9)
        && diag.is_none()
    {
        diag = Some(VuxDiagnostic {
            code: VuxWarningCode::ClosedContourRebaseApproximated,
            node_id: p.id,
            metric_a: local_s,
            metric_b: seg_len as f64,
        });
    }

    let geom = match p.geom {
        PrimitiveGeom::Line(l) => PrimitiveGeom::Line(Line3::new(
            rebase_local(l.p0),
            rebase_local(l.p1),
        )),
        PrimitiveGeom::QuadBezier(q) => PrimitiveGeom::QuadBezier(QuadBezier3::new(
            rebase_local(q.p0),
            rebase_local(q.p1),
            rebase_local(q.p2),
        )),
        PrimitiveGeom::CubicBezier(c) => PrimitiveGeom::CubicBezier(CubicBezier3::new(
            rebase_local(c.p0),
            rebase_local(c.p1),
            rebase_local(c.p2),
            rebase_local(c.p3),
        )),
        PrimitiveGeom::RationalArc(a) => PrimitiveGeom::RationalArc(RationalConicArc3::new(
            rebase_local(a.p0),
            rebase_local(a.p1),
            rebase_local(a.p2),
            a.w0,
            a.w1,
            a.w2,
        )),
        PrimitiveGeom::Superellipse(se) => PrimitiveGeom::Superellipse(Superellipse3 {
            center: rebase_local(se.center),
            e1: se.e1,
            e2: se.e2,
            a: se.a * local_s,
            b: se.b * local_s,
            eps: se.eps,
        }),
        PrimitiveGeom::Sphere { center, radius } => PrimitiveGeom::Sphere {
            center: rebase_local(center),
            radius: radius * local_s,
        },
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            radius,
        } => PrimitiveGeom::RoundedBox {
            center: rebase_local(center),
            half_extents: half_extents * local_s,
            radius: radius * local_s,
        },
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            half_depth_z,
            bevel_radius,
        } => PrimitiveGeom::ExtrudedRoundedRect {
            center: rebase_local(center),
            half_extents_xy: [half_extents_xy[0] * local_s, half_extents_xy[1] * local_s],
            corner_radius: corner_radius * local_s,
            half_depth_z: half_depth_z * local_s,
            bevel_radius: bevel_radius * local_s,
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
            z_center: if is_identity {
                (z_center - xf.origin.z) * s
            } else {
                z_center * local_s
            },
            half_depth_z: half_depth_z * local_s,
            fill_rule_evenodd,
        },
        PrimitiveGeom::Capsule { a, b, radius } => PrimitiveGeom::Capsule {
            a: rebase_local(a),
            b: rebase_local(b),
            radius: radius * local_s,
        },
        PrimitiveGeom::Torus {
            center,
            normal,
            major_r,
            minor_r,
        } => PrimitiveGeom::Torus {
            center: rebase_local(center),
            normal,
            major_r: major_r * local_s,
            minor_r: minor_r * local_s,
        },
        PrimitiveGeom::Superquadric {
            center,
            semi_axes,
            eps1,
            eps2,
            leaf_id,
        } => PrimitiveGeom::Superquadric {
            center: rebase_local(center),
            semi_axes: semi_axes * local_s,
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
                rebase_local(corners[0]),
                rebase_local(corners[1]),
                rebase_local(corners[2]),
                rebase_local(corners[3]),
            ],
            corner_radius: corner_radius * local_s,
            thickness: thickness * local_s,
        },
        PrimitiveGeom::ColorSlice2D {
            center,
            half_extents,
            hue_rad,
        } => PrimitiveGeom::ColorSlice2D {
            center: rebase_local(center),
            half_extents: Vec2::new(half_extents.x * local_s, half_extents.y * local_s),
            hue_rad,
        },
    };

    if !is_identity {
        transform.m[0][3] = (transform.m[0][3] - xf.origin.x) * s;
        transform.m[1][3] = (transform.m[1][3] - xf.origin.y) * s;
        transform.m[2][3] = (transform.m[2][3] - xf.origin.z) * s;
    }

    let mut material = p.material;
    material.stroke_width = (material.stroke_width * local_s).min(128.0);
    material.bevel_radius *= local_s;
    material.sdf_feather *= local_s;

    Ok((
        RenderPrimitive {
            id: p.id,
            dom_node_id: p.dom_node_id,
            geom,
            transform,
            aabb: Aabb3 {
                min: rebase_pt(p.aabb.min),
                max: rebase_pt(p.aabb.max),
            },
            material,
            portal_id: p.portal_id,
        },
        diag,
    ))
}

/// Rebases a full-precision host `RenderPrimitive` into `D_Q = [-128, +128]` using `xf`.
///
/// Shifts translations relative to `xf.origin`, scales extents/radii/coordinates by `xf.inv_scale`,
/// and factors any uniform rigid scale out of the 3x3 linear matrix so `Q30` stays orthonormal.
pub fn rebase_primitive_to_q16_domain(
    p: &RenderPrimitive,
    xf: &Q16RebaseTransform,
) -> Result<RenderPrimitive, VuxError> {
    let (rebased, _) = rebase_primitive_to_q16_checked(p, xf)?;
    Ok(rebased)
}

/// Rebases a full-precision host `Camera3D` into `D_Q = [-128, +128]` using `xf`.
pub fn rebase_camera_to_q16_domain(
    cam: Camera3D,
    xf: &Q16RebaseTransform,
) -> Result<Camera3D, VuxError> {
    cam.eye.require_finite()?;
    cam.target.require_finite()?;
    require_finite(xf.inv_scale)?;
    if xf.inv_scale <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    if *xf == Q16RebaseTransform::IDENTITY {
        return Ok(cam);
    }
    let z_near = (cam.z_near * xf.inv_scale).clamp(1.0e-4, 128.0);
    let z_far = (cam.z_far * xf.inv_scale).max(z_near + 1.0e-3);
    Ok(Camera3D {
        eye: xf.transform_point(cam.eye),
        target: xf.transform_point(cam.target),
        up: cam.up,
        fov_y_rad: cam.fov_y_rad,
        z_near,
        z_far,
        zoom: cam.zoom,
        orthographic: cam.orthographic,
    })
}

/// Quantizes a host `RenderPrimitive` (`f64`) into a compact zero-float `RenderPrimitiveQ16`
/// validated strictly on `D_Q = [-128, +128]`.
pub fn quantize_primitive_to_q16(p: &RenderPrimitive) -> Result<RenderPrimitiveQ16, VuxError> {
    p.transform.require_finite()?;
    require_finite(p.material.stroke_width)?;

    let mut rows = [[Q30(0); 3]; 3];
    let mut r = 0;
    while r < 3 {
        let mut c = 0;
        while c < 3 {
            rows[r][c] = q30_from_f64_checked(p.transform.m[r][c])?;
            c += 1;
        }
        r += 1;
    }
    let translation = vec3_to_q16_checked(Vec3::new(
        p.transform.m[0][3],
        p.transform.m[1][3],
        p.transform.m[2][3],
    ))?;
    let transform = Transform3DQ30 {
        linear: Mat3Q30 { rows },
        translation,
    };

    let geom = match p.geom {
        PrimitiveGeom::Line(l) => PrimitiveGeomQ16::Line {
            p0: vec3_to_q16_checked(l.p0)?,
            p1: vec3_to_q16_checked(l.p1)?,
        },
        PrimitiveGeom::QuadBezier(q) => PrimitiveGeomQ16::QuadBezier {
            p0: vec3_to_q16_checked(q.p0)?,
            p1: vec3_to_q16_checked(q.p1)?,
            p2: vec3_to_q16_checked(q.p2)?,
        },
        PrimitiveGeom::CubicBezier(c) => PrimitiveGeomQ16::CubicBezier {
            p0: vec3_to_q16_checked(c.p0)?,
            p1: vec3_to_q16_checked(c.p1)?,
            p2: vec3_to_q16_checked(c.p2)?,
            p3: vec3_to_q16_checked(c.p3)?,
        },
        PrimitiveGeom::RationalArc(a) => PrimitiveGeomQ16::QuadBezier {
            p0: vec3_to_q16_checked(a.p0)?,
            p1: vec3_to_q16_checked(a.p1)?,
            p2: vec3_to_q16_checked(a.p2)?,
        },
        PrimitiveGeom::Superellipse(s) => PrimitiveGeomQ16::RoundedBox {
            center: vec3_to_q16_checked(s.center)?,
            half_extents: vec3_to_q16_checked(Vec3::new(s.a, s.b, 0.0))?,
            radius: q16_from_f64_checked(s.a.min(s.b) * 0.25)?,
        },
        PrimitiveGeom::Sphere { center, radius } => PrimitiveGeomQ16::Sphere {
            center: vec3_to_q16_checked(center)?,
            radius: q16_from_f64_checked(radius)?,
        },
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            radius,
        } => PrimitiveGeomQ16::RoundedBox {
            center: vec3_to_q16_checked(center)?,
            half_extents: vec3_to_q16_checked(half_extents)?,
            radius: q16_from_f64_checked(radius)?,
        },
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            half_depth_z,
            bevel_radius,
        } => {
            let _ = q16_from_f64_checked(corner_radius)?;
            require_finite(bevel_radius)?;
            PrimitiveGeomQ16::RoundedBox {
                center: vec3_to_q16_checked(center)?,
                half_extents: vec3_to_q16_checked(Vec3::new(
                    half_extents_xy[0],
                    half_extents_xy[1],
                    half_depth_z,
                ))?,
                radius: q16_from_f64_checked(corner_radius.min(half_depth_z))?,
            }
        }
        PrimitiveGeom::ClosedContour2D {
            z_center,
            half_depth_z,
            ..
        } => {
            let c = p.aabb.center();
            let he = p.aabb.half_extents();
            PrimitiveGeomQ16::RoundedBox {
                center: vec3_to_q16_checked(Vec3::new(c.x, c.y, z_center))?,
                half_extents: vec3_to_q16_checked(Vec3::new(he.x, he.y, half_depth_z))?,
                radius: Q16(0),
            }
        }
        PrimitiveGeom::Capsule { a, b, radius } => PrimitiveGeomQ16::Capsule {
            a: vec3_to_q16_checked(a)?,
            b: vec3_to_q16_checked(b)?,
            radius: q16_from_f64_checked(radius)?,
        },
        PrimitiveGeom::Torus {
            center,
            major_r,
            minor_r,
            ..
        } => PrimitiveGeomQ16::Torus {
            center: vec3_to_q16_checked(center)?,
            major_r: q16_from_f64_checked(major_r)?,
            minor_r: q16_from_f64_checked(minor_r)?,
        },
        PrimitiveGeom::Superquadric {
            center, semi_axes, ..
        } => PrimitiveGeomQ16::RoundedBox {
            center: vec3_to_q16_checked(center)?,
            half_extents: vec3_to_q16_checked(semi_axes)?,
            radius: Q16(0),
        },
        PrimitiveGeom::QuadPanel {
            corners,
            corner_radius,
            ..
        } => PrimitiveGeomQ16::QuadPanel {
            corners: [
                vec3_to_q16_checked(corners[0])?,
                vec3_to_q16_checked(corners[1])?,
                vec3_to_q16_checked(corners[2])?,
                vec3_to_q16_checked(corners[3])?,
            ],
            corner_radius: q16_from_f64_checked(corner_radius)?,
        },
        PrimitiveGeom::ColorSlice2D {
            center,
            half_extents,
            ..
        } => PrimitiveGeomQ16::RoundedBox {
            center: vec3_to_q16_checked(center)?,
            half_extents: vec3_to_q16_checked(Vec3::new(half_extents.x, half_extents.y, 0.0))?,
            radius: Q16(0),
        },
    };

    let mut flags = 0u8;
    if p.material.opaque {
        flags |= MaterialStyleQ16::FLAG_OPAQUE;
    }
    if p.material.zero_thickness_cull {
        flags |= MaterialStyleQ16::FLAG_ZERO_THICKNESS_CULL;
    }
    let stroke_width_q16 = if p.material.stroke_width <= 0.0 {
        Q16(0)
    } else if p.material.stroke_width > 128.0 {
        return Err(VuxError::OutOfDomainQ16);
    } else {
        q16_from_f64_checked(p.material.stroke_width)?
    };

    let material = MaterialStyleQ16 {
        fill_luma_u16: paint_to_luma_u16(p.material.fill)?,
        stroke_luma_u16: paint_to_luma_u16(p.material.stroke)?,
        stroke_width_q16,
        flags,
    };

    let id = u16::try_from(p.id).map_err(|_| VuxError::OutOfDomainQ16)?;
    let dom_node_id = u16::try_from(p.dom_node_id).map_err(|_| VuxError::OutOfDomainQ16)?;

    Ok(RenderPrimitiveQ16 {
        id,
        dom_node_id,
        geom,
        transform,
        material,
    })
}
