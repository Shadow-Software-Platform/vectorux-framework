//! Pure-Rust `#![no_std]` + `alloc` deterministic PNG encoder (`VUX-SPEC-03` §2.1 & §3.5.2).
//!
//! Emits 100% ISO/IEC 15948 (RFC 2083) compliant RGBA8 PNG streams using:
//! - Canonical 8-byte PNG signature (`89 50 4E 47 0D 0A 1A 0A`).
//! - `IHDR` chunk (8-bit RGBA color type 6, deflate method 0, filter 0, non-interlaced).
//! - `IDAT` chunk wrapping RFC 1950 zlib + RFC 1951 uncompressed stored deflate blocks
//!   (`<= 65,535 B` per block) + exact Adler-32 checksum.
//! - Exact IEEE 802.3 CRC32 via `vux_math::hash::Crc32Hasher` on every chunk.
//! - Terminal `IEND` chunk.

use alloc::vec::Vec;
use vux_math::{Crc32Hasher, VuxError};

/// Standard 8-byte PNG magic file signature.
pub const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// RFC 1950 Adler-32 prime modulus.
const ADLER_MOD: u32 = 65_521;

/// Maximum RFC 1951 uncompressed stored-block length (`u16::MAX`).
const MAX_STORED_BLOCK: usize = 65_535;

/// Computes the exact RFC 1950 Adler-32 checksum over `data`.
pub fn adler32(data: &[u8]) -> u32 {
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    // NMAX = 5552 is the largest n such that 255*n*(n+1)/2 + (n+1)*(65521-1) <= u32::MAX.
    for chunk in data.chunks(5552) {
        for &b in chunk {
            s1 += b as u32;
            s2 += s1;
        }
        s1 %= ADLER_MOD;
        s2 %= ADLER_MOD;
    }
    (s2 << 16) | s1
}

/// Appends one PNG chunk (`length BE`, `type`, `data`, `CRC32(type || data) BE`) to `out`.
fn write_png_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) -> Result<(), VuxError> {
    let len_u32 = u32::try_from(data.len()).map_err(|_| VuxError::DomainOverflow)?;
    out.extend_from_slice(&len_u32.to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);

    let mut crc = Crc32Hasher::new();
    crc.update(&chunk_type);
    crc.update(data);
    out.extend_from_slice(&crc.finalize().to_be_bytes());
    Ok(())
}

