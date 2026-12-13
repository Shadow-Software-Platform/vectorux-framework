//! Tier 0 Deterministic Gaussian Splat Math Kernel (`#![no_std]`, zero external deps).
//!
//! Primary scientific foundations:
//! - Zwicker et al. (2001, 2002): EWA Splatting (3D-to-2D Jacobian affine projection & low-pass filter).
//! - Kerbl et al. (2023): 3D Gaussian Splatting (`R S S^T R^T` anisotropic covariance).
//! - Huang et al. (2024): 2D Gaussian Splatting (`PlanarDisk2D` tangent-space ray-splat intersection).
//! - Zhang et al. (2024): GaussianImage (`GaussianSplat2D` analytical accumulation).
//!
//! Architectural guarantees:
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - Zero OS CRT `libm` calls (routes all float transcendentals through `crate::det_f64`).
//! - `GaussianSplat2DQ16` uses strictly pure integer Q16.16 arithmetic (`<= 36 B`, zero floats)
//!   and is gated behind `splat_q16` or `splat` so `q16_class1a_core` incurs `0 B` overhead.

#[cfg(feature = "splat")]
use crate::color::OklchColor;
#[cfg(feature = "splat")]
use crate::det_f64::{abs_f64, exp_f64, hypot_f64, sin_cos_f64, sqrt_f64, tan_f64, TAU, PI};
use crate::error::VuxError;
#[cfg(any(feature = "splat_q16", feature = "splat"))]
use crate::fixed::{Q16, Q16_ZERO, Vec2Q16, bayer_dither_4x4, round_rne_shift_i64};
#[cfg(any(feature = "splat_q16", feature = "splat"))]
use crate::perceptual::exp_neg_q16;
#[cfg(feature = "splat")]
use crate::scene_prim::Camera3D;
#[cfg(feature = "splat")]
use crate::vec::{Mat3, Vec2, Vec3};
#[cfg(feature = "splat")]
use crate::Viewport;

/// Five canonical Gaussian splat rendering & data-enrichment modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum SplatRenderMode {
    /// Commutative, order-independent linear density accumulation mapped through `oklch_data_cylinder`.
    DataFieldAdditive = 0,
    /// Depth-sorted translucent ellipsoids locked strictly to `oklch_data_cylinder` (`C_0 = 0.08`, SH0).
    DataFieldOit = 1,
    /// Full view-dependent SH degrees 0–3 photorealistic EWA 3DGS.
    #[default]
    Radiance3D = 2,
    /// Order-independent accumulated 2D Gaussian summation (GaussianImage).
    Image2D = 3,
    /// Oriented planar 2DGS surface-accurate splatting (Huang et al., 2024).
    PlanarDisk2D = 4,
}

impl SplatRenderMode {
    /// Canonical lowercase serialization token.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DataFieldAdditive => "data_field_additive",
            Self::DataFieldOit => "data_field_oit",
            Self::Radiance3D => "radiance_3d",
            Self::Image2D => "image_2d",
            Self::PlanarDisk2D => "planar_disk_2d",
        }
    }

    /// Parses canonical mode strings (case-sensitive snake_case or CamelCase aliases).
    pub fn parse_mode(s: &str) -> Result<Self, VuxError> {
        match s {
            "data_field_additive" | "DataFieldAdditive" | "additive" => Ok(Self::DataFieldAdditive),
            "data_field_oit" | "DataFieldOit" | "oit" => Ok(Self::DataFieldOit),
            "radiance_3d" | "Radiance3D" | "radiance3d" => Ok(Self::Radiance3D),
            "image_2d" | "Image2D" | "image2d" => Ok(Self::Image2D),
            "planar_disk_2d" | "PlanarDisk2D" | "planar2d" => Ok(Self::PlanarDisk2D),
            _ => Err(VuxError::ParseFailure),
        }
    }
}

/// 3D anisotropic Gaussian splat (`Copy`, `f64`).
///
/// World-space covariance:
/// `Sigma = R(q) diag(s_x^2, s_y^2, s_z^2) R(q)^T in S_{++}^3`.
#[cfg(feature = "splat")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GaussianSplat3D {
    pub center: Vec3,
    pub scale: Vec3,
    /// Unit quaternion `[w, x, y, z]`.
    pub rot_quat: [f64; 4],
    pub opacity: f64,
    pub color: OklchColor,
    pub sh_offset: u32,
    pub sh_degree: u8,
    pub cluster_id: u32,
}

#[cfg(feature = "splat")]
impl GaussianSplat3D {
    /// Maximum allowed unit-quaternion norm deviation before `new_checked` rejects.
    pub const QUAT_NORM_TOL: f64 = 1.0e-4;

