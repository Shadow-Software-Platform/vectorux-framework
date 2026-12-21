//! Compact Mode 1 single-stroke parametric centerline ROM (`VUX-SPEC-03` §3.2.1, `DEF-P3-07`).
//!
//! Architectural guarantees:
//! - `#![no_std]` and zero heap allocations unconditionally.
//! - Zero floating-point types or instructions when `feature = "f64"` is disabled.
//! - Strictly `u16` sorted BMP codepoints, 8-byte `GlyphMetaCompact`, sparse bitmask-packed
//!   `[i8; 2]` $K=8$ horizontal band silhouettes, and `i8` (`1/64` em, exact `<< 10` into
//!   `Q16.16`) centerline command streams.

use core::mem::size_of_val;
use vux_math::{Q16, Vec2Q16, flatten_quad_q16, q16_add, q16_mul, q16_sub};

#[cfg(feature = "f64")]
use vux_math::Vec2;

/// Number of horizontal contour envelope bands spanning `[y_desc, y_asc]`.
pub const BAND_COUNT: usize = 8;

/// Sentinel value denoting an unoccupied horizontal band in `GlyphBands`.
pub const BAND_EMPTY: i8 = i8::MIN;

/// Mode 1 centerline stream opcodes (`VUX-SPEC-03` §3.2.1).
pub const CMD_MOVE_TO: u8 = 0x01;
pub const CMD_LINE_TO: u8 = 0x02;
pub const CMD_QUAD_TO: u8 = 0x03;
pub const CMD_ARC_TO: u8 = 0x04;
/// Composite sub-glyph reference `[0x05, cp_lo, cp_hi, dx_q6, dy_q6]` for analytical diacritics.
pub const CMD_SUB_U16: u8 = 0x05;

/// Glyph metadata flag bits.
pub const GLYPH_FLAG_COMBINING: u8 = 0x01;
pub const GLYPH_FLAG_RTL_MIRROR: u8 = 0x02;
pub const GLYPH_FLAG_NOTDEF: u8 = 0x04;

/// Maximum composite expansion recursion depth (prevents cycles unconditionally).
const MAX_COMPOSITE_DEPTH: u8 = 2;

/// Compact 8-byte Mode 1 glyph metadata entry (zero padding, exact `size_of == 8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct GlyphMetaCompact {
    /// Horizontal advance in units of `1/128` em (exact `<< 9` into `Q16.16`); `0` for combining.
    pub advance_u8: u8,
    /// Bit 0: combining; bit 1: RTL mirrored; bit 2: `.notdef`.
    pub flags: u8,
    /// Byte length of Mode 1 `i8` command stream (`<= 255` B/glyph).
    pub prim_len: u8,
    /// Bitmask of occupied horizontal bands (bits `0..7`).
    pub band_mask: u8,
    /// Byte offset into owning pack's Mode 1 command stream.
    pub prim_offset: u16,
    /// Pair offset into owning pack's sparse packed `[i8; 2]` band array.
    pub band_offset: u16,
}

impl GlyphMetaCompact {
    #[inline]
    pub const fn is_combining(self) -> bool {
        (self.flags & GLYPH_FLAG_COMBINING) != 0
    }

    #[inline]
    pub const fn is_rtl_mirrored(self) -> bool {
        (self.flags & GLYPH_FLAG_RTL_MIRROR) != 0
    }

    #[inline]
    pub const fn is_notdef(self) -> bool {
        (self.flags & GLYPH_FLAG_NOTDEF) != 0
    }

    /// Exact conversion from `1/128` em `u8` to `Q16.16` via bit-shift (`<< 9`).
    #[inline]
    pub const fn advance_q16(self) -> Q16 {
        Q16((self.advance_u8 as i32) << 9)
    }

    /// Exact conversion from `1/128` em `u8` to `f64` em units.
    #[cfg(feature = "f64")]
    #[inline]
    pub const fn advance_em(self) -> f64 {
        (self.advance_u8 as f64) / 128.0
    }
}

/// Unpacked $K=8$ horizontal contour silhouette extents `[x_min_q6, x_max_q6]` in `1/64` em.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphBands {
    pub lr: [[i8; 2]; BAND_COUNT],
}

impl GlyphBands {
    pub const EMPTY: Self = Self {
        lr: [[BAND_EMPTY, BAND_EMPTY]; BAND_COUNT],
    };

