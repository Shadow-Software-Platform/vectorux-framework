//! Domain-Agnostic Analytical Data Visualization & Dual Lowering (`REQ-SEM-03`).

use std::collections::VecDeque;

use vux_bsp::{BspTraverseOrder, RenderBsp3D};
use vux_math::det_f64::{ln_f64, tan_f64};
use vux_math::splat::{GaussianSplat3D, SplatRenderMode};
use vux_math::{
    Camera3D, OklchColor, PrimitiveGeom, RenderPrimitive, Vec3, linear_srgb_to_srgb8,
    oklch_data_cylinder, oklch_to_linear_srgb_clamped,
};
use vux_runtime::builder::{Element, splat_viewport};
use vux_runtime::scene::{
    SplatAccessibilitySummary, SplatCamera, SplatClusterLandmark, SplatSourceRef, UiNodeKind,
    VectorDrawCmd,
};

use crate::error::{SemDiagCode, SemError, norm_zero_f32, norm_zero_f64, require_finite_f32, require_finite_f64};

/// Continuous scale mapping with strict IEEE 754 domain validation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScaleMapping {
    Linear {
        domain_min: f64,
        domain_max: f64,
        range_min: f64,
        range_max: f64,
    },
    Log10 {
        domain_min: f64,
        domain_max: f64,
        range_min: f64,
        range_max: f64,
    },
}

impl ScaleMapping {
    pub fn new_linear(
        domain_min: f64,
        domain_max: f64,
        range_min: f64,
        range_max: f64,
    ) -> Result<Self, SemError> {
        let d0 = require_finite_f64(domain_min, "ScaleMapping::domain_min")?;
        let d1 = require_finite_f64(domain_max, "ScaleMapping::domain_max")?;
        let r0 = require_finite_f64(range_min, "ScaleMapping::range_min")?;
        let r1 = require_finite_f64(range_max, "ScaleMapping::range_max")?;
        if d0 >= d1 {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidScaleBounds,
                detail: format!("ScaleMapping Linear requires domain_min < domain_max, got [{d0}, {d1}]"),
            });
        }
        Ok(Self::Linear {
            domain_min: d0,
            domain_max: d1,
            range_min: r0,
            range_max: r1,
        })
    }

    pub fn new_log10(
        domain_min: f64,
        domain_max: f64,
        range_min: f64,
        range_max: f64,
    ) -> Result<Self, SemError> {
        let d0 = require_finite_f64(domain_min, "ScaleMapping::domain_min")?;
        let d1 = require_finite_f64(domain_max, "ScaleMapping::domain_max")?;
        let r0 = require_finite_f64(range_min, "ScaleMapping::range_min")?;
        let r1 = require_finite_f64(range_max, "ScaleMapping::range_max")?;
        if d0 <= 0.0 || d0 >= d1 {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidScaleBounds,
                detail: format!("ScaleMapping Log10 requires 0 < domain_min < domain_max, got [{d0}, {d1}]"),
            });
        }
        Ok(Self::Log10 {
            domain_min: d0,
            domain_max: d1,
            range_min: r0,
            range_max: r1,
        })
    }

    pub fn map(&self, value: f64) -> Result<f64, SemError> {
        let v = require_finite_f64(value, "ScaleMapping::value")?;
        match *self {
            Self::Linear {
                domain_min,
                domain_max,
                range_min,
                range_max,
            } => {
                let denom = (domain_max - domain_min).max(1.0e-12);
                let t = (v - domain_min) / denom;
                Ok(norm_zero_f64(range_min + t * (range_max - range_min)))
            }
            Self::Log10 {
                domain_min,
                domain_max,
                range_min,
                range_max,
            } => {
                if v <= 0.0 {
                    return Err(SemError::InvalidConstraint {
                        code: SemDiagCode::InvalidScaleBounds,
                        detail: format!("Log10 scale requires positive input > 0, got {v}"),
                    });
                }
                let l0 = ln_f64(domain_min) / core::f64::consts::LN_10;
                let l1 = ln_f64(domain_max) / core::f64::consts::LN_10;
                let denom = (l1 - l0).max(1.0e-12);
                let t = (ln_f64(v) / core::f64::consts::LN_10 - l0) / denom;
                Ok(norm_zero_f64(range_min + t * (range_max - range_min)))
            }
        }
    }
}

/// Perceptual OKLCH data color ramp anchored to `vux_math::oklch_data_cylinder`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorRamp {
    pub hue_start_u: f64,
    pub hue_end_u: f64,
    pub chroma_u: f64,
}

impl Default for ColorRamp {
    fn default() -> Self {
        Self {
            hue_start_u: -1.5,
            hue_end_u: 1.5,
            chroma_u: 1.5,
        }
    }
}

impl ColorRamp {
    pub fn sample_oklch(&self, norm_t: f64) -> Result<OklchColor, SemError> {
        let t = require_finite_f64(norm_t, "ColorRamp::norm_t")?.clamp(0.0, 1.0);
        let u_l = -1.2 + 2.6 * t;
        let u_h = self.hue_start_u + (self.hue_end_u - self.hue_start_u) * t;
        Ok(oklch_data_cylinder(u_l, self.chroma_u, u_h)?)
    }

    pub fn sample_srgb8(&self, norm_t: f64) -> Result<[u8; 4], SemError> {
        let ok = self.sample_oklch(norm_t)?;
        let lin = oklch_to_linear_srgb_clamped(ok)?;
        let s = linear_srgb_to_srgb8(lin);
        Ok([s.r, s.g, s.b, s.a])
    }
}

/// Bounded O(1) circular ring buffer for streaming observation samples.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamingRingBuffer<T> {
    capacity: usize,
    items: VecDeque<T>,
    total_pushed: u64,
}

impl<T> StreamingRingBuffer<T> {
    pub fn new(capacity: usize) -> Result<Self, SemError> {
        if capacity == 0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: String::from("StreamingRingBuffer capacity must be >= 1"),
            });
        }
        Ok(Self {
            capacity,
            items: VecDeque::with_capacity(capacity),
            total_pushed: 0,
        })
    }

    #[inline]
    pub fn push(&mut self, item: T) {
        if self.items.len() == self.capacity {
            self.items.pop_front();
        }
        self.items.push_back(item);
        self.total_pushed = self.total_pushed.saturating_add(1);
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    #[inline]
    pub fn total_pushed(&self) -> u64 {
        self.total_pushed
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.items.iter()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// Domain-agnostic nested hierarchical interval span.
#[derive(Debug, Clone, PartialEq)]
pub struct IntervalHierarchySpan {
    pub id: String,
    pub label: String,
    pub depth: u16,
    pub start: f64,
    pub duration: f64,
    pub value: f64,
    pub status_norm: f64,
}

impl IntervalHierarchySpan {
    pub fn validate(&self) -> Result<(), SemError> {
        require_finite_f64(self.start, "IntervalHierarchySpan::start")?;
        let d = require_finite_f64(self.duration, "IntervalHierarchySpan::duration")?;
        require_finite_f64(self.value, "IntervalHierarchySpan::value")?;
        require_finite_f64(self.status_norm, "IntervalHierarchySpan::status_norm")?;
        if d < 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidSeriesData,
                detail: format!("IntervalHierarchySpan '{}' duration must be >= 0", self.id),
            });
        }
        Ok(())
    }
}

