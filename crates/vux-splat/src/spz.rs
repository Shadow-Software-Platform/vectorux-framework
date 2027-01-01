//! Clean-Room Niantic `.spz` Codec (v1–v3 `NGSP` gzip + v4 multi-stream RFC 8878 ZSTD &
//! `SPZ_ADOBE_coordinate_system` 16-frame Wigner D-matrix SH rotation, `VUX-SPEC-14` §3.1.1).
//!
//! 100% original first-party Rust (`#![forbid(unsafe_code)]`, zero third-party dependencies):
//! - Reads `.spz` v1 (`f16` positions), v2 (24-bit fixed-point positions + `xyz` quaternion),
//!   v3 (24-bit fixed-point positions + smallest-3 32-bit quaternion), AND v4 (32-byte plaintext
//!   header + optional skippable `0x184D2A53` extension frame + independent RFC 8878 ZSTD frames).
//! - Explicitly rejects unknown future versions (`version >= 5`) with
//!   `Err(SplatCodecError::SpzUnsupportedVersion(version))`.
//! - Supports all 16 `SPZ_ADOBE_coordinate_system` frames (8 Y-up + 8 Z-up) with exact
//!   Wigner D-matrix real SH rotation (`L = 1, 2, 3`) in `det_f64`.

#![forbid(unsafe_code)]

use vux_bsp::DecodeBudget;
use vux_math::det_f64::{abs_f64, exp_f64, ln_f64, round_ties_even_f64, sqrt_f64};
use vux_math::{GaussianSplat3D, LinearRgb, Vec3, VuxError};

use crate::gzip::{compress_gzip, decompress_gzip};
use crate::zstd_rfc8878::{
    ZSTD_FRAME_MAGIC, ZSTD_SKIPPABLE_MAGIC_BASE, ZSTD_SKIPPABLE_MAGIC_MASK,
    ZSTD_SPZ_EXTENSION_MAGIC, compress_zstd, decompress_zstd_one_frame,
    decompress_zstd_with_skippables, encode_skippable_frame,
};
use crate::{
    CoordSystem, SH_C0, SplatCloud, SplatCodecError, linear_rgb_to_oklch, oklch_to_linear_rgb,
    sh_ac_floats_per_splat, sh_basis_count,
};

const SPZ_MAGIC: u32 = 0x5053_474E; // "NGSP" little-endian
const FLAG_ANTIALIASED: u8 = 0x01;
const FLAG_HAS_COORD_EXT: u8 = 0x02;
const SPZ_COLOR_SCALE: f64 = 0.15;
const SPZ_V4_HEADER_BYTES: usize = 32;

/// All 16 named `SPZ_ADOBE_coordinate_system` frames (8 Y-up + 8 Z-up).
///
/// Letters encode `(Axis 0, Axis 1, Axis 2)` semantic directions:
/// - `L`/`R`: Left (`-X_rub`) / Right (`+X_rub`)
/// - `D`/`U`: Down (`-Y_rub`) / Up (`+Y_rub`)
/// - `F`/`B`: Front (`-Z_rub`) / Back (`+Z_rub`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum SpzCoordinateSystem {
    // 8 Y-up coordinate frames
    Ldb = 0,
    Rdb = 1,
    Lub = 2,
    /// Right-Up-Back (`+X` right, `+Y` up, `+Z` back / `-Z` forward; canonical glTF & VectorUX).
    #[default]
    Rub = 3,
    Ldf = 4,
    /// Right-Down-Front (`+X` right, `+Y` down, `+Z` forward; COLMAP / OpenCV).
    Rdf = 5,
    Luf = 6,
    /// Right-Up-Front (`+X` right, `+Y` up, `+Z` forward; Unity).
    Ruf = 7,
    // 8 Z-up coordinate frames
    Lbd = 8,
    Rbd = 9,
    Lbu = 10,
    Rbu = 11,
    Lfd = 12,
    Rfd = 13,
    Lfu = 14,
    /// Right-Front-Up (`+X` right, `+Y` forward, `+Z` up; Blender / Unreal Z-up).
    Rfu = 15,
}

impl SpzCoordinateSystem {
    /// All 16 supported coordinate frames in canonical ID order `0..=15`.
    pub const ALL: [Self; 16] = [
        Self::Ldb,
        Self::Rdb,
        Self::Lub,
        Self::Rub,
        Self::Ldf,
        Self::Rdf,
        Self::Luf,
        Self::Ruf,
        Self::Lbd,
        Self::Rbd,
        Self::Lbu,
        Self::Rbu,
        Self::Lfd,
        Self::Rfd,
        Self::Lfu,
        Self::Rfu,
    ];

    /// Converts numeric ID (`0..=15`) into a [`SpzCoordinateSystem`].
    pub const fn from_id(id: u8) -> Option<Self> {
        match id {
            0 => Some(Self::Ldb),
            1 => Some(Self::Rdb),
            2 => Some(Self::Lub),
            3 => Some(Self::Rub),
            4 => Some(Self::Ldf),
            5 => Some(Self::Rdf),
            6 => Some(Self::Luf),
            7 => Some(Self::Ruf),
            8 => Some(Self::Lbd),
            9 => Some(Self::Rbd),
            10 => Some(Self::Lbu),
            11 => Some(Self::Rbu),
            12 => Some(Self::Lfd),
            13 => Some(Self::Rfd),
            14 => Some(Self::Lfu),
            15 => Some(Self::Rfu),
            _ => None,
        }
    }

