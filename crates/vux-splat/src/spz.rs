//! Clean-Room Niantic `.spz` Codec (v1–v3 `NGSP` gzip; explicit v4 ZSTD rejection).
//!
//! Reference: Niantic Labs `.spz` Compressed Gaussian Splat Format Specification.
//! - Supports reading `.spz` v1 (`f16` positions), v2 (24-bit fixed-point positions + `xyz`
//!   quaternion), and v3 (24-bit fixed-point positions + smallest-3 32-bit quaternion).
//! - Explicitly rejects `.spz` v4 (ZSTD multi-stream) with
//!   `Err(SplatCodecError::SpzUnsupportedVersion(4))` (`DIR-04` zero-third-party-dep boundary).
//! - `write_spz_v2` serializes a `SplatCloud` into `.spz` v2 and compresses via `crate::gzip`.

use vux_bsp::DecodeBudget;
use vux_math::det_f64::{exp_f64, ln_f64, round_ties_even_f64, sqrt_f64};
use vux_math::{GaussianSplat3D, LinearRgb, Vec3, VuxError};

use crate::gzip::{compress_gzip, decompress_gzip};
use crate::{
    CoordSystem, SH_C0, SplatCloud, SplatCodecError, linear_rgb_to_oklch, oklch_to_linear_rgb,
    sh_ac_floats_per_splat, sh_basis_count,
};

const SPZ_MAGIC: u32 = 0x5053_474E; // "NGSP" little-endian
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const FLAG_ANTIALIASED: u8 = 0x01;
const SPZ_COLOR_SCALE: f64 = 0.15;

/// Parses a `.spz` v1–v3 Gaussian splat stream, enforcing `DecodeBudget` and explicitly
/// rejecting `.spz` v4 (ZSTD) with `SplatCodecError::SpzUnsupportedVersion(4)`.
pub fn parse_spz(bytes: &[u8], budget: DecodeBudget) -> Result<SplatCloud, SplatCodecError> {
    if bytes.len() >= 4 && bytes[0..4] == ZSTD_MAGIC {
        return Err(SplatCodecError::SpzUnsupportedVersion(4));
    }

    let raw_owned: Vec<u8>;
    let raw: &[u8] = if bytes.len() >= 2 && bytes[0] == 0x1F && bytes[1] == 0x8B {
        raw_owned = decompress_gzip(bytes, budget.max_alloc_bytes)?;
        &raw_owned
    } else if bytes.len() >= 4 && bytes[0..4] == *b"NGSP" {
        bytes
    } else {
        return Err(SplatCodecError::Vux(VuxError::InvalidFormat));
    };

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
    if version >= 4 {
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
        return Err(SplatCodecError::Vux(VuxError::UnsupportedFlags(flags as u16)));
    }

    if num_points > budget.max_records {
        return Err(SplatCodecError::Vux(VuxError::ResourceLimitExceeded {
            limit: budget.max_records,
            requested: num_points,
        }));
    }

    let sh_dim = sh_basis_count(sh_degree);
    let ac_floats = sh_ac_floats_per_splat(sh_degree);
    let est_alloc = num_points
        .checked_mul(
            core::mem::size_of::<GaussianSplat3D>()
                + ac_floats * core::mem::size_of::<f64>(),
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

    let fixed_scale = 1.0 / ((1u64 << fractional_bits) as f64);

    let mut splats = Vec::with_capacity(num_points);
    let mut sh_coeffs = Vec::with_capacity(num_points * ac_floats);

    for i in 0..num_points {
        let center = if version == 1 {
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

        let rot_quat = if version <= 2 {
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

        let splat = GaussianSplat3D::new_normalized(
            center,
            scale,
            rot_quat,
            opacity,
            color,
            sh_coeffs.len() as u32,
            sh_degree,
            0,
        )?;
        splats.push(splat);

        let sh_base = i * ac_floats;
        for j in 0..ac_floats {
            let v = (sh_slice[sh_base + j] as f64 - 128.0) / 128.0;
            sh_coeffs.push(v);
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
            if scaled < -8_388_608.0 || scaled > 8_388_607.0 {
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

/// Decodes `.spz` v3 smallest-3 32-bit packed quaternion (`[x, y, z, w]` -> `[w, x, y, z]`).
fn unpack_quat_v3(mut comp: u32) -> [f64; 4] {
    let i_largest = (comp >> 30) as usize;
    let mut xyzw = [0.0f64; 4];
    let mut sum_sq = 0.0f64;
    let inv_sqrt2 = core::f64::consts::FRAC_1_SQRT_2;

    // Niantic v3 packs the 3 non-largest components from highest index down or lowest up:
    // specifically, `comp` shifts 10 bits per component for indices `0..4` skipping `i_largest`.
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