/// Domain-agnostic analytical visualization series variants.
#[derive(Debug, Clone, PartialEq)]
pub enum DataSeriesSpec {
    ExplicitCurve2D {
        id: String,
        points: Vec<[f64; 2]>,
        color: OklchColor,
    },
    ParametricCurve3D {
        id: String,
        points: Vec<Vec3>,
        color: OklchColor,
    },
    ExplicitSurface3D {
        id: String,
        rows: usize,
        cols: usize,
        grid: Vec<Vec3>,
        color: OklchColor,
    },
    ImplicitSdf3D {
        id: String,
        iso_contours: Vec<Vec<Vec3>>,
        color: OklchColor,
    },
    VectorField3D {
        id: String,
        samples: Vec<(Vec3, Vec3)>,
        color: OklchColor,
    },
    Scatter3D {
        id: String,
        points: Vec<(Vec3, OklchColor, f64)>,
    },
    Bar3D {
        id: String,
        bars: Vec<(Vec3, [f64; 3], OklchColor)>,
    },
    ParallelCoords3D {
        id: String,
        axes: Vec<String>,
        polylines: Vec<(Vec<Vec3>, OklchColor)>,
    },
    IntervalHierarchySpan(Vec<IntervalHierarchySpan>),
    TopologyNodeGraph {
        id: String,
        nodes: Vec<(String, Vec3, f64, OklchColor)>,
        edges: Vec<(usize, usize, OklchColor)>,
    },
}

impl DataSeriesSpec {
    pub fn validate(&self) -> Result<(), SemError> {
        match self {
            Self::ExplicitCurve2D { points, color, .. } => {
                color.require_finite()?;
                for p in points {
                    require_finite_f64(p[0], "ExplicitCurve2D.x")?;
                    require_finite_f64(p[1], "ExplicitCurve2D.y")?;
                }
            }
            Self::ParametricCurve3D { points, color, .. } => {
                color.require_finite()?;
                for p in points {
                    p.require_finite()?;
                }
            }
            Self::ExplicitSurface3D {
                rows,
                cols,
                grid,
                color,
                ..
            } => {
                color.require_finite()?;
                if *rows == 0 || *cols == 0 || grid.len() != rows.saturating_mul(*cols) {
                    return Err(SemError::InvalidDimension {
                        code: SemDiagCode::InvalidSeriesData,
                        detail: format!(
                            "ExplicitSurface3D grid length {} != {rows}*{cols}",
                            grid.len()
                        ),
                    });
                }
                for p in grid {
                    p.require_finite()?;
                }
            }
            Self::ImplicitSdf3D {
                iso_contours,
                color,
                ..
            } => {
                color.require_finite()?;
                for loop_pts in iso_contours {
                    for p in loop_pts {
                        p.require_finite()?;
                    }
                }
            }
            Self::VectorField3D { samples, color, .. } => {
                color.require_finite()?;
                for (pos, dir) in samples {
                    pos.require_finite()?;
                    dir.require_finite()?;
                }
            }
            Self::Scatter3D { points, .. } => {
                for (pos, col, rad) in points {
                    pos.require_finite()?;
                    col.require_finite()?;
                    let r = require_finite_f64(*rad, "Scatter3D::radius")?;
                    if r < 0.0 {
                        return Err(SemError::InvalidDimension {
                            code: SemDiagCode::InvalidSeriesData,
                            detail: format!("Scatter3D radius must be >= 0, got {r}"),
                        });
                    }
                }
            }
            Self::Bar3D { bars, .. } => {
                for (base, ext, col) in bars {
                    base.require_finite()?;
                    require_finite_f64(ext[0], "Bar3D::w")?;
                    require_finite_f64(ext[1], "Bar3D::h")?;
                    require_finite_f64(ext[2], "Bar3D::d")?;
                    col.require_finite()?;
                }
            }
            Self::ParallelCoords3D { polylines, .. } => {
                for (pts, col) in polylines {
                    col.require_finite()?;
                    for p in pts {
                        p.require_finite()?;
                    }
                }
            }
            Self::IntervalHierarchySpan(spans) => {
                for s in spans {
                    s.validate()?;
                }
            }
            Self::TopologyNodeGraph { nodes, edges, .. } => {
                for (_, pos, rad, col) in nodes {
                    pos.require_finite()?;
                    require_finite_f64(*rad, "TopologyNodeGraph::radius")?;
                    col.require_finite()?;
                }
                for &(a, b, col) in edges {
                    col.require_finite()?;
                    if a >= nodes.len() || b >= nodes.len() {
                        return Err(SemError::UnknownId {
                            code: SemDiagCode::UnknownNode,
                            detail: format!("Topology edge ({a}, {b}) out of node bounds"),
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

/// Deterministic level-of-detail decimation helpers.
pub struct LodCulledDataset;

impl LodCulledDataset {
    /// Deterministic Largest-Triangle-Three-Buckets (LTTB) downsampling for 2D series.
    pub fn decimate_lttb(points: &[[f64; 2]], budget: usize) -> Result<Vec<[f64; 2]>, SemError> {
        for p in points {
            require_finite_f64(p[0], "LTTB::x")?;
            require_finite_f64(p[1], "LTTB::y")?;
        }
        if budget < 2 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("LTTB budget must be >= 2, got {budget}"),
            });
        }
        if points.len() <= budget {
            return Ok(points.to_vec());
        }
        let mut out = Vec::with_capacity(budget);
        let bucket_size = (points.len() - 2) as f64 / (budget - 2) as f64;
        let mut a = 0usize;
        out.push(points[a]);

        for i in 0..(budget - 2) {
            let avg_start = ((i + 1) as f64 * bucket_size).floor() as usize + 1;
            let avg_end = (((i + 2) as f64 * bucket_size).floor() as usize + 1).min(points.len());
            let mut avg_x = 0.0;
            let mut avg_y = 0.0;
            let avg_len = (avg_end.saturating_sub(avg_start)).max(1) as f64;
            for p in &points[avg_start..avg_end] {
                avg_x += p[0];
                avg_y += p[1];
            }
            avg_x /= avg_len;
            avg_y /= avg_len;

            let range_offs = (i as f64 * bucket_size).floor() as usize + 1;
            let range_to = (((i + 1) as f64 * bucket_size).floor() as usize + 1).min(points.len() - 1);
            let pa = points[a];
            let mut max_area = -1.0f64;
            let mut next_a = range_offs;
            for (idx, pb) in points.iter().enumerate().take(range_to).skip(range_offs) {
                let area = ((pa[0] - avg_x) * (pb[1] - pa[1]) - (pa[0] - pb[0]) * (avg_y - pa[1]))
                    .abs()
                    * 0.5;
                if area > max_area {
                    max_area = area;
                    next_a = idx;
                }
            }
            out.push(points[next_a]);
            a = next_a;
        }
        out.push(points[points.len() - 1]);
        Ok(out)
    }

    /// Deterministic spatial stride decimation preserving endpoints.
    pub fn decimate_stride_3d(points: &[Vec3], budget: usize) -> Result<Vec<Vec3>, SemError> {
        for p in points {
            p.require_finite()?;
        }
        if budget == 0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: String::from("Stride budget must be >= 1"),
            });
        }
        if points.len() <= budget {
            return Ok(points.to_vec());
        }
        if budget == 1 {
            return Ok(vec![points[0]]);
        }
        let mut out = Vec::with_capacity(budget);
        let last = points.len() - 1;
        for i in 0..budget {
            let idx = (i * last) / (budget - 1);
            out.push(points[idx]);
        }
        Ok(out)
    }
}

/// Unified 3D analytical scene lowered to `VectorCanvas` and/or `SplatViewport` (`0 B` Z-buffer).
#[derive(Debug, Clone)]
pub struct Analytical3DScene {
    pub camera: Camera3D,
    pub primitives: Vec<RenderPrimitive>,
    pub series: Vec<DataSeriesSpec>,
    pub bsp: Option<RenderBsp3D>,
    pub splats: Vec<GaussianSplat3D>,
    pub cluster_landmarks: Vec<SplatClusterLandmark>,
    pub background: OklchColor,
}

impl Default for Analytical3DScene {
    fn default() -> Self {
        Self {
            camera: Camera3D {
                eye: Vec3::new(0.0, 2.5, 6.0),
                target: Vec3::ZERO,
                up: Vec3::Y,
                fov_y_rad: core::f64::consts::FRAC_PI_3,
                z_near: 0.1,
                z_far: 200.0,
                zoom: 1.0,
                orthographic: false,
            },
            primitives: Vec::new(),
            series: Vec::new(),
            bsp: None,
            splats: Vec::new(),
            cluster_landmarks: Vec::new(),
            background: OklchColor::new(0.14, 0.02, 4.4, 1.0),
        }
    }
}

impl Analytical3DScene {
    pub fn validate(&self) -> Result<(), SemError> {
        self.camera.eye.require_finite()?;
        self.camera.target.require_finite()?;
        self.camera.up.require_finite()?;
        let fov = require_finite_f64(self.camera.fov_y_rad, "Camera3D::fov_y_rad")?;
        let zn = require_finite_f64(self.camera.z_near, "Camera3D::z_near")?;
        let zf = require_finite_f64(self.camera.z_far, "Camera3D::z_far")?;
        let zm = require_finite_f64(self.camera.zoom, "Camera3D::zoom")?;
        if fov <= 0.0 || fov >= core::f64::consts::PI || zn <= 0.0 || zf <= zn || zm <= 0.0 {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidCameraPose,
                detail: format!(
                    "Invalid Camera3D parameters fov={fov}, z_near={zn}, z_far={zf}, zoom={zm}"
                ),
            });
        }
        let fwd = self.camera.target - self.camera.eye;
        if fwd.length() <= 1.0e-12 {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidCameraPose,
                detail: String::from("Camera3D eye and target must not coincide"),
            });
        }
        if self.camera.up.length() <= 1.0e-12 {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidCameraPose,
                detail: String::from("Camera3D up vector must be non-zero"),
            });
        }
        if fwd.cross(self.camera.up).length() <= 1.0e-12 {
            return Err(SemError::InvalidConstraint {
                code: SemDiagCode::InvalidCameraPose,
                detail: String::from("Camera3D view direction and up vector must not be collinear"),
            });
        }
        self.background.require_finite()?;
        for prim in &self.primitives {
            validate_primitive(prim)?;
        }
        for s in &self.series {
            s.validate()?;
        }
        for sp in &self.splats {
            sp.center.require_finite()?;
            sp.scale.require_finite()?;
            for q in sp.rot_quat {
                require_finite_f64(q, "GaussianSplat3D::rot_quat")?;
            }
            let q_norm_sq: f64 = sp.rot_quat.iter().map(|&q| q * q).sum();
            if !q_norm_sq.is_finite() || q_norm_sq <= 1.0e-24 {
                return Err(SemError::InvalidConstraint {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: String::from("GaussianSplat3D rot_quat must have non-zero finite norm"),
                });
            }
            sp.color.require_finite()?;
            require_finite_f64(sp.opacity, "GaussianSplat3D::opacity")?;
        }
        for lm in &self.cluster_landmarks {
            for c in lm.centroid {
                require_finite_f64(c, "SplatClusterLandmark::centroid")?;
            }
            for s in lm.spread_1sigma {
                let sv = require_finite_f64(s, "SplatClusterLandmark::spread_1sigma")?;
                if sv < 0.0 {
                    return Err(SemError::InvalidDimension {
                        code: SemDiagCode::InvalidSeriesData,
                        detail: format!(
                            "SplatClusterLandmark '{}' spread_1sigma must be >= 0, got {sv}",
                            lm.label
                        ),
                    });
                }
            }
        }
        Ok(())
    }
}

