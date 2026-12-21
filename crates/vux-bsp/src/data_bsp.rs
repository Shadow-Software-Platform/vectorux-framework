//! Tier 1 `N`-D Data BSP Engine + Exact Closed-Loop BFOS Optimal Pruning
//! (`#[cfg(all(feature = "alloc", feature = "f64"))]`).
//!
//! Implements:
//! - Scale-invariant power-of-2 Welford mean/variance/stddev (overflow/underflow-safe at `1e±150`).
//! - All 4 hyperplane split families (`AxisAligned`, `SparseKAxis`, `ObliquePca`, `HybridBfos`)
//!   with matrix-free scale-safe deterministic PCA power iteration.
//! - Closed-loop quantized hyperplane partitioning with unit-sphere clamping and empty-leaf guards
//!   (100% identical hyperplane evaluation to `VuxbView::query_point`).
//! - Exact `O(|T_0|)` post-order BFOS Lagrangian Dynamic Programming pruning using strictly the
//!   direct cost test `J_leaf <= J_split` (never dividing by `Delta R`, immune to negative `Delta R`).
//! - Binary-search `target_rmse` lossy bounded-RMSE mode and hard pre-pruning `max_linf_tol` cap.
//! - Optimal per-leaf 0-ULP residual codec selector (`LEAF_ZERO_VARIANCE`, `SortableIntBitPack`,
//!   `CentroidXorBitPack`, `RawColumnar`) + Shannon-floor `0x04 IncompressibleRawFallbackLeaf`.

use alloc::vec;
use alloc::vec::Vec;

use vux_math::det_f64::{
    abs_f64, ceil_f64, floor_f64, require_finite, round_ties_even_f64, scalbn_f64, sqrt_f64,
};
use vux_math::{VuxDiagnostic, VuxError, VuxWarningCode};

use crate::vuxb::{
    COL_CODEC_CENTROID_XOR, COL_CODEC_CONST, COL_CODEC_DICT, COL_CODEC_RAW,
    COL_CODEC_SORTABLE_BITPACK, DataBspConfig, DataPrecision, MAX_COL_DICT_LEN,
    MAX_DATA_BSP_DEPTH, RESIDUAL_CODEC_ADAPTIVE_COL, RESIDUAL_CODEC_CENTROID_XOR,
    RESIDUAL_CODEC_NONE, RESIDUAL_CODEC_RAW_COLUMNAR, RESIDUAL_CODEC_SORTABLE_BITPACK,
    SplitStrategy, dequantize_scalar_u16, dequantize_unit_normal, dict_index_bit_width,
    f32_to_sortable_u32, f64_to_sortable_u64, lerp_in_interval, norm_in_unit_interval,
    quantize_aabb_max_u16, quantize_aabb_min_u16, quantize_scalar_u16, quantize_stddev_u16,
    sortable_u32_to_f32, sortable_u64_to_f64, zigzag_encode_u32, zigzag_encode_u64,
};

/// Scale-invariant Welford column summary statistics (overflow/underflow-safe across `1e±150`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WelfordColumnStats {
    pub count: usize,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub variance: f64,
    pub stddev: f64,
}

#[inline]
pub(crate) fn f64_power2_exp(pos_finite: f64) -> i32 {
    let bits = pos_finite.to_bits();
    let biased = ((bits >> 52) & 0x7FF) as i32;
    if biased == 0 { -1022 } else { biased - 1023 }
}

/// Computes overflow/underflow-safe scale-invariant Welford statistics over `values`.
///
/// Uses exact power-of-2 prescaling (`scalbn_f64`, zero rounding drift on normal binary64 values)
/// so inputs at `1e+150` or `1e-150` produce exact finite mean, variance, and stddev.
pub fn welford_column_stats(values: &[f64]) -> Result<WelfordColumnStats, VuxError> {
    if values.is_empty() {
        return Ok(WelfordColumnStats {
            count: 0,
            min: 0.0,
            max: 0.0,
            mean: 0.0,
            variance: 0.0,
            stddev: 0.0,
        });
    }

    let first = values[0];
    require_finite(first)?;
    let mut mn = first;
    let mut mx = first;
    let mut max_abs = abs_f64(first);
    let mut all_identical_bits = true;
    let first_bits = first.to_bits();

    for &v in &values[1..] {
        require_finite(v)?;
        if v < mn {
            mn = v;
        }
        if v > mx {
            mx = v;
        }
        let a = abs_f64(v);
        if a > max_abs {
            max_abs = a;
        }
        if v.to_bits() != first_bits {
            all_identical_bits = false;
        }
    }

    if all_identical_bits || max_abs == 0.0 {
        return Ok(WelfordColumnStats {
            count: values.len(),
            min: mn,
            max: mx,
            mean: first,
            variance: 0.0,
            stddev: 0.0,
        });
    }

    // Anchor-shifted power-of-2 Welford (eliminates catastrophic cancellation on huge mean offsets
    // like mean=1e160, std=1e148 AND prevents overflow at [-1e308, +1e308]!).
    let pre_shift: i32 = if max_abs > 1.0e300 { 1 } else { 0 };
    let anchor = if pre_shift == 0 {
        first
    } else {
        scalbn_f64(first, -pre_shift)
    };
    let mut max_dz = 0.0f64;
    for &v in &values[1..] {
        let vp = if pre_shift == 0 {
            v
        } else {
            scalbn_f64(v, -pre_shift)
        };
        let a = abs_f64(vp - anchor);
        if a > max_dz {
            max_dz = a;
        }
    }
    if max_dz == 0.0 {
        return Ok(WelfordColumnStats {
            count: values.len(),
            min: mn,
            max: mx,
            mean: first,
            variance: 0.0,
            stddev: 0.0,
        });
    }

    let dz_exp = f64_power2_exp(max_dz);
    let inv_s = scalbn_f64(1.0, -dz_exp);
    let mut mean_y = 0.0;
    let mut m2_y = 0.0;

    for (i, &v) in values.iter().enumerate() {
        let vp = if pre_shift == 0 {
            v
        } else {
            scalbn_f64(v, -pre_shift)
        };
        let y = (vp - anchor) * inv_s;
        let k = (i + 1) as f64;
        let delta = y - mean_y;
        mean_y += delta / k;
        let delta2 = y - mean_y;
        m2_y += delta * delta2;
    }

    let var_y = (m2_y / (values.len() as f64)).max(0.0);
    let total_exp = dz_exp + pre_shift;
    let mean_pre = anchor + scalbn_f64(mean_y, dz_exp);
    let mean = if pre_shift == 0 {
        mean_pre
    } else {
        scalbn_f64(mean_pre, pre_shift)
    };
    let stddev = scalbn_f64(sqrt_f64(var_y), total_exp);
    let variance = scalbn_f64(var_y, 2 * total_exp);

    Ok(WelfordColumnStats {
        count: values.len(),
        min: mn,
        max: mx,
        mean,
        variance,
        stddev,
    })
}

/// Global dataset normalization statistics stored in `VUXB` Section 1.
#[derive(Debug, Clone)]
pub struct DatasetGlobalStats {
    pub dims: usize,
    pub min: Vec<f64>,
    pub max: Vec<f64>,
    pub mean: Vec<f64>,
    pub scale: Vec<f64>,
    /// Power-of-2 exponent of the maximum coordinate span (used for overflow-free distortion scaling).
    pub dist_scale_exp: i32,
    /// Participation-ratio effective rank estimate `d_eff / N in (0, 1]`.
    pub eff_rank_ratio: f64,
}

/// Exact standalone BFOS tree node input for bottom-up optimal pruning (`VUX-SPEC-01` §6.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BfosNodeInput {
    /// Additive distortion `D(v)` if node `v` is collapsed into a leaf.
    pub leaf_distortion: f64,
    /// Exact total bit-rate `1 + B_leaf(v)` if node `v` is collapsed into a leaf.
    pub leaf_rate_bits: f64,
    /// Exact internal split header bit-rate `1 + B_type + B(H_v) + B_int_meta(v)`.
    pub internal_rate_bits: f64,
    /// Left child index (`None` iff `v` is already a leaf in `T_0`).
    pub left: Option<usize>,
    /// Right child index (`None` iff `v` is already a leaf in `T_0`).
    pub right: Option<usize>,
    /// Hard pre-pruning guard: if `true`, node `v` MUST NOT be collapsed into a leaf (e.g. `max_linf_tol`).
    pub forbid_prune: bool,
}

/// Output of exact `O(|T_0|)` BFOS post-order DP pruning.
#[derive(Debug, Clone, PartialEq)]
pub struct BfosPruneResult {
    /// `keep_split[v] == true` iff internal node `v` remains split in `T*`.
    pub keep_split: Vec<bool>,
    /// Optimal Lagrangian objective `J*(T*) = D(T*) + lambda * R(T*)`.
    pub total_cost: f64,
    /// Optimal total distortion `D(T*)`.
    pub total_distortion: f64,
    /// Optimal total bit-rate `R(T*)`.
    pub total_rate_bits: f64,
    /// Pruned leaf count `K = |L(T*)|`.
    pub leaf_count: usize,
}

/// Exact `O(|T_0|)` bottom-up BFOS Dynamic Programming pruner (Theorem 4.1).
///
/// Uses strictly the direct cost test `J_leaf(v) <= J_split(v)` — NEVER divides by `Delta R(v)`,
/// making it 100% immune to negative or zero `Delta R` (such as local lossless residual coding).
pub fn bfos_prune_dp(
    nodes: &[BfosNodeInput],
    root: usize,
    lambda: f64,
) -> Result<BfosPruneResult, VuxError> {
    require_finite(lambda)?;
    if lambda < 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    if nodes.is_empty() || root >= nodes.len() {
        return Err(VuxError::InvalidDimension);
    }

    let n = nodes.len();
    // Explicit 3-color iterative post-order DFS (immune to stack overflow, cycles, DAG sharing,
    // NaN/Inf costs, and invalid one-child internal nodes!).
    // state: 0 = unvisited, 1 = on active stack (gray), 2 = finished (black).
    let mut state = vec![0u8; n];
    let mut post_order = Vec::with_capacity(n);
    let mut stack = Vec::with_capacity(64);
    stack.push((root, false));
    while let Some((u, expanded)) = stack.pop() {
        if u >= n {
            return Err(VuxError::CorruptStream);
        }
        if expanded {
            state[u] = 2;
            post_order.push(u);
        } else {
            match state[u] {
                1 => return Err(VuxError::CyclicReference),
                2 => return Err(VuxError::CorruptStream),
                _ => {}
            }
            let nd = nodes[u];
            require_finite(nd.leaf_distortion)?;
            require_finite(nd.leaf_rate_bits)?;
            require_finite(nd.internal_rate_bits)?;
            if nd.leaf_distortion < 0.0
                || nd.leaf_rate_bits < 0.0
                || nd.internal_rate_bits < 0.0
            {
                return Err(VuxError::InvalidDimension);
            }
            match (nd.left, nd.right) {
                (Some(l), Some(r)) => {
                    if l >= n || r >= n || l == r {
                        return Err(VuxError::CorruptStream);
                    }
                    state[u] = 1;
                    stack.push((u, true));
                    stack.push((r, false));
                    stack.push((l, false));
                }
                (None, None) => {
                    state[u] = 2;
                    post_order.push(u);
                }
                (Some(_), None) | (None, Some(_)) => {
                    return Err(VuxError::InvalidDimension);
                }
            }
        }
    }

    let mut opt_j = vec![0.0; n];
    let mut opt_d = vec![0.0; n];
    let mut opt_r = vec![0.0; n];
    let mut opt_leaves = vec![1usize; n];
    let mut keep_split = vec![false; n];

    for &u in &post_order {
        let nd = nodes[u];
        let j_leaf = nd.leaf_distortion + lambda * nd.leaf_rate_bits;
        require_finite(j_leaf)?;

        match (nd.left, nd.right) {
            (Some(l), Some(r)) => {
                let r_split = nd.internal_rate_bits + opt_r[l] + opt_r[r];
                let d_split = opt_d[l] + opt_d[r];
                let j_split = lambda * nd.internal_rate_bits + opt_j[l] + opt_j[r];
                require_finite(r_split)?;
                require_finite(d_split)?;
                require_finite(j_split)?;

                // Theorem 4.1 direct cost test: prune iff J_leaf <= J_split (and not forbidden by L_inf).
                if !nd.forbid_prune && j_leaf <= j_split {
                    keep_split[u] = false;
                    opt_j[u] = j_leaf;
                    opt_d[u] = nd.leaf_distortion;
                    opt_r[u] = nd.leaf_rate_bits;
                    opt_leaves[u] = 1;
                } else {
                    keep_split[u] = true;
                    opt_j[u] = j_split;
                    opt_d[u] = d_split;
                    opt_r[u] = r_split;
                    opt_leaves[u] = opt_leaves[l] + opt_leaves[r];
                }
            }
            (None, None) => {
                keep_split[u] = false;
                opt_j[u] = j_leaf;
                opt_d[u] = nd.leaf_distortion;
                opt_r[u] = nd.leaf_rate_bits;
                opt_leaves[u] = 1;
            }
            _ => return Err(VuxError::InvalidDimension),
        }
    }

    Ok(BfosPruneResult {
        keep_split,
        total_cost: opt_j[root],
        total_distortion: opt_d[root],
        total_rate_bits: opt_r[root],
        leaf_count: opt_leaves[root],
    })
}

/// Quantized internal hyperplane representation ready for VUXB v1.0 wire serialization.
#[derive(Debug, Clone)]
pub(crate) enum QuantizedHyperplane {
    AxisAligned {
        axis_idx: u32,
        threshold: f64,
    },
    SparseK {
        axes: Vec<u32>,
        q_components: Vec<i16>,
        last_sign: u8,
        threshold: f64,
    },
    ObliquePca {
        q_components: Vec<i16>,
        last_sign: u8,
        threshold: f64,
    },
}

