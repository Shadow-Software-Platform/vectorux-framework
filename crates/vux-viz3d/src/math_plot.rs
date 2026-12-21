//! Domain 2 Mathematical Graphical Tooling (`VUX-SPEC-11` §4.2, Rubric D1/D2).
//!
//! Covers:
//! - Explicit 3D surfaces $z = f(x, y)$ tessellated and sorted via Tier-2 `RenderBsp3D` (`0 B` Z-buffer)
//! - Parametric 3D curves (`Helix3`, `NurbsCurve3`, `CatmullRom3`) with exact `f64` evaluation
//! - Implicit SDF iso-contours (`sdf_torus_f64`, `sdf_superquadric_f64`, `smin_cubic_f64`)
//! - Continuous vector fields (`PlummerGravityField`, `LambOseenVortexField`, `WendlandCursorField`)
//!   with adaptive RK4 streamlines (`trace_streamline_rk4`), `fd_divergence_f64`, and `fd_curl_f64`
//! - Strict IEEE 754-2019 finite/singularity clamping & rejection (`0` panics)

use vux_bsp::RenderBsp3D;
use vux_math::det_f64::{cos_f64, exp_f64, hypot_f64, sin_f64};
use vux_math::{
    Aabb3D, Camera3D, CatmullRom3, CubicBezier3, Helix3, LambOseenVortexField, MaterialStyle,
    NurbsCurve3, OklchColor, PaintStyle, PlummerGravityField, PrimitiveGeom, RenderPrimitive,
    Transform3D, Vec3, VectorField3D, WendlandCursorField, fd_curl_f64, fd_divergence_f64,
    sdf_superquadric_f64, sdf_torus_f64, smin_cubic_f64, trace_streamline_rk4,
};
use vux_semantic::dataviz::{Analytical3DScene, ColorRamp, DataSeriesSpec};
use vux_semantic::error::{SemDiagCode, SemError, norm_zero_f64, require_finite_f64};

/// Active mathematical visualization sub-mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MathPlotKind {
    #[default]
    Surface,
    ParametricCurves,
    ImplicitSdf,
    VectorField,
}

impl MathPlotKind {
    pub const ALL: [Self; 4] = [
        Self::Surface,
        Self::ParametricCurves,
        Self::ImplicitSdf,
        Self::VectorField,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Surface => "Surface z=f(x,y)",
            Self::ParametricCurves => "Parametric Curves",
            Self::ImplicitSdf => "Implicit SDF",
            Self::VectorField => "Vector Field + RK4",
        }
    }
}

/// Built-in explicit surface equations $z = f(x, y)$.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SurfaceFormula {
    #[default]
    SincRipple,
    SaddleHarmonic,
    InvRadiusSingularity,
}

/// Built-in continuous 3D vector field presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VectorFieldPreset {
    #[default]
    LambOseenVortex,
    PlummerGravity,
    WendlandCursor,
}

/// Configuration for building a 3D mathematical visualization scene.
#[derive(Debug, Clone, PartialEq)]
pub struct MathPlotConfig {
    pub kind: MathPlotKind,
    pub surface: SurfaceFormula,
    pub vector_field: VectorFieldPreset,
    pub grid_res: usize,
    pub domain_half_extent: f64,
    pub amplitude: f64,
    pub frequency: f64,
    pub iso_level: f64,
    pub singularity_clamp: f64,
}

impl Default for MathPlotConfig {
    fn default() -> Self {
        Self {
            kind: MathPlotKind::Surface,
            surface: SurfaceFormula::SincRipple,
            vector_field: VectorFieldPreset::LambOseenVortex,
            grid_res: 14,
            domain_half_extent: 2.8,
            amplitude: 1.1,
            frequency: 2.2,
            iso_level: 0.0,
            singularity_clamp: 4.0,
        }
    }
}

impl MathPlotConfig {
    pub fn validate(&self) -> Result<(), SemError> {
        if self.grid_res < 2 || self.grid_res > 96 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("MathPlotConfig grid_res must be in 2..=96, got {}", self.grid_res),
            });
        }
        let ext = require_finite_f64(self.domain_half_extent, "MathPlotConfig::domain_half_extent")?;
        if ext <= 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("domain_half_extent must be > 0, got {ext}"),
            });
        }
        require_finite_f64(self.amplitude, "MathPlotConfig::amplitude")?;
        require_finite_f64(self.frequency, "MathPlotConfig::frequency")?;
        require_finite_f64(self.iso_level, "MathPlotConfig::iso_level")?;
        let clamp = require_finite_f64(self.singularity_clamp, "MathPlotConfig::singularity_clamp")?;
        if clamp <= 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("singularity_clamp must be > 0, got {clamp}"),
            });
        }
        Ok(())
    }
}

