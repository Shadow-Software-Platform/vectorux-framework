//! Clean-Room RFC 1952 Gzip + RFC 1951 DEFLATE Codec (Zero Third-Party Dependencies).
//!
//! Supports:
//! - RFC 1952 header parsing (`FTEXT`, `FHCRC`, `FEXTRA`, `FNAME`, `FCOMMENT`) and trailer
//!   verification (`CRC32` via `vux_math::crc32_ieee` + `ISIZE` mod `2^32`).
//! - RFC 1951 DEFLATE decompression for all three block types: stored (`BTYPE=00`),
//!   fixed Huffman (`BTYPE=01`), and dynamic Huffman (`BTYPE=10`), with strict `max_out_bytes`
//!   OOM/zip-bomb protection enforced before every output write.
//! - RFC 1951/1952 compression via deterministic LZ77 hash-chain matching + fixed Huffman
//!   (with automatic stored-block fallback when data is incompressible).

use vux_math::{VuxError, crc32_ieee};

const GZIP_ID1: u8 = 0x1F;
const GZIP_ID2: u8 = 0x8B;
const GZIP_CM_DEFLATE: u8 = 8;

const FLG_FTEXT: u8 = 0x01;
const FLG_FHCRC: u8 = 0x02;
const FLG_FEXTRA: u8 = 0x04;
const FLG_FNAME: u8 = 0x08;
const FLG_FCOMMENT: u8 = 0x10;
const FLG_RESERVED_MASK: u8 = 0xE0;

const MAX_HUFF_BITS: usize = 15;
const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
    131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
    13, 13,
];

/// Decompresses an RFC 1952 gzip byte stream, enforcing `max_out_bytes` against zip bombs.
pub fn decompress_gzip(input: &[u8], max_out_bytes: usize) -> Result<Vec<u8>, VuxError> {
    if input.len() < 18 {
        return Err(VuxError::InvalidFormat);
    }
    if input[0] != GZIP_ID1 || input[1] != GZIP_ID2 || input[2] != GZIP_CM_DEFLATE {
        return Err(VuxError::InvalidFormat);
    }
    let flg = input[3];
    if (flg & FLG_RESERVED_MASK) != 0 {
        return Err(VuxError::CorruptStream);
    }
    let _ = flg & FLG_FTEXT;

    let mut pos = 10usize;
    if (flg & FLG_FEXTRA) != 0 {
        if pos + 2 > input.len() {
            return Err(VuxError::CorruptStream);
        }
        let xlen = u16::from_le_bytes([input[pos], input[pos + 1]]) as usize;
        pos += 2;
        if pos + xlen > input.len() {
            return Err(VuxError::CorruptStream);
        }
        pos += xlen;
    }
    if (flg & FLG_FNAME) != 0 {
        pos = skip_cstr(input, pos)?;
    }
    if (flg & FLG_FCOMMENT) != 0 {
        pos = skip_cstr(input, pos)?;
    }
    if (flg & FLG_FHCRC) != 0 {
        if pos + 2 > input.len() {
            return Err(VuxError::CorruptStream);
        }
        let expected_hcrc = (crc32_ieee(&input[..pos]) & 0xFFFF) as u16;
        let got_hcrc = u16::from_le_bytes([input[pos], input[pos + 1]]);
        if expected_hcrc != got_hcrc {
            return Err(VuxError::ChecksumMismatch);
        }
        pos += 2;
    }

    if pos + 8 > input.len() {
        return Err(VuxError::CorruptStream);
    }

    let payload_and_trailer = &input[pos..];
    let mut reader = BitReader::new(payload_and_trailer);
    let mut out = Vec::new();

    inflate_deflate_blocks(&mut reader, &mut out, max_out_bytes)?;
    reader.align_to_byte();

    let remaining = reader.remaining_bytes();
    if remaining.len() != 8 {
        return Err(VuxError::CorruptStream);
    }
    let expected_crc = u32::from_le_bytes([remaining[0], remaining[1], remaining[2], remaining[3]]);
    let expected_isize =
        u32::from_le_bytes([remaining[4], remaining[5], remaining[6], remaining[7]]);
    if crc32_ieee(&out) != expected_crc {
        return Err(VuxError::ChecksumMismatch);
    }
    if (out.len() as u32) != expected_isize {
        return Err(VuxError::CorruptStream);
    }

    Ok(out)
}