impl QuantizedHyperplane {
    pub(crate) fn payload_bytes(&self, p_bytes: usize, q16: bool) -> usize {
        let comp_bytes = if q16 { 2usize } else { 1usize };
        match self {
            Self::AxisAligned { .. } => 4 + p_bytes,
            Self::SparseK {
                axes, q_components, ..
            } => 2 + axes.len() * 4 + q_components.len() * comp_bytes + 1 + p_bytes,
            Self::ObliquePca { q_components, .. } => q_components.len() * comp_bytes + 1 + p_bytes,
        }
    }
}

/// Per-column 0-ULP adaptive codec plan inside `LEAF_CODEC_ADAPTIVE_COL` (`codec = 4`).
#[derive(Debug, Clone)]
pub(crate) enum ColResidualPlan {
    /// `COL_CODEC_CONST (0)`: every row equals `centroid_exact[j]` bit-for-bit (`0 bits/row`).
    Const,
    /// `COL_CODEC_DICT (1)`: `1 <= dict_len <= 16` unique exact bit patterns (sorted ascending).
    Dict {
        dict_len: u8,
        bw: u8,
        values_bits: [u64; MAX_COL_DICT_LEN],
    },
    /// `COL_CODEC_SORTABLE_BITPACK (2)`: min-anchored order-preserving delta with trailing-zero shift.
    SortableBitPack { bw: u8, tz: u8, min_bits: u64 },
    /// `COL_CODEC_CENTROID_XOR (3)`: anchor-XOR with trailing-zero shift.
    CentroidXor { bw: u8, tz: u8, anchor_bits: u64 },
    /// `COL_CODEC_RAW (4)`: raw `P`-byte IEEE-754 values (`8 * P` bits/row).
    Raw,
}

impl ColResidualPlan {
    #[inline]
    pub(crate) fn desc_bytes(&self, p_bytes: usize) -> usize {
        match self {
            Self::Const | Self::Raw => 1,
            Self::Dict { dict_len, .. } => 2 + (*dict_len as usize) * p_bytes,
            Self::SortableBitPack { .. } | Self::CentroidXor { .. } => 3 + p_bytes,
        }
    }

    #[inline]
    pub(crate) fn bw(&self, p_bytes: usize) -> u8 {
        match self {
            Self::Const => 0,
            Self::Dict { bw, .. }
            | Self::SortableBitPack { bw, .. }
            | Self::CentroidXor { bw, .. } => *bw,
            Self::Raw => (p_bytes * 8) as u8,
        }
    }

    #[inline]
    pub(crate) fn mode_tag(&self) -> u8 {
        match self {
            Self::Const => COL_CODEC_CONST,
            Self::Dict { .. } => COL_CODEC_DICT,
            Self::SortableBitPack { .. } => COL_CODEC_SORTABLE_BITPACK,
            Self::CentroidXor { .. } => COL_CODEC_CENTROID_XOR,
            Self::Raw => COL_CODEC_RAW,
        }
    }
}

/// Optimal per-leaf 0-ULP residual plan selected strictly by smallest exact byte count.
#[derive(Debug, Clone)]
pub(crate) struct LeafResidualPlan {
    pub(crate) zero_variance: bool,
    pub(crate) codec: u8,
    pub(crate) bit_widths: Vec<u8>,
    pub(crate) col_plans: Vec<ColResidualPlan>,
    pub(crate) adaptive_desc_bytes: usize,
    pub(crate) residual_byte_len: usize,
}

/// Complete internal/leaf node in the unpruned/pruned Tier 1 Data BSP arena.
#[derive(Debug, Clone)]
pub(crate) struct DataBspNode {
    pub(crate) indices: Vec<usize>,
    pub(crate) centroid_exact: Vec<f64>,
    pub(crate) centroid_q: Vec<u16>,
    pub(crate) stddevs_q: Vec<u16>,
    pub(crate) aabb_min_q: Vec<u16>,
    pub(crate) aabb_max_q: Vec<u16>,
    pub(crate) leaf_distortion_scaled: f64,
    pub(crate) leaf_max_linf: f64,
    pub(crate) leaf_residual_plan: LeafResidualPlan,
    pub(crate) leaf_total_bytes: usize,
    pub(crate) split: Option<DataBspSplit>,
}

#[derive(Debug, Clone)]
pub(crate) struct DataBspSplit {
    pub(crate) hyperplane: QuantizedHyperplane,
    pub(crate) internal_header_bytes: usize,
    pub(crate) left: usize,
    pub(crate) right: usize,
}

/// Built & BFOS-pruned Tier 1 Data BSP ready for VUXB v1.0 wire serialization.
#[derive(Debug, Clone)]
pub(crate) struct BuiltDataBsp {
    pub(crate) global: DatasetGlobalStats,
    pub(crate) nodes: Vec<DataBspNode>,
    pub(crate) keep_split: Vec<bool>,
    pub(crate) root: Option<usize>,
    pub(crate) use_raw_fallback: bool,
    pub(crate) normal_q_bits: u8,
    pub(crate) normalized_records: Vec<f64>,
}

#[inline]
fn snap_precision(v: f64, precision: DataPrecision) -> Result<f64, VuxError> {
    require_finite(v)?;
    match precision {
        DataPrecision::F32 => {
            let f = v as f32;
            if !f.is_finite() {
                return Err(VuxError::NonFiniteInput);
            }
            Ok(f as f64)
        }
        DataPrecision::F64 => Ok(v),
    }
}

/// Computes exact `DatasetGlobalStats` in target precision, rejecting non-finite inputs.
pub(crate) fn compute_global_stats(
    flat_records: &[f64],
    record_count: usize,
    dims: usize,
    precision: DataPrecision,
) -> Result<(Vec<f64>, DatasetGlobalStats), VuxError> {
    if dims == 0 {
        return Err(VuxError::InvalidDimension);
    }
    let expected = record_count
        .checked_mul(dims)
        .ok_or(VuxError::InvalidDimension)?;
    if flat_records.len() != expected {
        return Err(VuxError::InvalidDimension);
    }

    if record_count == 0 {
        return Ok((
            Vec::new(),
            DatasetGlobalStats {
                dims,
                min: vec![0.0; dims],
                max: vec![0.0; dims],
                mean: vec![0.0; dims],
                scale: vec![0.0; dims],
                dist_scale_exp: 0,
                eff_rank_ratio: 1.0,
            },
        ));
    }

    let mut snapped = Vec::with_capacity(expected);
    for &v in flat_records {
        snapped.push(snap_precision(v, precision)?);
    }

    let mut min_v = vec![0.0; dims];
    let mut max_v = vec![0.0; dims];
    let mut mean_v = vec![0.0; dims];
    let mut scale_v = vec![0.0; dims];
    let mut col_buf = vec![0.0; record_count];
    let mut max_half_span = 0.0f64;

    for j in 0..dims {
        for r in 0..record_count {
            col_buf[r] = snapped[r * dims + j];
        }
        let st = welford_column_stats(&col_buf)?;
        min_v[j] = snap_precision(st.min, precision)?;
        max_v[j] = snap_precision(st.max, precision)?;
        if max_v[j] < min_v[j] {
            max_v[j] = min_v[j];
        }
        mean_v[j] = snap_precision(st.mean, precision)?;
        scale_v[j] = snap_precision(st.stddev, precision)?;
        let half_span = 0.5 * max_v[j] - 0.5 * min_v[j];
        if half_span > max_half_span && half_span.is_finite() {
            max_half_span = half_span;
        }
    }

    let dist_scale_exp = if max_half_span > 0.0 {
        (f64_power2_exp(max_half_span) + 1).clamp(-1000, 1000)
    } else {
        0
    };

    // Estimate effective intrinsic dimensionality ratio d_eff / N using top covariance structure
    // (scale-safe participation ratio over normalized variances + top PC concentration).
    let eff_rank_ratio = estimate_effective_rank_ratio(&snapped, record_count, dims, &mean_v, &scale_v);

    Ok((
        snapped,
        DatasetGlobalStats {
            dims,
            min: min_v,
            max: max_v,
            mean: mean_v,
            scale: scale_v,
            dist_scale_exp,
            eff_rank_ratio,
        },
    ))
}

fn estimate_effective_rank_ratio(
    records: &[f64],
    record_count: usize,
    dims: usize,
    mean: &[f64],
    scale: &[f64],
) -> f64 {
    if dims <= 1 || record_count <= 2 {
        return 1.0;
    }

    // 1) Axis-variance participation ratio (detects axis-aligned low-rank datasets like Class A3).
    let mut max_s = 0.0f64;
    for &s in scale {
        if s > max_s {
            max_s = s;
        }
    }
    if max_s <= 0.0 {
        return 0.0; // Constant tensor (Class B3)
    }
    let inv_s = 1.0 / max_s;
    let mut sum_v = 0.0;
    let mut sum_v2 = 0.0;
    for &s in scale {
        let v = (s * inv_s) * (s * inv_s);
        sum_v += v;
        sum_v2 += v * v;
    }
    let axis_eff_ratio = if sum_v2 > 0.0 {
        ((sum_v * sum_v) / sum_v2) / (dims as f64)
    } else {
        0.0
    };

    // 2) Correlation concentration via Frobenius norm of sample correlation matrix (subsampled <= 512 rows):
    //    For isotropic independent dimensions, tr(R^2) ~= N + N(N-1)/M_s => d_eff_corr ~= N.
    //    For a correlated low-d manifold rotated across all N axes (Class A1/A2), tr(R^2) >> N => d_eff_corr << N!
    let sample_n = record_count.min(512);
    let step = (record_count / sample_n).max(1);
    let mut active_dims = Vec::new();
    for (j, &s) in scale.iter().enumerate() {
        if s > 1.0e-12 * max_s {
            active_dims.push(j);
        }
    }
    let na = active_dims.len();
    if na <= 1 {
        return axis_eff_ratio;
    }

    let corr_eff_ratio = if na <= 64 {
        let mut corr = vec![0.0; na * na];
        let mut z = vec![0.0; na];
        let mut used = 0usize;
        let mut r = 0usize;
        while r < record_count && used < sample_n {
            let row = &records[r * dims..(r + 1) * dims];
            for (ii, &j) in active_dims.iter().enumerate() {
                let diff = row[j] - mean[j];
                z[ii] = if diff.is_finite() {
                    diff / scale[j]
                } else {
                    (0.5 * row[j] - 0.5 * mean[j]) / (0.5 * scale[j])
                };
            }
            for i in 0..na {
                let zi = z[i];
                for j in i..na {
                    corr[i * na + j] += zi * z[j];
                }
            }
            used += 1;
            r += step;
        }
        let inv_u = 1.0 / (used.max(1) as f64);
        let mut tr = 0.0;
        let mut tr2 = 0.0;
        for i in 0..na {
            let dii = corr[i * na + i] * inv_u;
            tr += dii;
            tr2 += dii * dii;
            for j in (i + 1)..na {
                let dij = corr[i * na + j] * inv_u;
                tr2 += 2.0 * dij * dij;
            }
        }
        // Finite-sample Marchenko-Pastur bias adjustment: subtract expected noise off-diag N(N-1)/used.
        let noise_bias = ((na * (na.saturating_sub(1))) as f64) * inv_u;
        let tr2_adj = (tr2 - noise_bias).max(tr);
        let d_eff_corr = (tr * tr) / tr2_adj;
        (d_eff_corr / (dims as f64)).clamp(0.0, 1.0)
    } else {
        axis_eff_ratio
    };

    axis_eff_ratio.min(corr_eff_ratio)
}