    /// Constructs a validated `GaussianSplat3D` enforcing finite inputs, `scale > 0`,
    /// unit quaternion (`| ||q||_2 - 1 | <= 1e-4`), `opacity in [0, 1]`, and `sh_degree <= 3`.
    #[allow(clippy::too_many_arguments)]
    pub fn new_checked(
        center: Vec3,
        scale: Vec3,
        rot_quat: [f64; 4],
        opacity: f64,
        color: OklchColor,
        sh_offset: u32,
        sh_degree: u8,
        cluster_id: u32,
    ) -> Result<Self, VuxError> {
        center.require_finite()?;
        scale.require_finite()?;
        if scale.x <= 0.0 || scale.y <= 0.0 || scale.z <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        for &q in &rot_quat {
            if !q.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
        }
        let q_norm = quat_norm_safe(rot_quat);
        if !q_norm.is_finite() || abs_f64(q_norm - 1.0) > Self::QUAT_NORM_TOL {
            return Err(VuxError::InvalidDimension);
        }
        if !opacity.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        if !(0.0..=1.0).contains(&opacity) {
            return Err(VuxError::InvalidDimension);
        }
        color.require_finite()?;
        if !(0.0..=1.0).contains(&color.l)
            || color.c < 0.0
            || !(0.0..=1.0).contains(&color.a)
        {
            return Err(VuxError::InvalidDimension);
        }
        if sh_degree > 3 {
            return Err(VuxError::InvalidDimension);
        }

        Ok(Self {
            center,
            scale,
            rot_quat,
            opacity,
            color,
            sh_offset,
            sh_degree,
            cluster_id,
        })
    }

    /// Constructs a `GaussianSplat3D` by normalizing a non-zero finite quaternion first.
    #[allow(clippy::too_many_arguments)]
    pub fn new_normalized(
        center: Vec3,
        scale: Vec3,
        rot_quat: [f64; 4],
        opacity: f64,
        color: OklchColor,
        sh_offset: u32,
        sh_degree: u8,
        cluster_id: u32,
    ) -> Result<Self, VuxError> {
        for &q in &rot_quat {
            if !q.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
        }
        let q_norm = quat_norm_safe(rot_quat);
        if !q_norm.is_finite() || q_norm <= 1.0e-15 {
            return Err(VuxError::SingularTransform);
        }
        let inv = 1.0 / q_norm;
        let q_unit = [
            rot_quat[0] * inv,
            rot_quat[1] * inv,
            rot_quat[2] * inv,
            rot_quat[3] * inv,
        ];
        Self::new_checked(
            center, scale, q_unit, opacity, color, sh_offset, sh_degree, cluster_id,
        )
    }