/// Differential diagnostics for vector fields & singularity handling.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MathPlotDiagnostics {
    pub probe_point: Vec3,
    pub divergence_at_probe: f64,
    pub curl_at_probe: Vec3,
    pub clamped_singularities: usize,
    pub bsp_node_count: usize,
    pub streamline_segments: usize,
}

/// Complete output of mathematical scene construction.
#[derive(Debug, Clone)]
pub struct MathPlotOutput {
    pub scene: Analytical3DScene,
    pub diagnostics: MathPlotDiagnostics,
}

/// Evaluates a built-in explicit surface $y_{\text{up}} = f(x, z)$ in `f64` with strict finite
/// checks and clean singularity regularization/clamping.
pub fn eval_surface_height(
    formula: SurfaceFormula,
    x: f64,
    z: f64,
    amplitude: f64,
    frequency: f64,
    singularity_clamp: f64,
) -> Result<(f64, bool), SemError> {
    let xf = require_finite_f64(x, "eval_surface_height::x")?;
    let zf = require_finite_f64(z, "eval_surface_height::z")?;
    let amp = require_finite_f64(amplitude, "eval_surface_height::amplitude")?;
    let freq = require_finite_f64(frequency, "eval_surface_height::frequency")?;
    let clamp = require_finite_f64(singularity_clamp, "eval_surface_height::singularity_clamp")?;
    if clamp <= 0.0 {
        return Err(SemError::InvalidDimension {
            code: SemDiagCode::InvalidDimension,
            detail: String::from("singularity_clamp must be > 0"),
        });
    }

    let (raw, clamped) = match formula {
        SurfaceFormula::SincRipple => {
            let r = hypot_f64(xf, zf);
            let w_r = freq * r;
            let val = if w_r <= 1.0e-6 {
                // Exact Taylor expansion: sin(w*r)/(w*r) = 1 - (w*r)^2 / 6
                amp * (1.0 - (w_r * w_r) / 6.0)
            } else {
                amp * (sin_f64(w_r) / w_r)
            };
            (val, false)
        }
        SurfaceFormula::SaddleHarmonic => {
            let env = exp_f64(-0.08 * (xf * xf + zf * zf));
            let val = amp * sin_f64(freq * 0.7 * xf) * cos_f64(freq * 0.7 * zf) * env;
            (val, false)
        }
        SurfaceFormula::InvRadiusSingularity => {
            let r = hypot_f64(xf, zf);
            if r < 1.0e-9 {
                (amp.signum() * clamp, true)
            } else {
                let raw = amp / r;
                if !raw.is_finite() || raw.abs() > clamp {
                    (raw.signum() * clamp, true)
                } else {
                    (raw, false)
                }
            }
        }
    };

    if !raw.is_finite() {
        return Ok((norm_zero_f64(clamp), true));
    }
    Ok((norm_zero_f64(raw.clamp(-clamp, clamp)), clamped))
}