    #[inline]
    pub const fn is_occupied(&self, band: usize) -> bool {
        band < BAND_COUNT && self.lr[band][0] != BAND_EMPTY && self.lr[band][1] != BAND_EMPTY
    }
}

/// Self-contained immutable Mode 1 ROM pack.
#[derive(Debug, Clone, Copy)]
pub struct Mode1Pack {
    pub codepoints: &'static [u16],
    pub metas: &'static [GlyphMetaCompact],
    pub bands: &'static [[i8; 2]],
    pub cmds: &'static [u8],
}

impl Mode1Pack {
    /// Exact ROM size in bytes (`codepoints + metas + bands + cmds`).
    #[inline]
    pub const fn rom_bytes(&self) -> usize {
        size_of_val(self.codepoints)
            + size_of_val(self.metas)
            + size_of_val(self.bands)
            + size_of_val(self.cmds)
    }

    #[inline]
    pub fn unpack_bands(&self, meta: GlyphMetaCompact) -> GlyphBands {
        let mut out = GlyphBands::EMPTY;
        let mut cursor = meta.band_offset as usize;
        let mut k = 0usize;
        while k < BAND_COUNT {
            if (meta.band_mask & (1u8 << k)) != 0 {
                if cursor < self.bands.len() {
                    out.lr[k] = self.bands[cursor];
                }
                cursor += 1;
            }
            k += 1;
        }
        out
    }

    #[inline]
    pub fn commands_for(&self, meta: GlyphMetaCompact) -> &'static [u8] {
        let start = meta.prim_offset as usize;
        let end = start.saturating_add(meta.prim_len as usize);
        if end <= self.cmds.len() {
            &self.cmds[start..end]
        } else {
            &[]
        }
    }
}

/// Pure-integer `Q16.16` decoded Mode 1 centerline stroke segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeSegmentQ16 {
    Line {
        p0: Vec2Q16,
        p1: Vec2Q16,
    },
    Quad {
        p0: Vec2Q16,
        p1: Vec2Q16,
        p2: Vec2Q16,
    },
    /// Circular arc from `p0` to `p1` with signed `bulge_q16 = tan(sweep/4)` in Q16.16.
    Arc {
        p0: Vec2Q16,
        p1: Vec2Q16,
        bulge_q16: Q16,
    },
}

/// Full-precision `f64` decoded Mode 1 centerline stroke segment.
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StrokeSegmentF64 {
    Line { p0: Vec2, p1: Vec2 },
    Quad { p0: Vec2, p1: Vec2, p2: Vec2 },
    /// Circular arc from `p0` to `p1` with signed `bulge = tan(sweep/4)`.
    Arc { p0: Vec2, p1: Vec2, bulge: f64 },
}

// Fallback minimal 1-glyph `.notdef` pack if compiled with `--no-default-features`
// and without `font-core-ascii-ui`.
#[cfg(not(feature = "font-core-ascii-ui"))]
mod rom_minimal_fallback {
    use super::{GLYPH_FLAG_NOTDEF, GlyphMetaCompact, Mode1Pack};

    pub static CODEPOINTS: [u16; 1] = [0xFFFD];
    pub static METAS: [GlyphMetaCompact; 1] = [GlyphMetaCompact {
        advance_u8: 80,
        flags: GLYPH_FLAG_NOTDEF,
        prim_len: 27,
        band_mask: 0xFE,
        prim_offset: 0,
        band_offset: 0,
    }];
    pub static BANDS: [[i8; 2]; 7] = [
        [6, 34],
        [6, 34],
        [6, 34],
        [6, 34],
        [6, 34],
        [6, 34],
        [6, 34],
    ];
    pub static CMDS: [u8; 27] = [
        0x01, 6, 0, 0x02, 34, 0, 0x02, 34, 46, 0x02, 6, 46, 0x02, 6, 0, 0x01, 6, 0, 0x02, 34, 46,
        0x01, 34, 0, 0x02, 6, 46,
    ];
    pub const PACK: Mode1Pack = Mode1Pack {
        codepoints: &CODEPOINTS,
        metas: &METAS,
        bands: &BANDS,
        cmds: &CMDS,
    };
}

