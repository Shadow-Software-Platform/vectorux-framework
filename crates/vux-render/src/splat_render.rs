//! Tier 0 Analytical Multi-Mode Gaussian Splat Rendering Kernel (`#![no_std]` + `alloc`,
//! `#![forbid(unsafe_code)]`, `0 B` hardware Z-buffer).
//!
//! Primary scientific foundations:
//! - Zwicker et al. (2001, 2002): EWA 3D-to-2D Jacobian projection & low-pass regularization.
//! - Kerbl et al. (2023): 3D Gaussian Splatting (`R S S^T R^T`, SH degrees 0–3, alpha blending).
//! - Huang et al. (2024): 2D Gaussian Splatting (`PlanarDisk2D` ray-plane evaluation).
//! - Zhang et al. (2024): GaussianImage (`Image2D` order-independent 2D Gaussian summation).
//!
//! Architectural guarantees:
//! - `#![no_std]` + `alloc` and `#![forbid(unsafe_code)]`.
//! - Zero external dependencies; routes all float math through `vux_math::det_f64`.
//! - Structurally `0 B` hardware Z-buffer (`z_buffer_bytes == 0`) across every backend.
//! - Enforces `OKLCH_CYLINDER_C0 = 0.08` and disables view-dependent SH in `DataFieldAdditive`
//!   and `DataFieldOit`.

use alloc::vec;
use alloc::vec::Vec;

use vux_math::splat::{
    GaussianSplat2D, GaussianSplat3D, PlanarDisk2D, ProjectedSplat2D, SplatRenderMode,
    wireframe_ellipsoid_polylines,
};
use vux_math::{
    Camera3D, LinearRgba, OKLCH_CYLINDER_C0, OklchColor, Vec2, Vec3, Viewport, VuxError, abs_f64,
    atan_f64, ceil_f64, exp_f64, floor_f64, linear_srgb_to_srgb8, linear_to_srgb_channel,
    oklch_cylinder_chroma_env, oklch_data_cylinder, oklch_to_linear_srgb_clamped, require_finite,
    screen_gradient_aa, sqrt_f64, srgb_to_linear_channel,
};

use crate::backend::{CameraRig, RenderOutput, checked_subslice};
use crate::png_encoder::encode_rgba8_png;
use crate::rgb_raster::{RgbOutputFormat, RgbRasterBackend, blend_over};

/// Default `DIR-05` wireframe ellipsoid cap preserving readability on dense splat clouds.
pub const DEFAULT_WIREFRAME_BUDGET: usize = 2_048;

/// Canonical Zwicker (2002) screen-space isotropic low-pass anti-aliasing variance (`0.3 px^2`).
pub const EWA_LOW_PASS_EPS: f64 = 0.3;

/// Zero-copy `#![no_std]` input container for Tier 0 Gaussian splat rendering across all backends.
#[derive(Debug, Clone, Copy)]
pub struct SplatRenderInput<'a> {
    pub splats_3d: &'a [GaussianSplat3D],
    pub splats_2d: &'a [GaussianSplat2D],
    pub sh_coeffs: &'a [f64],
    pub mode: SplatRenderMode,
    pub wireframe: bool,
    pub wireframe_k_sigma: f64,
    pub wireframe_budget: usize,
    pub iso_contours: &'a [f64],
    pub camera: CameraRig,
    pub viewport: Viewport,
    pub background: LinearRgba,
}

impl<'a> SplatRenderInput<'a> {
    /// Constructs a canonical `SplatRenderInput` with defaults (`wireframe = false`,
    /// `wireframe_k_sigma = 2.0`, `wireframe_budget = 2_048`, empty SH & contours).
    #[inline]
    pub const fn new(
        splats_3d: &'a [GaussianSplat3D],
        splats_2d: &'a [GaussianSplat2D],
        mode: SplatRenderMode,
        camera: CameraRig,
        viewport: Viewport,
        background: LinearRgba,
    ) -> Self {
        Self {
            splats_3d,
            splats_2d,
            sh_coeffs: &[],
            mode,
            wireframe: false,
            wireframe_k_sigma: 2.0,
            wireframe_budget: DEFAULT_WIREFRAME_BUDGET,
            iso_contours: &[],
            camera,
            viewport,
            background,
        }
    }
}

/// Projected 2D screen-space splat annotated with resolved linear sRGB color and provenance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectedSplatItem {
    pub splat_2d: ProjectedSplat2D,
    pub linear_color: LinearRgba,
    pub source_index: usize,
    pub from_2d: bool,
}

/// Converts a `CameraRig` cleanly back to `Camera3D` preserving exact `half_h` and `-Z` forward basis.
#[inline]
pub fn camera_rig_to_camera3d(rig: &CameraRig) -> Result<Camera3D, VuxError> {
    rig.eye.require_finite()?;
    rig.target.require_finite()?;
    rig.up.require_finite()?;
    require_finite(rig.half_h)?;
    require_finite(rig.z_near)?;
    require_finite(rig.z_far)?;
    require_finite(rig.zoom)?;
    if rig.half_h <= 0.0 || rig.zoom <= 0.0 || rig.z_near <= 0.0 || rig.z_far <= rig.z_near {
        return Err(VuxError::InvalidDimension);
    }
    let fov_y_rad = 2.0 * atan_f64(rig.half_h * rig.zoom);
    Ok(Camera3D {
        eye: rig.eye,
        target: rig.target,
        up: rig.up,
        fov_y_rad,
        z_near: rig.z_near,
        z_far: rig.z_far,
        zoom: rig.zoom,
        orthographic: rig.orthographic,
    })
}

