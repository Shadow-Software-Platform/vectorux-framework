//! `vux-splat` — Clean-Room Tier 1 Gaussian Splat Codecs & 2DGS Image Fitter.
//!
//! 100% original first-party Rust (`#![forbid(unsafe_code)]`, zero third-party dependencies):
//! - `gzip`: Clean-room RFC 1952 gzip framing + RFC 1951 DEFLATE (stored, fixed Huffman,
//!   dynamic Huffman, LZ77 compressor, CRC32 & ISIZE validation).
//! - `ply`: 3DGS `.ply` parser (ASCII, binary little-endian, binary big-endian) & binary writer.
//! - `spz`: Niantic `.spz` v1–v3 (`NGSP` gzip) + v4 multi-stream RFC 8878 ZSTD + all 16
//!   `SPZ_ADOBE_coordinate_system` frames with exact Wigner D-matrix SH rotation.
//! - `zstd_rfc8878`: Clean-room RFC 8878 ZSTD decoder/encoder + XXH64 + skippable `0x184D2A53`.
//! - `lod`: Hierarchical LOD Splat Tree (`SplatLodTree`, `select_lod_cut`, `lod-meta.json` + `.vuxs`).
//! - `picking`: Analytic 3D ray-ellipsoid BVH picking (`pick_splat_ray`) & frustum selection.
//! - `gltf_splat`: GLB 2.0 container & Khronos `KHR_gaussian_splatting` parser/writer.
//! - `image2d_fitter`: Deterministic 2DGS analytical image fitter & `.vux-gs2d` (`"VUXG\x01\x00"`)
//!   codec (Zhang et al., 2024 GaussianImage).

#![forbid(unsafe_code)]

use core::fmt;

use vux_math::det_f64::{atan2_f64, cbrt_f64, hypot_f64, TAU};
use vux_math::{
    GaussianSplat3D, LinearRgb, OklchColor, Srgb8, VuxError, linear_srgb_to_srgb8,
    oklch_to_linear_srgb_clamped, srgb8_to_linear_srgb,
};

pub mod gltf_splat;
pub mod gzip;
pub mod image2d_fitter;
pub mod lod;
pub mod picking;
pub mod ply;
pub mod spz;
pub mod zstd_rfc8878;

pub use gltf_splat::{parse_glb_khr_gaussian_splatting, write_glb_khr_gaussian_splatting};
pub use gzip::{compress_gzip, decompress_gzip};
pub use image2d_fitter::{
    VUX_GS2D_MAGIC_VERSION, VuxGs2dAsset, compute_psnr_rgba8, decode_vux_gs2d_rgba8,
    deserialize_vux_gs2d, encode_vux_gs2d, serialize_vux_gs2d,
};
pub use lod::{
    LodCutResult, SplatLodAabb, SplatLodBundle, SplatLodManifest, SplatLodManifestNode,
    SplatLodNode, SplatLodTree, decode_lod_chunk, encode_lod_bundle, format_lod_manifest_json,
    merge_splat_cluster, parse_lod_manifest_json, select_lod_cut,
};
pub use picking::{SplatPickBvh, SplatPickHit, pick_splat_ray, pick_splats_in_frustum};
pub use ply::{parse_ply, write_ply_binary};
pub use spz::{
    SpzCoordinateSystem, WignerShTransform, eval_sh_basis_l1, eval_sh_basis_l2, eval_sh_basis_l3,
    parse_spz, quat_to_rot_matrix, rot_matrix_to_quat, rotate_sh_ac_f64, write_spz_v2,
    write_spz_v4, write_spz_v4_with_precision,
};
pub use zstd_rfc8878::{
    SkippableFrame, ZSTD_FRAME_MAGIC, ZSTD_MAX_BLOCK_SIZE, ZSTD_MAX_WINDOW_SIZE,
    ZSTD_SKIPPABLE_MAGIC_BASE, ZSTD_SPZ_EXTENSION_MAGIC, ZstdDecodedStream, compress_zstd,
    decompress_zstd, decompress_zstd_one_frame, decompress_zstd_with_skippables,
    encode_skippable_frame, xxh64,
};

/// Zero-order spherical harmonics normalization constant `Y_0^0 = 1 / (2 * sqrt(pi))`.
pub const SH_C0: f64 = 0.282_094_791_773_878_14;

/// 3D coordinate system convention for splat clouds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CoordSystem {
    /// Right-Up-Back (`+X` right, `+Y` up, `-Z` forward; canonical glTF 2.0 & VectorUX).
    #[default]
    Rub,
    /// Right-Up-Front (`+X` right, `+Y` up, `+Z` forward).
    Ruf,
    /// Right-Down-Front (`+X` right, `+Y` down, `+Z` forward; COLMAP / OpenCV).
    Rdf,
    /// Left-Up-Front (`+X` left, `+Y` up, `+Z` forward).
    Luf,
}

/// Decoded or synthesized 3D Gaussian splat cloud with optional spherical harmonics.
///
/// `sh_coeffs` stores interleaved RGB AC spherical harmonic coefficients per splat:
/// for `sh_degree = d in 0..=3`, there are `B = (d + 1)^2 - 1` (`0, 3, 8, 15`) basis
/// coefficients per channel, stored as `3 * B` `f64` values per splat in `[r_k, g_k, b_k]` order.
#[derive(Debug, Clone, PartialEq)]
pub struct SplatCloud {
    pub splats: Vec<GaussianSplat3D>,
    pub sh_coeffs: Vec<f64>,
    pub sh_degree: u8,
    pub coordinate_system: CoordSystem,
}