/// Evaluates all 5 leaf residual codecs (legacy `0..=3` + per-column `LEAF_CODEC_ADAPTIVE_COL = 4`)
/// and selects strictly the smallest exact byte representation (0-ULP bit-exact, `-0.0` preserved).
pub(crate) fn plan_leaf_residual(
    records: &[f64],
    indices: &[usize],
    dims: usize,
    centroid_exact: &[f64],
    precision: DataPrecision,
    lossless: bool,
) -> LeafResidualPlan {
    if !lossless {
        return LeafResidualPlan {
            zero_variance: false,
            codec: RESIDUAL_CODEC_NONE,
            bit_widths: Vec::new(),
            col_plans: Vec::new(),
            adaptive_desc_bytes: 0,
            residual_byte_len: 0,
        };
    }

    let m = indices.len();
    let p_bytes = match precision {
        DataPrecision::F32 => 4usize,
        DataPrecision::F64 => 8usize,
    };
    let max_bw = (p_bytes * 8) as u8;

    // Check bit-exact zero variance (`x.to_bits() == mu.to_bits()`, preserving `-0.0`!)
    // while computing legacy codecs AND per-column optimal adaptive codec plans in one pass.
    let mut all_zero_var = true;
    let mut bw_sortable = vec![0u8; dims];
    let mut bw_xor = vec![0u8; dims];
    let mut col_plans = Vec::with_capacity(dims);
    let mut adaptive_desc_bytes = 0usize;
    let mut sum_adaptive_bits: u64 = 0;

    let m_u64 = m as u64;

    match precision {
        DataPrecision::F32 => {
            for j in 0..dims {
                let mu_f = centroid_exact[j] as f32;
                let mu_bits = mu_f.to_bits();
                let mu_sort = f32_to_sortable_u32(mu_f);
                let first_bits = (records[indices[0] * dims + j] as f32).to_bits();
                let mut col_match_centroid = true;
                let mut or_zz = 0u32;
                let mut or_xor_mu = 0u32;
                let mut or_xor_first = 0u32;
                let mut or_xor_zero = 0u32;
                let mut min_sort = u32::MAX;
                let mut dict = [0u64; MAX_COL_DICT_LEN];
                let mut dict_len = 0usize;
                let mut dict_overflow = false;

                for &idx in indices {
                    let xf = records[idx * dims + j] as f32;
                    let xb = xf.to_bits();
                    if xb != mu_bits {
                        all_zero_var = false;
                        col_match_centroid = false;
                    }
                    let xs = f32_to_sortable_u32(xf);
                    if xs < min_sort {
                        min_sort = xs;
                    }
                    let delta = xs.wrapping_sub(mu_sort);
                    or_zz |= zigzag_encode_u32(delta as i32);
                    or_xor_mu |= xb ^ mu_bits;
                    or_xor_first |= xb ^ first_bits;
                    or_xor_zero |= xb;

                    if !dict_overflow {
                        let xb64 = xb as u64;
                        if !dict[..dict_len].contains(&xb64) {
                            if dict_len < MAX_COL_DICT_LEN {
                                dict[dict_len] = xb64;
                                dict_len += 1;
                            } else {
                                dict_overflow = true;
                            }
                        }
                    }
                }
                bw_sortable[j] = if or_zz == 0 {
                    0
                } else {
                    (32 - or_zz.leading_zeros()) as u8
                };
                bw_xor[j] = if or_xor_mu == 0 {
                    0
                } else {
                    (32 - or_xor_mu.leading_zeros()) as u8
                };

                // Select strictly smallest per-column codec among {0: Const, 1: Dict, 2: SortableMinTz, 3: AnchorXorTz, 4: Raw}.
                if col_match_centroid {
                    adaptive_desc_bytes += 1;
                    col_plans.push(ColResidualPlan::Const);
                    continue;
                }

                // Candidate 4: Raw
                let mut best_plan = ColResidualPlan::Raw;
                let mut best_bits = 8u64 + m_u64 * (max_bw as u64);

                // Candidate 1: Small Dictionary (`<= 16` unique exact bit patterns)
                if !dict_overflow && dict_len >= 1 {
                    dict[..dict_len].sort_unstable();
                    let dbw = dict_index_bit_width(dict_len);
                    let cost_bits = ((2 + dict_len * p_bytes) as u64) * 8 + m_u64 * (dbw as u64);
                    if cost_bits < best_bits {
                        best_bits = cost_bits;
                        best_plan = ColResidualPlan::Dict {
                            dict_len: dict_len as u8,
                            bw: dbw,
                            values_bits: dict,
                        };
                    }
                }

                // Candidate 2: Min-anchored SortableIntBitPack with trailing-zero shift `tz`
                let mut or_min_delta = 0u32;
                for &idx in indices {
                    let xf = records[idx * dims + j] as f32;
                    let xs = f32_to_sortable_u32(xf);
                    or_min_delta |= xs - min_sort;
                }
                let (sbw, stz) = if or_min_delta == 0 {
                    (0u8, 0u8)
                } else {
                    let tz = or_min_delta.trailing_zeros() as u8;
                    let bw = (32 - (or_min_delta >> tz).leading_zeros()) as u8;
                    (bw, tz)
                };
                let sort_col_bits = ((3 + p_bytes) as u64) * 8 + m_u64 * (sbw as u64);
                if sort_col_bits < best_bits {
                    best_bits = sort_col_bits;
                    best_plan = ColResidualPlan::SortableBitPack {
                        bw: sbw,
                        tz: stz,
                        min_bits: sortable_u32_to_f32(min_sort).to_bits() as u64,
                    };
                }

                // Candidate 3: Anchored XOR with trailing-zero shift `tz` (best of centroid / first / +0.0)
                let xor_cands = [
                    (mu_bits, or_xor_mu),
                    (first_bits, or_xor_first),
                    (0u32, or_xor_zero),
                ];
                let mut best_xor: Option<(u32, u8, u8)> = None;
                for &(anc, mask) in &xor_cands {
                    let (bw, tz) = if mask == 0 {
                        (0u8, 0u8)
                    } else {
                        let t = mask.trailing_zeros() as u8;
                        let b = (32 - (mask >> t).leading_zeros()) as u8;
                        (b, t)
                    };
                    if best_xor.is_none_or(|(_, bb, _)| bw < bb) {
                        best_xor = Some((anc, bw, tz));
                    }
                }
                if let Some((anc, xbw, xtz)) = best_xor {
                    let xor_col_bits = ((3 + p_bytes) as u64) * 8 + m_u64 * (xbw as u64);
                    if xor_col_bits < best_bits {
                        best_plan = ColResidualPlan::CentroidXor {
                            bw: xbw,
                            tz: xtz,
                            anchor_bits: anc as u64,
                        };
                    }
                }

                adaptive_desc_bytes += best_plan.desc_bytes(p_bytes);
                sum_adaptive_bits += best_plan.bw(p_bytes) as u64;
                col_plans.push(best_plan);
            }
        }
        DataPrecision::F64 => {
            for j in 0..dims {
                let mu_f = centroid_exact[j];
                let mu_bits = mu_f.to_bits();
                let mu_sort = f64_to_sortable_u64(mu_f);
                let first_bits = records[indices[0] * dims + j].to_bits();
                let mut col_match_centroid = true;
                let mut or_zz = 0u64;
                let mut or_xor_mu = 0u64;
                let mut or_xor_first = 0u64;
                let mut or_xor_zero = 0u64;
                let mut min_sort = u64::MAX;
                let mut dict = [0u64; MAX_COL_DICT_LEN];
                let mut dict_len = 0usize;
                let mut dict_overflow = false;

                for &idx in indices {
                    let xf = records[idx * dims + j];
                    let xb = xf.to_bits();
                    if xb != mu_bits {
                        all_zero_var = false;
                        col_match_centroid = false;
                    }
                    let xs = f64_to_sortable_u64(xf);
                    if xs < min_sort {
                        min_sort = xs;
                    }
                    let delta = xs.wrapping_sub(mu_sort);
                    or_zz |= zigzag_encode_u64(delta as i64);
                    or_xor_mu |= xb ^ mu_bits;
                    or_xor_first |= xb ^ first_bits;
                    or_xor_zero |= xb;

                    if !dict_overflow && !dict[..dict_len].contains(&xb) {
                        if dict_len < MAX_COL_DICT_LEN {
                            dict[dict_len] = xb;
                            dict_len += 1;
                        } else {
                            dict_overflow = true;
                        }
                    }
                }
                bw_sortable[j] = if or_zz == 0 {
                    0
                } else {
                    (64 - or_zz.leading_zeros()) as u8
                };
                bw_xor[j] = if or_xor_mu == 0 {
                    0
                } else {
                    (64 - or_xor_mu.leading_zeros()) as u8
                };

                if col_match_centroid {
                    adaptive_desc_bytes += 1;
                    col_plans.push(ColResidualPlan::Const);
                    continue;
                }

                let mut best_plan = ColResidualPlan::Raw;
                let mut best_bits = 8u64 + m_u64 * (max_bw as u64);

                if !dict_overflow && dict_len >= 1 {
                    dict[..dict_len].sort_unstable();
                    let dbw = dict_index_bit_width(dict_len);
                    let cost_bits = ((2 + dict_len * p_bytes) as u64) * 8 + m_u64 * (dbw as u64);
                    if cost_bits < best_bits {
                        best_bits = cost_bits;
                        best_plan = ColResidualPlan::Dict {
                            dict_len: dict_len as u8,
                            bw: dbw,
                            values_bits: dict,
                        };
                    }
                }

                let mut or_min_delta = 0u64;
                for &idx in indices {
                    let xf = records[idx * dims + j];
                    let xs = f64_to_sortable_u64(xf);
                    or_min_delta |= xs - min_sort;
                }
                let (sbw, stz) = if or_min_delta == 0 {
                    (0u8, 0u8)
                } else {
                    let tz = or_min_delta.trailing_zeros() as u8;
                    let bw = (64 - (or_min_delta >> tz).leading_zeros()) as u8;
                    (bw, tz)
                };
                let sort_col_bits = ((3 + p_bytes) as u64) * 8 + m_u64 * (sbw as u64);
                if sort_col_bits < best_bits {
                    best_bits = sort_col_bits;
                    best_plan = ColResidualPlan::SortableBitPack {
                        bw: sbw,
                        tz: stz,
                        min_bits: sortable_u64_to_f64(min_sort).to_bits(),
                    };
                }

                let xor_cands = [
                    (mu_bits, or_xor_mu),
                    (first_bits, or_xor_first),
                    (0u64, or_xor_zero),
                ];
                let mut best_xor: Option<(u64, u8, u8)> = None;
                for &(anc, mask) in &xor_cands {
                    let (bw, tz) = if mask == 0 {
                        (0u8, 0u8)
                    } else {
                        let t = mask.trailing_zeros() as u8;
                        let b = (64 - (mask >> t).leading_zeros()) as u8;
                        (b, t)
                    };
                    if best_xor.is_none_or(|(_, bb, _)| bw < bb) {
                        best_xor = Some((anc, bw, tz));
                    }
                }
                if let Some((anc, xbw, xtz)) = best_xor {
                    let xor_col_bits = ((3 + p_bytes) as u64) * 8 + m_u64 * (xbw as u64);
                    if xor_col_bits < best_bits {
                        best_plan = ColResidualPlan::CentroidXor {
                            bw: xbw,
                            tz: xtz,
                            anchor_bits: anc,
                        };
                    }
                }

                adaptive_desc_bytes += best_plan.desc_bytes(p_bytes);
                sum_adaptive_bits += best_plan.bw(p_bytes) as u64;
                col_plans.push(best_plan);
            }
        }
    }

    if all_zero_var {
        return LeafResidualPlan {
            zero_variance: true,
            codec: RESIDUAL_CODEC_NONE,
            bit_widths: Vec::new(),
            col_plans: Vec::new(),
            adaptive_desc_bytes: 0,
            residual_byte_len: 0,
        };
    }

    let sum_sort_bits: u64 = bw_sortable.iter().map(|&b| b as u64).sum();
    let sum_xor_bits: u64 = bw_xor.iter().map(|&b| b as u64).sum();
    let sort_bytes = dims + ((m_u64 * sum_sort_bits).div_ceil(8) as usize);
    let xor_bytes = dims + ((m_u64 * sum_xor_bits).div_ceil(8) as usize);
    let raw_bytes = m * dims * p_bytes;
    let adaptive_bytes = adaptive_desc_bytes + ((m_u64 * sum_adaptive_bits).div_ceil(8) as usize);

    let best_legacy = sort_bytes.min(xor_bytes).min(raw_bytes);
    if adaptive_bytes < best_legacy {
        LeafResidualPlan {
            zero_variance: false,
            codec: RESIDUAL_CODEC_ADAPTIVE_COL,
            bit_widths: Vec::new(),
            col_plans,
            adaptive_desc_bytes,
            residual_byte_len: adaptive_bytes,
        }
    } else if sort_bytes <= xor_bytes && sort_bytes <= raw_bytes {
        LeafResidualPlan {
            zero_variance: false,
            codec: RESIDUAL_CODEC_SORTABLE_BITPACK,
            bit_widths: bw_sortable,
            col_plans: Vec::new(),
            adaptive_desc_bytes: 0,
            residual_byte_len: sort_bytes,
        }
    } else if xor_bytes <= raw_bytes {
        LeafResidualPlan {
            zero_variance: false,
            codec: RESIDUAL_CODEC_CENTROID_XOR,
            bit_widths: bw_xor,
            col_plans: Vec::new(),
            adaptive_desc_bytes: 0,
            residual_byte_len: xor_bytes,
        }
    } else {
        LeafResidualPlan {
            zero_variance: false,
            codec: RESIDUAL_CODEC_RAW_COLUMNAR,
            bit_widths: Vec::new(),
            col_plans: Vec::new(),
            adaptive_desc_bytes: 0,
            residual_byte_len: raw_bytes,
        }
    }
}

/// Computes exact serialized leaf byte length matching `VUXB` v1.0 §4.4 byte-for-byte.
fn exact_leaf_byte_len(
    dims: usize,
    point_count: usize,
    p_bytes: usize,
    cfg: &DataBspConfig,
    residual_byte_len: usize,
    row_id_bit_width: u8,
) -> usize {
    // node_tag(1) + leaf_flags(1) + leaf_id(4) + point_count(4) = 10 B
    let mut bytes = 10usize;
    // centroid: exact [f32|f64; N] if lossless else [u16; N]
    bytes += if cfg.lossless { dims * p_bytes } else { dims * 2 };
    // optional leaf cov stddevs [u16; N]
    if cfg.store_leaf_cov {
        bytes += dims * 2;
    }
    // optional leaf AABB ([u16; N], [u16; N])
    if cfg.store_internal_aabb {
        bytes += dims * 4;
    }
    // residual_byte_len(4) + residual_payload
    bytes += 4 + residual_byte_len;
    // optional row IDs: bw(1) + byte_len(4) + packed
    if cfg.store_row_ids {
        let id_bytes = (((point_count as u64) * (row_id_bit_width as u64)).div_ceil(8)) as usize;
        bytes += 5 + id_bytes;
    }
    bytes
}

/// Computes exact serialized internal node header byte length matching `VUXB` v1.0 §4.4 byte-for-byte.
fn exact_internal_header_bytes(
    dims: usize,
    p_bytes: usize,
    cfg: &DataBspConfig,
    hyperplane: &QuantizedHyperplane,
    q16: bool,
) -> usize {
    // node_tag(1) + right_skip_bytes(8) + subtree_point_count(4) = 13 B
    let mut bytes = 13usize + hyperplane.payload_bytes(p_bytes, q16);
    if cfg.store_internal_aabb {
        bytes += dims * 4;
    }
    if cfg.store_internal_centroid {
        bytes += dims * 2;
    }
    bytes
}