    /// Canonical 3-character ASCII code (e.g., `"RUB"`, `"RDF"`, `"RFU"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ldb => "LDB",
            Self::Rdb => "RDB",
            Self::Lub => "LUB",
            Self::Rub => "RUB",
            Self::Ldf => "LDF",
            Self::Rdf => "RDF",
            Self::Luf => "LUF",
            Self::Ruf => "RUF",
            Self::Lbd => "LBD",
            Self::Rbd => "RBD",
            Self::Lbu => "LBU",
            Self::Rbu => "RBU",
            Self::Lfd => "LFD",
            Self::Rfd => "RFD",
            Self::Lfu => "LFU",
            Self::Rfu => "RFU",
        }
    }

    /// Parses canonical case-insensitive 3-character coordinate system name.
    pub fn from_name(name: &str) -> Option<Self> {
        let trimmed = name.trim();
        Self::ALL
            .iter()
            .find(|&&c| trimmed.eq_ignore_ascii_case(c.as_str()))
            .copied()
    }

    /// Returns the exact orthogonal `3x3` signed permutation matrix `M` mapping vectors in `self`
    /// into canonical VectorUX `RUB` (`p_rub = M * p_self`).
    pub const fn to_rub_matrix(self) -> [[f64; 3]; 3] {
        match self {
            // Y-up frames: p_rub = (sx * x, sy * y, sz * z)
            Self::Ldb => [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
            Self::Rdb => [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
            Self::Lub => [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            Self::Rub => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            Self::Ldf => [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
            Self::Rdf => [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
            Self::Luf => [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]],
            Self::Ruf => [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]],
            // Z-up frames: X is L/R, Y is B(+Z_rub)/F(-Z_rub), Z is D(-Y_rub)/U(+Y_rub)
            Self::Lbd => [[-1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
            Self::Rbd => [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
            Self::Lbu => [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
            Self::Rbu => [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
            Self::Lfd => [[-1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]],
            Self::Rfd => [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]],
            Self::Lfu => [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
            Self::Rfu => [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
        }
    }

    /// Returns the inverse orthogonal matrix `M^T` mapping canonical `RUB` into `self`.
    pub const fn from_rub_matrix(self) -> [[f64; 3]; 3] {
        transpose3(self.to_rub_matrix())
    }
}

#[inline]
const fn transpose3(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    [
        [m[0][0], m[1][0], m[2][0]],
        [m[0][1], m[1][1], m[2][1]],
        [m[0][2], m[1][2], m[2][2]],
    ]
}

#[inline]
fn mat3_mul_vec3(m: &[[f64; 3]; 3], v: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
        m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
        m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
    )
}

#[inline]
fn mat3_mul(a: &[[f64; 3]; 3], b: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut c = [[0.0f64; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            c[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    c
}

#[inline]
fn mat3_det(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// Converts a unit quaternion `[w, x, y, z]` to a `3x3` rotation matrix in `det_f64`.
pub fn quat_to_rot_matrix(q: [f64; 4]) -> [[f64; 3]; 3] {
    let n = sqrt_f64(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]);
    let (w, x, y, z) = if n > 1e-15 && n.is_finite() {
        let inv = 1.0 / n;
        (q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv)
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
    [
        [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
        [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
        [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
    ]
}

/// Converts a proper `SO(3)` rotation matrix to a unit quaternion `[w, x, y, z]` (`w >= 0`)
/// using Shepperd's numerically stable branch selection in `det_f64`.
pub fn rot_matrix_to_quat(r: &[[f64; 3]; 3]) -> [f64; 4] {
    let trace = r[0][0] + r[1][1] + r[2][2];
    let mut q = if trace > 0.0 {
        let s = 2.0 * sqrt_f64((trace + 1.0).max(0.0));
        [
            0.25 * s,
            (r[2][1] - r[1][2]) / s,
            (r[0][2] - r[2][0]) / s,
            (r[1][0] - r[0][1]) / s,
        ]
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = 2.0 * sqrt_f64((1.0 + r[0][0] - r[1][1] - r[2][2]).max(0.0));
        [
            (r[2][1] - r[1][2]) / s,
            0.25 * s,
            (r[0][1] + r[1][0]) / s,
            (r[0][2] + r[2][0]) / s,
        ]
    } else if r[1][1] > r[2][2] {
        let s = 2.0 * sqrt_f64((1.0 + r[1][1] - r[0][0] - r[2][2]).max(0.0));
        [
            (r[0][2] - r[2][0]) / s,
            (r[0][1] + r[1][0]) / s,
            0.25 * s,
            (r[1][2] + r[2][1]) / s,
        ]
    } else {
        let s = 2.0 * sqrt_f64((1.0 + r[2][2] - r[0][0] - r[1][1]).max(0.0));
        [
            (r[1][0] - r[0][1]) / s,
            (r[0][2] + r[2][0]) / s,
            (r[1][2] + r[2][1]) / s,
            0.25 * s,
        ]
    };
    let n = sqrt_f64(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]);
    if n > 1e-15 && n.is_finite() {
        let inv = if q[0] < 0.0 { -1.0 / n } else { 1.0 / n };
        for v in &mut q {
            *v *= inv;
        }
        q
    } else {
        [1.0, 0.0, 0.0, 0.0]
    }
}

/// Transforms a unit quaternion `q_src` by an orthogonal coordinate-change matrix `M` (`det = ±1`),
/// preserving the exact 3D Gaussian covariance `M R(q_src) S^2 R(q_src)^T M^T`.
fn transform_quat_by_ortho(q_src: [f64; 4], m: &[[f64; 3]; 3]) -> [f64; 4] {
    let r_src = quat_to_rot_matrix(q_src);
    let mut r_dst = mat3_mul(m, &r_src);
    if mat3_det(&r_dst) < 0.0 {
        // Flip third column to restore SO(3) while leaving R S^2 R^T invariant.
        r_dst[0][2] = -r_dst[0][2];
        r_dst[1][2] = -r_dst[1][2];
        r_dst[2][2] = -r_dst[2][2];
    }
    rot_matrix_to_quat(&r_dst)
}

// =========================================================================
// EXACT WIGNER D-MATRIX REAL SH ROTATION (`L = 1, 2, 3`, `det_f64`)
// =========================================================================

/// Evaluates VectorUX/3DGS canonical real SH basis functions `Y_1^m(d)` (`m = -1, 0, +1`).
pub fn eval_sh_basis_l1(d: Vec3) -> [f64; 3] {
    const C1: f64 = 0.488_602_511_902_919_9;
    [-C1 * d.y, C1 * d.z, -C1 * d.x]
}

/// Evaluates VectorUX/3DGS canonical real SH basis functions `Y_2^m(d)` (`m = -2..=+2`).
pub fn eval_sh_basis_l2(d: Vec3) -> [f64; 5] {
    const C2: [f64; 5] = [
        1.092_548_430_592_079_2,
        -1.092_548_430_592_079_2,
        0.315_391_565_252_520_05,
        -1.092_548_430_592_079_2,
        0.546_274_215_296_039_6,
    ];
    let (x, y, z) = (d.x, d.y, d.z);
    let xx = x * x;
    let yy = y * y;
    let zz = z * z;
    [
        C2[0] * x * y,
        C2[1] * y * z,
        C2[2] * (2.0 * zz - xx - yy),
        C2[3] * x * z,
        C2[4] * (xx - yy),
    ]
}

/// Evaluates VectorUX/3DGS canonical real SH basis functions `Y_3^m(d)` (`m = -3..=+3`).
pub fn eval_sh_basis_l3(d: Vec3) -> [f64; 7] {
    const C3: [f64; 7] = [
        -0.590_043_589_926_643_5,
        2.890_611_442_640_554,
        -0.457_045_799_464_465_8,
        0.373_176_332_590_115_4,
        -0.457_045_799_464_465_8,
        1.445_305_721_320_277,
        -0.590_043_589_926_643_5,
    ];
    let (x, y, z) = (d.x, d.y, d.z);
    let xx = x * x;
    let yy = y * y;
    let zz = z * z;
    [
        C3[0] * y * (3.0 * xx - yy),
        C3[1] * x * y * z,
        C3[2] * y * (4.0 * zz - xx - yy),
        C3[3] * z * (2.0 * zz - 3.0 * xx - 3.0 * yy),
        C3[4] * x * (4.0 * zz - xx - yy),
        C3[5] * z * (xx - yy),
        C3[6] * x * (xx - 3.0 * yy),
    ]
}

/// Exact orthogonal Wigner D-matrices `D_1` (`3x3`), `D_2` (`5x5`), and `D_3` (`7x7`)
/// satisfying `(D_l c)^T Y_l(R d) == c^T Y_l(d)` and `D_l^T D_l == I` in `det_f64`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WignerShTransform {
    pub d1: [[f64; 3]; 3],
    pub d2: [[f64; 5]; 5],
    pub d3: [[f64; 7]; 7],
}

impl WignerShTransform {
    /// Computes exact Wigner D-matrices (`L = 1, 2, 3`) for any orthogonal `3x3` matrix `rot`.
    pub fn from_ortho_matrix(rot: &[[f64; 3]; 3]) -> Result<Self, VuxError> {
        // L = 1: exact orthogonal frame vectors
        let dirs1 = [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        let mut a1 = [[0.0f64; 3]; 3];
        let mut b1 = [[0.0f64; 3]; 3];
        for (k, &u) in dirs1.iter().enumerate() {
            let y_u = eval_sh_basis_l1(u);
            let y_ru = eval_sh_basis_l1(mat3_mul_vec3(rot, u));
            for r in 0..3 {
                a1[r][k] = y_u[r];
                b1[r][k] = y_ru[r];
            }
        }
        let d1 = solve_matrix_right::<3>(&b1, &a1)?;

        // L = 2: 5 well-conditioned directions cleanly separating all 5 quadratic harmonics
        let inv_s2 = 1.0 / sqrt_f64(2.0);
        let dirs2 = [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(inv_s2, inv_s2, 0.0),
            Vec3::new(0.0, inv_s2, inv_s2),
            Vec3::new(inv_s2, 0.0, inv_s2),
        ];
        let mut a2 = [[0.0f64; 5]; 5];
        let mut b2 = [[0.0f64; 5]; 5];
        for (k, &u) in dirs2.iter().enumerate() {
            let y_u = eval_sh_basis_l2(u);
            let y_ru = eval_sh_basis_l2(mat3_mul_vec3(rot, u));
            for r in 0..5 {
                a2[r][k] = y_u[r];
                b2[r][k] = y_ru[r];
            }
        }
        let d2 = solve_matrix_right::<5>(&b2, &a2)?;

        // L = 3: 7 hemisphere golden-angle directions (no antipodal or axial symmetry degeneracies)
        let mut dirs3 = [Vec3::ZERO; 7];
        let golden_angle = 2.399_963_229_728_653_f64;
        for (k, slot) in dirs3.iter_mut().enumerate() {
            let z = ((k as f64) + 0.35) / 7.2;
            let r = sqrt_f64((1.0 - z * z).max(0.0));
            let theta = (k as f64) * golden_angle + 0.17;
            let (st, ct) = vux_math::det_f64::sin_cos_f64(theta);
            *slot = Vec3::new(r * ct, r * st, z);
        }
        let mut a3 = [[0.0f64; 7]; 7];
        let mut b3 = [[0.0f64; 7]; 7];
        for (k, &u) in dirs3.iter().enumerate() {
            let y_u = eval_sh_basis_l3(u);
            let y_ru = eval_sh_basis_l3(mat3_mul_vec3(rot, u));
            for r in 0..7 {
                a3[r][k] = y_u[r];
                b3[r][k] = y_ru[r];
            }
        }
        let d3 = solve_matrix_right::<7>(&b3, &a3)?;

        Ok(Self { d1, d2, d3 })
    }

    /// Rotates a single splat's interleaved RGB AC SH coefficients (`len == 3 * sh_basis_count(deg)`)
    /// in place.
    pub fn apply_to_splat_ac(&self, ac: &mut [f64], sh_degree: u8) {
        if sh_degree == 0 {
            return;
        }
        if sh_degree >= 1 && ac.len() >= 9 {
            for ch in 0..3 {
                let src = [ac[ch], ac[3 + ch], ac[6 + ch]];
                for r in 0..3 {
                    ac[r * 3 + ch] =
                        self.d1[r][0] * src[0] + self.d1[r][1] * src[1] + self.d1[r][2] * src[2];
                }
            }
        }
        if sh_degree >= 2 && ac.len() >= 24 {
            for ch in 0..3 {
                let mut src = [0.0f64; 5];
                for (k, slot) in src.iter_mut().enumerate() {
                    *slot = ac[(3 + k) * 3 + ch];
                }
                for r in 0..5 {
                    let mut sum = 0.0;
                    for (k, &sv) in src.iter().enumerate() {
                        sum += self.d2[r][k] * sv;
                    }
                    ac[(3 + r) * 3 + ch] = sum;
                }
            }
        }
        if sh_degree >= 3 && ac.len() >= 45 {
            for ch in 0..3 {
                let mut src = [0.0f64; 7];
                for (k, slot) in src.iter_mut().enumerate() {
                    *slot = ac[(8 + k) * 3 + ch];
                }
                for r in 0..7 {
                    let mut sum = 0.0;
                    for (k, &sv) in src.iter().enumerate() {
                        sum += self.d3[r][k] * sv;
                    }
                    ac[(8 + r) * 3 + ch] = sum;
                }
            }
        }
    }
}

/// Solves `D * A = B` for `N x N` matrix `D` (`A^T * D^T = B^T`) via partial-pivoting Gaussian
/// elimination in `det_f64`.
fn solve_matrix_right<const N: usize>(
    b: &[[f64; N]; N],
    a: &[[f64; N]; N],
) -> Result<[[f64; N]; N], VuxError> {
    // Build augmented [A^T | B^T]
    let mut lhs = [[0.0f64; N]; N];
    let mut rhs = [[0.0f64; N]; N];
    for i in 0..N {
        for j in 0..N {
            lhs[i][j] = a[j][i];
            rhs[i][j] = b[j][i];
        }
    }

    for col in 0..N {
        let mut piv = col;
        let mut max_val = abs_f64(lhs[col][col]);
        for (r, row) in lhs.iter().enumerate().skip(col + 1) {
            let v = abs_f64(row[col]);
            if v > max_val {
                max_val = v;
                piv = r;
            }
        }
        if !max_val.is_finite() || max_val < 1.0e-12 {
            return Err(VuxError::SingularTransform);
        }
        if piv != col {
            lhs.swap(col, piv);
            rhs.swap(col, piv);
        }
        let inv_piv = 1.0 / lhs[col][col];
        for cell in lhs[col].iter_mut().skip(col) {
            *cell *= inv_piv;
        }
        for cell in &mut rhs[col] {
            *cell *= inv_piv;
        }
        let piv_lhs = lhs[col];
        let piv_rhs = rhs[col];
        for r in 0..N {
            if r == col {
                continue;
            }
            let factor = lhs[r][col];
            if factor == 0.0 {
                continue;
            }
            for (dst, &src) in lhs[r].iter_mut().zip(piv_lhs.iter()).skip(col) {
                *dst -= factor * src;
            }
            for (dst, &src) in rhs[r].iter_mut().zip(piv_rhs.iter()) {
                *dst -= factor * src;
            }
        }
    }

    // D = (D^T)^T = rhs^T
    let mut d = [[0.0f64; N]; N];
    for i in 0..N {
        for j in 0..N {
            d[i][j] = rhs[j][i];
        }
    }
    Ok(d)
}

/// Rotates interleaved RGB AC spherical harmonic coefficients (`sh_degree in 0..=3`) for one or
/// more splats in place using exact Wigner D-matrices derived from orthogonal `3x3` matrix `rot`.
pub fn rotate_sh_ac_f64(
    sh_ac: &mut [f64],
    sh_degree: u8,
    rot: &[[f64; 3]; 3],
) -> Result<(), VuxError> {
    if sh_degree > 3 {
        return Err(VuxError::InvalidDimension);
    }
    let per_splat = sh_ac_floats_per_splat(sh_degree);
    if per_splat == 0 {
        return Ok(());
    }
    if !sh_ac.len().is_multiple_of(per_splat) {
        return Err(VuxError::InvalidDimension);
    }
    let wigner = WignerShTransform::from_ortho_matrix(rot)?;
    for chunk in sh_ac.chunks_exact_mut(per_splat) {
        wigner.apply_to_splat_ac(chunk, sh_degree);
    }
    Ok(())
}

// =========================================================================
// SPZ PARSER (v1-v3 GZIP + v4 MULTI-STREAM ZSTD) & v2/v4 WRITERS
// =========================================================================

fn parse_coord_ext_payload(payload: &[u8]) -> Option<SpzCoordinateSystem> {
    let text = core::str::from_utf8(payload).ok()?;
    for token in text.split([';', '\n', ',', '&']) {
        let t = token.trim();
        if let Some(rest) = t.strip_prefix("SPZ_ADOBE_coordinate_system=") {
            return SpzCoordinateSystem::from_name(rest);
        }
    }
    None
}

/// Parses a `.spz` Gaussian splat stream (v1–v3 gzip OR v4 multi-stream RFC 8878 ZSTD with
/// optional `0x184D2A53` `SPZ_ADOBE_coordinate_system` extension frame), converting all non-`RUB`
/// coordinate frames losslessly into canonical VectorUX `CoordSystem::Rub` via exact Wigner
/// D-matrix SH rotation.
pub fn parse_spz(bytes: &[u8], budget: DecodeBudget) -> Result<SplatCloud, SplatCodecError> {
    if bytes.len() < 4 {
        return Err(SplatCodecError::Vux(VuxError::InvalidFormat));
    }

    let first_magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);

    // Case A: Top-level ZSTD frame or skippable frame wrapping an NGSP stream.
    if first_magic == ZSTD_FRAME_MAGIC
        || (first_magic & ZSTD_SKIPPABLE_MAGIC_MASK) == ZSTD_SKIPPABLE_MAGIC_BASE
    {
        let (decompressed, skips) =
            decompress_zstd_with_skippables(bytes, budget.max_alloc_bytes)?;
        let mut ext_coord: Option<SpzCoordinateSystem> = None;
        for sf in &skips {
            if sf.magic == ZSTD_SPZ_EXTENSION_MAGIC
                && let Some(c) = parse_coord_ext_payload(&sf.payload)
            {
                ext_coord = Some(c);
            }
        }
        let mut cloud = parse_spz_unwrapped(&decompressed, budget, ext_coord)?;
        cloud.coordinate_system = CoordSystem::Rub;
        return Ok(cloud);
    }

    // Case B: Gzip-wrapped NGSP v1-v3 (or future version).
    if bytes[0] == 0x1F && bytes[1] == 0x8B {
        let raw = decompress_gzip(bytes, budget.max_alloc_bytes)?;
        return parse_spz_unwrapped(&raw, budget, None);
    }

    // Case C: Plaintext NGSP (either v4 multi-stream ZSTD or raw uncompressed v1-v3).
    if first_magic == SPZ_MAGIC {
        return parse_spz_unwrapped(bytes, budget, None);
    }

    Err(SplatCodecError::Vux(VuxError::InvalidFormat))
}

fn parse_spz_unwrapped(
    raw: &[u8],
    budget: DecodeBudget,
    ext_coord_override: Option<SpzCoordinateSystem>,
) -> Result<SplatCloud, SplatCodecError> {
    if raw.len() < 16 {
        return Err(SplatCodecError::Vux(VuxError::InvalidFormat));
    }

    let magic = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    if magic != SPZ_MAGIC {
        return Err(SplatCodecError::Vux(VuxError::InvalidFormat));
    }

    let version = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]);
    if version == 0 {
        return Err(SplatCodecError::Vux(VuxError::InvalidFormat));
    }
    if version == 4 {
        return parse_spz_v4_multistream(raw, budget, ext_coord_override);
    }
    if version >= 5 {
        return Err(SplatCodecError::SpzUnsupportedVersion(version));
    }

    let num_points = u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize;
    let sh_degree = raw[12];
    let fractional_bits = raw[13];
    let flags = raw[14];
    let reserved = raw[15];

    if sh_degree > 3 || fractional_bits > 24 || reserved != 0 {
        return Err(SplatCodecError::Vux(VuxError::CorruptStream));
    }
    if (flags & !FLAG_ANTIALIASED) != 0 {
        return Err(SplatCodecError::Vux(VuxError::UnsupportedFlags(
            flags as u16,
        )));
    }

    enforce_point_budget(num_points, sh_degree, budget)?;

    let sh_dim = sh_basis_count(sh_degree);
    let pos_bytes = if version == 1 {
        num_points.checked_mul(6)
    } else {
        num_points.checked_mul(9)
    }
    .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;
    let alpha_bytes = num_points;
    let color_bytes = num_points
        .checked_mul(3)
        .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;
    let scale_bytes = color_bytes;
    let rot_bytes = if version <= 2 {
        num_points.checked_mul(3)
    } else {
        num_points.checked_mul(4)
    }
    .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;
    let sh_bytes = num_points
        .checked_mul(3 * sh_dim)
        .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;

    let expected_len = 16usize
        .checked_add(pos_bytes)
        .and_then(|v| v.checked_add(alpha_bytes))
        .and_then(|v| v.checked_add(color_bytes))
        .and_then(|v| v.checked_add(scale_bytes))
        .and_then(|v| v.checked_add(rot_bytes))
        .and_then(|v| v.checked_add(sh_bytes))
        .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;

    if raw.len() != expected_len {
        return Err(SplatCodecError::Vux(VuxError::CorruptStream));
    }

    let mut off = 16usize;
    let pos_slice = &raw[off..off + pos_bytes];
    off += pos_bytes;
    let alpha_slice = &raw[off..off + alpha_bytes];
    off += alpha_bytes;
    let color_slice = &raw[off..off + color_bytes];
    off += color_bytes;
    let scale_slice = &raw[off..off + scale_bytes];
    off += scale_bytes;
    let rot_slice = &raw[off..off + rot_bytes];
    off += rot_bytes;
    let sh_slice = &raw[off..off + sh_bytes];

    decode_spz_streams(
        version,
        num_points,
        sh_degree,
        fractional_bits,
        ext_coord_override.unwrap_or(SpzCoordinateSystem::Rub),
        pos_slice,
        alpha_slice,
        color_slice,
        scale_slice,
        rot_slice,
        sh_slice,
    )
}

fn parse_spz_v4_multistream(
    raw: &[u8],
    budget: DecodeBudget,
    ext_coord_override: Option<SpzCoordinateSystem>,
) -> Result<SplatCloud, SplatCodecError> {
    if raw.len() < SPZ_V4_HEADER_BYTES {
        return Err(SplatCodecError::Vux(VuxError::CorruptStream));
    }
    let num_points = u32::from_le_bytes([raw[8], raw[9], raw[10], raw[11]]) as usize;
    let sh_degree = raw[12];
    let fractional_bits = raw[13];
    let flags = raw[14];
    let coord_id = raw[15];
    let stream_count = raw[16];

    if sh_degree > 3 || fractional_bits > 24 {
        return Err(SplatCodecError::Vux(VuxError::CorruptStream));
    }
    if (flags & !(FLAG_ANTIALIASED | FLAG_HAS_COORD_EXT)) != 0 {
        return Err(SplatCodecError::Vux(VuxError::UnsupportedFlags(
            flags as u16,
        )));
    }
    let header_coord = SpzCoordinateSystem::from_id(coord_id)
        .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;
    let expected_streams: u8 = if sh_degree == 0 { 5 } else { 6 };
    if stream_count != expected_streams {
        return Err(SplatCodecError::Vux(VuxError::CorruptStream));
    }
    if raw[17..20] != [0, 0, 0] || raw[24..32] != [0u8; 8] {
        return Err(SplatCodecError::Vux(VuxError::CorruptStream));
    }

    enforce_point_budget(num_points, sh_degree, budget)?;

    let mut off = SPZ_V4_HEADER_BYTES;
    let mut coord = ext_coord_override.unwrap_or(header_coord);

    // Decode independent ZSTD frames (automatically capturing any leading 0x184D2A53 skippable
    // extension frames carrying SPZ_ADOBE_coordinate_system metadata).
    let mut remaining_alloc = budget.max_alloc_bytes;
    let mut decoded_streams: Vec<Vec<u8>> = Vec::with_capacity(expected_streams as usize);

    for _ in 0..expected_streams {
        let frame = decompress_zstd_one_frame(&raw[off..], remaining_alloc)?;
        for sf in &frame.skippable_frames {
            if sf.magic == ZSTD_SPZ_EXTENSION_MAGIC
                && let Some(c) = parse_coord_ext_payload(&sf.payload)
            {
                coord = c;
            }
        }
        remaining_alloc = remaining_alloc.saturating_sub(frame.data.len());
        off += frame.bytes_consumed;
        decoded_streams.push(frame.data);
    }

    // Consume any trailing skippable extension frames cleanly
    while off < raw.len() {
        if off + 8 > raw.len() {
            return Err(SplatCodecError::Vux(VuxError::CorruptStream));
        }
        let magic = u32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]]);
        if (magic & ZSTD_SKIPPABLE_MAGIC_MASK) != ZSTD_SKIPPABLE_MAGIC_BASE {
            return Err(SplatCodecError::Vux(VuxError::CorruptStream));
        }
        let plen = u32::from_le_bytes([raw[off + 4], raw[off + 5], raw[off + 6], raw[off + 7]])
            as usize;
        let end = off
            .checked_add(8)
            .and_then(|v| v.checked_add(plen))
            .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;
        if end > raw.len() {
            return Err(SplatCodecError::Vux(VuxError::CorruptStream));
        }
        if magic == ZSTD_SPZ_EXTENSION_MAGIC
            && let Some(c) = parse_coord_ext_payload(&raw[off + 8..end])
        {
            coord = c;
        }
        off = end;
    }

    let sh_dim = sh_basis_count(sh_degree);
    let pos_bytes = num_points
        .checked_mul(9)
        .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;
    let alpha_bytes = num_points;
    let color_bytes = num_points
        .checked_mul(3)
        .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;
    let scale_bytes = color_bytes;
    let rot_bytes = num_points
        .checked_mul(4)
        .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;
    let sh_bytes = num_points
        .checked_mul(3 * sh_dim)
        .ok_or(SplatCodecError::Vux(VuxError::CorruptStream))?;

    if decoded_streams[0].len() != pos_bytes
        || decoded_streams[1].len() != alpha_bytes
        || decoded_streams[2].len() != color_bytes
        || decoded_streams[3].len() != scale_bytes
        || decoded_streams[4].len() != rot_bytes
    {
        return Err(SplatCodecError::Vux(VuxError::CorruptStream));
    }
    let sh_slice: &[u8] = if sh_degree > 0 {
        if decoded_streams[5].len() != sh_bytes {
            return Err(SplatCodecError::Vux(VuxError::CorruptStream));
        }
        &decoded_streams[5]
    } else {
        &[]
    };

    decode_spz_streams(
        4,
        num_points,
        sh_degree,
        fractional_bits,
        coord,
        &decoded_streams[0],
        &decoded_streams[1],
        &decoded_streams[2],
        &decoded_streams[3],
        &decoded_streams[4],
        sh_slice,
    )
}

fn enforce_point_budget(
    num_points: usize,
    sh_degree: u8,
    budget: DecodeBudget,
) -> Result<(), SplatCodecError> {
    if num_points > budget.max_records {
        return Err(SplatCodecError::Vux(VuxError::ResourceLimitExceeded {
            limit: budget.max_records,
            requested: num_points,
        }));
    }
    let ac_floats = sh_ac_floats_per_splat(sh_degree);
    let est_alloc = num_points
        .checked_mul(
            core::mem::size_of::<GaussianSplat3D>() + ac_floats * core::mem::size_of::<f64>(),
        )
        .ok_or(SplatCodecError::Vux(VuxError::ResourceLimitExceeded {
            limit: budget.max_alloc_bytes,
            requested: usize::MAX,
        }))?;
    if est_alloc > budget.max_alloc_bytes {
        return Err(SplatCodecError::Vux(VuxError::ResourceLimitExceeded {
            limit: budget.max_alloc_bytes,
            requested: est_alloc,
        }));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn decode_spz_streams(
    version: u32,
    num_points: usize,
    sh_degree: u8,
    fractional_bits: u8,
    coord: SpzCoordinateSystem,
    pos_slice: &[u8],
    alpha_slice: &[u8],
    color_slice: &[u8],
    scale_slice: &[u8],
    rot_slice: &[u8],
    sh_slice: &[u8],
) -> Result<SplatCloud, SplatCodecError> {
    let ac_floats = sh_ac_floats_per_splat(sh_degree);
    let fixed_scale = 1.0 / ((1u64 << fractional_bits) as f64);
    let need_transform = coord != SpzCoordinateSystem::Rub;
    let to_rub = coord.to_rub_matrix();
    let wigner = if need_transform && sh_degree > 0 {
        Some(WignerShTransform::from_ortho_matrix(&to_rub)?)
    } else {
        None
    };

    let mut splats = Vec::with_capacity(num_points);
    let mut sh_coeffs = Vec::with_capacity(num_points * ac_floats);

    for i in 0..num_points {
        let mut center = if version == 1 {
            let p = &pos_slice[i * 6..(i + 1) * 6];
            Vec3::new(
                f16_to_f64(u16::from_le_bytes([p[0], p[1]])),
                f16_to_f64(u16::from_le_bytes([p[2], p[3]])),
                f16_to_f64(u16::from_le_bytes([p[4], p[5]])),
            )
            .require_finite()?
        } else {
            let p = &pos_slice[i * 9..(i + 1) * 9];
            Vec3::new(
                decode_i24_le(&p[0..3]) as f64 * fixed_scale,
                decode_i24_le(&p[3..6]) as f64 * fixed_scale,
                decode_i24_le(&p[6..9]) as f64 * fixed_scale,
            )
            .require_finite()?
        };

        let opacity = (alpha_slice[i] as f64 / 255.0).clamp(0.0, 1.0);

        let c_off = i * 3;
        let dc_r = ((color_slice[c_off] as f64 / 255.0) - 0.5) / SPZ_COLOR_SCALE;
        let dc_g = ((color_slice[c_off + 1] as f64 / 255.0) - 0.5) / SPZ_COLOR_SCALE;
        let dc_b = ((color_slice[c_off + 2] as f64 / 255.0) - 0.5) / SPZ_COLOR_SCALE;
        let rgb = LinearRgb::new(
            (0.5 + SH_C0 * dc_r).clamp(0.0, 1.0),
            (0.5 + SH_C0 * dc_g).clamp(0.0, 1.0),
            (0.5 + SH_C0 * dc_b).clamp(0.0, 1.0),
        );
        let color = linear_rgb_to_oklch(rgb, 1.0)?;

        let sx = exp_f64((scale_slice[c_off] as f64) / 16.0 - 10.0);
        let sy = exp_f64((scale_slice[c_off + 1] as f64) / 16.0 - 10.0);
        let sz = exp_f64((scale_slice[c_off + 2] as f64) / 16.0 - 10.0);
        let scale = Vec3::new(sx, sy, sz);

        let mut rot_quat = if version <= 2 {
            let r = &rot_slice[c_off..c_off + 3];
            let qx = (r[0] as f64) / 127.5 - 1.0;
            let qy = (r[1] as f64) / 127.5 - 1.0;
            let qz = (r[2] as f64) / 127.5 - 1.0;
            let qw = sqrt_f64((1.0 - (qx * qx + qy * qy + qz * qz)).max(0.0));
            [qw, qx, qy, qz]
        } else {
            let r = &rot_slice[i * 4..(i + 1) * 4];
            let packed = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
            unpack_quat_v3(packed)
        };

        if need_transform {
            center = mat3_mul_vec3(&to_rub, center);
            rot_quat = transform_quat_by_ortho(rot_quat, &to_rub);
        }

        let sh_start = sh_coeffs.len();
        let splat = GaussianSplat3D::new_normalized(
            center,
            scale,
            rot_quat,
            opacity,
            color,
            sh_start as u32,
            sh_degree,
            0,
        )?;
        splats.push(splat);

        let sh_base = i * ac_floats;
        for j in 0..ac_floats {
            let v = (sh_slice[sh_base + j] as f64 - 128.0) / 128.0;
            sh_coeffs.push(v);
        }
        if let Some(w) = &wigner {
            w.apply_to_splat_ac(&mut sh_coeffs[sh_start..sh_start + ac_floats], sh_degree);
        }
    }

    let cloud = SplatCloud::new(splats, sh_coeffs, sh_degree, CoordSystem::Rub)?;
    Ok(cloud)
}

/// Serializes a `SplatCloud` into gzip-compressed `.spz` v2 (`NGSP`, 24-bit fixed positions).
pub fn write_spz_v2(cloud: &SplatCloud, fractional_bits: u8) -> Result<Vec<u8>, VuxError> {
    if cloud.sh_degree > 3 || fractional_bits > 24 {
        return Err(VuxError::InvalidDimension);
    }
    let n = cloud.splats.len();
    let n_u32 = u32::try_from(n).map_err(|_| VuxError::ResourceLimitExceeded {
        limit: u32::MAX as usize,
        requested: n,
    })?;
    let sh_dim = sh_basis_count(cloud.sh_degree);
    let ac_floats = sh_ac_floats_per_splat(cloud.sh_degree);
    if cloud.sh_coeffs.len() != n * ac_floats {
        return Err(VuxError::InvalidDimension);
    }

    let pos_bytes = n * 9;
    let alpha_bytes = n;
    let color_bytes = n * 3;
    let scale_bytes = n * 3;
    let rot_bytes = n * 3;
    let sh_bytes = n * ac_floats;
    let total_raw = 16 + pos_bytes + alpha_bytes + color_bytes + scale_bytes + rot_bytes + sh_bytes;

    let mut raw = vec![0u8; total_raw];
    raw[0..4].copy_from_slice(&SPZ_MAGIC.to_le_bytes());
    raw[4..8].copy_from_slice(&2u32.to_le_bytes());
    raw[8..12].copy_from_slice(&n_u32.to_le_bytes());
    raw[12] = cloud.sh_degree;
    raw[13] = fractional_bits;
    raw[14] = 0; // flags
    raw[15] = 0; // reserved

    let pos_off = 16usize;
    let alpha_off = pos_off + pos_bytes;
    let color_off = alpha_off + alpha_bytes;
    let scale_off = color_off + color_bytes;
    let rot_off = scale_off + scale_bytes;
    let sh_off = rot_off + rot_bytes;

    let fixed_mult = (1u64 << fractional_bits) as f64;

    for (i, s) in cloud.splats.iter().enumerate() {
        s.center.require_finite()?;
        s.scale.require_finite()?;
        if s.scale.x <= 0.0 || s.scale.y <= 0.0 || s.scale.z <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        if !s.opacity.is_finite() || !(0.0..=1.0).contains(&s.opacity) {
            return Err(VuxError::InvalidDimension);
        }

        // Positions (24-bit signed LE)
        let coords = [s.center.x, s.center.y, s.center.z];
        for (j, &c) in coords.iter().enumerate() {
            let scaled = round_ties_even_f64(c * fixed_mult);
            if !(-8_388_608.0..=8_388_607.0).contains(&scaled) {
                return Err(VuxError::DomainOverflow);
            }
            let q = scaled as i32;
            let dst = pos_off + i * 9 + j * 3;
            encode_i24_le(q, &mut raw[dst..dst + 3]);
        }

        // Alpha
        raw[alpha_off + i] = round_ties_even_f64((s.opacity * 255.0).clamp(0.0, 255.0)) as u8;

        // DC color
        let rgb = oklch_to_linear_rgb(s.color)?;
        let dc = [
            (rgb.r - 0.5) / SH_C0,
            (rgb.g - 0.5) / SH_C0,
            (rgb.b - 0.5) / SH_C0,
        ];
        for (j, &d) in dc.iter().enumerate() {
            let v = ((0.5 + SPZ_COLOR_SCALE * d) * 255.0).clamp(0.0, 255.0);
            raw[color_off + i * 3 + j] = round_ties_even_f64(v) as u8;
        }

        // Log scales
        let scales = [s.scale.x, s.scale.y, s.scale.z];
        for (j, &sc) in scales.iter().enumerate() {
            let enc = ((ln_f64(sc) + 10.0) * 16.0).clamp(0.0, 255.0);
            raw[scale_off + i * 3 + j] = round_ties_even_f64(enc) as u8;
        }

        // Quaternion [w, x, y, z] -> v2 [x, y, z] with w >= 0
        let mut q = s.rot_quat;
        let qn = sqrt_f64(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]);
        if !qn.is_finite() || qn <= 1.0e-15 {
            return Err(VuxError::SingularTransform);
        }
        let inv = if q[0] < 0.0 { -1.0 / qn } else { 1.0 / qn };
        for qv in &mut q {
            *qv *= inv;
        }
        for j in 0..3 {
            let enc = ((q[j + 1] + 1.0) * 127.5).clamp(0.0, 255.0);
            raw[rot_off + i * 3 + j] = round_ties_even_f64(enc) as u8;
        }

        // SH AC coefficients
        let base_sh = i * ac_floats;
        for k in 0..sh_dim {
            let bucket = if k < 3 { 8.0 } else { 16.0 };
            for ch in 0..3 {
                let idx = base_sh + k * 3 + ch;
                let coeff = cloud.sh_coeffs[idx];
                if !coeff.is_finite() {
                    return Err(VuxError::NonFiniteInput);
                }
                let qf = round_ties_even_f64(coeff * 128.0 + 128.0);
                let quantized = (round_ties_even_f64(qf / bucket) * bucket).clamp(0.0, 255.0);
                raw[sh_off + idx] = quantized as u8;
            }
        }
    }

    compress_gzip(&raw)
}

/// Serializes a canonical `RUB` [`SplatCloud`] into `.spz` v4 multi-stream RFC 8878 ZSTD
/// (32-byte plaintext header + skippable `0x184D2A53` `SPZ_ADOBE_coordinate_system` extension
/// frame + independent ZSTD frames for positions, alphas, colors, scales, v3 rotations, and SH),
/// transforming geometry and SH AC coefficients via exact Wigner D-matrices into `coord`.
pub fn write_spz_v4(
    cloud: &SplatCloud,
    coord: SpzCoordinateSystem,
) -> Result<Vec<u8>, SplatCodecError> {
    write_spz_v4_with_precision(cloud, coord, 12)
}

/// Serializes a `SplatCloud` into `.spz` v4 with explicit `fractional_bits` (`0..=24`).
pub fn write_spz_v4_with_precision(
    cloud: &SplatCloud,
    coord: SpzCoordinateSystem,
    fractional_bits: u8,
) -> Result<Vec<u8>, SplatCodecError> {
    if cloud.sh_degree > 3 || fractional_bits > 24 {
        return Err(SplatCodecError::Vux(VuxError::InvalidDimension));
    }
    let n = cloud.splats.len();
    let n_u32 = u32::try_from(n).map_err(|_| {
        SplatCodecError::Vux(VuxError::ResourceLimitExceeded {
            limit: u32::MAX as usize,
            requested: n,
        })
    })?;
    let sh_dim = sh_basis_count(cloud.sh_degree);
    let ac_floats = sh_ac_floats_per_splat(cloud.sh_degree);
    if cloud.sh_coeffs.len() != n * ac_floats {
        return Err(SplatCodecError::Vux(VuxError::InvalidDimension));
    }

    let src_coord = match cloud.coordinate_system {
        CoordSystem::Rub => SpzCoordinateSystem::Rub,
        CoordSystem::Ruf => SpzCoordinateSystem::Ruf,
        CoordSystem::Rdf => SpzCoordinateSystem::Rdf,
        CoordSystem::Luf => SpzCoordinateSystem::Luf,
    };
    let need_transform = coord != src_coord;
    let src_to_dst = mat3_mul(&coord.from_rub_matrix(), &src_coord.to_rub_matrix());
    let wigner = if need_transform && cloud.sh_degree > 0 {
        Some(WignerShTransform::from_ortho_matrix(&src_to_dst)?)
    } else {
        None
    };

    let mut pos_buf = vec![0u8; n * 9];
    let mut alpha_buf = vec![0u8; n];
    let mut color_buf = vec![0u8; n * 3];
    let mut scale_buf = vec![0u8; n * 3];
    let mut rot_buf = vec![0u8; n * 4];
    let mut sh_buf = vec![0u8; n * ac_floats];
    let mut tmp_ac = vec![0.0f64; ac_floats];

    let fixed_mult = (1u64 << fractional_bits) as f64;

    for (i, s) in cloud.splats.iter().enumerate() {
        s.center.require_finite()?;
        s.scale.require_finite()?;
        if s.scale.x <= 0.0 || s.scale.y <= 0.0 || s.scale.z <= 0.0 {
            return Err(SplatCodecError::Vux(VuxError::InvalidDimension));
        }
        if !s.opacity.is_finite() || !(0.0..=1.0).contains(&s.opacity) {
            return Err(SplatCodecError::Vux(VuxError::InvalidDimension));
        }

        let center = if need_transform {
            mat3_mul_vec3(&src_to_dst, s.center)
        } else {
            s.center
        };
        let coords = [center.x, center.y, center.z];
        for (j, &c) in coords.iter().enumerate() {
            let scaled = round_ties_even_f64(c * fixed_mult);
            if !(-8_388_608.0..=8_388_607.0).contains(&scaled) {
                return Err(SplatCodecError::Vux(VuxError::DomainOverflow));
            }
            encode_i24_le(scaled as i32, &mut pos_buf[i * 9 + j * 3..i * 9 + j * 3 + 3]);
        }

        alpha_buf[i] = round_ties_even_f64((s.opacity * 255.0).clamp(0.0, 255.0)) as u8;

        let rgb = oklch_to_linear_rgb(s.color)?;
        let dc = [
            (rgb.r - 0.5) / SH_C0,
            (rgb.g - 0.5) / SH_C0,
            (rgb.b - 0.5) / SH_C0,
        ];
        for (j, &d) in dc.iter().enumerate() {
            let v = ((0.5 + SPZ_COLOR_SCALE * d) * 255.0).clamp(0.0, 255.0);
            color_buf[i * 3 + j] = round_ties_even_f64(v) as u8;
        }

        let scales = [s.scale.x, s.scale.y, s.scale.z];
        for (j, &sc) in scales.iter().enumerate() {
            let enc = ((ln_f64(sc) + 10.0) * 16.0).clamp(0.0, 255.0);
            scale_buf[i * 3 + j] = round_ties_even_f64(enc) as u8;
        }

        let q = if need_transform {
            transform_quat_by_ortho(s.rot_quat, &src_to_dst)
        } else {
            s.rot_quat
        };
        let packed_q = pack_quat_v3(q)?;
        rot_buf[i * 4..(i + 1) * 4].copy_from_slice(&packed_q.to_le_bytes());

        if ac_floats > 0 {
            let base_sh = i * ac_floats;
            tmp_ac.copy_from_slice(&cloud.sh_coeffs[base_sh..base_sh + ac_floats]);
            for &c in &tmp_ac {
                if !c.is_finite() {
                    return Err(SplatCodecError::Vux(VuxError::NonFiniteInput));
                }
            }
            if let Some(w) = &wigner {
                w.apply_to_splat_ac(&mut tmp_ac, cloud.sh_degree);
            }
            for k in 0..sh_dim {
                let bucket = if k < 3 { 4.0 } else { 8.0 };
                for ch in 0..3 {
                    let idx = k * 3 + ch;
                    let qf = round_ties_even_f64(tmp_ac[idx] * 128.0 + 128.0);
                    let quantized = (round_ties_even_f64(qf / bucket) * bucket).clamp(0.0, 255.0);
                    sh_buf[base_sh + idx] = quantized as u8;
                }
            }
        }
    }

    let ext_payload = format!("SPZ_ADOBE_coordinate_system={};format=spz4", coord.as_str());
    let ext_frame = encode_skippable_frame(3, ext_payload.as_bytes())?;
    let stream_count: u8 = if cloud.sh_degree == 0 { 5 } else { 6 };

    let mut header = [0u8; SPZ_V4_HEADER_BYTES];
    header[0..4].copy_from_slice(&SPZ_MAGIC.to_le_bytes());
    header[4..8].copy_from_slice(&4u32.to_le_bytes());
    header[8..12].copy_from_slice(&n_u32.to_le_bytes());
    header[12] = cloud.sh_degree;
    header[13] = fractional_bits;
    header[14] = FLAG_HAS_COORD_EXT;
    header[15] = coord as u8;
    header[16] = stream_count;
    header[20..24].copy_from_slice(&(ext_frame.len() as u32).to_le_bytes());

    let mut out = Vec::with_capacity(SPZ_V4_HEADER_BYTES + ext_frame.len() + n * 16);
    out.extend_from_slice(&header);
    out.extend_from_slice(&ext_frame);
    out.extend_from_slice(&compress_zstd(&pos_buf, true)?);
    out.extend_from_slice(&compress_zstd(&alpha_buf, true)?);
    out.extend_from_slice(&compress_zstd(&color_buf, true)?);
    out.extend_from_slice(&compress_zstd(&scale_buf, true)?);
    out.extend_from_slice(&compress_zstd(&rot_buf, true)?);
    if cloud.sh_degree > 0 {
        out.extend_from_slice(&compress_zstd(&sh_buf, true)?);
    }

    Ok(out)
}

#[inline]
fn decode_i24_le(b: &[u8]) -> i32 {
    let raw = (b[0] as u32) | ((b[1] as u32) << 8) | ((b[2] as u32) << 16);
    if (raw & 0x0080_0000) != 0 {
        (raw | 0xFF00_0000) as i32
    } else {
        raw as i32
    }
}

#[inline]
fn encode_i24_le(v: i32, out: &mut [u8]) {
    let u = v as u32;
    out[0] = (u & 0xFF) as u8;
    out[1] = ((u >> 8) & 0xFF) as u8;
    out[2] = ((u >> 16) & 0xFF) as u8;
}

/// Decodes IEEE-754 binary16 (`f16`) to `f64`.
fn f16_to_f64(bits: u16) -> f64 {
    let sign = if (bits & 0x8000) != 0 { -1.0 } else { 1.0 };
    let exp = ((bits >> 10) & 0x1F) as i32;
    let mant = (bits & 0x03FF) as i32;
    if exp == 0 {
        if mant == 0 {
            sign * 0.0
        } else {
            sign * (mant as f64) * 2.0f64.powi(-24)
        }
    } else if exp == 31 {
        if mant == 0 {
            sign * f64::INFINITY
        } else {
            f64::NAN
        }
    } else {
        sign * (1.0 + (mant as f64) / 1024.0) * 2.0f64.powi(exp - 15)
    }
}

/// Encodes a unit quaternion `[w, x, y, z]` into `.spz` v3/v4 smallest-3 32-bit format.
fn pack_quat_v3(q: [f64; 4]) -> Result<u32, VuxError> {
    let qn = sqrt_f64(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]);
    if !qn.is_finite() || qn <= 1.0e-15 {
        return Err(VuxError::SingularTransform);
    }
    let inv = 1.0 / qn;
    let mut xyzw = [q[1] * inv, q[2] * inv, q[3] * inv, q[0] * inv];
    let mut i_largest = 0usize;
    let mut max_abs = abs_f64(xyzw[0]);
    for (idx, &v) in xyzw.iter().enumerate().skip(1) {
        let av = abs_f64(v);
        if av > max_abs {
            max_abs = av;
            i_largest = idx;
        }
    }
    if xyzw[i_largest] < 0.0 {
        for v in &mut xyzw {
            *v = -*v;
        }
    }
    let sqrt2 = core::f64::consts::SQRT_2;
    let mut comp = i_largest as u32;
    for (idx, &v) in xyzw.iter().enumerate() {
        if idx == i_largest {
            continue;
        }
        let neg = v < 0.0;
        let mag = round_ties_even_f64((abs_f64(v) * sqrt2 * 511.0).clamp(0.0, 511.0)) as u32;
        let bits10 = (mag & 0x1FF) | if neg { 0x200 } else { 0 };
        comp = (comp << 10) | bits10;
    }
    Ok(comp)
}

/// Decodes `.spz` v3/v4 smallest-3 32-bit packed quaternion (`[x, y, z, w]` -> `[w, x, y, z]`).
fn unpack_quat_v3(mut comp: u32) -> [f64; 4] {
    let i_largest = (comp >> 30) as usize;
    let mut xyzw = [0.0f64; 4];
    let mut sum_sq = 0.0f64;
    let inv_sqrt2 = core::f64::consts::FRAC_1_SQRT_2;

    let mut c_vals = [0.0f64; 3];
    for slot in c_vals.iter_mut().rev() {
        let mag = (comp & 0x1FF) as f64;
        let neg = (comp & 0x200) != 0;
        let mut v = (mag / 511.0) * inv_sqrt2;
        if neg {
            v = -v;
        }
        *slot = v;
        sum_sq += v * v;
        comp >>= 10;
    }

    let mut ci = 0usize;
    for (idx, slot) in xyzw.iter_mut().enumerate() {
        if idx == i_largest {
            *slot = sqrt_f64((1.0 - sum_sq).max(0.0));
        } else {
            *slot = c_vals[ci];
            ci += 1;
        }
    }
    [xyzw[3], xyzw[0], xyzw[1], xyzw[2]]
}
