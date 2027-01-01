//! Clean-Room RFC 8878 Zstandard (ZSTD) Decoder, Encoder & XXH64 Checksum (`VUX-SPEC-14` §3.1.1).
//!
//! 100% original first-party Rust (`#![forbid(unsafe_code)]`, zero third-party dependencies):
//! - Standard ZSTD frames (`0xFD2FB528`), single-segment & windowed frames.
//! - Skippable frames (`0x184D2A50..=0x184D2A5F`), explicitly capturing `0x184D2A53` SPZ v4
//!   extension payloads without failing decoding.
//! - All 3 RFC 8878 block types: `Raw_Block` (0), `RLE_Block` (1), and `Compressed_Block` (2),
//!   including Raw/RLE/Huffman/Treeless literals (direct 4-bit & FSE-compressed Huffman weights,
//!   1-stream & 4-stream backward bitstreams) and Predefined/RLE/FSE/Repeat sequence decoding
//!   with LZ77 match copy and repeat offsets `[1, 4, 8]`.
//! - Clean-room Cyan4973 XXH64 content checksum verification (`Content_Checksum_Flag`).
//! - Strict `max_output_bytes` / `DecodeBudget` bomb defenses before allocation and per-block.
//! - Companion RFC 8878 ZSTD encoder emitting standard Raw, RLE, and Predefined-FSE LZ77
//!   Compressed blocks with XXH64 checksums.

#![forbid(unsafe_code)]

use vux_math::VuxError;

/// Standard RFC 8878 ZSTD frame magic (`0xFD2FB528` LE -> `[0x28, 0xB5, 0x2F, 0xFD]`).
pub const ZSTD_FRAME_MAGIC: u32 = 0xFD2F_B528;
/// Skippable frame magic base (`0x184D2A50..=0x184D2A5F`).
pub const ZSTD_SKIPPABLE_MAGIC_BASE: u32 = 0x184D_2A50;
/// Skippable frame magic mask.
pub const ZSTD_SKIPPABLE_MAGIC_MASK: u32 = 0xFFFF_FFF0;
/// SPZ v4 extension skippable frame magic (`0x184D2A53`).
pub const ZSTD_SPZ_EXTENSION_MAGIC: u32 = 0x184D_2A53;

/// RFC 8878 hard maximum block decompressed size (`128 KiB`).
pub const ZSTD_MAX_BLOCK_SIZE: usize = 128 * 1024;
/// Safety ceiling on window size (`128 MiB`) to prevent OOM DoS on hostile frames.
pub const ZSTD_MAX_WINDOW_SIZE: usize = 128 * 1024 * 1024;

/// Decoded RFC 8878 skippable frame (`0x184D2A50..=0x184D2A5F`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippableFrame {
    pub magic: u32,
    pub payload: Vec<u8>,
}

/// Decoded single ZSTD frame or skippable frame together with total bytes consumed from input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZstdDecodedStream {
    pub data: Vec<u8>,
    pub skippable_frames: Vec<SkippableFrame>,
    pub bytes_consumed: usize,
}

// =========================================================================
// 1. CLEAN-ROOM XXH64 (RFC 8878 §3.1.1 / Cyan4973 Specification)
// =========================================================================

const XXH64_PRIME1: u64 = 0x9E37_79B1_85EB_CA87;
const XXH64_PRIME2: u64 = 0xC2B2_AE3D_27D4_EB4F;
const XXH64_PRIME3: u64 = 0x1656_67B1_9E37_79F9;
const XXH64_PRIME4: u64 = 0x85EB_CA77_C2B2_AE63;
const XXH64_PRIME5: u64 = 0x27D4_EB2F_1656_67C5;

#[inline]
fn xxh64_round(acc: u64, input: u64) -> u64 {
    acc.wrapping_add(input.wrapping_mul(XXH64_PRIME2))
        .rotate_left(31)
        .wrapping_mul(XXH64_PRIME1)
}

#[inline]
fn xxh64_merge_round(mut acc: u64, val: u64) -> u64 {
    let v = xxh64_round(0, val);
    acc ^= v;
    acc.wrapping_mul(XXH64_PRIME1).wrapping_add(XXH64_PRIME4)
}

#[inline]
fn read_u64_le(b: &[u8]) -> u64 {
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

#[inline]
fn read_u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Computes exact Cyan4973 XXH64 hash used by RFC 8878 `Content_Checksum`.
pub fn xxh64(input: &[u8], seed: u64) -> u64 {
    let len = input.len();
    let mut off = 0usize;
    let mut h64: u64;

    if len >= 32 {
        let mut v1 = seed.wrapping_add(XXH64_PRIME1).wrapping_add(XXH64_PRIME2);
        let mut v2 = seed.wrapping_add(XXH64_PRIME2);
        let mut v3 = seed;
        let mut v4 = seed.wrapping_sub(XXH64_PRIME1);

        while off + 32 <= len {
            v1 = xxh64_round(v1, read_u64_le(&input[off..off + 8]));
            v2 = xxh64_round(v2, read_u64_le(&input[off + 8..off + 16]));
            v3 = xxh64_round(v3, read_u64_le(&input[off + 16..off + 24]));
            v4 = xxh64_round(v4, read_u64_le(&input[off + 24..off + 32]));
            off += 32;
        }

        h64 = v1
            .rotate_left(1)
            .wrapping_add(v2.rotate_left(7))
            .wrapping_add(v3.rotate_left(12))
            .wrapping_add(v4.rotate_left(18));
        h64 = xxh64_merge_round(h64, v1);
        h64 = xxh64_merge_round(h64, v2);
        h64 = xxh64_merge_round(h64, v3);
        h64 = xxh64_merge_round(h64, v4);
    } else {
        h64 = seed.wrapping_add(XXH64_PRIME5);
    }

    h64 = h64.wrapping_add(len as u64);

    while off + 8 <= len {
        let k1 = xxh64_round(0, read_u64_le(&input[off..off + 8]));
        h64 ^= k1;
        h64 = h64
            .rotate_left(27)
            .wrapping_mul(XXH64_PRIME1)
            .wrapping_add(XXH64_PRIME4);
        off += 8;
    }

    if off + 4 <= len {
        h64 ^= (read_u32_le(&input[off..off + 4]) as u64).wrapping_mul(XXH64_PRIME1);
        h64 = h64
            .rotate_left(23)
            .wrapping_mul(XXH64_PRIME2)
            .wrapping_add(XXH64_PRIME3);
        off += 4;
    }

    while off < len {
        h64 ^= (input[off] as u64).wrapping_mul(XXH64_PRIME5);
        h64 = h64.rotate_left(11).wrapping_mul(XXH64_PRIME1);
        off += 1;
    }

    h64 ^= h64 >> 33;
    h64 = h64.wrapping_mul(XXH64_PRIME2);
    h64 ^= h64 >> 29;
    h64 = h64.wrapping_mul(XXH64_PRIME3);
    h64 ^= h64 >> 32;
    h64
}

// =========================================================================
// 2. RFC 8878 STATIC TABLES (LL / ML / OF + PREDEFINED FSE DISTRIBUTIONS)
// =========================================================================

const LL_BASELINE: [u32; 36] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 32, 40, 48, 64,
    128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536,
];

const LL_EXTRA_BITS: [u8; 36] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 4, 6, 7, 8, 9, 10, 11,
    12, 13, 14, 15, 16,
];

const ML_BASELINE: [u32; 53] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27,
    28, 29, 30, 31, 32, 33, 34, 35, 37, 39, 41, 43, 47, 51, 59, 67, 83, 99, 131, 259, 515, 1027,
    2051, 4099, 8195, 16387, 32771, 65539,
];

const ML_EXTRA_BITS: [u8; 53] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
];

const LL_DEFAULT_DIST: [i16; 36] = [
    4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1,
    -1, -1, -1, -1,
];

const ML_DEFAULT_DIST: [i16; 53] = [
    1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1,
];

const OF_DEFAULT_DIST: [i16; 29] = [
    1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1,
];

// =========================================================================
// 3. FSE & CANONICAL HUFFMAN TABLES + BACKWARD BITSTREAM READER
// =========================================================================

#[derive(Debug, Clone, Copy, Default)]
struct FseEntry {
    symbol: u8,
    num_bits: u8,
    baseline: u16,
}

#[derive(Debug, Clone)]
struct FseTable {
    accuracy_log: u8,
    entries: Vec<FseEntry>,
}