/// Returns the number of rest SH basis functions (excluding degree 0 DC) for `degree in 0..=3`.
#[inline]
pub const fn sh_rest_basis_count(sh_degree: u8) -> usize {
    match sh_degree {
        0 => 0,
        1 => 3,
        2 => 8,
        3 => 15,
        _ => 15,
    }
}

/// Validates finiteness and mathematical invariants of every field in `SplatRenderInput`
/// BEFORE any `0x0`/`1x1` semantic-only early return (`DEF-RT-13`).
pub fn validate_splat_render_input(input: &SplatRenderInput<'_>) -> Result<(), VuxError> {
    input.camera.eye.require_finite()?;
    input.camera.target.require_finite()?;
    input.camera.up.require_finite()?;
    input.camera.right.require_finite()?;
    input.camera.forward.require_finite()?;
    require_finite(input.camera.half_w)?;
    require_finite(input.camera.half_h)?;
    require_finite(input.camera.ortho_w)?;
    require_finite(input.camera.ortho_h)?;
    require_finite(input.camera.z_near)?;
    require_finite(input.camera.z_far)?;
    require_finite(input.camera.zoom)?;
    require_finite(input.camera.width)?;
    require_finite(input.camera.height)?;
    require_finite(input.viewport.dpi_scale)?;
    require_finite(input.background.r)?;
    require_finite(input.background.g)?;
    require_finite(input.background.b)?;
    require_finite(input.background.a)?;
    require_finite(input.wireframe_k_sigma)?;
    if input.wireframe && input.wireframe_k_sigma <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    if input.camera.z_near <= 0.0
        || input.camera.z_far <= input.camera.z_near
        || input.camera.zoom <= 0.0
        || input.camera.half_h <= 0.0
        || input.camera.half_w <= 0.0
    {
        return Err(VuxError::InvalidDimension);
    }

    for &t in input.iso_contours {
        require_finite(t)?;
    }
    for &c in input.sh_coeffs {
        require_finite(c)?;
    }
    for s in input.splats_3d {
        let _ = GaussianSplat3D::new_checked(
            s.center,
            s.scale,
            s.rot_quat,
            s.opacity,
            s.color,
            s.sh_offset,
            s.sh_degree,
            s.cluster_id,
        )?;
        if s.sh_degree > 0 && !input.sh_coeffs.is_empty() {
            let need = sh_rest_basis_count(s.sh_degree) * 3;
            let _ = checked_subslice(input.sh_coeffs, s.sh_offset as usize, need)?;
        }
    }
    for s in input.splats_2d {
        let _ = GaussianSplat2D::new_checked(s.center, s.inv_cov_upper, s.opacity, s.color)?;
    }
    Ok(())
}

/// Clamps any `OklchColor` strictly inside the sRGB-inscribed `OKLCH_CYLINDER_C0 = 0.08` data cylinder.
#[inline]
pub fn clamp_data_cylinder_color(col: OklchColor) -> Result<OklchColor, VuxError> {
    col.require_finite()?;
    let l = col.l.clamp(0.35, 0.80);
    let c_env = oklch_cylinder_chroma_env(l).clamp(0.0, OKLCH_CYLINDER_C0);
    Ok(OklchColor::new(
        l,
        col.c.clamp(0.0, c_env),
        col.h,
        col.a.clamp(0.0, 1.0),
    ))
}

/// Maps non-negative accumulated scalar density `d` through `oklch_data_cylinder` (`C <= 0.08`).
#[inline]
pub fn map_density_to_data_cylinder(density: f64) -> Result<OklchColor, VuxError> {
    require_finite(density)?;
    let d = density.max(0.0);
    let sat = 1.0 - exp_f64(-d);
    let u_l = 2.4 * sat - 0.9;
    let u_c = 0.6 * sat;
    let u_h = 1.8 * (1.0 - exp_f64(-0.65 * d)) - 0.9;
    oklch_data_cylinder(u_l, u_c, u_h)
}