/// Compresses `data` into an RFC 1952 gzip stream using clean-room RFC 1951 DEFLATE.
pub fn compress_gzip(data: &[u8]) -> Result<Vec<u8>, VuxError> {
    let mut out = Vec::with_capacity(data.len().min(65536) + 32);
    // RFC 1952 10-byte header: ID1, ID2, CM=8, FLG=0, MTIME=0, XFL=0, OS=255 (unknown)
    out.extend_from_slice(&[GZIP_ID1, GZIP_ID2, GZIP_CM_DEFLATE, 0, 0, 0, 0, 0, 0, 255]);

    if data.is_empty() {
        // Final empty fixed-Huffman block: BFINAL=1, BTYPE=01, EOB (7 zero bits) -> 0x03, 0x00.
        out.extend_from_slice(&[0x03, 0x00]);
    } else {
        let deflate_fixed = compress_deflate_fixed_lz77(data);
        let stored_len = stored_deflate_len(data.len());
        if deflate_fixed.len() <= stored_len {
            out.extend_from_slice(&deflate_fixed);
        } else {
            append_stored_deflate_blocks(data, &mut out);
        }
    }

    let crc = crc32_ieee(data);
    let isize_u32 = data.len() as u32;
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&isize_u32.to_le_bytes());
    Ok(out)
}

fn skip_cstr(buf: &[u8], mut pos: usize) -> Result<usize, VuxError> {
    while pos < buf.len() {
        let b = buf[pos];
        pos += 1;
        if b == 0 {
            return Ok(pos);
        }
    }
    Err(VuxError::CorruptStream)
}

// ============================================================================
// RFC 1951 DEFLATE Decompressor
// ============================================================================

struct BitReader<'a> {
    bytes: &'a [u8],
    byte_pos: usize,
    bit_buf: u64,
    bit_count: u8,
}

impl<'a> BitReader<'a> {
    #[inline]
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            byte_pos: 0,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    #[inline]
    fn ensure_bits(&mut self, n: u8) -> Result<(), VuxError> {
        while self.bit_count < n {
            if self.byte_pos >= self.bytes.len() {
                return Err(VuxError::CorruptStream);
            }
            self.bit_buf |= (self.bytes[self.byte_pos] as u64) << self.bit_count;
            self.byte_pos += 1;
            self.bit_count += 8;
        }
        Ok(())
    }

    #[inline]
    fn read_bit(&mut self) -> Result<u32, VuxError> {
        self.ensure_bits(1)?;
        let bit = (self.bit_buf & 1) as u32;
        self.bit_buf >>= 1;
        self.bit_count -= 1;
        Ok(bit)
    }

    #[inline]
    fn read_bits(&mut self, n: u8) -> Result<u32, VuxError> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure_bits(n)?;
        let mask = (1u64 << n) - 1;
        let val = (self.bit_buf & mask) as u32;
        self.bit_buf >>= n;
        self.bit_count -= n;
        Ok(val)
    }

    #[inline]
    fn align_to_byte(&mut self) {
        let discard = self.bit_count & 7;
        if discard > 0 {
            self.bit_buf >>= discard;
            self.bit_count -= discard;
        }
    }

    fn read_aligned_bytes(&mut self, count: usize) -> Result<&'a [u8], VuxError> {
        self.align_to_byte();
        // Roll back whole unread bytes from bit_buf back into byte_pos.
        let buffered_bytes = (self.bit_count / 8) as usize;
        self.byte_pos -= buffered_bytes;
        self.bit_buf = 0;
        self.bit_count = 0;
        let end = self
            .byte_pos
            .checked_add(count)
            .ok_or(VuxError::CorruptStream)?;
        if end > self.bytes.len() {
            return Err(VuxError::CorruptStream);
        }
        let slice = &self.bytes[self.byte_pos..end];
        self.byte_pos = end;
        Ok(slice)
    }

    fn remaining_bytes(&mut self) -> &'a [u8] {
        self.align_to_byte();
        let buffered_bytes = (self.bit_count / 8) as usize;
        let start = self.byte_pos - buffered_bytes;
        &self.bytes[start..]
    }
}