    /// Exact `SO(3)` rotation matrix `R(q)` from unit quaternion `[w, x, y, z]`.
    #[inline]
    pub fn rotation_matrix(&self) -> Mat3 {
        let qn = quat_norm_safe(self.rot_quat);
        let (w, x, y, z) = if qn > 1.0e-15 && qn.is_finite() {
            let inv = 1.0 / qn;
            (
                self.rot_quat[0] * inv,
                self.rot_quat[1] * inv,
                self.rot_quat[2] * inv,
                self.rot_quat[3] * inv,
            )
        } else {
            (1.0, 0.0, 0.0, 0.0)
        };
        let xx = x * x;
        let yy = y * y;
        let zz = z * z;
        let xy = x * y;
        let xz = x * z;
        let yz = y * z;
        let wx = w * x;
        let wy = w * y;
        let wz = w * z;

        Mat3::from_rows([
            [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
            [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
            [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
        ])
    }

    /// World-space 3x3 symmetric positive-definite covariance `Sigma = R S S^T R^T`.
    #[inline]
    pub fn covariance_3d(&self) -> Mat3 {
        let r = self.rotation_matrix();
        let m = [
            [r.m[0][0] * self.scale.x, r.m[0][1] * self.scale.y, r.m[0][2] * self.scale.z],
            [r.m[1][0] * self.scale.x, r.m[1][1] * self.scale.y, r.m[1][2] * self.scale.z],
            [r.m[2][0] * self.scale.x, r.m[2][1] * self.scale.y, r.m[2][2] * self.scale.z],
        ];
        let s00 = m[0][0] * m[0][0] + m[0][1] * m[0][1] + m[0][2] * m[0][2];
        let s01 = m[0][0] * m[1][0] + m[0][1] * m[1][1] + m[0][2] * m[1][2];
        let s02 = m[0][0] * m[2][0] + m[0][1] * m[2][1] + m[0][2] * m[2][2];
        let s11 = m[1][0] * m[1][0] + m[1][1] * m[1][1] + m[1][2] * m[1][2];
        let s12 = m[1][0] * m[2][0] + m[1][1] * m[2][1] + m[1][2] * m[2][2];
        let s22 = m[2][0] * m[2][0] + m[2][1] * m[2][1] + m[2][2] * m[2][2];
        Mat3::from_rows([[s00, s01, s02], [s01, s11, s12], [s02, s12, s22]])
    }

    /// Analytical factorized determinant `det(Sigma) = (s_x * s_y * s_z)^2`
    /// immune to dense 3x3 matrix multiplication cancellation at extreme aspect ratios.
    #[inline]
    pub fn covariance_determinant(&self) -> f64 {
        let prod = self.scale.x * self.scale.y * self.scale.z;
        prod * prod
    }

    /// Returns the three orthonormal local axes `(tangent_u, tangent_v, normal)` of `R(q)`.
    #[inline]
    pub fn tangent_frame(&self) -> (Vec3, Vec3, Vec3) {
        let r = self.rotation_matrix();
        (
            Vec3::new(r.m[0][0], r.m[1][0], r.m[2][0]),
            Vec3::new(r.m[0][1], r.m[1][1], r.m[2][1]),
            Vec3::new(r.m[0][2], r.m[1][2], r.m[2][2]),
        )
    }

    /// Projects this 3D Gaussian splat onto 2D pixel space via Zwicker (2001/2002) EWA Jacobian.
    ///
    /// Uses `vux-render`'s right-handed `CameraRig` convention (`-Z` is camera forward, `+Y` is
    /// camera up, screen `y` is top-down `sy = (1 - ndc_y) * 0.5 * H`). Performs exact `det_f64`
    /// camera-relative translation `p_rel = mu - eye`, culls `z_d = -t_z < z_near` in perspective
    /// mode, clamps tangent ratios `|t_x/z_d| <= 1.3 * half_w` and `|t_y/z_d| <= 1.3 * half_h`
    /// inside the Jacobian, and adds Zwicker's isotropic low-pass filter `lp_eps * I_2`.
    pub fn project_ewa_2d(
        &self,
        camera: &Camera3D,
        viewport: Viewport,
        lp_eps: f64,
    ) -> Result<Option<ProjectedSplat2D>, VuxError> {
        self.center.require_finite()?;
        self.scale.require_finite()?;
        if self.scale.x <= 0.0 || self.scale.y <= 0.0 || self.scale.z <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        for &q in &self.rot_quat {
            if !q.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
        }
        let qn = quat_norm_safe(self.rot_quat);
        if !qn.is_finite() || abs_f64(qn - 1.0) > Self::QUAT_NORM_TOL {
            return Err(VuxError::InvalidDimension);
        }
        if !self.opacity.is_finite() || !lp_eps.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        if !(0.0..=1.0).contains(&self.opacity) || lp_eps < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        self.color.require_finite()?;

        camera.eye.require_finite()?;
        camera.target.require_finite()?;
        camera.up.require_finite()?;
        if !camera.fov_y_rad.is_finite()
            || !camera.z_near.is_finite()
            || !camera.z_far.is_finite()
            || !camera.zoom.is_finite()
            || !viewport.dpi_scale.is_finite()
        {
            return Err(VuxError::NonFiniteInput);
        }
        if viewport.width < 2
            || viewport.height < 2
            || camera.fov_y_rad <= 0.0
            || camera.fov_y_rad >= PI
            || camera.z_near <= 0.0
            || camera.z_far <= camera.z_near
            || camera.zoom <= 0.0
        {
            return Err(VuxError::InvalidDimension);
        }

        let to_target = camera.target - camera.eye;
        let focus_dist = to_target.length();
        let forward = to_target.try_normalize()?;
        let right = forward.cross(camera.up).try_normalize()?;
        let up = right.cross(forward).try_normalize()?;

        let width = viewport.width as f64;
        let height = viewport.height as f64;
        let aspect = width / height;
        let half_h = tan_f64(0.5 * camera.fov_y_rad) / camera.zoom;
        let half_w = half_h * aspect;

        // Exact det_f64 camera-relative translation (`-Z` forward: t_z = -rel.dot(forward)).
        let p_rel = self.center - camera.eye;
        let t_x = p_rel.dot(right);
        let t_y = p_rel.dot(up);
        let z_d = p_rel.dot(forward); // z_d = -t_z

        if !camera.orthographic && z_d < camera.z_near {
            return Ok(None);
        }

        // View rotation matrix W with rows [right, up, -forward] (det = +1).
        let w_mat = [
            [right.x, right.y, right.z],
            [up.x, up.y, up.z],
            [-forward.x, -forward.y, -forward.z],
        ];

        let (ndc_x, ndc_y, j_row0, j_row1) = if camera.orthographic {
            let ortho_h = focus_dist.max(1.0) * half_h;
            let ortho_w = ortho_h * aspect;
            let fx = (0.5 * width) / ortho_w;
            let fy = (0.5 * height) / ortho_h;
            (
                t_x / ortho_w,
                t_y / ortho_h,
                [fx, 0.0, 0.0],
                [0.0, -fy, 0.0],
            )
        } else {
            let fx = (0.5 * width) / half_w;
            let fy = (0.5 * height) / half_h;
            let lim_x = 1.3 * half_w;
            let lim_y = 1.3 * half_h;
            let tx_c = z_d * (t_x / z_d).clamp(-lim_x, lim_x);
            let ty_c = z_d * (t_y / z_d).clamp(-lim_y, lim_y);
            let inv_z = 1.0 / z_d;
            let inv_z2 = inv_z * inv_z;
            (
                t_x / (z_d * half_w),
                t_y / (z_d * half_h),
                [fx * inv_z, 0.0, fx * tx_c * inv_z2],
                [0.0, -fy * inv_z, -fy * ty_c * inv_z2],
            )
        };

        let center_px = Vec2::new(
            (ndc_x + 1.0) * 0.5 * width,
            (1.0 - ndc_y) * 0.5 * height,
        )
        .require_finite()?;

        // T = J * W (2x3)
        let mut t_mat = [[0.0f64; 3]; 2];
        for c in 0..3 {
            t_mat[0][c] = j_row0[0] * w_mat[0][c] + j_row0[1] * w_mat[1][c] + j_row0[2] * w_mat[2][c];
            t_mat[1][c] = j_row1[0] * w_mat[0][c] + j_row1[1] * w_mat[1][c] + j_row1[2] * w_mat[2][c];
        }

        // Square-root factor space: M = (J * W * R) * diag(s) (2x3),
        // computing Sigma_2D = M M^T + lp_eps * I_2 without squaring into Sigma_3D first,
        // preserving full precision at extreme aspect ratios (e.g. 10^7 scale / 10^14 variance).
        let r_mat = self.rotation_matrix();
        let scales = [self.scale.x, self.scale.y, self.scale.z];
        let mut m_mat = [[0.0f64; 3]; 2];
        for (row, m_row) in m_mat.iter_mut().enumerate() {
            for (col, slot) in m_row.iter_mut().enumerate() {
                let tr = t_mat[row][0] * r_mat.m[0][col]
                    + t_mat[row][1] * r_mat.m[1][col]
                    + t_mat[row][2] * r_mat.m[2][col];
                *slot = tr * scales[col];
            }
        }

        let a_0 = m_mat[0][0] * m_mat[0][0] + m_mat[0][1] * m_mat[0][1] + m_mat[0][2] * m_mat[0][2];
        let b = m_mat[0][0] * m_mat[1][0] + m_mat[0][1] * m_mat[1][1] + m_mat[0][2] * m_mat[1][2];
        let c_0 = m_mat[1][0] * m_mat[1][0] + m_mat[1][1] * m_mat[1][1] + m_mat[1][2] * m_mat[1][2];
        let a = a_0 + lp_eps;
        let c = c_0 + lp_eps;
        if !a.is_finite() || !b.is_finite() || !c.is_finite() {
            return Err(VuxError::DomainOverflow);
        }

        // Cancellation-free 2x2 determinant via Lagrange's identity on the 2 rows of M:
        // det(M M^T + lp_eps I_2) = ||m0 x m1||^2 + lp_eps * (||m0||^2 + ||m1||^2) + lp_eps^2.
        let cross_x = m_mat[0][1] * m_mat[1][2] - m_mat[0][2] * m_mat[1][1];
        let cross_y = m_mat[0][2] * m_mat[1][0] - m_mat[0][0] * m_mat[1][2];
        let cross_z = m_mat[0][0] * m_mat[1][1] - m_mat[0][1] * m_mat[1][0];
        let det_raw = cross_x * cross_x
            + cross_y * cross_y
            + cross_z * cross_z
            + lp_eps * (a_0 + c_0)
            + lp_eps * lp_eps;
        if !det_raw.is_finite() {
            return Err(VuxError::DomainOverflow);
        }
        let det = det_raw.max(1.0e-30);
        let inv_det = 1.0 / det;
        let inv_cov_px = [c * inv_det, -b * inv_det, a * inv_det];
        if !inv_cov_px[0].is_finite() || !inv_cov_px[1].is_finite() || !inv_cov_px[2].is_finite() {
            return Err(VuxError::DomainOverflow);
        }

        let half_tr = 0.5 * (a + c);
        let disc = hypot_f64(0.5 * (a - c), b);
        let lam1 = (half_tr + disc).max(0.0);
        let radius_3sigma_px = 3.0 * sqrt_f64(lam1);

        Ok(Some(ProjectedSplat2D {
            center_px,
            depth_view: z_d,
            inv_cov_px,
            radius_3sigma_px,
            opacity: self.opacity,
            color: self.color,
            cluster_id: self.cluster_id,
        }))
    }
}

/// Screen-space 2D EWA projection of a `GaussianSplat3D` (`Copy`, `f64`).
#[cfg(feature = "splat")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectedSplat2D {
    pub center_px: Vec2,
    pub depth_view: f64,
    /// Upper-triangle symmetric inverse 2x2 pixel covariance `[cxx, cxy, cyy]`.
    pub inv_cov_px: [f64; 3],
    pub radius_3sigma_px: f64,
    pub opacity: f64,
    pub color: OklchColor,
    pub cluster_id: u32,
}

#[cfg(feature = "splat")]
impl ProjectedSplat2D {
    /// Converts this projected screen splat into a `GaussianSplat2D` ready for analytical evaluation.
    #[inline]
    pub const fn to_splat_2d(&self) -> GaussianSplat2D {
        GaussianSplat2D {
            center: self.center_px,
            inv_cov_upper: self.inv_cov_px,
            opacity: self.opacity,
            color: self.color,
        }
    }
}

/// 2D analytical anisotropic Gaussian splat (`Copy`, `f64`).
#[cfg(feature = "splat")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GaussianSplat2D {
    pub center: Vec2,
    /// Upper-triangle symmetric inverse 2x2 covariance `[cxx, cxy, cyy]` (`cxx > 0, det > 0`).
    pub inv_cov_upper: [f64; 3],
    pub opacity: f64,
    pub color: OklchColor,
}

#[cfg(feature = "splat")]
impl GaussianSplat2D {
    /// Constructs a validated SPD `GaussianSplat2D` from `[cxx, cxy, cyy]`.
    pub fn new_checked(
        center: Vec2,
        inv_cov_upper: [f64; 3],
        opacity: f64,
        color: OklchColor,
    ) -> Result<Self, VuxError> {
        center.require_finite()?;
        let [cxx, cxy, cyy] = inv_cov_upper;
        if !cxx.is_finite() || !cxy.is_finite() || !cyy.is_finite() || !opacity.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        let det = cxx * cyy - cxy * cxy;
        if cxx <= 0.0 || cyy <= 0.0 || det <= 0.0 {
            return Err(VuxError::SingularTransform);
        }
        if !(0.0..=1.0).contains(&opacity) {
            return Err(VuxError::InvalidDimension);
        }
        color.require_finite()?;
        if !(0.0..=1.0).contains(&color.l)
            || color.c < 0.0
            || !(0.0..=1.0).contains(&color.a)
        {
            return Err(VuxError::InvalidDimension);
        }
        Ok(Self {
            center,
            inv_cov_upper,
            opacity,
            color,
        })
    }