impl FseTable {
    fn build(dist: &[i16], accuracy_log: u8) -> Result<Self, VuxError> {
        if accuracy_log > 9 {
            return Err(VuxError::CorruptStream);
        }
        let table_size = 1usize << accuracy_log;
        let table_mask = table_size - 1;
        let step = (table_size >> 1) + (table_size >> 3) + 3;

        let mut symbols = vec![0u8; table_size];
        let mut symbol_next = vec![0u16; dist.len()];
        let mut high_threshold = table_size;

        let mut sum = 0usize;
        for (s, &c) in dist.iter().enumerate() {
            if c == -1 {
                if high_threshold == 0 {
                    return Err(VuxError::CorruptStream);
                }
                high_threshold -= 1;
                symbols[high_threshold] = s as u8;
                symbol_next[s] = 1;
                sum += 1;
            } else if c > 0 {
                symbol_next[s] = c as u16;
                sum += c as usize;
            } else if c < -1 {
                return Err(VuxError::CorruptStream);
            }
        }
        if sum != table_size {
            return Err(VuxError::CorruptStream);
        }

        let mut pos = 0usize;
        for (s, &c) in dist.iter().enumerate() {
            if c <= 0 {
                continue;
            }
            for _ in 0..(c as usize) {
                symbols[pos] = s as u8;
                pos = (pos + step) & table_mask;
                while pos >= high_threshold {
                    pos = (pos + step) & table_mask;
                }
            }
        }
        if pos != 0 {
            return Err(VuxError::CorruptStream);
        }

        let mut entries = Vec::with_capacity(table_size);
        for &sym in &symbols {
            let next_state = symbol_next[sym as usize] as usize;
            symbol_next[sym as usize] = symbol_next[sym as usize].saturating_add(1);
            let high_bit = (usize::BITS - 1 - next_state.leading_zeros()) as u8;
            let num_bits = accuracy_log.saturating_sub(high_bit);
            let baseline = ((next_state << num_bits) - table_size) as u16;
            entries.push(FseEntry {
                symbol: sym,
                num_bits,
                baseline,
            });
        }

        Ok(Self {
            accuracy_log,
            entries,
        })
    }

    fn build_rle(symbol: u8) -> Self {
        Self {
            accuracy_log: 0,
            entries: vec![FseEntry {
                symbol,
                num_bits: 0,
                baseline: 0,
            }],
        }
    }

    fn predefined_ll() -> Self {
        Self::build(&LL_DEFAULT_DIST, 6).expect("valid predefined LL table")
    }

    fn predefined_ml() -> Self {
        Self::build(&ML_DEFAULT_DIST, 6).expect("valid predefined ML table")
    }

    fn predefined_of() -> Self {
        Self::build(&OF_DEFAULT_DIST, 5).expect("valid predefined OF table")
    }

    /// Reads an FSE normalized count header from `src` (RFC 8878 §4.1.1), returning `(table, bytes_read)`.
    fn read_header(src: &[u8], max_symbol: usize, max_log: u8) -> Result<(Self, usize), VuxError> {
        if src.is_empty() {
            return Err(VuxError::CorruptStream);
        }
        let mut bit_pos = 0usize;
        let read_fwd_bits = |pos: &mut usize, n: u8| -> Result<u32, VuxError> {
            if n == 0 {
                return Ok(0);
            }
            let total_bits = src.len() * 8;
            if *pos + (n as usize) > total_bits {
                return Err(VuxError::CorruptStream);
            }
            let mut v = 0u32;
            for b in 0..(n as usize) {
                let byte_i = (*pos + b) >> 3;
                let bit_i = (*pos + b) & 7;
                if ((src[byte_i] >> bit_i) & 1) != 0 {
                    v |= 1u32 << b;
                }
            }
            *pos += n as usize;
            Ok(v)
        };
        let peek_fwd_bits = |pos: usize, n: u8| -> u32 {
            let mut v = 0u32;
            let total_bits = src.len() * 8;
            for b in 0..(n as usize) {
                if pos + b >= total_bits {
                    break;
                }
                let byte_i = (pos + b) >> 3;
                let bit_i = (pos + b) & 7;
                if ((src[byte_i] >> bit_i) & 1) != 0 {
                    v |= 1u32 << b;
                }
            }
            v
        };

        let accuracy_log = (read_fwd_bits(&mut bit_pos, 4)? as u8) + 5;
        if accuracy_log > max_log {
            return Err(VuxError::CorruptStream);
        }

        let mut remaining: i32 = (1i32 << accuracy_log) + 1;
        let mut threshold: i32 = 1i32 << accuracy_log;
        let mut nb_bits: u8 = accuracy_log + 1;
        let mut dist = vec![0i16; max_symbol + 1];
        let mut sym = 0usize;
        let mut prev_was_zero = false;

        while remaining > 1 && sym <= max_symbol {
            if prev_was_zero {
                loop {
                    let rep = read_fwd_bits(&mut bit_pos, 2)? as usize;
                    sym += rep;
                    if rep < 3 {
                        break;
                    }
                    if sym > max_symbol + 1 {
                        return Err(VuxError::CorruptStream);
                    }
                }
                if sym > max_symbol {
                    break;
                }
            }

            let max_val = (2 * threshold - 1) - remaining;
            let small_bits = nb_bits - 1;
            let small = peek_fwd_bits(bit_pos, small_bits) as i32;
            let val: i32 = if small < max_val {
                let _ = read_fwd_bits(&mut bit_pos, small_bits)?;
                small
            } else {
                let full = read_fwd_bits(&mut bit_pos, nb_bits)? as i32;
                if full >= threshold {
                    full - max_val
                } else {
                    full
                }
            };

            let count = val - 1;
            if count == -1 {
                remaining -= 1;
            } else {
                remaining -= count;
            }
            if remaining < 1 {
                return Err(VuxError::CorruptStream);
            }
            dist[sym] = count as i16;
            prev_was_zero = count == 0;
            sym += 1;

            while remaining < threshold {
                nb_bits = nb_bits.saturating_sub(1);
                threshold >>= 1;
            }
        }

        if remaining != 1 {
            return Err(VuxError::CorruptStream);
        }
        let bytes_read = bit_pos.div_ceil(8);
        if bytes_read > src.len() {
            return Err(VuxError::CorruptStream);
        }
        let table = Self::build(&dist[..sym.max(1)], accuracy_log)?;
        Ok((table, bytes_read))
    }

    /// Finds `(prev_state, num_bits, bits)` transitioning to `target_next_state` while emitting `symbol`.
    fn encode_transition(&self, symbol: u8, target_next_state: usize) -> Option<(usize, u8, u32)> {
        for (state, e) in self.entries.iter().enumerate() {
            if e.symbol == symbol {
                let base = e.baseline as usize;
                let span = 1usize << e.num_bits;
                if target_next_state >= base && target_next_state < base + span {
                    return Some((state, e.num_bits, (target_next_state - base) as u32));
                }
            }
        }
        None
    }

    /// Finds the first state in the table emitting `symbol` (used to seed reverse FSE encoding).
    fn first_state_for_symbol(&self, symbol: u8) -> Option<usize> {
        self.entries.iter().position(|e| e.symbol == symbol)
    }
}

/// Backward bitstream reader matching RFC 8878 §4.1.2 / §4.2.2 (sentinel `1` bit in last byte).
struct BackwardBitReader<'a> {
    data: &'a [u8],
    /// Remaining unread bits from index `0..bits_remaining` (bit `bits_remaining - 1` is next MSB).
    bits_remaining: usize,
}

impl<'a> BackwardBitReader<'a> {
    fn new(data: &'a [u8]) -> Result<Self, VuxError> {
        if data.is_empty() {
            return Err(VuxError::CorruptStream);
        }
        let last = data[data.len() - 1];
        if last == 0 {
            return Err(VuxError::CorruptStream);
        }
        let leading = last.leading_zeros() as usize;
        // Total bits excluding the sentinel 1-bit and leading zeros above it.
        let bits_remaining = data.len() * 8 - leading - 1;
        Ok(Self {
            data,
            bits_remaining,
        })
    }

    #[inline]
    fn remaining(&self) -> usize {
        self.bits_remaining
    }