/// Evaluates an arbitrary user-supplied surface closure $f(x, z)$ on a regular grid, safely
/// clamping/replacing any `NaN`/`±Inf` singularities (`0` panics).
pub fn sample_custom_surface_guarded<F>(
    f: F,
    x_range: [f64; 2],
    z_range: [f64; 2],
    rows: usize,
    cols: usize,
    singularity_clamp: f64,
) -> Result<(Vec<Vec3>, usize), SemError>
where
    F: Fn(f64, f64) -> f64,
{
    let x0 = require_finite_f64(x_range[0], "x_range[0]")?;
    let x1 = require_finite_f64(x_range[1], "x_range[1]")?;
    let z0 = require_finite_f64(z_range[0], "z_range[0]")?;
    let z1 = require_finite_f64(z_range[1], "z_range[1]")?;
    let clamp = require_finite_f64(singularity_clamp, "singularity_clamp")?;
    if rows < 2 || cols < 2 || x0 >= x1 || z0 >= z1 || clamp <= 0.0 {
        return Err(SemError::InvalidDimension {
            code: SemDiagCode::InvalidDimension,
            detail: String::from("Invalid grid dimensions or domain bounds for custom surface"),
        });
    }

    let mut pts = Vec::with_capacity(rows * cols);
    let mut clamped_count = 0usize;
    for r in 0..rows {
        let tz = (r as f64) / ((rows - 1) as f64);
        let z = z0 + (z1 - z0) * tz;
        for c in 0..cols {
            let tx = (c as f64) / ((cols - 1) as f64);
            let x = x0 + (x1 - x0) * tx;
            let raw = f(x, z);
            let y = if raw.is_nan() {
                clamped_count += 1;
                0.0
            } else if !raw.is_finite() || raw.abs() > clamp {
                clamped_count += 1;
                raw.signum() * clamp
            } else {
                raw
            };
            pts.push(Vec3::new(norm_zero_f64(x), norm_zero_f64(y), norm_zero_f64(z)));
        }
    }
    Ok((pts, clamped_count))
}

fn aabb_from_points(pts: &[Vec3]) -> Aabb3D {
    let mut min = pts[0];
    let mut max = pts[0];
    for &p in &pts[1..] {
        min = min.min(p);
        max = max.max(p);
    }
    Aabb3D { min, max }
}