fn validate_paint_style(paint: vux_math::PaintStyle) -> Result<(), SemError> {
    match paint {
        vux_math::PaintStyle::Solid(c) => {
            c.require_finite()?;
        }
        vux_math::PaintStyle::LinearGradient { p0, p1, .. } => {
            p0.require_finite()?;
            p1.require_finite()?;
        }
        vux_math::PaintStyle::RadialGradient { c0, r0, c1, r1, .. } => {
            c0.require_finite()?;
            c1.require_finite()?;
            let a = require_finite_f64(r0, "RadialGradient::r0")?;
            let b = require_finite_f64(r1, "RadialGradient::r1")?;
            if a < 0.0 || b < 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: format!("RadialGradient radii must be >= 0, got ({a}, {b})"),
                });
            }
        }
        vux_math::PaintStyle::Pattern { tile_w, tile_h, .. } => {
            let tw = require_finite_f64(tile_w, "Pattern::tile_w")?;
            let th = require_finite_f64(tile_h, "Pattern::tile_h")?;
            if tw < 0.0 || th < 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: format!("Pattern tile size must be >= 0, got ({tw}, {th})"),
                });
            }
        }
    }
    Ok(())
}

fn validate_primitive(prim: &RenderPrimitive) -> Result<(), SemError> {
    prim.transform.require_finite()?;
    prim.aabb.min.require_finite()?;
    prim.aabb.max.require_finite()?;
    validate_paint_style(prim.material.fill)?;
    validate_paint_style(prim.material.stroke)?;
    let sw = require_finite_f64(prim.material.stroke_width, "MaterialStyle::stroke_width")?;
    let br = require_finite_f64(prim.material.bevel_radius, "MaterialStyle::bevel_radius")?;
    let sf = require_finite_f64(prim.material.sdf_feather, "MaterialStyle::sdf_feather")?;
    if sw < 0.0 || br < 0.0 || sf < 0.0 {
        return Err(SemError::InvalidDimension {
            code: SemDiagCode::InvalidSeriesData,
            detail: String::from("MaterialStyle stroke_width/bevel_radius/sdf_feather must be >= 0"),
        });
    }

    match prim.geom {
        PrimitiveGeom::Line(l) => {
            l.p0.require_finite()?;
            l.p1.require_finite()?;
        }
        PrimitiveGeom::QuadBezier(q) => {
            q.p0.require_finite()?;
            q.p1.require_finite()?;
            q.p2.require_finite()?;
        }
        PrimitiveGeom::CubicBezier(c) => {
            c.p0.require_finite()?;
            c.p1.require_finite()?;
            c.p2.require_finite()?;
            c.p3.require_finite()?;
        }
        PrimitiveGeom::RationalArc(r) => {
            r.p0.require_finite()?;
            r.p1.require_finite()?;
            r.p2.require_finite()?;
            let w0 = require_finite_f64(r.w0, "RationalConicArc3::w0")?;
            let w1 = require_finite_f64(r.w1, "RationalConicArc3::w1")?;
            let w2 = require_finite_f64(r.w2, "RationalConicArc3::w2")?;
            if w0 <= 0.0 || w1 <= 0.0 || w2 <= 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: String::from("RationalConicArc3 weights must be > 0"),
                });
            }
        }
        PrimitiveGeom::Superellipse(s) => {
            s.center.require_finite()?;
            s.e1.require_finite()?;
            s.e2.require_finite()?;
            let a = require_finite_f64(s.a, "Superellipse3::a")?;
            let b = require_finite_f64(s.b, "Superellipse3::b")?;
            let eps = require_finite_f64(s.eps, "Superellipse3::eps")?;
            if a <= 0.0 || b <= 0.0 || eps <= 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: String::from("Superellipse3 semi-axes and eps must be > 0"),
                });
            }
        }
        PrimitiveGeom::Sphere { center, radius } => {
            center.require_finite()?;
            let r = require_finite_f64(radius, "PrimitiveGeom::Sphere.radius")?;
            if r < 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: format!("Sphere radius must be >= 0, got {r}"),
                });
            }
        }
        PrimitiveGeom::RoundedBox {
            center,
            half_extents,
            radius,
        } => {
            center.require_finite()?;
            half_extents.require_finite()?;
            let r = require_finite_f64(radius, "PrimitiveGeom::RoundedBox.radius")?;
            if r < 0.0 || half_extents.x < 0.0 || half_extents.y < 0.0 || half_extents.z < 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: String::from("RoundedBox extents and radius must be >= 0"),
                });
            }
        }
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            half_depth_z,
            bevel_radius,
        } => {
            center.require_finite()?;
            let hx = require_finite_f64(half_extents_xy[0], "ExtrudedRoundedRect::hx")?;
            let hy = require_finite_f64(half_extents_xy[1], "ExtrudedRoundedRect::hy")?;
            let cr = require_finite_f64(corner_radius, "ExtrudedRoundedRect::corner_radius")?;
            let hz = require_finite_f64(half_depth_z, "ExtrudedRoundedRect::half_depth_z")?;
            let bv = require_finite_f64(bevel_radius, "ExtrudedRoundedRect::bevel_radius")?;
            if hx < 0.0 || hy < 0.0 || cr < 0.0 || hz < 0.0 || bv < 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: String::from("ExtrudedRoundedRect dimensions must be >= 0"),
                });
            }
        }
        PrimitiveGeom::ClosedContour2D {
            z_center,
            half_depth_z,
            ..
        } => {
            require_finite_f64(z_center, "ClosedContour2D::z_center")?;
            let hz = require_finite_f64(half_depth_z, "ClosedContour2D::half_depth_z")?;
            if hz < 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: format!("ClosedContour2D half_depth_z must be >= 0, got {hz}"),
                });
            }
        }
        PrimitiveGeom::Capsule { a, b, radius } => {
            a.require_finite()?;
            b.require_finite()?;
            let r = require_finite_f64(radius, "PrimitiveGeom::Capsule.radius")?;
            if r < 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: format!("Capsule radius must be >= 0, got {r}"),
                });
            }
        }
        PrimitiveGeom::Torus {
            center,
            normal,
            major_r,
            minor_r,
        } => {
            center.require_finite()?;
            normal.require_finite()?;
            let maj = require_finite_f64(major_r, "PrimitiveGeom::Torus.major_r")?;
            let min = require_finite_f64(minor_r, "PrimitiveGeom::Torus.minor_r")?;
            if maj < 0.0 || min < 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: format!("Torus radii must be >= 0, got ({maj}, {min})"),
                });
            }
        }
        PrimitiveGeom::Superquadric {
            center,
            semi_axes,
            eps1,
            eps2,
            ..
        } => {
            center.require_finite()?;
            semi_axes.require_finite()?;
            require_finite_f64(eps1, "PrimitiveGeom::Superquadric.eps1")?;
            require_finite_f64(eps2, "PrimitiveGeom::Superquadric.eps2")?;
        }
        PrimitiveGeom::QuadPanel {
            corners,
            corner_radius,
            thickness,
        } => {
            for c in corners {
                c.require_finite()?;
            }
            let cr = require_finite_f64(corner_radius, "QuadPanel::corner_radius")?;
            let th = require_finite_f64(thickness, "QuadPanel::thickness")?;
            if cr < 0.0 || th < 0.0 {
                return Err(SemError::InvalidDimension {
                    code: SemDiagCode::InvalidSeriesData,
                    detail: String::from("QuadPanel corner_radius and thickness must be >= 0"),
                });
            }
        }
        PrimitiveGeom::ColorSlice2D {
            center,
            half_extents,
            hue_rad,
        } => {
            center.require_finite()?;
            half_extents.require_finite()?;
            require_finite_f64(hue_rad, "ColorSlice2D::hue_rad")?;
        }
    }
    Ok(())
}

