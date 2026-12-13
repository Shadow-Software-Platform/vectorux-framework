//! Canonical `VUXB` v1.0 Binary Wire Codec & Zero-Decompression `O(h)` Streaming Query Engine
//! (`VUX-SPEC-03` §3.3.1, §4.1–§4.5, `DEF-P3-03` hardened).
//!
//! Architectural guarantees:
//! - `VuxbView::parse`, `query_point`, and `for_each_leaf_record` compile under
//!   `#[cfg(feature = "f64")]` with **zero heap allocations** (works even when `alloc` is OFF).
//! - Immune to `dims = 0x4000_0000` 68-byte OOM bombs (exact Section 1 length validation),
//!   34-GB `LEAF_ZERO_VARIANCE` OOM bombs (`DecodeBudget` pre-allocation enforcement + zero-alloc
//!   streaming), cyclic tree pointers (monotonic slice shrinking via `right_skip_bytes`), shift
//!   overflows (`bw == 0 / 32 / 64`), reserved bits, non-finite payloads, and trailing garbage.
//! - Exact 0-ULP IEEE-754 bit-exact round-trip for both `f32` and `f64` (preserving `-0.0` vs
//!   `+0.0` and `i32::MIN` / `i64::MIN` wrapping deltas).

#[cfg(feature = "alloc")]
use alloc::vec;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

#[cfg(feature = "alloc")]
use vux_math::det_f64::{
    ceil_f64, copysign_f64, floor_f64, hypot_f64, round_ties_even_f64, scalbn_f64,
};
use vux_math::det_f64::{abs_f64, require_finite, sqrt_f64};
use vux_math::{VuxError, crc32_ieee, sha256};

#[cfg(feature = "alloc")]
use vux_math::VuxDiagnostic;

#[cfg(feature = "alloc")]
use crate::data_bsp::{ColResidualPlan, QuantizedHyperplane, build_data_bsp};
#[cfg(feature = "alloc")]
use crate::stiefel::StiefelFrame;

pub use crate::{DEFAULT_MAX_DECODE_ALLOC_BYTES, MAX_DATA_BSP_DEPTH};

/// Canonical 6-byte magic + v1.0 version prefix (`"VUXB\x01\x00"`).
pub const VUXB_MAGIC_VERSION: [u8; 6] = [0x56, 0x55, 0x58, 0x42, 0x01, 0x00];

/// Fixed `VUXB` v1.0 header size in bytes (formal supersession of 32-byte draft header).
pub const VUXB_HEADER_BYTES: usize = 64;

// Header flag bit definitions (`VUX-SPEC-03` §4.2).
pub const FLAG_LOSSLESS: u16 = 0x0001;
pub const FLAG_F64_PRECISION: u16 = 0x0002;
pub const FLAG_HAS_INTERNAL_AABB: u16 = 0x0004;
pub const FLAG_HAS_INTERNAL_CENTROID: u16 = 0x0008;
pub const FLAG_HAS_LEAF_COV: u16 = 0x0010;
pub const FLAG_INCOMPRESSIBLE_FALLBACK: u16 = 0x0020;
pub const FLAG_HAS_SHA256_FOOTER: u16 = 0x0040;
pub const FLAG_HAS_STIEFEL_INIT: u16 = 0x0080;
pub const FLAG_HAS_LEAF_LOWRANK_COV: u16 = 0x0100;
pub const FLAGS_KNOWN_MASK: u16 = 0x01FF;

// Section 2 node tag bytes (`VUX-SPEC-03` §4.4).
pub const NODE_TAG_LEAF: u8 = 0x00;
pub const NODE_TAG_AXIS_ALIGNED: u8 = 0x01;
pub const NODE_TAG_SPARSE_K: u8 = 0x02;
pub const NODE_TAG_OBLIQUE_PCA: u8 = 0x03;
pub const NODE_TAG_INCOMPRESSIBLE_RAW: u8 = 0x04;

// Leaf flag bits (`VUX-SPEC-03` §4.4 + adaptive per-column extension).
pub const LEAF_FLAG_ZERO_VARIANCE: u8 = 0x01;
pub const LEAF_FLAG_HAS_ROW_IDS: u8 = 0x02;
pub const LEAF_FLAG_CODEC_MASK: u8 = 0x1C;
pub const LEAF_FLAG_RESERVED_MASK: u8 = 0xE0;

// Per-leaf residual codec identifiers (encoded in bits 2..4 of `leaf_flags`).
pub const RESIDUAL_CODEC_NONE: u8 = 0;
pub const RESIDUAL_CODEC_SORTABLE_BITPACK: u8 = 1;
pub const RESIDUAL_CODEC_CENTROID_XOR: u8 = 2;
pub const RESIDUAL_CODEC_RAW_COLUMNAR: u8 = 3;
pub const RESIDUAL_CODEC_ADAPTIVE_COL: u8 = 4;
/// Alias for `RESIDUAL_CODEC_ADAPTIVE_COL` (`codec = 4`).
pub const LEAF_CODEC_ADAPTIVE_COL: u8 = RESIDUAL_CODEC_ADAPTIVE_COL;

// Per-column codec identifiers inside `LEAF_CODEC_ADAPTIVE_COL` (`codec = 4`).
pub const COL_CODEC_CONST: u8 = 0;
pub const COL_CODEC_DICT: u8 = 1;
pub const COL_CODEC_SORTABLE_BITPACK: u8 = 2;
pub const COL_CODEC_CENTROID_XOR: u8 = 3;
pub const COL_CODEC_RAW: u8 = 4;
/// Maximum unique exact IEEE-754 bit patterns permitted in `COL_CODEC_DICT` (`DEF-P3-03`).
pub const MAX_COL_DICT_LEN: usize = 16;

/// Canonical dictionary index bit-width `ceil(log2(dict_len))` for `dict_len in 1..=16`.
#[inline]
pub(crate) const fn dict_index_bit_width(dict_len: usize) -> u8 {
    if dict_len <= 1 {
        0
    } else {
        (usize::BITS - (dict_len - 1).leading_zeros()) as u8
    }
}

/// Tier 1 hyperplane split family selection (`VUX-SPEC-03` §3.3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitStrategy {
    /// Axis-Aligned Variance-Optimal BSP (KD-BSP: 1 axis + 1 threshold).
    AxisAligned,
    /// Sparse `k`-Axis Oblique BSP (`2 <= k < N` top covariance eigenvector components).
    SparseKAxis { max_k: u16 },
    /// Full Oblique Principal-Axis PCA-BSP (`N`-D unit normal via deterministic power iteration).
    ObliquePca,
    /// Hybrid Lagrangian BFOS evaluator choosing best of Axis, Sparse-k, and Oblique per node.
    HybridBfos,
}

/// Ergonomic alias matching computational geometry terminology.
pub type SplitPolicy = SplitStrategy;

/// Wire scalar precision (`f32` primary or `f64` secondary).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataPrecision {
    F32,
    F64,
}

/// Mandatory OOM-bomb defense ceiling enforced prior to every decoder allocation (`DEF-P3-03`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodeBudget {
    pub max_records: usize,
    pub max_alloc_bytes: usize,
}

impl Default for DecodeBudget {
    #[inline]
    fn default() -> Self {
        Self {
            max_records: 10_000_000,
            max_alloc_bytes: DEFAULT_MAX_DECODE_ALLOC_BYTES,
        }
    }
}

/// Decoded 64-byte `VUXB` v1.0 file header (`VUX-SPEC-03` §3.3.1, §4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VuxbHeader {
    pub version_major: u8,
    pub version_minor: u8,
    pub flags: u16,
    pub dims: u32,
    pub record_count: u64,
    pub node_count: u32,
    pub leaf_count: u32,
    pub max_depth: u16,
    pub normal_q_bits: u8,
    pub scalar_q_bits: u8,
    pub meta_offset: u32,
    pub tree_offset: u64,
    pub tree_byte_len: u64,
    pub footer_offset: u64,
    pub header_crc32: u32,
}

impl VuxbHeader {
    #[inline]
    pub const fn is_lossless(&self) -> bool {
        (self.flags & FLAG_LOSSLESS) != 0
    }

    #[inline]
    pub const fn precision(&self) -> DataPrecision {
        if (self.flags & FLAG_F64_PRECISION) != 0 {
            DataPrecision::F64
        } else {
            DataPrecision::F32
        }
    }

    #[inline]
    pub const fn scalar_bytes(&self) -> usize {
        if (self.flags & FLAG_F64_PRECISION) != 0 {
            8
        } else {
            4
        }
    }

    #[inline]
    pub const fn has_internal_aabb(&self) -> bool {
        (self.flags & FLAG_HAS_INTERNAL_AABB) != 0
    }

    #[inline]
    pub const fn has_internal_centroid(&self) -> bool {
        (self.flags & FLAG_HAS_INTERNAL_CENTROID) != 0
    }

    #[inline]
    pub const fn has_leaf_cov(&self) -> bool {
        (self.flags & FLAG_HAS_LEAF_COV) != 0
    }

    #[inline]
    pub const fn is_incompressible_fallback(&self) -> bool {
        (self.flags & FLAG_INCOMPRESSIBLE_FALLBACK) != 0
    }

    #[inline]
    pub const fn has_sha256_footer(&self) -> bool {
        (self.flags & FLAG_HAS_SHA256_FOOTER) != 0
    }

    #[inline]
    pub const fn has_stiefel_init(&self) -> bool {
        (self.flags & FLAG_HAS_STIEFEL_INIT) != 0
    }

    #[inline]
    pub const fn has_leaf_lowrank_cov(&self) -> bool {
        (self.flags & FLAG_HAS_LEAF_LOWRANK_COV) != 0
    }
}

/// Complete configuration for Tier 1 Data BSP construction & `VUXB` v1.0 encoding (`VUX-SPEC-03` §3.3.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DataBspConfig {
    pub strategy: SplitStrategy,
    pub precision: DataPrecision,
    pub lossless: bool,
    pub lambda: f64,
    pub target_rmse: Option<f64>,
    pub max_linf_tol: Option<f64>,
    pub alpha_balance: f64,
    pub min_leaf_size: usize,
    pub store_internal_aabb: bool,
    pub store_internal_centroid: bool,
    pub store_leaf_cov: bool,
    pub store_sha256_footer: bool,
    pub store_stiefel_init: bool,
    pub store_row_ids: bool,
    pub store_leaf_lowrank_cov: bool,
}

impl Default for DataBspConfig {
    fn default() -> Self {
        Self {
            strategy: SplitStrategy::HybridBfos,
            precision: DataPrecision::F32,
            lossless: true,
            lambda: 0.0,
            target_rmse: None,
            max_linf_tol: None,
            alpha_balance: 0.15,
            min_leaf_size: 16,
            store_internal_aabb: true,
            store_internal_centroid: false,
            store_leaf_cov: false,
            store_sha256_footer: false,
            store_stiefel_init: false,
            store_row_ids: false,
            store_leaf_lowrank_cov: false,
        }
    }
}

/// Exact streaming query telemetry reporting bytes scanned directly on compressed `VUXB` buffers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QueryStats {
    pub nodes_visited: u32,
    pub leaves_decoded: u32,
    pub bytes_touched: usize,
    pub total_file_bytes: usize,
}

impl QueryStats {
    /// Alias for `bytes_touched` reporting exact compressed bytes read by the query.
    #[inline]
    pub const fn bytes_scanned(&self) -> usize {
        self.bytes_touched
    }

    /// Fraction of file bytes touched in `[0.0, 1.0]`.
    #[inline]
    pub fn scan_fraction(&self) -> f64 {
        if self.total_file_bytes == 0 {
            0.0
        } else {
            (self.bytes_touched as f64) / (self.total_file_bytes as f64)
        }
    }
}

/// Result of zero-alloc `O(h)` point-in-cell lookup on a compressed `VUXB` stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointQueryHit {
    pub leaf_id: u32,
    pub leaf_point_count: u32,
    pub depth: u16,
    pub leaf_byte_offset: u64,
    pub leaf_byte_len: u64,
    pub stats: QueryStats,
}

/// Type alias for a single `k`-NN hit `(euclidean_distance, record_coordinates)`.
#[cfg(feature = "alloc")]
pub type KnnHit = (f64, Vec<f64>);

/// Exact aggregate statistics over a bounding range query (`VUX-SPEC-03` §3.3.1).
#[cfg(feature = "alloc")]
#[derive(Debug, Clone, PartialEq)]
pub struct AggregateStats {
    pub count: u64,
    pub mean: Vec<f64>,
    pub variance: Vec<f64>,
}

/// Lightweight compressed leaf summary extracted without decompressing leaf residuals (for Stiefel 3D LOD).
#[cfg(feature = "alloc")]
#[derive(Debug, Clone, PartialEq)]
pub struct LeafCellSummary {
    pub leaf_id: u32,
    pub point_count: u32,
    pub leaf_byte_offset: u64,
    pub centroid: Vec<f64>,
    pub stddevs: Vec<f64>,
}

/// Decoded rank-`<= 3` leaf covariance summary (`FLAG_HAS_LEAF_LOWRANK_COV = 0x0100`).
#[cfg(feature = "alloc")]
#[derive(Debug, Clone, PartialEq)]
pub struct LeafLowrankCov {
    pub leaf_id: u32,
    pub point_count: u32,
    pub leaf_byte_offset: u64,
    pub centroid: Vec<f64>,
    pub rank: u8,
    pub sigma_res_sq: f64,
    pub factors: Vec<Vec<f64>>,
}

// ============================================================================
// Exact Order-Preserving Sortable-Int, ZigZag, Quantization & Bit-Pack Helpers
// ============================================================================

/// Order-preserving IEEE-754 `f32 -> u32` bijection (preserves `-0.0` vs `+0.0`).
#[inline]
pub fn f32_to_sortable_u32(v: f32) -> u32 {
    let b = v.to_bits();
    if (b & 0x8000_0000) != 0 {
        !b
    } else {
        b ^ 0x8000_0000
    }
}

/// Exact inverse of `f32_to_sortable_u32`.
#[inline]
pub fn sortable_u32_to_f32(s: u32) -> f32 {
    let b = if (s & 0x8000_0000) != 0 {
        s ^ 0x8000_0000
    } else {
        !s
    };
    f32::from_bits(b)
}

/// Order-preserving IEEE-754 `f64 -> u64` bijection (preserves `-0.0` vs `+0.0`).
#[inline]
pub fn f64_to_sortable_u64(v: f64) -> u64 {
    let b = v.to_bits();
    if (b & 0x8000_0000_0000_0000) != 0 {
        !b
    } else {
        b ^ 0x8000_0000_0000_0000
    }
}

/// Exact inverse of `f64_to_sortable_u64`.
#[inline]
pub fn sortable_u64_to_f64(s: u64) -> f64 {
    let b = if (s & 0x8000_0000_0000_0000) != 0 {
        s ^ 0x8000_0000_0000_0000
    } else {
        !s
    };
    f64::from_bits(b)
}

/// Overflow-safe ZigZag encoding for `i32` (handles `i32::MIN` cleanly via wrapping shift).
#[inline]
pub const fn zigzag_encode_u32(delta: i32) -> u32 {
    (delta as u32).wrapping_shl(1) ^ ((delta >> 31) as u32)
}

/// Exact inverse of `zigzag_encode_u32` (handles `0xFFFF_FFFF -> i32::MIN`).
#[inline]
pub const fn zigzag_decode_u32(zz: u32) -> i32 {
    ((zz >> 1) ^ (zz & 1).wrapping_neg()) as i32
}

/// Overflow-safe ZigZag encoding for `i64` (handles `i64::MIN` cleanly via wrapping shift).
#[inline]
pub const fn zigzag_encode_u64(delta: i64) -> u64 {
    (delta as u64).wrapping_shl(1) ^ ((delta >> 63) as u64)
}

/// Exact inverse of `zigzag_encode_u64` (handles `u64::MAX -> i64::MIN`).
#[inline]
pub const fn zigzag_decode_u64(zz: u64) -> i64 {
    ((zz >> 1) ^ (zz & 1).wrapping_neg()) as i64
}

#[cfg(feature = "alloc")]
#[inline]
fn f64_power2_exp_vuxb(pos_finite: f64) -> i32 {
    let bits = pos_finite.to_bits();
    let biased = ((bits >> 52) & 0x7FF) as i32;
    if biased == 0 { -1022 } else { biased - 1023 }
}

/// Overflow-safe normalization of `val` into `[0.0, 1.0]` over `[lo, hi]`, handling
/// `hi - lo == +Inf` (e.g. `[-1e308, +1e308]`) via exact half-span `0.5 * hi - 0.5 * lo`.
#[cfg(feature = "alloc")]
#[inline]
pub(crate) fn norm_in_unit_interval(val: f64, lo: f64, hi: f64) -> Option<f64> {
    if hi <= lo {
        return None;
    }
    let span = hi - lo;
    let t = if span.is_finite() {
        if span <= 0.0 {
            return None;
        }
        (val - lo) / span
    } else {
        let half_span = 0.5 * hi - 0.5 * lo;
        if half_span <= 0.0 || !half_span.is_finite() {
            return None;
        }
        (0.5 * val - 0.5 * lo) / half_span
    };
    Some(t.clamp(0.0, 1.0))
}

/// Overflow-safe linear interpolation on `[lo, hi]` for `t in [0.0, 1.0]`, exact and monotonic
/// even when `hi - lo == +Inf` (e.g. `[-1e308, +1e308]`).
#[inline]
pub(crate) fn lerp_in_interval(t: f64, lo: f64, hi: f64) -> f64 {
    if hi <= lo {
        return lo;
    }
    let span = hi - lo;
    if span.is_finite() {
        lo + t * span
    } else {
        let v = (1.0 - t) * lo + t * hi;
        if v.is_finite() {
            v
        } else {
            let half_span = 0.5 * hi - 0.5 * lo;
            if t <= 0.5 {
                lo + (2.0 * t) * half_span
            } else {
                hi - (2.0 * (1.0 - t)) * half_span
            }
        }
    }
}

#[cfg(feature = "alloc")]
#[inline]
pub(crate) fn quantize_scalar_u16(val: f64, g_min: f64, g_max: f64) -> u16 {
    let Some(t) = norm_in_unit_interval(val, g_min, g_max) else {
        return 0;
    };
    round_ties_even_f64(t * 65_535.0).clamp(0.0, 65_535.0) as u16
}

#[inline]
pub(crate) fn dequantize_scalar_u16(q: u16, g_min: f64, g_max: f64) -> f64 {
    lerp_in_interval((q as f64) / 65_535.0, g_min, g_max)
}

/// Overflow-safe quantization of a non-negative stddev against `[0, g_max - g_min]`.
#[cfg(feature = "alloc")]
#[inline]
pub(crate) fn quantize_stddev_u16(stddev: f64, g_min: f64, g_max: f64) -> u16 {
    if g_max <= g_min || stddev <= 0.0 || !stddev.is_finite() {
        return 0;
    }
    let span = g_max - g_min;
    let t = if span.is_finite() {
        (stddev / span).clamp(0.0, 1.0)
    } else {
        let half_span = 0.5 * g_max - 0.5 * g_min;
        if half_span <= 0.0 || !half_span.is_finite() {
            return 0;
        }
        ((0.5 * stddev) / half_span).clamp(0.0, 1.0)
    };
    round_ties_even_f64(t * 65_535.0).clamp(0.0, 65_535.0) as u16
}

/// Overflow-safe inverse of `quantize_stddev_u16`.
#[cfg(feature = "alloc")]
#[inline]
pub(crate) fn dequantize_stddev_u16(q: u16, g_min: f64, g_max: f64) -> f64 {
    if g_max <= g_min || q == 0 {
        return 0.0;
    }
    let t = (q as f64) / 65_535.0;
    let span = g_max - g_min;
    if span.is_finite() {
        t * span
    } else {
        let half_span = 0.5 * g_max - 0.5 * g_min;
        let half_val = t * half_span;
        let full = half_val + half_val;
        if full.is_finite() { full } else { f64::MAX }
    }
}