/// Summarizes a subset of records into a `DataBspNode` (leaf stats, exact/quantized centroids,
/// conservative floor/ceil AABB, scaled L2^2 distortion, L_inf error, and optimal residual plan).
fn summarize_node(
    records: &[f64],
    indices: Vec<usize>,
    global: &DatasetGlobalStats,
    col_inv_s: &[f64],
    is_mixed_scale: bool,
    cfg: &DataBspConfig,
    row_id_bit_width: u8,
) -> DataBspNode {
    let dims = global.dims;
    let m = indices.len();
    let p_bytes = match cfg.precision {
        DataPrecision::F32 => 4usize,
        DataPrecision::F64 => 8usize,
    };

    let mut centroid_exact = vec![0.0; dims];
    let mut centroid_q = vec![0u16; dims];
    let mut stddevs_q = vec![0u16; dims];
    let mut aabb_min_q = vec![0u16; dims];
    let mut aabb_max_q = vec![0u16; dims];
    let mut col_vals = vec![0.0; m];

    for j in 0..dims {
        for (k, &idx) in indices.iter().enumerate() {
            col_vals[k] = records[idx * dims + j];
        }
        // Always succeeds because `records` were pre-validated finite.
        let st = welford_column_stats(&col_vals).unwrap_or(WelfordColumnStats {
            count: m,
            min: 0.0,
            max: 0.0,
            mean: 0.0,
            variance: 0.0,
            stddev: 0.0,
        });

        let c_snap = snap_precision(st.mean, cfg.precision).unwrap_or(st.mean);
        centroid_exact[j] = c_snap;
        centroid_q[j] = quantize_scalar_u16(c_snap, global.min[j], global.max[j]);
        stddevs_q[j] = quantize_stddev_u16(st.stddev, global.min[j], global.max[j]);

        let min_q = quantize_aabb_min_u16(st.min, global.min[j], global.max[j]);
        let max_q = quantize_aabb_max_u16(st.max, global.min[j], global.max[j]).max(min_q);
        aabb_min_q[j] = min_q;
        aabb_max_q[j] = max_q;
    }

    // Closed-loop quantized centroid reconstruction for distortion & L_inf calculation.
    let mut recon_mu = vec![0.0; dims];
    for j in 0..dims {
        recon_mu[j] = if cfg.lossless {
            centroid_exact[j]
        } else {
            dequantize_scalar_u16(centroid_q[j], global.min[j], global.max[j])
        };
    }

    // Overflow/underflow-safe scaled (or per-column standardized on mixed-scale lossy datasets)
    // L2^2 distortion D_scaled(v) = sum ||(x - mu_hat) * col_inv_s||^2.
    let mut dist_scaled = 0.0f64;
    let mut max_linf = 0.0f64;
    for &idx in &indices {
        let row = &records[idx * dims..(idx + 1) * dims];
        for j in 0..dims {
            let s_j = col_inv_s[j];
            let sd = row[j] * s_j - recon_mu[j] * s_j;
            let err_linf = if is_mixed_scale {
                abs_f64(sd)
            } else {
                abs_f64(row[j] - recon_mu[j])
            };
            if err_linf > max_linf {
                max_linf = err_linf;
            }
            dist_scaled += sd * sd;
        }
    }

    let residual_plan = plan_leaf_residual(
        records,
        &indices,
        dims,
        &centroid_exact,
        cfg.precision,
        cfg.lossless,
    );
    let leaf_total_bytes = exact_leaf_byte_len(
        dims,
        m,
        p_bytes,
        cfg,
        residual_plan.residual_byte_len,
        row_id_bit_width,
    );

    DataBspNode {
        indices,
        centroid_exact,
        centroid_q,
        stddevs_q,
        aabb_min_q,
        aabb_max_q,
        leaf_distortion_scaled: dist_scaled,
        leaf_max_linf: max_linf,
        leaf_residual_plan: residual_plan,
        leaf_total_bytes,
        split: None,
    }
}

/// Matrix-free scale-safe deterministic power iteration for top covariance eigenvector in `O(|S|*N)`.
fn principal_eigenvector_cov(
    records: &[f64],
    indices: &[usize],
    dims: usize,
    centroid: &[f64],
    col_inv_s: &[f64],
) -> Vec<f64> {
    let m = indices.len();
    // Seed deterministically from the highest-variance axis + tiny deterministic perturbation.
    let mut axis_var = vec![0.0; dims];
    for &idx in indices {
        let row = &records[idx * dims..(idx + 1) * dims];
        for j in 0..dims {
            let s_j = col_inv_s[j];
            let d = row[j] * s_j - centroid[j] * s_j;
            axis_var[j] += d * d;
        }
    }
    let mut top_axis = 0usize;
    let mut top_var = -1.0f64;
    for (j, &v) in axis_var.iter().enumerate() {
        if v > top_var {
            top_var = v;
            top_axis = j;
        }
    }

    let mut w = vec![0.0; dims];
    if top_var <= 0.0 {
        w[0] = 1.0;
        return w;
    }
    for (j, wj) in w.iter_mut().enumerate() {
        *wj = if j == top_axis {
            1.0
        } else {
            1.0e-3 / ((j + 1) as f64)
        };
    }
    normalize_vec_in_place(&mut w, top_axis);

    let mut next = vec![0.0; dims];
    let inv_m = 1.0 / (m as f64);

    for _iter in 0..20 {
        next.fill(0.0);
        for &idx in indices {
            let row = &records[idx * dims..(idx + 1) * dims];
            let mut dot = 0.0;
            for j in 0..dims {
                let s_j = col_inv_s[j];
                dot += (row[j] * s_j - centroid[j] * s_j) * w[j];
            }
            for j in 0..dims {
                let s_j = col_inv_s[j];
                next[j] += dot * (row[j] * s_j - centroid[j] * s_j);
            }
        }
        for v in &mut next {
            *v *= inv_m;
        }
        let nrm = normalize_vec_in_place(&mut next, top_axis);
        if nrm <= 1.0e-300 {
            break;
        }
        // Check directional convergence (sign-invariant).
        let mut cos_sim = 0.0;
        for j in 0..dims {
            cos_sim += w[j] * next[j];
        }
        w.copy_from_slice(&next);
        if abs_f64(cos_sim) >= 1.0 - 1.0e-12 {
            break;
        }
    }

    // Canonicalize sign: largest-magnitude component strictly positive.
    let mut best_val = 0.0;
    let mut best_abs = -1.0;
    for &v in &w {
        let a = abs_f64(v);
        if a > best_abs {
            best_abs = a;
            best_val = v;
        }
    }
    if best_val < 0.0 {
        for v in &mut w {
            *v = -*v;
        }
    }
    w
}

/// Matrix-free deflated power iteration for the second principal covariance eigenvector (orthogonal to `pc1`).
fn second_eigenvector_cov(
    records: &[f64],
    indices: &[usize],
    dims: usize,
    centroid: &[f64],
    col_inv_s: &[f64],
    pc1: &[f64],
) -> Option<Vec<f64>> {
    if dims < 2 {
        return None;
    }
    // Seed from canonical axis most orthogonal to pc1.
    let mut seed_axis = 0usize;
    let mut min_proj = f64::INFINITY;
    for (j, &p) in pc1.iter().enumerate() {
        let a = abs_f64(p);
        if a < min_proj {
            min_proj = a;
            seed_axis = j;
        }
    }
    let mut w = vec![0.0; dims];
    for (j, wj) in w.iter_mut().enumerate() {
        *wj = if j == seed_axis {
            1.0
        } else {
            1.0e-3 / ((j + 2) as f64)
        };
    }
    // Deflate against pc1.
    let mut dot1 = 0.0;
    for (wj, &p) in w.iter().zip(pc1.iter()) {
        dot1 += wj * p;
    }
    for (wj, &p) in w.iter_mut().zip(pc1.iter()) {
        *wj -= dot1 * p;
    }
    if normalize_vec_in_place(&mut w, seed_axis) <= 1.0e-12 {
        return None;
    }

    let m = indices.len();
    let inv_m = 1.0 / (m as f64);
    let mut next = vec![0.0; dims];

    for _iter in 0..16 {
        next.fill(0.0);
        for &idx in indices {
            let row = &records[idx * dims..(idx + 1) * dims];
            let mut dot = 0.0;
            for j in 0..dims {
                let s_j = col_inv_s[j];
                dot += (row[j] * s_j - centroid[j] * s_j) * w[j];
            }
            for j in 0..dims {
                let s_j = col_inv_s[j];
                next[j] += dot * (row[j] * s_j - centroid[j] * s_j);
            }
        }
        for v in &mut next {
            *v *= inv_m;
        }
        // Deflate component along pc1.
        let mut d1 = 0.0;
        for (nj, &p) in next.iter().zip(pc1.iter()) {
            d1 += nj * p;
        }
        for (nj, &p) in next.iter_mut().zip(pc1.iter()) {
            *nj -= d1 * p;
        }
        let nrm = normalize_vec_in_place(&mut next, seed_axis);
        if nrm <= 1.0e-12 {
            return None;
        }
        let mut cos_sim = 0.0;
        for (wj, &nj) in w.iter().zip(next.iter()) {
            cos_sim += wj * nj;
        }
        w.copy_from_slice(&next);
        if abs_f64(cos_sim) >= 1.0 - 1.0e-11 {
            break;
        }
    }

    let mut best_val = 0.0;
    let mut best_abs = -1.0;
    for &v in &w {
        let a = abs_f64(v);
        if a > best_abs {
            best_abs = a;
            best_val = v;
        }
    }
    if best_val < 0.0 {
        for v in &mut w {
            *v = -*v;
        }
    }
    Some(w)
}

fn normalize_vec_in_place(v: &mut [f64], fallback_axis: usize) -> f64 {
    let mut max_a = 0.0f64;
    for &x in v.iter() {
        let a = abs_f64(x);
        if a > max_a {
            max_a = a;
        }
    }
    if max_a <= 1.0e-300 {
        v.fill(0.0);
        v[fallback_axis % v.len()] = 1.0;
        return 0.0;
    }
    let inv_m = 1.0 / max_a;
    let mut sum_sq = 0.0;
    for &x in v.iter() {
        let s = x * inv_m;
        sum_sq += s * s;
    }
    let nrm = max_a * sqrt_f64(sum_sq);
    if nrm <= 1.0e-300 {
        v.fill(0.0);
        v[fallback_axis % v.len()] = 1.0;
        return 0.0;
    }
    let inv = 1.0 / nrm;
    for x in v.iter_mut() {
        *x *= inv;
    }
    nrm
}

/// Evaluates a candidate split closed-loop (using quantized hyperplane + alpha-balance guard),
/// returning `(hyperplane, left_indices, right_indices, split_distortion_reduction)`.
struct CandidateSplit {
    hyperplane: QuantizedHyperplane,
    left: Vec<usize>,
    right: Vec<usize>,
    score: f64,
}

fn quantize_normal(unit_vec: &[f64], q16: bool) -> (Vec<i16>, u8) {
    let m = unit_vec.len();
    let mut q = Vec::with_capacity(m.saturating_sub(1));
    let scale = if q16 { 32_767.0 } else { 127.0 };
    for &c in &unit_vec[..m - 1] {
        let scaled = round_ties_even_f64(c.clamp(-1.0, 1.0) * scale).clamp(-scale, scale);
        q.push(scaled as i16);
    }
    let last_sign = if unit_vec[m - 1] >= 0.0 { 1u8 } else { 0u8 };
    (q, last_sign)
}