    /// Constructs a `GaussianSplat2D` by inverting an SPD 2x2 covariance `[a, b, c]`.
    pub fn from_cov_upper(
        center: Vec2,
        cov_upper: [f64; 3],
        opacity: f64,
        color: OklchColor,
    ) -> Result<Self, VuxError> {
        let [a, b, c] = cov_upper;
        if !a.is_finite() || !b.is_finite() || !c.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        let det = a * c - b * b;
        if a <= 0.0 || c <= 0.0 || det <= 1.0e-30 {
            return Err(VuxError::SingularTransform);
        }
        let inv_det = 1.0 / det;
        Self::new_checked(center, [c * inv_det, -b * inv_det, a * inv_det], opacity, color)
    }

    /// Evaluates quadratic Mahalanobis form `q(d) = 0.5 * (cxx*dx^2 + 2*cxy*dx*dy + cyy*dy^2)`.
    #[inline]
    pub fn eval_mahalanobis(&self, p: Vec2) -> f64 {
        let dx = p.x - self.center.x;
        let dy = p.y - self.center.y;
        let [cxx, cxy, cyy] = self.inv_cov_upper;
        0.5 * (cxx * dx * dx + 2.0 * cxy * dx * dy + cyy * dy * dy)
    }

    /// Evaluates Gaussian weight `alpha * exp(-q(d))`, returning `0.0` for `q > 4.5` (`3 sigma`).
    #[inline]
    pub fn eval_weight(&self, p: Vec2) -> f64 {
        let q = self.eval_mahalanobis(p);
        if !q.is_finite() || q > 4.5 {
            0.0
        } else if q <= 0.0 {
            self.opacity
        } else {
            self.opacity * exp_f64(-q)
        }
    }