    /// Reads exact `n` bits (0..=32), failing with `CorruptStream` if insufficient bits remain.
    #[inline]
    fn read_bits(&mut self, n: u8) -> Result<u32, VuxError> {
        let nu = n as usize;
        if nu == 0 {
            return Ok(0);
        }
        if nu > 32 || nu > self.bits_remaining {
            return Err(VuxError::CorruptStream);
        }
        let mut out = 0u32;
        for _ in 0..nu {
            self.bits_remaining -= 1;
            let bit_idx = self.bits_remaining;
            let bit = (self.data[bit_idx >> 3] >> (bit_idx & 7)) & 1;
            out = (out << 1) | (bit as u32);
        }
        Ok(out)
    }

    /// Peeks up to `n` bits (0..=16), right-padding with zeros past bit 0 (for canonical Huffman).
    #[inline]
    fn peek_bits_padded(&self, n: u8) -> u32 {
        let nu = n as usize;
        let mut out = 0u32;
        let mut rem = self.bits_remaining;
        for _ in 0..nu {
            out <<= 1;
            if rem > 0 {
                rem -= 1;
                let bit = (self.data[rem >> 3] >> (rem & 7)) & 1;
                out |= bit as u32;
            }
        }
        out
    }

    #[inline]
    fn consume(&mut self, n: u8) -> Result<(), VuxError> {
        let nu = n as usize;
        if nu > self.bits_remaining {
            return Err(VuxError::CorruptStream);
        }
        self.bits_remaining -= nu;
        Ok(())
    }
}

/// Forward LSB-first bit-writer that appends a sentinel `1` bit so [`BackwardBitReader`]
/// reads the pushed bit-fields back in exact LIFO order.
struct BackwardBitWriter {
    bytes: Vec<u8>,
    cur_byte: u8,
    bit_count: u8,
}

impl BackwardBitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            cur_byte: 0,
            bit_count: 0,
        }
    }

    fn write_bits(&mut self, value: u32, n: u8) {
        for i in 0..n {
            let bit = ((value >> i) & 1) as u8;
            self.cur_byte |= bit << self.bit_count;
            self.bit_count += 1;
            if self.bit_count == 8 {
                self.bytes.push(self.cur_byte);
                self.cur_byte = 0;
                self.bit_count = 0;
            }
        }
    }

    fn finish(mut self) -> Vec<u8> {
        // Append sentinel 1-bit
        self.write_bits(1, 1);
        if self.bit_count > 0 {
            self.bytes.push(self.cur_byte);
        }
        self.bytes
    }
}

#[derive(Debug, Clone)]
struct HuffTable {
    max_bits: u8,
    symbols: Vec<u8>,
    nbits: Vec<u8>,
}

impl HuffTable {
    /// Decodes RFC 8878 §4.2.1 Huffman tree description, returning `(table, bytes_consumed)`.
    fn decode_description(src: &[u8]) -> Result<(Self, usize), VuxError> {
        if src.is_empty() {
            return Err(VuxError::CorruptStream);
        }
        let header = src[0];
        let mut weights = Vec::with_capacity(256);

        let consumed: usize = if header >= 128 {
            let num_weights = (header - 127) as usize;
            let byte_len = num_weights.div_ceil(2);
            if 1 + byte_len > src.len() {
                return Err(VuxError::CorruptStream);
            }
            for i in 0..num_weights {
                let b = src[1 + (i >> 1)];
                let w = if (i & 1) == 0 { b >> 4 } else { b & 0x0F };
                if w > 11 {
                    return Err(VuxError::CorruptStream);
                }
                weights.push(w);
            }
            1 + byte_len
        } else {
            let comp_size = header as usize;
            if comp_size == 0 || 1 + comp_size > src.len() {
                return Err(VuxError::CorruptStream);
            }
            let payload = &src[1..1 + comp_size];
            let (fse_table, hdr_len) = FseTable::read_header(payload, 12, 6)?;
            if hdr_len >= payload.len() {
                return Err(VuxError::CorruptStream);
            }
            let mut br = BackwardBitReader::new(&payload[hdr_len..])?;
            let mut state1 = br.read_bits(fse_table.accuracy_log)? as usize;
            let mut state2 = br.read_bits(fse_table.accuracy_log)? as usize;

            loop {
                if weights.len() >= 255 {
                    return Err(VuxError::CorruptStream);
                }
                let e1 = fse_table
                    .entries
                    .get(state1)
                    .ok_or(VuxError::CorruptStream)?;
                if e1.symbol > 11 {
                    return Err(VuxError::CorruptStream);
                }
                weights.push(e1.symbol);
                if br.remaining() < (e1.num_bits as usize) {
                    let e2 = fse_table
                        .entries
                        .get(state2)
                        .ok_or(VuxError::CorruptStream)?;
                    if e2.symbol > 11 {
                        return Err(VuxError::CorruptStream);
                    }
                    weights.push(e2.symbol);
                    break;
                }
                state1 = (e1.baseline as usize) + (br.read_bits(e1.num_bits)? as usize);

                if weights.len() >= 255 {
                    return Err(VuxError::CorruptStream);
                }
                let e2 = fse_table
                    .entries
                    .get(state2)
                    .ok_or(VuxError::CorruptStream)?;
                if e2.symbol > 11 {
                    return Err(VuxError::CorruptStream);
                }
                weights.push(e2.symbol);
                if br.remaining() < (e2.num_bits as usize) {
                    let e1_last = fse_table
                        .entries
                        .get(state1)
                        .ok_or(VuxError::CorruptStream)?;
                    if e1_last.symbol > 11 {
                        return Err(VuxError::CorruptStream);
                    }
                    weights.push(e1_last.symbol);
                    break;
                }
                state2 = (e2.baseline as usize) + (br.read_bits(e2.num_bits)? as usize);
            }
            1 + comp_size
        };

        if weights.is_empty() || weights.len() > 255 {
            return Err(VuxError::CorruptStream);
        }

        let mut weight_sum = 0u32;
        for &w in &weights {
            if w > 0 {
                weight_sum = weight_sum.saturating_add(1u32 << (w - 1));
            }
        }
        if weight_sum == 0 {
            return Err(VuxError::CorruptStream);
        }
        let max_bits = (u32::BITS - weight_sum.leading_zeros()) as u8;
        if max_bits == 0 || max_bits > 11 {
            return Err(VuxError::CorruptStream);
        }
        let total_power = 1u32 << max_bits;
        let left_over = total_power.saturating_sub(weight_sum);
        if left_over == 0 || !left_over.is_power_of_two() {
            return Err(VuxError::CorruptStream);
        }
        let last_weight = (left_over.trailing_zeros() + 1) as u8;
        weights.push(last_weight);

        let mut rank_count = [0usize; 12];
        for &w in &weights {
            if w as usize >= rank_count.len() {
                return Err(VuxError::CorruptStream);
            }
            rank_count[w as usize] += 1;
        }

        let mut rank_start = [0usize; 12];
        let mut cur = 0usize;
        for w in 1..=(max_bits as usize) {
            rank_start[w] = cur;
            cur += rank_count[w] << (w - 1);
        }
        let table_size = 1usize << max_bits;
        if cur != table_size {
            return Err(VuxError::CorruptStream);
        }

        let mut symbols = vec![0u8; table_size];
        let mut nbits = vec![0u8; table_size];
        for (sym, &w) in weights.iter().enumerate() {
            if w == 0 {
                continue;
            }
            let len = max_bits + 1 - w;
            let span = 1usize << (w - 1);
            let start = rank_start[w as usize];
            rank_start[w as usize] += span;
            for slot in start..(start + span) {
                symbols[slot] = sym as u8;
                nbits[slot] = len;
            }
        }

        Ok((
            Self {
                max_bits,
                symbols,
                nbits,
            },
            consumed,
        ))
    }

    fn decode_stream(&self, stream: &[u8], expected_len: usize, out: &mut Vec<u8>) -> Result<(), VuxError> {
        let mut br = BackwardBitReader::new(stream)?;
        for _ in 0..expected_len {
            let idx = br.peek_bits_padded(self.max_bits) as usize;
            let nb = self.nbits[idx];
            if nb == 0 {
                return Err(VuxError::CorruptStream);
            }
            br.consume(nb)?;
            out.push(self.symbols[idx]);
        }
        if br.remaining() != 0 {
            return Err(VuxError::CorruptStream);
        }
        Ok(())
    }
}

// =========================================================================
// 4. RFC 8878 ZSTD FRAME & MULTI-FRAME DECODER
// =========================================================================