/// Active compile-time feature-gated Mode 1 packs.
#[inline]
const fn active_packs() -> &'static [Mode1Pack] {
    #[cfg(all(
        feature = "font-core-ascii-ui",
        feature = "font-latin1",
        feature = "font-rtl",
        feature = "font-cjk"
    ))]
    {
        &[
            crate::rom_core::PACK,
            crate::rom_latin1::PACK,
            crate::rom_rtl::PACK,
            crate::rom_cjk::PACK,
        ]
    }
    #[cfg(all(
        feature = "font-core-ascii-ui",
        feature = "font-latin1",
        feature = "font-rtl",
        not(feature = "font-cjk")
    ))]
    {
        &[
            crate::rom_core::PACK,
            crate::rom_latin1::PACK,
            crate::rom_rtl::PACK,
        ]
    }
    #[cfg(all(
        feature = "font-core-ascii-ui",
        feature = "font-latin1",
        not(feature = "font-rtl"),
        feature = "font-cjk"
    ))]
    {
        &[
            crate::rom_core::PACK,
            crate::rom_latin1::PACK,
            crate::rom_cjk::PACK,
        ]
    }
    #[cfg(all(
        feature = "font-core-ascii-ui",
        not(feature = "font-latin1"),
        feature = "font-rtl",
        feature = "font-cjk"
    ))]
    {
        &[
            crate::rom_core::PACK,
            crate::rom_rtl::PACK,
            crate::rom_cjk::PACK,
        ]
    }
    #[cfg(all(
        feature = "font-core-ascii-ui",
        feature = "font-latin1",
        not(feature = "font-rtl"),
        not(feature = "font-cjk")
    ))]
    {
        &[crate::rom_core::PACK, crate::rom_latin1::PACK]
    }
    #[cfg(all(
        feature = "font-core-ascii-ui",
        not(feature = "font-latin1"),
        feature = "font-rtl",
        not(feature = "font-cjk")
    ))]
    {
        &[crate::rom_core::PACK, crate::rom_rtl::PACK]
    }
    #[cfg(all(
        feature = "font-core-ascii-ui",
        not(feature = "font-latin1"),
        not(feature = "font-rtl"),
        feature = "font-cjk"
    ))]
    {
        &[crate::rom_core::PACK, crate::rom_cjk::PACK]
    }
    #[cfg(all(
        feature = "font-core-ascii-ui",
        not(feature = "font-latin1"),
        not(feature = "font-rtl"),
        not(feature = "font-cjk")
    ))]
    {
        &[crate::rom_core::PACK]
    }
    #[cfg(not(feature = "font-core-ascii-ui"))]
    {
        &[rom_minimal_fallback::PACK]
    }
}

/// Total number of compiled Mode 1 glyphs across all enabled feature packs.
pub const fn glyph_count() -> usize {
    let packs = active_packs();
    let mut total = 0usize;
    let mut i = 0usize;
    while i < packs.len() {
        total += packs[i].codepoints.len();
        i += 1;
    }
    total
}

/// Exact compile-time/runtime static ROM byte size across all enabled Mode 1 feature packs.
///
/// Sums exact `size_of` for sorted `u16` codepoints, 8-byte `GlyphMetaCompact`,
/// sparse `[i8; 2]` bands, and `i8` command streams (`ADR-06` & `DEF-P3-07`).
pub const fn mode1_rom_bytes() -> usize {
    let packs = active_packs();
    let mut total = 0usize;
    let mut i = 0usize;
    while i < packs.len() {
        total += packs[i].rom_bytes();
        i += 1;
    }
    total
}

/// Exact global `glyph_idx` of `.notdef` (`U+FFFD`), located at the end of pack 0.
#[inline]
pub const fn notdef_glyph_idx() -> u16 {
    let p0 = active_packs()[0];
    (p0.codepoints.len() - 1) as u16
}

/// Resolves a global `glyph_idx` to `(pack_ref, local_idx)`, clamping invalid indices to `.notdef`.
#[inline]
fn resolve_pack_idx(glyph_idx: u16) -> (&'static Mode1Pack, usize) {
    let packs = active_packs();
    let mut rem = glyph_idx as usize;
    let mut i = 0usize;
    while i < packs.len() {
        let len = packs[i].codepoints.len();
        if rem < len {
            return (&packs[i], rem);
        }
        rem -= len;
        i += 1;
    }
    let p0 = &packs[0];
    (p0, p0.codepoints.len() - 1)
}