fn evaluate_projection_split(
    records: &[f64],
    indices: &[usize],
    dims: usize,
    projections: &[f64],
    alpha_balance: f64,
    precision: DataPrecision,
) -> Option<(f64, Vec<usize>, Vec<usize>)> {
    let _ = (records, dims);
    let m = indices.len();
    if m < 2 {
        return None;
    }
    let min_side = floor_f64((m as f64) * alpha_balance.clamp(0.0, 0.49)) as usize;
    let min_side = min_side.max(1);

    // Find projection range and reject non-finite projections (e.g. oblique dot overflow at 1e308).
    let p0 = projections[0];
    if !p0.is_finite() {
        return None;
    }
    let mut p_min = p0;
    let mut p_max = p0;
    for &p in &projections[1..] {
        if !p.is_finite() {
            return None;
        }
        if p < p_min {
            p_min = p;
        }
        if p > p_max {
            p_max = p;
        }
    }
    if p_max <= p_min {
        return None;
    }
    let half_span = 0.5 * p_max - 0.5 * p_min;
    if half_span <= 0.0 || !half_span.is_finite() {
        return None;
    }

    // Scale-invariant 16-bin 1D Otsu in normalized `[0.0, 1.0]` coordinates:
    // maximizes fractional between-class variance `w_L * w_R * (mu_L - mu_R)^2 in [0, 0.25]`,
    // 100% immune to `+Inf` overflow at `1e+150` and `[-1e308, +1e308]`!
    const BINS: usize = 16;
    let mut bin_cnt = [0usize; BINS];
    let mut bin_sum = [0.0f64; BINS];
    for &p in projections {
        let u = norm_in_unit_interval(p, p_min, p_max)?;
        let b = (floor_f64(u * (BINS as f64)) as isize).clamp(0, (BINS - 1) as isize) as usize;
        bin_cnt[b] += 1;
        bin_sum[b] += u;
    }
    let total_sum: f64 = bin_sum.iter().sum();

    let inv_m = 1.0 / (m as f64);
    let mut best_otsu_thresh: Option<f64> = None;
    let mut best_between = -1.0f64;
    let mut left_n = 0usize;
    let mut left_s = 0.0f64;
    for (b, &cnt_b) in bin_cnt.iter().enumerate().take(BINS - 1) {
        left_n += cnt_b;
        left_s += bin_sum[b];
        let right_n = m - left_n;
        if left_n >= min_side && right_n >= min_side {
            let right_s = total_sum - left_s;
            let mu_l = left_s / (left_n as f64);
            let mu_r = right_s / (right_n as f64);
            let diff = mu_l - mu_r;
            let w_l = (left_n as f64) * inv_m;
            let w_r = (right_n as f64) * inv_m;
            let between = w_l * w_r * diff * diff;
            if between > best_between {
                best_between = between;
                let t_raw = lerp_in_interval(((b + 1) as f64) / (BINS as f64), p_min, p_max);
                best_otsu_thresh = snap_precision(t_raw, precision).ok();
            }
        }
    }

    // Verify Otsu threshold respects closed-loop partitioning; else fallback to mean / median.
    let mut d_chosen: Option<f64> = None;
    if let Some(d_otsu) = best_otsu_thresh {
        let lc = projections.iter().filter(|&&p| p < d_otsu).count();
        if lc >= min_side && m - lc >= min_side {
            d_chosen = Some(d_otsu);
        }
    }

    if d_chosen.is_none() {
        let mean_p = lerp_in_interval((total_sum * inv_m).clamp(0.0, 1.0), p_min, p_max);
        if let Ok(d_mean) = snap_precision(mean_p, precision) {
            let lc = projections.iter().filter(|&&p| p < d_mean).count();
            if lc >= min_side && m - lc >= min_side {
                d_chosen = Some(d_mean);
            }
        }
    }

    let d_chosen = match d_chosen {
        Some(d) => d,
        None => {
            // Exact median (or nearest distinct boundary for tied medians, e.g. 1000 zeros + 1 outlier!)
            // with overflow-safe midpoint `0.5 * a + 0.5 * b`.
            let mut sorted = projections.to_vec();
            sorted.sort_by(|a, b| a.total_cmp(b));
            let mid = m / 2;
            let mut split_k: Option<usize> = None;
            let mut best_dist = usize::MAX;
            for k in 1..m {
                if sorted[k - 1] < sorted[k] {
                    let dist = k.abs_diff(mid);
                    if dist < best_dist {
                        best_dist = dist;
                        split_k = Some(k);
                    }
                }
            }
            let k = split_k?;
            let med = 0.5 * sorted[k - 1] + 0.5 * sorted[k];
            let d_med = snap_precision(med, precision).ok()?;
            let lc = projections.iter().filter(|&&p| p < d_med).count();
            if lc >= 1 && m - lc >= 1 {
                d_med
            } else {
                let d_alt = snap_precision(sorted[k], precision).ok()?;
                let lc2 = projections.iter().filter(|&&p| p < d_alt).count();
                if lc2 >= 1 && m - lc2 >= 1 {
                    d_alt
                } else {
                    return None;
                }
            }
        }
    };

    let mut left = Vec::with_capacity(m / 2 + 1);
    let mut right = Vec::with_capacity(m / 2 + 1);
    for (k, &p) in projections.iter().enumerate() {
        if p < d_chosen {
            left.push(indices[k]);
        } else {
            right.push(indices[k]);
        }
    }
    if left.is_empty() || right.is_empty() {
        return None;
    }
    Some((d_chosen, left, right))
}

/// Scale-invariant `O(|S| * N)` 16-bin full `N`-D Ward/SSE threshold selector along `projections`.
///
/// Maximizes exact `N`-D between-cluster distortion reduction `(n_L * n_R / m) * ||mu_L - mu_R||^2`
/// in `inv_s`-prescaled coordinates (immune to overflow at `1e±150` and `[-1e308, +1e308]`).
fn evaluate_nd_ward_split(
    records: &[f64],
    indices: &[usize],
    dims: usize,
    col_inv_s: &[f64],
    projections: &[f64],
    alpha_balance: f64,
    precision: DataPrecision,
) -> Option<(f64, Vec<usize>, Vec<usize>)> {
    let m = indices.len();
    if m < 2 {
        return None;
    }
    let min_side = (floor_f64((m as f64) * alpha_balance.clamp(0.0, 0.49)) as usize).max(1);

    let p0 = projections[0];
    if !p0.is_finite() {
        return None;
    }
    let mut p_min = p0;
    let mut p_max = p0;
    for &p in &projections[1..] {
        if !p.is_finite() {
            return None;
        }
        if p < p_min {
            p_min = p;
        }
        if p > p_max {
            p_max = p;
        }
    }
    if p_max <= p_min {
        return None;
    }
    let half_span = 0.5 * p_max - 0.5 * p_min;
    if half_span <= 0.0 || !half_span.is_finite() {
        return None;
    }

    const BINS: usize = 32;
    let mut bin_cnt = [0usize; BINS];
    let mut bin_sum = vec![0.0f64; BINS * dims];
    let mut tot_sum = vec![0.0f64; dims];

    for (k, &p) in projections.iter().enumerate() {
        let u = norm_in_unit_interval(p, p_min, p_max)?;
        let b = (floor_f64(u * (BINS as f64)) as isize).clamp(0, (BINS - 1) as isize) as usize;
        bin_cnt[b] += 1;
        let row = &records[indices[k] * dims..(indices[k] + 1) * dims];
        let b_off = b * dims;
        for j in 0..dims {
            let v = row[j] * col_inv_s[j];
            bin_sum[b_off + j] += v;
            tot_sum[j] += v;
        }
    }

    let inv_m = 1.0 / (m as f64);
    let mut left_sum = vec![0.0f64; dims];
    let mut left_n = 0usize;
    let mut best_gain = -1.0f64;
    let mut best_thresh: Option<f64> = None;

    for (b, &cnt_b) in bin_cnt.iter().enumerate().take(BINS - 1) {
        left_n += cnt_b;
        let b_off = b * dims;
        for j in 0..dims {
            left_sum[j] += bin_sum[b_off + j];
        }
        let right_n = m - left_n;
        if left_n >= min_side && right_n >= min_side {
            let inv_l = 1.0 / (left_n as f64);
            let inv_r = 1.0 / (right_n as f64);
            let mut dist_sq = 0.0f64;
            for j in 0..dims {
                let diff = left_sum[j] * inv_l - (tot_sum[j] - left_sum[j]) * inv_r;
                dist_sq += diff * diff;
            }
            let gain = ((left_n as f64) * (right_n as f64) * inv_m) * dist_sq;
            if gain > best_gain {
                best_gain = gain;
                let t_raw = lerp_in_interval(((b + 1) as f64) / (BINS as f64), p_min, p_max);
                best_thresh = snap_precision(t_raw, precision).ok();
            }
        }
    }

    if let Some(d_ward) = best_thresh {
        let mut left = Vec::with_capacity(m / 2 + 1);
        let mut right = Vec::with_capacity(m / 2 + 1);
        for (k, &p) in projections.iter().enumerate() {
            if p < d_ward {
                left.push(indices[k]);
            } else {
                right.push(indices[k]);
            }
        }
        if left.len() >= min_side && right.len() >= min_side {
            return Some((d_ward, left, right));
        }
    }

    evaluate_projection_split(records, indices, dims, projections, alpha_balance, precision)
}

/// Deterministic 2-Means Voronoi bisector refinement (`n = (mu_R - mu_L) / ||mu_R - mu_L||`)
/// initialized from a seed unit direction `w_seed` in `inv_s`-prescaled space.
///
/// Uses deterministic strided subsampling (`<= 2048` rows) strictly during normal refinement so
/// top-level tree splits remain fast while final partitioning & scoring stay 100% full-dataset exact.
fn refine_oblique_voronoi_dir(
    records: &[f64],
    indices: &[usize],
    dims: usize,
    col_inv_s: &[f64],
    w_seed: &[f64],
    alpha_balance: f64,
    precision: DataPrecision,
) -> Option<Vec<f64>> {
    let m_all = indices.len();
    if m_all < 4 || dims < 2 {
        return None;
    }

    let sub_indices: Vec<usize> = if m_all > 1024 {
        let step = (m_all / 1024).max(1);
        indices.iter().copied().step_by(step).take(1024).collect()
    } else {
        indices.to_vec()
    };
    let m = sub_indices.len();
    let min_side = (floor_f64((m as f64) * alpha_balance.clamp(0.0, 0.49)) as usize).max(1);

    // Initial scaled projection along w_seed.
    let mut proj = Vec::with_capacity(m);
    for &idx in &sub_indices {
        let row = &records[idx * dims..(idx + 1) * dims];
        let mut dot = 0.0;
        for j in 0..dims {
            dot += w_seed[j] * (row[j] * col_inv_s[j]);
        }
        proj.push(dot);
    }

    let (_, mut left, mut right) = evaluate_nd_ward_split(
        records,
        &sub_indices,
        dims,
        col_inv_s,
        &proj,
        alpha_balance,
        precision,
    )?;

    let mut w_cur = w_seed.to_vec();
    let mut mu_l = vec![0.0f64; dims];
    let mut mu_r = vec![0.0f64; dims];
    let mut nw = vec![0.0f64; dims];

    for _iter in 0..8 {
        mu_l.fill(0.0);
        mu_r.fill(0.0);
        for &idx in &left {
            let row = &records[idx * dims..(idx + 1) * dims];
            for j in 0..dims {
                mu_l[j] += row[j] * col_inv_s[j];
            }
        }
        for &idx in &right {
            let row = &records[idx * dims..(idx + 1) * dims];
            for j in 0..dims {
                mu_r[j] += row[j] * col_inv_s[j];
            }
        }
        let inv_l = 1.0 / (left.len() as f64);
        let inv_r = 1.0 / (right.len() as f64);
        for j in 0..dims {
            mu_l[j] *= inv_l;
            mu_r[j] *= inv_r;
            nw[j] = mu_r[j] - mu_l[j];
        }
        if normalize_vec_in_place(&mut nw, 0) <= 1.0e-12 {
            break;
        }
        // Canonicalize sign: largest-magnitude component strictly positive.
        let mut best_val = 0.0;
        let mut best_abs = -1.0;
        for &v in &nw {
            let a = abs_f64(v);
            if a > best_abs {
                best_abs = a;
                best_val = v;
            }
        }
        if best_val < 0.0 {
            for v in &mut nw {
                *v = -*v;
            }
        }

        // Voronoi bisector midpoint in scaled coordinates.
        let mut thr = 0.0f64;
        for j in 0..dims {
            thr += nw[j] * (0.5 * (mu_l[j] + mu_r[j]));
        }
        let mut new_left = Vec::with_capacity(m / 2 + 1);
        let mut new_right = Vec::with_capacity(m / 2 + 1);
        for &idx in &sub_indices {
            let row = &records[idx * dims..(idx + 1) * dims];
            let mut dot = 0.0;
            for j in 0..dims {
                dot += nw[j] * (row[j] * col_inv_s[j]);
            }
            if dot < thr {
                new_left.push(idx);
            } else {
                new_right.push(idx);
            }
        }
        if new_left.len() < min_side || new_right.len() < min_side {
            break;
        }
        w_cur.copy_from_slice(&nw);
        let same = new_left.len() == left.len() && new_left == left;
        left = new_left;
        right = new_right;
        if same {
            break;
        }
    }

    Some(w_cur)
}

/// Computes scaled within-cluster L2^2 distortion of a partition (fast O(|S|*N) without full leaf alloc).
fn partition_distortion_scaled(
    records: &[f64],
    left: &[usize],
    right: &[usize],
    dims: usize,
    col_inv_s: &[f64],
) -> f64 {
    let subset_dist = |sub: &[usize]| -> f64 {
        if sub.len() <= 1 {
            return 0.0;
        }
        let mut mean = vec![0.0; dims];
        let inv_n = 1.0 / (sub.len() as f64);
        for &idx in sub {
            let row = &records[idx * dims..(idx + 1) * dims];
            for j in 0..dims {
                mean[j] += row[j] * col_inv_s[j];
            }
        }
        for v in &mut mean {
            *v *= inv_n;
        }
        let mut d = 0.0;
        for &idx in sub {
            let row = &records[idx * dims..(idx + 1) * dims];
            for j in 0..dims {
                let diff = row[j] * col_inv_s[j] - mean[j];
                d += diff * diff;
            }
        }
        d
    };
    subset_dist(left) + subset_dist(right)
}

struct SplitEvalCtx<'a> {
    records: &'a [f64],
    dims: usize,
    col_inv_s: &'a [f64],
    is_mixed_scale: bool,
    cfg: &'a DataBspConfig,
    p_bytes: usize,
    q16: bool,
    lambda_local: f64,
}

fn try_axis_candidate(
    ctx: &SplitEvalCtx<'_>,
    indices: &[usize],
    centroid: &[f64],
) -> Option<CandidateSplit> {
    let dims = ctx.dims;
    // Evaluate top highest-variance axes (up to 6 on mixed-scale datasets so all active scales split).
    let mut axis_var: Vec<(f64, usize)> = Vec::with_capacity(dims);
    for (j, &cj) in centroid.iter().enumerate().take(dims) {
        let s_j = ctx.col_inv_s[j];
        let mut v = 0.0;
        for &idx in indices {
            let d = ctx.records[idx * dims + j] * s_j - cj * s_j;
            v += d * d;
        }
        axis_var.push((v, j));
    }
    axis_var.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut best: Option<CandidateSplit> = None;
    let mut proj = vec![0.0; indices.len()];
    let top_axes = if ctx.is_mixed_scale { dims.min(6) } else { 3 };

    for &(var_j, axis) in axis_var.iter().take(top_axes) {
        if var_j <= 0.0 {
            continue;
        }
        for (k, &idx) in indices.iter().enumerate() {
            proj[k] = ctx.records[idx * dims + axis];
        }
        if let Some((mut thresh, mut left, mut right)) = evaluate_projection_split(
            ctx.records,
            indices,
            dims,
            &proj,
            ctx.cfg.alpha_balance,
            ctx.cfg.precision,
        ) {
            let mut d_part =
                partition_distortion_scaled(ctx.records, &left, &right, dims, ctx.col_inv_s);
            if !ctx.cfg.lossless {
                refine_closed_loop_midpoint(
                    ctx,
                    indices,
                    &proj,
                    &mut thresh,
                    &mut left,
                    &mut right,
                    &mut d_part,
                );
            }
            let hp = QuantizedHyperplane::AxisAligned {
                axis_idx: axis as u32,
                threshold: thresh,
            };
            let hdr_bits =
                (exact_internal_header_bytes(dims, ctx.p_bytes, ctx.cfg, &hp, ctx.q16) * 8) as f64;
            let score = d_part + ctx.lambda_local * hdr_bits;
            if best.as_ref().is_none_or(|b| score < b.score) {
                best = Some(CandidateSplit {
                    hyperplane: hp,
                    left,
                    right,
                    score,
                });
            }
        }
    }
    best
}