/// Evaluates view-dependent Spherical Harmonics (degrees `0..=3`, Kerbl et al. 2023)
/// over base `splat.color` along view direction `normalize(splat.center - eye)`.
pub fn eval_splat_sh_linear_rgb(
    splat: &GaussianSplat3D,
    eye: Vec3,
    sh_coeffs: &[f64],
) -> Result<LinearRgba, VuxError> {
    let base_lin = oklch_to_linear_srgb_clamped(splat.color)?;
    if splat.sh_degree == 0 || sh_coeffs.is_empty() {
        return Ok(base_lin);
    }

    let need = sh_rest_basis_count(splat.sh_degree) * 3;
    let rest = checked_subslice(sh_coeffs, splat.sh_offset as usize, need)?;
    let dir = (splat.center - eye).normalized_or(Vec3::new(0.0, 0.0, -1.0));
    let (x, y, z) = (dir.x, dir.y, dir.z);

    // Evaluate SH in encoded sRGB domain (matching Kerbl et al. 2023 DC + SH convention), then linearize.
    let mut r_srgb = linear_to_srgb_channel(base_lin.r);
    let mut g_srgb = linear_to_srgb_channel(base_lin.g);
    let mut b_srgb = linear_to_srgb_channel(base_lin.b);

    const C1: f64 = 0.488_602_511_902_919_9;
    let b1 = [-C1 * y, C1 * z, -C1 * x];
    for (k, &bk) in b1.iter().enumerate() {
        let o = k * 3;
        r_srgb += bk * rest[o];
        g_srgb += bk * rest[o + 1];
        b_srgb += bk * rest[o + 2];
    }

    if splat.sh_degree >= 2 {
        let xx = x * x;
        let yy = y * y;
        let zz = z * z;
        let xy = x * y;
        let yz = y * z;
        let xz = x * z;
        const C2: [f64; 5] = [
            1.092_548_430_592_079_2,
            -1.092_548_430_592_079_2,
            0.315_391_565_252_520_05,
            -1.092_548_430_592_079_2,
            0.546_274_215_296_039_6,
        ];
        let b2 = [
            C2[0] * xy,
            C2[1] * yz,
            C2[2] * (2.0 * zz - xx - yy),
            C2[3] * xz,
            C2[4] * (xx - yy),
        ];
        for (k, &bk) in b2.iter().enumerate() {
            let o = (3 + k) * 3;
            r_srgb += bk * rest[o];
            g_srgb += bk * rest[o + 1];
            b_srgb += bk * rest[o + 2];
        }

        if splat.sh_degree >= 3 {
            const C3: [f64; 7] = [
                -0.590_043_589_926_643_5,
                2.890_611_442_640_554,
                -0.457_045_799_464_465_8,
                0.373_176_332_590_115_4,
                -0.457_045_799_464_465_8,
                1.445_305_721_320_277,
                -0.590_043_589_926_643_5,
            ];
            let b3 = [
                C3[0] * y * (3.0 * xx - yy),
                C3[1] * xy * z,
                C3[2] * y * (4.0 * zz - xx - yy),
                C3[3] * z * (2.0 * zz - 3.0 * xx - 3.0 * yy),
                C3[4] * x * (4.0 * zz - xx - yy),
                C3[5] * z * (xx - yy),
                C3[6] * x * (xx - 3.0 * yy),
            ];
            for (k, &bk) in b3.iter().enumerate() {
                let o = (8 + k) * 3;
                r_srgb += bk * rest[o];
                g_srgb += bk * rest[o + 1];
                b_srgb += bk * rest[o + 2];
            }
        }
    }

    Ok(LinearRgba::new(
        srgb_to_linear_channel(r_srgb.clamp(0.0, 1.0)),
        srgb_to_linear_channel(g_srgb.clamp(0.0, 1.0)),
        srgb_to_linear_channel(b_srgb.clamp(0.0, 1.0)),
        base_lin.a,
    ))
}

/// Resolves mode-specific linear sRGB color for a 3D splat.
pub(crate) fn resolve_splat3d_linear_color(
    splat: &GaussianSplat3D,
    input: &SplatRenderInput<'_>,
) -> Result<LinearRgba, VuxError> {
    match input.mode {
        SplatRenderMode::DataFieldAdditive | SplatRenderMode::DataFieldOit => {
            let clamped = clamp_data_cylinder_color(splat.color)?;
            oklch_to_linear_srgb_clamped(clamped)
        }
        SplatRenderMode::Radiance3D | SplatRenderMode::PlanarDisk2D | SplatRenderMode::Image2D => {
            eval_splat_sh_linear_rgb(splat, input.camera.eye, input.sh_coeffs)
        }
    }
}

/// Resolves mode-specific linear sRGB color for a 2D splat.
pub(crate) fn resolve_splat2d_linear_color(
    splat: &GaussianSplat2D,
    input: &SplatRenderInput<'_>,
) -> Result<LinearRgba, VuxError> {
    match input.mode {
        SplatRenderMode::DataFieldAdditive | SplatRenderMode::DataFieldOit => {
            let clamped = clamp_data_cylinder_color(splat.color)?;
            oklch_to_linear_srgb_clamped(clamped)
        }
        SplatRenderMode::Radiance3D | SplatRenderMode::PlanarDisk2D | SplatRenderMode::Image2D => {
            oklch_to_linear_srgb_clamped(splat.color)
        }
    }
}