fn default_axes_primitives(half_extent: f64) -> Vec<RenderPrimitive> {
    let specs = [
        (Vec3::new(-half_extent, 0.0, 0.0), Vec3::new(half_extent, 0.0, 0.0), OklchColor::new(0.70, 0.16, 0.5, 0.9)),
        (Vec3::new(0.0, -1.5, 0.0), Vec3::new(0.0, 1.8, 0.0), OklchColor::new(0.74, 0.15, 2.4, 0.9)),
        (Vec3::new(0.0, 0.0, -half_extent), Vec3::new(0.0, 0.0, half_extent), OklchColor::new(0.70, 0.15, 4.3, 0.9)),
    ];
    specs
        .into_iter()
        .enumerate()
        .map(|(i, (p0, p1, col))| RenderPrimitive {
            id: 10_000 + i as u32,
            dom_node_id: 10_000 + i as u32,
            geom: PrimitiveGeom::Line(vux_math::Line3::new(p0, p1)),
            transform: Transform3D::IDENTITY,
            aabb: aabb_from_points(&[p0, p1]),
            material: MaterialStyle {
                fill: PaintStyle::Solid(col),
                stroke: PaintStyle::Solid(col),
                stroke_width: 1.4,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: true,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        })
        .collect()
}

/// Builds an explicit 3D surface tessellated into `QuadPanel` primitives and indexed by `RenderBsp3D`.
pub fn build_explicit_surface_scene(
    cfg: &MathPlotConfig,
) -> Result<(Vec<RenderPrimitive>, RenderBsp3D, Vec<DataSeriesSpec>, usize), SemError> {
    cfg.validate()?;
    let n = cfg.grid_res;
    let ext = cfg.domain_half_extent;
    let mut grid = Vec::with_capacity(n * n);
    let mut clamped_total = 0usize;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for r in 0..n {
        let tz = (r as f64) / ((n - 1) as f64);
        let z = -ext + 2.0 * ext * tz;
        for c in 0..n {
            let tx = (c as f64) / ((n - 1) as f64);
            let x = -ext + 2.0 * ext * tx;
            let (y, clamped) = eval_surface_height(
                cfg.surface,
                x,
                z,
                cfg.amplitude,
                cfg.frequency,
                cfg.singularity_clamp,
            )?;
            if clamped {
                clamped_total += 1;
            }
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            grid.push(Vec3::new(norm_zero_f64(x), y, norm_zero_f64(z)));
        }
    }

    let span_y = (max_y - min_y).max(1.0e-6);
    let ramp = ColorRamp::default();
    let mut primitives = Vec::with_capacity((n - 1) * (n - 1) + 3);
    let mut next_id = 1u32;

    for r in 0..(n - 1) {
        for c in 0..(n - 1) {
            let p00 = grid[r * n + c];
            let p10 = grid[r * n + (c + 1)];
            let p11 = grid[(r + 1) * n + (c + 1)];
            let p01 = grid[(r + 1) * n + c];
            let avg_y = 0.25 * (p00.y + p10.y + p11.y + p01.y);
            let norm_t = ((avg_y - min_y) / span_y).clamp(0.0, 1.0);
            let col = ramp.sample_oklch(norm_t)?;
            let corners = [p00, p10, p11, p01];
            primitives.push(RenderPrimitive {
                id: next_id,
                dom_node_id: next_id,
                geom: PrimitiveGeom::QuadPanel {
                    corners,
                    corner_radius: 0.0,
                    thickness: 0.01,
                },
                transform: Transform3D::IDENTITY,
                aabb: aabb_from_points(&corners),
                material: MaterialStyle {
                    fill: PaintStyle::Solid(col),
                    stroke: PaintStyle::Solid(col),
                    stroke_width: 1.05,
                    bevel_radius: 0.0,
                    sdf_feather: 0.0,
                    clip_id: None,
                    mask_id: None,
                    opaque: true,
                    zero_thickness_cull: false,
                },
                portal_id: 0,
            });
            next_id += 1;
        }
    }
    primitives.extend(default_axes_primitives(ext));

    let bsp = RenderBsp3D::build_static(&primitives, 2.5)?;
    let series = vec![DataSeriesSpec::ExplicitSurface3D {
        id: String::from("math_explicit_surface"),
        rows: n,
        cols: n,
        grid,
        color: OklchColor::new(0.75, 0.12, 3.6, 0.85),
    }];
    Ok((primitives, bsp, series, clamped_total))
}

/// Evaluates canonical `Helix3` ground-truth curve (`f64` kernel).
pub fn build_helix3_curve(amplitude: f64, frequency: f64) -> Result<Helix3, SemError> {
    let amp = require_finite_f64(amplitude, "Helix3::amplitude")?.abs().max(0.2);
    let freq = require_finite_f64(frequency, "Helix3::frequency")?.abs().max(0.2);
    Ok(Helix3 {
        center: Vec3::new(0.0, -1.0, 0.0),
        u: Vec3::X,
        v: Vec3::Z,
        w: Vec3::Y,
        r0: 0.7 * amp,
        r1: 1.4 * amp,
        omega: core::f64::consts::TAU * freq,
        phi0: 0.0,
        h0: 0.0,
        pitch: 2.2,
    })
}

/// Builds canonical clamped cubic `NurbsCurve3` with static backing arrays for exact `f64` checks.
pub fn nurbs_canonical_ctrl() -> ([Vec3; 5], [f64; 5], [f64; 9]) {
    let ctrl = [
        Vec3::new(-2.2, -0.6, -1.2),
        Vec3::new(-1.1, 1.5, 0.8),
        Vec3::new(0.0, -0.9, 1.6),
        Vec3::new(1.2, 1.4, -0.7),
        Vec3::new(2.2, -0.2, 1.1),
    ];
    let weights = [1.0, 1.4, 2.0, 1.4, 1.0];
    let knots = [0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0];
    (ctrl, weights, knots)
}

/// Builds canonical centripetal `CatmullRom3` spline.
pub fn catmull_rom_canonical() -> CatmullRom3 {
    CatmullRom3::new(
        Vec3::new(-2.4, -0.8, 1.2),
        Vec3::new(-1.0, 1.1, -0.8),
        Vec3::new(1.0, 1.0, 0.9),
        Vec3::new(2.4, -0.6, -1.1),
    )
}

/// Samples `Helix3`, clamped `NurbsCurve3`, and centripetal `CatmullRom3` parametric curves.
pub fn build_parametric_curves_series(
    amplitude: f64,
    frequency: f64,
    steps: usize,
) -> Result<(Vec<DataSeriesSpec>, Vec<RenderPrimitive>), SemError> {
    if steps < 4 {
        return Err(SemError::InvalidDimension {
            code: SemDiagCode::InvalidDimension,
            detail: String::from("Parametric curve steps must be >= 4"),
        });
    }
    let helix = build_helix3_curve(amplitude, frequency)?;
    let (nurbs_ctrl, nurbs_w, nurbs_k) = nurbs_canonical_ctrl();
    let nurbs = NurbsCurve3::new(&nurbs_ctrl, &nurbs_w, &nurbs_k, 3);
    let catmull = catmull_rom_canonical();

    let mut helix_pts = Vec::with_capacity(steps + 1);
    let mut nurbs_pts = Vec::with_capacity(steps + 1);
    let mut catmull_pts = Vec::with_capacity(steps + 1);

    for i in 0..=steps {
        let t = (i as f64) / (steps as f64);
        helix_pts.push(helix.evaluate(t)?);
        nurbs_pts.push(nurbs.evaluate(t)?);
        catmull_pts.push(catmull.evaluate(t)?);
    }

    let bez = catmull.to_cubic_bezier()?;
    let mut prims = default_axes_primitives(2.6);
    prims.push(RenderPrimitive {
        id: 20_001,
        dom_node_id: 20_001,
        geom: PrimitiveGeom::CubicBezier(CubicBezier3::new(bez.p0, bez.p1, bez.p2, bez.p3)),
        transform: Transform3D::IDENTITY,
        aabb: aabb_from_points(&[bez.p0, bez.p1, bez.p2, bez.p3]),
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.78, 0.14, 1.3, 1.0)),
            stroke: PaintStyle::Solid(OklchColor::new(0.78, 0.14, 1.3, 1.0)),
            stroke_width: 2.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    });

    let series = vec![
        DataSeriesSpec::ParametricCurve3D {
            id: String::from("helix3"),
            points: helix_pts,
            color: OklchColor::new(0.76, 0.14, 3.8, 1.0),
        },
        DataSeriesSpec::ParametricCurve3D {
            id: String::from("nurbs3"),
            points: nurbs_pts,
            color: OklchColor::new(0.78, 0.14, 2.2, 1.0),
        },
        DataSeriesSpec::ParametricCurve3D {
            id: String::from("catmull_rom3"),
            points: catmull_pts,
            color: OklchColor::new(0.78, 0.14, 0.8, 1.0),
        },
    ];
    Ok((series, prims))
}