fn try_sparse_k_candidate(
    ctx: &SplitEvalCtx<'_>,
    indices: &[usize],
    pc1: &[f64],
    k_target: usize,
) -> Option<CandidateSplit> {
    let dims = ctx.dims;
    if dims < 3 {
        return None;
    }
    let k = k_target.clamp(2, dims - 1);
    let mut mag_idx: Vec<(f64, usize)> = pc1
        .iter()
        .enumerate()
        .map(|(j, &v)| (abs_f64(v), j))
        .collect();
    mag_idx.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut axes: Vec<u32> = mag_idx.iter().take(k).map(|&(_, j)| j as u32).collect();
    // Wire spec §4.4: SparseK `axes` MUST be strictly ascending!
    axes.sort_unstable();

    let mut sparse_vec = vec![0.0; k];
    for (si, &ax) in axes.iter().enumerate() {
        let ax_u = ax as usize;
        sparse_vec[si] = if ctx.is_mixed_scale {
            pc1[ax_u] * ctx.col_inv_s[ax_u]
        } else {
            pc1[ax_u]
        };
    }
    let nrm = normalize_vec_in_place(&mut sparse_vec, 0);
    if nrm <= 1.0e-12 {
        return None;
    }

    let (q_components, last_sign) = quantize_normal(&sparse_vec, ctx.q16);
    // Closed-loop exact decoder reconstruction via shared canonical helper!
    let n_hat = dequantize_unit_normal(&q_components, last_sign, ctx.q16);

    let mut proj = Vec::with_capacity(indices.len());
    for &idx in indices {
        let row = &ctx.records[idx * dims..(idx + 1) * dims];
        let mut dot = 0.0;
        for (si, &ax) in axes.iter().enumerate() {
            dot += n_hat[si] * row[ax as usize];
        }
        proj.push(dot);
    }

    let (mut thresh, mut left, mut right) = if ctx.cfg.lossless {
        evaluate_projection_split(
            ctx.records,
            indices,
            dims,
            &proj,
            ctx.cfg.alpha_balance,
            ctx.cfg.precision,
        )?
    } else {
        evaluate_nd_ward_split(
            ctx.records,
            indices,
            dims,
            ctx.col_inv_s,
            &proj,
            ctx.cfg.alpha_balance,
            ctx.cfg.precision,
        )?
    };
    let mut d_part = partition_distortion_scaled(ctx.records, &left, &right, dims, ctx.col_inv_s);
    if !ctx.cfg.lossless {
        refine_closed_loop_midpoint(
            ctx,
            indices,
            &proj,
            &mut thresh,
            &mut left,
            &mut right,
            &mut d_part,
        );
    }
    let hp = QuantizedHyperplane::SparseK {
        axes,
        q_components,
        last_sign,
        threshold: thresh,
    };
    let hdr_bits =
        (exact_internal_header_bytes(dims, ctx.p_bytes, ctx.cfg, &hp, ctx.q16) * 8) as f64;
    let score = d_part + ctx.lambda_local * hdr_bits;

    Some(CandidateSplit {
        hyperplane: hp,
        left,
        right,
        score,
    })
}

/// Exact closed-loop Voronoi midpoint threshold refinement along a quantized 1D projection.
fn refine_closed_loop_midpoint(
    ctx: &SplitEvalCtx<'_>,
    indices: &[usize],
    proj: &[f64],
    thresh: &mut f64,
    left: &mut Vec<usize>,
    right: &mut Vec<usize>,
    d_part: &mut f64,
) {
    let m = indices.len();
    let min_side = (floor_f64((m as f64) * ctx.cfg.alpha_balance.clamp(0.0, 0.49)) as usize).max(1);
    for _ in 0..2 {
        let mut sum_l = 0.0f64;
        let mut sum_r = 0.0f64;
        for &p in proj {
            if p < *thresh {
                sum_l += p;
            } else {
                sum_r += p;
            }
        }
        let mean_l = sum_l / (left.len() as f64);
        let mean_r = sum_r / (right.len() as f64);
        let mid_raw = 0.5 * mean_l + 0.5 * mean_r;
        let Ok(d_mid) = snap_precision(mid_raw, ctx.cfg.precision) else {
            break;
        };
        if d_mid == *thresh {
            break;
        }
        let mut l2 = Vec::with_capacity(m / 2 + 1);
        let mut r2 = Vec::with_capacity(m / 2 + 1);
        for (k, &p) in proj.iter().enumerate() {
            if p < d_mid {
                l2.push(indices[k]);
            } else {
                r2.push(indices[k]);
            }
        }
        if l2.len() < min_side || r2.len() < min_side {
            break;
        }
        let d2 = partition_distortion_scaled(ctx.records, &l2, &r2, ctx.dims, ctx.col_inv_s);
        if d2 < *d_part {
            *thresh = d_mid;
            *left = l2;
            *right = r2;
            *d_part = d2;
        } else {
            break;
        }
    }
}

fn try_oblique_candidate(
    ctx: &SplitEvalCtx<'_>,
    indices: &[usize],
    pc1: &[f64],
) -> Option<CandidateSplit> {
    let dims = ctx.dims;
    if dims < 2 {
        return None;
    }
    let mut raw_dir = vec![0.0f64; dims];
    let dir_slice: &[f64] = if ctx.is_mixed_scale {
        for j in 0..dims {
            raw_dir[j] = pc1[j] * ctx.col_inv_s[j];
        }
        if normalize_vec_in_place(&mut raw_dir, 0) <= 1.0e-12 {
            return None;
        }
        &raw_dir
    } else {
        pc1
    };
    let (q_components, last_sign) = quantize_normal(dir_slice, ctx.q16);
    // Closed-loop exact decoder reconstruction via shared canonical helper!
    let n_hat = dequantize_unit_normal(&q_components, last_sign, ctx.q16);

    let mut proj = Vec::with_capacity(indices.len());
    for &idx in indices {
        let row = &ctx.records[idx * dims..(idx + 1) * dims];
        let mut dot = 0.0;
        for (nh, &rv) in n_hat.iter().zip(row.iter()) {
            dot += nh * rv;
        }
        proj.push(dot);
    }

    let (mut thresh, mut left, mut right) = if ctx.cfg.lossless {
        evaluate_projection_split(
            ctx.records,
            indices,
            dims,
            &proj,
            ctx.cfg.alpha_balance,
            ctx.cfg.precision,
        )?
    } else {
        evaluate_nd_ward_split(
            ctx.records,
            indices,
            dims,
            ctx.col_inv_s,
            &proj,
            ctx.cfg.alpha_balance,
            ctx.cfg.precision,
        )?
    };
    let mut d_part = partition_distortion_scaled(ctx.records, &left, &right, dims, ctx.col_inv_s);

    // In lossy mode, also evaluate exact closed-loop Voronoi midpoint threshold of (left, right)!
    if !ctx.cfg.lossless {
        refine_closed_loop_midpoint(
            ctx,
            indices,
            &proj,
            &mut thresh,
            &mut left,
            &mut right,
            &mut d_part,
        );
    }

    let hp = QuantizedHyperplane::ObliquePca {
        q_components,
        last_sign,
        threshold: thresh,
    };
    let hdr_bits =
        (exact_internal_header_bytes(dims, ctx.p_bytes, ctx.cfg, &hp, ctx.q16) * 8) as f64;
    let score = d_part + ctx.lambda_local * hdr_bits;

    Some(CandidateSplit {
        hyperplane: hp,
        left,
        right,
        score,
    })
}

/// Deterministic farthest-pair seed direction (`x_b - x_a` unit-normalized) in `col_inv_s` space.
fn farthest_pair_direction(
    records: &[f64],
    indices: &[usize],
    dims: usize,
    centroid: &[f64],
    col_inv_s: &[f64],
) -> Option<Vec<f64>> {
    if indices.len() < 4 || dims < 2 {
        return None;
    }
    let step = (indices.len() / 1024).max(1);
    let mut best_a = indices[0];
    let mut best_da = -1.0f64;
    for &idx in indices.iter().step_by(step).take(1024) {
        let row = &records[idx * dims..(idx + 1) * dims];
        let mut d2 = 0.0f64;
        for j in 0..dims {
            let s_j = col_inv_s[j];
            let diff = row[j] * s_j - centroid[j] * s_j;
            d2 += diff * diff;
        }
        if d2 > best_da {
            best_da = d2;
            best_a = idx;
        }
    }
    let row_a = &records[best_a * dims..(best_a + 1) * dims];
    let mut best_b = best_a;
    let mut best_db = -1.0f64;
    for &idx in indices.iter().step_by(step).take(1024) {
        let row = &records[idx * dims..(idx + 1) * dims];
        let mut d2 = 0.0f64;
        for j in 0..dims {
            let s_j = col_inv_s[j];
            let diff = row[j] * s_j - row_a[j] * s_j;
            d2 += diff * diff;
        }
        if d2 > best_db {
            best_db = d2;
            best_b = idx;
        }
    }
    if best_db <= 1.0e-24 || best_a == best_b {
        return None;
    }
    let row_b = &records[best_b * dims..(best_b + 1) * dims];
    let mut w = vec![0.0; dims];
    for j in 0..dims {
        let s_j = col_inv_s[j];
        w[j] = row_b[j] * s_j - row_a[j] * s_j;
    }
    if normalize_vec_in_place(&mut w, 0) <= 1.0e-12 {
        return None;
    }
    // Canonical sign: largest-magnitude component strictly positive.
    let mut best_val = 0.0;
    let mut best_abs = -1.0;
    for &v in &w {
        let a = abs_f64(v);
        if a > best_abs {
            best_abs = a;
            best_val = v;
        }
    }
    if best_val < 0.0 {
        for v in &mut w {
            *v = -*v;
        }
    }
    Some(w)
}

/// Inserts `cand` into `dirs` only if it is not nearly collinear (`|dot| > 0.998`) with any existing direction.
fn push_unique_dir(dirs: &mut Vec<Vec<f64>>, cand: Vec<f64>) {
    for prev in dirs.iter() {
        let mut dot = 0.0f64;
        for (&a, &b) in prev.iter().zip(cand.iter()) {
            dot += a * b;
        }
        if abs_f64(dot) > 0.998 {
            return;
        }
    }
    dirs.push(cand);
}

/// Builds 4 deterministic PCA + 45-degree rotated candidate directions `[pc1, pc2, (pc1+pc2)/sqrt2, (pc1-pc2)/sqrt2]`.
fn build_pca_4_directions(
    records: &[f64],
    indices: &[usize],
    dims: usize,
    centroid: &[f64],
    col_inv_s: &[f64],
) -> Vec<Vec<f64>> {
    let pc1 = principal_eigenvector_cov(records, indices, dims, centroid, col_inv_s);
    let mut dirs = Vec::with_capacity(4);
    if let Some(pc2) = second_eigenvector_cov(records, indices, dims, centroid, col_inv_s, &pc1) {
        let mut p_plus = vec![0.0; dims];
        let mut p_minus = vec![0.0; dims];
        for j in 0..dims {
            p_plus[j] = pc1[j] + pc2[j];
            p_minus[j] = pc1[j] - pc2[j];
        }
        let ok_p = normalize_vec_in_place(&mut p_plus, 0) > 1.0e-12;
        let ok_m = normalize_vec_in_place(&mut p_minus, 0) > 1.0e-12;
        dirs.push(pc1);
        dirs.push(pc2);
        if ok_p {
            dirs.push(p_plus);
        }
        if ok_m {
            dirs.push(p_minus);
        }
    } else {
        dirs.push(pc1);
    }
    dirs
}