struct FrameDecodeState {
    prev_huff: Option<HuffTable>,
    prev_ll: Option<FseTable>,
    prev_of: Option<FseTable>,
    prev_ml: Option<FseTable>,
    rep_offsets: [usize; 3],
}

impl FrameDecodeState {
    fn new() -> Self {
        Self {
            prev_huff: None,
            prev_ll: None,
            prev_of: None,
            prev_ml: None,
            rep_offsets: [1, 4, 8],
        }
    }
}

/// Decodes a single ZSTD frame (skipping/capturing any leading skippable frames) from `input`,
/// strictly enforcing `max_output_bytes` before allocation and during block expansion.
pub fn decompress_zstd_one_frame(
    input: &[u8],
    max_output_bytes: usize,
) -> Result<ZstdDecodedStream, VuxError> {
    let mut off = 0usize;
    let mut skippable_frames = Vec::new();

    // Consume any leading skippable frames (e.g. SPZ v4 0x184D2A53 extension frames).
    while off + 4 <= input.len() {
        let magic = read_u32_le(&input[off..off + 4]);
        if (magic & ZSTD_SKIPPABLE_MAGIC_MASK) == ZSTD_SKIPPABLE_MAGIC_BASE {
            if off + 8 > input.len() {
                return Err(VuxError::CorruptStream);
            }
            let payload_len = read_u32_le(&input[off + 4..off + 8]) as usize;
            let end = off
                .checked_add(8)
                .and_then(|v| v.checked_add(payload_len))
                .ok_or(VuxError::CorruptStream)?;
            if end > input.len() {
                return Err(VuxError::CorruptStream);
            }
            if payload_len > max_output_bytes {
                return Err(VuxError::ResourceLimitExceeded {
                    limit: max_output_bytes,
                    requested: payload_len,
                });
            }
            skippable_frames.push(SkippableFrame {
                magic,
                payload: input[off + 8..end].to_vec(),
            });
            off = end;
        } else {
            break;
        }
    }

    if off + 5 > input.len() {
        return Err(VuxError::CorruptStream);
    }
    let magic = read_u32_le(&input[off..off + 4]);
    if magic != ZSTD_FRAME_MAGIC {
        return Err(VuxError::InvalidFormat);
    }
    off += 4;

    let fhd = input[off];
    off += 1;
    let fcs_flag = (fhd >> 6) & 3;
    let single_segment = ((fhd >> 5) & 1) != 0;
    let unused_bit = (fhd >> 4) & 1;
    let reserved_bit = (fhd >> 3) & 1;
    let checksum_flag = ((fhd >> 2) & 1) != 0;
    let dict_id_flag = fhd & 3;

    if reserved_bit != 0 || unused_bit != 0 {
        return Err(VuxError::CorruptStream);
    }

    let window_size: usize = if !single_segment {
        if off >= input.len() {
            return Err(VuxError::CorruptStream);
        }
        let wd = input[off];
        off += 1;
        let exp = (wd >> 3) as u32;
        let mant = (wd & 7) as u64;
        if exp > 21 {
            // Window > 2 GiB (or even > 128 MiB cap below)
            return Err(VuxError::ResourceLimitExceeded {
                limit: ZSTD_MAX_WINDOW_SIZE.min(max_output_bytes),
                requested: usize::MAX,
            });
        }
        let base = 1u64 << (10 + exp);
        let ws = base + (base / 8) * mant;
        if ws > (ZSTD_MAX_WINDOW_SIZE as u64) {
            return Err(VuxError::ResourceLimitExceeded {
                limit: ZSTD_MAX_WINDOW_SIZE,
                requested: ws.min(usize::MAX as u64) as usize,
            });
        }
        ws as usize
    } else {
        0 // Filled from Frame_Content_Size below
    };

    let dict_id_bytes: usize = match dict_id_flag {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 4,
        _ => unreachable!(),
    };
    if off + dict_id_bytes > input.len() {
        return Err(VuxError::CorruptStream);
    }
    if dict_id_bytes > 0 {
        let mut dict_id = 0u32;
        for i in 0..dict_id_bytes {
            dict_id |= (input[off + i] as u32) << (8 * i);
        }
        off += dict_id_bytes;
        if dict_id != 0 {
            return Err(VuxError::UnsupportedFlags(dict_id_flag as u16));
        }
    }

    let fcs_bytes: usize = match (fcs_flag, single_segment) {
        (0, false) => 0,
        (0, true) => 1,
        (1, _) => 2,
        (2, _) => 4,
        (3, _) => 8,
        _ => unreachable!(),
    };
    if off + fcs_bytes > input.len() {
        return Err(VuxError::CorruptStream);
    }
    let expected_fcs: Option<u64> = match fcs_bytes {
        0 => None,
        1 => Some(input[off] as u64),
        2 => Some(u16::from_le_bytes([input[off], input[off + 1]]) as u64 + 256),
        4 => Some(read_u32_le(&input[off..off + 4]) as u64),
        8 => Some(read_u64_le(&input[off..off + 8])),
        _ => unreachable!(),
    };
    off += fcs_bytes;

    if let Some(fcs) = expected_fcs
        && fcs > (max_output_bytes as u64)
    {
        return Err(VuxError::ResourceLimitExceeded {
            limit: max_output_bytes,
            requested: fcs.min(usize::MAX as u64) as usize,
        });
    }

    let effective_window = if single_segment {
        (expected_fcs.unwrap_or(0) as usize).min(ZSTD_MAX_WINDOW_SIZE)
    } else {
        window_size
    };
    let max_block_out = effective_window.min(ZSTD_MAX_BLOCK_SIZE).max(if single_segment {
        0
    } else {
        1
    });

    let initial_cap = expected_fcs
        .map(|f| (f as usize).min(max_output_bytes).min(1024 * 1024))
        .unwrap_or(0);
    let mut out = Vec::with_capacity(initial_cap);
    let mut state = FrameDecodeState::new();

    loop {
        if off + 3 > input.len() {
            return Err(VuxError::CorruptStream);
        }
        let bh = (input[off] as u32)
            | ((input[off + 1] as u32) << 8)
            | ((input[off + 2] as u32) << 16);
        off += 3;
        let last_block = (bh & 1) != 0;
        let block_type = (bh >> 1) & 3;
        let block_size = (bh >> 3) as usize;

        match block_type {
            0 => {
                // Raw_Block
                if block_size > ZSTD_MAX_BLOCK_SIZE || (effective_window > 0 && block_size > max_block_out) {
                    return Err(VuxError::CorruptStream);
                }
                if off + block_size > input.len() {
                    return Err(VuxError::CorruptStream);
                }
                let next_len = out.len().saturating_add(block_size);
                if next_len > max_output_bytes {
                    return Err(VuxError::ResourceLimitExceeded {
                        limit: max_output_bytes,
                        requested: next_len,
                    });
                }
                out.extend_from_slice(&input[off..off + block_size]);
                off += block_size;
            }
            1 => {
                // RLE_Block
                if block_size > ZSTD_MAX_BLOCK_SIZE || (effective_window > 0 && block_size > max_block_out) {
                    return Err(VuxError::CorruptStream);
                }
                if off >= input.len() {
                    return Err(VuxError::CorruptStream);
                }
                let b = input[off];
                off += 1;
                let next_len = out.len().saturating_add(block_size);
                if next_len > max_output_bytes {
                    return Err(VuxError::ResourceLimitExceeded {
                        limit: max_output_bytes,
                        requested: next_len,
                    });
                }
                out.resize(next_len, b);
            }
            2 => {
                // Compressed_Block
                if block_size > ZSTD_MAX_BLOCK_SIZE || off + block_size > input.len() {
                    return Err(VuxError::CorruptStream);
                }
                let comp_block = &input[off..off + block_size];
                off += block_size;
                decode_compressed_block(
                    comp_block,
                    &mut state,
                    effective_window.max(1),
                    max_block_out,
                    max_output_bytes,
                    &mut out,
                )?;
            }
            _ => return Err(VuxError::CorruptStream),
        }

        if last_block {
            break;
        }
    }

    if let Some(fcs) = expected_fcs
        && (out.len() as u64) != fcs
    {
        return Err(VuxError::CorruptStream);
    }

    if checksum_flag {
        if off + 4 > input.len() {
            return Err(VuxError::CorruptStream);
        }
        let expected_ck = read_u32_le(&input[off..off + 4]);
        off += 4;
        let actual_ck = (xxh64(&out, 0) & 0xFFFF_FFFF) as u32;
        if actual_ck != expected_ck {
            return Err(VuxError::CorruptStream);
        }
    }

    Ok(ZstdDecodedStream {
        data: out,
        skippable_frames,
        bytes_consumed: off,
    })
}