/// Maps Arabic Presentation Forms-B (`U+FE80..=U+FEFC`) cleanly to their canonical Mode 1
/// base Arabic codepoints (`U+0621..=U+064A`) with zero additional ROM table bytes (`VUX-STRESS-07`).
#[inline]
pub const fn normalize_arabic_presentation_form(cp: u32) -> u32 {
    match cp {
        0xFE80 => 0x0621,          // HAMZA
        0xFE81..=0xFE82 => 0x0622, // ALEF WITH MADDA ABOVE
        0xFE83..=0xFE84 => 0x0623, // ALEF WITH HAMZA ABOVE
        0xFE85..=0xFE86 => 0x0624, // WAW WITH HAMZA ABOVE
        0xFE87..=0xFE88 => 0x0625, // ALEF WITH HAMZA BELOW
        0xFE89..=0xFE8C => 0x0626, // YEH WITH HAMZA ABOVE
        0xFE8D..=0xFE8E => 0x0627, // ALEF
        0xFE8F..=0xFE92 => 0x0628, // BEH
        0xFE93..=0xFE94 => 0x0629, // TEH MARBUTA
        0xFE95..=0xFE98 => 0x062A, // TEH
        0xFE99..=0xFE9C => 0x062B, // THEH
        0xFE9D..=0xFEA0 => 0x062C, // JEEM
        0xFEA1..=0xFEA4 => 0x062D, // HAH
        0xFEA5..=0xFEA8 => 0x062E, // KHAH
        0xFEA9..=0xFEAA => 0x062F, // DAL
        0xFEAB..=0xFEAC => 0x0630, // THAL
        0xFEAD..=0xFEAE => 0x0631, // REH
        0xFEAF..=0xFEB0 => 0x0632, // ZAIN
        0xFEB1..=0xFEB4 => 0x0633, // SEEN
        0xFEB5..=0xFEB8 => 0x0634, // SHEEN
        0xFEB9..=0xFEBC => 0x0635, // SAD
        0xFEBD..=0xFEC0 => 0x0636, // DAD
        0xFEC1..=0xFEC4 => 0x0637, // TAH
        0xFEC5..=0xFEC8 => 0x0638, // ZAH
        0xFEC9..=0xFECC => 0x0639, // AIN
        0xFECD..=0xFED0 => 0x063A, // GHAIN
        0xFED1..=0xFED4 => 0x0641, // FEH
        0xFED5..=0xFED8 => 0x0642, // QAF
        0xFED9..=0xFEDC => 0x0643, // KAF
        0xFEDD..=0xFEE0 => 0x0644, // LAM
        0xFEE1..=0xFEE4 => 0x0645, // MEEM
        0xFEE5..=0xFEE8 => 0x0646, // NOON
        0xFEE9..=0xFEEC => 0x0647, // HEH
        0xFEED..=0xFEEE => 0x0648, // WAW
        0xFEEF..=0xFEF0 => 0x0649, // ALEF MAKSURA
        0xFEF1..=0xFEF4 => 0x064A, // YEH
        0xFEF5..=0xFEFC => 0x0644, // LAM-ALEF ligatures -> LAM base
        _ => cp,
    }
}

/// Looks up a Unicode scalar value in the compiled Mode 1 ROM (`VUX-SPEC-03` §3.2.2).
///
/// Astral codepoints (`> 0xFFFF`) map directly to `.notdef` in `O(1)` without searching.
/// When `font-rtl` is enabled, Arabic Presentation Forms-B (`U+FE80..=U+FEFC`) normalize cleanly
/// onto their Mode 1 analytical base Arabic strokes without adding ROM bytes.
/// BMP codepoints execute sorted `u16` binary search over enabled feature packs.
pub fn lookup_glyph_mode1(codepoint: u32) -> (u16, GlyphMetaCompact, GlyphBands) {
    #[cfg(feature = "font-rtl")]
    let norm_cp = normalize_arabic_presentation_form(codepoint);
    #[cfg(not(feature = "font-rtl"))]
    let norm_cp = codepoint;
    if norm_cp <= 0xFFFF {
        let cp = norm_cp as u16;
        let packs = active_packs();
        let mut base = 0u16;
        let mut i = 0usize;
        while i < packs.len() {
            let p = &packs[i];
            if let Ok(local) = p.codepoints.binary_search(&cp) {
                let meta = p.metas[local];
                return (base + local as u16, meta, p.unpack_bands(meta));
            }
            base = base.saturating_add(p.codepoints.len() as u16);
            i += 1;
        }
    }
    let nd = notdef_glyph_idx();
    let (p, local) = resolve_pack_idx(nd);
    let meta = p.metas[local];
    (nd, meta, p.unpack_bands(meta))
}