/// Floor-rounded conservative AABB min quantization ensuring `dequantize(min_q) <= val`.
#[cfg(feature = "alloc")]
#[inline]
pub(crate) fn quantize_aabb_min_u16(val: f64, g_min: f64, g_max: f64) -> u16 {
    let Some(t) = norm_in_unit_interval(val, g_min, g_max) else {
        return 0;
    };
    let mut q = floor_f64(t * 65_535.0).clamp(0.0, 65_535.0) as u16;
    while q > 0 && dequantize_scalar_u16(q, g_min, g_max) > val {
        q -= 1;
    }
    q
}

/// Ceil-rounded conservative AABB max quantization ensuring `dequantize(max_q) >= val`.
#[cfg(feature = "alloc")]
#[inline]
pub(crate) fn quantize_aabb_max_u16(val: f64, g_min: f64, g_max: f64) -> u16 {
    let Some(t) = norm_in_unit_interval(val, g_min, g_max) else {
        return 0;
    };
    let mut q = ceil_f64(t * 65_535.0).clamp(0.0, 65_535.0) as u16;
    while q < 65_535 && dequantize_scalar_u16(q, g_min, g_max) < val {
        q += 1;
    }
    q
}

/// Canonical dequantization of a single quantized normal component (`i16` Q1.15 or `i8` Q1.7).
///
/// Uses exact IEEE-754 division `(q as f64) / denom` identically in BOTH encoder and decoder.
#[inline]
pub(crate) fn dequantize_normal_comp(q: i16, q16: bool) -> f64 {
    if q16 {
        (q as f64) / 32_767.0
    } else {
        (q as i8 as f64) / 127.0
    }
}

/// Shared unit-normal reconstruction summary for bit-exact encoder/decoder closed-loop parity.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UnitNormalParams {
    pub(crate) last_v: f64,
    pub(crate) inv_nrm: Option<f64>,
    pub(crate) best_idx: usize,
}

/// Zero-alloc canonical unit-sphere normal parameter computation (`VUX-SPEC-01` §6.1 & `VUX-SPEC-03` §4.4).
///
/// Clamps `1.0 - sum(hat_j^2)` at `0.0` before `sqrt_f64` (ZERO `NaN`s!) and falls back to
/// `e_{best_idx}` if reconstructed norm `<= 1e-12`.
pub(crate) fn compute_unit_normal_params<F>(
    m_minus_1: usize,
    last_sign: u8,
    q16: bool,
    mut get_q: F,
) -> Result<UnitNormalParams, VuxError>
where
    F: FnMut(usize) -> Result<i16, VuxError>,
{
    let mut sum_sq = 0.0f64;
    let mut best_idx = 0usize;
    let mut best_abs = -1.0f64;

    for i in 0..m_minus_1 {
        let v = dequantize_normal_comp(get_q(i)?, q16);
        sum_sq += v * v;
        let av = abs_f64(v);
        if av > best_abs {
            best_abs = av;
            best_idx = i;
        }
    }
    let rem = (1.0 - sum_sq).max(0.0);
    let last_v = if last_sign != 0 {
        sqrt_f64(rem)
    } else {
        -sqrt_f64(rem)
    };
    if abs_f64(last_v) > best_abs {
        best_idx = m_minus_1;
    }

    let nrm = sqrt_f64(sum_sq + last_v * last_v);
    let inv_nrm = if nrm > 1.0e-12 {
        Some(1.0 / nrm)
    } else {
        None
    };

    Ok(UnitNormalParams {
        last_v,
        inv_nrm,
        best_idx,
    })
}

/// Closed-loop unit-sphere normal reconstruction (`VUX-SPEC-01` §6.1 & `VUX-SPEC-03` §4.4).
///
/// Calls the exact same `compute_unit_normal_params` and `dequantize_normal_comp` helpers used by
/// `VuxbView::eval_hyperplane_dot` so encoder and decoder share 100.00% bit-exact hyperplane parity.
#[cfg(feature = "alloc")]
pub(crate) fn dequantize_unit_normal(q_components: &[i16], last_sign: u8, q16: bool) -> Vec<f64> {
    let m_minus_1 = q_components.len();
    let m = m_minus_1 + 1;
    let params =
        compute_unit_normal_params(m_minus_1, last_sign, q16, |i| Ok(q_components[i]))
            .expect("in-memory slice accessor cannot fail");
    let mut out = vec![0.0; m];
    if let Some(inv) = params.inv_nrm {
        for (i, &q) in q_components.iter().enumerate() {
            out[i] = dequantize_normal_comp(q, q16) * inv;
        }
        out[m_minus_1] = params.last_v * inv;
    } else {
        out[params.best_idx] = 1.0;
    }
    out
}

/// Shift-safe LSB-first bitstream writer supporting all `bw in 0..=64` (zero shift overflow!).
#[cfg(feature = "alloc")]
fn write_bits_lsb(out: &mut Vec<u8>, bit_pos: &mut usize, mut val: u64, mut bw: u8) {
    while bw > 0 {
        let byte_idx = *bit_pos >> 3;
        let bit_off = (*bit_pos & 7) as u8;
        if byte_idx == out.len() {
            out.push(0);
        }
        let take = bw.min(8 - bit_off);
        let mask = if take == 8 { 0xFFu8 } else { (1u8 << take) - 1 };
        out[byte_idx] |= ((val as u8) & mask) << bit_off;
        val >>= take;
        *bit_pos += take as usize;
        bw -= take;
    }
}

/// Shift-safe LSB-first bitstream reader supporting all `bw in 0..=64` (zero shift overflow!).
#[inline]
fn read_bits_lsb(bytes: &[u8], bit_pos: &mut usize, bw: u8) -> Result<u64, VuxError> {
    let mut out = 0u64;
    let mut written = 0u8;
    let mut rem = bw;
    while rem > 0 {
        let byte_idx = *bit_pos >> 3;
        if byte_idx >= bytes.len() {
            return Err(VuxError::CorruptStream);
        }
        let bit_off = (*bit_pos & 7) as u8;
        let take = rem.min(8 - bit_off);
        let mask = if take == 8 { 0xFFu8 } else { (1u8 << take) - 1 };
        let chunk = (bytes[byte_idx] >> bit_off) & mask;
        out |= (chunk as u64) << written;
        *bit_pos += take as usize;
        written += take;
        rem -= take;
    }
    Ok(out)
}

#[inline]
fn read_u8(bytes: &[u8], pos: &mut usize) -> Result<u8, VuxError> {
    if *pos >= bytes.len() {
        return Err(VuxError::CorruptStream);
    }
    let v = bytes[*pos];
    *pos += 1;
    Ok(v)
}

#[inline]
fn read_u16_le(bytes: &[u8], pos: &mut usize) -> Result<u16, VuxError> {
    let end = pos.checked_add(2).ok_or(VuxError::CorruptStream)?;
    if end > bytes.len() {
        return Err(VuxError::CorruptStream);
    }
    let v = u16::from_le_bytes([bytes[*pos], bytes[*pos + 1]]);
    *pos = end;
    Ok(v)
}

#[inline]
fn read_i16_le(bytes: &[u8], pos: &mut usize) -> Result<i16, VuxError> {
    Ok(read_u16_le(bytes, pos)? as i16)
}

#[inline]
fn read_u32_le(bytes: &[u8], pos: &mut usize) -> Result<u32, VuxError> {
    let end = pos.checked_add(4).ok_or(VuxError::CorruptStream)?;
    if end > bytes.len() {
        return Err(VuxError::CorruptStream);
    }
    let v = u32::from_le_bytes([
        bytes[*pos],
        bytes[*pos + 1],
        bytes[*pos + 2],
        bytes[*pos + 3],
    ]);
    *pos = end;
    Ok(v)
}

#[inline]
fn read_u64_le(bytes: &[u8], pos: &mut usize) -> Result<u64, VuxError> {
    let end = pos.checked_add(8).ok_or(VuxError::CorruptStream)?;
    if end > bytes.len() {
        return Err(VuxError::CorruptStream);
    }
    let v = u64::from_le_bytes([
        bytes[*pos],
        bytes[*pos + 1],
        bytes[*pos + 2],
        bytes[*pos + 3],
        bytes[*pos + 4],
        bytes[*pos + 5],
        bytes[*pos + 6],
        bytes[*pos + 7],
    ]);
    *pos = end;
    Ok(v)
}

#[inline]
fn read_scalar_finite(bytes: &[u8], pos: &mut usize, is_f64: bool) -> Result<f64, VuxError> {
    if is_f64 {
        let bits = read_u64_le(bytes, pos)?;
        let v = f64::from_bits(bits);
        if !v.is_finite() {
            return Err(VuxError::CorruptStream);
        }
        Ok(v)
    } else {
        let bits = read_u32_le(bytes, pos)?;
        let v = f32::from_bits(bits);
        if !v.is_finite() {
            return Err(VuxError::CorruptStream);
        }
        Ok(v as f64)
    }
}

#[inline]
fn read_scalar_at(bytes: &[u8], offset: usize, is_f64: bool) -> Result<f64, VuxError> {
    let mut pos = offset;
    read_scalar_finite(bytes, &mut pos, is_f64)
}

#[inline]
fn read_scalar_bits_at(bytes: &[u8], offset: usize, is_f64: bool) -> Result<u64, VuxError> {
    let mut pos = offset;
    if is_f64 {
        read_u64_le(bytes, &mut pos)
    } else {
        Ok(read_u32_le(bytes, &mut pos)? as u64)
    }
}

/// Zero-copy, zero-decompression borrowed view over a validated `VUXB` v1.0 binary stream.
#[derive(Debug, Clone, Copy)]
pub struct VuxbView<'a> {
    bytes: &'a [u8],
    header: VuxbHeader,
}

/// Parsed internal node header layout within a slice (zero heap allocation!).
struct ParsedInternalHeader<'a> {
    tag: u8,
    right_skip_bytes: usize,
    /// Hyperplane payload bytes inside `slice` (for zero-alloc streaming dot/range eval).
    hp_slice: &'a [u8],
    threshold: f64,
    #[cfg(feature = "alloc")]
    aabb_slice: Option<&'a [u8]>,
    header_len: usize,
}

/// Parsed leaf node framing within a slice (zero heap allocation!).
struct ParsedLeafFrame<'a> {
    tag: u8,
    leaf_flags: u8,
    leaf_id: u32,
    point_count: u32,
    centroid_slice: &'a [u8],
    #[cfg(feature = "alloc")]
    stddevs_slice: Option<&'a [u8]>,
    #[cfg(feature = "alloc")]
    aabb_slice: Option<&'a [u8]>,
    #[cfg(feature = "alloc")]
    lowrank_cov_slice: Option<&'a [u8]>,
    residual_slice: &'a [u8],
    adaptive_desc_len: usize,
    is_const_record: bool,
    row_id_bw: u8,
    row_ids_slice: Option<&'a [u8]>,
    total_leaf_len: usize,
}

impl<'a> ParsedLeafFrame<'a> {
    /// Returns `true` iff every record in this `0x00` leaf is bit-identical to a single constant
    /// record (`LEAF_FLAG_ZERO_VARIANCE`, `RESIDUAL_CODEC_NONE`, `bw == [0; dims]` under
    /// `SORTABLE_BITPACK` / `CENTROID_XOR`, or `sum_bw == 0` under `LEAF_CODEC_ADAPTIVE_COL`) —
    /// guaranteeing O(dims) constant-leaf fast paths immune to `point_count = u32::MAX` CPU DoS.
    #[inline]
    fn is_constant_record(&self) -> bool {
        self.is_const_record
    }
}

#[cfg(all(feature = "alloc", feature = "splat"))]
pub(crate) type AabbBounds3 = ([f64; 3], [f64; 3]);

#[cfg(feature = "alloc")]
pub(crate) type VuxbEncodedWithGroups = (Vec<u8>, Vec<Vec<usize>>, Vec<Vec<usize>>);

impl<'a> VuxbView<'a> {
    /// Parses and exhaustively validates a `VUXB` v1.0 byte slice with **zero heap allocations**.
    ///
    /// Enforces all `DEF-P3-03` invariants:
    /// 1. Magic `"VUXB\x01\x00"` + 64-byte header + O(1) IEEE CRC32 check BEFORE Section 1 read.
    /// 2. Reserved header flag check (`UnsupportedFlags`), `dims >= 1` (`InvalidDimension`),
    ///    `max_depth <= 64` (`MaxNestingExceeded`), and exact Section 1 length guard
    ///    (`tree_offset == 64 + expected_meta`, rejecting 68 B `dims = 0x4000_0000` OOM bombs!).
    /// 3. Checked `u64` / `usize::try_from` framing for `tree_offset`, `tree_byte_len`, `footer_offset`.
    /// 4. Footer IEEE CRC32 + optional FIPS 180-4 SHA-256 verification.
    /// 5. Section 1 finiteness, `global_max[j] >= global_min[j]`, and `global_scale[j] >= 0.0`.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, VuxError> {
        if bytes.len() < VUXB_HEADER_BYTES {
            return Err(VuxError::InvalidFormat);
        }
        if bytes[0..6] != VUXB_MAGIC_VERSION {
            return Err(VuxError::InvalidFormat);
        }

        // Verify header CRC32 in O(1) before interpreting any untrusted field!
        let header_crc32 = u32::from_le_bytes([bytes[60], bytes[61], bytes[62], bytes[63]]);
        if crc32_ieee(&bytes[0..60]) != header_crc32 {
            return Err(VuxError::ChecksumMismatch);
        }

        let mut pos = 6usize;
        let flags = read_u16_le(bytes, &mut pos)?;
        if (flags & !FLAGS_KNOWN_MASK) != 0 {
            return Err(VuxError::UnsupportedFlags(flags));
        }

        let dims = read_u32_le(bytes, &mut pos)?;
        if dims == 0 {
            return Err(VuxError::InvalidDimension);
        }
        let record_count = read_u64_le(bytes, &mut pos)?;
        if record_count > u32::MAX as u64 {
            return Err(VuxError::CorruptStream);
        }
        let node_count = read_u32_le(bytes, &mut pos)?;
        let leaf_count = read_u32_le(bytes, &mut pos)?;
        let max_depth = read_u16_le(bytes, &mut pos)?;
        if max_depth > MAX_DATA_BSP_DEPTH {
            return Err(VuxError::MaxNestingExceeded {
                limit: MAX_DATA_BSP_DEPTH,
            });
        }

        let normal_q_bits = read_u8(bytes, &mut pos)?;
        if normal_q_bits != 16 && normal_q_bits != 8 {
            return Err(VuxError::CorruptStream);
        }
        let scalar_q_bits = read_u8(bytes, &mut pos)?;
        if scalar_q_bits != 16 {
            return Err(VuxError::CorruptStream);
        }

        let meta_offset = read_u32_le(bytes, &mut pos)?;
        if meta_offset != VUXB_HEADER_BYTES as u32 {
            return Err(VuxError::CorruptStream);
        }
        let tree_offset = read_u64_le(bytes, &mut pos)?;
        let tree_byte_len = read_u64_le(bytes, &mut pos)?;
        let footer_offset = read_u64_le(bytes, &mut pos)?;

        // Record-count structural invariants (`VUX-SPEC-03` §4.2).
        if record_count == 0 {
            if node_count != 0
                || leaf_count != 0
                || max_depth != 0
                || tree_byte_len != 0
                || (flags & FLAG_HAS_STIEFEL_INIT) != 0
                || (flags & FLAG_INCOMPRESSIBLE_FALLBACK) != 0
            {
                return Err(VuxError::CorruptStream);
            }
        } else {
            if node_count == 0
                || leaf_count == 0
                || leaf_count > node_count
                || tree_byte_len == 0
                || (node_count as u64) > tree_byte_len
            {
                return Err(VuxError::CorruptStream);
            }
            if (flags & FLAG_INCOMPRESSIBLE_FALLBACK) != 0
                && (node_count != 1 || leaf_count != 1 || max_depth != 0)
            {
                return Err(VuxError::CorruptStream);
            }
        }

        // Exact Section 1 length guard (`DEF-P3-03` — eliminates dims OOM bombs in O(1)!).
        let is_f64 = (flags & FLAG_F64_PRECISION) != 0;
        let p_bytes: u64 = if is_f64 { 8 } else { 4 };
        let base_meta = 4u64
            .checked_mul(dims as u64)
            .and_then(|v| v.checked_mul(p_bytes))
            .ok_or(VuxError::CorruptStream)?;
        let stiefel_meta = if (flags & FLAG_HAS_STIEFEL_INIT) != 0 {
            let padded = (dims as u64).max(3);
            24u64.checked_mul(padded).ok_or(VuxError::CorruptStream)?
        } else {
            0
        };
        let expected_tree_offset = (VUXB_HEADER_BYTES as u64)
            .checked_add(base_meta)
            .and_then(|v| v.checked_add(stiefel_meta))
            .ok_or(VuxError::CorruptStream)?;
        if tree_offset != expected_tree_offset {
            return Err(VuxError::CorruptStream);
        }

        let expected_footer_offset = tree_offset
            .checked_add(tree_byte_len)
            .ok_or(VuxError::CorruptStream)?;
        if footer_offset != expected_footer_offset {
            return Err(VuxError::CorruptStream);
        }

        let footer_len: u64 = if (flags & FLAG_HAS_SHA256_FOOTER) != 0 {
            36
        } else {
            4
        };
        let expected_eof = footer_offset
            .checked_add(footer_len)
            .ok_or(VuxError::CorruptStream)?;
        if expected_eof != bytes.len() as u64 {
            return Err(VuxError::CorruptStream);
        }

        let _tree_off_u = usize::try_from(tree_offset).map_err(|_| VuxError::CorruptStream)?;
        let footer_off_u = usize::try_from(footer_offset).map_err(|_| VuxError::CorruptStream)?;

        // Section 3: Integrity Footer verification (CRC32 + optional SHA-256).
        let mut fpos = footer_off_u;
        let payload_crc32 = read_u32_le(bytes, &mut fpos)?;
        if crc32_ieee(&bytes[0..footer_off_u]) != payload_crc32 {
            return Err(VuxError::ChecksumMismatch);
        }
        if (flags & FLAG_HAS_SHA256_FOOTER) != 0 {
            let expected_sha = sha256(&bytes[0..footer_off_u + 4]);
            if bytes[fpos..fpos + 32] != expected_sha {
                return Err(VuxError::ChecksumMismatch);
            }
        }

        // Section 1: Stream-validate all normalization & optional Stiefel floats (zero alloc!).
        let dims_u = dims as usize;
        let p_u = p_bytes as usize;
        let min_base = VUXB_HEADER_BYTES;
        let max_base = min_base + dims_u * p_u;
        let mean_base = max_base + dims_u * p_u;
        let scale_base = mean_base + dims_u * p_u;

        for j in 0..dims_u {
            let g_min = read_scalar_at(bytes, min_base + j * p_u, is_f64)?;
            let g_max = read_scalar_at(bytes, max_base + j * p_u, is_f64)?;
            let _g_mean = read_scalar_at(bytes, mean_base + j * p_u, is_f64)?;
            let g_scale = read_scalar_at(bytes, scale_base + j * p_u, is_f64)?;
            if g_max < g_min || g_scale < 0.0 {
                return Err(VuxError::CorruptStream);
            }
        }

        if (flags & FLAG_HAS_STIEFEL_INIT) != 0 {
            let padded = dims_u.max(3);
            let mut spos = scale_base + dims_u * p_u;
            for _ in 0..(padded * 3) {
                let _ = read_scalar_finite(bytes, &mut spos, true)?;
            }
        }