    /// Computes closed-form `k_sigma` principal ellipse semi-axis vectors and major radius.
    ///
    /// Returns `([major_semi_axis, minor_semi_axis], major_radius)` satisfying
    /// `eval_mahalanobis(center + axis) == 0.5 * k_sigma^2`.
    pub fn eigen_ellipse_axes(&self, k_sigma: f64) -> ([Vec2; 2], f64) {
        let [cxx, cxy, cyy] = self.inv_cov_upper;
        let det_inv = (cxx * cyy - cxy * cxy).max(1.0e-30);
        let inv_det = 1.0 / det_inv;
        // Covariance Sigma = inv(inv_cov_upper) = [[a, b], [b, c]]
        let a = cyy * inv_det;
        let b = -cxy * inv_det;
        let c = cxx * inv_det;

        let half_tr = 0.5 * (a + c);
        let diff_half = 0.5 * (a - c);
        let disc = hypot_f64(diff_half, b);
        let lam1 = (half_tr + disc).max(0.0);
        // Cancellation-free minor eigenvalue via reciprocal of Sigma^{-1}'s dominant eigenvalue:
        // mu_max = 0.5*(cxx + cyy) + hypot(0.5*(cxx - cyy), cxy), lam2 = 1 / mu_max.
        let mu_max = 0.5 * (cxx + cyy) + hypot_f64(0.5 * (cxx - cyy), cxy);
        let lam2 = if mu_max > 0.0 && mu_max.is_finite() {
            1.0 / mu_max
        } else {
            0.0
        };

        let v1 = if abs_f64(b) <= 1.0e-18 * (a + c).max(1.0) {
            if a >= c {
                Vec2::new(1.0, 0.0)
            } else {
                Vec2::new(0.0, 1.0)
            }
        } else if a >= c {
            Vec2::new(diff_half + disc, b).normalized_or(Vec2::new(1.0, 0.0))
        } else {
            Vec2::new(b, -diff_half + disc).normalized_or(Vec2::new(0.0, 1.0))
        };
        let v2 = Vec2::new(-v1.y, v1.x);

        let r1 = k_sigma * sqrt_f64(lam1);
        let r2 = k_sigma * sqrt_f64(lam2);
        ([v1 * r1, v2 * r2], r1)
    }
}

/// Oriented planar 2D Gaussian disk in 3D space (Huang et al., 2024 2DGS).
#[cfg(feature = "splat")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlanarDisk2D {
    pub center: Vec3,
    pub tangent_u: Vec3,
    pub tangent_v: Vec3,
    pub scale_uv: [f64; 2],
    pub opacity: f64,
    pub color: OklchColor,
    pub cluster_id: u32,
}