/// Looks up `(codepoint, meta, bands)` by global `glyph_idx` (out-of-range maps to `.notdef`).
#[inline]
pub fn lookup_glyph_by_idx(glyph_idx: u16) -> (u16, GlyphMetaCompact, GlyphBands) {
    let (p, local) = resolve_pack_idx(glyph_idx);
    let meta = p.metas[local];
    (p.codepoints[local], meta, p.unpack_bands(meta))
}

/// Returns the raw Mode 1 `i8` command byte slice for `glyph_idx`.
#[inline]
pub fn glyph_commands(glyph_idx: u16) -> &'static [u8] {
    let (p, local) = resolve_pack_idx(glyph_idx);
    p.commands_for(p.metas[local])
}

/// Converts a signed `1/64` em `i8` coordinate exactly into `Q16.16` via `<< 10`.
#[inline]
pub const fn i8_q6_to_q16(v: i8) -> Q16 {
    Q16((v as i32) << 10)
}

/// Iterates all analytical Mode 1 centerline segments of `glyph_idx` in pure `Q16.16`
/// (zero heap allocations, zero floats, expanding composite references up to depth 2,
/// and pruning degenerate coincident quadratic segments).
pub fn for_each_stroke_q16<F: FnMut(StrokeSegmentQ16)>(glyph_idx: u16, mut emit: F) {
    for_each_stroke_q16_inner(glyph_idx, Q16(0), Q16(0), 0, &mut emit);
}

fn for_each_stroke_q16_inner<F: FnMut(StrokeSegmentQ16)>(
    glyph_idx: u16,
    dx: Q16,
    dy: Q16,
    depth: u8,
    emit: &mut F,
) {
    if depth > MAX_COMPOSITE_DEPTH {
        return;
    }
    let cmds = glyph_commands(glyph_idx);
    let mut pos = 0usize;
    let mut pen = Vec2Q16::new(dx, dy);

    while pos < cmds.len() {
        let op = cmds[pos];
        pos += 1;
        match op {
            CMD_MOVE_TO => {
                if pos + 2 > cmds.len() {
                    break;
                }
                let x = q16_add(i8_q6_to_q16(cmds[pos] as i8), dx);
                let y = q16_add(i8_q6_to_q16(cmds[pos + 1] as i8), dy);
                pen = Vec2Q16::new(x, y);
                pos += 2;
            }
            CMD_LINE_TO => {
                if pos + 2 > cmds.len() {
                    break;
                }
                let nx = q16_add(i8_q6_to_q16(cmds[pos] as i8), dx);
                let ny = q16_add(i8_q6_to_q16(cmds[pos + 1] as i8), dy);
                let next = Vec2Q16::new(nx, ny);
                emit(StrokeSegmentQ16::Line { p0: pen, p1: next });
                pen = next;
                pos += 2;
            }
            CMD_QUAD_TO => {
                if pos + 4 > cmds.len() {
                    break;
                }
                let cx = q16_add(i8_q6_to_q16(cmds[pos] as i8), dx);
                let cy = q16_add(i8_q6_to_q16(cmds[pos + 1] as i8), dy);
                let nx = q16_add(i8_q6_to_q16(cmds[pos + 2] as i8), dx);
                let ny = q16_add(i8_q6_to_q16(cmds[pos + 3] as i8), dy);
                let ctrl = Vec2Q16::new(cx, cy);
                let next = Vec2Q16::new(nx, ny);
                // Prune degenerate coincident Bézier (P0 == P1 == P2)
                if !(pen == ctrl && ctrl == next) {
                    emit(StrokeSegmentQ16::Quad {
                        p0: pen,
                        p1: ctrl,
                        p2: next,
                    });
                }
                pen = next;
                pos += 4;
            }
            CMD_ARC_TO => {
                if pos + 3 > cmds.len() {
                    break;
                }
                let nx = q16_add(i8_q6_to_q16(cmds[pos] as i8), dx);
                let ny = q16_add(i8_q6_to_q16(cmds[pos + 1] as i8), dy);
                let bulge = i8_q6_to_q16(cmds[pos + 2] as i8);
                let next = Vec2Q16::new(nx, ny);
                if !(pen == next && bulge.0 == 0) {
                    emit(StrokeSegmentQ16::Arc {
                        p0: pen,
                        p1: next,
                        bulge_q16: bulge,
                    });
                }
                pen = next;
                pos += 3;
            }
            CMD_SUB_U16 => {
                if pos + 4 > cmds.len() {
                    break;
                }
                let cp = u16::from_le_bytes([cmds[pos], cmds[pos + 1]]) as u32;
                let sdx = q16_add(dx, i8_q6_to_q16(cmds[pos + 2] as i8));
                let sdy = q16_add(dy, i8_q6_to_q16(cmds[pos + 3] as i8));
                pos += 4;
                let (sub_idx, _, _) = lookup_glyph_mode1(cp);
                for_each_stroke_q16_inner(sub_idx, sdx, sdy, depth + 1, emit);
            }
            _ => break,
        }
    }
}