/// Evaluates blended torus + superquadric implicit SDF via `vux_math::{sdf_torus_f64, sdf_superquadric_f64, smin_cubic_f64}`.
pub fn eval_blended_sdf_field(p: Vec3) -> Result<f64, SemError> {
    p.require_finite()?;
    let d_torus = sdf_torus_f64(p, 1.35, 0.42)?;
    let (d_sq, _) = sdf_superquadric_f64(
        p - Vec3::new(0.0, 0.2, 0.0),
        Vec3::new(0.75, 0.65, 0.75),
        0.55,
        0.55,
    )?;
    Ok(smin_cubic_f64(d_torus, d_sq, 0.35)?)
}

/// Extracts marching-squares iso-contour loops from `eval_blended_sdf_field` across horizontal slices.
pub fn build_implicit_sdf_contours(
    iso_level: f64,
    grid_n: usize,
    half_extent: f64,
) -> Result<Vec<DataSeriesSpec>, SemError> {
    let iso = require_finite_f64(iso_level, "iso_level")?;
    let ext = require_finite_f64(half_extent, "half_extent")?;
    if grid_n < 6 || ext <= 0.0 {
        return Err(SemError::InvalidDimension {
            code: SemDiagCode::InvalidDimension,
            detail: String::from("Implicit SDF grid_n must be >= 6 and half_extent > 0"),
        });
    }

    let slices = [-0.55, -0.25, 0.0, 0.25, 0.55];
    let mut series = Vec::with_capacity(slices.len());
    let ramp = ColorRamp::default();

    for (si, &y_slice) in slices.iter().enumerate() {
        let mut vals = vec![0.0; grid_n * grid_n];
        for r in 0..grid_n {
            let z = -ext + (2.0 * ext * r as f64) / ((grid_n - 1) as f64);
            for c in 0..grid_n {
                let x = -ext + (2.0 * ext * c as f64) / ((grid_n - 1) as f64);
                vals[r * grid_n + c] = eval_blended_sdf_field(Vec3::new(x, y_slice, z))? - iso;
            }
        }

        let mut contour_segments: Vec<Vec<Vec3>> = Vec::new();
        let step = (2.0 * ext) / ((grid_n - 1) as f64);
        for r in 0..(grid_n - 1) {
            let z0 = -ext + step * (r as f64);
            let z1 = z0 + step;
            for c in 0..(grid_n - 1) {
                let x0 = -ext + step * (c as f64);
                let x1 = x0 + step;
                let v0 = vals[r * grid_n + c];
                let v1 = vals[r * grid_n + c + 1];
                let v2 = vals[(r + 1) * grid_n + c + 1];
                let v3 = vals[(r + 1) * grid_n + c];

                let edges = [
                    (v0, v1, Vec3::new(x0, y_slice, z0), Vec3::new(x1, y_slice, z0)),
                    (v1, v2, Vec3::new(x1, y_slice, z0), Vec3::new(x1, y_slice, z1)),
                    (v2, v3, Vec3::new(x1, y_slice, z1), Vec3::new(x0, y_slice, z1)),
                    (v3, v0, Vec3::new(x0, y_slice, z1), Vec3::new(x0, y_slice, z0)),
                ];
                let mut crossings = Vec::with_capacity(4);
                for (va, vb, pa, pb) in edges {
                    if (va <= 0.0 && vb > 0.0) || (va > 0.0 && vb <= 0.0) {
                        let denom = vb - va;
                        let t = if denom.abs() > 1.0e-12 {
                            (-va / denom).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        crossings.push(pa.lerp(pb, t));
                    }
                }
                for pair in crossings.as_chunks::<2>().0 {
                    contour_segments.push(vec![pair[0], pair[1]]);
                }
            }
        }

        let norm_t = (si as f64) / ((slices.len() - 1) as f64);
        let col = ramp.sample_oklch(norm_t)?;
        series.push(DataSeriesSpec::ImplicitSdf3D {
            id: format!("sdf_slice_{si}"),
            iso_contours: contour_segments,
            color: col,
        });
    }

    Ok(series)
}

/// Samples a `VectorField3D`, computes `fd_divergence_f64` + `fd_curl_f64`, and integrates
/// adaptive RK4 streamlines (`trace_streamline_rk4`) with stagnation/singularity guards.
pub fn build_vector_field_series(
    preset: VectorFieldPreset,
    grid_n: usize,
    half_extent: f64,
) -> Result<(Vec<DataSeriesSpec>, MathPlotDiagnostics), SemError> {
    let ext = require_finite_f64(half_extent, "half_extent")?;
    if grid_n < 2 || ext <= 0.0 {
        return Err(SemError::InvalidDimension {
            code: SemDiagCode::InvalidDimension,
            detail: String::from("VectorField grid_n must be >= 2 and half_extent > 0"),
        });
    }

    let probe = Vec3::new(1.1, 0.35, 0.45);
    let seeds = [
        Vec3::new(1.3, 0.4, 0.0),
        Vec3::new(-1.2, -0.3, 0.6),
        Vec3::new(0.2, 0.5, -1.3),
        Vec3::new(0.0, 0.0, 0.0), // Origin stagnation/singularity test seed!
    ];

    let sampled = match preset {
        VectorFieldPreset::LambOseenVortex => {
            let field = LambOseenVortexField::new(Vec3::ZERO, Vec3::Y, 3.2, 0.35)?;
            sample_generic_field(&field, ext, grid_n, &seeds, probe)?
        }
        VectorFieldPreset::PlummerGravity => {
            let field = PlummerGravityField::new(Vec3::ZERO, 2.4, 0.45)?;
            sample_generic_field(&field, ext, grid_n, &seeds, probe)?
        }
        VectorFieldPreset::WendlandCursor => {
            let field = WendlandCursorField::new(Vec3::ZERO, ext * 1.1, 2.5)?;
            sample_generic_field(&field, ext, grid_n, &seeds, probe)?
        }
    };

    let mut seg_count = 0usize;
    let mut series = vec![DataSeriesSpec::VectorField3D {
        id: String::from("vector_field_arrows"),
        samples: sampled.samples,
        color: OklchColor::new(0.72, 0.13, 3.9, 0.9),
    }];

    for (idx, line) in sampled.streamlines.into_iter().enumerate() {
        seg_count += line.len().saturating_sub(1);
        if line.len() >= 2 {
            series.push(DataSeriesSpec::ParametricCurve3D {
                id: format!("rk4_streamline_{idx}"),
                points: line,
                color: OklchColor::new(0.80, 0.14, 1.8 + 0.7 * (idx as f64), 1.0),
            });
        }
    }

    let diag = MathPlotDiagnostics {
        probe_point: probe,
        divergence_at_probe: sampled.div,
        curl_at_probe: sampled.curl,
        clamped_singularities: 0,
        bsp_node_count: 0,
        streamline_segments: seg_count,
    };
    Ok((series, diag))
}

struct SampledVectorField {
    samples: Vec<(Vec3, Vec3)>,
    streamlines: Vec<Vec<Vec3>>,
    div: f64,
    curl: Vec3,
}

fn sample_generic_field<F: VectorField3D>(
    field: &F,
    ext: f64,
    grid_n: usize,
    seeds: &[Vec3],
    probe: Vec3,
) -> Result<SampledVectorField, SemError> {
    let mut samples = Vec::with_capacity(grid_n * grid_n * 2);
    let step = (2.0 * ext) / ((grid_n - 1).max(1) as f64);
    for iy in [-0.6, 0.6] {
        for r in 0..grid_n {
            let z = -ext + step * (r as f64);
            for c in 0..grid_n {
                let x = -ext + step * (c as f64);
                let pos = Vec3::new(x, iy, z);
                let v = field.evaluate(pos)?;
                let mag = v.length();
                let scaled = if mag > 1.0e-12 {
                    (v / mag) * (0.28 * mag.min(1.5))
                } else {
                    Vec3::ZERO
                };
                samples.push((pos, scaled));
            }
        }
    }

    let mut streamlines = Vec::with_capacity(seeds.len());
    for &seed in seeds {
        let beziers = trace_streamline_rk4(field, seed, 0.18, 0.02, 28)?;
        let mut pts = Vec::new();
        if let Some(first) = beziers.first() {
            pts.push(first.p0);
        }
        for b in beziers {
            pts.push(b.evaluate(0.5)?);
            pts.push(b.p3);
        }
        streamlines.push(pts);
    }

    let div = fd_divergence_f64(field, probe)?;
    let curl = fd_curl_f64(field, probe)?;
    Ok(SampledVectorField {
        samples,
        streamlines,
        div,
        curl,
    })
}

/// Builds a complete `Analytical3DScene` for the active mathematical visualization mode.
pub fn build_math_plot_scene(
    cfg: &MathPlotConfig,
    camera: Camera3D,
) -> Result<MathPlotOutput, SemError> {
    cfg.validate()?;
    let mut scene = Analytical3DScene {
        camera,
        ..Analytical3DScene::default()
    };
    let mut diag = MathPlotDiagnostics::default();

    match cfg.kind {
        MathPlotKind::Surface => {
            let (prims, bsp, _series, clamped) = build_explicit_surface_scene(cfg)?;
            diag.bsp_node_count = bsp.nodes.len();
            diag.clamped_singularities = clamped;
            scene.primitives = prims;
            scene.bsp = Some(bsp);
        }
        MathPlotKind::ParametricCurves => {
            let (series, prims) = build_parametric_curves_series(cfg.amplitude, cfg.frequency, 48)?;
            let bsp = RenderBsp3D::build_static(&prims, 2.0)?;
            diag.bsp_node_count = bsp.nodes.len();
            scene.primitives = prims;
            scene.bsp = Some(bsp);
            scene.series = series;
        }
        MathPlotKind::ImplicitSdf => {
            let prims = default_axes_primitives(cfg.domain_half_extent);
            let bsp = RenderBsp3D::build_static(&prims, 2.0)?;
            diag.bsp_node_count = bsp.nodes.len();
            scene.primitives = prims;
            scene.bsp = Some(bsp);
            scene.series = build_implicit_sdf_contours(cfg.iso_level, 20, cfg.domain_half_extent)?;
        }
        MathPlotKind::VectorField => {
            let prims = default_axes_primitives(cfg.domain_half_extent);
            let bsp = RenderBsp3D::build_static(&prims, 2.0)?;
            let (series, vf_diag) = build_vector_field_series(cfg.vector_field, 5, cfg.domain_half_extent)?;
            diag = vf_diag;
            diag.bsp_node_count = bsp.nodes.len();
            scene.primitives = prims;
            scene.bsp = Some(bsp);
            scene.series = series;
        }
    }

    scene.validate()?;
    Ok(MathPlotOutput {
        scene,
        diagnostics: diag,
    })
}
