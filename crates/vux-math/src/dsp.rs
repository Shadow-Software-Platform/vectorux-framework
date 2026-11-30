//! Pure-Rust deterministic Audio/Signal DSP kernel:
//! - Iterative in-place radix-2 Cooley-Tukey FFT (`fft_radix2` / `fft_radix2_f64`)
//! - Bounds-checked RIFF/WAVE PCM-16 decoder (`parse_wav_pcm16` / `parse_wav_pcm16_mono`)
//!
//! Uses strictly `crate::det_f64::sincos_f64` (zero OS CRT `libm` calls, zero `unsafe`).

use crate::det_f64::{TAU, require_finite, sincos_f64};
use crate::error::VuxError;

/// In-place iterative radix-2 Cooley-Tukey Forward Discrete Fourier Transform (DFT).
///
/// Enforces `re.len() == im.len()`, `len >= 1`, `len.is_power_of_two()`, and finite inputs.
/// Computes `X[k] = sum_{n=0}^{N-1} x[n] * exp(-i * 2*pi * k * n / N)` deterministically.
pub fn fft_radix2(re: &mut [f64], im: &mut [f64]) -> Result<(), VuxError> {
    let n = re.len();
    if n == 0 || n != im.len() || !n.is_power_of_two() {
        return Err(VuxError::InvalidDimension);
    }
    let mut i = 0usize;
    while i < n {
        require_finite(re[i])?;
        require_finite(im[i])?;
        i += 1;
    }
    if n == 1 {
        return Ok(());
    }

    // Bit-reversal permutation.
    let mut j = 0usize;
    let mut idx = 1usize;
    while idx < n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if idx < j {
            re.swap(idx, j);
            im.swap(idx, j);
        }
        idx += 1;
    }

    // Iterative Cooley-Tukey butterfly stages.
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle_step = -TAU / (len as f64);
        let mut start = 0usize;
        while start < n {
            let mut k = 0usize;
            while k < half {
                // Evaluate twiddle directly from angle_step * k to avoid phase drift accumulation.
                let (w_im, w_re) = sincos_f64(angle_step * (k as f64));
                let even = start + k;
                let odd = even + half;
                let u_re = re[even];
                let u_im = im[even];
                let t_re = re[odd] * w_re - im[odd] * w_im;
                let t_im = re[odd] * w_im + im[odd] * w_re;
                re[even] = u_re + t_re;
                im[even] = u_im + t_im;
                re[odd] = u_re - t_re;
                im[odd] = u_im - t_im;
                k += 1;
            }
            start += len;
        }
        len <<= 1;
    }

    Ok(())
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn fft_radix2_f64(re: &mut [f64], im: &mut [f64]) -> Result<(), VuxError> {
    fft_radix2(re, im)
}

#[inline]
fn read_u16_le(bytes: &[u8], offset: usize) -> Result<u16, VuxError> {
    let end = offset.checked_add(2).ok_or(VuxError::InvalidFormat)?;
    if end > bytes.len() {
        return Err(VuxError::InvalidFormat);
    }
    Ok(u16::from_le_bytes([bytes[offset], bytes[offset + 1]]))
}

#[inline]
fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, VuxError> {
    let end = offset.checked_add(4).ok_or(VuxError::InvalidFormat)?;
    if end > bytes.len() {
        return Err(VuxError::InvalidFormat);
    }
    Ok(u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ]))
}