/// Reusable deterministic 3D camera projection basis with exact near-plane clipping and 3D-to-2D picking.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraBasis {
    eye: Vec3,
    fwd: Vec3,
    right: Vec3,
    up: Vec3,
    half_h: f64,
    half_w: f64,
    z_near: f64,
    ortho_scale: f64,
    orthographic: bool,
    w: f64,
    h: f64,
}

impl CameraBasis {
    pub fn from_camera(cam: &Camera3D, w: f64, h: f64) -> Result<Self, SemError> {
        let fwd = (cam.target - cam.eye).try_normalize()?;
        let right = fwd.cross(cam.up).try_normalize()?;
        let up = right.cross(fwd).try_normalize()?;
        let half_h = tan_f64(0.5 * cam.fov_y_rad).max(1.0e-6) / cam.zoom.max(1.0e-6);
        let aspect = (w / h.max(1.0)).max(1.0e-4);
        let half_w = half_h * aspect;
        let ortho_scale = (cam.target - cam.eye).length().max(1.0) * half_h;
        Ok(Self {
            eye: cam.eye,
            fwd,
            right,
            up,
            half_h,
            half_w,
            z_near: cam.z_near,
            ortho_scale,
            orthographic: cam.orthographic,
            w,
            h,
        })
    }

    #[inline]
    pub fn eye(&self) -> Vec3 {
        self.eye
    }

    #[inline]
    pub fn forward(&self) -> Vec3 {
        self.fwd
    }

    #[inline]
    pub fn right(&self) -> Vec3 {
        self.right
    }

    #[inline]
    pub fn up(&self) -> Vec3 {
        self.up
    }

    #[inline]
    pub fn z_near(&self) -> f64 {
        self.z_near
    }

    #[inline]
    pub fn half_h(&self) -> f64 {
        self.half_h
    }

    #[inline]
    pub fn half_w(&self) -> f64 {
        self.half_w
    }

    #[inline]
    pub fn width(&self) -> f64 {
        self.w
    }

    #[inline]
    pub fn height(&self) -> f64 {
        self.h
    }

    #[inline]
    pub fn orthographic(&self) -> bool {
        self.orthographic
    }

    #[inline]
    pub fn ortho_scale(&self) -> f64 {
        self.ortho_scale
    }

    /// Projects a world point using `f64` camera-relative subtraction -> `(px, py, depth)`.
    pub fn project(&self, p: Vec3) -> Option<(f32, f32, f64)> {
        let rel = p - self.eye;
        let zd = rel.dot(self.fwd);
        if !zd.is_finite() || zd < self.z_near {
            return None;
        }
        let tx = rel.dot(self.right);
        let ty = rel.dot(self.up);
        let (ndc_x, ndc_y) = if self.orthographic {
            let ow = (self.ortho_scale * (self.w / self.h)).max(1.0e-6);
            let oh = self.ortho_scale.max(1.0e-6);
            (tx / ow, ty / oh)
        } else {
            (tx / (zd * self.half_w), ty / (zd * self.half_h))
        };
        let px = norm_zero_f32(((ndc_x + 1.0) * 0.5 * self.w) as f32);
        let py = norm_zero_f32(((1.0 - ndc_y) * 0.5 * self.h) as f32);
        if px.is_finite() && py.is_finite() {
            Some((px, py, zd))
        } else {
            None
        }
    }

    /// Clips a 3D line segment against the camera near plane `z = z_near` and projects to 2D.
    pub fn project_line_clipped(&self, mut p0: Vec3, mut p1: Vec3) -> Option<([f32; 2], [f32; 2])> {
        let z0 = self.depth_of(p0);
        let z1 = self.depth_of(p1);
        let zn = self.z_near + 1.0e-4;
        if !z0.is_finite() || !z1.is_finite() || (z0 < zn && z1 < zn) {
            return None;
        }
        if z0 < zn {
            let t = ((zn - z0) / (z1 - z0)).clamp(0.0, 1.0);
            p0 = p0 + (p1 - p0) * t;
        } else if z1 < zn {
            let t = ((zn - z1) / (z0 - z1)).clamp(0.0, 1.0);
            p1 = p1 + (p0 - p1) * t;
        }
        let (x0, y0, _) = self.project(p0)?;
        let (x1, y1, _) = self.project(p1)?;
        Some(([x0, y0], [x1, y1]))
    }