struct CanonicalHuffman {
    counts: [u16; MAX_HUFF_BITS + 1],
    symbols: Vec<u16>,
}

impl CanonicalHuffman {
    fn from_lengths(lengths: &[u8]) -> Result<Self, VuxError> {
        let mut counts = [0u16; MAX_HUFF_BITS + 1];
        for &len in lengths {
            let l = len as usize;
            if l > MAX_HUFF_BITS {
                return Err(VuxError::CorruptStream);
            }
            counts[l] = counts[l].saturating_add(1);
        }

        // Check oversubscription via Kraft inequality.
        let mut left = 1i32;
        for &c in counts.iter().skip(1) {
            left <<= 1;
            left -= c as i32;
            if left < 0 {
                return Err(VuxError::CorruptStream);
            }
        }

        let mut offsets = [0u16; MAX_HUFF_BITS + 1];
        let mut total = 0u16;
        for len in 1..=MAX_HUFF_BITS {
            offsets[len] = total;
            total += counts[len];
        }

        let mut symbols = vec![0u16; total as usize];
        for (sym, &len) in lengths.iter().enumerate() {
            if len != 0 {
                let l = len as usize;
                let idx = offsets[l] as usize;
                offsets[l] += 1;
                symbols[idx] = sym as u16;
            }
        }

        Ok(Self { counts, symbols })
    }

    #[inline]
    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, VuxError> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..=MAX_HUFF_BITS {
            code |= reader.read_bit()? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                let pos = (index + (code - first)) as usize;
                return self.symbols.get(pos).copied().ok_or(VuxError::CorruptStream);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(VuxError::CorruptStream)
    }
}

fn fixed_huffman_trees() -> Result<(CanonicalHuffman, CanonicalHuffman), VuxError> {
    let mut lit_lens = [0u8; 288];
    for len in &mut lit_lens[0..=143] {
        *len = 8;
    }
    for len in &mut lit_lens[144..=255] {
        *len = 9;
    }
    for len in &mut lit_lens[256..=279] {
        *len = 7;
    }
    for len in &mut lit_lens[280..=287] {
        *len = 8;
    }
    let dist_lens = [5u8; 32];
    Ok((
        CanonicalHuffman::from_lengths(&lit_lens)?,
        CanonicalHuffman::from_lengths(&dist_lens)?,
    ))
}