/// Projects all 3D + 2D splats in `input` to screen space and sorts them deterministically
/// Back-to-Front (`ftb == false`), Front-to-Back (`ftb == true`), or canonically by geometry
/// for order-independent modes (`DataFieldAdditive`, `Image2D`).
pub fn project_and_sort_splats(
    input: &SplatRenderInput<'_>,
    ftb: bool,
) -> Result<Vec<ProjectedSplatItem>, VuxError> {
    let cam3d = camera_rig_to_camera3d(&input.camera)?;
    let mut items = Vec::with_capacity(input.splats_3d.len() + input.splats_2d.len());

    for (idx, s) in input.splats_3d.iter().enumerate() {
        if let Some(proj) = s.project_ewa_2d(&cam3d, input.viewport, EWA_LOW_PASS_EPS)? {
            let linear_color = resolve_splat3d_linear_color(s, input)?;
            items.push(ProjectedSplatItem {
                splat_2d: proj,
                linear_color,
                source_index: idx,
                from_2d: false,
            });
        }
    }

    for (idx, s) in input.splats_2d.iter().enumerate() {
        let linear_color = resolve_splat2d_linear_color(s, input)?;
        let ([ax1, _], r1) = s.eigen_ellipse_axes(3.0);
        let _ = ax1;
        items.push(ProjectedSplatItem {
            splat_2d: ProjectedSplat2D {
                center_px: s.center,
                depth_view: input.camera.z_near,
                inv_cov_px: s.inv_cov_upper,
                radius_3sigma_px: r1,
                opacity: s.opacity,
                color: s.color,
                cluster_id: idx as u32,
            },
            linear_color,
            source_index: idx,
            from_2d: true,
        });
    }

    match input.mode {
        SplatRenderMode::DataFieldAdditive | SplatRenderMode::Image2D if !ftb => {
            // Canonical geometric order guarantees 100% SHA-256 permutation invariance.
            items.sort_by(|a, b| {
                a.splat_2d
                    .center_px
                    .x
                    .total_cmp(&b.splat_2d.center_px.x)
                    .then_with(|| a.splat_2d.center_px.y.total_cmp(&b.splat_2d.center_px.y))
                    .then_with(|| a.splat_2d.inv_cov_px[0].total_cmp(&b.splat_2d.inv_cov_px[0]))
                    .then_with(|| a.splat_2d.inv_cov_px[1].total_cmp(&b.splat_2d.inv_cov_px[1]))
                    .then_with(|| a.splat_2d.inv_cov_px[2].total_cmp(&b.splat_2d.inv_cov_px[2]))
                    .then_with(|| a.splat_2d.opacity.total_cmp(&b.splat_2d.opacity))
                    .then_with(|| a.splat_2d.cluster_id.cmp(&b.splat_2d.cluster_id))
            });
        }
        _ if ftb => {
            items.sort_by(|a, b| {
                a.splat_2d
                    .depth_view
                    .total_cmp(&b.splat_2d.depth_view)
                    .then_with(|| a.splat_2d.cluster_id.cmp(&b.splat_2d.cluster_id))
                    .then_with(|| a.from_2d.cmp(&b.from_2d))
                    .then_with(|| a.source_index.cmp(&b.source_index))
            });
        }
        _ => {
            items.sort_by(|a, b| {
                b.splat_2d
                    .depth_view
                    .total_cmp(&a.splat_2d.depth_view)
                    .then_with(|| a.splat_2d.cluster_id.cmp(&b.splat_2d.cluster_id))
                    .then_with(|| a.from_2d.cmp(&b.from_2d))
                    .then_with(|| a.source_index.cmp(&b.source_index))
            });
        }
    }

    Ok(items)
}

/// Computes tight inclusive pixel bounding box `(x0, y0, x1, y1)` for a `k_sigma` Gaussian support.
#[inline]
pub(crate) fn splat_pixel_bbox(
    center_px: Vec2,
    inv_cov_px: [f64; 3],
    k_sigma: f64,
    w: usize,
    h: usize,
) -> Option<(usize, usize, usize, usize)> {
    let [cxx, cxy, cyy] = inv_cov_px;
    let det = (cxx * cyy - cxy * cxy).max(1.0e-24);
    let hx = k_sigma * sqrt_f64((cyy / det).max(0.0)) + 1.0;
    let hy = k_sigma * sqrt_f64((cxx / det).max(0.0)) + 1.0;
    if !hx.is_finite() || !hy.is_finite() {
        return None;
    }
    let x0 = floor_f64(center_px.x - hx) as isize;
    let y0 = floor_f64(center_px.y - hy) as isize;
    let x1 = ceil_f64(center_px.x + hx) as isize;
    let y1 = ceil_f64(center_px.y + hy) as isize;
    let w_max = (w as isize) - 1;
    let h_max = (h as isize) - 1;
    if x1 < 0 || y1 < 0 || x0 > w_max || y0 > h_max {
        return None;
    }
    Some((
        x0.clamp(0, w_max) as usize,
        y0.clamp(0, h_max) as usize,
        x1.clamp(0, w_max) as usize,
        y1.clamp(0, h_max) as usize,
    ))
}

/// Selects deterministic energy-weighted top-`budget` 3D splat indices for `DIR-05` wireframes.
pub(crate) fn select_wireframe_3d_indices(
    splats_3d: &[GaussianSplat3D],
    budget: usize,
) -> Vec<usize> {
    if budget == 0 || splats_3d.is_empty() {
        return Vec::new();
    }
    if splats_3d.len() <= budget {
        return (0..splats_3d.len()).collect();
    }
    let mut ranked: Vec<(f64, usize)> = splats_3d
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let max_s = s.scale.x.max(s.scale.y).max(s.scale.z);
            let energy = s.opacity * max_s;
            (energy, i)
        })
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    ranked.truncate(budget);
    ranked.sort_by_key(|&(_, i)| i);
    ranked.into_iter().map(|(_, i)| i).collect()
}