/// Encodes a row-major RGBA8 pixel slice (`rgba.len() == width * height * 4`) into a
/// deterministic, spec-compliant PNG byte vector.
pub fn encode_rgba8_png(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, VuxError> {
    if width == 0 || height == 0 {
        return Err(VuxError::InvalidDimension);
    }
    let w = width as usize;
    let h = height as usize;
    let row_bytes = w.checked_mul(4).ok_or(VuxError::DomainOverflow)?;
    let expected_rgba = row_bytes.checked_mul(h).ok_or(VuxError::DomainOverflow)?;
    if rgba.len() != expected_rgba {
        return Err(VuxError::InvalidDimension);
    }

    // Build filter-0 (None) scanline payload: `[0x00, row_bytes...]` repeated `height` times.
    let filtered_row_len = row_bytes.checked_add(1).ok_or(VuxError::DomainOverflow)?;
    let raw_len = filtered_row_len
        .checked_mul(h)
        .ok_or(VuxError::DomainOverflow)?;
    let mut filtered = Vec::with_capacity(raw_len);
    for y in 0..h {
        filtered.push(0x00); // PNG Filter Type 0: None
        let start = y * row_bytes;
        filtered.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    // Wrap filtered scanlines inside RFC 1950 zlib stream using RFC 1951 stored blocks.
    let num_blocks = raw_len.div_ceil(MAX_STORED_BLOCK).max(1);
    let zlib_len = 2usize
        .checked_add(raw_len)
        .and_then(|v| v.checked_add(num_blocks.checked_mul(5)?))
        .and_then(|v| v.checked_add(4))
        .ok_or(VuxError::DomainOverflow)?;
    let mut zlib = Vec::with_capacity(zlib_len);
    // Zlib header: CMF = 0x78 (deflate, 32K window), FLG = 0x01 (FCHECK: (0x7801 % 31) == 0).
    zlib.push(0x78);
    zlib.push(0x01);

    let mut offset = 0usize;
    while offset < filtered.len() {
        let take = (filtered.len() - offset).min(MAX_STORED_BLOCK);
        let is_final = offset + take >= filtered.len();
        zlib.push(if is_final { 0x01 } else { 0x00 }); // BFINAL | BTYPE=00 (stored)
        let len_u16 = take as u16;
        let nlen_u16 = !len_u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&nlen_u16.to_le_bytes());
        zlib.extend_from_slice(&filtered[offset..offset + take]);
        offset += take;
    }

    let adler = adler32(&filtered);
    zlib.extend_from_slice(&adler.to_be_bytes());

    // Assemble complete PNG container: Signature + IHDR + IDAT + IEND.
    let total_est = 8 + (12 + 13) + (12 + zlib.len()) + 12;
    let mut png = Vec::with_capacity(total_est);
    png.extend_from_slice(&PNG_SIGNATURE);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth = 8
    ihdr[9] = 6; // color type = 6 (Truecolour with alpha / RGBA)
    ihdr[10] = 0; // compression method = 0 (deflate)
    ihdr[11] = 0; // filter method = 0 (adaptive)
    ihdr[12] = 0; // interlace method = 0 (no interlace)
    write_png_chunk(&mut png, *b"IHDR", &ihdr)?;
    write_png_chunk(&mut png, *b"IDAT", &zlib)?;
    write_png_chunk(&mut png, *b"IEND", &[])?;

    Ok(png)
}

/// Decodes and verifies a stored-block RGBA8 PNG produced by `encode_rgba8_png`, checking
/// PNG signature, every chunk's IEEE CRC32, `IHDR`, RFC 1950 zlib header, RFC 1951 `LEN`/`NLEN`,
/// Adler-32 integrity, and `IEND`. Returns `(width, height, rgba8_pixels)`.
pub fn decode_and_verify_png(png: &[u8]) -> Result<(u32, u32, Vec<u8>), VuxError> {
    if png.len() < 8 || png[0..8] != PNG_SIGNATURE {
        return Err(VuxError::InvalidFormat);
    }
    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut saw_ihdr = false;
    let mut saw_iend = false;
    let mut idat = Vec::new();

    while pos < png.len() {
        if pos + 12 > png.len() {
            return Err(VuxError::CorruptStream);
        }
        let chunk_len =
            u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        let chunk_type = [png[pos + 4], png[pos + 5], png[pos + 6], png[pos + 7]];
        let data_start = pos + 8;
        let data_end = data_start
            .checked_add(chunk_len)
            .ok_or(VuxError::CorruptStream)?;
        let crc_end = data_end.checked_add(4).ok_or(VuxError::CorruptStream)?;
        if crc_end > png.len() {
            return Err(VuxError::CorruptStream);
        }
        let data = &png[data_start..data_end];
        let expected_crc = u32::from_be_bytes([
            png[data_end],
            png[data_end + 1],
            png[data_end + 2],
            png[data_end + 3],
        ]);
        let mut hasher = Crc32Hasher::new();
        hasher.update(&chunk_type);
        hasher.update(data);
        if hasher.finalize() != expected_crc {
            return Err(VuxError::ChecksumMismatch);
        }

        match &chunk_type {
            b"IHDR" => {
                if data.len() != 13 || saw_ihdr {
                    return Err(VuxError::InvalidFormat);
                }
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                if width == 0
                    || height == 0
                    || data[8] != 8
                    || data[9] != 6
                    || data[10] != 0
                    || data[11] != 0
                    || data[12] != 0
                {
                    return Err(VuxError::InvalidFormat);
                }
                saw_ihdr = true;
            }
            b"IDAT" => {
                if !saw_ihdr {
                    return Err(VuxError::InvalidFormat);
                }
                idat.extend_from_slice(data);
            }
            b"IEND" => {
                if !data.is_empty() {
                    return Err(VuxError::InvalidFormat);
                }
                saw_iend = true;
                pos = crc_end;
                break;
            }
            _ => {}
        }
        pos = crc_end;
    }

    if !saw_ihdr || !saw_iend || pos != png.len() || idat.len() < 6 {
        return Err(VuxError::CorruptStream);
    }

    // Verify RFC 1950 zlib header checksum: (CMF * 256 + FLG) % 31 == 0
    let cmf = idat[0];
    let flg = idat[1];
    if (cmf & 0x0F) != 8 || !(((cmf as u16) << 8) | (flg as u16)).is_multiple_of(31) {
        return Err(VuxError::InvalidFormat);
    }

    let mut raw = Vec::new();
    let mut zpos = 2usize;
    let payload_end = idat.len() - 4;
    let mut finished = false;
    while zpos < payload_end {
        if zpos + 5 > payload_end {
            return Err(VuxError::CorruptStream);
        }
        let hdr = idat[zpos];
        zpos += 1;
        let bfinal = (hdr & 0x01) != 0;
        let btype = (hdr >> 1) & 0x03;
        if btype != 0 {
            return Err(VuxError::InvalidFormat);
        }
        let len = u16::from_le_bytes([idat[zpos], idat[zpos + 1]]);
        let nlen = u16::from_le_bytes([idat[zpos + 2], idat[zpos + 3]]);
        zpos += 4;
        if len != !nlen {
            return Err(VuxError::CorruptStream);
        }
        let end = zpos
            .checked_add(len as usize)
            .ok_or(VuxError::CorruptStream)?;
        if end > payload_end {
            return Err(VuxError::CorruptStream);
        }
        raw.extend_from_slice(&idat[zpos..end]);
        zpos = end;
        if bfinal {
            finished = true;
            break;
        }
    }
    if !finished || zpos != payload_end {
        return Err(VuxError::CorruptStream);
    }

    let expected_adler = u32::from_be_bytes([
        idat[payload_end],
        idat[payload_end + 1],
        idat[payload_end + 2],
        idat[payload_end + 3],
    ]);
    if adler32(&raw) != expected_adler {
        return Err(VuxError::ChecksumMismatch);
    }

    let row_bytes = (width as usize)
        .checked_mul(4)
        .ok_or(VuxError::DomainOverflow)?;
    let expected_raw = (row_bytes + 1)
        .checked_mul(height as usize)
        .ok_or(VuxError::DomainOverflow)?;
    if raw.len() != expected_raw {
        return Err(VuxError::CorruptStream);
    }

    let mut rgba = Vec::with_capacity(row_bytes * (height as usize));
    for y in 0..(height as usize) {
        let base = y * (row_bytes + 1);
        if raw[base] != 0 {
            return Err(VuxError::InvalidFormat);
        }
        rgba.extend_from_slice(&raw[base + 1..base + 1 + row_bytes]);
    }
    Ok((width, height, rgba))
}