fn dynamic_huffman_trees(
    reader: &mut BitReader<'_>,
) -> Result<(CanonicalHuffman, CanonicalHuffman), VuxError> {
    let hlit = reader.read_bits(5)? as usize + 257;
    let hdist = reader.read_bits(5)? as usize + 1;
    let hclen = reader.read_bits(4)? as usize + 4;
    if hlit > 286 || hdist > 32 || hclen > 19 {
        return Err(VuxError::CorruptStream);
    }

    let mut cl_lens = [0u8; 19];
    for &sym in &CL_ORDER[..hclen] {
        cl_lens[sym] = reader.read_bits(3)? as u8;
    }
    let cl_tree = CanonicalHuffman::from_lengths(&cl_lens)?;

    let total_lens = hlit + hdist;
    let mut lengths = Vec::with_capacity(total_lens);
    while lengths.len() < total_lens {
        let sym = cl_tree.decode(reader)?;
        match sym {
            0..=15 => lengths.push(sym as u8),
            16 => {
                let Some(&prev) = lengths.last() else {
                    return Err(VuxError::CorruptStream);
                };
                let rep = reader.read_bits(2)? as usize + 3;
                if lengths.len() + rep > total_lens {
                    return Err(VuxError::CorruptStream);
                }
                lengths.resize(lengths.len() + rep, prev);
            }
            17 => {
                let rep = reader.read_bits(3)? as usize + 3;
                if lengths.len() + rep > total_lens {
                    return Err(VuxError::CorruptStream);
                }
                lengths.resize(lengths.len() + rep, 0);
            }
            18 => {
                let rep = reader.read_bits(7)? as usize + 11;
                if lengths.len() + rep > total_lens {
                    return Err(VuxError::CorruptStream);
                }
                lengths.resize(lengths.len() + rep, 0);
            }
            _ => return Err(VuxError::CorruptStream),
        }
    }

    if lengths[256] == 0 {
        return Err(VuxError::CorruptStream);
    }

    let lit_tree = CanonicalHuffman::from_lengths(&lengths[..hlit])?;
    let dist_tree = CanonicalHuffman::from_lengths(&lengths[hlit..])?;
    Ok((lit_tree, dist_tree))
}

fn inflate_deflate_blocks(
    reader: &mut BitReader<'_>,
    out: &mut Vec<u8>,
    max_out_bytes: usize,
) -> Result<(), VuxError> {
    loop {
        let bfinal = reader.read_bit()?;
        let btype = reader.read_bits(2)?;
        match btype {
            0 => {
                let hdr = reader.read_aligned_bytes(4)?;
                let len = u16::from_le_bytes([hdr[0], hdr[1]]);
                let nlen = u16::from_le_bytes([hdr[2], hdr[3]]);
                if (len ^ nlen) != 0xFFFF {
                    return Err(VuxError::CorruptStream);
                }
                let len_usize = len as usize;
                let new_len = out
                    .len()
                    .checked_add(len_usize)
                    .ok_or(VuxError::ResourceLimitExceeded {
                        limit: max_out_bytes,
                        requested: usize::MAX,
                    })?;
                if new_len > max_out_bytes {
                    return Err(VuxError::ResourceLimitExceeded {
                        limit: max_out_bytes,
                        requested: new_len,
                    });
                }
                let raw = reader.read_aligned_bytes(len_usize)?;
                out.extend_from_slice(raw);
            }
            1 => {
                let (lit_tree, dist_tree) = fixed_huffman_trees()?;
                decode_huffman_block(reader, &lit_tree, &dist_tree, out, max_out_bytes)?;
            }
            2 => {
                let (lit_tree, dist_tree) = dynamic_huffman_trees(reader)?;
                decode_huffman_block(reader, &lit_tree, &dist_tree, out, max_out_bytes)?;
            }
            _ => return Err(VuxError::CorruptStream),
        }
        if bfinal == 1 {
            break;
        }
    }
    Ok(())
}