#[cfg(feature = "splat")]
impl PlanarDisk2D {
    /// Constructs a validated `PlanarDisk2D` with orthonormal tangents and positive `scale_uv`.
    #[allow(clippy::too_many_arguments)]
    pub fn new_checked(
        center: Vec3,
        tangent_u: Vec3,
        tangent_v: Vec3,
        scale_uv: [f64; 2],
        opacity: f64,
        color: OklchColor,
        cluster_id: u32,
    ) -> Result<Self, VuxError> {
        center.require_finite()?;
        let tu = tangent_u.try_normalize()?;
        let tv_raw = tangent_v.require_finite()?;
        let tv = (tv_raw - tu * tv_raw.dot(tu)).try_normalize()?;
        if !scale_uv[0].is_finite() || !scale_uv[1].is_finite() || !opacity.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        if scale_uv[0] <= 0.0 || scale_uv[1] <= 0.0 || !(0.0..=1.0).contains(&opacity) {
            return Err(VuxError::InvalidDimension);
        }
        color.require_finite()?;
        Ok(Self {
            center,
            tangent_u: tu,
            tangent_v: tv,
            scale_uv,
            opacity,
            color,
            cluster_id,
        })
    }

    /// Extracts an oriented planar disk from the `(x, y)` tangent plane of a `GaussianSplat3D`.
    #[inline]
    pub fn from_splat3d(s: &GaussianSplat3D) -> Self {
        let (tu, tv, _) = s.tangent_frame();
        Self {
            center: s.center,
            tangent_u: tu,
            tangent_v: tv,
            scale_uv: [s.scale.x, s.scale.y],
            opacity: s.opacity,
            color: s.color,
            cluster_id: s.cluster_id,
        }
    }