    /// Clips a 3D polygon against `z >= z_near` (3D Sutherland-Hodgman) and projects to 2D screen vertices.
    pub fn project_polygon_clipped(&self, poly: &[Vec3]) -> Vec<[f32; 2]> {
        if poly.len() < 3 {
            return Vec::new();
        }
        let zn = self.z_near + 1.0e-4;
        let mut clipped = Vec::with_capacity(poly.len() + 2);
        let mut prev = poly[poly.len() - 1];
        let mut prev_z = self.depth_of(prev);
        let mut prev_in = prev_z.is_finite() && prev_z >= zn;
        for &curr in poly {
            let curr_z = self.depth_of(curr);
            let curr_in = curr_z.is_finite() && curr_z >= zn;
            if curr_in {
                if !prev_in && prev_z.is_finite() && (curr_z - prev_z).abs() > 1.0e-12 {
                    let t = ((zn - prev_z) / (curr_z - prev_z)).clamp(0.0, 1.0);
                    clipped.push(prev + (curr - prev) * t);
                }
                clipped.push(curr);
            } else if prev_in && curr_z.is_finite() && (prev_z - curr_z).abs() > 1.0e-12 {
                let t = ((zn - prev_z) / (curr_z - prev_z)).clamp(0.0, 1.0);
                clipped.push(prev + (curr - prev) * t);
            }
            prev = curr;
            prev_z = curr_z;
            prev_in = curr_in;
        }
        let mut out = Vec::with_capacity(clipped.len());
        for p in clipped {
            if let Some((x, y, _)) = self.project(p) {
                out.push([x, y]);
            }
        }
        out
    }

    /// 3D-to-2D screen hit-testing: returns the closest candidate within `hit_radius_px` (front-most tie-break).
    pub fn pick_nearest_screen<T: Clone>(
        &self,
        px: f64,
        py: f64,
        candidates: &[(T, Vec3, f64)],
    ) -> Option<T> {
        let mut best: Option<(f64, f64, T)> = None;
        for (id, world_pos, hit_radius_px) in candidates {
            if let Some((sx, sy, depth)) = self.project(*world_pos) {
                let dx = sx as f64 - px;
                let dy = sy as f64 - py;
                let dist_sq = dx * dx + dy * dy;
                let r = hit_radius_px.max(6.0);
                if dist_sq <= r * r {
                    let replace = match &best {
                        None => true,
                        Some((best_d2, best_depth, _)) => {
                            dist_sq < *best_d2 - 16.0
                                || ((dist_sq - *best_d2).abs() <= 16.0 && depth < *best_depth)
                        }
                    };
                    if replace {
                        best = Some((dist_sq, depth, id.clone()));
                    }
                }
            }
        }
        best.map(|(_, _, id)| id)
    }

    pub fn depth_of(&self, p: Vec3) -> f64 {
        (p - self.eye).dot(self.fwd)
    }
}

/// Converts a perceptual [`OklchColor`] to clamped straight sRGB `[r, g, b, a]`.
pub fn oklch_to_rgba(c: OklchColor) -> [u8; 4] {
    match oklch_to_linear_srgb_clamped(c) {
        Ok(lin) => {
            let s = linear_srgb_to_srgb8(lin);
            [s.r, s.g, s.b, s.a]
        }
        Err(_) => [180, 200, 230, 255],
    }
}

#[inline]
fn shade_rgba(col: [u8; 4], factor: f64, alpha_override: Option<u8>) -> [u8; 4] {
    let f = factor.clamp(0.18, 1.35);
    [
        ((col[0] as f64 * f).round().clamp(0.0, 255.0)) as u8,
        ((col[1] as f64 * f).round().clamp(0.0, 255.0)) as u8,
        ((col[2] as f64 * f).round().clamp(0.0, 255.0)) as u8,
        alpha_override.unwrap_or(col[3]),
    ]
}

#[inline]
fn scene_key_light() -> Vec3 {
    Vec3::new(0.45, 0.78, 0.43)
        .try_normalize()
        .unwrap_or(Vec3::Y)
}

fn prim_color(p: &RenderPrimitive) -> [u8; 4] {
    match p.material.fill {
        vux_math::PaintStyle::Solid(c) if c.a > 0.01 => oklch_to_rgba(c),
        _ => match p.material.stroke {
            vux_math::PaintStyle::Solid(c) => oklch_to_rgba(c),
            _ => [120, 196, 255, 255],
        },
    }
}

fn emit_primitive_cmds(
    basis: &CameraBasis,
    prim: &RenderPrimitive,
    wireframe: bool,
    out: &mut Vec<VectorDrawCmd>,
) -> Result<(), SemError> {
    let col = prim_color(prim);
    let sw_f64 = require_finite_f64(prim.material.stroke_width, "MaterialStyle::stroke_width")?;
    let sw = sw_f64.clamp(0.75, 4.0) as f32;
    let xf = |v: Vec3| prim.transform.transform_point(v);

    match prim.geom {
        PrimitiveGeom::Line(l) => {
            if let Some(([x0, y0], [x1, y1])) = basis.project_line_clipped(xf(l.p0), xf(l.p1)) {
                out.push(VectorDrawCmd::Line {
                    x0,
                    y0,
                    x1,
                    y1,
                    color: col,
                    width: sw,
                });
            }
        }
        PrimitiveGeom::QuadBezier(q) => {
            let mut pts = Vec::with_capacity(17);
            for i in 0..=16 {
                let t = (i as f64) / 16.0;
                if let Ok(wp) = q.evaluate(t)
                    && let Some((x, y, _)) = basis.project(xf(wp))
                {
                    pts.push([x, y]);
                }
            }
            if pts.len() >= 2 {
                out.push(VectorDrawCmd::Polyline {
                    points: pts,
                    color: col,
                    width: sw,
                    closed: false,
                });
            }
        }
        PrimitiveGeom::CubicBezier(c) => {
            if let (Some(a), Some(b), Some(d), Some(e)) = (
                basis.project(xf(c.p0)),
                basis.project(xf(c.p1)),
                basis.project(xf(c.p2)),
                basis.project(xf(c.p3)),
            ) {
                out.push(VectorDrawCmd::CubicBezier {
                    p0: [a.0, a.1],
                    p1: [b.0, b.1],
                    p2: [d.0, d.1],
                    p3: [e.0, e.1],
                    color: col,
                    width: sw,
                });
            }
        }
        PrimitiveGeom::Sphere { center, radius } => {
            let r_checked = require_finite_f64(radius, "Sphere::radius")?;
            let wc = xf(center);
            if let Some((cx, cy, zd)) = basis.project(wc) {
                let raw_r = if basis.orthographic {
                    (r_checked / basis.ortho_scale.max(1e-6)) * 0.5 * basis.h
                } else {
                    (r_checked / (zd * basis.half_h).max(1e-6)) * 0.5 * basis.h
                };
                let r_finite = require_finite_f64(raw_r, "Sphere::projected_radius")?;
                let r_px = r_finite.clamp(1.5, basis.w.min(basis.h) * 0.5) as f32;
                out.push(VectorDrawCmd::Circle {
                    cx,
                    cy,
                    r: r_px,
                    fill: if wireframe { None } else { Some(col) },
                    stroke: Some(col),
                    stroke_width: sw,
                });
            }
        }
        PrimitiveGeom::Capsule { a, b, radius } => {
            let r_checked = require_finite_f64(radius, "Capsule::radius")?;
            if let Some(([x0, y0], [x1, y1])) = basis.project_line_clipped(xf(a), xf(b)) {
                let w_px = require_finite_f64(r_checked * 4.0, "Capsule::stroke_width")?
                    .clamp(1.2, 8.0) as f32;
                out.push(VectorDrawCmd::Line {
                    x0,
                    y0,
                    x1,
                    y1,
                    color: col,
                    width: w_px,
                });
            }
        }
        PrimitiveGeom::QuadPanel { corners, .. } => {
            let wc = [xf(corners[0]), xf(corners[1]), xf(corners[2]), xf(corners[3])];
            let pts = basis.project_polygon_clipped(&wc);
            if pts.len() >= 3 {
                if wireframe {
                    out.push(VectorDrawCmd::Polygon {
                        points: pts,
                        fill: None,
                        stroke: Some(col),
                        stroke_width: sw,
                    });
                } else {
                    let normal = (wc[1] - wc[0])
                        .cross(wc[3] - wc[0])
                        .try_normalize()
                        .unwrap_or(Vec3::Y);
                    let ndotl = normal.dot(scene_key_light()).abs();
                    let shaded = shade_rgba(col, 0.58 + 0.45 * ndotl, Some(col[3].max(160)));
                    let edge = shade_rgba(col, 1.15, Some(220));
                    out.push(VectorDrawCmd::Polygon {
                        points: pts,
                        fill: Some(shaded),
                        stroke: Some(edge),
                        stroke_width: sw.min(1.3),
                    });
                }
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
            emit_3d_box(basis, xf(center), half_extents, col, sw, wireframe, out);
        }
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            half_depth_z,
            ..
        } => {
            emit_3d_box(
                basis,
                xf(center),
                Vec3::new(half_extents_xy[0], half_extents_xy[1], half_depth_z),
                col,
                sw,
                wireframe,
                out,
            );
        }
        _ => {
            let c = prim.aabb.center();
            let he = (prim.aabb.max - prim.aabb.min) * 0.5;
            emit_3d_box(basis, c, he, col, sw, wireframe, out);
        }
    }
    Ok(())
}