fn decode_huffman_block(
    reader: &mut BitReader<'_>,
    lit_tree: &CanonicalHuffman,
    dist_tree: &CanonicalHuffman,
    out: &mut Vec<u8>,
    max_out_bytes: usize,
) -> Result<(), VuxError> {
    loop {
        let sym = lit_tree.decode(reader)?;
        if sym < 256 {
            if out.len() >= max_out_bytes {
                return Err(VuxError::ResourceLimitExceeded {
                    limit: max_out_bytes,
                    requested: out.len() + 1,
                });
            }
            out.push(sym as u8);
        } else if sym == 256 {
            break;
        } else {
            let len_idx = (sym as usize).checked_sub(257).ok_or(VuxError::CorruptStream)?;
            if len_idx >= LEN_BASE.len() {
                return Err(VuxError::CorruptStream);
            }
            let extra_len = reader.read_bits(LEN_EXTRA[len_idx])? as usize;
            let match_len = LEN_BASE[len_idx] as usize + extra_len;

            let dist_sym = dist_tree.decode(reader)? as usize;
            if dist_sym >= DIST_BASE.len() {
                return Err(VuxError::CorruptStream);
            }
            let extra_dist = reader.read_bits(DIST_EXTRA[dist_sym])? as usize;
            let dist = DIST_BASE[dist_sym] as usize + extra_dist;
            if dist == 0 || dist > out.len() {
                return Err(VuxError::CorruptStream);
            }
            let new_len = out
                .len()
                .checked_add(match_len)
                .ok_or(VuxError::ResourceLimitExceeded {
                    limit: max_out_bytes,
                    requested: usize::MAX,
                })?;
            if new_len > max_out_bytes {
                return Err(VuxError::ResourceLimitExceeded {
                    limit: max_out_bytes,
                    requested: new_len,
                });
            }
            if dist == 1 {
                let b = out[out.len() - 1];
                out.resize(new_len, b);
            } else if dist >= match_len {
                let start = out.len() - dist;
                out.extend_from_within(start..start + match_len);
            } else {
                out.reserve(match_len);
                for _ in 0..match_len {
                    let b = out[out.len() - dist];
                    out.push(b);
                }
            }
        }
    }
    Ok(())
}

// ============================================================================
// RFC 1951 DEFLATE Compressor (LZ77 Hash Chain + Fixed Huffman / Stored)
// ============================================================================

struct BitWriter {
    bytes: Vec<u8>,
    bit_buf: u64,
    bit_count: u8,
}

impl BitWriter {
    fn with_capacity(cap: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(cap),
            bit_buf: 0,
            bit_count: 0,
        }
    }

    #[inline]
    fn write_bits(&mut self, val: u32, n: u8) {
        self.bit_buf |= (val as u64) << self.bit_count;
        self.bit_count += n;
        while self.bit_count >= 8 {
            self.bytes.push((self.bit_buf & 0xFF) as u8);
            self.bit_buf >>= 8;
            self.bit_count -= 8;
        }
    }

    /// Writes a Huffman code in MSB-first bit order (RFC 1951 §3.1.1).
    #[inline]
    fn write_huff_msb(&mut self, code: u16, len: u8) {
        let mut rev = 0u32;
        for i in 0..len {
            if ((code >> (len - 1 - i)) & 1) != 0 {
                rev |= 1u32 << i;
            }
        }
        self.write_bits(rev, len);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bit_count > 0 {
            self.bytes.push((self.bit_buf & 0xFF) as u8);
        }
        self.bytes
    }
}

#[inline]
fn fixed_lit_code(sym: u16) -> (u16, u8) {
    if sym <= 143 {
        (0b0011_0000 + sym, 8)
    } else if sym <= 255 {
        (0b1_1001_0000 + (sym - 144), 9)
    } else if sym <= 279 {
        (sym - 256, 7)
    } else {
        (0b1100_0000 + (sym - 280), 8)
    }
}

#[inline]
fn encode_length_symbol(len: usize) -> (u16, u8, u32) {
    for idx in (0..LEN_BASE.len()).rev() {
        let base = LEN_BASE[idx] as usize;
        if len >= base {
            return (257 + idx as u16, LEN_EXTRA[idx], (len - base) as u32);
        }
    }
    (257, 0, 0)
}

#[inline]
fn encode_dist_symbol(dist: usize) -> (u16, u8, u32) {
    for idx in (0..DIST_BASE.len()).rev() {
        let base = DIST_BASE[idx] as usize;
        if dist >= base {
            return (idx as u16, DIST_EXTRA[idx], (dist - base) as u32);
        }
    }
    (0, 0, 0)
}