impl SplatCloud {
    /// Constructs a validated `SplatCloud`, checking `sh_degree <= 3` and exact `sh_coeffs` length.
    pub fn new(
        splats: Vec<GaussianSplat3D>,
        sh_coeffs: Vec<f64>,
        sh_degree: u8,
        coordinate_system: CoordSystem,
    ) -> Result<Self, VuxError> {
        if sh_degree > 3 {
            return Err(VuxError::InvalidDimension);
        }
        let ac_per_splat = sh_ac_floats_per_splat(sh_degree);
        let expected = splats
            .len()
            .checked_mul(ac_per_splat)
            .ok_or(VuxError::InvalidDimension)?;
        if sh_coeffs.len() != expected {
            return Err(VuxError::InvalidDimension);
        }
        for &c in &sh_coeffs {
            if !c.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
        }
        Ok(Self {
            splats,
            sh_coeffs,
            sh_degree,
            coordinate_system,
        })
    }
}

/// Number of AC spherical harmonic basis functions per color channel for `sh_degree` (`0, 3, 8, 15`).
#[inline]
pub const fn sh_basis_count(sh_degree: u8) -> usize {
    match sh_degree {
        0 => 0,
        1 => 3,
        2 => 8,
        3 => 15,
        _ => 0,
    }
}

/// Number of `f64` AC SH coefficients per splat (`3 * sh_basis_count(sh_degree)`).
#[inline]
pub const fn sh_ac_floats_per_splat(sh_degree: u8) -> usize {
    sh_basis_count(sh_degree) * 3
}

/// Typed codec error enum with clean conversion to `vux_math::VuxError`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplatCodecError {
    /// `.spz` version `>= 5` (unknown future revision) is unsupported.
    SpzUnsupportedVersion(u32),
    /// Underlying `VuxError` (invalid format, corrupt stream, budget exceeded, non-finite, singular).
    Vux(VuxError),
}

impl fmt::Display for SplatCodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::SpzUnsupportedVersion(v) => {
                write!(
                    f,
                    "unsupported .spz version {v} (v1-v3 gzip and v4 ZSTD supported)"
                )
            }
            Self::Vux(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for SplatCodecError {}

impl From<VuxError> for SplatCodecError {
    #[inline]
    fn from(err: VuxError) -> Self {
        Self::Vux(err)
    }
}

impl From<SplatCodecError> for VuxError {
    #[inline]
    fn from(err: SplatCodecError) -> Self {
        match err {
            SplatCodecError::SpzUnsupportedVersion(v) => {
                Self::UnsupportedFlags(v.min(u16::MAX as u32) as u16)
            }
            SplatCodecError::Vux(e) => e,
        }
    }
}

/// Converts linear sRGB `[0, 1]^3` directly to perceptual `OklchColor` in `f64` without 8-bit quantization.
pub(crate) fn linear_rgb_to_oklch(rgb: LinearRgb, alpha: f64) -> Result<OklchColor, VuxError> {
    if !rgb.r.is_finite() || !rgb.g.is_finite() || !rgb.b.is_finite() || !alpha.is_finite() {
        return Err(VuxError::NonFiniteInput);
    }
    let r = rgb.r.clamp(0.0, 1.0);
    let g = rgb.g.clamp(0.0, 1.0);
    let b = rgb.b.clamp(0.0, 1.0);
    let a_clamped = alpha.clamp(0.0, 1.0);

    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).max(0.0);
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).max(0.0);
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).max(0.0);

    let l_p = cbrt_f64(l);
    let m_p = cbrt_f64(m);
    let s_p = cbrt_f64(s);

    let l_ok = 0.210_454_255_3 * l_p + 0.793_617_785_0 * m_p - 0.004_072_046_8 * s_p;
    let a_ok = 1.977_998_495_1 * l_p - 2.428_592_205_0 * m_p + 0.450_593_709_9 * s_p;
    let b_ok = 0.025_904_037_1 * l_p + 0.782_771_766_2 * m_p - 0.808_675_766_0 * s_p;

    let chroma = hypot_f64(a_ok, b_ok);
    let mut hue = if chroma <= 1.0e-12 {
        0.0
    } else {
        atan2_f64(b_ok, a_ok)
    };
    if hue < 0.0 {
        hue += TAU;
    }
    Ok(OklchColor::new(l_ok.clamp(0.0, 1.0), chroma, hue, a_clamped))
}

/// Converts `OklchColor` to clamped linear sRGB `[0, 1]^3`.
#[inline]
pub(crate) fn oklch_to_linear_rgb(c: OklchColor) -> Result<LinearRgb, VuxError> {
    let rgba = oklch_to_linear_srgb_clamped(c)?;
    Ok(rgba.rgb())
}

/// Converts `Srgb8` directly to `OklchColor`.
#[inline]
#[allow(dead_code)]
pub(crate) fn srgb8_pixel_to_oklch(px: Srgb8) -> Result<OklchColor, VuxError> {
    let lin = srgb8_to_linear_srgb(px);
    linear_rgb_to_oklch(lin.rgb(), lin.a)
}

/// Converts `OklchColor` to `Srgb8`.
#[inline]
#[allow(dead_code)]
pub(crate) fn oklch_to_srgb8_pixel(c: OklchColor) -> Result<Srgb8, VuxError> {
    let lin = oklch_to_linear_srgb_clamped(c)?;
    Ok(linear_srgb_to_srgb8(lin))
}