/// Renders a true perspective-projected 3D box (6 back-face-culled, Lambert-lit, painter-sorted
/// `VectorDrawCmd::Polygon` faces in Solid mode; 12 near-plane-clipped 3D edges in Wireframe mode).
fn emit_3d_box(
    basis: &CameraBasis,
    center: Vec3,
    he: Vec3,
    col: [u8; 4],
    sw: f32,
    wireframe: bool,
    out: &mut Vec<VectorDrawCmd>,
) {
    let corners = [
        Vec3::new(center.x - he.x, center.y - he.y, center.z - he.z), // 0: ---
        Vec3::new(center.x + he.x, center.y - he.y, center.z - he.z), // 1: +--
        Vec3::new(center.x + he.x, center.y + he.y, center.z - he.z), // 2: ++-
        Vec3::new(center.x - he.x, center.y + he.y, center.z - he.z), // 3: -+-
        Vec3::new(center.x - he.x, center.y - he.y, center.z + he.z), // 4: --+
        Vec3::new(center.x + he.x, center.y - he.y, center.z + he.z), // 5: +-+
        Vec3::new(center.x + he.x, center.y + he.y, center.z + he.z), // 6: +++
        Vec3::new(center.x - he.x, center.y + he.y, center.z + he.z), // 7: -++
    ];
    if !wireframe {
        // Outward-facing quads with exact outward normals.
        let faces: [([usize; 4], Vec3); 6] = [
            ([0, 3, 2, 1], Vec3::new(0.0, 0.0, -1.0)), // -Z
            ([4, 5, 6, 7], Vec3::new(0.0, 0.0, 1.0)),  // +Z
            ([0, 4, 7, 3], Vec3::new(-1.0, 0.0, 0.0)), // -X
            ([1, 2, 6, 5], Vec3::new(1.0, 0.0, 0.0)),  // +X
            ([0, 1, 5, 4], Vec3::new(0.0, -1.0, 0.0)), // -Y
            ([3, 7, 6, 2], Vec3::new(0.0, 1.0, 0.0)),  // +Y
        ];
        let light = scene_key_light();
        type ProjectedFace = (f64, Vec<[f32; 2]>, [u8; 4], [u8; 4]);
        let mut visible: Vec<ProjectedFace> = Vec::with_capacity(3);
        for (idx, normal) in faces {
            let fc = (corners[idx[0]] + corners[idx[1]] + corners[idx[2]] + corners[idx[3]]) * 0.25;
            let to_cam = basis.eye() - fc;
            if normal.dot(to_cam) <= 0.0 {
                continue;
            }
            let quad = [corners[idx[0]], corners[idx[1]], corners[idx[2]], corners[idx[3]]];
            let pts = basis.project_polygon_clipped(&quad);
            if pts.len() >= 3 {
                let ndotl = normal.dot(light).clamp(0.0, 1.0);
                let fill = shade_rgba(col, 0.48 + 0.56 * ndotl, Some(col[3].max(210)));
                let edge = shade_rgba(col, 1.18, Some(220));
                visible.push((basis.depth_of(fc), pts, fill, edge));
            }
        }
        // Painter order: farthest face first.
        visible.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, pts, fill, edge) in visible {
            out.push(VectorDrawCmd::Polygon {
                points: pts,
                fill: Some(fill),
                stroke: Some(edge),
                stroke_width: sw.clamp(0.7, 1.25),
            });
        }
        return;
    }
    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (a, b) in EDGES {
        if let Some(([x0, y0], [x1, y1])) = basis.project_line_clipped(corners[a], corners[b]) {
            out.push(VectorDrawCmd::Line {
                x0,
                y0,
                x1,
                y1,
                color: col,
                width: sw,
            });
        }
    }
}