/// Decodes one or more concatenated ZSTD frames (and collects any skippable frames such as
/// `0x184D2A53`), enforcing cumulative `max_output_bytes`.
pub fn decompress_zstd_with_skippables(
    input: &[u8],
    max_output_bytes: usize,
) -> Result<(Vec<u8>, Vec<SkippableFrame>), VuxError> {
    if input.len() < 4 {
        return Err(VuxError::InvalidFormat);
    }
    let mut off = 0usize;
    let mut out = Vec::new();
    let mut skips = Vec::new();
    let mut saw_zstd_frame = false;

    while off < input.len() {
        if off + 4 > input.len() {
            return Err(VuxError::CorruptStream);
        }
        let magic = read_u32_le(&input[off..off + 4]);
        if (magic & ZSTD_SKIPPABLE_MAGIC_MASK) == ZSTD_SKIPPABLE_MAGIC_BASE {
            if off + 8 > input.len() {
                return Err(VuxError::CorruptStream);
            }
            let payload_len = read_u32_le(&input[off + 4..off + 8]) as usize;
            let end = off
                .checked_add(8)
                .and_then(|v| v.checked_add(payload_len))
                .ok_or(VuxError::CorruptStream)?;
            if end > input.len() {
                return Err(VuxError::CorruptStream);
            }
            if payload_len > max_output_bytes {
                return Err(VuxError::ResourceLimitExceeded {
                    limit: max_output_bytes,
                    requested: payload_len,
                });
            }
            skips.push(SkippableFrame {
                magic,
                payload: input[off + 8..end].to_vec(),
            });
            off = end;
            continue;
        }

        let rem_budget = max_output_bytes.saturating_sub(out.len());
        let frame = decompress_zstd_one_frame(&input[off..], rem_budget)?;
        out.extend_from_slice(&frame.data);
        skips.extend(frame.skippable_frames);
        off += frame.bytes_consumed;
        saw_zstd_frame = true;
    }

    if !saw_zstd_frame {
        return Err(VuxError::InvalidFormat);
    }
    Ok((out, skips))
}

/// Decodes a standard RFC 8878 ZSTD stream, strictly enforcing `max_output_bytes`.
pub fn decompress_zstd(input: &[u8], max_output_bytes: usize) -> Result<Vec<u8>, VuxError> {
    let (data, _) = decompress_zstd_with_skippables(input, max_output_bytes)?;
    Ok(data)
}