    /// Exact ray-plane intersection returning `Some((t_hit, u_local, v_local))` in normalized
    /// disk coordinates `(u/s_u, v/s_v)` for `t_hit > 0`.
    pub fn intersect_ray(&self, ray_origin: Vec3, ray_dir: Vec3) -> Option<(f64, f64, f64)> {
        let normal = self.tangent_u.cross(self.tangent_v);
        let denom = ray_dir.dot(normal);
        if abs_f64(denom) <= 1.0e-12 {
            return None;
        }
        let t_hit = (self.center - ray_origin).dot(normal) / denom;
        if !t_hit.is_finite() || t_hit <= 0.0 {
            return None;
        }
        let hit = ray_origin + ray_dir * t_hit;
        let offset = hit - self.center;
        let u = offset.dot(self.tangent_u) / self.scale_uv[0];
        let v = offset.dot(self.tangent_v) / self.scale_uv[1];
        Some((t_hit, u, v))
    }

    /// Evaluates planar 2DGS Gaussian alpha along a primary ray with grazing-angle low-pass clamp.
    pub fn eval_ray(&self, ray_origin: Vec3, ray_dir: Vec3, min_screen_sigma: f64) -> f64 {
        let Some((_, u, v)) = self.intersect_ray(ray_origin, ray_dir) else {
            return 0.0;
        };
        let q_ray = 0.5 * (u * u + v * v);
        // Isotropic low-pass convolution `Sigma_uv + s^2 I` for grazing-angle anti-aliasing (Huang et al., 2024).
        let q = if min_screen_sigma > 0.0 && min_screen_sigma.is_finite() {
            q_ray / (1.0 + min_screen_sigma * min_screen_sigma)
        } else {
            q_ray
        };
        if !q.is_finite() || q > 4.5 {
            0.0
        } else {
            self.opacity * exp_f64(-q)
        }
    }
}

/// Zero-alloc `#![no_std]` callback emitter generating 3 orthogonal principal meridian
/// ellipses (`3 * segments` world-space line segments `[Vec3; 2]`) for `DIR-05` wireframe view.
#[cfg(feature = "splat")]
pub fn wireframe_ellipsoid_polylines(
    splat: &GaussianSplat3D,
    k_sigma: f64,
    segments: usize,
    mut emit: impl FnMut([Vec3; 2]),
) {
    if segments < 3 || !k_sigma.is_finite() || k_sigma <= 0.0 {
        return;
    }
    let (tu, tv, tn) = splat.tangent_frame();
    let ax_u = tu * (k_sigma * splat.scale.x);
    let ax_v = tv * (k_sigma * splat.scale.y);
    let ax_w = tn * (k_sigma * splat.scale.z);

    let pairs = [(ax_u, ax_v), (ax_v, ax_w), (ax_w, ax_u)];
    let inv_seg = TAU / (segments as f64);

    for (a, b) in pairs {
        let mut prev = splat.center + a;
        for step in 1..=segments {
            let theta = if step == segments {
                0.0
            } else {
                (step as f64) * inv_seg
            };
            let (s, c) = sin_cos_f64(theta);
            let cur = splat.center + a * c + b * s;
            emit([prev, cur]);
            prev = cur;
        }
    }
}

#[cfg(feature = "splat")]
#[inline]
fn quat_norm_safe(q: [f64; 4]) -> f64 {
    let mut m = 0.0f64;
    for &v in &q {
        let av = abs_f64(v);
        if av > m {
            m = av;
        }
    }
    if m == 0.0 || !m.is_finite() {
        return m;
    }
    let inv = 1.0 / m;
    let s0 = q[0] * inv;
    let s1 = q[1] * inv;
    let s2 = q[2] * inv;
    let s3 = q[3] * inv;
    m * sqrt_f64(s0 * s0 + s1 * s1 + s2 * s2 + s3 * s3)
}

/// Pure-integer Class 0/1A 2D Gaussian splat (`24 B <= 36 B`, ZERO floats, ZERO alloc).
#[cfg(any(feature = "splat_q16", feature = "splat"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct GaussianSplat2DQ16 {
    pub center: Vec2Q16,
    /// Upper-triangle symmetric inverse covariance `[cxx, cxy, cyy]` in `Q16.16`.
    pub inv_cov_q16: [Q16; 3],
    pub luma_u16: u16,
    pub alpha_u16: u16,
}