/// Pure-integer Q16.16 circular arc flattener via exact midpoint bulge bisection
/// (`b_half = b / (1 + sqrt(1 + b^2))`), zero floating-point instructions!
fn flatten_arc_q16_rec<F: FnMut(Vec2Q16, Vec2Q16)>(
    p0: Vec2Q16,
    p1: Vec2Q16,
    bulge: Q16,
    tol: Q16,
    depth: u8,
    emit: &mut F,
) {
    let dx = q16_sub(p1.x, p0.x);
    let dy = q16_sub(p1.y, p0.y);
    let abs_b = if bulge.0 < 0 {
        bulge.0.saturating_neg()
    } else {
        bulge.0
    };
    if abs_b == 0 || depth >= 5 {
        emit(p0, p1);
        return;
    }
    // Sagitta s = |b| * L / 2 <= |b| * (|dx| + |dy|) / 2 (L1 upper bound, zero 64-bit sqrt needed)
    let l1 = (dx.0 as i64).abs() + (dy.0 as i64).abs();
    let sag_est = ((l1 * (abs_b as i64)) >> 17) as i64;
    if sag_est <= tol.0 as i64 && depth >= 2 {
        emit(p0, p1);
        return;
    }
    // Midpoint of DXF CCW arc (sweep = +4*atan(b)): M_arc = (p0 + p1)/2 + (b/2) * (dy, -dx)
    let mx = Q16(((p0.x.0 as i64 + p1.x.0 as i64) >> 1) as i32);
    let my = Q16(((p0.y.0 as i64 + p1.y.0 as i64) >> 1) as i32);
    let half_b = Q16(bulge.0 >> 1);
    let mid = Vec2Q16::new(
        q16_add(mx, q16_mul(half_b, dy)),
        q16_sub(my, q16_mul(half_b, dx)),
    );
    // Exact half-angle bulge: b_half = b / (1 + sqrt(1 + b^2))
    let one_sq = 1u64 << 32;
    let b_sq = (abs_b as u64) * (abs_b as u64);
    let root = vux_math::isqrt_u64(one_sq + b_sq) as i64; // Q16
    let denom = (1i64 << 16) + root;
    let b_half_raw = ((bulge.0 as i64) << 16) / denom;
    let b_half = Q16(b_half_raw as i32);

    flatten_arc_q16_rec(p0, mid, b_half, tol, depth + 1, emit);
    flatten_arc_q16_rec(mid, p1, b_half, tol, depth + 1, emit);
}

/// Flattens a Mode 1 glyph's analytical centerline strokes into `Q16.16` line segments
/// for Class 0 (Braille TTY) and Class 1A (1-bit OLED/E-Ink) with ZERO floats and ZERO heap.
pub fn flatten_glyph_mode1_q16<F: FnMut(Vec2Q16, Vec2Q16)>(
    glyph_idx: u16,
    origin: Vec2Q16,
    scale_q16: Q16,
    tol_q16: Q16,
    mut emit: F,
) {
    let xform = |p: Vec2Q16| -> Vec2Q16 {
        Vec2Q16::new(
            q16_add(origin.x, q16_mul(p.x, scale_q16)),
            q16_add(origin.y, q16_mul(p.y, scale_q16)),
        )
    };
    for_each_stroke_q16(glyph_idx, |seg| match seg {
        StrokeSegmentQ16::Line { p0, p1 } => emit(xform(p0), xform(p1)),
        StrokeSegmentQ16::Quad { p0, p1, p2 } => {
            let _ = flatten_quad_q16(
                [xform(p0), xform(p1), xform(p2)],
                tol_q16,
                true,
                None,
                &mut emit,
            );
        }
        StrokeSegmentQ16::Arc { p0, p1, bulge_q16 } => {
            flatten_arc_q16_rec(xform(p0), xform(p1), bulge_q16, tol_q16, 0, &mut emit);
        }
    });
}