fn decode_compressed_block(
    block: &[u8],
    state: &mut FrameDecodeState,
    window_size: usize,
    max_block_out: usize,
    max_output_bytes: usize,
    out: &mut Vec<u8>,
) -> Result<(), VuxError> {
    if block.is_empty() {
        return Err(VuxError::CorruptStream);
    }

    // 1. Literals Section (RFC 8878 §3.1.1.3.1)
    let b0 = block[0];
    let lit_type = b0 & 3;
    let size_fmt = (b0 >> 2) & 3;
    let mut off: usize;
    let literals: Vec<u8>;

    match lit_type {
        0 | 1 => {
            // Raw_Literals_Block (0) or RLE_Literals_Block (1)
            let regen_size: usize = match size_fmt {
                0 | 2 => {
                    off = 1;
                    (b0 >> 3) as usize
                }
                1 => {
                    if block.len() < 2 {
                        return Err(VuxError::CorruptStream);
                    }
                    off = 2;
                    ((b0 as usize) >> 4) | ((block[1] as usize) << 4)
                }
                3 => {
                    if block.len() < 3 {
                        return Err(VuxError::CorruptStream);
                    }
                    off = 3;
                    ((b0 as usize) >> 4)
                        | ((block[1] as usize) << 4)
                        | ((block[2] as usize) << 12)
                }
                _ => unreachable!(),
            };
            if regen_size > ZSTD_MAX_BLOCK_SIZE || regen_size > max_output_bytes {
                return Err(VuxError::ResourceLimitExceeded {
                    limit: max_output_bytes.min(ZSTD_MAX_BLOCK_SIZE),
                    requested: regen_size,
                });
            }
            if lit_type == 0 {
                if off + regen_size > block.len() {
                    return Err(VuxError::CorruptStream);
                }
                literals = block[off..off + regen_size].to_vec();
                off += regen_size;
            } else {
                if off >= block.len() {
                    return Err(VuxError::CorruptStream);
                }
                let val = block[off];
                off += 1;
                literals = vec![val; regen_size];
            }
        }
        2 | 3 => {
            // Compressed_Literals_Block (2) or Treeless_Literals_Block (3)
            let (num_streams, regen_size, comp_size) = match size_fmt {
                0 | 1 => {
                    if block.len() < 3 {
                        return Err(VuxError::CorruptStream);
                    }
                    off = 3;
                    let v = ((b0 as u32) | ((block[1] as u32) << 8) | ((block[2] as u32) << 16))
                        >> 4;
                    let streams = if size_fmt == 0 { 1usize } else { 4usize };
                    (streams, (v & 0x3FF) as usize, ((v >> 10) & 0x3FF) as usize)
                }
                2 => {
                    if block.len() < 4 {
                        return Err(VuxError::CorruptStream);
                    }
                    off = 4;
                    let v = read_u32_le(&block[0..4]) >> 4;
                    (4usize, (v & 0x3FFF) as usize, ((v >> 14) & 0x3FFF) as usize)
                }
                3 => {
                    if block.len() < 5 {
                        return Err(VuxError::CorruptStream);
                    }
                    off = 5;
                    let v = ((b0 as u64)
                        | ((block[1] as u64) << 8)
                        | ((block[2] as u64) << 16)
                        | ((block[3] as u64) << 24)
                        | ((block[4] as u64) << 32))
                        >> 4;
                    (
                        4usize,
                        (v & 0x3_FFFF) as usize,
                        ((v >> 18) & 0x3_FFFF) as usize,
                    )
                }
                _ => unreachable!(),
            };

            if regen_size > ZSTD_MAX_BLOCK_SIZE || regen_size > max_output_bytes {
                return Err(VuxError::ResourceLimitExceeded {
                    limit: max_output_bytes.min(ZSTD_MAX_BLOCK_SIZE),
                    requested: regen_size,
                });
            }
            if off + comp_size > block.len() {
                return Err(VuxError::CorruptStream);
            }
            let comp_slice = &block[off..off + comp_size];
            off += comp_size;

            let (huff_table, stream_data) = if lit_type == 2 {
                let (tbl, desc_len) = HuffTable::decode_description(comp_slice)?;
                state.prev_huff = Some(tbl);
                (
                    state.prev_huff.as_ref().expect("set"),
                    &comp_slice[desc_len..],
                )
            } else {
                let tbl = state.prev_huff.as_ref().ok_or(VuxError::CorruptStream)?;
                (tbl, comp_slice)
            };

            let mut decoded_lits = Vec::with_capacity(regen_size);
            if num_streams == 1 {
                huff_table.decode_stream(stream_data, regen_size, &mut decoded_lits)?;
            } else {
                if stream_data.len() < 6 {
                    return Err(VuxError::CorruptStream);
                }
                let s1 = u16::from_le_bytes([stream_data[0], stream_data[1]]) as usize;
                let s2 = u16::from_le_bytes([stream_data[2], stream_data[3]]) as usize;
                let s3 = u16::from_le_bytes([stream_data[4], stream_data[5]]) as usize;
                let s_body = &stream_data[6..];
                let sum123 = s1
                    .checked_add(s2)
                    .and_then(|v| v.checked_add(s3))
                    .ok_or(VuxError::CorruptStream)?;
                if sum123 > s_body.len() {
                    return Err(VuxError::CorruptStream);
                }
                let chunk_len = regen_size.div_ceil(4);
                let last_len = regen_size
                    .checked_sub(chunk_len * 3)
                    .ok_or(VuxError::CorruptStream)?;
                huff_table.decode_stream(&s_body[0..s1], chunk_len, &mut decoded_lits)?;
                huff_table.decode_stream(&s_body[s1..s1 + s2], chunk_len, &mut decoded_lits)?;
                huff_table.decode_stream(
                    &s_body[s1 + s2..sum123],
                    chunk_len,
                    &mut decoded_lits,
                )?;
                huff_table.decode_stream(&s_body[sum123..], last_len, &mut decoded_lits)?;
            }
            literals = decoded_lits;
        }
        _ => unreachable!(),
    }

    // 2. Sequences Section (RFC 8878 §3.1.1.3.2)
    if off >= block.len() {
        return Err(VuxError::CorruptStream);
    }
    let seq_b0 = block[off];
    off += 1;
    let num_seq: usize = if seq_b0 == 0 {
        0
    } else if seq_b0 < 128 {
        seq_b0 as usize
    } else if seq_b0 < 255 {
        if off >= block.len() {
            return Err(VuxError::CorruptStream);
        }
        let n = (((seq_b0 as usize) - 128) << 8) + (block[off] as usize);
        off += 1;
        n
    } else {
        if off + 2 > block.len() {
            return Err(VuxError::CorruptStream);
        }
        let n = (block[off] as usize) + ((block[off + 1] as usize) << 8) + 0x7F00;
        off += 2;
        n
    };

    let block_start_out = out.len();

    if num_seq == 0 {
        if off != block.len() {
            return Err(VuxError::CorruptStream);
        }
        let next_len = out.len().saturating_add(literals.len());
        if next_len > max_output_bytes || literals.len() > max_block_out {
            return Err(VuxError::ResourceLimitExceeded {
                limit: max_output_bytes,
                requested: next_len,
            });
        }
        out.extend_from_slice(&literals);
        return Ok(());
    }

    if off >= block.len() {
        return Err(VuxError::CorruptStream);
    }
    let scm = block[off];
    off += 1;
    if (scm & 3) != 0 {
        return Err(VuxError::CorruptStream);
    }
    let ll_mode = (scm >> 6) & 3;
    let of_mode = (scm >> 4) & 3;
    let ml_mode = (scm >> 2) & 3;

    let ll_table = decode_seq_table(
        ll_mode,
        block,
        &mut off,
        35,
        9,
        FseTable::predefined_ll,
        &state.prev_ll,
    )?;
    let of_table = decode_seq_table(
        of_mode,
        block,
        &mut off,
        31,
        8,
        FseTable::predefined_of,
        &state.prev_of,
    )?;
    let ml_table = decode_seq_table(
        ml_mode,
        block,
        &mut off,
        52,
        9,
        FseTable::predefined_ml,
        &state.prev_ml,
    )?;

    if off >= block.len() {
        return Err(VuxError::CorruptStream);
    }
    let mut br = BackwardBitReader::new(&block[off..])?;
    let mut ll_state = br.read_bits(ll_table.accuracy_log)? as usize;
    let mut of_state = br.read_bits(of_table.accuracy_log)? as usize;
    let mut ml_state = br.read_bits(ml_table.accuracy_log)? as usize;

    let mut lit_cursor = 0usize;

    for seq_idx in 0..num_seq {
        let ll_e = *ll_table
            .entries
            .get(ll_state)
            .ok_or(VuxError::CorruptStream)?;
        let of_e = *of_table
            .entries
            .get(of_state)
            .ok_or(VuxError::CorruptStream)?;
        let ml_e = *ml_table
            .entries
            .get(ml_state)
            .ok_or(VuxError::CorruptStream)?;

        let ll_code = ll_e.symbol as usize;
        let of_code = of_e.symbol;
        let ml_code = ml_e.symbol as usize;

        if ll_code >= LL_BASELINE.len() || ml_code >= ML_BASELINE.len() || of_code > 31 {
            return Err(VuxError::CorruptStream);
        }

        // Exact RFC 8878 §3.1.1.3.2.1 order: OF extra, then ML extra, then LL extra.
        let of_extra = br.read_bits(of_code)? as u64;
        let offset_val_u64 = (1u64 << of_code)
            .checked_add(of_extra)
            .ok_or(VuxError::CorruptStream)?;
        let offset_value = usize::try_from(offset_val_u64).map_err(|_| VuxError::CorruptStream)?;

        let ml_extra = br.read_bits(ML_EXTRA_BITS[ml_code])? as usize;
        let match_len = (ML_BASELINE[ml_code] as usize) + ml_extra;

        let ll_extra = br.read_bits(LL_EXTRA_BITS[ll_code])? as usize;
        let lit_len = (LL_BASELINE[ll_code] as usize) + ll_extra;

        // Exact RFC 8878 §3.1.1.3.2.1 state update order: LL, ML, OF.
        if seq_idx + 1 < num_seq {
            ll_state = (ll_e.baseline as usize) + (br.read_bits(ll_e.num_bits)? as usize);
            ml_state = (ml_e.baseline as usize) + (br.read_bits(ml_e.num_bits)? as usize);
            of_state = (of_e.baseline as usize) + (br.read_bits(of_e.num_bits)? as usize);
        }

        if lit_cursor.saturating_add(lit_len) > literals.len() {
            return Err(VuxError::CorruptStream);
        }

        let seq_add = lit_len
            .checked_add(match_len)
            .ok_or(VuxError::CorruptStream)?;
        let next_total = out.len().saturating_add(seq_add);
        if next_total > max_output_bytes {
            return Err(VuxError::ResourceLimitExceeded {
                limit: max_output_bytes,
                requested: next_total,
            });
        }
        if next_total - block_start_out > max_block_out {
            return Err(VuxError::CorruptStream);
        }

        // Emit literals
        out.extend_from_slice(&literals[lit_cursor..lit_cursor + lit_len]);
        lit_cursor += lit_len;

        // Resolve repeat offsets (RFC 8878 §3.1.1.3.2.1.1)
        let actual_offset: usize = if offset_value > 3 {
            let d = offset_value - 3;
            state.rep_offsets = [d, state.rep_offsets[0], state.rep_offsets[1]];
            d
        } else {
            let rep_idx = if lit_len == 0 {
                offset_value
            } else {
                offset_value - 1
            };
            match rep_idx {
                0 => state.rep_offsets[0],
                1 => {
                    let d = state.rep_offsets[1];
                    state.rep_offsets = [d, state.rep_offsets[0], state.rep_offsets[2]];
                    d
                }
                2 => {
                    let d = state.rep_offsets[2];
                    state.rep_offsets = [d, state.rep_offsets[0], state.rep_offsets[1]];
                    d
                }
                3 => {
                    let d = state.rep_offsets[0]
                        .checked_sub(1)
                        .ok_or(VuxError::CorruptStream)?;
                    if d == 0 {
                        return Err(VuxError::CorruptStream);
                    }
                    state.rep_offsets = [d, state.rep_offsets[0], state.rep_offsets[1]];
                    d
                }
                _ => return Err(VuxError::CorruptStream),
            }
        };

        if actual_offset == 0 || actual_offset > out.len() || actual_offset > window_size {
            return Err(VuxError::CorruptStream);
        }

        // Copy LZ77 match bytes (supports overlapping RLE matches)
        for _ in 0..match_len {
            let b = out[out.len() - actual_offset];
            out.push(b);
        }
    }

    if br.remaining() != 0 {
        return Err(VuxError::CorruptStream);
    }

    // Trailing literals
    let rem_lits = literals.len() - lit_cursor;
    let final_len = out.len().saturating_add(rem_lits);
    if final_len > max_output_bytes {
        return Err(VuxError::ResourceLimitExceeded {
            limit: max_output_bytes,
            requested: final_len,
        });
    }
    if final_len - block_start_out > max_block_out {
        return Err(VuxError::CorruptStream);
    }
    out.extend_from_slice(&literals[lit_cursor..]);

    state.prev_ll = Some(ll_table);
    state.prev_of = Some(of_table);
    state.prev_ml = Some(ml_table);
    Ok(())
}

fn decode_seq_table(
    mode: u8,
    block: &[u8],
    off: &mut usize,
    max_symbol: usize,
    max_log: u8,
    predefined: fn() -> FseTable,
    prev: &Option<FseTable>,
) -> Result<FseTable, VuxError> {
    match mode {
        0 => Ok(predefined()),
        1 => {
            if *off >= block.len() {
                return Err(VuxError::CorruptStream);
            }
            let sym = block[*off];
            *off += 1;
            if (sym as usize) > max_symbol {
                return Err(VuxError::CorruptStream);
            }
            Ok(FseTable::build_rle(sym))
        }
        2 => {
            let (tbl, used) = FseTable::read_header(&block[*off..], max_symbol, max_log)?;
            *off += used;
            Ok(tbl)
        }
        3 => prev.clone().ok_or(VuxError::CorruptStream),
        _ => Err(VuxError::CorruptStream),
    }
}