#[cfg(any(feature = "splat_q16", feature = "splat"))]
impl GaussianSplat2DQ16 {
    /// `4.5` in `Q16.16` (`3 sigma` Mahalanobis cutoff `0.5 * 3^2 = 4.5`).
    pub const Q_CUTOFF_Q16: i32 = (9 * 65_536) / 2;

    /// Validates strictly positive-definite `inv_cov_q16` using pure 64-bit integer arithmetic.
    pub const fn new_checked(
        center: Vec2Q16,
        inv_cov_q16: [Q16; 3],
        luma_u16: u16,
        alpha_u16: u16,
    ) -> Result<Self, VuxError> {
        let cxx = inv_cov_q16[0].0 as i64;
        let cxy = inv_cov_q16[1].0 as i64;
        let cyy = inv_cov_q16[2].0 as i64;
        if cxx <= 0 || cyy <= 0 || cxx * cyy <= cxy * cxy {
            return Err(VuxError::SingularTransform);
        }
        Ok(Self {
            center,
            inv_cov_q16,
            luma_u16,
            alpha_u16,
        })
    }

    /// Evaluates `alpha * exp(-q(px - center))` in pure `i64` / `Q16.16` (zero floats).
    ///
    /// Uses `vux_math::perceptual::exp_neg_q16` (max error `0.917 LSB`) and returns `Q16_ZERO`
    /// whenever `q > 4.5` (`3 sigma` support bound).
    pub fn eval_alpha_q16(&self, px: Vec2Q16) -> Result<Q16, VuxError> {
        let cxx = self.inv_cov_q16[0].0 as i64;
        let cxy = self.inv_cov_q16[1].0 as i64;
        let cyy = self.inv_cov_q16[2].0 as i64;
        if cxx <= 0 || cyy <= 0 || cxx * cyy <= cxy * cxy {
            return Err(VuxError::SingularTransform);
        }

        let dx = (px.x.0 as i64) - (self.center.x.0 as i64);
        let dy = (px.y.0 as i64) - (self.center.y.0 as i64);
        // Guard against i64 overflow on extreme pixel offsets (`|dx| > 4096 px`).
        const MAX_OFFSET_Q16: i64 = 4096 << 16;
        if dx.abs() > MAX_OFFSET_Q16 || dy.abs() > MAX_OFFSET_Q16 {
            return Ok(Q16_ZERO);
        }

        let dx2_q16 = round_rne_shift_i64(dx * dx, 16);
        let dy2_q16 = round_rne_shift_i64(dy * dy, 16);
        let dxy_q16 = round_rne_shift_i64(dx * dy, 16);

        // q_sum_q32 = cxx * dx2_q16 + 2 * cxy * dxy_q16 + cyy * dy2_q16 (<= ~2^54 << i64::MAX).
        let term_x = cxx.checked_mul(dx2_q16).ok_or(VuxError::DomainOverflow)?;
        let term_xy = (2 * cxy).checked_mul(dxy_q16).ok_or(VuxError::DomainOverflow)?;
        let term_y = cyy.checked_mul(dy2_q16).ok_or(VuxError::DomainOverflow)?;
        let q_sum_q32 = term_x
            .checked_add(term_xy)
            .and_then(|v| v.checked_add(term_y))
            .ok_or(VuxError::DomainOverflow)?;

        // Divide by 2 (1/2 factor) and convert Q32 -> Q16 (`shift = 17`).
        let q_q16 = round_rne_shift_i64(q_sum_q32, 17);
        if q_q16 <= 0 {
            let a = (((1i64 << 16) * (self.alpha_u16 as i64)) + 32_767) / 65_535;
            return Ok(Q16(a as i32));
        }
        if q_q16 > Self::Q_CUTOFF_Q16 as i64 {
            return Ok(Q16_ZERO);
        }

        let g_q16 = exp_neg_q16(Q16(q_q16 as i32))?;
        let weighted = ((g_q16.0 as u64) * (self.alpha_u16 as u64) + 32_767) / 65_535;
        Ok(Q16(weighted as i32))
    }

    /// Evaluates ordered 4x4 Bayer dithering against effective splat luminance * alpha (`Q16.16`).
    #[inline]
    pub fn dithered_pixel(&self, px: Vec2Q16, x_px: usize, y_px: usize) -> Result<bool, VuxError> {
        let a_q16 = self.eval_alpha_q16(px)?;
        if a_q16.0 <= 0 {
            return Ok(false);
        }
        let eff_u16 = ((((a_q16.0 as u64) * (self.luma_u16 as u64)) + 32_768) >> 16).min(65_535) as u16;
        Ok(bayer_dither_4x4(eff_u16, x_px as u32, y_px as u32, 1) != 0)
    }
}