#[inline]
fn hash3(a: u8, b: u8, c: u8) -> usize {
    let v = ((a as usize) << 10) ^ ((b as usize) << 5) ^ (c as usize);
    v & 0x7FFF
}

fn compress_deflate_fixed_lz77(data: &[u8]) -> Vec<u8> {
    const WINDOW: usize = 32_768;
    const HASH_BITS: usize = 32_768;
    const MAX_CHAIN: usize = 32;
    const MIN_MATCH: usize = 3;
    const MAX_MATCH: usize = 258;

    let mut bw = BitWriter::with_capacity(data.len() / 2 + 16);
    // BFINAL=1, BTYPE=01 (fixed Huffman)
    bw.write_bits(1, 1);
    bw.write_bits(1, 2);

    let n = data.len();
    let mut head = vec![u32::MAX; HASH_BITS];
    let mut prev = vec![u32::MAX; n];

    let mut pos = 0usize;
    while pos < n {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;

        if pos + MIN_MATCH <= n {
            let h = hash3(data[pos], data[pos + 1], data[pos + 2]);
            let mut cand = head[h];
            prev[pos] = cand;
            head[h] = pos as u32;
            let min_pos = pos.saturating_sub(WINDOW);
            let max_len = MAX_MATCH.min(n - pos);

            let mut steps = 0usize;
            while cand != u32::MAX && (cand as usize) >= min_pos && steps < MAX_CHAIN {
                let cpos = cand as usize;
                let mut mlen = 0usize;
                while mlen < max_len && data[cpos + mlen] == data[pos + mlen] {
                    mlen += 1;
                }
                if mlen >= MIN_MATCH && mlen > best_len {
                    best_len = mlen;
                    best_dist = pos - cpos;
                    if best_len == max_len {
                        break;
                    }
                }
                cand = prev[cpos];
                steps += 1;
            }
        }

        if best_len >= MIN_MATCH {
            let (lsym, lextra_bits, lextra_val) = encode_length_symbol(best_len);
            let (lcode, lbits) = fixed_lit_code(lsym);
            bw.write_huff_msb(lcode, lbits);
            if lextra_bits > 0 {
                bw.write_bits(lextra_val, lextra_bits);
            }

            let (dsym, dextra_bits, dextra_val) = encode_dist_symbol(best_dist);
            bw.write_huff_msb(dsym, 5);
            if dextra_bits > 0 {
                bw.write_bits(dextra_val, dextra_bits);
            }

            // Insert intermediate positions into hash table for denser matches.
            let end_insert = (pos + best_len).min(n.saturating_sub(2));
            for ip in (pos + 1)..end_insert {
                let h = hash3(data[ip], data[ip + 1], data[ip + 2]);
                prev[ip] = head[h];
                head[h] = ip as u32;
            }
            pos += best_len;
        } else {
            let (lcode, lbits) = fixed_lit_code(data[pos] as u16);
            bw.write_huff_msb(lcode, lbits);
            pos += 1;
        }
    }

    // End of block (256)
    let (eob_code, eob_bits) = fixed_lit_code(256);
    bw.write_huff_msb(eob_code, eob_bits);
    bw.finish()
}

fn stored_deflate_len(n: usize) -> usize {
    let blocks = n.div_ceil(65_535).max(1);
    blocks * 5 + n
}

fn append_stored_deflate_blocks(data: &[u8], out: &mut Vec<u8>) {
    let mut offset = 0usize;
    while offset < data.len() {
        let chunk = (data.len() - offset).min(65_535);
        let bfinal = if offset + chunk == data.len() { 1u8 } else { 0u8 };
        out.push(bfinal);
        let len_u16 = chunk as u16;
        let nlen_u16 = !len_u16;
        out.extend_from_slice(&len_u16.to_le_bytes());
        out.extend_from_slice(&nlen_u16.to_le_bytes());
        out.extend_from_slice(&data[offset..offset + chunk]);
        offset += chunk;
    }
}