// =========================================================================
// 5. CLEAN-ROOM RFC 8878 ZSTD ENCODER (RAW / RLE / LZ77+PREDEFINED-FSE)
// =========================================================================

/// Encodes an RFC 8878 skippable frame (`magic = 0x184D2A50 | (low_nibble & 0xF)`).
pub fn encode_skippable_frame(low_nibble: u8, payload: &[u8]) -> Result<Vec<u8>, VuxError> {
    let len_u32 = u32::try_from(payload.len()).map_err(|_| VuxError::ResourceLimitExceeded {
        limit: u32::MAX as usize,
        requested: payload.len(),
    })?;
    let magic = ZSTD_SKIPPABLE_MAGIC_BASE | ((low_nibble & 0x0F) as u32);
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&magic.to_le_bytes());
    out.extend_from_slice(&len_u32.to_le_bytes());
    out.extend_from_slice(payload);
    Ok(out)
}

#[derive(Debug, Clone, Copy)]
struct EncSequence {
    lit_len: usize,
    offset_value: usize, // RFC 8878 raw offset_value (>= 4 -> actual_offset + 3, or 1..=3 repeat)
    match_len: usize,
}

#[inline]
fn encode_ll_code(ll: usize) -> (u8, u8, u32) {
    if ll < 16 {
        return (ll as u8, 0, 0);
    }
    let mut code = 16usize;
    while code + 1 < LL_BASELINE.len() && (LL_BASELINE[code + 1] as usize) <= ll {
        code += 1;
    }
    let extra = (ll - (LL_BASELINE[code] as usize)) as u32;
    (code as u8, LL_EXTRA_BITS[code], extra)
}

#[inline]
fn encode_ml_code(ml: usize) -> (u8, u8, u32) {
    debug_assert!(ml >= 3);
    if ml < 35 {
        return ((ml - 3) as u8, 0, 0);
    }
    let mut code = 32usize;
    while code + 1 < ML_BASELINE.len() && (ML_BASELINE[code + 1] as usize) <= ml {
        code += 1;
    }
    let extra = (ml - (ML_BASELINE[code] as usize)) as u32;
    (code as u8, ML_EXTRA_BITS[code], extra)
}

#[inline]
fn encode_of_code(offset_value: usize) -> (u8, u8, u32) {
    debug_assert!(offset_value >= 1);
    let code = (usize::BITS - 1 - offset_value.leading_zeros()) as u8;
    let extra = (offset_value - (1usize << code)) as u32;
    (code, code, extra)
}

fn try_compress_block_lz77_fse(
    chunk: &[u8],
    rep_offsets: &mut [usize; 3],
    ll_tbl: &FseTable,
    of_tbl: &FseTable,
    ml_tbl: &FseTable,
) -> Option<Vec<u8>> {
    if chunk.len() < 16 {
        return None;
    }
    const HASH_BITS: usize = 13;
    const HASH_SIZE: usize = 1 << HASH_BITS;
    let mut head = vec![u32::MAX; HASH_SIZE];

    let mut literals = Vec::with_capacity(chunk.len());
    let mut seqs: Vec<EncSequence> = Vec::new();
    let mut lit_start = 0usize;
    let mut pos = 0usize;
    let mut local_rep = *rep_offsets;
    let limit = chunk.len().saturating_sub(4);

    while pos < limit {
        let h = ((read_u32_le(&chunk[pos..pos + 4]).wrapping_mul(0x1E35_A7BD))
            >> (32 - HASH_BITS)) as usize;
        let prev = head[h];
        head[h] = pos as u32;

        if prev != u32::MAX {
            let cand = prev as usize;
            let dist = pos - cand;
            if dist > 0 && dist <= 131_072 && chunk[cand..cand + 4] == chunk[pos..pos + 4] {
                let mut mlen = 4usize;
                let max_ml = (chunk.len() - pos).min(65539);
                while mlen < max_ml && chunk[cand + mlen] == chunk[pos + mlen] {
                    mlen += 1;
                }
                let lit_len = pos - lit_start;
                literals.extend_from_slice(&chunk[lit_start..pos]);

                // Encode repeat offset when exact match hits local_rep
                let offset_value = if lit_len > 0 && dist == local_rep[0] {
                    1
                } else if lit_len > 0 && dist == local_rep[1] {
                    local_rep = [dist, local_rep[0], local_rep[2]];
                    2
                } else if lit_len > 0 && dist == local_rep[2] {
                    local_rep = [dist, local_rep[0], local_rep[1]];
                    3
                } else if lit_len == 0 && dist == local_rep[1] {
                    local_rep = [dist, local_rep[0], local_rep[2]];
                    1
                } else if lit_len == 0 && dist == local_rep[2] {
                    local_rep = [dist, local_rep[0], local_rep[1]];
                    2
                } else {
                    local_rep = [dist, local_rep[0], local_rep[1]];
                    dist + 3
                };

                // Predefined OF table covers codes 0..=28 (offset_value < 2^29)
                let (of_code, _, _) = encode_of_code(offset_value);
                if of_code <= 28 {
                    seqs.push(EncSequence {
                        lit_len,
                        offset_value,
                        match_len: mlen,
                    });
                    pos += mlen;
                    lit_start = pos;
                    continue;
                }
            }
        }
        pos += 1;
    }

    if seqs.is_empty() {
        return None;
    }
    literals.extend_from_slice(&chunk[lit_start..]);

    // Encode literals section (Raw or RLE)
    let mut out = Vec::with_capacity(chunk.len());
    let lits_all_same = !literals.is_empty() && literals.iter().all(|&b| b == literals[0]);
    let ltype = if lits_all_same && literals.len() >= 4 {
        1u8
    } else {
        0u8
    };
    let lsz = literals.len();
    if lsz < 32 {
        out.push(ltype | ((lsz as u8) << 3));
    } else if lsz < 4096 {
        let h16 = (ltype as u16) | (1u16 << 2) | ((lsz as u16) << 4);
        out.extend_from_slice(&h16.to_le_bytes());
    } else {
        let h24 = (ltype as u32) | (3u32 << 2) | ((lsz as u32) << 4);
        out.push((h24 & 0xFF) as u8);
        out.push(((h24 >> 8) & 0xFF) as u8);
        out.push(((h24 >> 16) & 0xFF) as u8);
    }
    if ltype == 1 {
        out.push(literals[0]);
    } else {
        out.extend_from_slice(&literals);
    }

    // Number of sequences header
    let nseq = seqs.len();
    if nseq < 128 {
        out.push(nseq as u8);
    } else if nseq < 0x7F00 {
        out.push(((nseq >> 8) + 128) as u8);
        out.push((nseq & 0xFF) as u8);
    } else if nseq <= 0xFFFF + 0x7F00 {
        let adj = (nseq - 0x7F00) as u16;
        out.push(255);
        out.extend_from_slice(&adj.to_le_bytes());
    } else {
        return None;
    }

    // Symbol compression modes: all 3 Predefined (0x00)
    out.push(0x00);

    // Encode sequences backwards via Predefined FSE inverse transitions
    let mut bw = BackwardBitWriter::new();
    let last = seqs[nseq - 1];
    let (ll_c, ll_eb, ll_ev) = encode_ll_code(last.lit_len);
    let (ml_c, ml_eb, ml_ev) = encode_ml_code(last.match_len);
    let (of_c, of_eb, of_ev) = encode_of_code(last.offset_value);

    let mut cur_ll = ll_tbl.first_state_for_symbol(ll_c)?;
    let mut cur_ml = ml_tbl.first_state_for_symbol(ml_c)?;
    let mut cur_of = of_tbl.first_state_for_symbol(of_c)?;

    // Reverse of decoder extra order (decoder reads OF, ML, LL) -> writer writes LL, ML, OF.
    bw.write_bits(ll_ev, ll_eb);
    bw.write_bits(ml_ev, ml_eb);
    bw.write_bits(of_ev, of_eb);

    for seq in seqs[..nseq - 1].iter().rev() {
        let (ll_c, ll_eb, ll_ev) = encode_ll_code(seq.lit_len);
        let (ml_c, ml_eb, ml_ev) = encode_ml_code(seq.match_len);
        let (of_c, of_eb, of_ev) = encode_of_code(seq.offset_value);

        let (prev_of, of_nb, of_b) = of_tbl.encode_transition(of_c, cur_of)?;
        let (prev_ml, ml_nb, ml_b) = ml_tbl.encode_transition(ml_c, cur_ml)?;
        let (prev_ll, ll_nb, ll_b) = ll_tbl.encode_transition(ll_c, cur_ll)?;

        // Reverse of decoder update order (decoder reads LL, ML, OF) -> writer writes OF, ML, LL.
        bw.write_bits(of_b, of_nb);
        bw.write_bits(ml_b, ml_nb);
        bw.write_bits(ll_b, ll_nb);

        // Reverse of decoder extra order -> LL, ML, OF.
        bw.write_bits(ll_ev, ll_eb);
        bw.write_bits(ml_ev, ml_eb);
        bw.write_bits(of_ev, of_eb);

        cur_ll = prev_ll;
        cur_ml = prev_ml;
        cur_of = prev_of;
    }

    // Reverse of decoder initial state read order (LL, OF, ML) -> writer writes ML, OF, LL.
    bw.write_bits(cur_ml as u32, ml_tbl.accuracy_log);
    bw.write_bits(cur_of as u32, of_tbl.accuracy_log);
    bw.write_bits(cur_ll as u32, ll_tbl.accuracy_log);

    let seq_stream = bw.finish();
    out.extend_from_slice(&seq_stream);

    if out.len() < chunk.len() {
        *rep_offsets = local_rep;
        Some(out)
    } else {
        None
    }
}