/// Projects an [`Analytical3DScene`] into pure-vector [`VectorDrawCmd`]s (`0 B` Z-buffer).
///
/// Uses Tier-2 `RenderBsp3D` (`BackToFront` painter traversal) when present, or deterministic
/// camera-depth sorting otherwise, with `RenderMode::Wireframe` structural outlining.
pub fn project_scene_to_vector_canvas(
    scene: &Analytical3DScene,
    w: f32,
    h: f32,
    wireframe: bool,
) -> Result<Vec<VectorDrawCmd>, SemError> {
    scene.validate()?;
    let wf = require_finite_f32(w, "project_scene_to_vector_canvas::w")? as f64;
    let hf = require_finite_f32(h, "project_scene_to_vector_canvas::h")? as f64;
    if wf <= 0.0 || hf <= 0.0 {
        return Err(SemError::InvalidDimension {
            code: SemDiagCode::InvalidDimension,
            detail: format!("Canvas dimensions must be > 0, got {wf}x{hf}"),
        });
    }

    let basis = CameraBasis::from_camera(&scene.camera, wf, hf)?;
    let mut cmds = Vec::new();

    // 1. Project RenderPrimitives in exact BSP / painter order (0 B Z-buffer).
    if let Some(ref bsp) = scene.bsp {
        let mut prim_err: Option<SemError> = None;
        let slice = bsp.as_slice();
        slice.traverse_f64(scene.camera.eye, BspTraverseOrder::BackToFront, |idx| {
            if prim_err.is_none()
                && let Some(prim) = scene.primitives.get(idx as usize)
                && let Err(e) = emit_primitive_cmds(&basis, prim, wireframe, &mut cmds)
            {
                prim_err = Some(e);
            }
        });
        if let Some(e) = prim_err {
            return Err(e);
        }
    } else if !scene.primitives.is_empty() {
        let mut order: Vec<(f64, usize)> = scene
            .primitives
            .iter()
            .enumerate()
            .map(|(i, p)| (basis.depth_of(p.aabb.center()), i))
            .collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        for (_, idx) in order {
            emit_primitive_cmds(&basis, &scene.primitives[idx], wireframe, &mut cmds)?;
        }
    }

    // 2. Project DataSeriesSpec entries.
    for s in &scene.series {
        match s {
            DataSeriesSpec::ExplicitCurve2D { points, color, .. } => {
                if points.len() >= 2 {
                    let rgba = oklch_to_rgba(*color);
                    let mut min_x = f64::INFINITY;
                    let mut max_x = f64::NEG_INFINITY;
                    let mut min_y = f64::INFINITY;
                    let mut max_y = f64::NEG_INFINITY;
                    for &[x, y] in points {
                        min_x = min_x.min(x);
                        max_x = max_x.max(x);
                        min_y = min_y.min(y);
                        max_y = max_y.max(y);
                    }
                    let dx = (max_x - min_x).max(1.0e-12);
                    let dy = (max_y - min_y).max(1.0e-12);
                    let pad = 12.0;
                    let pts = points
                        .iter()
                        .map(|&[x, y]| {
                            let sx = pad + ((x - min_x) / dx) * (wf - 2.0 * pad).max(1.0);
                            let sy = hf - pad - ((y - min_y) / dy) * (hf - 2.0 * pad).max(1.0);
                            [norm_zero_f32(sx as f32), norm_zero_f32(sy as f32)]
                        })
                        .collect();
                    cmds.push(VectorDrawCmd::Polyline {
                        points: pts,
                        color: rgba,
                        width: 1.8,
                        closed: false,
                    });
                }
            }
            DataSeriesSpec::ParametricCurve3D { points, color, .. } => {
                let rgba = oklch_to_rgba(*color);
                let pts: Vec<[f32; 2]> = points
                    .iter()
                    .filter_map(|&p| basis.project(p).map(|(x, y, _)| [x, y]))
                    .collect();
                if pts.len() >= 2 {
                    cmds.push(VectorDrawCmd::Polyline {
                        points: pts,
                        color: rgba,
                        width: 1.8,
                        closed: false,
                    });
                }
            }
            DataSeriesSpec::ExplicitSurface3D {
                rows,
                cols,
                grid,
                color,
                ..
            } => {
                let rgba = oklch_to_rgba(*color);
                if wireframe {
                    for r in 0..*rows {
                        for c in 0..cols.saturating_sub(1) {
                            if let Some(([x0, y0], [x1, y1])) = basis.project_line_clipped(
                                grid[r * *cols + c],
                                grid[r * *cols + c + 1],
                            ) {
                                cmds.push(VectorDrawCmd::Line {
                                    x0,
                                    y0,
                                    x1,
                                    y1,
                                    color: rgba,
                                    width: 1.15,
                                });
                            }
                        }
                    }
                    for c in 0..*cols {
                        for r in 0..rows.saturating_sub(1) {
                            if let Some(([x0, y0], [x1, y1])) = basis.project_line_clipped(
                                grid[r * *cols + c],
                                grid[(r + 1) * *cols + c],
                            ) {
                                cmds.push(VectorDrawCmd::Line {
                                    x0,
                                    y0,
                                    x1,
                                    y1,
                                    color: rgba,
                                    width: 1.15,
                                });
                            }
                        }
                    }
                } else if *rows >= 2 && *cols >= 2 {
                    let mut min_y = f64::INFINITY;
                    let mut max_y = f64::NEG_INFINITY;
                    for p in grid {
                        min_y = min_y.min(p.y);
                        max_y = max_y.max(p.y);
                    }
                    let y_span = (max_y - min_y).max(1.0e-6);
                    let light = scene_key_light();
                    let ramp = ColorRamp::default();
                    type SurfacePatch = (f64, Vec<[f32; 2]>, [u8; 4], [u8; 4]);
                    let mut patches: Vec<SurfacePatch> =
                        Vec::with_capacity((*rows - 1) * (*cols - 1));
                    for r in 0..(*rows - 1) {
                        for c in 0..(*cols - 1) {
                            let p00 = grid[r * *cols + c];
                            let p01 = grid[r * *cols + c + 1];
                            let p11 = grid[(r + 1) * *cols + c + 1];
                            let p10 = grid[(r + 1) * *cols + c];
                            let quad = [p00, p01, p11, p10];
                            let pts = basis.project_polygon_clipped(&quad);
                            if pts.len() >= 3 {
                                let center = (p00 + p01 + p11 + p10) * 0.25;
                                let normal = (p01 - p00)
                                    .cross(p10 - p00)
                                    .try_normalize()
                                    .unwrap_or(Vec3::Y);
                                let ndotl = normal.dot(light).abs();
                                let h_norm = ((center.y - min_y) / y_span).clamp(0.0, 1.0);
                                let base = ramp.sample_srgb8(h_norm).unwrap_or(rgba);
                                let fill = shade_rgba(base, 0.55 + 0.55 * ndotl, Some(226));
                                let edge = shade_rgba(base, 0.35, Some(150));
                                patches.push((basis.depth_of(center), pts, fill, edge));
                            }
                        }
                    }
                    // Painter order: farthest quad first (0 B Z-buffer).
                    patches.sort_by(|a, b| b.0.total_cmp(&a.0));
                    for (_, pts, fill, edge) in patches {
                        cmds.push(VectorDrawCmd::Polygon {
                            points: pts,
                            fill: Some(fill),
                            stroke: Some(edge),
                            stroke_width: 0.75,
                        });
                    }
                }
            }
            DataSeriesSpec::ImplicitSdf3D {
                iso_contours,
                color,
                ..
            } => {
                let rgba = oklch_to_rgba(*color);
                for loop_pts in iso_contours {
                    let pts: Vec<[f32; 2]> = loop_pts
                        .iter()
                        .filter_map(|&p| basis.project(p).map(|(x, y, _)| [x, y]))
                        .collect();
                    if pts.len() >= 2 {
                        cmds.push(VectorDrawCmd::Polyline {
                            points: pts,
                            color: rgba,
                            width: 1.4,
                            closed: true,
                        });
                    }
                }
            }
            DataSeriesSpec::VectorField3D { samples, color, .. } => {
                let rgba = oklch_to_rgba(*color);
                for &(pos, vec) in samples {
                    if let (Some((x0, y0, _)), Some((x1, y1, _))) =
                        (basis.project(pos), basis.project(pos + vec))
                    {
                        cmds.push(VectorDrawCmd::Line {
                            x0,
                            y0,
                            x1,
                            y1,
                            color: rgba,
                            width: 1.3,
                        });
                    }
                }
            }
            DataSeriesSpec::Scatter3D { points, .. } => {
                let mut sorted: Vec<(f64, usize)> = points
                    .iter()
                    .enumerate()
                    .map(|(i, (p, _, _))| (basis.depth_of(*p), i))
                    .collect();
                sorted.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                for (_, idx) in sorted {
                    let (pos, col, rad) = points[idx];
                    if let Some((cx, cy, _)) = basis.project(pos) {
                        let rgba = oklch_to_rgba(col);
                        let r = (rad as f32 * 4.0).clamp(1.5, 10.0);
                        cmds.push(VectorDrawCmd::Circle {
                            cx,
                            cy,
                            r,
                            fill: if wireframe { None } else { Some(rgba) },
                            stroke: Some(rgba),
                            stroke_width: 1.1,
                        });
                    }
                }
            }
            DataSeriesSpec::Bar3D { bars, .. } => {
                let mut sorted: Vec<(f64, usize)> = bars
                    .iter()
                    .enumerate()
                    .map(|(i, (b, ext, _))| (basis.depth_of(*b + Vec3::new(0.0, ext[1] * 0.5, 0.0)), i))
                    .collect();
                sorted.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                for (_, idx) in sorted {
                    let (base, ext, col) = bars[idx];
                    let he = Vec3::new(ext[0] * 0.5, ext[1] * 0.5, ext[2] * 0.5);
                    emit_3d_box(
                        &basis,
                        base + Vec3::new(0.0, he.y, 0.0),
                        he,
                        oklch_to_rgba(col),
                        1.1,
                        wireframe,
                        &mut cmds,
                    );
                }
            }
            DataSeriesSpec::ParallelCoords3D { polylines, .. } => {
                for (pts, col) in polylines {
                    let rgba = oklch_to_rgba(*col);
                    let proj: Vec<[f32; 2]> = pts
                        .iter()
                        .filter_map(|&p| basis.project(p).map(|(x, y, _)| [x, y]))
                        .collect();
                    if proj.len() >= 2 {
                        cmds.push(VectorDrawCmd::Polyline {
                            points: proj,
                            color: rgba,
                            width: 1.3,
                            closed: false,
                        });
                    }
                }
            }
            DataSeriesSpec::IntervalHierarchySpan(spans) => {
                if !spans.is_empty() {
                    let min_start = spans
                        .iter()
                        .map(|s| s.start)
                        .fold(f64::INFINITY, f64::min);
                    let max_end = spans
                        .iter()
                        .map(|s| s.start + s.duration)
                        .fold(min_start + 1.0e-6f64, f64::max);
                    let span_total = (max_end - min_start).max(1.0e-6);
                    let ramp = ColorRamp::default();
                    let pad = 10.0;
                    let row_h = 20.0;
                    let usable_w = (wf - 2.0 * pad).max(1.0);
                    for sp in spans {
                        let x = (pad + ((sp.start - min_start) / span_total) * usable_w) as f32;
                        let w_bar = ((sp.duration / span_total) * usable_w).max(4.0) as f32;
                        let y = (pad + (sp.depth as f64) * (row_h + 5.0)) as f32;
                        let col = ramp
                            .sample_srgb8(sp.status_norm)
                            .unwrap_or([96, 178, 255, 255]);
                        let fill_col = shade_rgba(col, 0.72, Some(220));
                        cmds.push(VectorDrawCmd::Rect {
                            x,
                            y,
                            w: w_bar,
                            h: row_h as f32,
                            radius: 4.0,
                            fill: if wireframe { None } else { Some(fill_col) },
                            stroke: Some(col),
                            stroke_width: 1.1,
                        });
                        if w_bar >= 42.0 && !sp.label.is_empty() {
                            let max_chars = ((w_bar - 10.0) / 6.2).floor().max(4.0) as usize;
                            let clipped_label = if sp.label.chars().count() > max_chars {
                                let mut s: String =
                                    sp.label.chars().take(max_chars.saturating_sub(1)).collect();
                                s.push('~');
                                s
                            } else {
                                sp.label.clone()
                            };
                            cmds.push(VectorDrawCmd::Text {
                                x: x + 6.0,
                                y: y + 3.0,
                                text: clipped_label,
                                font_size: 10.5,
                                color: [242, 248, 255, 255],
                                align_center: false,
                            });
                        }
                    }
                }
            }
            DataSeriesSpec::TopologyNodeGraph { nodes, edges, .. } => {
                for &(a, b, col) in edges {
                    if let Some(([x0, y0], [x1, y1])) =
                        basis.project_line_clipped(nodes[a].1, nodes[b].1)
                    {
                        cmds.push(VectorDrawCmd::Line {
                            x0,
                            y0,
                            x1,
                            y1,
                            color: oklch_to_rgba(col),
                            width: 1.6,
                        });
                    }
                }
                let mut sorted_nodes: Vec<(f64, usize)> = nodes
                    .iter()
                    .enumerate()
                    .map(|(i, (_, pos, _, _))| (basis.depth_of(*pos), i))
                    .collect();
                sorted_nodes.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                for (_, idx) in sorted_nodes {
                    let (ref name, pos, rad, col) = nodes[idx];
                    if let Some((cx, cy, _)) = basis.project(pos) {
                        let rgba = oklch_to_rgba(col);
                        let r_px = (rad as f32 * 5.5).clamp(4.0, 20.0);
                        if !wireframe {
                            cmds.push(VectorDrawCmd::Circle {
                                cx,
                                cy,
                                r: r_px * 1.45,
                                fill: Some([rgba[0], rgba[1], rgba[2], 52]),
                                stroke: None,
                                stroke_width: 0.0,
                            });
                        }
                        cmds.push(VectorDrawCmd::Circle {
                            cx,
                            cy,
                            r: r_px,
                            fill: if wireframe { None } else { Some(rgba) },
                            stroke: Some(shade_rgba(rgba, 1.25, Some(255))),
                            stroke_width: 1.4,
                        });
                        if !name.is_empty() {
                            cmds.push(VectorDrawCmd::Text {
                                x: cx,
                                y: cy - r_px - 15.0,
                                text: name.clone(),
                                font_size: 11.0,
                                color: [232, 240, 255, 245],
                                align_center: true,
                            });
                        }
                    }
                }
            }
        }
    }

    // 3. Project GaussianSplat3D landmarks: select CLOSEST 2048 foreground splats first,
    //    then draw in back-to-front painter order (`0 B` hardware Z-buffer).
    if !scene.splats.is_empty() {
        let mut visible: Vec<(f64, usize)> = scene
            .splats
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let d = basis.depth_of(s.center);
                if d.is_finite() && d >= basis.z_near() {
                    Some((d, i))
                } else {
                    None
                }
            })
            .collect();
        // Nearest-first sort so `.truncate(2048)` keeps foreground splats, never dropping them!
        visible.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        if visible.len() > 2048 {
            visible.truncate(2048);
        }
        // Reverse to back-to-front painter order.
        for &(_, idx) in visible.iter().rev() {
            let sp = &scene.splats[idx];
            if let Some((cx, cy, zd)) = basis.project(sp.center) {
                let rad_world = sp.scale.x.max(sp.scale.y).max(sp.scale.z).max(0.02);
                let r_px = ((rad_world / (zd * basis.half_h()).max(1e-6)) * 0.5 * basis.height())
                    .clamp(1.6, 22.0) as f32;
                let mut rgba = oklch_to_rgba(sp.color);
                rgba[3] = ((sp.opacity.clamp(0.08, 1.0)) * 235.0).round() as u8;
                if !wireframe && r_px >= 3.0 {
                    cmds.push(VectorDrawCmd::Circle {
                        cx,
                        cy,
                        r: r_px * 1.45,
                        fill: Some([rgba[0], rgba[1], rgba[2], (rgba[3] / 4).max(16)]),
                        stroke: None,
                        stroke_width: 0.0,
                    });
                }
                cmds.push(VectorDrawCmd::Circle {
                    cx,
                    cy,
                    r: r_px,
                    fill: if wireframe { None } else { Some(rgba) },
                    stroke: Some(rgba),
                    stroke_width: 0.95,
                });
            }
        }
    }

    Ok(cmds)
}