        Ok(Self {
            bytes,
            header: VuxbHeader {
                version_major: 1,
                version_minor: 0,
                flags,
                dims,
                record_count,
                node_count,
                leaf_count,
                max_depth,
                normal_q_bits,
                scalar_q_bits,
                meta_offset,
                tree_offset,
                tree_byte_len,
                footer_offset,
                header_crc32,
            },
        })
    }

    #[inline]
    pub fn header(&self) -> &VuxbHeader {
        &self.header
    }

    #[inline]
    fn global_min_at(&self, j: usize) -> f64 {
        let p = self.header.scalar_bytes();
        let off = VUXB_HEADER_BYTES + j * p;
        read_scalar_at(self.bytes, off, self.header.precision() == DataPrecision::F64).unwrap_or(0.0)
    }

    #[inline]
    fn global_max_at(&self, j: usize) -> f64 {
        let p = self.header.scalar_bytes();
        let dims = self.header.dims as usize;
        let off = VUXB_HEADER_BYTES + dims * p + j * p;
        read_scalar_at(self.bytes, off, self.header.precision() == DataPrecision::F64).unwrap_or(0.0)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn global_mean_at(&self, j: usize) -> f64 {
        let p = self.header.scalar_bytes();
        let dims = self.header.dims as usize;
        let off = VUXB_HEADER_BYTES + 2 * dims * p + j * p;
        read_scalar_at(self.bytes, off, self.header.precision() == DataPrecision::F64).unwrap_or(0.0)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn global_scale_at(&self, j: usize) -> f64 {
        let p = self.header.scalar_bytes();
        let dims = self.header.dims as usize;
        let off = VUXB_HEADER_BYTES + 3 * dims * p + j * p;
        read_scalar_at(self.bytes, off, self.header.precision() == DataPrecision::F64).unwrap_or(0.0)
    }

    #[inline]
    fn tree_slice(&self) -> &'a [u8] {
        let start = self.header.tree_offset as usize;
        let end = self.header.footer_offset as usize;
        &self.bytes[start..end]
    }

    /// Parses an internal node header (`0x01`/`0x02`/`0x03`) without heap allocations.
    fn parse_internal_header(&self, rem: &'a [u8]) -> Result<ParsedInternalHeader<'a>, VuxError> {
        if self.header.is_incompressible_fallback() {
            return Err(VuxError::CorruptStream);
        }
        let dims = self.header.dims as usize;
        let is_f64 = self.header.precision() == DataPrecision::F64;
        let normal_bytes_per_comp = if self.header.normal_q_bits == 16 { 2usize } else { 1usize };

        let mut pos = 0usize;
        let tag = read_u8(rem, &mut pos)?;
        let right_skip_u64 = read_u64_le(rem, &mut pos)?;
        let subtree_point_count = read_u32_le(rem, &mut pos)?;
        if subtree_point_count < 2 || (subtree_point_count as u64) > self.header.record_count {
            return Err(VuxError::CorruptStream);
        }

        let hp_start = pos;
        let threshold = match tag {
            NODE_TAG_AXIS_ALIGNED => {
                let axis_idx = read_u32_le(rem, &mut pos)?;
                if (axis_idx as usize) >= dims {
                    return Err(VuxError::CorruptStream);
                }
                read_scalar_finite(rem, &mut pos, is_f64)?
            }
            NODE_TAG_SPARSE_K => {
                let k = read_u16_le(rem, &mut pos)? as usize;
                if k < 2 || k >= dims {
                    return Err(VuxError::CorruptStream);
                }
                let mut prev_ax: Option<u32> = None;
                for _ in 0..k {
                    let ax = read_u32_le(rem, &mut pos)?;
                    if (ax as usize) >= dims {
                        return Err(VuxError::CorruptStream);
                    }
                    if let Some(prev) = prev_ax
                        && ax <= prev
                    {
                        return Err(VuxError::CorruptStream);
                    }
                    prev_ax = Some(ax);
                }
                let comp_bytes = (k - 1)
                    .checked_mul(normal_bytes_per_comp)
                    .ok_or(VuxError::CorruptStream)?;
                pos = pos.checked_add(comp_bytes).ok_or(VuxError::CorruptStream)?;
                if pos > rem.len() {
                    return Err(VuxError::CorruptStream);
                }
                let last_sign = read_u8(rem, &mut pos)?;
                if last_sign > 1 {
                    return Err(VuxError::CorruptStream);
                }
                read_scalar_finite(rem, &mut pos, is_f64)?
            }
            NODE_TAG_OBLIQUE_PCA => {
                let comp_bytes = dims
                    .saturating_sub(1)
                    .checked_mul(normal_bytes_per_comp)
                    .ok_or(VuxError::CorruptStream)?;
                pos = pos.checked_add(comp_bytes).ok_or(VuxError::CorruptStream)?;
                if pos > rem.len() {
                    return Err(VuxError::CorruptStream);
                }
                let last_sign = read_u8(rem, &mut pos)?;
                if last_sign > 1 {
                    return Err(VuxError::CorruptStream);
                }
                read_scalar_finite(rem, &mut pos, is_f64)?
            }
            _ => return Err(VuxError::CorruptStream),
        };
        let hp_slice = &rem[hp_start..pos];

        let _aabb_slice = if self.header.has_internal_aabb() {
            let aabb_len = dims.checked_mul(4).ok_or(VuxError::CorruptStream)?;
            let end = pos.checked_add(aabb_len).ok_or(VuxError::CorruptStream)?;
            if end > rem.len() {
                return Err(VuxError::CorruptStream);
            }
            let slice = &rem[pos..end];
            // Validate min_q[j] <= max_q[j] strictly!
            for j in 0..dims {
                let mn = u16::from_le_bytes([slice[j * 2], slice[j * 2 + 1]]);
                let mx = u16::from_le_bytes([
                    slice[dims * 2 + j * 2],
                    slice[dims * 2 + j * 2 + 1],
                ]);
                if mn > mx {
                    return Err(VuxError::CorruptStream);
                }
            }
            pos = end;
            Some(slice)
        } else {
            None
        };

        if self.header.has_internal_centroid() {
            let c_len = dims.checked_mul(2).ok_or(VuxError::CorruptStream)?;
            pos = pos.checked_add(c_len).ok_or(VuxError::CorruptStream)?;
            if pos > rem.len() {
                return Err(VuxError::CorruptStream);
            }
        }

        let right_skip_bytes =
            usize::try_from(right_skip_u64).map_err(|_| VuxError::CorruptStream)?;
        let rem_after = rem.len().saturating_sub(pos);
        if right_skip_bytes == 0 || right_skip_bytes >= rem_after {
            return Err(VuxError::CorruptStream);
        }

        Ok(ParsedInternalHeader {
            tag,
            right_skip_bytes,
            hp_slice,
            threshold,
            #[cfg(feature = "alloc")]
            aabb_slice: _aabb_slice,
            header_len: pos,
        })
    }

    /// Zero-alloc exact streaming hyperplane projection `n_hat . point`, executing the EXACT
    /// same IEEE-754 instruction sequence as `data_bsp.rs` (`dequantize_unit_normal`) so
    /// closed-loop `dot < threshold` partitioning and traversal parity is 100.00% bit-exact.
    fn eval_hyperplane_dot(
        &self,
        hdr: &ParsedInternalHeader<'_>,
        point: &[f64],
    ) -> Result<f64, VuxError> {
        let dims = self.header.dims as usize;
        let q16 = self.header.normal_q_bits == 16;

        match hdr.tag {
            NODE_TAG_AXIS_ALIGNED => {
                let mut p = 0usize;
                let axis = read_u32_le(hdr.hp_slice, &mut p)? as usize;
                Ok(point[axis])
            }
            NODE_TAG_SPARSE_K => {
                let mut p = 0usize;
                let k = read_u16_le(hdr.hp_slice, &mut p)? as usize;
                let axes_off = p;
                let comp_off = axes_off + k * 4;
                let comp_stride = if q16 { 2usize } else { 1usize };
                let last_sign = hdr.hp_slice[comp_off + (k - 1) * comp_stride];

                let read_q = |i: usize| -> Result<i16, VuxError> {
                    if q16 {
                        let mut cp = comp_off + i * 2;
                        read_i16_le(hdr.hp_slice, &mut cp)
                    } else {
                        Ok(hdr.hp_slice[comp_off + i] as i8 as i16)
                    }
                };

                let params = compute_unit_normal_params(k - 1, last_sign, q16, read_q)?;
                if let Some(inv) = params.inv_nrm {
                    let mut dot = 0.0f64;
                    for i in 0..(k - 1) {
                        let mut ap = axes_off + i * 4;
                        let ax = read_u32_le(hdr.hp_slice, &mut ap)? as usize;
                        let nh = dequantize_normal_comp(read_q(i)?, q16) * inv;
                        dot += nh * point[ax];
                    }
                    let mut lap = axes_off + (k - 1) * 4;
                    let last_ax = read_u32_le(hdr.hp_slice, &mut lap)? as usize;
                    let nh_last = params.last_v * inv;
                    dot += nh_last * point[last_ax];
                    Ok(dot)
                } else {
                    let mut bap = axes_off + params.best_idx * 4;
                    let best_ax = read_u32_le(hdr.hp_slice, &mut bap)? as usize;
                    Ok(point[best_ax])
                }
            }
            NODE_TAG_OBLIQUE_PCA => {
                let comp_stride = if q16 { 2usize } else { 1usize };
                let m_minus_1 = dims.saturating_sub(1);
                let last_sign = hdr.hp_slice[m_minus_1 * comp_stride];

                let read_q = |i: usize| -> Result<i16, VuxError> {
                    if q16 {
                        let mut cp = i * 2;
                        read_i16_le(hdr.hp_slice, &mut cp)
                    } else {
                        Ok(hdr.hp_slice[i] as i8 as i16)
                    }
                };

                let params = compute_unit_normal_params(m_minus_1, last_sign, q16, read_q)?;
                if let Some(inv) = params.inv_nrm {
                    let mut dot = 0.0f64;
                    for (i, &pi) in point.iter().enumerate().take(m_minus_1) {
                        let nh = dequantize_normal_comp(read_q(i)?, q16) * inv;
                        dot += nh * pi;
                    }
                    let nh_last = params.last_v * inv;
                    dot += nh_last * point[dims - 1];
                    Ok(dot)
                } else {
                    Ok(point[params.best_idx])
                }
            }
            _ => Err(VuxError::CorruptStream),
        }
    }

    /// Evaluates exact `(s_min, s_max)` of `n_hat . x - threshold` over box `[min_b, max_b]` (zero alloc!).
    #[cfg(feature = "alloc")]
    fn eval_hyperplane_box_range(
        &self,
        hdr: &ParsedInternalHeader<'_>,
        min_b: &[f64],
        max_b: &[f64],
    ) -> Result<(f64, f64), VuxError> {
        let dims = self.header.dims as usize;
        let q16 = self.header.normal_q_bits == 16;

        let finalize = |d_min: f64, d_max: f64| -> (f64, f64) {
            let lo = d_min - hdr.threshold;
            let hi = d_max - hdr.threshold;
            (
                if lo.is_nan() { f64::NEG_INFINITY } else { lo },
                if hi.is_nan() { f64::INFINITY } else { hi },
            )
        };

        match hdr.tag {
            NODE_TAG_AXIS_ALIGNED => {
                let mut p = 0usize;
                let axis = read_u32_le(hdr.hp_slice, &mut p)? as usize;
                Ok(finalize(min_b[axis], max_b[axis]))
            }
            NODE_TAG_SPARSE_K => {
                let mut p = 0usize;
                let k = read_u16_le(hdr.hp_slice, &mut p)? as usize;
                let axes_off = p;
                let comp_off = axes_off + k * 4;
                let comp_stride = if q16 { 2usize } else { 1usize };
                let last_sign = hdr.hp_slice[comp_off + (k - 1) * comp_stride];

                let read_q = |i: usize| -> Result<i16, VuxError> {
                    if q16 {
                        let mut cp = comp_off + i * 2;
                        read_i16_le(hdr.hp_slice, &mut cp)
                    } else {
                        Ok(hdr.hp_slice[comp_off + i] as i8 as i16)
                    }
                };

                let params = compute_unit_normal_params(k - 1, last_sign, q16, read_q)?;
                if let Some(inv) = params.inv_nrm {
                    let mut d_min = 0.0f64;
                    let mut d_max = 0.0f64;
                    for i in 0..(k - 1) {
                        let mut ap = axes_off + i * 4;
                        let ax = read_u32_le(hdr.hp_slice, &mut ap)? as usize;
                        let nh = dequantize_normal_comp(read_q(i)?, q16) * inv;
                        if nh >= 0.0 {
                            d_min += nh * min_b[ax];
                            d_max += nh * max_b[ax];
                        } else {
                            d_min += nh * max_b[ax];
                            d_max += nh * min_b[ax];
                        }
                    }
                    let mut lap = axes_off + (k - 1) * 4;
                    let last_ax = read_u32_le(hdr.hp_slice, &mut lap)? as usize;
                    let nh_last = params.last_v * inv;
                    if nh_last >= 0.0 {
                        d_min += nh_last * min_b[last_ax];
                        d_max += nh_last * max_b[last_ax];
                    } else {
                        d_min += nh_last * max_b[last_ax];
                        d_max += nh_last * min_b[last_ax];
                    }
                    Ok(finalize(d_min, d_max))
                } else {
                    let mut bap = axes_off + params.best_idx * 4;
                    let best_ax = read_u32_le(hdr.hp_slice, &mut bap)? as usize;
                    Ok(finalize(min_b[best_ax], max_b[best_ax]))
                }
            }
            NODE_TAG_OBLIQUE_PCA => {
                let comp_stride = if q16 { 2usize } else { 1usize };
                let m_minus_1 = dims.saturating_sub(1);
                let last_sign = hdr.hp_slice[m_minus_1 * comp_stride];

                let read_q = |i: usize| -> Result<i16, VuxError> {
                    if q16 {
                        let mut cp = i * 2;
                        read_i16_le(hdr.hp_slice, &mut cp)
                    } else {
                        Ok(hdr.hp_slice[i] as i8 as i16)
                    }
                };

                let params = compute_unit_normal_params(m_minus_1, last_sign, q16, read_q)?;
                if let Some(inv) = params.inv_nrm {
                    let mut d_min = 0.0f64;
                    let mut d_max = 0.0f64;
                    for i in 0..m_minus_1 {
                        let nh = dequantize_normal_comp(read_q(i)?, q16) * inv;
                        if nh >= 0.0 {
                            d_min += nh * min_b[i];
                            d_max += nh * max_b[i];
                        } else {
                            d_min += nh * max_b[i];
                            d_max += nh * min_b[i];
                        }
                    }
                    let last_ax = dims - 1;
                    let nh_last = params.last_v * inv;
                    if nh_last >= 0.0 {
                        d_min += nh_last * min_b[last_ax];
                        d_max += nh_last * max_b[last_ax];
                    } else {
                        d_min += nh_last * max_b[last_ax];
                        d_max += nh_last * min_b[last_ax];
                    }
                    Ok(finalize(d_min, d_max))
                } else {
                    Ok(finalize(min_b[params.best_idx], max_b[params.best_idx]))
                }
            }
            _ => Err(VuxError::CorruptStream),
        }
    }

    /// Parses and validates a leaf frame (`0x00` or `0x04`) starting at `slice[0]`.
    /// If `require_exact_exhaust` is true, enforces `pos == slice.len()` (`DEF-P3-03`).
    fn parse_leaf_frame(
        &self,
        slice: &'a [u8],
        require_exact_exhaust: bool,
    ) -> Result<ParsedLeafFrame<'a>, VuxError> {
        let dims = self.header.dims as usize;
        let is_f64 = self.header.precision() == DataPrecision::F64;
        let p_bytes = self.header.scalar_bytes();
        let mut pos = 0usize;
        let tag = read_u8(slice, &mut pos)?;

        if tag == NODE_TAG_INCOMPRESSIBLE_RAW {
            if !self.header.is_incompressible_fallback() {
                return Err(VuxError::CorruptStream);
            }
            let point_count = read_u32_le(slice, &mut pos)?;
            if point_count == 0 || (point_count as u64) != self.header.record_count {
                return Err(VuxError::CorruptStream);
            }
            let raw_byte_len_u64 = read_u64_le(slice, &mut pos)?;
            let expected_raw = (point_count as u64)
                .checked_mul(dims as u64)
                .and_then(|v| v.checked_mul(p_bytes as u64))
                .ok_or(VuxError::CorruptStream)?;
            if raw_byte_len_u64 != expected_raw {
                return Err(VuxError::CorruptStream);
            }
            let raw_len = usize::try_from(raw_byte_len_u64).map_err(|_| VuxError::CorruptStream)?;
            let end = pos.checked_add(raw_len).ok_or(VuxError::CorruptStream)?;
            if end > slice.len() {
                return Err(VuxError::CorruptStream);
            }
            let residual_slice = &slice[pos..end];
            pos = end;
            if require_exact_exhaust && pos != slice.len() {
                return Err(VuxError::CorruptStream);
            }
            return Ok(ParsedLeafFrame {
                tag,
                leaf_flags: 0,
                leaf_id: 0,
                point_count,
                centroid_slice: &[],
                #[cfg(feature = "alloc")]
                stddevs_slice: None,
                #[cfg(feature = "alloc")]
                aabb_slice: None,
                #[cfg(feature = "alloc")]
                lowrank_cov_slice: None,
                residual_slice,
                adaptive_desc_len: 0,
                is_const_record: false,
                row_id_bw: 0,
                row_ids_slice: None,
                total_leaf_len: pos,
            });
        }

        if tag != NODE_TAG_LEAF || self.header.is_incompressible_fallback() {
            return Err(VuxError::CorruptStream);
        }

        let leaf_flags = read_u8(slice, &mut pos)?;
        if (leaf_flags & LEAF_FLAG_RESERVED_MASK) != 0 {
            return Err(VuxError::CorruptStream);
        }
        let zero_var = (leaf_flags & LEAF_FLAG_ZERO_VARIANCE) != 0;
        let has_row_ids = (leaf_flags & LEAF_FLAG_HAS_ROW_IDS) != 0;
        let codec = (leaf_flags & LEAF_FLAG_CODEC_MASK) >> 2;

        if zero_var && codec != RESIDUAL_CODEC_NONE {
            return Err(VuxError::CorruptStream);
        }
        if !self.header.is_lossless() && codec != RESIDUAL_CODEC_NONE {
            return Err(VuxError::CorruptStream);
        }
        if self.header.is_lossless() && !zero_var && codec == RESIDUAL_CODEC_NONE {
            return Err(VuxError::CorruptStream);
        }

        let leaf_id = read_u32_le(slice, &mut pos)?;
        if leaf_id >= self.header.leaf_count {
            return Err(VuxError::CorruptStream);
        }
        let point_count = read_u32_le(slice, &mut pos)?;
        if point_count == 0 || (point_count as u64) > self.header.record_count {
            return Err(VuxError::CorruptStream);
        }

        // Centroid: exact [f32|f64; N] if lossless else [u16; N].
        let centroid_len = if self.header.is_lossless() {
            dims.checked_mul(p_bytes).ok_or(VuxError::CorruptStream)?
        } else {
            dims.checked_mul(2).ok_or(VuxError::CorruptStream)?
        };
        let c_end = pos.checked_add(centroid_len).ok_or(VuxError::CorruptStream)?;
        if c_end > slice.len() {
            return Err(VuxError::CorruptStream);
        }
        let centroid_slice = &slice[pos..c_end];
        if self.header.is_lossless() {
            for j in 0..dims {
                let _ = read_scalar_at(centroid_slice, j * p_bytes, is_f64)?;
            }
        }
        pos = c_end;

        let _stddevs_slice = if self.header.has_leaf_cov() {
            let slen = dims.checked_mul(2).ok_or(VuxError::CorruptStream)?;
            let send = pos.checked_add(slen).ok_or(VuxError::CorruptStream)?;
            if send > slice.len() {
                return Err(VuxError::CorruptStream);
            }
            let s = &slice[pos..send];
            pos = send;
            Some(s)
        } else {
            None
        };

        let _aabb_slice = if self.header.has_internal_aabb() {
            let alen = dims.checked_mul(4).ok_or(VuxError::CorruptStream)?;
            let aend = pos.checked_add(alen).ok_or(VuxError::CorruptStream)?;
            if aend > slice.len() {
                return Err(VuxError::CorruptStream);
            }
            let s = &slice[pos..aend];
            for j in 0..dims {
                let mn = u16::from_le_bytes([s[j * 2], s[j * 2 + 1]]);
                let mx = u16::from_le_bytes([s[dims * 2 + j * 2], s[dims * 2 + j * 2 + 1]]);
                if mn > mx {
                    return Err(VuxError::CorruptStream);
                }
            }
            pos = aend;
            Some(s)
        } else {
            None
        };

        let _lowrank_cov_slice = if self.header.has_leaf_lowrank_cov() {
            let lr_start = pos;
            let rank = read_u8(slice, &mut pos)?;
            if rank > 3 {
                return Err(VuxError::CorruptStream);
            }
            let sigma_res_sq = read_scalar_finite(slice, &mut pos, is_f64)?;
            if sigma_res_sq < 0.0 {
                return Err(VuxError::CorruptStream);
            }
            let factor_count = (rank as usize)
                .checked_mul(dims)
                .ok_or(VuxError::CorruptStream)?;
            let factor_bytes = factor_count
                .checked_mul(p_bytes)
                .ok_or(VuxError::CorruptStream)?;
            let lr_end = pos.checked_add(factor_bytes).ok_or(VuxError::CorruptStream)?;
            if lr_end > slice.len() {
                return Err(VuxError::CorruptStream);
            }
            for k in 0..factor_count {
                let _ = read_scalar_at(slice, pos + k * p_bytes, is_f64)?;
            }
            pos = lr_end;
            Some(&slice[lr_start..lr_end])
        } else {
            None
        };

        let residual_byte_len = read_u32_le(slice, &mut pos)? as usize;
        let r_end = pos
            .checked_add(residual_byte_len)
            .ok_or(VuxError::CorruptStream)?;
        if r_end > slice.len() {
            return Err(VuxError::CorruptStream);
        }
        let residual_slice = &slice[pos..r_end];
        pos = r_end;

        // Validate exact residual byte length and `bw <= 8 * P` (`DEF-P3-03`)!
        let max_bw = (p_bytes * 8) as u8;
        let mut adaptive_desc_len = 0usize;
        let is_const_record = match codec {
            RESIDUAL_CODEC_NONE => {
                if residual_byte_len != 0 {
                    return Err(VuxError::CorruptStream);
                }
                true
            }
            RESIDUAL_CODEC_SORTABLE_BITPACK | RESIDUAL_CODEC_CENTROID_XOR => {
                if residual_byte_len < dims {
                    return Err(VuxError::CorruptStream);
                }
                let mut sum_bw: u64 = 0;
                for &bw in &residual_slice[..dims] {
                    if bw > max_bw {
                        return Err(VuxError::CorruptStream);
                    }
                    sum_bw = sum_bw
                        .checked_add(bw as u64)
                        .ok_or(VuxError::CorruptStream)?;
                }
                let total_bits = (point_count as u64)
                    .checked_mul(sum_bw)
                    .ok_or(VuxError::CorruptStream)?;
                let packed_bytes = total_bits
                    .checked_add(7)
                    .ok_or(VuxError::CorruptStream)?
                    / 8;
                let expected = (dims as u64)
                    .checked_add(packed_bytes)
                    .ok_or(VuxError::CorruptStream)?;
                if expected != residual_byte_len as u64 {
                    return Err(VuxError::CorruptStream);
                }
                sum_bw == 0
            }
            RESIDUAL_CODEC_RAW_COLUMNAR => {
                let expected = (point_count as u64)
                    .checked_mul(dims as u64)
                    .and_then(|v| v.checked_mul(p_bytes as u64))
                    .ok_or(VuxError::CorruptStream)?;
                if expected != residual_byte_len as u64 {
                    return Err(VuxError::CorruptStream);
                }
                false
            }
            RESIDUAL_CODEC_ADAPTIVE_COL => {
                let mut rpos = 0usize;
                let mut sum_bw: u64 = 0;
                for _j in 0..dims {
                    let mode = read_u8(residual_slice, &mut rpos)?;
                    let col_bw = match mode {
                        COL_CODEC_CONST => 0u8,
                        COL_CODEC_DICT => {
                            let dict_len = read_u8(residual_slice, &mut rpos)? as usize;
                            if dict_len == 0 || dict_len > MAX_COL_DICT_LEN {
                                return Err(VuxError::CorruptStream);
                            }
                            for _ in 0..dict_len {
                                let _ = read_scalar_finite(residual_slice, &mut rpos, is_f64)?;
                            }
                            dict_index_bit_width(dict_len)
                        }
                        COL_CODEC_SORTABLE_BITPACK | COL_CODEC_CENTROID_XOR => {
                            let bw = read_u8(residual_slice, &mut rpos)?;
                            let tz = read_u8(residual_slice, &mut rpos)?;
                            if bw > max_bw || tz > max_bw {
                                return Err(VuxError::CorruptStream);
                            }
                            if bw == 0 && tz != 0 {
                                return Err(VuxError::CorruptStream);
                            }
                            if bw > 0 && (bw as usize) + (tz as usize) > (max_bw as usize) {
                                return Err(VuxError::CorruptStream);
                            }
                            let _ = read_scalar_finite(residual_slice, &mut rpos, is_f64)?;
                            bw
                        }
                        COL_CODEC_RAW => max_bw,
                        _ => return Err(VuxError::CorruptStream),
                    };
                    sum_bw = sum_bw
                        .checked_add(col_bw as u64)
                        .ok_or(VuxError::CorruptStream)?;
                }
                adaptive_desc_len = rpos;
                let total_bits = (point_count as u64)
                    .checked_mul(sum_bw)
                    .ok_or(VuxError::CorruptStream)?;
                let packed_bytes = total_bits
                    .checked_add(7)
                    .ok_or(VuxError::CorruptStream)?
                    / 8;
                let expected = (adaptive_desc_len as u64)
                    .checked_add(packed_bytes)
                    .ok_or(VuxError::CorruptStream)?;
                if expected != residual_byte_len as u64 {
                    return Err(VuxError::CorruptStream);
                }
                sum_bw == 0
            }
            _ => return Err(VuxError::CorruptStream),
        };

        let (row_id_bw, row_ids_slice) = if has_row_ids {
            let bw = read_u8(slice, &mut pos)?;
            if bw > 32 {
                return Err(VuxError::CorruptStream);
            }
            if bw == 0 && (self.header.record_count > 1 || point_count > 1) {
                return Err(VuxError::CorruptStream);
            }
            if bw < 32 && (point_count as u64) > (1u64 << bw) {
                return Err(VuxError::CorruptStream);
            }
            let rlen = read_u32_le(slice, &mut pos)? as usize;
            let expected_bits = (point_count as u64)
                .checked_mul(bw as u64)
                .ok_or(VuxError::CorruptStream)?;
            let expected_bytes = expected_bits
                .checked_add(7)
                .ok_or(VuxError::CorruptStream)?
                / 8;
            if expected_bytes != rlen as u64 {
                return Err(VuxError::CorruptStream);
            }
            let id_end = pos.checked_add(rlen).ok_or(VuxError::CorruptStream)?;
            if id_end > slice.len() {
                return Err(VuxError::CorruptStream);
            }
            let s = &slice[pos..id_end];
            pos = id_end;
            (bw, Some(s))
        } else {
            (0, None)
        };

        if require_exact_exhaust && pos != slice.len() {
            return Err(VuxError::CorruptStream);
        }

        Ok(ParsedLeafFrame {
            tag,
            leaf_flags,
            leaf_id,
            point_count,
            centroid_slice,
            #[cfg(feature = "alloc")]
            stddevs_slice: _stddevs_slice,
            #[cfg(feature = "alloc")]
            aabb_slice: _aabb_slice,
            #[cfg(feature = "alloc")]
            lowrank_cov_slice: _lowrank_cov_slice,
            residual_slice,
            adaptive_desc_len,
            is_const_record,
            row_id_bw,
            row_ids_slice,
            total_leaf_len: pos,
        })
    }

    /// Decodes a `0x00` leaf's centroid into `dst[..dims]` (exact lossless or dequantized lossy).
    fn decode_leaf_centroid_into(
        &self,
        leaf: &ParsedLeafFrame<'_>,
        dst: &mut [f64],
    ) -> Result<(), VuxError> {
        let is_f64 = self.header.precision() == DataPrecision::F64;
        let p_bytes = self.header.scalar_bytes();
        if self.header.is_lossless() {
            for (j, slot) in dst.iter_mut().enumerate() {
                *slot = read_scalar_at(leaf.centroid_slice, j * p_bytes, is_f64)?;
            }
        } else {
            for (j, slot) in dst.iter_mut().enumerate() {
                let q = u16::from_le_bytes([
                    leaf.centroid_slice[j * 2],
                    leaf.centroid_slice[j * 2 + 1],
                ]);
                *slot = dequantize_scalar_u16(q, self.global_min_at(j), self.global_max_at(j));
            }
        }
        Ok(())
    }

    /// Decodes the unique constant record of a zero-bit-width (`is_constant_record()`) leaf into
    /// `dst[..dims]` in `O(dims)` with zero heap allocations (covering `LEAF_FLAG_ZERO_VARIANCE`,
    /// `RESIDUAL_CODEC_NONE`, `bw == [0; dims]`, and `LEAF_CODEC_ADAPTIVE_COL` with `sum_bw == 0`).
    fn decode_constant_leaf_record_into(
        &self,
        leaf: &ParsedLeafFrame<'_>,
        dst: &mut [f64],
    ) -> Result<(), VuxError> {
        let codec = (leaf.leaf_flags & LEAF_FLAG_CODEC_MASK) >> 2;
        if codec != RESIDUAL_CODEC_ADAPTIVE_COL {
            return self.decode_leaf_centroid_into(leaf, dst);
        }
        let is_f64 = self.header.precision() == DataPrecision::F64;
        let p_bytes = self.header.scalar_bytes();
        let desc = &leaf.residual_slice[..leaf.adaptive_desc_len];
        let mut dpos = 0usize;
        for (j, slot) in dst.iter_mut().enumerate() {
            let mode = read_u8(desc, &mut dpos)?;
            *slot = match mode {
                COL_CODEC_CONST => read_scalar_at(leaf.centroid_slice, j * p_bytes, is_f64)?,
                COL_CODEC_DICT => {
                    let dict_len = read_u8(desc, &mut dpos)? as usize;
                    if dict_len != 1 {
                        return Err(VuxError::CorruptStream);
                    }
                    read_scalar_finite(desc, &mut dpos, is_f64)?
                }
                COL_CODEC_SORTABLE_BITPACK | COL_CODEC_CENTROID_XOR => {
                    let bw = read_u8(desc, &mut dpos)?;
                    let tz = read_u8(desc, &mut dpos)?;
                    if bw != 0 || tz != 0 {
                        return Err(VuxError::CorruptStream);
                    }
                    read_scalar_finite(desc, &mut dpos, is_f64)?
                }
                _ => return Err(VuxError::CorruptStream),
            };
        }
        Ok(())
    }

    /// Streams all records of a parsed leaf frame into `scratch[..dims]` with ZERO heap allocations!
    ///
    /// Callback returns `Result<(), VuxError>` for immediate early-abort on `DecodeBudget` breaches
    /// or corrupt row IDs (zero wasted iterations).
    fn stream_leaf_frame<F>(
        &self,
        leaf: &ParsedLeafFrame<'_>,
        scratch: &mut [f64],
        mut cb: F,
    ) -> Result<u32, VuxError>
    where
        F: FnMut(u32, &[f64]) -> Result<(), VuxError>,
    {
        let dims = self.header.dims as usize;
        if scratch.len() < dims {
            return Err(VuxError::BufferTooSmall {
                required: dims,
                provided: scratch.len(),
            });
        }
        let is_f64 = self.header.precision() == DataPrecision::F64;
        let p_bytes = self.header.scalar_bytes();
        let rec_slice = &mut scratch[..dims];

        if leaf.tag == NODE_TAG_INCOMPRESSIBLE_RAW {
            let mut pos = 0usize;
            for r in 0..leaf.point_count {
                for slot in rec_slice.iter_mut() {
                    *slot = read_scalar_finite(leaf.residual_slice, &mut pos, is_f64)?;
                }
                cb(r, rec_slice)?;
            }
            return Ok(leaf.point_count);
        }

        let codec = (leaf.leaf_flags & LEAF_FLAG_CODEC_MASK) >> 2;
        let mut id_bit_pos = 0usize;

        let mut next_row_id = |r: u32| -> Result<u32, VuxError> {
            if let Some(ids) = leaf.row_ids_slice {
                Ok(read_bits_lsb(ids, &mut id_bit_pos, leaf.row_id_bw)? as u32)
            } else {
                Ok(r)
            }
        };

        if leaf.is_constant_record() {
            self.decode_constant_leaf_record_into(leaf, rec_slice)?;
            for r in 0..leaf.point_count {
                let row_id = next_row_id(r)?;
                cb(row_id, rec_slice)?;
            }
            return Ok(leaf.point_count);
        }

        match codec {
            RESIDUAL_CODEC_SORTABLE_BITPACK => {
                let bit_widths = &leaf.residual_slice[..dims];
                let packed = &leaf.residual_slice[dims..];
                let mut bit_pos = 0usize;
                for r in 0..leaf.point_count {
                    for (j, slot) in rec_slice.iter_mut().enumerate() {
                        let bw = bit_widths[j];
                        let zz = read_bits_lsb(packed, &mut bit_pos, bw)?;
                        *slot = if is_f64 {
                            let mu_bits = read_scalar_bits_at(leaf.centroid_slice, j * 8, true)?;
                            let mu_sort = f64_to_sortable_u64(f64::from_bits(mu_bits));
                            let delta = zigzag_decode_u64(zz);
                            let val = sortable_u64_to_f64(mu_sort.wrapping_add(delta as u64));
                            if !val.is_finite() {
                                return Err(VuxError::CorruptStream);
                            }
                            val
                        } else {
                            let mu_bits =
                                read_scalar_bits_at(leaf.centroid_slice, j * 4, false)? as u32;
                            let mu_sort = f32_to_sortable_u32(f32::from_bits(mu_bits));
                            let delta = zigzag_decode_u32(zz as u32);
                            let val = sortable_u32_to_f32(mu_sort.wrapping_add(delta as u32));
                            if !val.is_finite() {
                                return Err(VuxError::CorruptStream);
                            }
                            val as f64
                        };
                    }
                    let row_id = next_row_id(r)?;
                    cb(row_id, rec_slice)?;
                }
            }
            RESIDUAL_CODEC_CENTROID_XOR => {
                let bit_widths = &leaf.residual_slice[..dims];
                let packed = &leaf.residual_slice[dims..];
                let mut bit_pos = 0usize;
                for r in 0..leaf.point_count {
                    for (j, slot) in rec_slice.iter_mut().enumerate() {
                        let bw = bit_widths[j];
                        let xor_bits = read_bits_lsb(packed, &mut bit_pos, bw)?;
                        *slot = if is_f64 {
                            let mu_bits = read_scalar_bits_at(leaf.centroid_slice, j * 8, true)?;
                            let val = f64::from_bits(mu_bits ^ xor_bits);
                            if !val.is_finite() {
                                return Err(VuxError::CorruptStream);
                            }
                            val
                        } else {
                            let mu_bits =
                                read_scalar_bits_at(leaf.centroid_slice, j * 4, false)? as u32;
                            let val = f32::from_bits(mu_bits ^ (xor_bits as u32));
                            if !val.is_finite() {
                                return Err(VuxError::CorruptStream);
                            }
                            val as f64
                        };
                    }
                    let row_id = next_row_id(r)?;
                    cb(row_id, rec_slice)?;
                }
            }
            RESIDUAL_CODEC_RAW_COLUMNAR => {
                let mut pos = 0usize;
                for r in 0..leaf.point_count {
                    for slot in rec_slice.iter_mut() {
                        *slot = read_scalar_finite(leaf.residual_slice, &mut pos, is_f64)?;
                    }
                    let row_id = next_row_id(r)?;
                    cb(row_id, rec_slice)?;
                }
            }
            RESIDUAL_CODEC_ADAPTIVE_COL => {
                let desc = &leaf.residual_slice[..leaf.adaptive_desc_len];
                let packed = &leaf.residual_slice[leaf.adaptive_desc_len..];
                let max_bw = (p_bytes * 8) as u8;
                let mut bit_pos = 0usize;

                for r in 0..leaf.point_count {
                    let mut dpos = 0usize;
                    for (j, slot) in rec_slice.iter_mut().enumerate() {
                        let mode = read_u8(desc, &mut dpos)?;
                        *slot = match mode {
                            COL_CODEC_CONST => {
                                read_scalar_at(leaf.centroid_slice, j * p_bytes, is_f64)?
                            }
                            COL_CODEC_DICT => {
                                let dict_len = read_u8(desc, &mut dpos)? as usize;
                                let vals_off = dpos;
                                dpos += dict_len * p_bytes;
                                let bw = dict_index_bit_width(dict_len);
                                let idx = read_bits_lsb(packed, &mut bit_pos, bw)? as usize;
                                if idx >= dict_len {
                                    return Err(VuxError::CorruptStream);
                                }
                                read_scalar_at(desc, vals_off + idx * p_bytes, is_f64)?
                            }
                            COL_CODEC_SORTABLE_BITPACK => {
                                let bw = read_u8(desc, &mut dpos)?;
                                let tz = read_u8(desc, &mut dpos)?;
                                let min_off = dpos;
                                dpos += p_bytes;
                                let shifted = read_bits_lsb(packed, &mut bit_pos, bw)?;
                                if is_f64 {
                                    let min_bits = read_scalar_bits_at(desc, min_off, true)?;
                                    let min_sort = f64_to_sortable_u64(f64::from_bits(min_bits));
                                    let delta = if bw == 0 {
                                        0u64
                                    } else {
                                        shifted.wrapping_shl(tz as u32)
                                    };
                                    let val = sortable_u64_to_f64(min_sort.wrapping_add(delta));
                                    if !val.is_finite() {
                                        return Err(VuxError::CorruptStream);
                                    }
                                    val
                                } else {
                                    let min_bits =
                                        read_scalar_bits_at(desc, min_off, false)? as u32;
                                    let min_sort = f32_to_sortable_u32(f32::from_bits(min_bits));
                                    let delta = if bw == 0 {
                                        0u32
                                    } else {
                                        (shifted as u32).wrapping_shl(tz as u32)
                                    };
                                    let val = sortable_u32_to_f32(min_sort.wrapping_add(delta));
                                    if !val.is_finite() {
                                        return Err(VuxError::CorruptStream);
                                    }
                                    val as f64
                                }
                            }
                            COL_CODEC_CENTROID_XOR => {
                                let bw = read_u8(desc, &mut dpos)?;
                                let tz = read_u8(desc, &mut dpos)?;
                                let anc_off = dpos;
                                dpos += p_bytes;
                                let shifted = read_bits_lsb(packed, &mut bit_pos, bw)?;
                                if is_f64 {
                                    let anc_bits = read_scalar_bits_at(desc, anc_off, true)?;
                                    let xmask = if bw == 0 {
                                        0u64
                                    } else {
                                        shifted.wrapping_shl(tz as u32)
                                    };
                                    let val = f64::from_bits(anc_bits ^ xmask);
                                    if !val.is_finite() {
                                        return Err(VuxError::CorruptStream);
                                    }
                                    val
                                } else {
                                    let anc_bits =
                                        read_scalar_bits_at(desc, anc_off, false)? as u32;
                                    let xmask = if bw == 0 {
                                        0u32
                                    } else {
                                        (shifted as u32).wrapping_shl(tz as u32)
                                    };
                                    let val = f32::from_bits(anc_bits ^ xmask);
                                    if !val.is_finite() {
                                        return Err(VuxError::CorruptStream);
                                    }
                                    val as f64
                                }
                            }
                            COL_CODEC_RAW => {
                                let raw_bits = read_bits_lsb(packed, &mut bit_pos, max_bw)?;
                                if is_f64 {
                                    let val = f64::from_bits(raw_bits);
                                    if !val.is_finite() {
                                        return Err(VuxError::CorruptStream);
                                    }
                                    val
                                } else {
                                    let val = f32::from_bits(raw_bits as u32);
                                    if !val.is_finite() {
                                        return Err(VuxError::CorruptStream);
                                    }
                                    val as f64
                                }
                            }
                            _ => return Err(VuxError::CorruptStream),
                        };
                    }
                    let row_id = next_row_id(r)?;
                    cb(row_id, rec_slice)?;
                }
            }
            _ => return Err(VuxError::CorruptStream),
        }

        Ok(leaf.point_count)
    }

    /// Zero-alloc `O(h)` compressed point-in-cell query (`VUX-SPEC-03` §3.3.1).
    ///
    /// Returns `Ok(None)` cleanly on valid `M == 0` empty files.
    pub fn query_point(&self, point: &[f64]) -> Result<Option<PointQueryHit>, VuxError> {
        let dims = self.header.dims as usize;
        if point.len() != dims {
            return Err(VuxError::InvalidDimension);
        }
        for &v in point {
            require_finite(v)?;
        }
        if self.header.record_count == 0 {
            return Ok(None);
        }

        let mut rem = self.tree_slice();
        let mut abs_off = self.header.tree_offset;
        let mut depth: u16 = 0;
        let mut stats = QueryStats {
            nodes_visited: 0,
            leaves_decoded: 0,
            bytes_touched: VUXB_HEADER_BYTES,
            total_file_bytes: self.bytes.len(),
        };

        loop {
            if rem.is_empty() {
                return Err(VuxError::CorruptStream);
            }
            let tag = rem[0];
            stats.nodes_visited = stats.nodes_visited.saturating_add(1);

            if tag == NODE_TAG_LEAF || tag == NODE_TAG_INCOMPRESSIBLE_RAW {
                let leaf = self.parse_leaf_frame(rem, true)?;
                stats.leaves_decoded = 1;
                stats.bytes_touched = stats.bytes_touched.saturating_add(leaf.total_leaf_len);
                return Ok(Some(PointQueryHit {
                    leaf_id: leaf.leaf_id,
                    leaf_point_count: leaf.point_count,
                    depth,
                    leaf_byte_offset: abs_off,
                    leaf_byte_len: leaf.total_leaf_len as u64,
                    stats,
                }));
            }

            if depth >= MAX_DATA_BSP_DEPTH {
                return Err(VuxError::MaxNestingExceeded {
                    limit: MAX_DATA_BSP_DEPTH,
                });
            }

            let hdr = self.parse_internal_header(rem)?;
            stats.bytes_touched = stats.bytes_touched.saturating_add(hdr.header_len);
            let dot = self.eval_hyperplane_dot(&hdr, point)?;
            let after_hdr = &rem[hdr.header_len..];
            if dot < hdr.threshold {
                rem = &after_hdr[..hdr.right_skip_bytes];
                abs_off += hdr.header_len as u64;
            } else {
                rem = &after_hdr[hdr.right_skip_bytes..];
                abs_off += (hdr.header_len + hdr.right_skip_bytes) as u64;
            }
            depth += 1;
        }
    }

    /// Zero-alloc streaming leaf decoder (immune to `LEAF_ZERO_VARIANCE` 34-GB OOM bombs!).
    pub fn for_each_leaf_record<F>(
        &self,
        leaf_byte_offset: u64,
        scratch: &mut [f64],
        mut cb: F,
    ) -> Result<u32, VuxError>
    where
        F: FnMut(u32, &[f64]),
    {
        if leaf_byte_offset < self.header.tree_offset
            || leaf_byte_offset >= self.header.footer_offset
        {
            return Err(VuxError::CorruptStream);
        }
        let start = usize::try_from(leaf_byte_offset).map_err(|_| VuxError::CorruptStream)?;
        let end = self.header.footer_offset as usize;
        let leaf = self.parse_leaf_frame(&self.bytes[start..end], false)?;
        self.stream_leaf_frame(&leaf, scratch, |id, rec| {
            cb(id, rec);
            Ok(())
        })
    }

    /// Checks whether a quantized AABB slice intersects query box `[min_b, max_b]`.
    #[cfg(feature = "alloc")]
    fn aabb_intersects_box(&self, aabb_slice: &[u8], min_b: &[f64], max_b: &[f64]) -> bool {
        let dims = self.header.dims as usize;
        for j in 0..dims {
            let mn_q = u16::from_le_bytes([aabb_slice[j * 2], aabb_slice[j * 2 + 1]]);
            let mx_q = u16::from_le_bytes([
                aabb_slice[dims * 2 + j * 2],
                aabb_slice[dims * 2 + j * 2 + 1],
            ]);
            let g_min = self.global_min_at(j);
            let g_max = self.global_max_at(j);
            let lo = dequantize_scalar_u16(mn_q, g_min, g_max);
            let hi = dequantize_scalar_u16(mx_q, g_min, g_max);
            if hi < min_b[j] || lo > max_b[j] {
                return false;
            }
        }
        true
    }

    /// Checks whether a quantized AABB slice lies strictly inside `[min_b, max_b]`.
    #[cfg(feature = "alloc")]
    fn aabb_contained_in_box(&self, aabb_slice: &[u8], min_b: &[f64], max_b: &[f64]) -> bool {
        let dims = self.header.dims as usize;
        for j in 0..dims {
            let mn_q = u16::from_le_bytes([aabb_slice[j * 2], aabb_slice[j * 2 + 1]]);
            let mx_q = u16::from_le_bytes([
                aabb_slice[dims * 2 + j * 2],
                aabb_slice[dims * 2 + j * 2 + 1],
            ]);
            let g_min = self.global_min_at(j);
            let g_max = self.global_max_at(j);
            let lo = dequantize_scalar_u16(mn_q, g_min, g_max);
            let hi = dequantize_scalar_u16(mx_q, g_min, g_max);
            if lo < min_b[j] || hi > max_b[j] {
                return false;
            }
        }
        true
    }

    /// Exact scale-safe minimum Euclidean distance from `target` to a quantized AABB slice
    /// (overflow/underflow-safe at `1e±160` and `[-1e308, +1e308]`).
    #[cfg(feature = "alloc")]
    fn aabb_dist(&self, aabb_slice: &[u8], target: &[f64]) -> f64 {
        let dims = self.header.dims as usize;
        let mut max_d = 0.0f64;
        let mut overflowed = false;
        for j in 0..dims {
            let mn_q = u16::from_le_bytes([aabb_slice[j * 2], aabb_slice[j * 2 + 1]]);
            let mx_q = u16::from_le_bytes([
                aabb_slice[dims * 2 + j * 2],
                aabb_slice[dims * 2 + j * 2 + 1],
            ]);
            let g_min = self.global_min_at(j);
            let g_max = self.global_max_at(j);
            let lo = dequantize_scalar_u16(mn_q, g_min, g_max);
            let hi = dequantize_scalar_u16(mx_q, g_min, g_max);
            let t = target[j];
            let diff = if t < lo {
                lo - t
            } else if t > hi {
                t - hi
            } else {
                0.0
            };
            if !diff.is_finite() {
                overflowed = true;
                break;
            }
            if diff > max_d {
                max_d = diff;
            }
        }
        if overflowed {
            let mut max_half = 0.0f64;
            for j in 0..dims {
                let mn_q = u16::from_le_bytes([aabb_slice[j * 2], aabb_slice[j * 2 + 1]]);
                let mx_q = u16::from_le_bytes([
                    aabb_slice[dims * 2 + j * 2],
                    aabb_slice[dims * 2 + j * 2 + 1],
                ]);
                let g_min = self.global_min_at(j);
                let g_max = self.global_max_at(j);
                let lo = dequantize_scalar_u16(mn_q, g_min, g_max);
                let hi = dequantize_scalar_u16(mx_q, g_min, g_max);
                let t = target[j];
                let hd = if t < lo {
                    0.5 * lo - 0.5 * t
                } else if t > hi {
                    0.5 * t - 0.5 * hi
                } else {
                    0.0
                };
                if hd > max_half {
                    max_half = hd;
                }
            }
            if max_half == 0.0 {
                return 0.0;
            }
            let exp = f64_power2_exp_vuxb(max_half);
            let inv = scalbn_f64(1.0, -exp);
            let mut sum_sq = 0.0f64;
            for j in 0..dims {
                let mn_q = u16::from_le_bytes([aabb_slice[j * 2], aabb_slice[j * 2 + 1]]);
                let mx_q = u16::from_le_bytes([
                    aabb_slice[dims * 2 + j * 2],
                    aabb_slice[dims * 2 + j * 2 + 1],
                ]);
                let g_min = self.global_min_at(j);
                let g_max = self.global_max_at(j);
                let lo = dequantize_scalar_u16(mn_q, g_min, g_max);
                let hi = dequantize_scalar_u16(mx_q, g_min, g_max);
                let t = target[j];
                let hd = if t < lo {
                    0.5 * lo - 0.5 * t
                } else if t > hi {
                    0.5 * t - 0.5 * hi
                } else {
                    0.0
                };
                let s = hd * inv;
                sum_sq += s * s;
            }
            return scalbn_f64(sqrt_f64(sum_sq), exp + 1);
        }
        if max_d == 0.0 {
            return 0.0;
        }
        let exp = f64_power2_exp_vuxb(max_d);
        let inv = scalbn_f64(1.0, -exp);
        let mut sum_sq = 0.0f64;
        for j in 0..dims {
            let mn_q = u16::from_le_bytes([aabb_slice[j * 2], aabb_slice[j * 2 + 1]]);
            let mx_q = u16::from_le_bytes([
                aabb_slice[dims * 2 + j * 2],
                aabb_slice[dims * 2 + j * 2 + 1],
            ]);
            let g_min = self.global_min_at(j);
            let g_max = self.global_max_at(j);
            let lo = dequantize_scalar_u16(mn_q, g_min, g_max);
            let hi = dequantize_scalar_u16(mx_q, g_min, g_max);
            let t = target[j];
            let diff = if t < lo {
                lo - t
            } else if t > hi {
                t - hi
            } else {
                0.0
            };
            let s = diff * inv;
            sum_sq += s * s;
        }
        scalbn_f64(sqrt_f64(sum_sq), exp)
    }

    /// Budget-enforced single-leaf decoder returning flat row-major `Vec<f64>`.
    #[cfg(feature = "alloc")]
    pub fn decode_leaf_records(
        &self,
        leaf_byte_offset: u64,
        budget: &DecodeBudget,
    ) -> Result<Vec<f64>, VuxError> {
        if leaf_byte_offset < self.header.tree_offset
            || leaf_byte_offset >= self.header.footer_offset
        {
            return Err(VuxError::CorruptStream);
        }
        let start = usize::try_from(leaf_byte_offset).map_err(|_| VuxError::CorruptStream)?;
        let end = self.header.footer_offset as usize;
        let leaf = self.parse_leaf_frame(&self.bytes[start..end], false)?;

        let dims = self.header.dims as usize;
        let count = leaf.point_count as usize;
        check_decode_budget(count, dims, budget)?;

        let mut out = Vec::with_capacity(count * dims);
        let mut scratch = vec![0.0; dims];
        self.stream_leaf_frame(&leaf, &mut scratch, |_id, rec| {
            out.extend_from_slice(rec);
            Ok(())
        })?;
        Ok(out)
    }

    /// Compressed `N`-D axis-aligned range query `[min_b, max_b]` pruning via both AABBs and
    /// oblique/sparse/axis hyperplane intervals without decompressing unvisited subtrees.
    ///
    /// Returns `(flat_matching_records, match_count, QueryStats)`.
    #[cfg(feature = "alloc")]
    pub fn query_range(
        &self,
        min_b: &[f64],
        max_b: &[f64],
        budget: &DecodeBudget,
    ) -> Result<(Vec<f64>, usize, QueryStats), VuxError> {
        let dims = self.header.dims as usize;
        if min_b.len() != dims || max_b.len() != dims {
            return Err(VuxError::InvalidDimension);
        }
        for j in 0..dims {
            require_finite(min_b[j])?;
            require_finite(max_b[j])?;
            if min_b[j] > max_b[j] {
                return Err(VuxError::InvalidDimension);
            }
        }

        let mut stats = QueryStats {
            nodes_visited: 0,
            leaves_decoded: 0,
            bytes_touched: VUXB_HEADER_BYTES,
            total_file_bytes: self.bytes.len(),
        };
        if self.header.record_count == 0 {
            return Ok((Vec::new(), 0, stats));
        }

        let mut out = Vec::new();
        let mut match_count = 0usize;
        let mut scratch = vec![0.0; dims];
        let mut stack: Vec<(&'a [u8], u16)> = Vec::with_capacity(64);
        stack.push((self.tree_slice(), 0));

        while let Some((rem, depth)) = stack.pop() {
            if rem.is_empty() {
                return Err(VuxError::CorruptStream);
            }
            let tag = rem[0];
            stats.nodes_visited = stats.nodes_visited.saturating_add(1);

            if tag == NODE_TAG_LEAF || tag == NODE_TAG_INCOMPRESSIBLE_RAW {
                let leaf = self.parse_leaf_frame(rem, true)?;
                if let Some(aabb) = leaf.aabb_slice
                    && !self.aabb_intersects_box(aabb, min_b, max_b)
                {
                    // Touched only leaf header/AABB, skipped residual decompression!
                    stats.bytes_touched = stats
                        .bytes_touched
                        .saturating_add(leaf.total_leaf_len - leaf.residual_slice.len());
                    continue;
                }
                stats.leaves_decoded = stats.leaves_decoded.saturating_add(1);
                stats.bytes_touched = stats.bytes_touched.saturating_add(leaf.total_leaf_len);

                // O(1) constant-record fast path (covers zero_var, NONE, bw == [0; dims], and adaptive sum_bw == 0!).
                if leaf.is_constant_record() {
                    self.decode_constant_leaf_record_into(&leaf, &mut scratch)?;
                    let inside = (0..dims).all(|j| scratch[j] >= min_b[j] && scratch[j] <= max_b[j]);
                    if inside {
                        let new_total = match_count
                            .checked_add(leaf.point_count as usize)
                            .ok_or(VuxError::ResourceLimitExceeded {
                                limit: budget.max_records,
                                requested: usize::MAX,
                            })?;
                        check_decode_budget(new_total, dims, budget)?;
                        out.reserve(leaf.point_count as usize * dims);
                        for _ in 0..leaf.point_count {
                            out.extend_from_slice(&scratch);
                        }
                        match_count = new_total;
                    }
                    continue;
                }

                // Early-abort streaming: immediately terminates on first DecodeBudget violation!
                self.stream_leaf_frame(&leaf, &mut scratch, |_id, rec| {
                    for j in 0..dims {
                        if rec[j] < min_b[j] || rec[j] > max_b[j] {
                            return Ok(());
                        }
                    }
                    let next_cnt = match_count + 1;
                    check_decode_budget(next_cnt, dims, budget)?;
                    out.extend_from_slice(rec);
                    match_count = next_cnt;
                    Ok(())
                })?;
                continue;
            }

            if depth >= MAX_DATA_BSP_DEPTH {
                return Err(VuxError::MaxNestingExceeded {
                    limit: MAX_DATA_BSP_DEPTH,
                });
            }
            let hdr = self.parse_internal_header(rem)?;
            stats.bytes_touched = stats.bytes_touched.saturating_add(hdr.header_len);

            if let Some(aabb) = hdr.aabb_slice
                && !self.aabb_intersects_box(aabb, min_b, max_b)
            {
                continue;
            }

            let (s_min, s_max) = self.eval_hyperplane_box_range(&hdr, min_b, max_b)?;
            let after_hdr = &rem[hdr.header_len..];
            let left = &after_hdr[..hdr.right_skip_bytes];
            let right = &after_hdr[hdr.right_skip_bytes..];

            let eps = 1.0e-12 * (1.0 + abs_f64(hdr.threshold));
            let go_left = s_min <= eps;
            let go_right = s_max >= -eps;

            if go_right {
                stack.push((right, depth + 1));
            }
            if go_left {
                stack.push((left, depth + 1));
            }
        }

        Ok((out, match_count, stats))
    }

    /// Exact Branch-and-Bound `k`-NN query directly on compressed `VUXB` bytes (`VUX-SPEC-03` §3.3.1).
    ///
    /// Uses scale-safe Euclidean distance throughout (immune to `+Inf`/`NaN` overflow at `1e+160`
    /// and underflow at `1e-160`). Returns `(hits_sorted_by_distance, QueryStats)`.
    #[cfg(feature = "alloc")]
    pub fn query_knn(
        &self,
        target: &[f64],
        k: usize,
        budget: &DecodeBudget,
    ) -> Result<(Vec<KnnHit>, QueryStats), VuxError> {
        let dims = self.header.dims as usize;
        if target.len() != dims {
            return Err(VuxError::InvalidDimension);
        }
        for &v in target {
            require_finite(v)?;
        }

        let mut stats = QueryStats {
            nodes_visited: 0,
            leaves_decoded: 0,
            bytes_touched: VUXB_HEADER_BYTES,
            total_file_bytes: self.bytes.len(),
        };
        if k == 0 || self.header.record_count == 0 {
            return Ok((Vec::new(), stats));
        }
        let k_eff = k.min(self.header.record_count as usize);
        check_decode_budget(k_eff, dims, budget)?;

        // Maintained sorted ascending by exact scale-safe Euclidean distance with length <= k_eff.
        let mut best: Vec<KnnHit> = Vec::with_capacity(k_eff);
        let mut scratch = vec![0.0; dims];

        // Stack entry: `(slice, depth, lower_bound_euclidean_dist)`
        let mut stack: Vec<(&'a [u8], u16, f64)> = Vec::with_capacity(64);
        stack.push((self.tree_slice(), 0, 0.0));

        while let Some((rem, depth, lb_d)) = stack.pop() {
            let worst_d = if best.len() == k_eff {
                best[k_eff - 1].0
            } else {
                f64::INFINITY
            };
            if lb_d > worst_d * (1.0 + 1.0e-12) {
                continue;
            }
            if rem.is_empty() {
                return Err(VuxError::CorruptStream);
            }
            let tag = rem[0];
            stats.nodes_visited = stats.nodes_visited.saturating_add(1);

            if tag == NODE_TAG_LEAF || tag == NODE_TAG_INCOMPRESSIBLE_RAW {
                let leaf = self.parse_leaf_frame(rem, true)?;
                if let Some(aabb) = leaf.aabb_slice
                    && self.aabb_dist(aabb, target) > worst_d * (1.0 + 1.0e-12)
                {
                    stats.bytes_touched = stats
                        .bytes_touched
                        .saturating_add(leaf.total_leaf_len - leaf.residual_slice.len());
                    continue;
                }
                stats.leaves_decoded = stats.leaves_decoded.saturating_add(1);
                stats.bytes_touched = stats.bytes_touched.saturating_add(leaf.total_leaf_len);

                // O(k_eff) fast path for constant-record leaves (incl. bw == [0; dims] & adaptive sum_bw == 0!).
                if leaf.is_constant_record() {
                    self.decode_constant_leaf_record_into(&leaf, &mut scratch)?;
                    let dist = euclidean_dist_nd(&scratch, target);
                    let copies = (leaf.point_count as usize).min(k_eff);
                    for _ in 0..copies {
                        insert_knn_candidate(&mut best, k_eff, dist, &scratch);
                    }
                    continue;
                }

                self.stream_leaf_frame(&leaf, &mut scratch, |_id, rec| {
                    let dist = euclidean_dist_nd(rec, target);
                    insert_knn_candidate(&mut best, k_eff, dist, rec);
                    Ok(())
                })?;
                continue;
            }

            if depth >= MAX_DATA_BSP_DEPTH {
                return Err(VuxError::MaxNestingExceeded {
                    limit: MAX_DATA_BSP_DEPTH,
                });
            }
            let hdr = self.parse_internal_header(rem)?;
            stats.bytes_touched = stats.bytes_touched.saturating_add(hdr.header_len);

            if let Some(aabb) = hdr.aabb_slice
                && self.aabb_dist(aabb, target) > worst_d * (1.0 + 1.0e-12)
            {
                continue;
            }

            let dot = self.eval_hyperplane_dot(&hdr, target)?;
            let raw_plane_d = abs_f64(dot - hdr.threshold);
            let plane_d = if raw_plane_d.is_finite() {
                raw_plane_d
            } else {
                0.0
            };
            let after_hdr = &rem[hdr.header_len..];
            let left = &after_hdr[..hdr.right_skip_bytes];
            let right = &after_hdr[hdr.right_skip_bytes..];

            // Push FAR child first with lower-bound `plane_d`, then NEAR child on top!
            if dot < hdr.threshold {
                stack.push((right, depth + 1, plane_d));
                stack.push((left, depth + 1, 0.0));
            } else {
                stack.push((left, depth + 1, plane_d));
                stack.push((right, depth + 1, 0.0));
            }
        }

        Ok((best, stats))
    }

    /// Compressed exact aggregate statistics (`count`, `mean`, `variance`) over `[min_b, max_b]`.
    ///
    /// Uses dynamic power-of-2 prescaled Welford + Chan parallel merge so:
    /// - `LEAF_ZERO_VARIANCE`, lossy, and `bw == [0; dims]` leaves aggregate in `O(N)` (`< 1 ms`
    ///   even for `point_count = u32::MAX`).
    /// - Values at `1e±150`, `1e+160`, and `[-1e308, +1e308]` never overflow/underflow into `NaN`.
    #[cfg(feature = "alloc")]
    pub fn query_aggregate(
        &self,
        min_b: &[f64],
        max_b: &[f64],
    ) -> Result<(AggregateStats, QueryStats), VuxError> {
        let dims = self.header.dims as usize;
        if min_b.len() != dims || max_b.len() != dims {
            return Err(VuxError::InvalidDimension);
        }
        for j in 0..dims {
            require_finite(min_b[j])?;
            require_finite(max_b[j])?;
            if min_b[j] > max_b[j] {
                return Err(VuxError::InvalidDimension);
            }
        }

        let mut stats = QueryStats {
            nodes_visited: 0,
            leaves_decoded: 0,
            bytes_touched: VUXB_HEADER_BYTES,
            total_file_bytes: self.bytes.len(),
        };
        let mut total_count: u64 = 0;
        let mut anchor = vec![0.0f64; dims];
        let mut scale_exp = vec![i32::MIN; dims];
        let mut mean_y = vec![0.0f64; dims];
        let mut m2_y = vec![0.0f64; dims];

        if self.header.record_count == 0 {
            return Ok((
                AggregateStats {
                    count: 0,
                    mean: mean_y,
                    variance: m2_y,
                },
                stats,
            ));
        }

        let mut scratch = vec![0.0; dims];
        let mut stack: Vec<(&'a [u8], u16)> = Vec::with_capacity(64);
        stack.push((self.tree_slice(), 0));

        while let Some((rem, depth)) = stack.pop() {
            if rem.is_empty() {
                return Err(VuxError::CorruptStream);
            }
            let tag = rem[0];
            stats.nodes_visited = stats.nodes_visited.saturating_add(1);

            if tag == NODE_TAG_LEAF || tag == NODE_TAG_INCOMPRESSIBLE_RAW {
                let leaf = self.parse_leaf_frame(rem, true)?;
                if let Some(aabb) = leaf.aabb_slice
                    && !self.aabb_intersects_box(aabb, min_b, max_b)
                {
                    stats.bytes_touched = stats
                        .bytes_touched
                        .saturating_add(leaf.total_leaf_len - leaf.residual_slice.len());
                    continue;
                }
                stats.leaves_decoded = stats.leaves_decoded.saturating_add(1);
                stats.bytes_touched = stats.bytes_touched.saturating_add(leaf.total_leaf_len);

                // O(N) anchor-shifted Chan merge for constant-record leaves (incl. bw == [0; dims] & adaptive sum_bw == 0!).
                if leaf.is_constant_record() {
                    self.decode_constant_leaf_record_into(&leaf, &mut scratch)?;
                    let inside = (0..dims).all(|j| scratch[j] >= min_b[j] && scratch[j] <= max_b[j]);
                    if inside {
                        scaled_welford_merge(
                            &mut total_count,
                            &mut anchor,
                            &mut scale_exp,
                            &mut mean_y,
                            &mut m2_y,
                            &scratch,
                            leaf.point_count as u64,
                        )?;
                    }
                    continue;
                }

                // Stream records and merge via anchor-shifted dynamic-exponent Welford.
                let fully_inside = leaf
                    .aabb_slice
                    .is_some_and(|a| self.aabb_contained_in_box(a, min_b, max_b));
                self.stream_leaf_frame(&leaf, &mut scratch, |_id, rec| {
                    if !fully_inside {
                        for j in 0..dims {
                            if rec[j] < min_b[j] || rec[j] > max_b[j] {
                                return Ok(());
                            }
                        }
                    }
                    scaled_welford_merge(
                        &mut total_count,
                        &mut anchor,
                        &mut scale_exp,
                        &mut mean_y,
                        &mut m2_y,
                        rec,
                        1,
                    )
                })?;
                continue;
            }

            if depth >= MAX_DATA_BSP_DEPTH {
                return Err(VuxError::MaxNestingExceeded {
                    limit: MAX_DATA_BSP_DEPTH,
                });
            }
            let hdr = self.parse_internal_header(rem)?;
            stats.bytes_touched = stats.bytes_touched.saturating_add(hdr.header_len);

            if let Some(aabb) = hdr.aabb_slice
                && !self.aabb_intersects_box(aabb, min_b, max_b)
            {
                continue;
            }
            let (s_min, s_max) = self.eval_hyperplane_box_range(&hdr, min_b, max_b)?;
            let after_hdr = &rem[hdr.header_len..];
            let left = &after_hdr[..hdr.right_skip_bytes];
            let right = &after_hdr[hdr.right_skip_bytes..];
            let eps = 1.0e-12 * (1.0 + abs_f64(hdr.threshold));
            if s_max >= -eps {
                stack.push((right, depth + 1));
            }
            if s_min <= eps {
                stack.push((left, depth + 1));
            }
        }

        let mut mean = vec![0.0; dims];
        let mut variance = vec![0.0; dims];
        if total_count > 0 {
            let inv_n = 1.0 / (total_count as f64);
            for j in 0..dims {
                if scale_exp[j] == i32::MIN {
                    mean[j] = anchor[j];
                    variance[j] = 0.0;
                } else {
                    let shift_mean = scalbn_f64(mean_y[j], scale_exp[j]);
                    let m_raw = anchor[j] + shift_mean;
                    mean[j] = if m_raw.is_finite() {
                        m_raw
                    } else {
                        scalbn_f64(0.5 * anchor[j] + 0.5 * shift_mean, 1)
                    };
                    let var_y = (m2_y[j] * inv_n).max(0.0);
                    variance[j] = scalbn_f64(var_y, 2 * scale_exp[j]);
                }
            }
        }

        Ok((
            AggregateStats {
                count: total_count,
                mean,
                variance,
            },
            stats,
        ))
    }

    /// Full dataset decoder strictly enforcing `DecodeBudget` BEFORE any allocation (`DEF-P3-03`),
    /// uniform `LEAF_FLAG_HAS_ROW_IDS`, exact total record count (`sum(point_count) == record_count`),
    /// and bitset-verified uniqueness of all row IDs (zero silent zero-fill or overwrite).
    #[cfg(feature = "alloc")]
    pub fn decode_all(&self, budget: &DecodeBudget) -> Result<Vec<f64>, VuxError> {
        let dims = self.header.dims as usize;
        let total_records =
            usize::try_from(self.header.record_count).map_err(|_| VuxError::ResourceLimitExceeded {
                limit: budget.max_records,
                requested: usize::MAX,
            })?;
        check_decode_budget(total_records, dims, budget)?;

        if total_records == 0 {
            return Ok(Vec::new());
        }

        let total_elems = total_records
            .checked_mul(dims)
            .ok_or(VuxError::ResourceLimitExceeded {
                limit: budget.max_alloc_bytes,
                requested: usize::MAX,
            })?;
        let mut out = vec![0.0; total_elems];
        let mut scratch = vec![0.0; dims];
        let mut cursor = 0usize;
        let mut decoded_records = 0usize;
        let mut row_ids_mode: Option<bool> = None;
        let mut seen_row_ids: Vec<u64> = Vec::new();
        let mut seen_nodes: u32 = 0;
        let mut seen_leaves: u32 = 0;

        let mut stack: Vec<(&'a [u8], u16)> = Vec::with_capacity(64);
        stack.push((self.tree_slice(), 0));

        while let Some((rem, depth)) = stack.pop() {
            if rem.is_empty() {
                return Err(VuxError::CorruptStream);
            }
            let tag = rem[0];
            seen_nodes = seen_nodes.saturating_add(1);

            if tag == NODE_TAG_LEAF || tag == NODE_TAG_INCOMPRESSIBLE_RAW {
                let leaf = self.parse_leaf_frame(rem, true)?;
                seen_leaves = seen_leaves.saturating_add(1);
                let has_ids = leaf.row_ids_slice.is_some();
                match row_ids_mode {
                    None => {
                        row_ids_mode = Some(has_ids);
                        if has_ids {
                            seen_row_ids.resize(total_records.div_ceil(64), 0u64);
                        }
                    }
                    Some(expected_has_ids) => {
                        if has_ids != expected_has_ids {
                            return Err(VuxError::CorruptStream);
                        }
                    }
                }

                let next_decoded = decoded_records
                    .checked_add(leaf.point_count as usize)
                    .ok_or(VuxError::CorruptStream)?;
                if next_decoded > total_records {
                    return Err(VuxError::CorruptStream);
                }

                self.stream_leaf_frame(&leaf, &mut scratch, |row_id, rec| {
                    let dst_row = if has_ids {
                        let r = row_id as usize;
                        if r >= total_records {
                            return Err(VuxError::CorruptStream);
                        }
                        let word = r >> 6;
                        let bit = 1u64 << (r & 63);
                        if (seen_row_ids[word] & bit) != 0 {
                            return Err(VuxError::CorruptStream);
                        }
                        seen_row_ids[word] |= bit;
                        r
                    } else {
                        let r = cursor;
                        if r >= total_records {
                            return Err(VuxError::CorruptStream);
                        }
                        cursor += 1;
                        r
                    };
                    out[dst_row * dims..(dst_row + 1) * dims].copy_from_slice(rec);
                    Ok(())
                })?;
                decoded_records = next_decoded;
                continue;
            }

            if depth >= MAX_DATA_BSP_DEPTH {
                return Err(VuxError::MaxNestingExceeded {
                    limit: MAX_DATA_BSP_DEPTH,
                });
            }
            let hdr = self.parse_internal_header(rem)?;
            let after_hdr = &rem[hdr.header_len..];
            let left = &after_hdr[..hdr.right_skip_bytes];
            let right = &after_hdr[hdr.right_skip_bytes..];
            // Push right first so left is decoded first in canonical pre-order.
            stack.push((right, depth + 1));
            stack.push((left, depth + 1));
        }

        if seen_nodes != self.header.node_count
            || seen_leaves != self.header.leaf_count
            || decoded_records != total_records
        {
            return Err(VuxError::CorruptStream);
        }

        Ok(out)
    }

    /// Reads the optional initial PCA `StiefelFrame` stored in Section 1 (if `FLAG_HAS_STIEFEL_INIT`).
    #[cfg(feature = "alloc")]
    pub fn stiefel_init(&self) -> Result<Option<StiefelFrame>, VuxError> {
        if !self.header.has_stiefel_init() {
            return Ok(None);
        }
        let dims = self.header.dims as usize;
        let padded = dims.max(3);
        let p = self.header.scalar_bytes();
        let mut pos = VUXB_HEADER_BYTES + 4 * dims * p;
        let mut basis = vec![[0.0; 3]; padded];
        for row in &mut basis {
            for slot in row.iter_mut() {
                *slot = read_scalar_finite(self.bytes, &mut pos, true)?;
            }
        }
        Ok(Some(StiefelFrame::from_basis(dims, basis)?))
    }

    /// Extracts all compressed leaf cell summaries (`centroid`, `stddevs`) WITHOUT decompressing
    /// leaf residuals, enforcing `DecodeBudget::default()` against forged `leaf_count` OOM bombs.
    #[cfg(feature = "alloc")]
    pub fn leaf_summaries(&self) -> Result<Vec<LeafCellSummary>, VuxError> {
        self.leaf_summaries_with_budget(&DecodeBudget::default())
    }

    /// Budget-enforced compressed leaf summary extractor (`DEF-RT-04` hardened: zero blind
    /// pre-allocation from untrusted `header.leaf_count`, exact minimum-frame feasibility check,
    /// and incremental heap ceiling enforcement per decoded leaf).
    #[cfg(feature = "alloc")]
    pub fn leaf_summaries_with_budget(
        &self,
        budget: &DecodeBudget,
    ) -> Result<Vec<LeafCellSummary>, VuxError> {
        let dims = self.header.dims as usize;
        if self.header.record_count == 0 {
            return Ok(Vec::new());
        }

        // Feasibility check BEFORE any allocation: each `0x00` leaf requires at least
        // 14 + centroid_bytes on wire, eliminating `leaf_count = 100_000` bombs in O(1)!
        if !self.header.is_incompressible_fallback() {
            let centroid_bytes: u64 = if self.header.is_lossless() {
                (dims as u64)
                    .checked_mul(self.header.scalar_bytes() as u64)
                    .ok_or(VuxError::CorruptStream)?
            } else {
                (dims as u64).checked_mul(2).ok_or(VuxError::CorruptStream)?
            };
            let min_leaf_bytes = 14u64
                .checked_add(centroid_bytes)
                .ok_or(VuxError::CorruptStream)?;
            let min_total_leaf_bytes = (self.header.leaf_count as u64)
                .checked_mul(min_leaf_bytes)
                .ok_or(VuxError::CorruptStream)?;
            if min_total_leaf_bytes > self.header.tree_byte_len {
                return Err(VuxError::CorruptStream);
            }
        }

        let per_leaf_heap_bytes = core::mem::size_of::<LeafCellSummary>()
            .checked_add(
                dims.checked_mul(2 * core::mem::size_of::<f64>())
                    .ok_or(VuxError::ResourceLimitExceeded {
                        limit: budget.max_alloc_bytes,
                        requested: usize::MAX,
                    })?,
            )
            .ok_or(VuxError::ResourceLimitExceeded {
                limit: budget.max_alloc_bytes,
                requested: usize::MAX,
            })?;

        // Never pre-allocate `header.leaf_count` blindly: grow strictly as validated leaves arrive.
        let mut out: Vec<LeafCellSummary> = Vec::new();
        let mut stack: Vec<(&'a [u8], u64, u16)> = Vec::with_capacity(64);
        stack.push((self.tree_slice(), self.header.tree_offset, 0));
        let mut seen_nodes: u32 = 0;
        let mut seen_leaves: u32 = 0;

        while let Some((rem, abs_off, depth)) = stack.pop() {
            if rem.is_empty() {
                return Err(VuxError::CorruptStream);
            }
            let tag = rem[0];
            seen_nodes = seen_nodes.saturating_add(1);
            if tag == NODE_TAG_LEAF || tag == NODE_TAG_INCOMPRESSIBLE_RAW {
                let leaf = self.parse_leaf_frame(rem, true)?;
                seen_leaves = seen_leaves.saturating_add(1);
                let next_count = out.len() + 1;
                let next_heap_bytes = next_count.checked_mul(per_leaf_heap_bytes).ok_or(
                    VuxError::ResourceLimitExceeded {
                        limit: budget.max_alloc_bytes,
                        requested: usize::MAX,
                    },
                )?;
                if next_heap_bytes > budget.max_alloc_bytes {
                    return Err(VuxError::ResourceLimitExceeded {
                        limit: budget.max_alloc_bytes,
                        requested: next_heap_bytes,
                    });
                }

                let mut centroid = vec![0.0; dims];
                let mut stddevs = vec![0.0; dims];

                if tag == NODE_TAG_INCOMPRESSIBLE_RAW {
                    for j in 0..dims {
                        centroid[j] = self.global_mean_at(j);
                        stddevs[j] = self.global_scale_at(j);
                    }
                } else {
                    self.decode_leaf_centroid_into(&leaf, &mut centroid)?;
                    if let Some(sd) = leaf.stddevs_slice {
                        for j in 0..dims {
                            let q = u16::from_le_bytes([sd[j * 2], sd[j * 2 + 1]]);
                            stddevs[j] = dequantize_stddev_u16(
                                q,
                                self.global_min_at(j),
                                self.global_max_at(j),
                            );
                        }
                    } else if let Some(aabb) = leaf.aabb_slice {
                        for j in 0..dims {
                            let mn_q = u16::from_le_bytes([aabb[j * 2], aabb[j * 2 + 1]]);
                            let mx_q = u16::from_le_bytes([
                                aabb[dims * 2 + j * 2],
                                aabb[dims * 2 + j * 2 + 1],
                            ]);
                            let g_min = self.global_min_at(j);
                            let g_max = self.global_max_at(j);
                            let lo = dequantize_scalar_u16(mn_q, g_min, g_max);
                            let hi = dequantize_scalar_u16(mx_q, g_min, g_max);
                            stddevs[j] = 0.5 * hi - 0.5 * lo;
                        }
                    }
                }

                out.push(LeafCellSummary {
                    leaf_id: leaf.leaf_id,
                    point_count: leaf.point_count,
                    leaf_byte_offset: abs_off,
                    centroid,
                    stddevs,
                });
                continue;
            }

            if depth >= MAX_DATA_BSP_DEPTH {
                return Err(VuxError::MaxNestingExceeded {
                    limit: MAX_DATA_BSP_DEPTH,
                });
            }
            let hdr = self.parse_internal_header(rem)?;
            let after_hdr = &rem[hdr.header_len..];
            let left = &after_hdr[..hdr.right_skip_bytes];
            let right = &after_hdr[hdr.right_skip_bytes..];
            stack.push((
                right,
                abs_off + (hdr.header_len + hdr.right_skip_bytes) as u64,
                depth + 1,
            ));
            stack.push((left, abs_off + hdr.header_len as u64, depth + 1));
        }
        if seen_nodes != self.header.node_count || seen_leaves != self.header.leaf_count {
            return Err(VuxError::CorruptStream);
        }
        Ok(out)
    }

    /// Reads Section 1 global normalization vectors `(global_mean, global_scale)`.
    #[cfg(feature = "alloc")]
    pub fn global_mean_and_scale(&self) -> (Vec<f64>, Vec<f64>) {
        let dims = self.header.dims as usize;
        let mut mean = Vec::with_capacity(dims);
        let mut scale = Vec::with_capacity(dims);
        for j in 0..dims {
            mean.push(self.global_mean_at(j));
            scale.push(self.global_scale_at(j));
        }
        (mean, scale)
    }

    /// Extracts decoded rank-`<= 3` leaf covariance factors (`FLAG_HAS_LEAF_LOWRANK_COV = 0x0100`)
    /// without decoding leaf residuals, enforcing `DecodeBudget`.
    #[cfg(feature = "alloc")]
    pub fn leaf_lowrank_covariances(
        &self,
        budget: &DecodeBudget,
    ) -> Result<Vec<LeafLowrankCov>, VuxError> {
        let dims = self.header.dims as usize;
        if self.header.record_count == 0 {
            return Ok(Vec::new());
        }
        if !self.header.has_leaf_lowrank_cov() {
            return Err(VuxError::InvalidFormat);
        }
        let is_f64 = self.header.precision() == DataPrecision::F64;
        let p_bytes = self.header.scalar_bytes();
        let per_leaf_heap = core::mem::size_of::<LeafLowrankCov>()
            .saturating_add(dims.saturating_mul(4 * core::mem::size_of::<f64>()));

        let mut out = Vec::new();
        let mut stack: Vec<(&'a [u8], u64, u16)> = Vec::with_capacity(64);
        stack.push((self.tree_slice(), self.header.tree_offset, 0));
        let mut seen_nodes: u32 = 0;
        let mut seen_leaves: u32 = 0;

        while let Some((rem, abs_off, depth)) = stack.pop() {
            if rem.is_empty() {
                return Err(VuxError::CorruptStream);
            }
            let tag = rem[0];
            seen_nodes = seen_nodes.saturating_add(1);
            if tag == NODE_TAG_LEAF || tag == NODE_TAG_INCOMPRESSIBLE_RAW {
                let leaf = self.parse_leaf_frame(rem, true)?;
                seen_leaves = seen_leaves.saturating_add(1);
                let next_heap = (out.len() + 1).saturating_mul(per_leaf_heap);
                if next_heap > budget.max_alloc_bytes {
                    return Err(VuxError::ResourceLimitExceeded {
                        limit: budget.max_alloc_bytes,
                        requested: next_heap,
                    });
                }

                let mut centroid = vec![0.0; dims];
                self.decode_leaf_centroid_into(&leaf, &mut centroid)?;
                let lr = leaf.lowrank_cov_slice.ok_or(VuxError::CorruptStream)?;
                let mut pos = 0usize;
                let rank = read_u8(lr, &mut pos)?;
                let sigma_res_sq = read_scalar_finite(lr, &mut pos, is_f64)?;
                let mut factors = Vec::with_capacity(rank as usize);
                for _ in 0..rank {
                    let mut f = Vec::with_capacity(dims);
                    for _ in 0..dims {
                        f.push(read_scalar_at(lr, pos, is_f64)?);
                        pos += p_bytes;
                    }
                    factors.push(f);
                }

                out.push(LeafLowrankCov {
                    leaf_id: leaf.leaf_id,
                    point_count: leaf.point_count,
                    leaf_byte_offset: abs_off,
                    centroid,
                    rank,
                    sigma_res_sq,
                    factors,
                });
                continue;
            }

            if depth >= MAX_DATA_BSP_DEPTH {
                return Err(VuxError::MaxNestingExceeded {
                    limit: MAX_DATA_BSP_DEPTH,
                });
            }
            let hdr = self.parse_internal_header(rem)?;
            let after_hdr = &rem[hdr.header_len..];
            let left = &after_hdr[..hdr.right_skip_bytes];
            let right = &after_hdr[hdr.right_skip_bytes..];
            stack.push((
                right,
                abs_off + (hdr.header_len + hdr.right_skip_bytes) as u64,
                depth + 1,
            ));
            stack.push((left, abs_off + hdr.header_len as u64, depth + 1));
        }

        if seen_nodes != self.header.node_count || seen_leaves != self.header.leaf_count {
            return Err(VuxError::CorruptStream);
        }
        Ok(out)
    }

    #[cfg(all(feature = "alloc", feature = "splat"))]
    #[inline]
    pub(crate) fn tree_bytes(&self) -> &'a [u8] {
        self.tree_slice()
    }

    #[cfg(all(feature = "alloc", feature = "splat"))]
    pub(crate) fn aabb_bounds_3(&self, aabb_slice: &[u8]) -> ([f64; 3], [f64; 3]) {
        let mut mn = [0.0f64; 3];
        let mut mx = [0.0f64; 3];
        let dims = (self.header.dims as usize).min(3);
        for j in 0..dims {
            let mn_q = u16::from_le_bytes([aabb_slice[j * 2], aabb_slice[j * 2 + 1]]);
            let mx_q = u16::from_le_bytes([
                aabb_slice[(self.header.dims as usize) * 2 + j * 2],
                aabb_slice[(self.header.dims as usize) * 2 + j * 2 + 1],
            ]);
            let g_min = self.global_min_at(j);
            let g_max = self.global_max_at(j);
            mn[j] = dequantize_scalar_u16(mn_q, g_min, g_max);
            mx[j] = dequantize_scalar_u16(mx_q, g_min, g_max);
        }
        (mn, mx)
    }

    #[cfg(all(feature = "alloc", feature = "splat"))]
    pub(crate) fn parse_internal_for_vuxs(
        &self,
        rem: &'a [u8],
    ) -> Result<(usize, usize, Option<AabbBounds3>), VuxError> {
        let hdr = self.parse_internal_header(rem)?;
        let aabb = hdr.aabb_slice.map(|s| self.aabb_bounds_3(s));
        Ok((hdr.header_len, hdr.right_skip_bytes, aabb))
    }

    #[cfg(all(feature = "alloc", feature = "splat"))]
    pub(crate) fn parse_leaf_for_vuxs(
        &self,
        rem: &'a [u8],
    ) -> Result<(u32, u32, Option<AabbBounds3>, usize), VuxError> {
        let leaf = self.parse_leaf_frame(rem, true)?;
        let aabb = leaf.aabb_slice.map(|s| self.aabb_bounds_3(s));
        Ok((leaf.leaf_id, leaf.point_count, aabb, leaf.total_leaf_len))
    }
}

#[cfg(feature = "alloc")]
fn check_decode_budget(records: usize, dims: usize, budget: &DecodeBudget) -> Result<(), VuxError> {
    if records > budget.max_records {
        return Err(VuxError::ResourceLimitExceeded {
            limit: budget.max_records,
            requested: records,
        });
    }
    let bytes = records
        .checked_mul(dims)
        .and_then(|v| v.checked_mul(core::mem::size_of::<f64>()))
        .ok_or(VuxError::ResourceLimitExceeded {
            limit: budget.max_alloc_bytes,
            requested: usize::MAX,
        })?;
    if bytes > budget.max_alloc_bytes {
        return Err(VuxError::ResourceLimitExceeded {
            limit: budget.max_alloc_bytes,
            requested: bytes,
        });
    }
    Ok(())
}

#[cfg(feature = "alloc")]
fn euclidean_dist_nd(a: &[f64], b: &[f64]) -> f64 {
    let mut max_d = 0.0f64;
    let mut overflowed = false;
    for (&ai, &bi) in a.iter().zip(b.iter()) {
        let d = abs_f64(ai - bi);
        if !d.is_finite() {
            overflowed = true;
            break;
        }
        if d > max_d {
            max_d = d;
        }
    }
    if overflowed {
        let mut max_half = 0.0f64;
        for (&ai, &bi) in a.iter().zip(b.iter()) {
            let hd = abs_f64(0.5 * ai - 0.5 * bi);
            if hd > max_half {
                max_half = hd;
            }
        }
        if max_half == 0.0 {
            return 0.0;
        }
        let exp = f64_power2_exp_vuxb(max_half);
        let inv = scalbn_f64(1.0, -exp);
        let mut sum_sq = 0.0f64;
        for (&ai, &bi) in a.iter().zip(b.iter()) {
            let s = (0.5 * ai - 0.5 * bi) * inv;
            sum_sq += s * s;
        }
        return scalbn_f64(sqrt_f64(sum_sq), exp + 1);
    }
    if max_d == 0.0 {
        return 0.0;
    }
    let exp = f64_power2_exp_vuxb(max_d);
    let inv = scalbn_f64(1.0, -exp);
    let mut sum_sq = 0.0f64;
    for (&ai, &bi) in a.iter().zip(b.iter()) {
        let s = (ai - bi) * inv;
        sum_sq += s * s;
    }
    scalbn_f64(sqrt_f64(sum_sq), exp)
}

#[cfg(feature = "alloc")]
fn scaled_welford_merge(
    total_count: &mut u64,
    anchor: &mut [f64],
    scale_exp: &mut [i32],
    mean_y: &mut [f64],
    m2_y: &mut [f64],
    rec: &[f64],
    nb: u64,
) -> Result<(), VuxError> {
    if nb == 0 {
        return Ok(());
    }
    let dims = rec.len();
    if *total_count == 0 {
        for j in 0..dims {
            anchor[j] = rec[j];
            scale_exp[j] = i32::MIN;
            mean_y[j] = 0.0;
            m2_y[j] = 0.0;
        }
        *total_count = nb;
        return Ok(());
    }

    let na = *total_count;
    let new_n = na.checked_add(nb).ok_or(VuxError::CorruptStream)?;
    let naf = na as f64;
    let nbf = nb as f64;
    let new_nf = new_n as f64;
    let weight = nbf / new_nf;

    for j in 0..dims {
        let raw_dz = rec[j] - anchor[j];
        let (dz, extra_exp) = if raw_dz.is_finite() {
            (raw_dz, 0i32)
        } else {
            (0.5 * rec[j] - 0.5 * anchor[j], 1i32)
        };
        if dz != 0.0 {
            let xe = f64_power2_exp_vuxb(abs_f64(dz)) + extra_exp;
            if scale_exp[j] == i32::MIN {
                scale_exp[j] = xe;
            } else if xe > scale_exp[j] {
                let shift = scale_exp[j] - xe;
                mean_y[j] = scalbn_f64(mean_y[j], shift);
                m2_y[j] = scalbn_f64(m2_y[j], 2 * shift);
                scale_exp[j] = xe;
            }
        }
        let y = if scale_exp[j] == i32::MIN {
            0.0
        } else {
            scalbn_f64(dz, extra_exp - scale_exp[j])
        };
        if nb == 1 {
            let delta = y - mean_y[j];
            mean_y[j] += delta / new_nf;
            let delta2 = y - mean_y[j];
            m2_y[j] += delta * delta2;
        } else {
            let delta = y - mean_y[j];
            mean_y[j] += delta * weight;
            m2_y[j] += delta * delta * (naf * weight);
        }
    }
    *total_count = new_n;
    Ok(())
}

#[cfg(feature = "alloc")]
fn insert_knn_candidate(best: &mut Vec<(f64, Vec<f64>)>, k: usize, dist: f64, rec: &[f64]) {
    if best.len() == k && dist >= best[k - 1].0 {
        return;
    }
    let pos = best.partition_point(|&(existing_d, _)| existing_d <= dist);
    if best.len() < k {
        best.insert(pos, (dist, rec.to_vec()));
    } else if pos < k {
        best.pop();
        best.insert(pos, (dist, rec.to_vec()));
    }
}

// ============================================================================
// Canonical VUXB v1.0 Binary Encoder (`#[cfg(feature = "alloc")]`)
// ============================================================================

#[cfg(feature = "alloc")]
#[inline]
fn push_scalar(out: &mut Vec<u8>, v: f64, precision: DataPrecision) {
    match precision {
        DataPrecision::F32 => out.extend_from_slice(&(v as f32).to_le_bytes()),
        DataPrecision::F64 => out.extend_from_slice(&v.to_le_bytes()),
    }
}

/// Encodes a flat row-major `M x N` dataset into canonical `VUXB` v1.0 binary wire format.
///
/// Validates `flat_records.len() == record_count.checked_mul(dims)?`, rejects `dims == 0`
/// (`InvalidDimension`) and non-finite inputs (`NonFiniteInput`), runs closed-loop BFOS
/// rate-distortion pruning, and writes exact CRC32 (+ optional SHA-256) integrity sections.
#[cfg(feature = "alloc")]
pub fn encode_vuxb(
    flat_records: &[f64],
    record_count: usize,
    dims: usize,
    cfg: &DataBspConfig,
    diagnostics: &mut Vec<VuxDiagnostic>,
) -> Result<Vec<u8>, VuxError> {
    let (bytes, _, _) = encode_vuxb_inner(flat_records, record_count, dims, cfg, diagnostics, false)?;
    Ok(bytes)
}

#[cfg(all(feature = "alloc", feature = "splat"))]
pub(crate) fn encode_vuxb_spatial_for_vuxs(
    points_flat: &[f64],
    record_count: usize,
    min_leaf_size: usize,
) -> Result<VuxbEncodedWithGroups, VuxError> {
    let cfg = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F32,
        lossless: false,
        lambda: 0.0,
        target_rmse: None,
        max_linf_tol: None,
        alpha_balance: 0.15,
        min_leaf_size: min_leaf_size.max(1),
        store_internal_aabb: true,
        store_internal_centroid: false,
        store_leaf_cov: false,
        store_sha256_footer: false,
        store_stiefel_init: false,
        store_row_ids: false,
        store_leaf_lowrank_cov: false,
    };
    let mut diag = Vec::new();
    encode_vuxb_inner(points_flat, record_count, 3, &cfg, &mut diag, true)
}

#[cfg(feature = "alloc")]
fn encode_vuxb_inner(
    flat_records: &[f64],
    record_count: usize,
    dims: usize,
    cfg: &DataBspConfig,
    diagnostics: &mut Vec<VuxDiagnostic>,
    collect_groups: bool,
) -> Result<VuxbEncodedWithGroups, VuxError> {
    let built = build_data_bsp(flat_records, record_count, dims, cfg, diagnostics)?;
    let is_f64 = cfg.precision == DataPrecision::F64;
    let p_bytes = if is_f64 { 8usize } else { 4usize };

    let store_stiefel = cfg.store_stiefel_init && record_count > 0;
    let stiefel_frame = if store_stiefel {
        Some(StiefelFrame::from_pca(
            &built.normalized_records,
            record_count,
            dims,
        )?)
    } else {
        None
    };

    let mut flags: u16 = 0;
    if cfg.lossless {
        flags |= FLAG_LOSSLESS;
    }
    if is_f64 {
        flags |= FLAG_F64_PRECISION;
    }
    if cfg.store_internal_aabb {
        flags |= FLAG_HAS_INTERNAL_AABB;
    }
    if cfg.store_internal_centroid {
        flags |= FLAG_HAS_INTERNAL_CENTROID;
    }
    if cfg.store_leaf_cov {
        flags |= FLAG_HAS_LEAF_COV;
    }
    if built.use_raw_fallback {
        flags |= FLAG_INCOMPRESSIBLE_FALLBACK;
    }
    if cfg.store_sha256_footer {
        flags |= FLAG_HAS_SHA256_FOOTER;
    }
    if store_stiefel {
        flags |= FLAG_HAS_STIEFEL_INIT;
    }
    if cfg.store_leaf_lowrank_cov && record_count > 0 && !built.use_raw_fallback {
        flags |= FLAG_HAS_LEAF_LOWRANK_COV;
    }

    // Reserve 64-byte header placeholder.
    let mut out = vec![0u8; VUXB_HEADER_BYTES];
    let mut leaf_groups: Vec<Vec<usize>> = Vec::new();
    let mut internal_groups: Vec<Vec<usize>> = Vec::new();

    // Section 1: Attribute Normalization & Optional Stiefel Init Frame.
    for &v in &built.global.min {
        push_scalar(&mut out, v, cfg.precision);
    }
    for &v in &built.global.max {
        push_scalar(&mut out, v, cfg.precision);
    }
    for &v in &built.global.mean {
        push_scalar(&mut out, v, cfg.precision);
    }
    for &v in &built.global.scale {
        push_scalar(&mut out, v, cfg.precision);
    }
    if let Some(frame) = &stiefel_frame {
        for row in &frame.basis {
            for &v in row {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }

    let tree_offset = out.len() as u64;
    let mut node_count: u32 = 0;
    let mut leaf_count: u32 = 0;
    let mut max_depth: u16 = 0;

    // Section 2: Monotonic Pre-Order BSP Tree + Interleaved Leaf Pool.
    if record_count > 0 {
        if built.use_raw_fallback {
            node_count = 1;
            leaf_count = 1;
            max_depth = 0;
            if collect_groups {
                leaf_groups.push((0..record_count).collect());
            }
            out.push(NODE_TAG_INCOMPRESSIBLE_RAW);
            out.extend_from_slice(&(record_count as u32).to_le_bytes());
            let raw_len = (record_count as u64) * (dims as u64) * (p_bytes as u64);
            out.extend_from_slice(&raw_len.to_le_bytes());
            for &v in &built.normalized_records {
                push_scalar(&mut out, v, cfg.precision);
            }
        } else if let Some(root) = built.root {
            let row_id_bw: u8 = if cfg.store_row_ids && record_count > 1 {
                let max_id = (record_count - 1) as u32;
                (32 - max_id.leading_zeros()) as u8
            } else {
                0
            };

            enum SerTask {
                EmitNode(usize, u16),
                PatchRightSkip {
                    skip_field_pos: usize,
                    left_start_pos: usize,
                },
            }

            let mut stack = Vec::with_capacity(64);
            stack.push(SerTask::EmitNode(root, 0));

            while let Some(task) = stack.pop() {
                match task {
                    SerTask::PatchRightSkip {
                        skip_field_pos,
                        left_start_pos,
                    } => {
                        let skip = (out.len() - left_start_pos) as u64;
                        out[skip_field_pos..skip_field_pos + 8]
                            .copy_from_slice(&skip.to_le_bytes());
                    }
                    SerTask::EmitNode(u, depth) => {
                        node_count = node_count.saturating_add(1);
                        if depth > max_depth {
                            max_depth = depth;
                        }
                        let nd = &built.nodes[u];
                        let is_internal = built.keep_split[u] && nd.split.is_some();

                        if is_internal {
                            if collect_groups {
                                internal_groups.push(nd.indices.clone());
                            }
                            let sp = nd.split.as_ref().unwrap();
                            let tag = match &sp.hyperplane {
                                QuantizedHyperplane::AxisAligned { .. } => NODE_TAG_AXIS_ALIGNED,
                                QuantizedHyperplane::SparseK { .. } => NODE_TAG_SPARSE_K,
                                QuantizedHyperplane::ObliquePca { .. } => NODE_TAG_OBLIQUE_PCA,
                            };
                            out.push(tag);
                            let skip_field_pos = out.len();
                            out.extend_from_slice(&0u64.to_le_bytes());
                            out.extend_from_slice(&(nd.indices.len() as u32).to_le_bytes());

                            match &sp.hyperplane {
                                QuantizedHyperplane::AxisAligned {
                                    axis_idx,
                                    threshold,
                                } => {
                                    out.extend_from_slice(&axis_idx.to_le_bytes());
                                    push_scalar(&mut out, *threshold, cfg.precision);
                                }
                                QuantizedHyperplane::SparseK {
                                    axes,
                                    q_components,
                                    last_sign,
                                    threshold,
                                } => {
                                    out.extend_from_slice(&(axes.len() as u16).to_le_bytes());
                                    for &ax in axes {
                                        out.extend_from_slice(&ax.to_le_bytes());
                                    }
                                    if built.normal_q_bits == 16 {
                                        for &q in q_components {
                                            out.extend_from_slice(&q.to_le_bytes());
                                        }
                                    } else {
                                        for &q in q_components {
                                            out.push((q as i8) as u8);
                                        }
                                    }
                                    out.push(*last_sign);
                                    push_scalar(&mut out, *threshold, cfg.precision);
                                }
                                QuantizedHyperplane::ObliquePca {
                                    q_components,
                                    last_sign,
                                    threshold,
                                } => {
                                    if built.normal_q_bits == 16 {
                                        for &q in q_components {
                                            out.extend_from_slice(&q.to_le_bytes());
                                        }
                                    } else {
                                        for &q in q_components {
                                            out.push((q as i8) as u8);
                                        }
                                    }
                                    out.push(*last_sign);
                                    push_scalar(&mut out, *threshold, cfg.precision);
                                }
                            }

                            if cfg.store_internal_aabb {
                                for &q in &nd.aabb_min_q {
                                    out.extend_from_slice(&q.to_le_bytes());
                                }
                                for &q in &nd.aabb_max_q {
                                    out.extend_from_slice(&q.to_le_bytes());
                                }
                            }
                            if cfg.store_internal_centroid {
                                for &q in &nd.centroid_q {
                                    out.extend_from_slice(&q.to_le_bytes());
                                }
                            }

                            let left_start_pos = out.len();
                            stack.push(SerTask::EmitNode(sp.right, depth + 1));
                            stack.push(SerTask::PatchRightSkip {
                                skip_field_pos,
                                left_start_pos,
                            });
                            stack.push(SerTask::EmitNode(sp.left, depth + 1));
                        } else {
                            // Leaf node (`0x00`).
                            let lid = leaf_count;
                            leaf_count = leaf_count.saturating_add(1);
                            if collect_groups {
                                leaf_groups.push(nd.indices.clone());
                            }
                            let plan = &nd.leaf_residual_plan;
                            let mut leaf_flags = (plan.codec & 0x07) << 2;
                            if plan.zero_variance {
                                leaf_flags |= LEAF_FLAG_ZERO_VARIANCE;
                            }
                            if cfg.store_row_ids {
                                leaf_flags |= LEAF_FLAG_HAS_ROW_IDS;
                            }

                            out.push(NODE_TAG_LEAF);
                            out.push(leaf_flags);
                            out.extend_from_slice(&lid.to_le_bytes());
                            out.extend_from_slice(&(nd.indices.len() as u32).to_le_bytes());

                            if cfg.lossless {
                                for &c in &nd.centroid_exact {
                                    push_scalar(&mut out, c, cfg.precision);
                                }
                            } else {
                                for &q in &nd.centroid_q {
                                    out.extend_from_slice(&q.to_le_bytes());
                                }
                            }

                            if cfg.store_leaf_cov {
                                for &q in &nd.stddevs_q {
                                    out.extend_from_slice(&q.to_le_bytes());
                                }
                            }
                            if cfg.store_internal_aabb {
                                for &q in &nd.aabb_min_q {
                                    out.extend_from_slice(&q.to_le_bytes());
                                }
                                for &q in &nd.aabb_max_q {
                                    out.extend_from_slice(&q.to_le_bytes());
                                }
                            }
                            if cfg.store_leaf_lowrank_cov {
                                let (rank, sigma_res_sq, factors) = compute_leaf_lowrank_cov(
                                    &built.normalized_records,
                                    &nd.indices,
                                    dims,
                                );
                                out.push(rank);
                                push_scalar(&mut out, sigma_res_sq, cfg.precision);
                                for &fv in &factors {
                                    push_scalar(&mut out, fv, cfg.precision);
                                }
                            }

                            // Residual block.
                            out.extend_from_slice(&(plan.residual_byte_len as u32).to_le_bytes());
                            let res_start_len = out.len();
                            match plan.codec {
                                RESIDUAL_CODEC_NONE => {}
                                RESIDUAL_CODEC_SORTABLE_BITPACK => {
                                    out.extend_from_slice(&plan.bit_widths);
                                    let packed_bytes = plan.residual_byte_len - dims;
                                    let mut packed = Vec::with_capacity(packed_bytes);
                                    let mut bit_pos = 0usize;
                                    for &idx in &nd.indices {
                                        let row = &built.normalized_records
                                            [idx * dims..(idx + 1) * dims];
                                        for (j, &rv) in row.iter().enumerate() {
                                            let bw = plan.bit_widths[j];
                                            if bw == 0 {
                                                continue;
                                            }
                                            let zz: u64 = if is_f64 {
                                                let mu_s = f64_to_sortable_u64(nd.centroid_exact[j]);
                                                let x_s = f64_to_sortable_u64(rv);
                                                let delta = x_s.wrapping_sub(mu_s) as i64;
                                                zigzag_encode_u64(delta)
                                            } else {
                                                let mu_s = f32_to_sortable_u32(
                                                    nd.centroid_exact[j] as f32,
                                                );
                                                let x_s = f32_to_sortable_u32(rv as f32);
                                                let delta = x_s.wrapping_sub(mu_s) as i32;
                                                zigzag_encode_u32(delta) as u64
                                            };
                                            write_bits_lsb(&mut packed, &mut bit_pos, zz, bw);
                                        }
                                    }
                                    packed.resize(packed_bytes, 0);
                                    out.extend_from_slice(&packed);
                                }
                                RESIDUAL_CODEC_CENTROID_XOR => {
                                    out.extend_from_slice(&plan.bit_widths);
                                    let packed_bytes = plan.residual_byte_len - dims;
                                    let mut packed = Vec::with_capacity(packed_bytes);
                                    let mut bit_pos = 0usize;
                                    for &idx in &nd.indices {
                                        let row = &built.normalized_records
                                            [idx * dims..(idx + 1) * dims];
                                        for (j, &rv) in row.iter().enumerate() {
                                            let bw = plan.bit_widths[j];
                                            if bw == 0 {
                                                continue;
                                            }
                                            let xor_v: u64 = if is_f64 {
                                                rv.to_bits() ^ nd.centroid_exact[j].to_bits()
                                            } else {
                                                ((rv as f32).to_bits()
                                                    ^ (nd.centroid_exact[j] as f32).to_bits())
                                                    as u64
                                            };
                                            write_bits_lsb(&mut packed, &mut bit_pos, xor_v, bw);
                                        }
                                    }
                                    packed.resize(packed_bytes, 0);
                                    out.extend_from_slice(&packed);
                                }
                                RESIDUAL_CODEC_RAW_COLUMNAR => {
                                    for &idx in &nd.indices {
                                        let row = &built.normalized_records
                                            [idx * dims..(idx + 1) * dims];
                                        for &v in row {
                                            push_scalar(&mut out, v, cfg.precision);
                                        }
                                    }
                                }
                                RESIDUAL_CODEC_ADAPTIVE_COL => {
                                    let push_bits = |dst: &mut Vec<u8>, bits: u64| {
                                        if is_f64 {
                                            dst.extend_from_slice(&bits.to_le_bytes());
                                        } else {
                                            dst.extend_from_slice(&(bits as u32).to_le_bytes());
                                        }
                                    };
                                    for cp in &plan.col_plans {
                                        out.push(cp.mode_tag());
                                        match cp {
                                            ColResidualPlan::Const | ColResidualPlan::Raw => {}
                                            ColResidualPlan::Dict {
                                                dict_len,
                                                values_bits,
                                                ..
                                            } => {
                                                out.push(*dict_len);
                                                for &vb in
                                                    values_bits.iter().take(*dict_len as usize)
                                                {
                                                    push_bits(&mut out, vb);
                                                }
                                            }
                                            ColResidualPlan::SortableBitPack {
                                                bw,
                                                tz,
                                                min_bits,
                                            } => {
                                                out.push(*bw);
                                                out.push(*tz);
                                                push_bits(&mut out, *min_bits);
                                            }
                                            ColResidualPlan::CentroidXor {
                                                bw,
                                                tz,
                                                anchor_bits,
                                            } => {
                                                out.push(*bw);
                                                out.push(*tz);
                                                push_bits(&mut out, *anchor_bits);
                                            }
                                        }
                                    }
                                    let packed_bytes =
                                        plan.residual_byte_len - plan.adaptive_desc_bytes;
                                    let mut packed = Vec::with_capacity(packed_bytes);
                                    let mut bit_pos = 0usize;
                                    let max_bw = (p_bytes * 8) as u8;
                                    for &idx in &nd.indices {
                                        let row = &built.normalized_records
                                            [idx * dims..(idx + 1) * dims];
                                        for (&rv, cp) in row.iter().zip(plan.col_plans.iter()) {
                                            match cp {
                                                ColResidualPlan::Const => {}
                                                ColResidualPlan::Dict {
                                                    dict_len,
                                                    bw,
                                                    values_bits,
                                                } => {
                                                    if *bw == 0 {
                                                        continue;
                                                    }
                                                    let xb: u64 = if is_f64 {
                                                        rv.to_bits()
                                                    } else {
                                                        (rv as f32).to_bits() as u64
                                                    };
                                                    let pos = values_bits[..(*dict_len as usize)]
                                                        .binary_search(&xb)
                                                        .map_err(|_| VuxError::CorruptStream)?;
                                                    write_bits_lsb(
                                                        &mut packed,
                                                        &mut bit_pos,
                                                        pos as u64,
                                                        *bw,
                                                    );
                                                }
                                                ColResidualPlan::SortableBitPack {
                                                    bw,
                                                    tz,
                                                    min_bits,
                                                } => {
                                                    if *bw == 0 {
                                                        continue;
                                                    }
                                                    let shifted: u64 = if is_f64 {
                                                        let min_s = f64_to_sortable_u64(
                                                            f64::from_bits(*min_bits),
                                                        );
                                                        let x_s = f64_to_sortable_u64(rv);
                                                        (x_s - min_s) >> (*tz as u32)
                                                    } else {
                                                        let min_s = f32_to_sortable_u32(
                                                            f32::from_bits(*min_bits as u32),
                                                        );
                                                        let x_s = f32_to_sortable_u32(rv as f32);
                                                        ((x_s - min_s) >> (*tz as u32)) as u64
                                                    };
                                                    write_bits_lsb(
                                                        &mut packed,
                                                        &mut bit_pos,
                                                        shifted,
                                                        *bw,
                                                    );
                                                }
                                                ColResidualPlan::CentroidXor {
                                                    bw,
                                                    tz,
                                                    anchor_bits,
                                                } => {
                                                    if *bw == 0 {
                                                        continue;
                                                    }
                                                    let shifted: u64 = if is_f64 {
                                                        (rv.to_bits() ^ *anchor_bits) >> (*tz as u32)
                                                    } else {
                                                        (((rv as f32).to_bits()
                                                            ^ (*anchor_bits as u32))
                                                            >> (*tz as u32))
                                                            as u64
                                                    };
                                                    write_bits_lsb(
                                                        &mut packed,
                                                        &mut bit_pos,
                                                        shifted,
                                                        *bw,
                                                    );
                                                }
                                                ColResidualPlan::Raw => {
                                                    let raw_bits: u64 = if is_f64 {
                                                        rv.to_bits()
                                                    } else {
                                                        (rv as f32).to_bits() as u64
                                                    };
                                                    write_bits_lsb(
                                                        &mut packed,
                                                        &mut bit_pos,
                                                        raw_bits,
                                                        max_bw,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                    packed.resize(packed_bytes, 0);
                                    out.extend_from_slice(&packed);
                                }
                                _ => return Err(VuxError::CorruptStream),
                            }
                            debug_assert_eq!(out.len() - res_start_len, plan.residual_byte_len);

                            if cfg.store_row_ids {
                                out.push(row_id_bw);
                                let id_bytes = (((nd.indices.len() as u64) * (row_id_bw as u64))
                                    .div_ceil(8)) as usize;
                                out.extend_from_slice(&(id_bytes as u32).to_le_bytes());
                                let mut id_buf = Vec::with_capacity(id_bytes);
                                let mut bit_pos = 0usize;
                                for &idx in &nd.indices {
                                    write_bits_lsb(&mut id_buf, &mut bit_pos, idx as u64, row_id_bw);
                                }
                                id_buf.resize(id_bytes, 0);
                                out.extend_from_slice(&id_buf);
                            }
                        }
                    }
                }
            }
        }
    }

    let footer_offset = out.len() as u64;
    let tree_byte_len = footer_offset - tree_offset;

    // Populate Section 0 fixed 64-byte header + header CRC32.
    out[0..6].copy_from_slice(&VUXB_MAGIC_VERSION);
    out[6..8].copy_from_slice(&flags.to_le_bytes());
    out[8..12].copy_from_slice(&(dims as u32).to_le_bytes());
    out[12..20].copy_from_slice(&(record_count as u64).to_le_bytes());
    out[20..24].copy_from_slice(&node_count.to_le_bytes());
    out[24..28].copy_from_slice(&leaf_count.to_le_bytes());
    out[28..30].copy_from_slice(&max_depth.to_le_bytes());
    out[30] = built.normal_q_bits; // 16 (i16 Q1.15) lossless, 8 (i8 Q1.7) lossy
    out[31] = 16; // scalar_q_bits = u16
    out[32..36].copy_from_slice(&(VUXB_HEADER_BYTES as u32).to_le_bytes());
    out[36..44].copy_from_slice(&tree_offset.to_le_bytes());
    out[44..52].copy_from_slice(&tree_byte_len.to_le_bytes());
    out[52..60].copy_from_slice(&footer_offset.to_le_bytes());
    let header_crc = crc32_ieee(&out[0..60]);
    out[60..64].copy_from_slice(&header_crc.to_le_bytes());

    // Section 3: Integrity Footer (CRC32 + optional SHA-256).
    let payload_crc = crc32_ieee(&out[0..footer_offset as usize]);
    out.extend_from_slice(&payload_crc.to_le_bytes());
    if cfg.store_sha256_footer {
        let digest = sha256(&out[0..(footer_offset as usize) + 4]);
        out.extend_from_slice(&digest);
    }

    Ok((out, leaf_groups, internal_groups))
}

#[cfg(feature = "alloc")]
fn compute_leaf_lowrank_cov(
    records: &[f64],
    indices: &[usize],
    dims: usize,
) -> (u8, f64, Vec<f64>) {
    let m = indices.len();
    if m <= 1 || dims == 0 {
        return (0, 0.0, Vec::new());
    }
    let inv_m = 1.0 / (m as f64);
    let mut mean = vec![0.0f64; dims];
    for &idx in indices {
        let row = &records[idx * dims..(idx + 1) * dims];
        for j in 0..dims {
            mean[j] += row[j] * inv_m;
        }
    }

    let mut max_abs = 0.0f64;
    for &idx in indices {
        let row = &records[idx * dims..(idx + 1) * dims];
        for j in 0..dims {
            let d = abs_f64(row[j] - mean[j]);
            if d > max_abs {
                max_abs = d;
            }
        }
    }
    if max_abs == 0.0 || !max_abs.is_finite() {
        return (0, 0.0, Vec::new());
    }

    let exp = f64_power2_exp_vuxb(max_abs);
    let inv_s = scalbn_f64(1.0, -exp);
    let r_max = 3usize.min(dims).min(m - 1);

    if dims <= 48 {
        let mut cov = vec![0.0f64; dims * dims];
        let mut z = vec![0.0f64; dims];
        for &idx in indices {
            let row = &records[idx * dims..(idx + 1) * dims];
            for j in 0..dims {
                z[j] = (row[j] - mean[j]) * inv_s;
            }
            for i in 0..dims {
                let zi = z[i];
                for j in i..dims {
                    cov[i * dims + j] += zi * z[j];
                }
            }
        }
        let mut trace_scaled = 0.0f64;
        for i in 0..dims {
            for j in i..dims {
                let v = cov[i * dims + j] * inv_m;
                cov[i * dims + j] = v;
                cov[j * dims + i] = v;
            }
            trace_scaled += cov[i * dims + i];
        }
        let (evals_scaled, evecs) = jacobi_sym_vuxb(cov, dims);
        let mut factors = Vec::new();
        let mut rank = 0u8;
        let mut used_trace = 0.0f64;
        for k in 0..r_max {
            let lam = evals_scaled[k];
            if lam <= 1.0e-18 * trace_scaled || !lam.is_finite() {
                break;
            }
            let sigma = scalbn_f64(sqrt_f64(lam), exp);
            if !sigma.is_finite() {
                break;
            }
            used_trace += lam;
            rank += 1;
            for r in 0..dims {
                factors.push(sigma * evecs[r * dims + k]);
            }
        }
        let rem = (trace_scaled - used_trace).max(0.0);
        let sigma_res_sq = if dims > (rank as usize) {
            scalbn_f64(rem / ((dims - rank as usize) as f64), 2 * exp)
        } else {
            0.0
        };
        let sigma_res_sq = if sigma_res_sq.is_finite() { sigma_res_sq } else { 0.0 };
        (rank, sigma_res_sq, factors)
    } else {
        let mut trace_scaled = 0.0f64;
        let mut axis_var = vec![0.0f64; dims];
        for &idx in indices {
            let row = &records[idx * dims..(idx + 1) * dims];
            for j in 0..dims {
                let z = (row[j] - mean[j]) * inv_s;
                let zz = z * z;
                axis_var[j] += zz;
                trace_scaled += zz;
            }
        }
        trace_scaled *= inv_m;

        let mut basis_vecs: Vec<Vec<f64>> = Vec::with_capacity(r_max);
        let mut factors = Vec::new();
        let mut used_trace = 0.0f64;

        for k in 0..r_max {
            let mut seed_ax = 0usize;
            let mut best_v = -1.0f64;
            for (j, &av) in axis_var.iter().enumerate() {
                if av > best_v {
                    best_v = av;
                    seed_ax = j;
                }
            }
            let mut w = vec![0.0f64; dims];
            for (j, wj) in w.iter_mut().enumerate() {
                *wj = if j == (seed_ax + k) % dims {
                    1.0
                } else {
                    1.0e-3 / ((j + k + 1) as f64)
                };
            }
            for prev in &basis_vecs {
                let mut dot = 0.0;
                for (wj, &pj) in w.iter().zip(prev.iter()) {
                    dot += wj * pj;
                }
                for (wj, &pj) in w.iter_mut().zip(prev.iter()) {
                    *wj -= dot * pj;
                }
            }
            let mut wn = 0.0;
            for &v in &w {
                wn += v * v;
            }
            let wn = sqrt_f64(wn);
            if wn <= 1.0e-12 {
                break;
            }
            for v in &mut w {
                *v /= wn;
            }

            let mut next = vec![0.0f64; dims];
            for _ in 0..16 {
                next.fill(0.0);
                for &idx in indices {
                    let row = &records[idx * dims..(idx + 1) * dims];
                    let mut dot = 0.0;
                    for j in 0..dims {
                        dot += ((row[j] - mean[j]) * inv_s) * w[j];
                    }
                    for j in 0..dims {
                        next[j] += dot * ((row[j] - mean[j]) * inv_s);
                    }
                }
                for v in &mut next {
                    *v *= inv_m;
                }
                for prev in &basis_vecs {
                    let mut dot = 0.0;
                    for (nj, &pj) in next.iter().zip(prev.iter()) {
                        dot += nj * pj;
                    }
                    for (nj, &pj) in next.iter_mut().zip(prev.iter()) {
                        *nj -= dot * pj;
                    }
                }
                let mut n2 = 0.0;
                for &v in &next {
                    n2 += v * v;
                }
                let nrm = sqrt_f64(n2);
                if nrm <= 1.0e-14 {
                    break;
                }
                for v in &mut next {
                    *v /= nrm;
                }
                w.copy_from_slice(&next);
            }

            let mut lam = 0.0f64;
            for &idx in indices {
                let row = &records[idx * dims..(idx + 1) * dims];
                let mut dot = 0.0;
                for j in 0..dims {
                    dot += ((row[j] - mean[j]) * inv_s) * w[j];
                }
                lam += dot * dot;
            }
            lam *= inv_m;
            if lam <= 1.0e-18 * trace_scaled || !lam.is_finite() {
                break;
            }
            let sigma = scalbn_f64(sqrt_f64(lam), exp);
            if !sigma.is_finite() {
                break;
            }
            used_trace += lam;
            for &wv in &w {
                factors.push(sigma * wv);
            }
            basis_vecs.push(w);
        }
        let rank = basis_vecs.len() as u8;
        let rem = (trace_scaled - used_trace).max(0.0);
        let sigma_res_sq = if dims > (rank as usize) {
            scalbn_f64(rem / ((dims - rank as usize) as f64), 2 * exp)
        } else {
            0.0
        };
        let sigma_res_sq = if sigma_res_sq.is_finite() { sigma_res_sq } else { 0.0 };
        (rank, sigma_res_sq, factors)
    }
}

#[cfg(feature = "alloc")]
fn jacobi_sym_vuxb(mut mat: Vec<f64>, n: usize) -> (Vec<f64>, Vec<f64>) {
    let mut v = vec![0.0; n * n];
    for i in 0..n {
        v[i * n + i] = 1.0;
    }
    let mut mat_scale = 0.0f64;
    for &x in &mat {
        let ax = abs_f64(x);
        if ax > mat_scale {
            mat_scale = ax;
        }
    }
    if mat_scale > 0.0 {
        for _sweep in 0..32 {
            let mut max_off = 0.0f64;
            for p in 0..n {
                for q in (p + 1)..n {
                    let apq = abs_f64(mat[p * n + q]);
                    if apq > max_off {
                        max_off = apq;
                    }
                }
            }
            if max_off <= 1.0e-15 * mat_scale {
                break;
            }
            for p in 0..n {
                for q in (p + 1)..n {
                    let apq = mat[p * n + q];
                    if abs_f64(apq) <= 1.0e-16 * max_off {
                        continue;
                    }
                    let app = mat[p * n + p];
                    let aqq = mat[q * n + q];
                    let tau = (aqq - app) / (2.0 * apq);
                    let t = copysign_f64(1.0 / (abs_f64(tau) + hypot_f64(1.0, tau)), tau);
                    let c = 1.0 / sqrt_f64(1.0 + t * t);
                    let s = t * c;
                    mat[p * n + p] = app - t * apq;
                    mat[q * n + q] = aqq + t * apq;
                    mat[p * n + q] = 0.0;
                    mat[q * n + p] = 0.0;
                    for k in 0..n {
                        if k != p && k != q {
                            let akp = mat[k * n + p];
                            let akq = mat[k * n + q];
                            let new_kp = c * akp - s * akq;
                            let new_kq = s * akp + c * akq;
                            mat[k * n + p] = new_kp;
                            mat[p * n + k] = new_kp;
                            mat[k * n + q] = new_kq;
                            mat[q * n + k] = new_kq;
                        }
                        let vkp = v[k * n + p];
                        let vkq = v[k * n + q];
                        v[k * n + p] = c * vkp - s * vkq;
                        v[k * n + q] = s * vkp + c * vkq;
                    }
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        mat[b * n + b]
            .total_cmp(&mat[a * n + a])
            .then_with(|| a.cmp(&b))
    });
    let mut evals = Vec::with_capacity(n);
    let mut evecs = vec![0.0; n * n];
    for (col_out, &col_src) in order.iter().enumerate() {
        evals.push(mat[col_src * n + col_src]);
        for row in 0..n {
            evecs[row * n + col_out] = v[row * n + col_src];
        }
    }
    (evals, evecs)
}