/// Safe bounds-checked RIFF/WAVE uncompressed 16-bit signed PCM decoder (`#![no_std]`, zero alloc).
///
/// Handles arbitrary chunk ordering (skipping `JUNK`/`LIST`/metadata chunks), validates RIFF/WAVE
/// framing, `audio_format == 1` (PCM), `bits_per_sample == 16`, `channels >= 1`, `sample_rate > 0`,
/// and exact byte bounds. Downmixes multi-channel frames to normalized `[-1.0, +1.0]` mono samples
/// into `out`, returning `(sample_rate_hz, frames_written)`.
pub fn parse_wav_pcm16(bytes: &[u8], out: &mut [f64]) -> Result<(u32, usize), VuxError> {
    if bytes.len() < 12 {
        return Err(VuxError::InvalidFormat);
    }
    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(VuxError::InvalidFormat);
    }
    let riff_size = read_u32_le(bytes, 4)? as usize;
    let riff_end = riff_size
        .checked_add(8)
        .ok_or(VuxError::InvalidFormat)?;
    if riff_end > bytes.len() || riff_end < 12 {
        return Err(VuxError::InvalidFormat);
    }

    let mut fmt_channels: Option<u16> = None;
    let mut fmt_sample_rate: Option<u32> = None;
    let mut data_slice: Option<&[u8]> = None;

    let mut pos = 12usize;
    while pos < riff_end {
        let hdr_end = pos.checked_add(8).ok_or(VuxError::InvalidFormat)?;
        if hdr_end > riff_end {
            return Err(VuxError::InvalidFormat);
        }
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_size = read_u32_le(bytes, pos + 4)? as usize;
        let payload_start = hdr_end;
        let payload_end = payload_start
            .checked_add(chunk_size)
            .ok_or(VuxError::InvalidFormat)?;
        if payload_end > riff_end {
            return Err(VuxError::InvalidFormat);
        }

        if chunk_id == b"fmt " {
            if chunk_size < 16 {
                return Err(VuxError::InvalidFormat);
            }
            let audio_format = read_u16_le(bytes, payload_start)?;
            let channels = read_u16_le(bytes, payload_start + 2)?;
            let sample_rate = read_u32_le(bytes, payload_start + 4)?;
            let byte_rate = read_u32_le(bytes, payload_start + 8)?;
            let block_align = read_u16_le(bytes, payload_start + 12)?;
            let bits_per_sample = read_u16_le(bytes, payload_start + 14)?;
            if audio_format != 1 || channels == 0 || sample_rate == 0 || bits_per_sample != 16 {
                return Err(VuxError::InvalidFormat);
            }
            let expected_block_align = channels.checked_mul(2).ok_or(VuxError::InvalidFormat)?;
            let expected_byte_rate = sample_rate
                .checked_mul(expected_block_align as u32)
                .ok_or(VuxError::InvalidFormat)?;
            if block_align != expected_block_align || byte_rate != expected_byte_rate {
                return Err(VuxError::InvalidFormat);
            }
            fmt_channels = Some(channels);
            fmt_sample_rate = Some(sample_rate);
        } else if chunk_id == b"data" {
            data_slice = Some(&bytes[payload_start..payload_end]);
        }

        // RIFF chunks are word-aligned (2-byte padded if odd chunk_size).
        let padded_size = chunk_size + (chunk_size & 1);
        pos = payload_start
            .checked_add(padded_size)
            .ok_or(VuxError::InvalidFormat)?;
        if pos > riff_end && chunk_size & 1 == 1 && payload_end == riff_end {
            // Tolerate final odd-length chunk at exact end of RIFF payload.
            break;
        }
    }

    let channels = fmt_channels.ok_or(VuxError::InvalidFormat)? as usize;
    let sample_rate = fmt_sample_rate.ok_or(VuxError::InvalidFormat)?;
    let data = data_slice.ok_or(VuxError::InvalidFormat)?;

    let frame_bytes = channels.checked_mul(2).ok_or(VuxError::InvalidFormat)?;
    if data.len() % frame_bytes != 0 {
        return Err(VuxError::InvalidFormat);
    }

    let total_frames = data.len() / frame_bytes;
    let frames_to_write = if total_frames <= out.len() {
        total_frames
    } else {
        out.len()
    };
    let inv_scale = 1.0 / (32_768.0 * (channels as f64));

    let mut f = 0usize;
    while f < frames_to_write {
        let base = f * frame_bytes;
        let mut acc = 0.0f64;
        let mut ch = 0usize;
        while ch < channels {
            let off = base + 2 * ch;
            let sample = i16::from_le_bytes([data[off], data[off + 1]]);
            acc += sample as f64;
            ch += 1;
        }
        out[f] = acc * inv_scale;
        f += 1;
    }

    Ok((sample_rate, frames_to_write))
}

/// Alias matching `VUX-SPEC-03` §3.1.4.
#[inline]
pub fn parse_wav_pcm16_mono(bytes: &[u8], out: &mut [f64]) -> Result<(u32, usize), VuxError> {
    parse_wav_pcm16(bytes, out)
}
