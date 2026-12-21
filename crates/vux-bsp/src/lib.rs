//! `vux-bsp` — Layer 1 Two-Tier Coupled BSP Engine:
//! - **Tier 1 (`data_bsp` + `vuxb`):** `N`-D Axis/Sparse-k/Oblique/Hybrid Data BSP with exact
//!   `O(|T_0|)` BFOS Dynamic Programming pruning, canonical `VUXB` v1.0 wire codec (0-ULP
//!   lossless & bounded-RMSE lossy), `DEF-P3-03` OOM-bomb hardening, and zero-decompression
//!   `O(h)` streaming queries (`query_point`, `query_range`, `query_knn`, `query_aggregate`).
//! - **Manifold Bridge (`stiefel`):** Rank-revealing One-Sided Jacobi thin SVD + Higham Padé(13)
//!   `O(N)` Stiefel geodesic evolution + pre-attentive visual channels (OKLCH cylinder,
//!   convex superquadrics, glyph vectors) + Venna & Kaski trustworthiness `T(k)`.
//! - **Tier 2 (`render_bsp_q30` + `render_bsp`):** Z-buffer-free 3D Render BSP with strictly
//!   iterative explicit-stack traversal (`MAX_RENDER_BSP_DEPTH = 64`, `<= 512 B` SRAM on Q30),
//!   mandatory Theorem 4.4 coplanar emission at `s_v(eye) == 0`, Two-Level Static + Dynamic
//!   60 FPS traversal, fast `O(K log K)` live Stiefel leaf rebuild, and non-capped convex
//!   portal ray intervals for curved 3D SDFs.
//!
//! Architectural guarantees:
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - Zero third-party dependencies (`core` + `vux-math` + optional `alloc`).
//! - Under `--no-default-features` (`feature = "f64"` OFF), compiles cleanly on bare-metal
//!   ARMv6-M (`thumbv6m-none-eabi`) with ZERO floats and ZERO heap allocations.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(feature = "alloc")]
extern crate alloc;

/// Hard maximum tree height enforced on both Tier 1 Data BSP encoding and `VUXB` decoding.
pub const MAX_DATA_BSP_DEPTH: u16 = 64;

/// Default decoded memory ceiling (`256 MiB`) defending against `LEAF_ZERO_VARIANCE` OOM bombs.
pub const DEFAULT_MAX_DECODE_ALLOC_BYTES: usize = 256 * 1024 * 1024;

pub mod render_bsp_q30;

#[cfg(feature = "f64")]
pub mod render_bsp;

#[cfg(all(feature = "alloc", feature = "f64"))]
pub mod data_bsp;

#[cfg(feature = "f64")]
pub mod vuxb;

#[cfg(all(feature = "alloc", feature = "f64"))]
pub mod stiefel;

#[cfg(all(feature = "alloc", feature = "splat"))]
pub mod vuxs;

// Unconditional zero-f64 zero-alloc Tier 2 Q30 exports.
pub use render_bsp_q30::{
    BspTraverseOrder, INVALID_NODE_IDX, INVALID_NODE_U16, MAX_RENDER_BSP_DEPTH, Plane3DQ30,
    RenderBspNodeQ30, RenderBspSliceQ30,
};

// Host `f64` zero-alloc Tier 2 & `VUXB` view exports.
#[cfg(feature = "f64")]
pub use render_bsp::{
    DynamicBspStats, DynamicSlab, MAX_PORTAL_DEPTH, Plane3D, PortalAperture, PortalInterval,
    RenderBspNode, RenderBspSlice, clip_ray_to_portal_planes, validate_portals,
};
#[cfg(feature = "f64")]
pub use vuxb::{
    COL_CODEC_CENTROID_XOR, COL_CODEC_CONST, COL_CODEC_DICT, COL_CODEC_RAW,
    COL_CODEC_SORTABLE_BITPACK, DataBspConfig, DataPrecision, DecodeBudget, FLAG_F64_PRECISION,
    FLAG_HAS_INTERNAL_AABB, FLAG_HAS_INTERNAL_CENTROID, FLAG_HAS_LEAF_COV,
    FLAG_HAS_LEAF_LOWRANK_COV, FLAG_HAS_SHA256_FOOTER, FLAG_HAS_STIEFEL_INIT,
    FLAG_INCOMPRESSIBLE_FALLBACK, FLAG_LOSSLESS, FLAGS_KNOWN_MASK, LEAF_CODEC_ADAPTIVE_COL, LEAF_FLAG_CODEC_MASK, LEAF_FLAG_HAS_ROW_IDS,
    LEAF_FLAG_RESERVED_MASK, LEAF_FLAG_ZERO_VARIANCE, MAX_COL_DICT_LEN, NODE_TAG_AXIS_ALIGNED,
    NODE_TAG_INCOMPRESSIBLE_RAW, NODE_TAG_LEAF, NODE_TAG_OBLIQUE_PCA, NODE_TAG_SPARSE_K,
    PointQueryHit, QueryStats, RESIDUAL_CODEC_ADAPTIVE_COL, RESIDUAL_CODEC_CENTROID_XOR,
    RESIDUAL_CODEC_NONE, RESIDUAL_CODEC_RAW_COLUMNAR, RESIDUAL_CODEC_SORTABLE_BITPACK,
    SplitPolicy, SplitStrategy, VUXB_HEADER_BYTES, VUXB_MAGIC_VERSION, VuxbHeader, VuxbView,
    f32_to_sortable_u32, f64_to_sortable_u64, sortable_u32_to_f32, sortable_u64_to_f64,
    zigzag_decode_u32, zigzag_decode_u64, zigzag_encode_u32, zigzag_encode_u64,
};

// Host `alloc + f64` Tier 1 builder, `VUXB` encoder/queries, Stiefel bridge & Tier 2 builder exports.
#[cfg(all(feature = "alloc", feature = "f64"))]
pub use data_bsp::{
    BfosNodeInput, BfosPruneResult, DatasetGlobalStats, WelfordColumnStats, bfos_prune_dp,
    welford_column_stats,
};
#[cfg(all(feature = "alloc", feature = "f64"))]
pub use render_bsp::{BspOcclusionBound, RenderBsp3D};
#[cfg(all(feature = "alloc", feature = "f64"))]
pub use stiefel::{ProjectedLeafVisual, StiefelFrame, trustworthiness_tk};
#[cfg(all(feature = "alloc", feature = "splat"))]
pub use stiefel::ProjectedLeafSplat;
#[cfg(all(feature = "alloc", feature = "f64"))]
pub use vuxb::{AggregateStats, LeafCellSummary, LeafLowrankCov, encode_vuxb};
#[cfg(all(feature = "alloc", feature = "splat"))]
pub use vuxs::{
    VUXS_HEADER_BYTES, VUXS_MAGIC_VERSION, VUXS_SPLAT_BYTES, VuxsHeader, VuxsView, encode_vuxs,
    point_in_frustum,
};