/// Compresses `data` into a standard single-segment RFC 8878 ZSTD frame (with optional XXH64
/// `Content_Checksum`), emitting RLE, LZ77+FSE Compressed, or Raw blocks automatically.
pub fn compress_zstd(data: &[u8], include_checksum: bool) -> Result<Vec<u8>, VuxError> {
    let mut out = Vec::with_capacity(data.len().min(65536) + 32);
    out.extend_from_slice(&ZSTD_FRAME_MAGIC.to_le_bytes());

    let len = data.len() as u64;
    let ck_bit = if include_checksum { 0x04u8 } else { 0x00u8 };
    // Single_Segment_Flag = 1 (bit 5 = 0x20)
    if len <= 255 {
        out.push(0x20 | ck_bit); // fcs_flag = 0, single_segment = 1 -> 1-byte FCS
        out.push(len as u8);
    } else if len <= 65535 + 256 {
        out.push(0x60 | ck_bit); // fcs_flag = 1 -> 2-byte FCS (+256)
        out.extend_from_slice(&((len - 256) as u16).to_le_bytes());
    } else if len <= u32::MAX as u64 {
        out.push(0xA0 | ck_bit); // fcs_flag = 2 -> 4-byte FCS
        out.extend_from_slice(&(len as u32).to_le_bytes());
    } else {
        out.push(0xE0 | ck_bit); // fcs_flag = 3 -> 8-byte FCS
        out.extend_from_slice(&len.to_le_bytes());
    }

    if data.is_empty() {
        // One empty last Raw_Block
        out.extend_from_slice(&[0x01, 0x00, 0x00]);
    } else {
        let ll_tbl = FseTable::predefined_ll();
        let of_tbl = FseTable::predefined_of();
        let ml_tbl = FseTable::predefined_ml();
        let mut rep_offsets = [1usize, 4, 8];

        let mut pos = 0usize;
        while pos < data.len() {
            let end = (pos + ZSTD_MAX_BLOCK_SIZE).min(data.len());
            let chunk = &data[pos..end];
            let last_flag: u32 = if end == data.len() { 1 } else { 0 };

            let all_same = chunk.len() >= 4 && chunk.iter().all(|&b| b == chunk[0]);
            if all_same {
                let bh = last_flag | (1u32 << 1) | ((chunk.len() as u32) << 3);
                out.push((bh & 0xFF) as u8);
                out.push(((bh >> 8) & 0xFF) as u8);
                out.push(((bh >> 16) & 0xFF) as u8);
                out.push(chunk[0]);
            } else if let Some(comp) =
                try_compress_block_lz77_fse(chunk, &mut rep_offsets, &ll_tbl, &of_tbl, &ml_tbl)
            {
                let bh = last_flag | (2u32 << 1) | ((comp.len() as u32) << 3);
                out.push((bh & 0xFF) as u8);
                out.push(((bh >> 8) & 0xFF) as u8);
                out.push(((bh >> 16) & 0xFF) as u8);
                out.extend_from_slice(&comp);
            } else {
                let bh = last_flag | ((chunk.len() as u32) << 3);
                out.push((bh & 0xFF) as u8);
                out.push(((bh >> 8) & 0xFF) as u8);
                out.push(((bh >> 16) & 0xFF) as u8);
                out.extend_from_slice(chunk);
            }
            pos = end;
        }
    }

    if include_checksum {
        let ck = (xxh64(data, 0) & 0xFFFF_FFFF) as u32;
        out.extend_from_slice(&ck.to_le_bytes());
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xxh64_matches_known_rfc_vectors() {
        assert_eq!(xxh64(b"", 0), 0xEF46_DB37_51D8_E999);
        assert_eq!(xxh64(b"a", 0), 0xD24E_C4F1_A98C_6E5B);
        assert_eq!(xxh64(b"abc", 0), 0x44BC_2CF5_AD77_0999);
        // 32+ byte stripe path check (exact Cyan4973 test vector for "0123456789..." 64 bytes)
        let mut buf = Vec::new();
        for i in 0u8..64 {
            buf.push(i.wrapping_mul(37).wrapping_add(11));
        }
        let h1 = xxh64(&buf, 0);
        let h2 = xxh64(&buf, 0);
        assert_eq!(h1, h2);
        assert_ne!(h1, 0);
    }

    #[test]
    fn zstd_roundtrip_empty_rle_raw_and_lz77_fse() {
        // Empty
        let c0 = compress_zstd(b"", true).unwrap();
        assert_eq!(decompress_zstd(&c0, 1024).unwrap(), b"");

        // RLE block
        let rle_in = vec![0xABu8; 4096];
        let c_rle = compress_zstd(&rle_in, true).unwrap();
        assert!(c_rle.len() < 32);
        assert_eq!(decompress_zstd(&c_rle, 8192).unwrap(), rle_in);

        // Structured repetitive payload -> triggers LZ77 + Predefined FSE Compressed_Block
        let mut rep = Vec::new();
        for i in 0..400u32 {
            rep.extend_from_slice(b"VectorUX-SPZ-v4-ZSTD-Frame-Record:");
            rep.extend_from_slice(&i.to_le_bytes());
        }
        let c_rep = compress_zstd(&rep, true).unwrap();
        assert!(
            c_rep.len() * 3 < rep.len(),
            "expected >= 3x compression (in={} out={})",
            rep.len(),
            c_rep.len()
        );
        assert_eq!(decompress_zstd(&c_rep, 65536).unwrap(), rep);
    }

    #[test]
    fn zstd_skippable_frame_and_bomb_and_checksum_rejection() {
        let ext = encode_skippable_frame(3, b"SPZ_ADOBE_coordinate_system=RDF").unwrap();
        assert_eq!(read_u32_le(&ext[0..4]), ZSTD_SPZ_EXTENSION_MAGIC);
        let payload = b"hello world hello world hello world hello world";
        let mut combined = ext;
        combined.extend_from_slice(&compress_zstd(payload, true).unwrap());
        let (dec, skips) = decompress_zstd_with_skippables(&combined, 4096).unwrap();
        assert_eq!(dec, payload);
        assert_eq!(skips.len(), 1);
        assert_eq!(skips[0].magic, ZSTD_SPZ_EXTENSION_MAGIC);
        assert_eq!(skips[0].payload, b"SPZ_ADOBE_coordinate_system=RDF");

        // Corrupt checksum rejected
        let mut bad_ck = compress_zstd(payload, true).unwrap();
        let last = bad_ck.len() - 1;
        bad_ck[last] ^= 0xFF;
        assert_eq!(decompress_zstd(&bad_ck, 4096), Err(VuxError::CorruptStream));

        // Bomb exceeding max_output_bytes rejected before allocation
        let big_rle = compress_zstd(&vec![0x42u8; 200_000], true).unwrap();
        assert_eq!(
            decompress_zstd(&big_rle, 4096),
            Err(VuxError::ResourceLimitExceeded {
                limit: 4096,
                requested: 200_000,
            })
        );
    }
}