/// Extracts marching-squares analytical iso-density contour segments `(a, b)` in pixel space
/// for Class 2 vector backends (`svg_path`, `plotter_hpgl`, `canvas2d_js`).
pub(crate) fn extract_iso_contour_segments(
    input: &SplatRenderInput<'_>,
    projected: &[ProjectedSplatItem],
) -> Vec<(Vec2, Vec2)> {
    if input.iso_contours.is_empty() || projected.is_empty() {
        return Vec::new();
    }
    let w = input.viewport.width as f64;
    let h = input.viewport.height as f64;
    let cols = (input.viewport.width / 4).clamp(16, 80) as usize;
    let rows = (input.viewport.height / 4).clamp(16, 80) as usize;
    let dx_cell = w / (cols as f64);
    let dy_cell = h / (rows as f64);

    let gw = cols + 1;
    let gh = rows + 1;
    let mut grid = vec![0.0f64; gw * gh];

    for item in projected {
        let p = &item.splat_2d;
        let [cxx, cxy, cyy] = p.inv_cov_px;
        let det = (cxx * cyy - cxy * cxy).max(1.0e-24);
        let hx = 3.0 * sqrt_f64((cyy / det).max(0.0)) + dx_cell;
        let hy = 3.0 * sqrt_f64((cxx / det).max(0.0)) + dy_cell;
        let gx0 = (floor_f64((p.center_px.x - hx) / dx_cell) as isize).clamp(0, cols as isize) as usize;
        let gx1 = (ceil_f64((p.center_px.x + hx) / dx_cell) as isize).clamp(0, cols as isize) as usize;
        let gy0 = (floor_f64((p.center_px.y - hy) / dy_cell) as isize).clamp(0, rows as isize) as usize;
        let gy1 = (ceil_f64((p.center_px.y + hy) / dy_cell) as isize).clamp(0, rows as isize) as usize;

        for gy in gy0..=gy1 {
            let py = (gy as f64) * dy_cell;
            let dy = py - p.center_px.y;
            for gx in gx0..=gx1 {
                let px = (gx as f64) * dx_cell;
                let dx = px - p.center_px.x;
                let q = 0.5 * (cxx * dx * dx + 2.0 * cxy * dx * dy + cyy * dy * dy);
                if q <= 4.5 {
                    let g = if q <= 0.0 {
                        p.opacity
                    } else {
                        p.opacity * exp_f64(-q)
                    };
                    grid[gy * gw + gx] += g;
                }
            }
        }
    }

    let interp = |p0: Vec2, v0: f64, p1: Vec2, v1: f64, iso: f64| -> Vec2 {
        let dv = v1 - v0;
        let t = if abs_f64(dv) > 1.0e-12 {
            ((iso - v0) / dv).clamp(0.0, 1.0)
        } else {
            0.5
        };
        p0.lerp(p1, t)
    };

    let mut out = Vec::new();
    for &iso in input.iso_contours {
        if iso <= 0.0 {
            continue;
        }
        for cy in 0..rows {
            let y0 = (cy as f64) * dy_cell;
            let y1 = ((cy + 1) as f64) * dy_cell;
            for cx in 0..cols {
                let x0 = (cx as f64) * dx_cell;
                let x1 = ((cx + 1) as f64) * dx_cell;
                let v0 = grid[cy * gw + cx]; // top-left
                let v1 = grid[cy * gw + cx + 1]; // top-right
                let v2 = grid[(cy + 1) * gw + cx + 1]; // bottom-right
                let v3 = grid[(cy + 1) * gw + cx]; // bottom-left

                let mask = ((v0 >= iso) as u8)
                    | (((v1 >= iso) as u8) << 1)
                    | (((v2 >= iso) as u8) << 2)
                    | (((v3 >= iso) as u8) << 3);
                if mask == 0 || mask == 15 {
                    continue;
                }

                let p0 = Vec2::new(x0, y0);
                let p1 = Vec2::new(x1, y0);
                let p2 = Vec2::new(x1, y1);
                let p3 = Vec2::new(x0, y1);

                let e_top = interp(p0, v0, p1, v1, iso);
                let e_right = interp(p1, v1, p2, v2, iso);
                let e_bot = interp(p3, v3, p2, v2, iso);
                let e_left = interp(p0, v0, p3, v3, iso);

                match mask {
                    1 | 14 => out.push((e_left, e_top)),
                    2 | 13 => out.push((e_top, e_right)),
                    3 | 12 => out.push((e_left, e_right)),
                    4 | 11 => out.push((e_right, e_bot)),
                    5 => {
                        let center = 0.25 * (v0 + v1 + v2 + v3);
                        if center >= iso {
                            out.push((e_left, e_bot));
                            out.push((e_top, e_right));
                        } else {
                            out.push((e_left, e_top));
                            out.push((e_right, e_bot));
                        }
                    }
                    6 | 9 => out.push((e_top, e_bot)),
                    7 | 8 => out.push((e_left, e_bot)),
                    10 => {
                        let center = 0.25 * (v0 + v1 + v2 + v3);
                        if center >= iso {
                            out.push((e_left, e_top));
                            out.push((e_right, e_bot));
                        } else {
                            out.push((e_left, e_bot));
                            out.push((e_top, e_right));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

/// Rasterizes an analytical anti-aliased 1.0 px line segment onto linear framebuffer `fb`.
fn draw_aa_line_linear(fb: &mut [LinearRgba], w: usize, h: usize, a: Vec2, b: Vec2, col: LinearRgba) {
    let x0 = (floor_f64(a.x.min(b.x)) as isize - 2).clamp(0, w as isize - 1) as usize;
    let y0 = (floor_f64(a.y.min(b.y)) as isize - 2).clamp(0, h as isize - 1) as usize;
    let x1 = (ceil_f64(a.x.max(b.x)) as isize + 2).clamp(0, w as isize - 1) as usize;
    let y1 = (ceil_f64(a.y.max(b.y)) as isize + 2).clamp(0, h as isize - 1) as usize;
    let ba = b - a;
    let lsq = ba.length_sq();
    for py in y0..=y1 {
        let row = py * w;
        for px in x0..=x1 {
            let p = Vec2::new(px as f64 + 0.5, py as f64 + 0.5);
            let pa = p - a;
            let d = if lsq <= 1.0e-20 {
                pa.length()
            } else {
                let t = (pa.dot(ba) / lsq).clamp(0.0, 1.0);
                (pa - ba * t).length()
            };
            let cov = screen_gradient_aa(d - 0.6, 1.0, 1.0);
            if cov > 0.0 {
                blend_over(&mut fb[row + px], col, cov);
            }
        }
    }
}

/// Renders Gaussian splats into raw RGBA8 bytes (`(rgba8, splats_drawn)`) using exact `det_f64`
/// arithmetic and `0 B` hardware Z-buffer — the golden CI numerical oracle for all 5 modes.
pub fn render_splats_rgba8(input: &SplatRenderInput<'_>) -> Result<(Vec<u8>, u32), VuxError> {
    validate_splat_render_input(input)?;
    if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
        return Ok((Vec::new(), 0));
    }

    let w = input.viewport.width as usize;
    let h = input.viewport.height as usize;
    let px_count = w.checked_mul(h).ok_or(VuxError::DomainOverflow)?;
    let mut fb = vec![input.background; px_count];
    let mut drawn = 0u32;

    match input.mode {
        SplatRenderMode::DataFieldAdditive => {
            let items = project_and_sort_splats(input, false)?;
            let mut density = vec![0.0f64; px_count];
            let mut grad = vec![Vec2::ZERO; px_count];
            for item in &items {
                let p = &item.splat_2d;
                let Some((x0, y0, x1, y1)) =
                    splat_pixel_bbox(p.center_px, p.inv_cov_px, 3.0, w, h)
                else {
                    continue;
                };
                let [cxx, cxy, cyy] = p.inv_cov_px;
                for py in y0..=y1 {
                    let row = py * w;
                    let dy = (py as f64 + 0.5) - p.center_px.y;
                    for px in x0..=x1 {
                        let dx = (px as f64 + 0.5) - p.center_px.x;
                        let q = 0.5 * (cxx * dx * dx + 2.0 * cxy * dx * dy + cyy * dy * dy);
                        if q <= 4.5 {
                            let g = if q <= 0.0 {
                                p.opacity
                            } else {
                                p.opacity * exp_f64(-q)
                            };
                            let idx = row + px;
                            density[idx] += g;
                            grad[idx].x -= g * (cxx * dx + cxy * dy);
                            grad[idx].y -= g * (cxy * dx + cyy * dy);
                        }
                    }
                }
                drawn = drawn.saturating_add(1);
            }

            for (idx, &d) in density.iter().enumerate() {
                if d > 1.0e-7 {
                    let col_ok = map_density_to_data_cylinder(d)?;
                    let lin = oklch_to_linear_srgb_clamped(col_ok)?;
                    let cov = (1.0 - exp_f64(-d)).clamp(0.0, 1.0);
                    blend_over(&mut fb[idx], lin, cov);
                }
            }

            if !input.iso_contours.is_empty() {
                let contour_col = LinearRgba::new(0.96, 0.97, 0.99, 1.0);
                for &tau in input.iso_contours {
                    if tau <= 0.0 {
                        continue;
                    }
                    for idx in 0..px_count {
                        let gnorm = grad[idx].length();
                        if gnorm <= 1.0e-6 {
                            continue;
                        }
                        let dist_px = abs_f64(density[idx] - tau) / gnorm;
                        if dist_px < 1.5 {
                            let aa = screen_gradient_aa(dist_px - 0.65, 1.0, 1.0);
                            if aa > 0.0 {
                                blend_over(&mut fb[idx], contour_col, aa);
                            }
                        }
                    }
                }
            }
        }
        SplatRenderMode::DataFieldOit | SplatRenderMode::Radiance3D => {
            let items = project_and_sort_splats(input, false)?;
            for item in &items {
                let p = &item.splat_2d;
                let Some((x0, y0, x1, y1)) =
                    splat_pixel_bbox(p.center_px, p.inv_cov_px, 3.0, w, h)
                else {
                    continue;
                };
                let eff_alpha = (p.opacity * item.linear_color.a).clamp(0.0, 1.0);
                if eff_alpha <= 0.0 {
                    continue;
                }
                let src = LinearRgba::new(
                    item.linear_color.r,
                    item.linear_color.g,
                    item.linear_color.b,
                    1.0,
                );
                let [cxx, cxy, cyy] = p.inv_cov_px;
                for py in y0..=y1 {
                    let row = py * w;
                    let dy = (py as f64 + 0.5) - p.center_px.y;
                    for px in x0..=x1 {
                        let dx = (px as f64 + 0.5) - p.center_px.x;
                        let q = 0.5 * (cxx * dx * dx + 2.0 * cxy * dx * dy + cyy * dy * dy);
                        if q <= 4.5 {
                            let w_g = if q <= 0.0 {
                                eff_alpha
                            } else {
                                eff_alpha * exp_f64(-q)
                            };
                            blend_over(&mut fb[row + px], src, w_g);
                        }
                    }
                }
                drawn = drawn.saturating_add(1);
            }
        }
        SplatRenderMode::Image2D => {
            let items = project_and_sort_splats(input, false)?;
            let mut sum_w = vec![0.0f64; px_count];
            let mut sum_rgb = vec![[0.0f64; 3]; px_count];
            for item in &items {
                let p = &item.splat_2d;
                let Some((x0, y0, x1, y1)) =
                    splat_pixel_bbox(p.center_px, p.inv_cov_px, 3.0, w, h)
                else {
                    continue;
                };
                let eff_alpha = (p.opacity * item.linear_color.a).clamp(0.0, 1.0);
                if eff_alpha <= 0.0 {
                    continue;
                }
                let [cxx, cxy, cyy] = p.inv_cov_px;
                for py in y0..=y1 {
                    let row = py * w;
                    let dy = (py as f64 + 0.5) - p.center_px.y;
                    for px in x0..=x1 {
                        let dx = (px as f64 + 0.5) - p.center_px.x;
                        let q = 0.5 * (cxx * dx * dx + 2.0 * cxy * dx * dy + cyy * dy * dy);
                        if q <= 4.5 {
                            let g = if q <= 0.0 {
                                eff_alpha
                            } else {
                                eff_alpha * exp_f64(-q)
                            };
                            let idx = row + px;
                            sum_w[idx] += g;
                            sum_rgb[idx][0] += g * item.linear_color.r;
                            sum_rgb[idx][1] += g * item.linear_color.g;
                            sum_rgb[idx][2] += g * item.linear_color.b;
                        }
                    }
                }
                drawn = drawn.saturating_add(1);
            }
            for idx in 0..px_count {
                let bg_w = (1.0 - sum_w[idx].clamp(0.0, 1.0)).max(0.0);
                fb[idx].r = (input.background.r * bg_w + sum_rgb[idx][0]).clamp(0.0, 1.0);
                fb[idx].g = (input.background.g * bg_w + sum_rgb[idx][1]).clamp(0.0, 1.0);
                fb[idx].b = (input.background.b * bg_w + sum_rgb[idx][2]).clamp(0.0, 1.0);
                fb[idx].a = (input.background.a * bg_w + sum_w[idx]).clamp(0.0, 1.0);
            }
        }
        SplatRenderMode::PlanarDisk2D => {
            struct PreparedDisk {
                index: usize,
                disk: PlanarDisk2D,
                depth: f64,
                lin: LinearRgba,
                bbox: (usize, usize, usize, usize),
            }
            let cam3d = camera_rig_to_camera3d(&input.camera)?;
            let mut disks: Vec<PreparedDisk> = Vec::with_capacity(input.splats_3d.len());
            for (idx, s) in input.splats_3d.iter().enumerate() {
                // Project disk envelope with EWA to compute tight pixel bounds + depth.
                let mut disk_env = *s;
                disk_env.scale.z = 1.0e-4;
                let Some(proj) = disk_env.project_ewa_2d(&cam3d, input.viewport, EWA_LOW_PASS_EPS)?
                else {
                    continue;
                };
                // Envelope must cover `3.0 * sqrt(1 + 0.3^2) = 3.132` plus perspective projection margin.
                let Some(bbox) =
                    splat_pixel_bbox(proj.center_px, proj.inv_cov_px, 3.25, w, h)
                else {
                    continue;
                };
                let disk = PlanarDisk2D::from_splat3d(s);
                let lin = resolve_splat3d_linear_color(s, input)?;
                disks.push(PreparedDisk {
                    index: idx,
                    disk,
                    depth: proj.depth_view,
                    lin,
                    bbox,
                });
            }
            disks.sort_by(|a, b| {
                b.depth
                    .total_cmp(&a.depth)
                    .then_with(|| a.disk.cluster_id.cmp(&b.disk.cluster_id))
                    .then_with(|| a.index.cmp(&b.index))
            });

            for d in &disks {
                let (x0, y0, x1, y1) = d.bbox;
                let src = LinearRgba::new(d.lin.r, d.lin.g, d.lin.b, 1.0);
                for py in y0..=y1 {
                    let row = py * w;
                    for px in x0..=x1 {
                        let (ro, rd) = input.camera.ray_for_pixel(px as f64 + 0.5, py as f64 + 0.5);
                        let w_disk = (d.disk.eval_ray(ro, rd, 0.3) * d.lin.a).clamp(0.0, 1.0);
                        if w_disk > 0.0 {
                            blend_over(&mut fb[row + px], src, w_disk);
                        }
                    }
                }
                drawn = drawn.saturating_add(1);
            }

            // Also render any explicit 2D splats in the scene.
            for s in input.splats_2d {
                let Some((x0, y0, x1, y1)) =
                    splat_pixel_bbox(s.center, s.inv_cov_upper, 3.0, w, h)
                else {
                    continue;
                };
                let lin = resolve_splat2d_linear_color(s, input)?;
                let src = LinearRgba::new(lin.r, lin.g, lin.b, 1.0);
                for py in y0..=y1 {
                    let row = py * w;
                    for px in x0..=x1 {
                        let g = (s.eval_weight(Vec2::new(px as f64 + 0.5, py as f64 + 0.5)) * lin.a)
                            .clamp(0.0, 1.0);
                        if g > 0.0 {
                            blend_over(&mut fb[row + px], src, g);
                        }
                    }
                }
                drawn = drawn.saturating_add(1);
            }
        }
    }

    if input.wireframe {
        let wire_col = LinearRgba::new(0.95, 0.97, 1.0, 0.9);
        let selected_3d = select_wireframe_3d_indices(input.splats_3d, input.wireframe_budget);
        for &idx in &selected_3d {
            let s = &input.splats_3d[idx];
            wireframe_ellipsoid_polylines(s, input.wireframe_k_sigma, 24, |seg| {
                if let Some((sa, sb)) = input.camera.clip_and_project_segment(seg[0], seg[1]) {
                    draw_aa_line_linear(&mut fb, w, h, sa, sb, wire_col);
                }
            });
        }
        let rem_budget = input.wireframe_budget.saturating_sub(selected_3d.len());
        for s in input.splats_2d.iter().take(rem_budget) {
            let ([ax1, ax2], _) = s.eigen_ellipse_axes(input.wireframe_k_sigma);
            let steps = 24usize;
            let mut prev = s.center + ax1;
            for step in 1..=steps {
                let theta = if step == steps {
                    0.0
                } else {
                    (step as f64) * vux_math::TAU / (steps as f64)
                };
                let (sn, cs) = vux_math::sin_cos_f64(theta);
                let cur = s.center + ax1 * cs + ax2 * sn;
                draw_aa_line_linear(&mut fb, w, h, prev, cur, wire_col);
                prev = cur;
            }
        }
    }

    let mut rgba = Vec::with_capacity(px_count * 4);
    for px in fb {
        let s8 = linear_srgb_to_srgb8(px);
        rgba.extend_from_slice(&[s8.r, s8.g, s8.b, s8.a]);
    }
    Ok((rgba, drawn))
}

/// Renders Gaussian splats through Class 1B `rgb_raster` (`det_f64` golden oracle, `z_buffer_bytes == 0`).
pub fn render_splats_rgb_raster_with_format(
    input: &SplatRenderInput<'_>,
    format: RgbOutputFormat,
) -> Result<RenderOutput, VuxError> {
    RgbRasterBackend {
        format,
        ..RgbRasterBackend::default()
    }
    .render_splats(input)
}

/// Renders Gaussian splats through Class 1B `rgb_raster` into deterministic RFC 2083 PNG (`z_buffer_bytes == 0`).
pub fn render_splats_rgb_raster(input: &SplatRenderInput<'_>) -> Result<RenderOutput, VuxError> {
    render_splats_rgb_raster_with_format(input, RgbOutputFormat::Png)
}

/// Renders Gaussian splats through Class 2 `svg_path` (`0 <text>`, `0 <feGaussianBlur>`, `z_buffer_bytes == 0`).
pub fn render_splats_svg(input: &SplatRenderInput<'_>, decimals: u8) -> Result<RenderOutput, VuxError> {
    crate::svg_path::SvgPathBackend::new(decimals).render_splats(input)
}

/// Renders Gaussian splats through Class 2 `plotter_hpgl` (FTB hidden-line clipped $2\sigma$ ellipses).
pub fn render_splats_hpgl(
    input: &SplatRenderInput<'_>,
    backend: &crate::plotter_hpgl::PlotterHpglBackend,
) -> Result<RenderOutput, VuxError> {
    backend.render_splats(input)
}

/// Renders Gaussian splats through Class 2/3 `canvas2d_js` (passes `audit_js_banlist`).
pub fn render_splats_canvas2d(
    input: &SplatRenderInput<'_>,
    decimals: u8,
) -> Result<RenderOutput, VuxError> {
    crate::canvas2d_js::Canvas2dJsBackend::new(decimals).render_splats(input)
}

/// Renders Gaussian splats through Class 3 `webgl2_sdf` (`DEPTH_BITS = 0`, `RGBA32F` + `texelFetch`).
pub fn render_splats_webgl2(
    input: &SplatRenderInput<'_>,
    backend: &crate::webgl2_sdf::Webgl2SdfBackend,
) -> Result<RenderOutput, VuxError> {
    backend.render_splats(input)
}

/// Helper encoding raw RGBA8 or PNG bytes for `RgbRasterBackend::render_splats`.
pub(crate) fn encode_rgb_splat_output(
    format: RgbOutputFormat,
    viewport: Viewport,
    rgba: Vec<u8>,
    drawn: u32,
) -> Result<RenderOutput, VuxError> {
    let mime = match format {
        RgbOutputFormat::Png => "image/png",
        RgbOutputFormat::RawRgba8 => "application/octet-stream",
    };
    let bytes = match format {
        RgbOutputFormat::Png => encode_rgba8_png(&rgba, viewport.width, viewport.height)?,
        RgbOutputFormat::RawRgba8 => rgba,
    };
    Ok(RenderOutput::from_bytes(
        crate::backend::BackendId::RgbRaster,
        mime,
        viewport,
        bytes,
        drawn,
        0,
        0,
        None,
    ))
}