/// Builds and BFOS-prunes the complete Tier 1 Data BSP (`VUX-SPEC-01` §6.1–§6.3).
pub(crate) fn build_data_bsp(
    flat_records: &[f64],
    record_count: usize,
    dims: usize,
    cfg: &DataBspConfig,
    diagnostics: &mut Vec<VuxDiagnostic>,
) -> Result<BuiltDataBsp, VuxError> {
    require_finite(cfg.lambda)?;
    require_finite(cfg.alpha_balance)?;
    if cfg.lambda < 0.0 || !(0.0..=0.5).contains(&cfg.alpha_balance) {
        return Err(VuxError::InvalidDimension);
    }
    if let Some(tr) = cfg.target_rmse {
        require_finite(tr)?;
        if tr < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
    }
    if let Some(tol) = cfg.max_linf_tol {
        require_finite(tol)?;
        if tol < 0.0 {
            return Err(VuxError::InvalidDimension);
        }
    }
    if record_count > u32::MAX as usize {
        return Err(VuxError::ResourceLimitExceeded {
            limit: u32::MAX as usize,
            requested: record_count,
        });
    }

    // Use compact i8 Q1.7 normals in lossy mode (2x smaller oblique hyperplane headers!)
    // and full i16 Q1.15 normals in lossless mode.
    let normal_q16 = cfg.lossless;
    let normal_q_bits: u8 = if normal_q16 { 16 } else { 8 };

    let (records, global) = compute_global_stats(flat_records, record_count, dims, cfg.precision)?;

    if record_count == 0 {
        return Ok(BuiltDataBsp {
            global,
            nodes: Vec::new(),
            keep_split: Vec::new(),
            root: None,
            use_raw_fallback: false,
            normal_q_bits,
            normalized_records: records,
        });
    }

    let p_bytes = match cfg.precision {
        DataPrecision::F32 => 4usize,
        DataPrecision::F64 => 8usize,
    };
    let row_id_bit_width: u8 = if cfg.store_row_ids && record_count > 1 {
        let max_id = (record_count - 1) as u32;
        (32 - max_id.leading_zeros()) as u8
    } else {
        0
    };

    let inv_s = scalbn_f64(1.0, -global.dist_scale_exp);
    // Per-column standardization in lossy mode when active columns span >= 100x different scales
    // (VUX-STRESS-06: prevents 1e+6 columns from drowning out 1e-6 columns during splits & BFOS).
    let mut max_half_sp = 0.0f64;
    let mut min_pos_half_sp = f64::INFINITY;
    for j in 0..dims {
        let half_sp = 0.5 * global.max[j] - 0.5 * global.min[j];
        if half_sp > 0.0 && half_sp.is_finite() {
            if half_sp > max_half_sp {
                max_half_sp = half_sp;
            }
            if half_sp < min_pos_half_sp {
                min_pos_half_sp = half_sp;
            }
        }
    }
    let is_mixed_scale = !cfg.lossless
        && dims >= 2
        && min_pos_half_sp.is_finite()
        && min_pos_half_sp > 0.0
        && max_half_sp > min_pos_half_sp * 100.0;
    let col_inv_s: Vec<f64> = if is_mixed_scale {
        (0..dims)
            .map(|j| {
                let half_sp = 0.5 * global.max[j] - 0.5 * global.min[j];
                if half_sp > 0.0 && half_sp.is_finite() {
                    0.5 / half_sp
                } else {
                    0.0
                }
            })
            .collect()
    } else {
        vec![inv_s; dims]
    };

    // Scale lambda consistently with `D_scaled = D * 2^(-2*dist_scale_exp)` while preventing
    // overflow (at extreme tiny scales like 1e-160) and underflow-to-zero (at 1e+166).
    let (bfos_d_shift, lambda_scaled): (i32, f64) = if cfg.lambda <= 0.0 {
        (0, 0.0)
    } else if is_mixed_scale {
        (0, cfg.lambda)
    } else {
        let bits = cfg.lambda.to_bits();
        let biased = ((bits >> 52) & 0x7FF) as i32;
        let lam_exp = if biased == 0 {
            let mant = bits & 0x000F_FFFF_FFFF_FFFF;
            -1022 - ((mant.leading_zeros() as i32) - 11)
        } else {
            biased - 1023
        };
        let eff_exp = lam_exp.saturating_sub(2i32.saturating_mul(global.dist_scale_exp));
        if eff_exp > 200 {
            let shift = eff_exp - 200;
            let delta = (-2i32.saturating_mul(global.dist_scale_exp)).saturating_sub(shift);
            let lam = scalbn_f64(cfg.lambda, delta);
            (shift, if lam.is_finite() { lam } else { scalbn_f64(1.0, 200) })
        } else {
            let lam = scalbn_f64(cfg.lambda, -2 * global.dist_scale_exp);
            // Preserve strictly positive tie-break weight so zero-distortion subtrees still prune.
            (0, if lam > 0.0 { lam } else { 1.0e-300 })
        }
    };
    // Small tie-breaker rate weight for candidate selection when lambda == 0 so AxisAligned wins ties cleanly.
    let lambda_local = if lambda_scaled > 0.0 {
        if bfos_d_shift > 0 {
            // In eval_ctx, distortion is unshifted D_scaled; cap lambda_local so scores never overflow.
            lambda_scaled.min(1.0e150)
        } else {
            lambda_scaled
        }
    } else {
        1.0e-9
    };

    let min_leaf = cfg.min_leaf_size.max(1);
    let max_leaves_cap = if cfg.lossless {
        (record_count / min_leaf.max(8)).clamp(1, 2048)
    } else {
        (record_count / min_leaf).clamp(1, 4096)
    };

    // Build initial unpruned tree T_0 iteratively (hard depth <= MAX_DATA_BSP_DEPTH = 64).
    let root_indices: Vec<usize> = (0..record_count).collect();
    let root_node = summarize_node(
        &records,
        root_indices,
        &global,
        &col_inv_s,
        is_mixed_scale,
        cfg,
        row_id_bit_width,
    );
    let mut nodes = Vec::with_capacity(max_leaves_cap * 2);
    nodes.push(root_node);

    // Best-first / level-controlled expansion queue: `(node_idx, depth)`.
    // Using a priority-ordered expansion by `leaf_distortion_scaled` ensures the highest-error
    // cells split first if `max_leaves_cap` is ever reached!
    let mut frontier: Vec<(usize, u16)> = Vec::with_capacity(64);
    frontier.push((0, 0));
    let mut current_leaves = 1usize;

    while let Some(pos) = pick_highest_distortion(&frontier, &nodes) {
        let (u, depth) = frontier.swap_remove(pos);

        if depth >= MAX_DATA_BSP_DEPTH {
            continue;
        }
        let m = nodes[u].indices.len();
        if m < 2 {
            continue;
        }

        // Hard L_inf pre-pruning override: force split if leaf exceeds max_linf_tol!
        let must_split_linf = cfg
            .max_linf_tol
            .is_some_and(|tol| nodes[u].leaf_max_linf > tol);
        if !must_split_linf && (m < min_leaf.saturating_mul(2) || current_leaves >= max_leaves_cap) {
            continue;
        }
        if nodes[u].leaf_residual_plan.zero_variance {
            continue;
        }

        let eval_ctx = SplitEvalCtx {
            records: &records,
            dims,
            col_inv_s: &col_inv_s,
            is_mixed_scale,
            cfg,
            p_bytes,
            q16: normal_q16,
            lambda_local,
        };

        // Compute candidate splits according to `cfg.strategy`.
        let chosen: Option<CandidateSplit> = match cfg.strategy {
            SplitStrategy::AxisAligned => {
                try_axis_candidate(&eval_ctx, &nodes[u].indices, &nodes[u].centroid_exact)
            }
            SplitStrategy::SparseKAxis { max_k } => {
                if dims < 3 || max_k < 2 {
                    try_axis_candidate(&eval_ctx, &nodes[u].indices, &nodes[u].centroid_exact)
                } else {
                    let pc1 = principal_eigenvector_cov(
                        &records,
                        &nodes[u].indices,
                        dims,
                        &nodes[u].centroid_exact,
                        &col_inv_s,
                    );
                    try_sparse_k_candidate(&eval_ctx, &nodes[u].indices, &pc1, max_k as usize)
                        .or_else(|| {
                            try_axis_candidate(
                                &eval_ctx,
                                &nodes[u].indices,
                                &nodes[u].centroid_exact,
                            )
                        })
                }
            }
            SplitStrategy::ObliquePca => {
                if dims < 2 {
                    try_axis_candidate(&eval_ctx, &nodes[u].indices, &nodes[u].centroid_exact)
                } else if !cfg.lossless {
                    let mut seeds = if m >= 64 {
                        build_pca_4_directions(
                            &records,
                            &nodes[u].indices,
                            dims,
                            &nodes[u].centroid_exact,
                            &col_inv_s,
                        )
                    } else {
                        let pc1 = principal_eigenvector_cov(
                            &records,
                            &nodes[u].indices,
                            dims,
                            &nodes[u].centroid_exact,
                            &col_inv_s,
                        );
                        let mut s = Vec::with_capacity(2);
                        if let Some(pc2) = second_eigenvector_cov(
                            &records,
                            &nodes[u].indices,
                            dims,
                            &nodes[u].centroid_exact,
                            &col_inv_s,
                            &pc1,
                        ) {
                            s.push(pc1);
                            s.push(pc2);
                        } else {
                            s.push(pc1);
                        }
                        s
                    };
                    if m >= 64
                        && let Some(w_far) = farthest_pair_direction(
                            &records,
                            &nodes[u].indices,
                            dims,
                            &nodes[u].centroid_exact,
                            &col_inv_s,
                        )
                    {
                        push_unique_dir(&mut seeds, w_far);
                    }
                    let mut cand_dirs: Vec<Vec<f64>> = Vec::with_capacity(seeds.len() * 2);
                    for (si, dir) in seeds.iter().enumerate() {
                        push_unique_dir(&mut cand_dirs, dir.clone());
                        if (m >= 64 || si == 0)
                            && let Some(w_vor) = refine_oblique_voronoi_dir(
                                &records,
                                &nodes[u].indices,
                                dims,
                                &col_inv_s,
                                dir,
                                cfg.alpha_balance,
                                cfg.precision,
                            )
                        {
                            push_unique_dir(&mut cand_dirs, w_vor);
                        }
                    }
                    let mut best: Option<CandidateSplit> = None;
                    for dir in &cand_dirs {
                        if let Some(cand) =
                            try_oblique_candidate(&eval_ctx, &nodes[u].indices, dir)
                            && best.as_ref().is_none_or(|b| cand.score < b.score)
                        {
                            best = Some(cand);
                        }
                    }
                    best.or_else(|| {
                        try_axis_candidate(&eval_ctx, &nodes[u].indices, &nodes[u].centroid_exact)
                    })
                } else {
                    let pc1 = principal_eigenvector_cov(
                        &records,
                        &nodes[u].indices,
                        dims,
                        &nodes[u].centroid_exact,
                        &col_inv_s,
                    );
                    try_oblique_candidate(&eval_ctx, &nodes[u].indices, &pc1).or_else(|| {
                        try_axis_candidate(&eval_ctx, &nodes[u].indices, &nodes[u].centroid_exact)
                    })
                }
            }
            SplitStrategy::HybridBfos => {
                let mut best =
                    try_axis_candidate(&eval_ctx, &nodes[u].indices, &nodes[u].centroid_exact);
                if dims >= 2 {
                    if !cfg.lossless {
                        // Lossy HybridBfos: 4-direction PCA/rotated + farthest-pair seeds +
                        // 2-means Voronoi refinement + compact SparseK(2, 3, 4) + i8 ObliquePca,
                        // all compared strictly closed-loop on `D_part + lambda * header_bits`!
                        let mut seeds = if m >= 64 {
                            build_pca_4_directions(
                                &records,
                                &nodes[u].indices,
                                dims,
                                &nodes[u].centroid_exact,
                                &col_inv_s,
                            )
                        } else {
                            let pc1 = principal_eigenvector_cov(
                                &records,
                                &nodes[u].indices,
                                dims,
                                &nodes[u].centroid_exact,
                                &col_inv_s,
                            );
                            let mut s = Vec::with_capacity(2);
                            if let Some(pc2) = second_eigenvector_cov(
                                &records,
                                &nodes[u].indices,
                                dims,
                                &nodes[u].centroid_exact,
                                &col_inv_s,
                                &pc1,
                            ) {
                                s.push(pc1);
                                s.push(pc2);
                            } else {
                                s.push(pc1);
                            }
                            s
                        };
                        if dims >= 3 {
                            // Evaluate SparseK(k=2,3,4) on pc1 (and k=2 on pc2) strictly when
                            // SparseK's wire header is cheaper than i8 ObliquePca (`dims + 4 B`).
                            if let Some(pc1) = seeds.first() {
                                for &(k_cand, min_dims) in &[(2usize, 13usize), (3, 18), (4, 23)] {
                                    if dims >= min_dims
                                        && k_cand < dims
                                        && let Some(cand) = try_sparse_k_candidate(
                                            &eval_ctx,
                                            &nodes[u].indices,
                                            pc1,
                                            k_cand,
                                        )
                                        && best.as_ref().is_none_or(|b| cand.score < b.score)
                                    {
                                        best = Some(cand);
                                    }
                                }
                            }
                            if dims >= 13
                                && let Some(pc2) = seeds.get(1)
                                && let Some(cand) = try_sparse_k_candidate(
                                    &eval_ctx,
                                    &nodes[u].indices,
                                    pc2,
                                    2,
                                )
                                && best.as_ref().is_none_or(|b| cand.score < b.score)
                            {
                                best = Some(cand);
                            }
                        }
                        if m >= 64
                            && let Some(w_far) = farthest_pair_direction(
                                &records,
                                &nodes[u].indices,
                                dims,
                                &nodes[u].centroid_exact,
                                &col_inv_s,
                            )
                        {
                            push_unique_dir(&mut seeds, w_far);
                        }
                        let mut cand_dirs: Vec<Vec<f64>> = Vec::with_capacity(seeds.len() * 2);
                        for (si, dir) in seeds.iter().enumerate() {
                            push_unique_dir(&mut cand_dirs, dir.clone());
                            if (m >= 64 || si == 0)
                                && let Some(w_vor) = refine_oblique_voronoi_dir(
                                    &records,
                                    &nodes[u].indices,
                                    dims,
                                    &col_inv_s,
                                    dir,
                                    cfg.alpha_balance,
                                    cfg.precision,
                                )
                            {
                                push_unique_dir(&mut cand_dirs, w_vor);
                            }
                        }
                        for dir in &cand_dirs {
                            if let Some(cand) =
                                try_oblique_candidate(&eval_ctx, &nodes[u].indices, dir)
                                && best.as_ref().is_none_or(|b| cand.score < b.score)
                            {
                                best = Some(cand);
                            }
                        }
                    } else {
                        let pc1 = principal_eigenvector_cov(
                            &records,
                            &nodes[u].indices,
                            dims,
                            &nodes[u].centroid_exact,
                            &col_inv_s,
                        );
                        if dims >= 3 {
                            for &k_cand in &[2usize, 4usize] {
                                if k_cand < dims
                                    && let Some(cand) = try_sparse_k_candidate(
                                        &eval_ctx,
                                        &nodes[u].indices,
                                        &pc1,
                                        k_cand,
                                    )
                                    && best.as_ref().is_none_or(|b| cand.score < b.score)
                                {
                                    best = Some(cand);
                                }
                            }
                        }
                        if let Some(cand) =
                            try_oblique_candidate(&eval_ctx, &nodes[u].indices, &pc1)
                            && best.as_ref().is_none_or(|b| cand.score < b.score)
                        {
                            best = Some(cand);
                        }
                        if let Some(pc2) = second_eigenvector_cov(
                            &records,
                            &nodes[u].indices,
                            dims,
                            &nodes[u].centroid_exact,
                            &col_inv_s,
                            &pc1,
                        ) {
                            if dims >= 3
                                && let Some(cand) = try_sparse_k_candidate(
                                    &eval_ctx,
                                    &nodes[u].indices,
                                    &pc2,
                                    2,
                                )
                                && best.as_ref().is_none_or(|b| cand.score < b.score)
                            {
                                best = Some(cand);
                            }
                            if let Some(cand) =
                                try_oblique_candidate(&eval_ctx, &nodes[u].indices, &pc2)
                                && best.as_ref().is_none_or(|b| cand.score < b.score)
                            {
                                best = Some(cand);
                            }
                        }
                    }
                }
                best
            }
        };

        let Some(cand) = chosen else {
            continue;
        };

        let left_node = summarize_node(
            &records,
            cand.left,
            &global,
            &col_inv_s,
            is_mixed_scale,
            cfg,
            row_id_bit_width,
        );
        let right_node = summarize_node(
            &records,
            cand.right,
            &global,
            &col_inv_s,
            is_mixed_scale,
            cfg,
            row_id_bit_width,
        );
        let left_idx = nodes.len();
        let right_idx = left_idx + 1;
        let hdr_bytes =
            exact_internal_header_bytes(dims, p_bytes, cfg, &cand.hyperplane, normal_q16);

        nodes.push(left_node);
        nodes.push(right_node);
        nodes[u].split = Some(DataBspSplit {
            hyperplane: cand.hyperplane,
            internal_header_bytes: hdr_bytes,
            left: left_idx,
            right: right_idx,
        });
        current_leaves += 1;

        frontier.push((left_idx, depth + 1));
        frontier.push((right_idx, depth + 1));
    }

    // Build BFOS DP inputs with exact serialized bit accounting for every internal node & leaf!
    let make_bfos_inputs = |use_distortion: bool, d_shift: i32| -> Vec<BfosNodeInput> {
        nodes
            .iter()
            .map(|nd| {
                let (left, right, int_bits) = match &nd.split {
                    Some(sp) => (
                        Some(sp.left),
                        Some(sp.right),
                        (sp.internal_header_bytes * 8) as f64,
                    ),
                    None => (None, None, 0.0),
                };
                let forbid_prune = if left.is_some() {
                    cfg.max_linf_tol
                        .is_some_and(|tol| nd.leaf_max_linf > tol)
                } else {
                    false
                };
                BfosNodeInput {
                    leaf_distortion: if use_distortion {
                        if d_shift > 0 {
                            scalbn_f64(nd.leaf_distortion_scaled, -d_shift)
                        } else {
                            nd.leaf_distortion_scaled
                        }
                    } else {
                        0.0
                    },
                    leaf_rate_bits: (nd.leaf_total_bytes * 8) as f64,
                    internal_rate_bits: int_bits,
                    left,
                    right,
                    forbid_prune,
                }
            })
            .collect()
    };

    let mut use_raw_fallback = false;
    let keep_split = if cfg.lossless {
        // Lossless mode: exact 0-ULP reconstruction at every leaf.
        if cfg.lambda > 0.0 {
            let inputs = make_bfos_inputs(true, bfos_d_shift);
            bfos_prune_dp(&inputs, 0, lambda_scaled)?.keep_split
        } else {
            // Pure exact bit-rate minimization via BFOS DP (J = R).
            let rate_inputs = make_bfos_inputs(false, 0);
            let rate_opt = bfos_prune_dp(&rate_inputs, 0, 1.0)?;

            // Check Shannon-floor / incompressible high-entropy fallback (Theorem 4.2):
            // If pure rate minimization collapses to K == 1 and data is NOT zero-variance and NOT
            // low-intrinsic-dimension structured, trigger 0x04 IncompressibleRawFallbackLeaf!
            let raw_fallback_bytes = 13usize + record_count * dims * p_bytes;
            let opt_tree_bytes = (rate_opt.total_rate_bits / 8.0) as usize;
            let target_leaves = (record_count / 150).clamp(32, 144);

            if rate_opt.leaf_count == 1 && nodes[0].leaf_residual_plan.zero_variance {
                // Class B3 constant tensor: keep single LEAF_ZERO_VARIANCE leaf!
                rate_opt.keep_split
            } else if opt_tree_bytes >= raw_fallback_bytes && global.eff_rank_ratio >= 0.72 {
                // Class B1/B2 incompressible full-rank noise: engage honest 0x04 raw fallback!
                use_raw_fallback = true;
                diagnostics.push(VuxDiagnostic {
                    code: VuxWarningCode::IncompressibleEntropyFloor,
                    node_id: 0,
                    metric_a: global.eff_rank_ratio,
                    metric_b: (opt_tree_bytes as f64) / (raw_fallback_bytes.max(1) as f64),
                });
                vec![false; nodes.len()]
            } else if rate_opt.leaf_count < target_leaves
                && record_count >= 512
                && global.eff_rank_ratio < 0.72
                && nodes.len() > 1
            {
                // Structured low-intrinsic-dimension dataset where pure-rate stopped at coarse
                // leaves (e.g. Class A3 axis-aligned): use dual-bracket geometric BFOS search to
                // find the minimum-byte pruned tree achieving `>= eff_target` fine spatial leaves
                // (~0.7%-1.5% of records per leaf) within a bounded byte budget!
                let spatial_inputs = make_bfos_inputs(true, 0);
                let full_res = bfos_prune_dp(&spatial_inputs, 0, 0.0)?;
                let eff_target = target_leaves.min(full_res.leaf_count);
                let byte_cap = (((opt_tree_bytes as f64) * 1.12)
                    .min((raw_fallback_bytes as f64) * 0.98))
                    * 8.0;

                let mut best_target_keep: Option<(f64, Vec<bool>)> = None;
                let mut best_cap_keep: (usize, f64, Vec<bool>) =
                    (rate_opt.leaf_count, rate_opt.total_rate_bits, rate_opt.keep_split);

                let mut record_cand = |res: &BfosPruneResult| {
                    if res.total_rate_bits <= byte_cap {
                        if res.leaf_count >= eff_target
                            && best_target_keep
                                .as_ref()
                                .is_none_or(|(r, _)| res.total_rate_bits < *r)
                        {
                            best_target_keep = Some((res.total_rate_bits, res.keep_split.clone()));
                        }
                        if res.leaf_count > best_cap_keep.0
                            || (res.leaf_count == best_cap_keep.0
                                && res.total_rate_bits < best_cap_keep.1)
                        {
                            best_cap_keep =
                                (res.leaf_count, res.total_rate_bits, res.keep_split.clone());
                        }
                    }
                };

                record_cand(&full_res);

                // Geometric sweep over lambda spanning 1e-15 .. 1e20 (fast O(|T_0|) DP),
                // bracketing BOTH the `eff_target` leaf crossing AND the `byte_cap` rate crossing.
                let mut lam = 1.0e-15f64;
                let mut prev_lam = 0.0f64;
                let mut prev_leaves = full_res.leaf_count;
                let mut prev_rate = full_res.total_rate_bits;
                let mut leaf_bracket: Option<(f64, f64)> = None;
                let mut rate_bracket: Option<(f64, f64)> = None;

                for _ in 0..200 {
                    let res = bfos_prune_dp(&spatial_inputs, 0, lam)?;
                    record_cand(&res);
                    if leaf_bracket.is_none()
                        && prev_leaves >= eff_target
                        && res.leaf_count < eff_target
                    {
                        leaf_bracket = Some((prev_lam, lam));
                    }
                    if rate_bracket.is_none()
                        && prev_rate > byte_cap
                        && res.total_rate_bits <= byte_cap
                    {
                        rate_bracket = Some((prev_lam, lam));
                    }
                    prev_lam = lam;
                    prev_leaves = res.leaf_count;
                    prev_rate = res.total_rate_bits;
                    if (leaf_bracket.is_some()
                        && (rate_bracket.is_some() || res.total_rate_bits <= byte_cap))
                        || res.leaf_count <= rate_opt.leaf_count
                        || lam > 1.0e20
                    {
                        break;
                    }
                    lam *= 1.5;
                }

                // Refine exact leaf-count crossing bracket `[lo, hi]` with 24 bisection steps.
                if let Some((mut lo, mut hi)) = leaf_bracket {
                    for _ in 0..24 {
                        let mid = 0.5 * (lo + hi);
                        let res = bfos_prune_dp(&spatial_inputs, 0, mid)?;
                        record_cand(&res);
                        if res.leaf_count >= eff_target {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                }
                // Refine exact byte-cap crossing bracket `[lo, hi]` with 24 bisection steps.
                if let Some((mut lo, mut hi)) = rate_bracket {
                    for _ in 0..24 {
                        let mid = 0.5 * (lo + hi);
                        let res = bfos_prune_dp(&spatial_inputs, 0, mid)?;
                        record_cand(&res);
                        if res.total_rate_bits > byte_cap {
                            lo = mid;
                        } else {
                            hi = mid;
                        }
                    }
                }

                if let Some((_, keep)) = best_target_keep {
                    keep
                } else {
                    best_cap_keep.2
                }
            } else {
                rate_opt.keep_split
            }
        }
    } else if let Some(target_rmse) = cfg.target_rmse {
        // Lossy bounded-RMSE mode: binary search largest lambda (smallest rate!) with RMSE <= target_rmse,
        // while strictly preserving hard `max_linf_tol` (`forbid_prune`) constraints!
        let inputs = make_bfos_inputs(true, 0);
        let mn = (record_count * dims) as f64;
        let target_d_scaled = if is_mixed_scale {
            mn * target_rmse * target_rmse
        } else {
            mn * (target_rmse * inv_s) * (target_rmse * inv_s)
        };

        let full_res = bfos_prune_dp(&inputs, 0, 0.0)?;
        let rate_only_inputs = make_bfos_inputs(false, 0);
        let min_rate_res = bfos_prune_dp(&rate_only_inputs, 0, 1.0)?;
        let min_rate_dist = eval_pruned_distortion(&nodes, &min_rate_res.keep_split, 0);

        if full_res.total_distortion > target_d_scaled {
            // Even full unpruned tree cannot beat target_rmse: return minimum-distortion tree.
            full_res.keep_split
        } else if !inputs[0].forbid_prune && nodes[0].leaf_distortion_scaled <= target_d_scaled {
            // Root leaf is allowed by max_linf_tol and satisfies target_rmse!
            vec![false; nodes.len()]
        } else if min_rate_dist <= target_d_scaled {
            // Even the maximally-pruned `forbid_prune`-respecting tree satisfies target_rmse!
            min_rate_res.keep_split
        } else {
            // Bracket upper lambda where distortion crosses target_d_scaled.
            let mut best_keep = full_res.keep_split;
            let mut lo = 0.0f64;
            let mut hi = (nodes[0].leaf_distortion_scaled / 8.0).max(1.0);
            let mut bracketed = false;
            for _ in 0..48 {
                let r = bfos_prune_dp(&inputs, 0, hi)?;
                if r.total_distortion > target_d_scaled {
                    bracketed = true;
                    break;
                }
                best_keep = r.keep_split;
                lo = hi;
                let next_hi = hi * 4.0;
                if !next_hi.is_finite() || next_hi > 1.0e200 {
                    break;
                }
                hi = next_hi;
            }
            if bracketed {
                for _ in 0..36 {
                    let mid = 0.5 * (lo + hi);
                    let r = bfos_prune_dp(&inputs, 0, mid)?;
                    if r.total_distortion <= target_d_scaled {
                        best_keep = r.keep_split;
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
            }
            best_keep
        }
    } else {
        // Lossy Lagrangian mode: direct BFOS DP at `cfg.lambda`.
        let inputs = make_bfos_inputs(true, bfos_d_shift);
        bfos_prune_dp(&inputs, 0, lambda_scaled)?.keep_split
    };

    // Ensure `floor_f64` and `ceil_f64` aren't unused if feature configs shift.
    let _ = (floor_f64(0.0), ceil_f64(0.0));

    Ok(BuiltDataBsp {
        global,
        nodes,
        keep_split,
        root: Some(0),
        use_raw_fallback,
        normal_q_bits,
        normalized_records: records,
    })
}

fn eval_pruned_distortion(nodes: &[DataBspNode], keep_split: &[bool], root: usize) -> f64 {
    let mut acc = 0.0;
    let mut stack = Vec::with_capacity(64);
    stack.push(root);
    while let Some(u) = stack.pop() {
        if keep_split[u]
            && let Some(sp) = &nodes[u].split
        {
            stack.push(sp.right);
            stack.push(sp.left);
        } else {
            acc += nodes[u].leaf_distortion_scaled;
        }
    }
    acc
}

fn pick_highest_distortion(frontier: &[(usize, u16)], nodes: &[DataBspNode]) -> Option<usize> {
    if frontier.is_empty() {
        return None;
    }
    let mut best_pos = 0usize;
    let mut best_d = nodes[frontier[0].0].leaf_distortion_scaled;
    for (pos, &(u, _)) in frontier.iter().enumerate().skip(1) {
        let d = nodes[u].leaf_distortion_scaled;
        if d > best_d {
            best_d = d;
            best_pos = pos;
        }
    }
    Some(best_pos)
}