/// Lowers an [`Analytical3DScene`] into a `vux_runtime` [`UiNodeKind::SplatViewport`] [`Element`].
pub fn lower_to_splat_viewport(
    scene: &Analytical3DScene,
    mode: SplatRenderMode,
    wireframe: bool,
    summary: impl Into<String>,
) -> Result<Element, SemError> {
    scene.validate()?;
    let summary_str = summary.into();
    let cam = SplatCamera {
        eye: [scene.camera.eye.x, scene.camera.eye.y, scene.camera.eye.z],
        target: [
            scene.camera.target.x,
            scene.camera.target.y,
            scene.camera.target.z,
        ],
        up: [scene.camera.up.x, scene.camera.up.y, scene.camera.up.z],
        fov_y_rad: scene.camera.fov_y_rad,
        z_near: scene.camera.z_near,
        z_far: scene.camera.z_far,
        orthographic: scene.camera.orthographic,
    };
    let mut el = splat_viewport(SplatSourceRef::Procedural(scene.splats.clone()), summary_str.clone());
    if let UiNodeKind::SplatViewport {
        mode: m,
        camera,
        wireframe: wf,
        semantics,
        clusters,
        ..
    } = &mut el.kind
    {
        *m = mode;
        *camera = cam;
        *wf = wireframe;
        *semantics = SplatAccessibilitySummary {
            summary: summary_str,
            peak_luma_upper_bound: 0.85,
        };
        *clusters = scene.cluster_landmarks.clone();
    }
    Ok(el)
}