/// Iterates all analytical Mode 1 centerline segments of `glyph_idx` in exact `f64` em-space
/// (zero heap allocations, expanding composite references and pruning degenerate Béziers).
#[cfg(feature = "f64")]
pub fn for_each_stroke_f64<F: FnMut(StrokeSegmentF64)>(glyph_idx: u16, mut emit: F) {
    for_each_stroke_f64_inner(glyph_idx, 0.0, 0.0, 0, &mut emit);
}

#[cfg(feature = "f64")]
fn for_each_stroke_f64_inner<F: FnMut(StrokeSegmentF64)>(
    glyph_idx: u16,
    dx: f64,
    dy: f64,
    depth: u8,
    emit: &mut F,
) {
    if depth > MAX_COMPOSITE_DEPTH {
        return;
    }
    let cmds = glyph_commands(glyph_idx);
    let mut pos = 0usize;
    let mut pen = Vec2::new(dx, dy);

    while pos < cmds.len() {
        let op = cmds[pos];
        pos += 1;
        match op {
            CMD_MOVE_TO => {
                if pos + 2 > cmds.len() {
                    break;
                }
                let x = (cmds[pos] as i8 as f64) / 64.0 + dx;
                let y = (cmds[pos + 1] as i8 as f64) / 64.0 + dy;
                pen = Vec2::new(x, y);
                pos += 2;
            }
            CMD_LINE_TO => {
                if pos + 2 > cmds.len() {
                    break;
                }
                let x = (cmds[pos] as i8 as f64) / 64.0 + dx;
                let y = (cmds[pos + 1] as i8 as f64) / 64.0 + dy;
                let next = Vec2::new(x, y);
                emit(StrokeSegmentF64::Line { p0: pen, p1: next });
                pen = next;
                pos += 2;
            }
            CMD_QUAD_TO => {
                if pos + 4 > cmds.len() {
                    break;
                }
                let cx = (cmds[pos] as i8 as f64) / 64.0 + dx;
                let cy = (cmds[pos + 1] as i8 as f64) / 64.0 + dy;
                let nx = (cmds[pos + 2] as i8 as f64) / 64.0 + dx;
                let ny = (cmds[pos + 3] as i8 as f64) / 64.0 + dy;
                let ctrl = Vec2::new(cx, cy);
                let next = Vec2::new(nx, ny);
                if !(pen == ctrl && ctrl == next) {
                    emit(StrokeSegmentF64::Quad {
                        p0: pen,
                        p1: ctrl,
                        p2: next,
                    });
                }
                pen = next;
                pos += 4;
            }
            CMD_ARC_TO => {
                if pos + 3 > cmds.len() {
                    break;
                }
                let nx = (cmds[pos] as i8 as f64) / 64.0 + dx;
                let ny = (cmds[pos + 1] as i8 as f64) / 64.0 + dy;
                let bulge = (cmds[pos + 2] as i8 as f64) / 64.0;
                let next = Vec2::new(nx, ny);
                if !(pen == next && bulge == 0.0) {
                    emit(StrokeSegmentF64::Arc {
                        p0: pen,
                        p1: next,
                        bulge,
                    });
                }
                pen = next;
                pos += 3;
            }
            CMD_SUB_U16 => {
                if pos + 4 > cmds.len() {
                    break;
                }
                let cp = u16::from_le_bytes([cmds[pos], cmds[pos + 1]]) as u32;
                let sdx = dx + (cmds[pos + 2] as i8 as f64) / 64.0;
                let sdy = dy + (cmds[pos + 3] as i8 as f64) / 64.0;
                pos += 4;
                let (sub_idx, _, _) = lookup_glyph_mode1(cp);
                for_each_stroke_f64_inner(sub_idx, sdx, sdy, depth + 1, emit);
            }
            _ => break,
        }
    }
}
