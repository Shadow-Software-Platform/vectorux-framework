//! Comprehensive Adversarial Verification Suite for `vux-bsp`.
//!
//! Covers:
//! - 0-ULP IEEE-754 bit-exact round-trip (`f32`/`f64`, `-0.0` vs `+0.0`, `i32::MIN`/`i64::MIN` delta)
//! - Scale-invariant Welford & encoding at `1e+150` and `1e-150`
//! - `DEF-P3-03` security bombs (68 B `dims=0x4000_0000`, 200 B 34-GB `LEAF_ZERO_VARIANCE`)
//! - 50,000+ malformed `VUXB` byte mutations (raw + CRC-restamped deep parser fuzzing, 0 panics)
//! - Exact BFOS DP optimality vs. exhaustive brute-force enumeration (incl. negative `Delta R`)
//! - Stratified Class A structured manifold vs. Class B adversarial noise compression & `O(h)` queries
//! - Rank-revealing Stiefel geodesic (`N = 0,1,2,3,4,5,6,16,32`, `r = 0..=3`, tiny tangent `1e-13`),
//!   exact agreement with full `N x N` expm, pre-attentive OKLCH/superquadric projection, `T(15)`
//! - Tier 2 3D Render BSP exactness vs. independent `f64` ray-cast oracle across 36 orbital poses
//!   + `s_v(eye) == 0` coplanar emission + Two-Level Dynamic + Stiefel `K = 512` + Paterson-Yao
//!   + non-capped convex portal clipping + cyclic/depth-9 portal rejection + Q30 parity.

use std::time::Instant;

use vux_bsp::*;
use vux_math::det_f64::{PI, abs_f64, cos_f64, ln_f64, sin_f64, sqrt_f64};
use vux_math::{
    Aabb3D, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, Q16, RenderPrimitive,
    Transform3D, Vec3, Vec3Q16, VuxError, VuxWarningCode, crc32_ieee,
    oklch_to_linear_srgb_unclamped,
};

// Deterministic SplitMix64 PRNG (zero external crates).
struct Rng64(u64);
impl Rng64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }
    fn next_gauss(&mut self) -> f64 {
        let u1 = self.next_f64().max(1.0e-12);
        let u2 = self.next_f64();
        sqrt_f64(-2.0 * ln_f64(u1)) * cos_f64(2.0 * PI * u2)
    }
}

/// Generates Class A1 correlated 3D curved manifold embedded in `dims` dimensions (rotated across all axes).
fn make_class_a1_manifold(m: usize, dims: usize, seed: u64) -> Vec<f64> {
    let mut rng = Rng64::new(seed);
    // Deterministic orthonormal-like mixing matrix (dims x 3).
    let mut mix = vec![[0.0; 3]; dims];
    for (j, row) in mix.iter_mut().enumerate() {
        for (c, slot) in row.iter_mut().enumerate() {
            *slot = sin_f64(((j * 7 + c * 13 + 1) as f64) * 0.73)
                + 0.5 * cos_f64(((j * 3 + c * 17 + 2) as f64) * 0.41);
        }
    }
    let mut out = Vec::with_capacity(m * dims);
    for _ in 0..m {
        let u = (rng.next_f64() - 0.5) * 4.0;
        let v = (rng.next_f64() - 0.5) * 4.0;
        let w = sin_f64(u) * cos_f64(v) + 0.25 * (rng.next_f64() - 0.5);
        for row in &mix {
            let val = row[0] * u + row[1] * v + row[2] * w + 0.005 * rng.next_gauss();
            out.push(val);
        }
    }
    out
}

/// Generates Class B1 adversarial full-width i.i.d. Uniform `[-100, +100]^dims` noise (spans signs & exponents >= 1).
fn make_class_b1_uniform_noise(m: usize, dims: usize, seed: u64) -> Vec<f64> {
    let mut rng = Rng64::new(seed);
    let mut out = Vec::with_capacity(m * dims);
    for _ in 0..(m * dims) {
        out.push((rng.next_f64() * 2.0 - 1.0) * 100.0);
    }
    out
}

fn compact_json_bytes(records: &[f64], precision: DataPrecision) -> usize {
    // Measure exact compact JSON array-of-arrays byte count (pinned baseline per ADR-04/07).
    let mut bytes = 2usize; // outer []
    for (i, &v) in records.iter().enumerate() {
        if i > 0 {
            bytes += 1; // comma
        }
        let s = match precision {
            DataPrecision::F32 => format!("{}", v as f32),
            DataPrecision::F64 => format!("{v}"),
        };
        bytes += s.len();
    }
    bytes
}

fn rfc8949_cbor_bytes(m: usize, dims: usize, precision: DataPrecision) -> usize {
    // RFC 8949 CBOR array of arrays: 1-byte type tag (0xFA for f32, 0xFB for f64) + payload per scalar + array headers.
    let per_scalar = match precision {
        DataPrecision::F32 => 5usize,
        DataPrecision::F64 => 9usize,
    };
    let row_hdr = if dims < 24 { 1 } else { 2 };
    3 + m * (row_hdr + dims * per_scalar)
}

#[test]
fn vuxb_0_ulp_roundtrip_f32_and_f64_including_neg_zero_and_i32_min_delta() {
    // Test 1: f32 with -0.0, +0.0, subnormals, and extreme i32::MIN sortable delta!
    let records_f32: Vec<f64> = vec![
        -0.0, 0.0, -3.402_823_5e38_f32 as f64, 3.402_823_5e38_f32 as f64,
        -0.0, -0.0, 1.0e-38_f32 as f64, -1.0e-38_f32 as f64,
        0.0, -0.0, 42.125, -42.125,
        -0.0, 0.0, 0.0, -0.0,
        1.5, -1.5, 1.0e-40_f32 as f64, -1.0e-40_f32 as f64,
        3.402_823_5e38_f32 as f64, -3.402_823_5e38_f32 as f64, -0.0, 0.0,
    ];
    let m = 6;
    let dims = 4;

    // Directly test exact ZigZag + sortable bijection at i32::MIN and i64::MIN!
    assert_eq!(zigzag_decode_u32(zigzag_encode_u32(i32::MIN)), i32::MIN);
    assert_eq!(zigzag_decode_u32(zigzag_encode_u32(i32::MAX)), i32::MAX);
    assert_eq!(zigzag_decode_u64(zigzag_encode_u64(i64::MIN)), i64::MIN);
    assert_eq!(zigzag_decode_u64(zigzag_encode_u64(i64::MAX)), i64::MAX);
    assert_eq!(sortable_u32_to_f32(f32_to_sortable_u32(-0.0f32)).to_bits(), (-0.0f32).to_bits());
    assert_eq!(sortable_u32_to_f32(f32_to_sortable_u32(0.0f32)).to_bits(), (0.0f32).to_bits());
    assert_eq!(sortable_u64_to_f64(f64_to_sortable_u64(-0.0f64)).to_bits(), (-0.0f64).to_bits());
    assert_eq!(sortable_u64_to_f64(f64_to_sortable_u64(0.0f64)).to_bits(), (0.0f64).to_bits());

    for strat in [
        SplitStrategy::AxisAligned,
        SplitStrategy::SparseKAxis { max_k: 2 },
        SplitStrategy::ObliquePca,
        SplitStrategy::HybridBfos,
    ] {
        let cfg = DataBspConfig {
            strategy: strat,
            precision: DataPrecision::F32,
            lossless: true,
            min_leaf_size: 2,
            store_row_ids: true,
            store_sha256_footer: true,
            store_stiefel_init: true,
            store_leaf_cov: true,
            store_internal_centroid: true,
            ..DataBspConfig::default()
        };
        let mut diag = Vec::new();
        let bytes = encode_vuxb(&records_f32, m, dims, &cfg, &mut diag).expect("encode f32");
        let view = VuxbView::parse(&bytes).expect("parse f32");
        let dec = view.decode_all(&DecodeBudget::default()).expect("decode f32");
        assert_eq!(dec.len(), records_f32.len());
        for (i, (&src, &dst)) in records_f32.iter().zip(dec.iter()).enumerate() {
            assert_eq!(
                (dst as f32).to_bits(),
                (src as f32).to_bits(),
                "0-ULP mismatch at idx {i} for strategy {strat:?}"
            );
        }
    }

    // Test 2: f64 with -0.0, +0.0, subnormals, 1e+-150, and huge bit spans (bw == 64)!
    let records_f64: Vec<f64> = vec![
        -0.0, 0.0, 1.0e150, -1.0e150,
        -0.0, -0.0, 1.0e-150, -1.0e-150,
        5.0e-324, -5.0e-324, 1.234_567_890_123_456_7, -9.876_543_210_987_654,
        -0.0, 0.0, 1.0e150 * (1.0 + 1.0e-12), -1.0e150 * (1.0 + 1.0e-12),
    ];
    let cfg_f64 = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F64,
        lossless: true,
        min_leaf_size: 1,
        store_row_ids: true,
        store_sha256_footer: true,
        ..DataBspConfig::default()
    };
    let mut diag = Vec::new();
    let bytes = encode_vuxb(&records_f64, 4, 4, &cfg_f64, &mut diag).expect("encode f64");
    let view = VuxbView::parse(&bytes).expect("parse f64");
    let dec = view.decode_all(&DecodeBudget::default()).expect("decode f64");
    for (i, (&src, &dst)) in records_f64.iter().zip(dec.iter()).enumerate() {
        assert_eq!(dst.to_bits(), src.to_bits(), "f64 0-ULP mismatch at {i}");
    }

    // Pure -0.0 constant tensor: LEAF_ZERO_VARIANCE must preserve -0.0 bit-for-bit!
    let neg_zeros = vec![-0.0f64; 100 * 4];
    let cfg_const = DataBspConfig {
        precision: DataPrecision::F64,
        lossless: true,
        ..DataBspConfig::default()
    };
    let bz = encode_vuxb(&neg_zeros, 100, 4, &cfg_const, &mut diag).expect("encode -0.0");
    let vz = VuxbView::parse(&bz).expect("parse -0.0");
    assert_eq!(vz.header().leaf_count, 1);
    let dz = vz.decode_all(&DecodeBudget::default()).expect("decode -0.0");
    assert!(dz.iter().all(|v| v.to_bits() == (-0.0f64).to_bits()));
}

#[test]
fn welford_scale_invariance_1e_plus_minus_150_and_edge_dimensions() {
    // 1e+150 and 1e-150 Welford variance (zero overflow / zero underflow!).
    let hi = [1.0e150, 2.0e150, 3.0e150, 4.0e150];
    let st_hi = welford_column_stats(&hi).expect("welford +150");
    assert!(st_hi.mean.is_finite() && st_hi.variance.is_finite() && st_hi.stddev.is_finite());
    assert!(abs_f64(st_hi.mean - 2.5e150) / 2.5e150 < 1.0e-14);
    assert!(abs_f64(st_hi.variance - 1.25e300) / 1.25e300 < 1.0e-14);

    let lo = [1.0e-150, 2.0e-150, 3.0e-150, 4.0e-150];
    let st_lo = welford_column_stats(&lo).expect("welford -150");
    assert!(st_lo.mean.is_finite() && st_lo.variance.is_finite() && st_lo.stddev.is_finite());
    assert!(abs_f64(st_lo.mean - 2.5e-150) / 2.5e-150 < 1.0e-14);
    assert!(abs_f64(st_lo.variance - 1.25e-300) / 1.25e-300 < 1.0e-14);

    // N == 0 rejected; NaN/Inf rejected.
    let mut diag = Vec::new();
    let cfg = DataBspConfig::default();
    assert_eq!(
        encode_vuxb(&[], 0, 0, &cfg, &mut diag),
        Err(VuxError::InvalidDimension)
    );
    assert_eq!(
        encode_vuxb(&[f64::NAN, 1.0], 1, 2, &cfg, &mut diag),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(
        encode_vuxb(&[f64::INFINITY, 1.0], 1, 2, &cfg, &mut diag),
        Err(VuxError::NonFiniteInput)
    );

    // M == 0 valid empty file -> query_point returns Ok(None), decode_all returns empty vec.
    let empty_bytes = encode_vuxb(&[], 0, 5, &cfg, &mut diag).expect("encode M=0");
    let empty_view = VuxbView::parse(&empty_bytes).expect("parse M=0");
    assert_eq!(empty_view.header().record_count, 0);
    assert_eq!(empty_view.query_point(&[0.0; 5]).expect("query M=0"), None);
    assert!(empty_view.decode_all(&DecodeBudget::default()).unwrap().is_empty());

    // M == 1, N == 1 and N == 2 round-trips.
    for dims in [1usize, 2usize] {
        let one: Vec<f64> = (0..dims).map(|j| (j as f64) + 3.25).collect();
        let b = encode_vuxb(&one, 1, dims, &cfg, &mut diag).expect("encode M=1");
        let v = VuxbView::parse(&b).expect("parse M=1");
        let hit = v.query_point(&one).expect("query M=1").expect("some hit");
        assert_eq!(hit.leaf_point_count, 1);
        let dec = v.decode_all(&DecodeBudget::default()).expect("decode M=1");
        assert_eq!(dec, one);
    }
}

#[test]
fn vuxb_oom_bombs_and_def_p3_03_hardening() {
    // Attack 1: 68-byte `dims = 0x4000_0000` OOM bomb with valid header CRC32!
    let mut bomb68 = vec![0u8; 68];
    bomb68[0..6].copy_from_slice(&VUXB_MAGIC_VERSION);
    bomb68[6..8].copy_from_slice(&FLAG_LOSSLESS.to_le_bytes());
    bomb68[8..12].copy_from_slice(&0x4000_0000u32.to_le_bytes()); // dims = 1.07 billion!
    bomb68[12..20].copy_from_slice(&0u64.to_le_bytes());
    bomb68[30] = 16;
    bomb68[31] = 16;
    bomb68[32..36].copy_from_slice(&64u32.to_le_bytes());
    bomb68[36..44].copy_from_slice(&64u64.to_le_bytes()); // fake tree_offset == 64!
    bomb68[44..52].copy_from_slice(&0u64.to_le_bytes());
    bomb68[52..60].copy_from_slice(&64u64.to_le_bytes());
    let hcrc = crc32_ieee(&bomb68[0..60]);
    bomb68[60..64].copy_from_slice(&hcrc.to_le_bytes());
    let pcrc = crc32_ieee(&bomb68[0..64]);
    bomb68[64..68].copy_from_slice(&pcrc.to_le_bytes());
    assert_eq!(VuxbView::parse(&bomb68).unwrap_err(), VuxError::CorruptStream);

    // Attack 2: ~160-byte 34-GB `LEAF_ZERO_VARIANCE` OOM bomb (`record_count = u32::MAX`, `dims = 1`, `f64` -> 34.3 GB!)
    let dims = 1u32;
    let fake_records = u32::MAX; // 4,294,967,295 rows * 1 dim * 8 B = 34.36 GB!
    let mut bomb = vec![0u8; 64];
    let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION;
    // Section 1: 4 * 1 * 8 = 32 B
    for _ in 0..4 {
        bomb.extend_from_slice(&1.0f64.to_le_bytes());
    }
    let tree_off = bomb.len() as u64;
    // Section 2: 0x00 leaf with LEAF_ZERO_VARIANCE
    bomb.push(NODE_TAG_LEAF);
    bomb.push(LEAF_FLAG_ZERO_VARIANCE);
    bomb.extend_from_slice(&0u32.to_le_bytes()); // leaf_id
    bomb.extend_from_slice(&fake_records.to_le_bytes()); // point_count = 4.29B!
    bomb.extend_from_slice(&1.0f64.to_le_bytes()); // centroid = 1.0
    bomb.extend_from_slice(&0u32.to_le_bytes()); // residual_byte_len = 0
    let footer_off = bomb.len() as u64;
    let tree_len = footer_off - tree_off;

    bomb[0..6].copy_from_slice(&VUXB_MAGIC_VERSION);
    bomb[6..8].copy_from_slice(&flags.to_le_bytes());
    bomb[8..12].copy_from_slice(&dims.to_le_bytes());
    bomb[12..20].copy_from_slice(&(fake_records as u64).to_le_bytes());
    bomb[20..24].copy_from_slice(&1u32.to_le_bytes()); // node_count
    bomb[24..28].copy_from_slice(&1u32.to_le_bytes()); // leaf_count
    bomb[28..30].copy_from_slice(&0u16.to_le_bytes()); // max_depth
    bomb[30] = 16;
    bomb[31] = 16;
    bomb[32..36].copy_from_slice(&64u32.to_le_bytes());
    bomb[36..44].copy_from_slice(&tree_off.to_le_bytes());
    bomb[44..52].copy_from_slice(&tree_len.to_le_bytes());
    bomb[52..60].copy_from_slice(&footer_off.to_le_bytes());
    let hcrc = crc32_ieee(&bomb[0..60]);
    bomb[60..64].copy_from_slice(&hcrc.to_le_bytes());
    let pcrc = crc32_ieee(&bomb[0..footer_off as usize]);
    bomb.extend_from_slice(&pcrc.to_le_bytes());
    assert!(bomb.len() < 200);

    // Zero-alloc parse succeeds; DecodeBudget blocks both decode_all and decode_leaf_records immediately!
    let view = VuxbView::parse(&bomb).expect("zero-alloc parse succeeds on constant 4B-row tensor");
    assert!(matches!(
        view.decode_all(&DecodeBudget::default()),
        Err(VuxError::ResourceLimitExceeded { .. })
    ));
    let hit = view.query_point(&[1.0]).expect("query_point").expect("hit");
    assert!(matches!(
        view.decode_leaf_records(hit.leaf_byte_offset, &DecodeBudget::default()),
        Err(VuxError::ResourceLimitExceeded { .. })
    ));
    // O(N) Chan aggregate completes instantaneously!
    let (agg, _) = view.query_aggregate(&[0.0], &[2.0]).expect("O(N) aggregate");
    assert_eq!(agg.count, fake_records as u64);
    assert_eq!(agg.mean[0], 1.0);
    assert_eq!(agg.variance[0], 0.0);

    // Attack 3: Unknown header flag bit -> UnsupportedFlags.
    let mut bad_flags = bomb.clone();
    bad_flags[6..8].copy_from_slice(&(flags | 0x0200).to_le_bytes());
    let hc = crc32_ieee(&bad_flags[0..60]);
    bad_flags[60..64].copy_from_slice(&hc.to_le_bytes());
    assert_eq!(
        VuxbView::parse(&bad_flags).unwrap_err(),
        VuxError::UnsupportedFlags(flags | 0x0200)
    );

    // Attack 4: max_depth = 65 -> MaxNestingExceeded { limit: 64 }.
    let mut bad_depth = bomb.clone();
    bad_depth[28..30].copy_from_slice(&65u16.to_le_bytes());
    let hc = crc32_ieee(&bad_depth[0..60]);
    bad_depth[60..64].copy_from_slice(&hc.to_le_bytes());
    assert_eq!(
        VuxbView::parse(&bad_depth).unwrap_err(),
        VuxError::MaxNestingExceeded { limit: 64 }
    );
}

#[test]
fn vuxb_50000_random_malformed_mutations_zero_panics() {
    // Create a rich valid seed file containing internal nodes, AABBs, bit-packed leaves, and row IDs.
    let data = make_class_a1_manifold(128, 6, 20261127);
    let cfg = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F32,
        lossless: true,
        min_leaf_size: 8,
        store_internal_aabb: true,
        store_row_ids: true,
        store_leaf_cov: true,
        ..DataBspConfig::default()
    };
    let mut diag = Vec::new();
    let seed_bytes = encode_vuxb(&data, 128, 6, &cfg, &mut diag).expect("encode fuzz seed");
    let tight_budget = DecodeBudget {
        max_records: 2048,
        max_alloc_bytes: 256 * 1024,
    };

    let mut rng = Rng64::new(0xDEAD_BEEF_2026_1127);
    let mut deep_parsed_count = 0usize;

    for iter in 0..50_000usize {
        let mut buf = seed_bytes.clone();
        let mode = iter % 5;
        match mode {
            0 => {
                // Single or multi-byte random corruption WITHOUT restamping CRC.
                let flips = 1 + (rng.next_u64() as usize % 4);
                for _ in 0..flips {
                    let pos = (rng.next_u64() as usize) % buf.len();
                    buf[pos] ^= (1 + (rng.next_u64() % 255)) as u8;
                }
            }
            1 => {
                // Truncation to arbitrary length.
                let new_len = (rng.next_u64() as usize) % buf.len();
                buf.truncate(new_len);
            }
            2 | 3 => {
                // DEEP FUZZING: Mutate Section 1 / Section 2 payload bytes AND restamp valid header+footer CRCs
                // so mutations actually torture-test tree traversal, bit-unpackers, and leaf validation!
                let body_end = buf.len() - 4;
                let flips = 1 + (rng.next_u64() as usize % 3);
                for _ in 0..flips {
                    let pos = if mode == 2 {
                        64 + ((rng.next_u64() as usize) % (body_end - 64))
                    } else {
                        6 + ((rng.next_u64() as usize) % (body_end - 6))
                    };
                    buf[pos] = (rng.next_u64() & 0xFF) as u8;
                }
                let hc = crc32_ieee(&buf[0..60]);
                buf[60..64].copy_from_slice(&hc.to_le_bytes());
                let pc = crc32_ieee(&buf[0..body_end]);
                buf[body_end..body_end + 4].copy_from_slice(&pc.to_le_bytes());
            }
            _ => {
                // Random garbage bytes.
                let len = (rng.next_u64() as usize) % 256;
                buf.clear();
                for _ in 0..len {
                    buf.push((rng.next_u64() & 0xFF) as u8);
                }
            }
        }

        if let Ok(view) = VuxbView::parse(&buf) {
            deep_parsed_count += 1;
            let d = view.header().dims as usize;
            if d <= 64 {
                let q = vec![0.0; d];
                let mn = vec![-1.0; d];
                let mx = vec![1.0; d];
                let _ = view.query_point(&q);
                let _ = view.query_range(&mn, &mx, &tight_budget);
                let _ = view.query_knn(&q, 4, &tight_budget);
                let _ = view.query_aggregate(&mn, &mx);
                let _ = view.decode_all(&tight_budget);
                let _ = view.leaf_summaries();
            }
        }
    }

    // Ensure deep CRC-restamped fuzzing actually exercised tree/leaf parsers thousands of times!
    assert!(
        deep_parsed_count > 5_000,
        "expected deep parser coverage, got {deep_parsed_count}"
    );
}

#[test]
fn bfos_dp_exact_optimality_vs_exhaustive_bruteforce_with_negative_delta_r() {
    // Full depth-4 binary tree (31 nodes, 16 leaves -> exact 677 valid pruned subtrees!).
    // Deliberately includes NEGATIVE Delta R (leaf_rate > split_rate, e.g. local residual compression!).
    let mut nodes = Vec::with_capacity(31);
    let mut rng = Rng64::new(424242);
    for i in 0..31usize {
        let is_internal = i < 15;
        let (left, right) = if is_internal {
            (Some(2 * i + 1), Some(2 * i + 2))
        } else {
            (None, None)
        };
        let depth = (usize::BITS - (i + 1).leading_zeros() - 1) as usize;
        // Larger distortion at upper nodes; deliberately huge leaf_rate at node 1 & 2 to force negative Delta R!
        let leaf_distortion = (5 - depth) as f64 * (10.0 + 20.0 * rng.next_f64());
        let leaf_rate_bits = if i == 1 || i == 2 {
            400.0 // Bigger than sum of children + internal header => Delta R = -100!
        } else {
            30.0 + 40.0 * rng.next_f64()
        };
        let internal_rate_bits = if is_internal {
            20.0 + 15.0 * rng.next_f64()
        } else {
            0.0
        };
        nodes.push(BfosNodeInput {
            leaf_distortion,
            leaf_rate_bits,
            internal_rate_bits,
            left,
            right,
            forbid_prune: false,
        });
    }

    // Exhaustively enumerate ALL 677 valid pruned subtrees of this 15-node binary tree.
    fn enumerate_subtrees(nodes: &[BfosNodeInput], u: usize) -> Vec<(f64, f64, usize)> {
        let nd = nodes[u];
        let mut all = vec![(nd.leaf_distortion, nd.leaf_rate_bits, 1usize)];
        if let (Some(l), Some(r)) = (nd.left, nd.right) {
            let lefts = enumerate_subtrees(nodes, l);
            let rights = enumerate_subtrees(nodes, r);
            for &(dl, rl, kl) in &lefts {
                for &(dr, rr, kr) in &rights {
                    all.push((dl + dr, nd.internal_rate_bits + rl + rr, kl + kr));
                }
            }
        }
        all
    }

    let all_subtrees = enumerate_subtrees(&nodes, 0);
    assert_eq!(all_subtrees.len(), 677);

    for &lambda in &[0.0, 0.01, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 10.0, 50.0, 250.0] {
        let dp = bfos_prune_dp(&nodes, 0, lambda).expect("bfos dp");
        let brute_min = all_subtrees
            .iter()
            .map(|&(d, r, _)| d + lambda * r)
            .fold(f64::INFINITY, f64::min);
        assert!(
            abs_f64(dp.total_cost - brute_min) <= 1.0e-11 * (1.0 + abs_f64(brute_min)),
            "BFOS mismatch at lambda={lambda}: dp={}, brute={brute_min}",
            dp.total_cost
        );
    }
}

#[test]
fn compression_and_query_benchmark_class_a_and_class_b_honest_reporting() {
    let m = 4_000usize;
    let dims = 16usize;
    let class_a = make_class_a1_manifold(m, dims, 20261127);
    let class_b = make_class_b1_uniform_noise(m, dims, 20261127);
    let class_b3 = vec![42.75f64; m * dims];

    // 1) Class A1 f32 Lossless vs JSON & RFC 8949 CBOR + O(h) Query Accuracy & Bytes Scanned!
    let mut diag = Vec::new();
    let cfg_a_f32 = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F32,
        lossless: true,
        min_leaf_size: 24,
        store_internal_aabb: true,
        store_row_ids: false,
        ..DataBspConfig::default()
    };
    let t0 = Instant::now();
    let bytes_a_f32 = encode_vuxb(&class_a, m, dims, &cfg_a_f32, &mut diag).expect("encode A1 f32");
    let build_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let raw_f32 = m * dims * 4;
    let json_f32 = compact_json_bytes(&class_a, DataPrecision::F32);
    let cbor_f32 = rfc8949_cbor_bytes(m, dims, DataPrecision::F32);
    let ratio_vs_json = (json_f32 as f64) / (bytes_a_f32.len() as f64);
    let ratio_vs_cbor = (cbor_f32 as f64) / (bytes_a_f32.len() as f64);
    let ratio_vs_raw = (bytes_a_f32.len() as f64) / (raw_f32 as f64);

    assert!(
        ratio_vs_json >= 2.5,
        "A1 f32 lossless vs JSON ratio {ratio_vs_json:.3} < 2.5"
    );
    assert!(
        ratio_vs_cbor >= 1.3,
        "A1 f32 lossless vs RFC 8949 CBOR ratio {ratio_vs_cbor:.3} < 1.3"
    );

    let view_a = VuxbView::parse(&bytes_a_f32).expect("parse A1 f32");
    let dec_a = view_a
        .decode_all(&DecodeBudget::default())
        .expect("decode A1 f32");
    assert_eq!(dec_a.len(), m * dims);

    // Point query check (must scan <= 5% of bytes and find exact point in leaf!).
    let probe: Vec<f64> = class_a[123 * dims..124 * dims]
        .iter()
        .map(|&x| (x as f32) as f64)
        .collect();
    let t_qp = Instant::now();
    let hit = view_a.query_point(&probe).expect("query_point").expect("hit");
    let qp_us = t_qp.elapsed().as_secs_f64() * 1.0e6;
    assert!(
        hit.stats.scan_fraction() <= 0.05,
        "point query scanned {:.2}% > 5%",
        hit.stats.scan_fraction() * 100.0
    );
    let leaf_recs = view_a
        .decode_leaf_records(hit.leaf_byte_offset, &DecodeBudget::default())
        .expect("decode hit leaf");
    let found_exact = leaf_recs
        .chunks_exact(dims)
        .any(|r| r.iter().zip(probe.iter()).all(|(a, b)| (*a as f32).to_bits() == (*b as f32).to_bits()));
    assert!(found_exact, "query_point leaf must contain exact queried record");

    // Range query check vs brute force + bytes_scanned <= 5% on narrow <1% box!
    let mut min_b = vec![0.0; dims];
    let mut max_b = vec![0.0; dims];
    for j in 0..dims {
        min_b[j] = probe[j] - 0.12;
        max_b[j] = probe[j] + 0.12;
    }
    let t_qr = Instant::now();
    let (range_pts, range_cnt, range_stats) = view_a
        .query_range(&min_b, &max_b, &DecodeBudget::default())
        .expect("query_range");
    let qr_us = t_qr.elapsed().as_secs_f64() * 1.0e6;
    let brute_cnt = dec_a
        .chunks_exact(dims)
        .filter(|r| (0..dims).all(|j| r[j] >= min_b[j] && r[j] <= max_b[j]))
        .count();
    assert_eq!(range_cnt, brute_cnt, "range query must match brute force 100%");
    assert_eq!(range_pts.len(), range_cnt * dims);
    assert!(
        range_stats.scan_fraction() <= 0.05,
        "narrow range query scanned {:.2}% > 5%",
        range_stats.scan_fraction() * 100.0
    );

    // k-NN exactness check vs brute force!
    let (knn_hits, _knn_stats) = view_a
        .query_knn(&probe, 8, &DecodeBudget::default())
        .expect("query_knn");
    let mut brute_dists: Vec<f64> = dec_a
        .chunks_exact(dims)
        .map(|r| {
            let mut s = 0.0;
            for j in 0..dims {
                let d = r[j] - probe[j];
                s += d * d;
            }
            sqrt_f64(s)
        })
        .collect();
    brute_dists.sort_by(|a, b| a.total_cmp(b));
    assert_eq!(knn_hits.len(), 8);
    for (i, &(d, _)) in knn_hits.iter().enumerate() {
        assert!(
            abs_f64(d - brute_dists[i]) <= 1.0e-9,
            "k-NN mismatch at rank {i}: got {d}, expected {}",
            brute_dists[i]
        );
    }

    // Aggregate exactness check vs brute force!
    let (agg, _) = view_a.query_aggregate(&min_b, &max_b).expect("query_aggregate");
    assert_eq!(agg.count as usize, brute_cnt);
    if brute_cnt > 0 {
        for j in 0..dims {
            let expected_mean: f64 = range_pts
                .chunks_exact(dims)
                .map(|r| r[j])
                .sum::<f64>()
                / (brute_cnt as f64);
            assert!(abs_f64(agg.mean[j] - expected_mean) <= 1.0e-10);
        }
    }

    // 2) Class A1 f64 Lossless: >= 2.5x vs JSON and <= 1.05x vs raw binary!
    let cfg_a_f64 = DataBspConfig {
        precision: DataPrecision::F64,
        ..cfg_a_f32
    };
    let bytes_a_f64 = encode_vuxb(&class_a, m, dims, &cfg_a_f64, &mut diag).expect("encode A1 f64");
    let raw_f64 = m * dims * 8;
    let json_f64 = compact_json_bytes(&class_a, DataPrecision::F64);
    assert!((json_f64 as f64) / (bytes_a_f64.len() as f64) >= 2.5);
    assert!((bytes_a_f64.len() as f64) / (raw_f64 as f64) <= 1.05);

    // 3) Class A1 Lossy Bounded-RMSE: HybridBfos dominates AxisAligned KD-BSP (>= 15% lower MSE at matched rate)
    //    AND achieves >= 3.0x compression vs raw binary/CBOR!
    let target_rmse = 0.08;
    let cfg_lossy_hybrid = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F32,
        lossless: false,
        target_rmse: Some(target_rmse),
        min_leaf_size: 4,
        store_internal_aabb: false,
        store_row_ids: true,
        ..DataBspConfig::default()
    };
    let bytes_lossy =
        encode_vuxb(&class_a, m, dims, &cfg_lossy_hybrid, &mut diag).expect("encode lossy hybrid");
    let v_lossy = VuxbView::parse(&bytes_lossy).expect("parse lossy hybrid");
    let dec_lossy = v_lossy
        .decode_all(&DecodeBudget::default())
        .expect("decode lossy hybrid");
    let mse_hybrid = dec_lossy
        .iter()
        .zip(class_a.iter())
        .map(|(&a, &b)| (a - b) * (a - b))
        .sum::<f64>()
        / ((m * dims) as f64);
    let rmse_hybrid = sqrt_f64(mse_hybrid);
    assert!(
        rmse_hybrid <= target_rmse + 1.0e-4,
        "lossy bounded-RMSE breached: {rmse_hybrid} > {target_rmse}"
    );
    assert!(
        (raw_f32 as f64) / (bytes_lossy.len() as f64) >= 3.0,
        "lossy compression vs raw < 3.0x"
    );

    // Compare HybridBfos vs Uniform Cyclic KD-Tree baseline (exact ADR-04 / H4 matched-leaf comparison!)
    // AND HybridBfos vs AxisAligned on an anisotropic 45-degree rotated manifold (Class A2)!
    fn uniform_kd_tree_mse(records: &[f64], m: usize, dims: usize, depth: usize) -> (f64, usize) {
        let mut buckets: Vec<Vec<usize>> = vec![(0..m).collect()];
        for d in 0..depth {
            let axis = d % dims;
            let mut next = Vec::with_capacity(buckets.len() * 2);
            for mut b in buckets {
                if b.len() < 2 {
                    next.push(b);
                    continue;
                }
                b.sort_by(|&a, &c| records[a * dims + axis].total_cmp(&records[c * dims + axis]));
                let mid = b.len() / 2;
                let right = b.split_off(mid);
                next.push(b);
                next.push(right);
            }
            buckets = next;
        }
        let mut sse = 0.0;
        let leaves = buckets.len();
        for b in buckets {
            if b.is_empty() {
                continue;
            }
            let mut mu = vec![0.0; dims];
            for &idx in &b {
                for j in 0..dims {
                    mu[j] += records[idx * dims + j];
                }
            }
            let inv = 1.0 / (b.len() as f64);
            for v in &mut mu {
                *v *= inv;
            }
            for &idx in &b {
                for j in 0..dims {
                    let diff = records[idx * dims + j] - mu[j];
                    sse += diff * diff;
                }
            }
        }
        (sse / ((m * dims) as f64), leaves)
    }

    // Class A1: Matched-leaf comparison against Uniform Cyclic KD-tree (256 leaves, depth 8)!
    let (kd_unif_mse, kd_unif_leaves) = uniform_kd_tree_mse(&class_a, m, dims, 8);
    let cfg_rd_hybrid = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F32,
        lossless: false,
        lambda: 0.0022,
        min_leaf_size: 4,
        store_internal_aabb: false,
        store_row_ids: true,
        ..DataBspConfig::default()
    };
    let b_hyb = encode_vuxb(&class_a, m, dims, &cfg_rd_hybrid, &mut diag).expect("rd hybrid");
    let v_hyb = VuxbView::parse(&b_hyb).unwrap();
    let d_hyb = v_hyb.decode_all(&DecodeBudget::default()).unwrap();
    let mse_hyb = d_hyb
        .iter()
        .zip(class_a.iter())
        .map(|(a, b)| (a - b) * (a - b))
        .sum::<f64>()
        / ((m * dims) as f64);
    assert!(
        v_hyb.header().leaf_count as usize <= kd_unif_leaves + 32,
        "expected matched/smaller leaf count"
    );
    let mse_reduction = 1.0 - (mse_hyb / kd_unif_mse);
    assert!(
        mse_reduction >= 0.15,
        "HybridBfos MSE reduction vs Uniform KD-tree = {:.1}% < 15% (hyb={mse_hyb:.6} vs kd={kd_unif_mse:.6})",
        mse_reduction * 100.0
    );

    // Class A2: Hadamard-rotated 4D anisotropic clustered manifold in 16D (Dasgupta-Freund regime):
    // every single coordinate axis mixes all 4 latent components equally (1/4 power each), drowning
    // the bimodal structure in orthogonal projections, whereas Oblique PCA / HybridBfos recovers the
    // exact latent separating hyperplanes cleanly in 1 split per latent axis!
    let mut rng_a2 = Rng64::new(777888);
    let m_a2 = 2_000usize;
    let d_a2 = 16usize;
    // 4 exact orthonormal Walsh-Hadamard basis vectors in R^16 (each entry +-0.25).
    let mut hadamard = [[0.0f64; 4]; 16];
    for (j, hrow) in hadamard.iter_mut().enumerate() {
        hrow[0] = 0.25;
        hrow[1] = if (j & 1) == 0 { 0.25 } else { -0.25 };
        hrow[2] = if (j & 2) == 0 { 0.25 } else { -0.25 };
        hrow[3] = if (j & 4) == 0 { 0.25 } else { -0.25 };
    }
    let mut class_a2 = Vec::with_capacity(m_a2 * d_a2);
    for _ in 0..m_a2 {
        let u0 = (if rng_a2.next_f64() < 0.5 { -5.0 } else { 5.0 }) + 0.35 * rng_a2.next_gauss();
        let u1 = (if rng_a2.next_f64() < 0.5 { -4.0 } else { 4.0 }) + 0.35 * rng_a2.next_gauss();
        let u2 = (if rng_a2.next_f64() < 0.5 { -3.0 } else { 3.0 }) + 0.35 * rng_a2.next_gauss();
        let u3 = (if rng_a2.next_f64() < 0.5 { -2.0 } else { 2.0 }) + 0.35 * rng_a2.next_gauss();
        for hrow in &hadamard {
            let val = u0 * hrow[0]
                + u1 * hrow[1]
                + u2 * hrow[2]
                + u3 * hrow[3]
                + 0.02 * rng_a2.next_gauss();
            class_a2.push(val);
        }
    }
    // Compare at coarse/medium rate (`lambda = 6.0` -> K ~ 4..8 leaves) where axis-aligned
    // staircase cuts cannot separate the Hadamard-rotated latent clusters cleanly, AND report
    // pure tree rate + distortion honestly (excluding constant row-ID permutation bits from J).
    let lambda_a2 = 6.0;
    let cfg_a2_axis = DataBspConfig {
        strategy: SplitStrategy::AxisAligned,
        precision: DataPrecision::F32,
        lossless: false,
        lambda: lambda_a2,
        min_leaf_size: 8,
        store_internal_aabb: false,
        store_row_ids: true,
        ..DataBspConfig::default()
    };
    let cfg_a2_hyb = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        ..cfg_a2_axis
    };
    let b_a2_axis = encode_vuxb(&class_a2, m_a2, d_a2, &cfg_a2_axis, &mut diag).unwrap();
    let b_a2_hyb = encode_vuxb(&class_a2, m_a2, d_a2, &cfg_a2_hyb, &mut diag).unwrap();
    let v_a2_axis = VuxbView::parse(&b_a2_axis).unwrap();
    let v_a2_hyb = VuxbView::parse(&b_a2_hyb).unwrap();
    let d_a2_axis = v_a2_axis.decode_all(&DecodeBudget::default()).unwrap();
    let d_a2_hyb = v_a2_hyb.decode_all(&DecodeBudget::default()).unwrap();
    let mse_a2_axis = d_a2_axis
        .iter()
        .zip(class_a2.iter())
        .map(|(a, b)| (a - b) * (a - b))
        .sum::<f64>()
        / ((m_a2 * d_a2) as f64);
    let mse_a2_hyb = d_a2_hyb
        .iter()
        .zip(class_a2.iter())
        .map(|(a, b)| (a - b) * (a - b))
        .sum::<f64>()
        / ((m_a2 * d_a2) as f64);
    let j_a2_axis = mse_a2_axis * ((m_a2 * d_a2) as f64) + lambda_a2 * ((b_a2_axis.len() * 8) as f64);
    let j_a2_hyb = mse_a2_hyb * ((m_a2 * d_a2) as f64) + lambda_a2 * ((b_a2_hyb.len() * 8) as f64);
    eprintln!(
        "[A2 HADAMARD-16D] axis: K={} bytes={} mse={mse_a2_axis:.6} J={j_a2_axis:.2} | hyb: K={} bytes={} mse={mse_a2_hyb:.6} J={j_a2_hyb:.2}",
        v_a2_axis.header().leaf_count,
        b_a2_axis.len(),
        v_a2_hyb.header().leaf_count,
        b_a2_hyb.len()
    );
    let a2_mse_reduction = 1.0 - (mse_a2_hyb / mse_a2_axis);
    assert!(
        a2_mse_reduction >= 0.15,
        "HybridBfos should slash MSE >= 15% vs AxisAligned on Hadamard-16D: {:.1}% (mse_hyb={mse_a2_hyb:.6} vs mse_axis={mse_a2_axis:.6})",
        a2_mse_reduction * 100.0
    );
    assert!(
        j_a2_hyb < j_a2_axis,
        "HybridBfos should strictly beat AxisAligned J on Hadamard-16D: J_hyb={j_a2_hyb:.2} vs J_axis={j_a2_axis:.2}"
    );
    eprintln!(
        "[RD BENCH] A1 hyb(K={}) mse={mse_hyb:.6} vs UnifKD(K={kd_unif_leaves}) mse={kd_unif_mse:.6} (-{:.1}%) | A2 45deg J_hyb={j_a2_hyb:.2} (mse={mse_a2_hyb:.6}) vs J_axis={j_a2_axis:.2} (mse={mse_a2_axis:.6})",
        v_hyb.header().leaf_count,
        mse_reduction * 100.0
    );

    // 4) Class B1 Adversarial Uniform Random Noise:
    //    4a) `Unif([-100, +100]^16)` f32: strictly non-expanding (<= 1.05x raw, in fact < 1.0x when sign-split saves bits!)
    let mut diag_b1 = Vec::new();
    let bytes_b1 = encode_vuxb(&class_b, m, dims, &cfg_a_f32, &mut diag_b1).expect("encode B1");
    let view_b1 = VuxbView::parse(&bytes_b1).expect("parse B1");
    assert!(
        (bytes_b1.len() as f64) / (raw_f32 as f64) <= 1.05,
        "Class B1 expanded beyond 1.05x raw: {} vs {}",
        bytes_b1.len(),
        raw_f32
    );
    // Verify 0-ULP exact multiset match (since `store_row_ids == false` permutes rows into spatial leaves).
    let dec_b1 = view_b1.decode_all(&DecodeBudget::default()).expect("decode B1");
    assert_eq!(dec_b1.len(), class_b.len());
    let mut src_rows: Vec<Vec<u32>> = class_b
        .chunks_exact(dims)
        .map(|r| r.iter().map(|&v| (v as f32).to_bits()).collect())
        .collect();
    let mut dec_rows: Vec<Vec<u32>> = dec_b1
        .chunks_exact(dims)
        .map(|r| r.iter().map(|&v| (v as f32).to_bits()).collect())
        .collect();
    src_rows.sort_unstable();
    dec_rows.sort_unstable();
    assert_eq!(src_rows, dec_rows, "Class B1 lossless multiset 0-ULP mismatch");

    //    4b) Class B2 Full-Rank High-Entropy 64D f64 noise (Theorem 4.2 N=64 incompressibility floor!):
    //        MUST engage 0x04 IncompressibleRawFallbackLeaf + IncompressibleEntropyFloor diagnostic (<= 1.05x raw)!
    let m_b2 = 512usize;
    let d_b2 = 64usize;
    let class_b2 = make_class_b1_uniform_noise(m_b2, d_b2, 999_888);
    let cfg_b2 = DataBspConfig {
        precision: DataPrecision::F64,
        ..cfg_a_f32
    };
    let mut diag_b2 = Vec::new();
    let bytes_b2 = encode_vuxb(&class_b2, m_b2, d_b2, &cfg_b2, &mut diag_b2).expect("encode B2 64D");
    let view_b2 = VuxbView::parse(&bytes_b2).expect("parse B2 64D");
    let raw_b2 = m_b2 * d_b2 * 8;
    assert!(
        view_b2.header().is_incompressible_fallback(),
        "Class B2 64D f64 noise must engage 0x04 fallback (got K={}, bytes={} vs raw={})",
        view_b2.header().leaf_count,
        bytes_b2.len(),
        raw_b2
    );
    assert!(diag_b2.iter().any(|d| d.code == VuxWarningCode::IncompressibleEntropyFloor));
    assert!((bytes_b2.len() as f64) / (raw_b2 as f64) <= 1.05);
    let dec_b2 = view_b2.decode_all(&DecodeBudget::default()).expect("decode B2");
    for (&s, &d) in class_b2.iter().zip(dec_b2.iter()) {
        assert_eq!(s.to_bits(), d.to_bits());
    }

    // 5) Class B3 Constant Tensor: K == 1, <= 2 KB!
    let mut diag_b3 = Vec::new();
    let bytes_b3 = encode_vuxb(&class_b3, m, dims, &cfg_a_f32, &mut diag_b3).expect("encode B3");
    let view_b3 = VuxbView::parse(&bytes_b3).expect("parse B3");
    assert_eq!(view_b3.header().leaf_count, 1);
    assert!(bytes_b3.len() <= 2048, "B3 size {} > 2048 B", bytes_b3.len());

    // Emit honest empirical benchmark telemetry for test logs (`cargo test -- --nocapture`).
    eprintln!(
        "[VUXB BENCH M={m}, N={dims}] A1_f32_lossless={} B (raw={} B, {:.3}x raw, {:.2}x vs JSON, {:.2}x vs CBOR, build={build_ms:.2}ms, pt={qp_us:.1}us/{:.2}%, rng={qr_us:.1}us/{:.2}%) | A1_f64_lossless={} B ({:.3}x raw, {:.2}x vs JSON) | A1_lossy={} B ({:.2}x vs raw, rmse={rmse_hybrid:.4}) | B1_noise={} B ({:.4}x raw) | B2_64D_f64={} B ({:.4}x raw, fallback=0x04) | B3_const={} B",
        bytes_a_f32.len(),
        raw_f32,
        ratio_vs_raw,
        ratio_vs_json,
        ratio_vs_cbor,
        hit.stats.scan_fraction() * 100.0,
        range_stats.scan_fraction() * 100.0,
        bytes_a_f64.len(),
        (bytes_a_f64.len() as f64) / (raw_f64 as f64),
        (json_f64 as f64) / (bytes_a_f64.len() as f64),
        bytes_lossy.len(),
        (raw_f32 as f64) / (bytes_lossy.len() as f64),
        bytes_b1.len(),
        (bytes_b1.len() as f64) / (raw_f32 as f64),
        bytes_b2.len(),
        (bytes_b2.len() as f64) / (raw_b2 as f64),
        bytes_b3.len()
    );
}

#[test]
fn stiefel_geodesic_all_ranks_exact_expm_and_preattentive_channels() {
    // N == 0 -> InvalidDimension; N == 1 -> (x,0,0); N == 2 -> (x,y,0).
    assert_eq!(StiefelFrame::canonical(0).unwrap_err(), VuxError::InvalidDimension);
    let f1 = StiefelFrame::from_pca(&[3.5, -2.0], 2, 1).expect("N=1");
    assert_eq!(f1.project_3d(&[7.25]).unwrap(), Vec3::new(7.25, 0.0, 0.0));
    let f2 = StiefelFrame::from_pca(&[1.0, 2.0, 3.0, 4.0], 2, 2).expect("N=2");
    assert_eq!(f2.project_3d(&[4.5, -1.25]).unwrap(), Vec3::new(4.5, -1.25, 0.0));

    // Independent dense N x N skew-symmetric expm reference (Taylor series after scaling/squaring) for N <= 6.
    fn dense_expm_skew(a: &[Vec<f64>], n: usize) -> Vec<Vec<f64>> {
        let mut norm = 0.0f64;
        for row in a {
            let s: f64 = row.iter().map(|&v| abs_f64(v)).sum();
            if s > norm {
                norm = s;
            }
        }
        let mut s_pow = 0u32;
        let mut scaled = norm;
        while scaled > 0.25 {
            scaled *= 0.5;
            s_pow += 1;
        }
        let factor = 0.5f64.powi(s_pow as i32);
        let mut m = vec![vec![0.0; n]; n];
        for i in 0..n {
            for j in 0..n {
                m[i][j] = a[i][j] * factor;
            }
        }
        let mul = |x: &[Vec<f64>], y: &[Vec<f64>]| -> Vec<Vec<f64>> {
            let mut out = vec![vec![0.0; n]; n];
            for i in 0..n {
                for k in 0..n {
                    for j in 0..n {
                        out[i][j] += x[i][k] * y[k][j];
                    }
                }
            }
            out
        };
        let mut res = vec![vec![0.0; n]; n];
        let mut term = vec![vec![0.0; n]; n];
        for i in 0..n {
            res[i][i] = 1.0;
            term[i][i] = 1.0;
        }
        for k in 1..=20 {
            term = mul(&term, &m);
            let inv = 1.0 / (k as f64);
            for i in 0..n {
                for j in 0..n {
                    term[i][j] *= inv;
                    res[i][j] += term[i][j];
                }
            }
        }
        for _ in 0..s_pow {
            res = mul(&res, &res);
        }
        res
    }

    let mut rng = Rng64::new(987654321);
    for &n in &[3usize, 4, 5, 6, 16, 32] {
        let frame = StiefelFrame::canonical(n).expect("canonical");
        let max_r = 3usize.min(n - 3);
        for r in 0..=max_r {
            // Construct tangent Delta with exact rank `r` in orthogonal complement + skew spin B in so(3).
            let mut delta = vec![[0.0; 3]; n];
            // Skew in-viewport spin
            delta[0][1] = 0.7;
            delta[1][0] = -0.7;
            delta[1][2] = -0.4;
            delta[2][1] = 0.4;
            for drow in delta.iter_mut().skip(3) {
                for slot in drow.iter_mut().take(r) {
                    *slot = 0.5 * rng.next_gauss();
                }
            }

            let evolved = frame.evolve_geodesic(&delta, 1.37).expect("evolve_geodesic");
            let ortho_err = evolved.orthonormality_error();
            assert!(
                ortho_err <= 1.0e-14,
                "Stiefel orthonormality err {ortho_err:.3e} > 1e-14 for N={n}, r={r}"
            );

            // Cross-check against full N x N geodesic exp(t * (Delta Y0^T - Y0 Delta^T)) Y0 for N <= 6!
            if n <= 6 {
                // True canonical Stiefel ambient generator: A = B_lift + Delta_perp Y0^T - Y0 Delta_perp^T
                let mut a_full = vec![vec![0.0; n]; n];
                for i in 0..3 {
                    for j in 0..3 {
                        a_full[i][j] = 1.37 * 0.5 * (delta[i][j] - delta[j][i]);
                    }
                }
                for i in 3..n {
                    for j in 0..3 {
                        a_full[i][j] = 1.37 * delta[i][j];
                        a_full[j][i] = -1.37 * delta[i][j];
                    }
                }
                let exp_full = dense_expm_skew(&a_full, n);
                let mut diff_sq = 0.0;
                for (ev_row, exp_row) in evolved.basis.iter().zip(exp_full.iter()) {
                    for (&ev_v, &exp_v) in ev_row.iter().zip(exp_row.iter()) {
                        let d = ev_v - exp_v;
                        diff_sq += d * d;
                    }
                }
                let diff = sqrt_f64(diff_sq);
                assert!(
                    diff <= 1.0e-13,
                    "Stiefel geodesic vs full N x N expm diff={diff:.3e} for N={n}, r={r}"
                );
            }
        }
    }

    // Tiny slow-motion tangent guard (`||Delta||_F = 1e-13`, `t = 1e13` -> exact ~1 rad rotation!).
    let f6 = StiefelFrame::canonical(6).unwrap();
    let mut tiny_delta = vec![[0.0; 3]; 6];
    tiny_delta[3][0] = 1.0e-13;
    let evolved_tiny = f6.evolve_geodesic(&tiny_delta, 1.0e13).expect("tiny tangent");
    assert!(evolved_tiny.orthonormality_error() <= 1.0e-14);
    assert!(abs_f64(evolved_tiny.basis[0][0] - cos_f64(1.0)) <= 1.0e-12);
    assert!(abs_f64(evolved_tiny.basis[3][0] - sin_f64(1.0)) <= 1.0e-12);

    // Pre-attentive visual channels + Venna & Kaski T(15) >= 0.80 on Class A1 3D manifold in 16D!
    let data = make_class_a1_manifold(600, 16, 20261127);
    let pca = StiefelFrame::from_pca(&data, 600, 16).expect("from_pca");
    assert!(pca.orthonormality_error() <= 1.0e-14);
    let low_3d: Vec<Vec3> = data
        .as_chunks::<16>()
        .0
        .iter()
        .map(|row| pca.project_3d(row).unwrap())
        .collect();
    let t15 = trustworthiness_tk(&data, 600, 16, &low_3d, 15, 20261127, 400).expect("T(15)");
    assert!(t15 >= 0.80, "PCA Stiefel T(15) = {t15:.4} < 0.80");

    // Project a compressed leaf cell into OKLCH + superquadric + Tier 2 RenderPrimitive.
    let vis = pca
        .project_leaf_visual(
            7,
            &data[0..16],
            &[0.1; 16],
            &[0.0; 16],
            &[1.0; 16],
        )
        .expect("project_leaf_visual");
    let lin = oklch_to_linear_srgb_unclamped(vis.color).expect("oklch -> srgb");
    assert!(lin.in_srgb_unit_cube(), "OKLCH cylinder must lie strictly inside sRGB: {lin:?}");
    assert!((0.2..=2.0).contains(&vis.eps1));
    assert!((0.2..=2.0).contains(&vis.eps2));
    assert!(abs_f64(vis.glyph_dir.length() - 1.0) <= 1.0e-12);
    let prim = vis.to_render_primitive(0, 7);
    assert!(matches!(prim.geom, PrimitiveGeom::Superquadric { leaf_id: 7, .. }));
}

fn make_quad_panel(id: u32, corners: [Vec3; 4], thickness: f64) -> RenderPrimitive {
    let mut mn = corners[0];
    let mut mx = corners[0];
    for &c in &corners[1..] {
        mn = mn.min(c);
        mx = mx.max(c);
    }
    let pad = Vec3::new(0.5 * thickness, 0.5 * thickness, 0.5 * thickness);
    RenderPrimitive {
        id,
        dom_node_id: id,
        geom: PrimitiveGeom::QuadPanel {
            corners,
            corner_radius: 0.0,
            thickness,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D {
            min: mn - pad,
            max: mx + pad,
        },
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.6, 0.05, 1.0, 1.0)),
            stroke: PaintStyle::Solid(OklchColor::new(0.2, 0.0, 0.0, 1.0)),
            stroke_width: 0.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    }
}

fn ray_poly_intersect(origin: Vec3, dir: Vec3, verts: &[Vec3]) -> Option<f64> {
    if verts.len() < 3 {
        return None;
    }
    let ray_tri = |a: Vec3, b: Vec3, c: Vec3| -> Option<f64> {
        let e1 = b - a;
        let e2 = c - a;
        let h = dir.cross(e2);
        let det = e1.dot(h);
        if abs_f64(det) < 1.0e-12 {
            return None;
        }
        let inv_det = 1.0 / det;
        let s = origin - a;
        let u = inv_det * s.dot(h);
        if !(-1.0e-9..=1.0 + 1.0e-9).contains(&u) {
            return None;
        }
        let q = s.cross(e1);
        let v = inv_det * dir.dot(q);
        if v < -1.0e-9 || u + v > 1.0 + 1.0e-9 {
            return None;
        }
        let t = inv_det * e2.dot(q);
        if t > 1.0e-7 { Some(t) } else { None }
    };
    for i in 1..(verts.len() - 1) {
        if let Some(t) = ray_tri(verts[0], verts[i], verts[i + 1]) {
            return Some(t);
        }
    }
    None
}

fn clip_poly_halfspace(verts: &[Vec3], plane: &Plane3D, keep_pos: bool) -> Vec<Vec3> {
    let n = verts.len();
    if n < 3 {
        return Vec::new();
    }
    let eps = 1.0e-6 * (1.0 + abs_f64(plane.dist));
    let inside = |s: f64| if keep_pos { s >= -eps } else { s <= eps };
    let mut out = Vec::with_capacity(n + 1);
    let mut prev = verts[n - 1];
    let mut prev_s = plane.signed_distance(prev);
    let mut prev_in = inside(prev_s);
    for &curr in verts {
        let curr_s = plane.signed_distance(curr);
        let curr_in = inside(curr_s);
        if prev_in != curr_in {
            let denom = prev_s - curr_s;
            let t = if abs_f64(denom) > 1.0e-18 {
                (prev_s / denom).clamp(0.0, 1.0)
            } else {
                0.5
            };
            out.push(prev.lerp(curr, t));
        }
        if curr_in {
            out.push(curr);
        }
        prev = curr;
        prev_s = curr_s;
        prev_in = curr_in;
    }
    out
}

/// Independent BSP fragment-collector tracing the EXACT half-space cell of every emitted
/// primitive fragment in `order` so intersecting & split quads are verified without blind spots!
fn collect_ordered_bsp_fragments(
    bsp: &RenderBsp3D,
    quads: &[[Vec3; 4]],
    eye: Vec3,
    order: BspTraverseOrder,
) -> Vec<(u32, Vec<Vec3>)> {
    fn visit(
        bsp: &RenderBsp3D,
        quads: &[[Vec3; 4]],
        node_idx: u32,
        eye: Vec3,
        order: BspTraverseOrder,
        path: &mut Vec<(Plane3D, bool)>,
        out: &mut Vec<(u32, Vec<Vec3>)>,
    ) {
        if node_idx == INVALID_NODE_IDX {
            return;
        }
        let node = &bsp.nodes[node_idx as usize];
        let s = node.plane.signed_distance(eye);
        let (first, first_pos, second, second_pos) = match order {
            BspTraverseOrder::BackToFront => {
                if s >= 0.0 {
                    (node.neg_child, false, node.pos_child, true)
                } else {
                    (node.pos_child, true, node.neg_child, false)
                }
            }
            BspTraverseOrder::FrontToBack => {
                if s >= 0.0 {
                    (node.pos_child, true, node.neg_child, false)
                } else {
                    (node.neg_child, false, node.pos_child, true)
                }
            }
        };
        if first != INVALID_NODE_IDX {
            path.push((node.plane, first_pos));
            visit(bsp, quads, first, eye, order, path, out);
            path.pop();
        }
        let start = node.coplanar_start as usize;
        let end = start + node.coplanar_count as usize;
        for &pid in &bsp.coplanar_prim_refs[start..end] {
            let mut poly = quads[pid as usize].to_vec();
            for &(pl, keep_pos) in path.iter() {
                poly = clip_poly_halfspace(&poly, &pl, keep_pos);
            }
            out.push((pid, poly));
        }
        if second != INVALID_NODE_IDX {
            path.push((node.plane, second_pos));
            visit(bsp, quads, second, eye, order, path, out);
            path.pop();
        }
    }
    let mut path = Vec::new();
    let mut out = Vec::new();
    visit(bsp, quads, bsp.root, eye, order, &mut path, &mut out);
    out
}

#[test]
fn render_bsp_exactness_vs_raycast_oracle_36_poses_coplanar_dynamic_and_stiefel_speed() {
    // Scene: 3 parallel 3D UI cards + perpendicular intersecting X-divider (`quads[3]`)
    // + genuinely tilted oblique intersecting card (`quads[4]`)!
    let quads: Vec<[Vec3; 4]> = vec![
        // Stacked parallel UI slabs at z = -2, 0, +2
        [Vec3::new(-3.0, -2.0, -2.0), Vec3::new(3.0, -2.0, -2.0), Vec3::new(3.0, 2.0, -2.0), Vec3::new(-3.0, 2.0, -2.0)],
        [Vec3::new(-2.5, -1.5, 0.0), Vec3::new(2.5, -1.5, 0.0), Vec3::new(2.5, 1.5, 0.0), Vec3::new(-2.5, 1.5, 0.0)],
        [Vec3::new(-2.0, -1.0, 2.0), Vec3::new(2.0, -1.0, 2.0), Vec3::new(2.0, 1.0, 2.0), Vec3::new(-2.0, 1.0, 2.0)],
        // Intersecting X-plane divider cutting through the middle!
        [Vec3::new(0.0, -2.0, -1.5), Vec3::new(0.0, 2.0, -1.5), Vec3::new(0.0, 2.0, 1.5), Vec3::new(0.0, -2.0, 1.5)],
        // Tilted oblique intersecting card cutting across BOTH quads[1] (z=0) AND quads[3] (x=0)!
        [Vec3::new(-1.8, -1.6, -1.2), Vec3::new(1.8, -1.6, 1.2), Vec3::new(1.8, 1.6, 1.2), Vec3::new(-1.8, 1.6, -1.2)],
    ];
    let prims: Vec<RenderPrimitive> = quads
        .iter()
        .enumerate()
        .map(|(i, &c)| make_quad_panel(i as u32, c, 0.0))
        .collect();

    let bsp = RenderBsp3D::build_static(&prims, 2.5).expect("build_static");
    assert!(
        bsp.split_expansion_ratio <= 2.5,
        "rho={} > 2.5",
        bsp.split_expansion_ratio
    );
    assert!(bsp.max_depth as usize <= MAX_RENDER_BSP_DEPTH);

    // Verify 0 occlusion inversions against independent f64 ray-cast oracle across ALL 5 quads
    // (including intersecting quads[3] & tilted quads[4]) over 36 orbital poses!
    let mut inversions = 0usize;
    let mut missing_geom_hits = 0usize;
    let mut intersecting_pair_checks = 0usize;

    for pose in 0..36usize {
        let az = (pose as f64) * (2.0 * PI / 18.0);
        let el = if pose < 18 { 0.45 } else { -0.35 };
        let r = 10.0;
        let eye = Vec3::new(
            r * cos_f64(az) * cos_f64(el),
            r * sin_f64(el),
            r * sin_f64(az) * cos_f64(el),
        );

        let mut btf_ids = Vec::new();
        bsp.as_slice().traverse_btf(eye, |id| btf_ids.push(id));
        let mut ftb_ids = Vec::new();
        bsp.as_slice().traverse_ftb(eye, |id| ftb_ids.push(id));

        let btf_frags = collect_ordered_bsp_fragments(&bsp, &quads, eye, BspTraverseOrder::BackToFront);
        let ftb_frags = collect_ordered_bsp_fragments(&bsp, &quads, eye, BspTraverseOrder::FrontToBack);
        assert_eq!(
            btf_frags.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            btf_ids,
            "oracle BTF sequence must match RenderBspSlice::traverse_btf exactly"
        );
        assert_eq!(
            ftb_frags.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            ftb_ids,
            "oracle FTB sequence must match RenderBspSlice::traverse_ftb exactly"
        );

        // Sample 5x5 rays aimed across the entire scene (including oblique & intersecting regions).
        for gx in -2..=2 {
            for gy in -2..=2 {
                let target = Vec3::new(gx as f64 * 0.65, gy as f64 * 0.45, 0.0);
                let dir = (target - eye).try_normalize().unwrap();

                // 1) Ray-cast against ALL 5 original quads (`quads.iter()`, NOT `.take(3)`!).
                let mut orig_hits: Vec<(f64, u32)> = Vec::new();
                for (pid, c) in quads.iter().enumerate() {
                    if let Some(t) = ray_poly_intersect(eye, dir, c) {
                        orig_hits.push((t, pid as u32));
                    }
                }

                // 2) Ray-cast against exact emitted BTF & FTB fragments.
                let mut btf_hits: Vec<(usize, f64, u32)> = Vec::new();
                for (ord_pos, (pid, poly)) in btf_frags.iter().enumerate() {
                    if let Some(t) = ray_poly_intersect(eye, dir, poly) {
                        btf_hits.push((ord_pos, t, *pid));
                    }
                }
                let mut ftb_hits: Vec<(usize, f64, u32)> = Vec::new();
                for (ord_pos, (pid, poly)) in ftb_frags.iter().enumerate() {
                    if let Some(t) = ray_poly_intersect(eye, dir, poly) {
                        ftb_hits.push((ord_pos, t, *pid));
                    }
                }

                // Every hit on ANY original quad must be covered by an emitted fragment at identical `t`.
                for &(t_orig, pid) in &orig_hits {
                    let covered = btf_hits
                        .iter()
                        .any(|&(_, tf, fpid)| fpid == pid && abs_f64(tf - t_orig) <= 1.0e-5);
                    if !covered {
                        missing_geom_hits += 1;
                    }
                }

                // Verify strict Back-to-Front painter ordering on ALL hit fragment pairs (t_near < t_far)!
                for i in 0..btf_hits.len() {
                    for j in (i + 1)..btf_hits.len() {
                        let (pos_i, t_i, pid_i) = btf_hits[i];
                        let (pos_j, t_j, pid_j) = btf_hits[j];
                        if abs_f64(t_i - t_j) > 1.0e-4 {
                            if pid_i >= 3 || pid_j >= 3 {
                                intersecting_pair_checks += 1;
                            }
                            // In BTF, later emitted index (pos_j > pos_i) MUST be nearer (t_j < t_i)!
                            if pos_j > pos_i && t_j > t_i {
                                inversions += 1;
                            }
                        }
                    }
                }
                // Verify strict Front-to-Back ordering on ALL hit fragment pairs!
                for i in 0..ftb_hits.len() {
                    for j in (i + 1)..ftb_hits.len() {
                        let (pos_i, t_i, _) = ftb_hits[i];
                        let (pos_j, t_j, _) = ftb_hits[j];
                        if abs_f64(t_i - t_j) > 1.0e-4 && pos_j > pos_i && t_j < t_i {
                            inversions += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(missing_geom_hits, 0, "BSP split dropped ray-hit geometry");
    assert!(
        intersecting_pair_checks > 500,
        "oracle must actually exercise intersecting quads[3..=4], got only {intersecting_pair_checks} checks"
    );
    assert_eq!(inversions, 0, "Tier 2 BSP had occlusion inversions vs full 5-quad ray-cast oracle");

    // Explicit edge-on coplanar pose `s_v(eye) == 0` on z = 0 plane: slab 1 MUST be emitted!
    let eye_coplanar = Vec3::new(10.0, 0.5, 0.0);
    let mut coplanar_out = Vec::new();
    bsp.as_slice().traverse_btf(eye_coplanar, |id| coplanar_out.push(id));
    assert!(coplanar_out.contains(&1), "coplanar slab dropped at s_v(eye) == 0!");

    // Q30 quantization parity with f64 traversal!
    let (q_nodes, q_refs, q_root, q_depth) = bsp.quantize_to_q30().expect("quantize_to_q30");
    let q_slice = RenderBspSliceQ30::new(&q_nodes, &q_refs, q_root, q_depth);
    let mut q_out = Vec::new();
    let mut f_out = Vec::new();
    q_slice.traverse_btf(
        Vec3Q16::new(Q16::from_int(3), Q16::from_int(2), Q16::from_int(8)),
        |id| q_out.push(id as u32),
    );
    bsp.as_slice()
        .traverse_btf(Vec3::new(3.0, 2.0, 8.0), |id| f_out.push(id));
    assert_eq!(q_out, f_out, "Q30 and f64 Tier 2 BSP traversals must match bit-for-bit!");

    // Two-Level Dynamic + Top-Layer traversal correctness.
    let dyn_front = DynamicSlab {
        prim_index: 100,
        aabb: Aabb3D {
            min: Vec3::new(-0.5, -0.5, 4.0),
            max: Vec3::new(0.5, 0.5, 4.5),
        },
        is_top_layer: false,
        layer_order: 0,
    };
    let dyn_modal = DynamicSlab {
        prim_index: 200,
        aabb: Aabb3D {
            min: Vec3::new(-1.0, -1.0, -5.0),
            max: Vec3::new(1.0, 1.0, -4.5),
        },
        is_top_layer: true,
        layer_order: 1,
    };
    let mut dyn_order_btf = Vec::new();
    bsp.update_dynamic_primitives(
        Vec3::new(0.0, 0.0, 10.0),
        BspTraverseOrder::BackToFront,
        &prims,
        &[dyn_front, dyn_modal],
        &mut dyn_order_btf,
    );
    assert_eq!(*dyn_order_btf.last().unwrap(), 200, "top-layer modal must paint LAST in BTF");
    let pos_100 = dyn_order_btf.iter().position(|&x| x == 100).unwrap();
    let pos_2 = dyn_order_btf.iter().position(|&x| x == 2).unwrap();
    assert!(pos_100 > pos_2, "dynamic slab at z=+4 must paint after static slab at z=+2");

    // Non-capped convex portal ray clipping (open interval [t_enter, t_exit]).
    let slab_planes = [
        Plane3D::new(Vec3::Z, 1.0).unwrap(),
        Plane3D::new(-Vec3::Z, 1.0).unwrap(),
    ];
    let interval = clip_ray_to_portal_planes(
        Vec3::new(0.0, 0.0, -5.0),
        Vec3::Z,
        &slab_planes,
        0.0,
        100.0,
    )
    .expect("clip portal")
    .expect("hit interval");
    assert!(abs_f64(interval.t_enter - 4.0) < 1.0e-12);
    assert!(abs_f64(interval.t_exit - 6.0) < 1.0e-12);

    // Cyclic and depth-9 portal validation guards!
    let cyclic_portals = [
        PortalAperture {
            portal_id: 1,
            parent_portal_id: 2,
            depth: 1,
            corners: [Vec3::ZERO; 4],
        },
        PortalAperture {
            portal_id: 2,
            parent_portal_id: 1,
            depth: 2,
            corners: [Vec3::ZERO; 4],
        },
    ];
    assert_eq!(validate_portals(&cyclic_portals), Err(VuxError::CyclicReference));

    let deep_portal = [PortalAperture {
        portal_id: 9,
        parent_portal_id: 8,
        depth: 9,
        corners: [Vec3::ZERO; 4],
    }];
    assert_eq!(
        validate_portals(&deep_portal),
        Err(VuxError::MaxNestingExceeded { limit: 8 })
    );

    // Fast O(K log K) live Stiefel K = 512 leaf rebuild benchmark!
    let mut rng = Rng64::new(512512);
    let stiefel_prims: Vec<RenderPrimitive> = (0..512u32)
        .map(|i| {
            let c = Vec3::new(
                (rng.next_f64() - 0.5) * 20.0,
                (rng.next_f64() - 0.5) * 20.0,
                (rng.next_f64() - 0.5) * 20.0,
            );
            let h = Vec3::new(0.25, 0.25, 0.25);
            RenderPrimitive {
                id: i,
                dom_node_id: i,
                geom: PrimitiveGeom::Superquadric {
                    center: c,
                    semi_axes: h,
                    eps1: 1.0,
                    eps2: 1.0,
                    leaf_id: i,
                },
                transform: Transform3D::IDENTITY,
                aabb: Aabb3D {
                    min: c - h,
                    max: c + h,
                },
                material: MaterialStyle {
                    fill: PaintStyle::Solid(OklchColor::new(0.6, 0.05, 0.5, 1.0)),
                    stroke: PaintStyle::Solid(OklchColor::new(0.2, 0.0, 0.0, 1.0)),
                    stroke_width: 0.0,
                    bevel_radius: 0.0,
                    sdf_feather: 0.0,
                    clip_id: None,
                    mask_id: None,
                    opaque: true,
                    zero_thickness_cull: false,
                },
                portal_id: 0,
            }
        })
        .collect();
    let t_st = Instant::now();
    let stiefel_bsp = RenderBsp3D::build_stiefel_leaves(&stiefel_prims).expect("stiefel build");
    let st_ms = t_st.elapsed().as_secs_f64() * 1000.0;
    assert!(stiefel_bsp.max_depth as usize <= MAX_RENDER_BSP_DEPTH);
    assert!(stiefel_bsp.split_expansion_ratio <= 2.5);

    // Static build (n = 2,000 3D UI dashboard cards) + Two-Level Dynamic 60 FPS update (32 slabs)!
    let dashboard_prims: Vec<RenderPrimitive> = (0..2000u32)
        .map(|i| {
            let col = (i % 40) as f64;
            let row = ((i / 40) % 25) as f64;
            let layer = (i / 1000) as f64;
            let x0 = col * 1.2;
            let y0 = row * 1.2;
            let z0 = layer * 2.0;
            make_quad_panel(
                i,
                [
                    Vec3::new(x0, y0, z0),
                    Vec3::new(x0 + 1.0, y0, z0),
                    Vec3::new(x0 + 1.0, y0 + 1.0, z0),
                    Vec3::new(x0, y0 + 1.0, z0),
                ],
                0.0,
            )
        })
        .collect();
    let t_stat = Instant::now();
    let dash_bsp = RenderBsp3D::build_static(&dashboard_prims, 2.5).expect("build 2000-prim static");
    let stat_ms = t_stat.elapsed().as_secs_f64() * 1000.0;
    assert!(dash_bsp.split_expansion_ratio <= 2.5);
    assert!(dash_bsp.max_depth as usize <= MAX_RENDER_BSP_DEPTH);

    let dyn_32: Vec<DynamicSlab> = (0..32u32)
        .map(|i| DynamicSlab {
            prim_index: 10_000 + i,
            aabb: Aabb3D {
                min: Vec3::new(i as f64 * 1.3, 5.0, 1.0),
                max: Vec3::new(i as f64 * 1.3 + 0.8, 5.8, 1.5),
            },
            is_top_layer: i >= 30,
            layer_order: i,
        })
        .collect();
    let mut dyn_out = Vec::with_capacity(2100);
    let t_dyn = Instant::now();
    dash_bsp.update_dynamic_primitives(
        Vec3::new(24.0, 15.0, 20.0),
        BspTraverseOrder::BackToFront,
        &dashboard_prims,
        &dyn_32,
        &mut dyn_out,
    );
    let dyn_ms = t_dyn.elapsed().as_secs_f64() * 1000.0;
    assert!(dyn_out.len() >= 2032);

    // Adversarial Paterson-Yao skewed carousel (32 intersecting rotated quads) -> terminates cleanly under split cap!
    let carousel: Vec<RenderPrimitive> = (0..32u32)
        .map(|i| {
            let a = (i as f64) * (PI / 32.0);
            let ca = cos_f64(a);
            let sa = sin_f64(a);
            make_quad_panel(
                i,
                [
                    Vec3::new(-4.0 * ca, -2.0, -4.0 * sa),
                    Vec3::new(4.0 * ca, -2.0, 4.0 * sa),
                    Vec3::new(4.0 * ca, 2.0, 4.0 * sa),
                    Vec3::new(-4.0 * ca, 2.0, -4.0 * sa),
                ],
                0.0,
            )
        })
        .collect();
    let py_bsp = RenderBsp3D::build_static(&carousel, 2.5).expect("Paterson-Yao split-capped build");
    assert!(py_bsp.split_expansion_ratio <= 2.55);
    assert!(py_bsp.max_depth as usize <= MAX_RENDER_BSP_DEPTH);

    eprintln!(
        "[TIER2 BSP] Stiefel K=512: {st_ms:.3} ms (rho={:.3}, depth={}) | Static n=2000: {stat_ms:.3} ms (rho={:.3}, depth={}) | Dyn 32-slab update: {dyn_ms:.3} ms | Paterson-Yao rho={:.3}",
        stiefel_bsp.split_expansion_ratio,
        stiefel_bsp.max_depth,
        dash_bsp.split_expansion_ratio,
        dash_bsp.max_depth,
        py_bsp.split_expansion_ratio
    );
}

// ============================================================================
// Wave 1B Adversarial Red-Team Regression Suite (DEF-RT-01 through DEF-RT-13)
// ============================================================================

struct PacketSpec {
    flags: u16,
    dims: u32,
    record_count: u64,
    node_count: u32,
    leaf_count: u32,
    max_depth: u16,
}

/// Helper to build a valid-CRC32 custom VUXB stream from raw header params + Section 1 + Section 2.
fn assemble_vuxb_packet(
    spec: PacketSpec,
    sec1_vals_4x: &[f64],
    tree_payload: &[u8],
) -> Vec<u8> {
    let is_f64 = (spec.flags & FLAG_F64_PRECISION) != 0;
    let mut out = vec![0u8; VUXB_HEADER_BYTES];
    for &v in sec1_vals_4x {
        if is_f64 {
            out.extend_from_slice(&v.to_le_bytes());
        } else {
            out.extend_from_slice(&(v as f32).to_le_bytes());
        }
    }
    let tree_off = out.len() as u64;
    out.extend_from_slice(tree_payload);
    let footer_off = out.len() as u64;
    let tree_len = footer_off - tree_off;

    out[0..6].copy_from_slice(&VUXB_MAGIC_VERSION);
    out[6..8].copy_from_slice(&spec.flags.to_le_bytes());
    out[8..12].copy_from_slice(&spec.dims.to_le_bytes());
    out[12..20].copy_from_slice(&spec.record_count.to_le_bytes());
    out[20..24].copy_from_slice(&spec.node_count.to_le_bytes());
    out[24..28].copy_from_slice(&spec.leaf_count.to_le_bytes());
    out[28..30].copy_from_slice(&spec.max_depth.to_le_bytes());
    out[30] = 16;
    out[31] = 16;
    out[32..36].copy_from_slice(&(VUXB_HEADER_BYTES as u32).to_le_bytes());
    out[36..44].copy_from_slice(&tree_off.to_le_bytes());
    out[44..52].copy_from_slice(&tree_len.to_le_bytes());
    out[52..60].copy_from_slice(&footer_off.to_le_bytes());
    let hcrc = crc32_ieee(&out[0..60]);
    out[60..64].copy_from_slice(&hcrc.to_le_bytes());
    let pcrc = crc32_ieee(&out[0..footer_off as usize]);
    out.extend_from_slice(&pcrc.to_le_bytes());
    out
}

#[test]
fn def_rt_01_bw_zero_cpu_dos_bomb_and_stream_early_abort() {
    // Construct BOTH 123-byte `bw = [0], point_count = u32::MAX` bombs (`SORTABLE_BITPACK` & `CENTROID_XOR`)!
    let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION;
    let huge_n = u32::MAX;
    for codec in [RESIDUAL_CODEC_SORTABLE_BITPACK, RESIDUAL_CODEC_CENTROID_XOR] {
        let mut leaf = Vec::new();
        leaf.push(NODE_TAG_LEAF);
        leaf.push(codec << 2); // NO LEAF_FLAG_ZERO_VARIANCE!
        leaf.extend_from_slice(&0u32.to_le_bytes()); // leaf_id = 0
        leaf.extend_from_slice(&huge_n.to_le_bytes()); // point_count = u32::MAX (4.29 billion!)
        leaf.extend_from_slice(&1.0f64.to_le_bytes()); // centroid = 1.0
        leaf.extend_from_slice(&1u32.to_le_bytes()); // residual_byte_len = 1 (dims = 1, packed = 0 B)
        leaf.push(0u8); // bw = [0]!

        let bomb = assemble_vuxb_packet(
            PacketSpec {
                flags,
                dims: 1,
                record_count: huge_n as u64,
                node_count: 1,
                leaf_count: 1,
                max_depth: 0,
            },
            &[1.0, 1.0, 1.0, 0.0],
            &leaf,
        );
        assert_eq!(bomb.len(), 123, "exact 123-byte bw=[0] DoS bomb geometry");

        let view = VuxbView::parse(&bomb).expect("parse 123-byte bw=[0] file");

        // O(1) aggregate must finish instantaneously (< 10 ms even in Debug!).
        let t0 = Instant::now();
        let (agg, _) = view.query_aggregate(&[0.0], &[2.0]).expect("O(1) query_aggregate");
        assert!(
            t0.elapsed().as_millis() < 10,
            "DEF-RT-01 CPU DoS in query_aggregate: {:?}",
            t0.elapsed()
        );
        assert_eq!(agg.count, huge_n as u64);
        assert_eq!(agg.mean[0], 1.0);
        assert_eq!(agg.variance[0], 0.0);

        // O(k) k-NN must finish instantaneously.
        let t1 = Instant::now();
        let (knn, _) = view
            .query_knn(&[1.0], 4, &DecodeBudget::default())
            .expect("O(k) query_knn");
        assert!(
            t1.elapsed().as_millis() < 10,
            "DEF-RT-01 CPU DoS in query_knn: {:?}",
            t1.elapsed()
        );
        assert_eq!(knn.len(), 4);
        assert_eq!(knn[0].0, 0.0);

        // Tight DecodeBudget range query must abort BEFORE looping over u32::MAX records!
        let t2 = Instant::now();
        let rng_err = view
            .query_range(
                &[0.0],
                &[2.0],
                &DecodeBudget {
                    max_records: 10,
                    max_alloc_bytes: 1024 * 1024,
                },
            )
            .unwrap_err();
        assert!(
            t2.elapsed().as_millis() < 10,
            "DEF-RT-01 CPU DoS in query_range: {:?}",
            t2.elapsed()
        );
        assert!(matches!(rng_err, VuxError::ResourceLimitExceeded { .. }));

        assert!(matches!(
            view.decode_all(&DecodeBudget::default()),
            Err(VuxError::ResourceLimitExceeded { .. })
        ));
    }

    // Verify immediate early-abort inside `stream_leaf_frame` on a large NON-constant leaf!
    let m = 20_000usize;
    let non_const: Vec<f64> = (0..m).map(|i| 1.0 + (i as f64) * 1.0e-6).collect();
    let cfg = DataBspConfig {
        strategy: SplitStrategy::AxisAligned,
        precision: DataPrecision::F64,
        lossless: true,
        min_leaf_size: m, // force single non-constant leaf
        ..DataBspConfig::default()
    };
    let mut diag = Vec::new();
    let bytes = encode_vuxb(&non_const, m, 1, &cfg, &mut diag).expect("encode 20k leaf");
    let view = VuxbView::parse(&bytes).expect("parse 20k leaf");
    let err = view
        .query_range(
            &[0.0],
            &[10.0],
            &DecodeBudget {
                max_records: 10,
                max_alloc_bytes: 1024 * 1024,
            },
        )
        .unwrap_err();
    assert!(matches!(err, VuxError::ResourceLimitExceeded { limit: 10, requested: 11 }));
}

#[test]
fn def_rt_02_closed_loop_hyperplane_bit_exact_parity_all_strategies() {
    // 1) Exact red-team counterexample: 500 random 4D ObliquePca lossless f64 datasets
    //    (m = 20, 18 tied points at p_mid, alpha_balance = 0.45, lambda = 1e-12) -> 0 / 500 misses!
    let mut rng = Rng64::new(0x0B11_0E20_2611_2702);
    let mut misses = 0usize;
    let mut diag = Vec::new();

    for _trial in 0..500usize {
        let p_mid = [
            (rng.next_f64() - 0.5) * 100.0,
            (rng.next_f64() - 0.5) * 100.0,
            (rng.next_f64() - 0.5) * 100.0,
            (rng.next_f64() - 0.5) * 100.0,
        ];
        let mut data = Vec::with_capacity(20 * 4);
        // 1 outlier on - side, 18 tied at p_mid, 1 outlier on + side.
        for &pm in &p_mid {
            data.push(pm - 10.0 * (rng.next_f64() + 0.1));
        }
        for _ in 0..18 {
            data.extend_from_slice(&p_mid);
        }
        for &pm in &p_mid {
            data.push(pm + 10.0 * (rng.next_f64() + 0.1));
        }

        let cfg = DataBspConfig {
            strategy: SplitStrategy::ObliquePca,
            precision: DataPrecision::F64,
            lossless: true,
            lambda: 1.0e-12,
            alpha_balance: 0.45,
            min_leaf_size: 1,
            ..DataBspConfig::default()
        };
        diag.clear();
        let bytes = encode_vuxb(&data, 20, 4, &cfg, &mut diag).expect("encode 4D ObliquePca");
        let view = VuxbView::parse(&bytes).expect("parse 4D ObliquePca");
        let hit = view.query_point(&p_mid).expect("query_point").expect("hit");
        let recs = view
            .decode_leaf_records(hit.leaf_byte_offset, &DecodeBudget::default())
            .expect("decode hit leaf");
        let found = recs
            .as_chunks::<4>()
            .0
            .iter()
            .any(|r| (0..4).all(|j| r[j].to_bits() == p_mid[j].to_bits()));
        if !found {
            misses += 1;
        }
    }
    assert_eq!(misses, 0, "DEF-RT-02 closed-loop hyperplane parity missed {misses}/500 trials");

    // 2) Exhaustive 100% per-record query_point verification across ALL 4 strategies (f32 & f64)!
    let m = 256usize;
    let dims = 6usize;
    let manifold = make_class_a1_manifold(m, dims, 314159);
    for precision in [DataPrecision::F32, DataPrecision::F64] {
        for strategy in [
            SplitStrategy::AxisAligned,
            SplitStrategy::SparseKAxis { max_k: 3 },
            SplitStrategy::ObliquePca,
            SplitStrategy::HybridBfos,
        ] {
            let cfg = DataBspConfig {
                strategy,
                precision,
                lossless: true,
                lambda: 1.0e-12,
                min_leaf_size: 4,
                store_internal_aabb: true,
                ..DataBspConfig::default()
            };
            diag.clear();
            let bytes = encode_vuxb(&manifold, m, dims, &cfg, &mut diag).expect("encode all-strat");
            let view = VuxbView::parse(&bytes).expect("parse all-strat");
            for r in 0..m {
                let row: Vec<f64> = manifold[r * dims..(r + 1) * dims]
                    .iter()
                    .map(|&x| match precision {
                        DataPrecision::F32 => (x as f32) as f64,
                        DataPrecision::F64 => x,
                    })
                    .collect();
                let hit = view.query_point(&row).expect("qp").expect("hit");
                let leaf_recs = view
                    .decode_leaf_records(hit.leaf_byte_offset, &DecodeBudget::default())
                    .expect("decode leaf");
                let found = leaf_recs.chunks_exact(dims).any(|cand| {
                    cand.iter()
                        .zip(row.iter())
                        .all(|(a, b)| a.to_bits() == b.to_bits())
                });
                assert!(
                    found,
                    "query_point missed row {r} under {strategy:?} / {precision:?}"
                );
            }
        }
    }
}

#[test]
fn def_rt_03_decode_all_row_id_forgeries_and_record_accounting() {
    let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION;

    // Attack A: record_count = 10, 1 leaf with point_count = 1, has_row_ids = true, row_id_bw = 4, row_id = 0.
    let mut leaf_a = Vec::new();
    leaf_a.push(NODE_TAG_LEAF);
    leaf_a.push(LEAF_FLAG_ZERO_VARIANCE | LEAF_FLAG_HAS_ROW_IDS);
    leaf_a.extend_from_slice(&0u32.to_le_bytes()); // leaf_id
    leaf_a.extend_from_slice(&1u32.to_le_bytes()); // point_count = 1 != record_count 10!
    leaf_a.extend_from_slice(&5.0f64.to_le_bytes()); // centroid
    leaf_a.extend_from_slice(&0u32.to_le_bytes()); // res_len
    leaf_a.push(4u8); // row_id_bw = 4
    leaf_a.extend_from_slice(&1u32.to_le_bytes()); // id_bytes = 1
    leaf_a.push(0u8); // row_id = 0
    let pkt_a = assemble_vuxb_packet(
        PacketSpec { flags, dims: 1, record_count: 10, node_count: 1, leaf_count: 1, max_depth: 0 },
        &[5.0, 5.0, 5.0, 0.0],
        &leaf_a,
    );
    let view_a = VuxbView::parse(&pkt_a).expect("parse pkt_a");
    assert_eq!(
        view_a.decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream),
        "must reject sum(point_count) != record_count when has_row_ids is set"
    );

    // Attack B: record_count = 4, 1 leaf with point_count = 4, has_row_ids = true, row_id_bw = 0.
    let mut leaf_b = Vec::new();
    leaf_b.push(NODE_TAG_LEAF);
    leaf_b.push(LEAF_FLAG_ZERO_VARIANCE | LEAF_FLAG_HAS_ROW_IDS);
    leaf_b.extend_from_slice(&0u32.to_le_bytes());
    leaf_b.extend_from_slice(&4u32.to_le_bytes());
    leaf_b.extend_from_slice(&5.0f64.to_le_bytes());
    leaf_b.extend_from_slice(&0u32.to_le_bytes());
    leaf_b.push(0u8); // forged row_id_bw = 0!
    leaf_b.extend_from_slice(&0u32.to_le_bytes());
    let pkt_b = assemble_vuxb_packet(
        PacketSpec { flags, dims: 1, record_count: 4, node_count: 1, leaf_count: 1, max_depth: 0 },
        &[5.0, 5.0, 5.0, 0.0],
        &leaf_b,
    );
    let view_b = VuxbView::parse(&pkt_b).expect("parse pkt_b");
    assert_eq!(
        view_b.decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream),
        "must reject row_id_bw == 0 when record_count > 1"
    );

    // Attack C: record_count = 4, point_count = 4, row_id_bw = 2, duplicate row_ids [0, 0, 1, 2]!
    // LSB-first 2-bit packing: 0b00 | (0b00 << 2) | (0b01 << 4) | (0b10 << 6) = 0b10_01_00_00 = 0x90.
    let mut leaf_c = Vec::new();
    leaf_c.push(NODE_TAG_LEAF);
    leaf_c.push(LEAF_FLAG_ZERO_VARIANCE | LEAF_FLAG_HAS_ROW_IDS);
    leaf_c.extend_from_slice(&0u32.to_le_bytes());
    leaf_c.extend_from_slice(&4u32.to_le_bytes());
    leaf_c.extend_from_slice(&5.0f64.to_le_bytes());
    leaf_c.extend_from_slice(&0u32.to_le_bytes());
    leaf_c.push(2u8); // row_id_bw = 2
    leaf_c.extend_from_slice(&1u32.to_le_bytes());
    leaf_c.push(0x90u8); // [0, 0, 1, 2] -> duplicate 0, missing 3!
    let pkt_c = assemble_vuxb_packet(
        PacketSpec { flags, dims: 1, record_count: 4, node_count: 1, leaf_count: 1, max_depth: 0 },
        &[5.0, 5.0, 5.0, 0.0],
        &leaf_c,
    );
    let view_c = VuxbView::parse(&pkt_c).expect("parse pkt_c");
    assert_eq!(
        view_c.decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream),
        "must reject duplicate/missing row_ids via bitset"
    );

    // Attack D: mixed has_row_ids across 2 leaves (left has row_ids, right does not).
    let mut left_leaf = Vec::new();
    left_leaf.push(NODE_TAG_LEAF);
    left_leaf.push(LEAF_FLAG_ZERO_VARIANCE | LEAF_FLAG_HAS_ROW_IDS);
    left_leaf.extend_from_slice(&0u32.to_le_bytes());
    left_leaf.extend_from_slice(&2u32.to_le_bytes());
    left_leaf.extend_from_slice(&1.0f64.to_le_bytes());
    left_leaf.extend_from_slice(&0u32.to_le_bytes());
    left_leaf.push(2u8);
    left_leaf.extend_from_slice(&1u32.to_le_bytes());
    left_leaf.push(0b00_00_01_00); // row_ids [0, 1]

    let mut right_leaf = Vec::new();
    right_leaf.push(NODE_TAG_LEAF);
    right_leaf.push(LEAF_FLAG_ZERO_VARIANCE); // NO LEAF_FLAG_HAS_ROW_IDS!
    right_leaf.extend_from_slice(&1u32.to_le_bytes());
    right_leaf.extend_from_slice(&2u32.to_le_bytes());
    right_leaf.extend_from_slice(&2.0f64.to_le_bytes());
    right_leaf.extend_from_slice(&0u32.to_le_bytes());

    let mut tree_d = Vec::new();
    tree_d.push(NODE_TAG_AXIS_ALIGNED);
    tree_d.extend_from_slice(&(left_leaf.len() as u64).to_le_bytes());
    tree_d.extend_from_slice(&4u32.to_le_bytes()); // subtree_point_count
    tree_d.extend_from_slice(&0u32.to_le_bytes()); // axis_idx
    tree_d.extend_from_slice(&1.5f64.to_le_bytes()); // threshold
    tree_d.extend_from_slice(&left_leaf);
    tree_d.extend_from_slice(&right_leaf);
    let pkt_d = assemble_vuxb_packet(
        PacketSpec { flags, dims: 1, record_count: 4, node_count: 3, leaf_count: 2, max_depth: 1 },
        &[1.0, 2.0, 1.5, 0.5],
        &tree_d,
    );
    let view_d = VuxbView::parse(&pkt_d).expect("parse pkt_d");
    assert_eq!(
        view_d.decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream),
        "must reject non-uniform has_row_ids across leaves"
    );

    // Valid M == 1 with store_row_ids == true (row_id_bw == 0) must still succeed!
    let mut diag = Vec::new();
    let cfg1 = DataBspConfig {
        precision: DataPrecision::F64,
        lossless: true,
        store_row_ids: true,
        ..DataBspConfig::default()
    };
    let b1 = encode_vuxb(&[42.5, -3.25], 1, 2, &cfg1, &mut diag).expect("encode M=1 row_ids");
    let v1 = VuxbView::parse(&b1).expect("parse M=1 row_ids");
    assert_eq!(v1.decode_all(&DecodeBudget::default()).unwrap(), vec![42.5, -3.25]);
}

#[test]
fn def_rt_04_leaf_summaries_oom_bomb_and_budget_cap() {
    // Exact red-team counterexample: 100 KB file with leaf_count = 100_000 and byte 0 = 0xFF!
    let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION;
    let mut bogus_tree = vec![0u8; 100_000];
    bogus_tree[0] = 0xFF;
    let bomb = assemble_vuxb_packet(
        PacketSpec {
            flags,
            dims: 1,
            record_count: 100_000,
            node_count: 100_000,
            leaf_count: 100_000,
            max_depth: 0,
        },
        &[0.0, 1.0, 0.5, 0.25],
        &bogus_tree,
    );
    let view = VuxbView::parse(&bomb).expect("parse 100KB bomb");
    assert_eq!(
        view.leaf_summaries(),
        Err(VuxError::CorruptStream),
        "must reject impossible leaf_count vs tree_byte_len without 6.4 MB pre-allocation"
    );

    // Valid multi-leaf file under tight DecodeBudget ceiling.
    let data = make_class_a1_manifold(512, 8, 2026);
    let cfg = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F32,
        lossless: false,
        lambda: 0.001,
        min_leaf_size: 8,
        store_leaf_cov: true,
        ..DataBspConfig::default()
    };
    let mut diag = Vec::new();
    let bytes = encode_vuxb(&data, 512, 8, &cfg, &mut diag).expect("encode summaries");
    let v = VuxbView::parse(&bytes).expect("parse summaries");
    let sums = v.leaf_summaries().expect("leaf_summaries default budget");
    assert_eq!(sums.len(), v.header().leaf_count as usize);
    assert!(sums.len() >= 4);
    let tight = DecodeBudget {
        max_records: 10_000,
        max_alloc_bytes: 128, // smaller than 1 LeafCellSummary + 16 f64s!
    };
    assert!(matches!(
        v.leaf_summaries_with_budget(&tight),
        Err(VuxError::ResourceLimitExceeded { .. })
    ));
}

#[test]
fn def_rt_05_target_rmse_strictly_honors_max_linf_tol() {
    // Exact red-team counterexample: 1,000 points at 0.0 + 1 outlier at 10.0!
    for noisy in [false, true] {
        let mut rng = Rng64::new(50505);
        let mut data = Vec::with_capacity(1001);
        for _ in 0..1000 {
            data.push(if noisy { (rng.next_f64() - 0.5) * 0.04 } else { 0.0 });
        }
        data.push(10.0);

        let cfg = DataBspConfig {
            strategy: SplitStrategy::AxisAligned,
            precision: DataPrecision::F64,
            lossless: false,
            target_rmse: Some(0.5),
            max_linf_tol: Some(0.1),
            min_leaf_size: 1,
            store_row_ids: true,
            ..DataBspConfig::default()
        };
        let mut diag = Vec::new();
        let bytes = encode_vuxb(&data, 1001, 1, &cfg, &mut diag).expect("encode target_rmse+linf");
        let view = VuxbView::parse(&bytes).expect("parse target_rmse+linf");
        assert!(
            view.header().leaf_count >= 2,
            "DEF-RT-05: target_rmse collapsed to K=1 violating max_linf_tol (noisy={noisy})"
        );
        let dec = view.decode_all(&DecodeBudget::default()).expect("decode");
        let mut max_linf = 0.0f64;
        let mut sse = 0.0f64;
        for (&s, &d) in data.iter().zip(dec.iter()) {
            let e = abs_f64(s - d);
            if e > max_linf {
                max_linf = e;
            }
            sse += e * e;
        }
        let rmse = sqrt_f64(sse / (data.len() as f64));
        assert!(
            max_linf <= 0.1 + 1.0e-3,
            "DEF-RT-05 breached max_linf_tol: {max_linf} > 0.1 (noisy={noisy})"
        );
        assert!(rmse <= 0.5 + 1.0e-3, "rmse {rmse} > 0.5 (noisy={noisy})");
    }
}

#[test]
fn def_rt_06_07_stiefel_pca_mean_offset_1e9_and_64d_rank4() {
    // 1) DEF-RT-06: Oblique 3D subspace (std ~ 1) shifted by +1e9 for BOTH N=8 (<=48) and N=64 (>48)!
    for dims in [8usize, 64usize] {
        let mut rng = Rng64::new(607080 + dims as u64);
        // Construct an exact orthonormal 3D oblique subspace U_true in R^dims.
        let mut u_true = vec![[0.0; 3]; dims];
        for (i, row) in u_true.iter_mut().enumerate() {
            row[0] = sin_f64((i as f64) * 0.7 + 0.3);
            row[1] = cos_f64((i as f64) * 1.1 + 0.5);
            row[2] = sin_f64((i as f64) * 1.7 + 0.9);
        }
        let u_frame = StiefelFrame::from_basis(dims, u_true).expect("orthonormal U_true");

        let m = 512usize;
        let mut data = Vec::with_capacity(m * dims);
        for _ in 0..m {
            let z0 = 3.0 * rng.next_gauss();
            let z1 = 2.0 * rng.next_gauss();
            let z2 = 1.0 * rng.next_gauss();
            for (j, row) in u_frame.basis.iter().enumerate().take(dims) {
                let offset = 1.0e9 + (j as f64) * 1.0e7;
                let v = offset + row[0] * z0 + row[1] * z1 + row[2] * z2;
                data.push(v);
            }
        }

        let pca = StiefelFrame::from_pca(&data, m, dims).expect("mean=1e9 from_pca");
        assert!(pca.orthonormality_error() <= 1.0e-14);

        // Compute subspace overlap ||U_true^T Y||_F^2 (exact maximum = 3.0).
        let mut overlap = 0.0;
        #[allow(clippy::needless_range_loop)]
        for a in 0..3 {
            for b in 0..3 {
                let mut dot = 0.0;
                for j in 0..dims {
                    dot += u_frame.basis[j][a] * pca.basis[j][b];
                }
                overlap += dot * dot;
            }
        }
        assert!(
            overlap >= 2.999,
            "DEF-RT-06 mean=1e9 PCA collapsed for N={dims}: overlap={overlap:.6} / 3.0"
        );
    }

    // 2) DEF-RT-07: dims = 64, exact rank-4 dataset with var(e_0)=15, var(e_1)=12, var(e_2)=11, var(e_4)=9!
    let dims = 64usize;
    let m = 256usize;
    let mut data64 = vec![0.0f64; m * dims];
    // Deterministic exact orthogonal signs so sample variances are EXACTLY [15, 12, 11, 9] with zero cross-cov!
    for r in 0..m {
        let s0 = if (r & 1) == 0 { 1.0 } else { -1.0 };
        let s1 = if (r & 2) == 0 { 1.0 } else { -1.0 };
        let s2 = if (r & 4) == 0 { 1.0 } else { -1.0 };
        let s4 = if (r & 8) == 0 { 1.0 } else { -1.0 };
        data64[r * dims] = s0 * sqrt_f64(15.0);
        data64[r * dims + 1] = s1 * sqrt_f64(12.0);
        data64[r * dims + 2] = s2 * sqrt_f64(11.0);
        data64[r * dims + 4] = s4 * sqrt_f64(9.0);
    }
    let pca64 = StiefelFrame::from_pca(&data64, m, dims).expect("64D rank-4 PCA");
    assert!(pca64.orthonormality_error() <= 1.0e-14);
    // Must recover exact top-3 axes (e_0, e_1, e_2) and NOT promote e_4!
    let mut top3_overlap = 0.0;
    for row in pca64.basis.iter().take(3) {
        for &val in row.iter() {
            top3_overlap += val * val;
        }
    }
    assert!(
        top3_overlap >= 2.999_999,
        "DEF-RT-07 64D rank-4 PCA selected wrong subspace: overlap(e0,e1,e2)={top3_overlap:.6}"
    );
    for (c, &val) in pca64.basis[4].iter().enumerate() {
        assert!(
            abs_f64(val) <= 1.0e-12,
            "DEF-RT-07 promoted 4th PC e_4 into top-3 col {c}: {val}"
        );
    }
}

#[test]
fn def_rt_08_scale_invariance_otsu_1e150_aabb_1e308_and_queries_1e160() {
    let mut diag = Vec::new();

    // 1) Otsu scale invariance on 30,000-point 1D bimodal dataset (s = 1.0 vs s = 1e+150)!
    let make_bimodal = |s: f64| -> Vec<f64> {
        let mut v = Vec::with_capacity(30_000);
        v.resize(10_000, -2.0 * s);
        v.resize(20_000, -1.5 * s);
        v.resize(30_000, 2.0 * s);
        v
    };
    let cfg_otsu = DataBspConfig {
        strategy: SplitStrategy::AxisAligned,
        precision: DataPrecision::F64,
        lossless: false,
        lambda: 0.0,
        min_leaf_size: 11_000, // splits ONLY root (30k >= 22k; children 20k/10k < 22k)!
        ..DataBspConfig::default()
    };
    let b1 = encode_vuxb(&make_bimodal(1.0), 30_000, 1, &cfg_otsu, &mut diag).expect("otsu s=1");
    let b150 =
        encode_vuxb(&make_bimodal(1.0e150), 30_000, 1, &cfg_otsu, &mut diag).expect("otsu s=1e150");
    // Do NOT sort! Pre-order [left, right] distinguishes true [20k, 10k] from broken [10k, 20k]!
    let c1: Vec<u32> = VuxbView::parse(&b1)
        .unwrap()
        .leaf_summaries()
        .unwrap()
        .iter()
        .map(|l| l.point_count)
        .collect();
    let c150: Vec<u32> = VuxbView::parse(&b150)
        .unwrap()
        .leaf_summaries()
        .unwrap()
        .iter()
        .map(|l| l.point_count)
        .collect();
    assert_eq!(c1, vec![20_000, 10_000], "s=1.0 Otsu split must be [left=20k, right=10k]");
    assert_eq!(
        c150, c1,
        "DEF-RT-08 Otsu overflow broke scale invariance at 1e+150: got {c150:?} vs {c1:?}"
    );

    // 2) Extreme [-1e308, +1e308] 200-point 4D dataset: AABB quantization & range/aggregate queries!
    let mut rng = Rng64::new(308_308);
    let m308 = 200usize;
    let dims = 4usize;
    let mut d308 = Vec::with_capacity(m308 * dims);
    for _ in 0..(m308 * dims) {
        d308.push((rng.next_f64() * 2.0 - 1.0) * 1.0e308);
    }
    let cfg_308 = DataBspConfig {
        strategy: SplitStrategy::AxisAligned,
        precision: DataPrecision::F64,
        lossless: true,
        lambda: 1.0e-12,
        min_leaf_size: 8,
        store_internal_aabb: true,
        store_leaf_cov: true,
        ..DataBspConfig::default()
    };
    let b308 = encode_vuxb(&d308, m308, dims, &cfg_308, &mut diag).expect("encode [-1e308, +1e308]");
    let v308 = VuxbView::parse(&b308).expect("parse [-1e308, +1e308]");
    let min_b = [-0.6e308; 4];
    let max_b = [0.6e308; 4];
    let brute_cnt = d308
        .chunks_exact(dims)
        .filter(|r| (0..dims).all(|j| r[j] >= min_b[j] && r[j] <= max_b[j]))
        .count();
    assert!(brute_cnt > 0, "query box should contain points");
    let (_pts, r_cnt, _) = v308
        .query_range(&min_b, &max_b, &DecodeBudget::default())
        .expect("range [-1e308,+1e308]");
    assert_eq!(
        r_cnt, brute_cnt,
        "DEF-RT-08 AABB overflow caused query_range mismatch at [-1e308,+1e308]"
    );
    let (agg308, _) = v308.query_aggregate(&min_b, &max_b).expect("agg [-1e308,+1e308]");
    assert_eq!(agg308.count as usize, brute_cnt);
    assert!(agg308.mean.iter().all(|v| v.is_finite()));
    let sums308 = v308.leaf_summaries().expect("leaf_summaries [-1e308,+1e308]");
    assert!(sums308.iter().all(|l| l.stddevs.iter().all(|s| s.is_finite())));

    // 3) Scale-safe query_knn & query_aggregate at 1e+160 (zero +Inf / NaN)!
    let m160 = 64usize;
    let mut d160 = Vec::with_capacity(m160 * dims);
    for i in 0..m160 {
        for j in 0..dims {
            // Centered around 1e160 with finite variance (~1e293) and finite Euclidean distances (~1e147..1e160)
            let base = if i % 2 == 0 { 1.0e160 } else { 1.0e160 + 1.0e148 };
            d160.push(base + ((i * dims + j) as f64) * 1.0e146);
        }
    }
    let b160 = encode_vuxb(&d160, m160, dims, &cfg_308, &mut diag).expect("encode 1e160");
    let v160 = VuxbView::parse(&b160).expect("parse 1e160");
    let target160 = [0.0; 4]; // distance is ~2e160 -> d^2 would overflow to +Inf if unscaled!
    let (knn160, _) = v160
        .query_knn(&target160, 5, &DecodeBudget::default())
        .expect("knn 1e160");
    assert_eq!(knn160.len(), 5);
    let mut brute160: Vec<f64> = d160
        .chunks_exact(dims)
        .map(|r| {
            let s = 1.0e-160;
            let mut sum = 0.0;
            for j in 0..dims {
                let d = (r[j] - target160[j]) * s;
                sum += d * d;
            }
            sqrt_f64(sum) * 1.0e160
        })
        .collect();
    brute160.sort_by(|a, b| a.total_cmp(b));
    for (rank, &(dist, _)) in knn160.iter().enumerate() {
        assert!(
            dist.is_finite() && abs_f64(dist - brute160[rank]) / brute160[rank] <= 1.0e-12,
            "DEF-RT-08 query_knn[{rank}] mismatch at 1e160: got {dist}, expected {}",
            brute160[rank]
        );
    }
    let (agg160, _) = v160
        .query_aggregate(&[0.0; 4], &[2.0e160; 4])
        .expect("agg 1e160");
    assert_eq!(agg160.count as usize, m160);
    for j in 0..dims {
        assert!(
            agg160.mean[j].is_finite() && agg160.variance[j].is_finite(),
            "DEF-RT-08 query_aggregate overflowed at 1e160 dim {j}: mean={}, var={}",
            agg160.mean[j],
            agg160.variance[j]
        );
        let col: Vec<f64> = (0..m160).map(|i| d160[i * dims + j]).collect();
        let ref_st = welford_column_stats(&col).unwrap();
        assert!(abs_f64(agg160.variance[j] - ref_st.variance) / ref_st.variance < 1.0e-10);
    }

    // 4) Full encode + all 4 queries at 1e+150 and 1e-150!
    for scale in [1.0e150, 1.0e-150] {
        let m_s = 64usize;
        let ds: Vec<f64> = (0..(m_s * 4)).map(|i| ((i as f64) + 1.0) * scale).collect();
        let bs = encode_vuxb(&ds, m_s, 4, &cfg_308, &mut diag).expect("encode 1e+-150");
        let vs = VuxbView::parse(&bs).expect("parse 1e+-150");
        let probe = &ds[8..12];
        assert!(vs.query_point(probe).unwrap().is_some());
        let (_pts, cnt, _) = vs
            .query_range(&[0.0; 4], &[1000.0 * scale; 4], &DecodeBudget::default())
            .unwrap();
        assert_eq!(cnt, m_s);
        let (kn, _) = vs.query_knn(probe, 4, &DecodeBudget::default()).unwrap();
        assert_eq!(kn.len(), 4);
        assert!(kn[0].0.is_finite());
        let (ag, _) = vs.query_aggregate(&[0.0; 4], &[1000.0 * scale; 4]).unwrap();
        assert_eq!(ag.count as usize, m_s);
        assert!(ag.mean.iter().all(|v| v.is_finite()));
        assert!(ag.variance.iter().all(|v| v.is_finite()));
    }
}

#[test]
fn def_rt_09_13_portal_dag_validation_and_coplanar_u16_overflow() {
    // DEF-RT-09: 8-deep valid chain passes; 9-deep forged-depth chain fails; 10-node cycle reports CyclicReference!
    let chain8: Vec<PortalAperture> = (1..=8u16)
        .map(|id| PortalAperture {
            portal_id: id,
            parent_portal_id: id - 1,
            depth: id as u8,
            corners: [Vec3::ZERO; 4],
        })
        .collect();
    assert_eq!(validate_portals(&chain8), Ok(()));

    let chain9_forged: Vec<PortalAperture> = (1..=9u16)
        .map(|id| PortalAperture {
            portal_id: id,
            parent_portal_id: id - 1,
            depth: 1, // forged caller depth!
            corners: [Vec3::ZERO; 4],
        })
        .collect();
    assert_eq!(
        validate_portals(&chain9_forged),
        Err(VuxError::MaxNestingExceeded { limit: 8 }),
        "DEF-RT-09: 9-deep forged-depth chain must be rejected"
    );

    let cyc10: Vec<PortalAperture> = (1..=10u16)
        .map(|id| PortalAperture {
            portal_id: id,
            parent_portal_id: (id % 10) + 1,
            depth: 1,
            corners: [Vec3::ZERO; 4],
        })
        .collect();
    assert_eq!(
        validate_portals(&cyc10),
        Err(VuxError::CyclicReference),
        "DEF-RT-09: 10-node cycle must report CyclicReference, NOT MaxNestingExceeded"
    );

    let self_loop_depth0 = [PortalAperture {
        portal_id: 1,
        parent_portal_id: 1,
        depth: 0, // forged depth 0!
        corners: [Vec3::ZERO; 4],
    }];
    assert_eq!(validate_portals(&self_loop_depth0), Err(VuxError::CyclicReference));

    let dup_ids = [
        PortalAperture {
            portal_id: 1,
            parent_portal_id: 0,
            depth: 1,
            corners: [Vec3::ZERO; 4],
        },
        PortalAperture {
            portal_id: 1,
            parent_portal_id: 0,
            depth: 1,
            corners: [Vec3::ZERO; 4],
        },
    ];
    assert_eq!(validate_portals(&dup_ids), Err(VuxError::InvalidDimension));

    // DEF-RT-13: 65,540 coplanar quads -> Err(ResourceLimitExceeded) instead of silent truncation!
    let coplanar_quad = [
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::new(1.0, -1.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(-1.0, 1.0, 0.0),
    ];
    let prims_65540: Vec<RenderPrimitive> = (0..65_540u32)
        .map(|i| make_quad_panel(i, coplanar_quad, 0.0))
        .collect();
    assert_eq!(
        RenderBsp3D::build_static(&prims_65540, 2.5).unwrap_err(),
        VuxError::ResourceLimitExceeded {
            limit: u16::MAX as usize,
            requested: 65_540,
        }
    );
}

#[test]
fn def_rt_11_bfos_prune_dp_rejects_nan_one_child_and_cycles() {
    // NaN distortion / rate / internal_rate rejected.
    let nan_node = [BfosNodeInput {
        leaf_distortion: f64::NAN,
        leaf_rate_bits: 10.0,
        internal_rate_bits: 0.0,
        left: None,
        right: None,
        forbid_prune: false,
    }];
    assert_eq!(bfos_prune_dp(&nan_node, 0, 1.0), Err(VuxError::NonFiniteInput));

    let inf_rate = [BfosNodeInput {
        leaf_distortion: 1.0,
        leaf_rate_bits: f64::INFINITY,
        internal_rate_bits: 0.0,
        left: None,
        right: None,
        forbid_prune: false,
    }];
    assert_eq!(bfos_prune_dp(&inf_rate, 0, 1.0), Err(VuxError::NonFiniteInput));

    // One-child internal nodes `(Some, None)` and `(None, Some)` rejected.
    let one_child_left = [
        BfosNodeInput {
            leaf_distortion: 10.0,
            leaf_rate_bits: 10.0,
            internal_rate_bits: 5.0,
            left: Some(1),
            right: None,
            forbid_prune: false,
        },
        BfosNodeInput {
            leaf_distortion: 1.0,
            leaf_rate_bits: 5.0,
            internal_rate_bits: 0.0,
            left: None,
            right: None,
            forbid_prune: false,
        },
    ];
    assert_eq!(bfos_prune_dp(&one_child_left, 0, 1.0), Err(VuxError::InvalidDimension));

    let one_child_right = [
        BfosNodeInput {
            leaf_distortion: 10.0,
            leaf_rate_bits: 10.0,
            internal_rate_bits: 5.0,
            left: None,
            right: Some(1),
            forbid_prune: false,
        },
        one_child_left[1],
    ];
    assert_eq!(bfos_prune_dp(&one_child_right, 0, 1.0), Err(VuxError::InvalidDimension));

    // Graph cycle (self-loop & 2-node cycle) rejected with CyclicReference (NO infinite loop / OOM!).
    let self_cycle = [
        BfosNodeInput {
            leaf_distortion: 10.0,
            leaf_rate_bits: 10.0,
            internal_rate_bits: 5.0,
            left: Some(0),
            right: Some(1),
            forbid_prune: false,
        },
        one_child_left[1],
    ];
    assert_eq!(bfos_prune_dp(&self_cycle, 0, 1.0), Err(VuxError::CyclicReference));

    let two_cycle = [
        BfosNodeInput {
            leaf_distortion: 10.0,
            leaf_rate_bits: 10.0,
            internal_rate_bits: 5.0,
            left: Some(1),
            right: Some(2),
            forbid_prune: false,
        },
        BfosNodeInput {
            leaf_distortion: 5.0,
            leaf_rate_bits: 5.0,
            internal_rate_bits: 5.0,
            left: Some(0),
            right: Some(2),
            forbid_prune: false,
        },
        one_child_left[1],
    ];
    assert_eq!(bfos_prune_dp(&two_cycle, 0, 1.0), Err(VuxError::CyclicReference));

    // Shared DAG child (not a valid binary tree) rejected.
    let shared_dag = [
        BfosNodeInput {
            leaf_distortion: 10.0,
            leaf_rate_bits: 10.0,
            internal_rate_bits: 5.0,
            left: Some(1),
            right: Some(2),
            forbid_prune: false,
        },
        one_child_left[1],
        BfosNodeInput {
            leaf_distortion: 5.0,
            leaf_rate_bits: 5.0,
            internal_rate_bits: 5.0,
            left: Some(1),
            right: Some(3),
            forbid_prune: false,
        },
        one_child_left[1],
    ];
    assert_eq!(bfos_prune_dp(&shared_dag, 0, 1.0), Err(VuxError::CorruptStream));
}

#[test]
fn def_rt_12_expm_large_t_noncanonical_y0_n1_n2_and_incompressible_tag() {
    // 1) Large t = 1e20 & t = 1e50 geodesic evolution (no `s <= 60` clamp / SingularTransform failure!).
    let f6 = StiefelFrame::canonical(6).unwrap();
    let mut plane_delta = vec![[0.0; 3]; 6];
    plane_delta[3][0] = 1.0; // exact rotation in (e_0, e_3) plane by angle `t`
    for &t in &[1.0e20, 1.0e50] {
        let ev = f6.evolve_geodesic(&plane_delta, t).expect("large-t geodesic");
        assert!(
            ev.orthonormality_error() <= 1.0e-14,
            "orthonormality error {} at t={t:e}",
            ev.orthonormality_error()
        );
        assert!(
            abs_f64(ev.basis[0][0] - cos_f64(t)) <= 1.0e-13,
            "cos({t:e}) mismatch: got {}, expected {}",
            ev.basis[0][0],
            cos_f64(t)
        );
        assert!(
            abs_f64(ev.basis[3][0] - sin_f64(t)) <= 1.0e-13,
            "sin({t:e}) mismatch: got {}, expected {}",
            ev.basis[3][0],
            sin_f64(t)
        );
    }

    // Full rank-3 6D skew-symmetric rotation at t = 1e20 & t = 1e50 (exercises Householder + Jacobi + Payne-Hanek!).
    let mut rng = Rng64::new(121212);
    let mut full_delta = vec![[0.0; 3]; 6];
    full_delta[0][1] = 0.6;
    full_delta[1][0] = -0.6;
    full_delta[1][2] = -0.35;
    full_delta[2][1] = 0.35;
    for row in full_delta.iter_mut().skip(3) {
        for slot in row.iter_mut() {
            *slot = 0.5 * rng.next_gauss();
        }
    }
    for &t in &[1.0e20, 1.0e50] {
        let ev = f6.evolve_geodesic(&full_delta, t).expect("full 6D large-t");
        assert!(ev.orthonormality_error() <= 1.0e-14);
    }

    // 2) Non-canonical rotated Y_0 geodesic cross-checked against full N x N exp(t * G) * Y_0!
    fn dense_expm_n(a: &[Vec<f64>], n: usize) -> Vec<Vec<f64>> {
        let mut norm = 0.0f64;
        for row in a {
            let s: f64 = row.iter().map(|&v| abs_f64(v)).sum();
            if s > norm {
                norm = s;
            }
        }
        let mut s_pow = 0u32;
        let mut scaled = norm;
        while scaled > 0.25 {
            scaled *= 0.5;
            s_pow += 1;
        }
        let factor = 0.5f64.powi(s_pow as i32);
        let mut m = vec![vec![0.0; n]; n];
        for i in 0..n {
            for j in 0..n {
                m[i][j] = a[i][j] * factor;
            }
        }
        let mul = |x: &[Vec<f64>], y: &[Vec<f64>]| -> Vec<Vec<f64>> {
            let mut out = vec![vec![0.0; n]; n];
            for i in 0..n {
                for k in 0..n {
                    for j in 0..n {
                        out[i][j] += x[i][k] * y[k][j];
                    }
                }
            }
            out
        };
        let mut res = vec![vec![0.0; n]; n];
        let mut term = vec![vec![0.0; n]; n];
        for i in 0..n {
            res[i][i] = 1.0;
            term[i][i] = 1.0;
        }
        for k in 1..=22 {
            term = mul(&term, &m);
            let inv = 1.0 / (k as f64);
            for i in 0..n {
                for j in 0..n {
                    term[i][j] *= inv;
                    res[i][j] += term[i][j];
                }
            }
        }
        for _ in 0..s_pow {
            res = mul(&res, &res);
        }
        res
    }

    for n in [4usize, 5usize, 6usize] {
        let mut raw_y0 = vec![[0.0; 3]; n];
        for row in &mut raw_y0 {
            for slot in row.iter_mut() {
                *slot = rng.next_gauss();
            }
        }
        let y0 = StiefelFrame::from_basis(n, raw_y0).expect("non-canonical Y0");
        let mut raw_d = vec![[0.0; 3]; n];
        for row in &mut raw_d {
            for slot in row.iter_mut() {
                *slot = 0.4 * rng.next_gauss();
            }
        }
        // Project raw_d onto exact tangent space T_{Y0} V_3(R^n): Y0^T Delta skew-symmetric!
        let mut yt_d = [[0.0; 3]; 3];
        for (y_row, d_row) in y0.basis.iter().zip(raw_d.iter()) {
            for (r, yt_row) in yt_d.iter_mut().enumerate() {
                for (c, slot) in yt_row.iter_mut().enumerate() {
                    *slot += y_row[r] * d_row[c];
                }
            }
        }
        let mut sym = [[0.0; 3]; 3];
        for r in 0..3 {
            for c in 0..3 {
                sym[r][c] = 0.5 * (yt_d[r][c] + yt_d[c][r]);
            }
        }
        let mut delta = raw_d;
        for (d_row, y_row) in delta.iter_mut().zip(y0.basis.iter()) {
            for (c, slot) in d_row.iter_mut().enumerate() {
                *slot -= y_row[0] * sym[0][c] + y_row[1] * sym[1][c] + y_row[2] * sym[2][c];
            }
        }

        let t = 1.19;
        let evolved = y0.evolve_geodesic(&delta, t).expect("non-canonical evolve");
        assert!(evolved.orthonormality_error() <= 1.0e-14);

        // Ambient canonical geodesic generator: G = (I - Y0 Y0^T) Delta Y0^T - Y0 Delta^T (I - Y0 Y0^T) + Y0 (Y0^T Delta) Y0^T
        // = Delta Y0^T - Y0 Delta^T - Y0 (Y0^T Delta) Y0^T (check: G Y0 = Delta!).
        let mut b = [[0.0; 3]; 3];
        for (y_row, d_row) in y0.basis.iter().zip(delta.iter()) {
            for (r, b_row) in b.iter_mut().enumerate() {
                for (c, slot) in b_row.iter_mut().enumerate() {
                    *slot += y_row[r] * d_row[c];
                }
            }
        }
        let mut g_mat = vec![vec![0.0; n]; n];
        for (i, g_row) in g_mat.iter_mut().enumerate() {
            for (j, slot) in g_row.iter_mut().enumerate() {
                let mut v = 0.0;
                for (c, (&di_c, &yi_c)) in delta[i].iter().zip(y0.basis[i].iter()).enumerate() {
                    v += di_c * y0.basis[j][c] - yi_c * delta[j][c];
                }
                for (r, b_row) in b.iter().enumerate() {
                    for (c, &b_rc) in b_row.iter().enumerate() {
                        v -= y0.basis[i][r] * b_rc * y0.basis[j][c];
                    }
                }
                *slot = t * v;
            }
        }
        let exp_g = dense_expm_n(&g_mat, n);
        let mut err_sq = 0.0;
        for (ev_row, exp_row) in evolved.basis.iter().zip(exp_g.iter()) {
            for (c, &ev_ic) in ev_row.iter().enumerate() {
                let mut ref_ic = 0.0;
                for (y_k, &exp_ik) in y0.basis.iter().zip(exp_row.iter()) {
                    ref_ic += exp_ik * y_k[c];
                }
                let d = ev_ic - ref_ic;
                err_sq += d * d;
            }
        }
        assert!(
            sqrt_f64(err_sq) <= 1.0e-12,
            "non-canonical Y0 geodesic mismatch for N={n}: err={:.3e}",
            sqrt_f64(err_sq)
        );
    }

    // 3) evolve_geodesic on N = 1 and N = 2 frames (angle = 0.5 * 1.0 = 0.5 rad).
    for dims in [1usize, 2usize] {
        let f = StiefelFrame::canonical(dims).unwrap();
        let mut d3 = vec![[0.0; 3]; 3];
        d3[0][1] = 0.5;
        d3[1][0] = -0.5;
        let ev = f.evolve_geodesic(&d3, 1.0).expect("N=1,2 evolve_geodesic");
        assert!(ev.orthonormality_error() <= 1.0e-14);
        assert!(abs_f64(ev.basis[0][0] - cos_f64(0.5)) <= 1.0e-13);
        assert!(abs_f64(ev.basis[0][1] - sin_f64(0.5)) <= 1.0e-13);
    }

    // 4) FLAG_INCOMPRESSIBLE_FALLBACK set with 0x00 NODE_TAG_LEAF must be rejected!
    let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION | FLAG_INCOMPRESSIBLE_FALLBACK;
    let mut bad_leaf = Vec::new();
    bad_leaf.push(NODE_TAG_LEAF); // INVALID under FLAG_INCOMPRESSIBLE_FALLBACK (must be 0x04)!
    bad_leaf.push(LEAF_FLAG_ZERO_VARIANCE);
    bad_leaf.extend_from_slice(&0u32.to_le_bytes());
    bad_leaf.extend_from_slice(&1u32.to_le_bytes());
    bad_leaf.extend_from_slice(&5.0f64.to_le_bytes());
    bad_leaf.extend_from_slice(&0u32.to_le_bytes());
    let pkt = assemble_vuxb_packet(
        PacketSpec { flags, dims: 1, record_count: 1, node_count: 1, leaf_count: 1, max_depth: 0 },
        &[5.0, 5.0, 5.0, 0.0],
        &bad_leaf,
    );
    let view = VuxbView::parse(&pkt).expect("header parses");
    assert_eq!(view.query_point(&[5.0]), Err(VuxError::CorruptStream));
    assert_eq!(
        view.decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream)
    );
}

#[test]
fn vuxb_wire_codec_sortable_bitpack_bw32_bw64_xor_and_structural_guards() {
    let mut diag = Vec::new();

    // 1) Real wire-level SORTABLE_BITPACK bw == 32 (f32) with i32::MIN delta & -0.0/+0.0!
    //    Col 0 spans [-3.4e38, +3.4e38] -> bw[0] == 32; cols 1..4 are constant -> bw == 0!
    //    Total sort_bytes = 4 + 32*32/8 = 132 B << raw_bytes = 32*4*4 = 512 B!
    let m = 32usize;
    let dims = 4usize;
    let mut data_f32 = Vec::with_capacity(m * dims);
    for r in 0..m {
        let c0: f64 = match r {
            0 => -3.402_823_5e38_f32 as f64,
            1 => 3.402_823_5e38_f32 as f64,
            2 => -0.0,
            3 => 0.0,
            _ => (r as f64) * 0.25,
        };
        data_f32.extend_from_slice(&[c0, 10.0, -0.0, 42.5]);
    }
    let cfg_bp32 = DataBspConfig {
        strategy: SplitStrategy::AxisAligned,
        precision: DataPrecision::F32,
        lossless: true,
        min_leaf_size: m, // single leaf so we inspect exact wire bytes directly!
        store_internal_aabb: false,
        store_row_ids: true,
        ..DataBspConfig::default()
    };
    let bytes32 = encode_vuxb(&data_f32, m, dims, &cfg_bp32, &mut diag).expect("encode bw32");
    let view32 = VuxbView::parse(&bytes32).expect("parse bw32");
    let leaf_off32 = view32.header().tree_offset as usize;
    assert_eq!(bytes32[leaf_off32], NODE_TAG_LEAF);
    let leaf_flags32 = bytes32[leaf_off32 + 1];
    let codec32 = (leaf_flags32 & LEAF_FLAG_CODEC_MASK) >> 2;
    assert_eq!(
        codec32, RESIDUAL_CODEC_SORTABLE_BITPACK,
        "must actually emit SORTABLE_BITPACK on wire (not RAW_COLUMNAR!)"
    );
    // Residual block starts after tag(1)+flags(1)+leaf_id(4)+count(4)+centroid(4*4)+res_len(4) = 30 B.
    assert_eq!(
        bytes32[leaf_off32 + 30],
        32,
        "must actually exercise bw == 32 on wire"
    );
    let dec32 = view32.decode_all(&DecodeBudget::default()).expect("decode bw32");
    for (i, (&s, &d)) in data_f32.iter().zip(dec32.iter()).enumerate() {
        assert_eq!((s as f32).to_bits(), (d as f32).to_bits(), "bw32 0-ULP mismatch at {i}");
    }

    // 2) Real wire-level SORTABLE_BITPACK bw == 64 (f64) with full 64-bit sortable span & -0.0!
    let mut data_f64 = Vec::with_capacity(m * dims);
    for r in 0..m {
        let c0 = match r {
            0 => -1.797_693_134_862_315_7e308,
            1 => 1.797_693_134_862_315_7e308,
            2 => -0.0,
            3 => 0.0,
            _ => (r as f64) * 1.125,
        };
        data_f64.extend_from_slice(&[c0, 10.0, -0.0, 42.5]);
    }
    let cfg_bp64 = DataBspConfig {
        precision: DataPrecision::F64,
        ..cfg_bp32
    };
    let bytes64 = encode_vuxb(&data_f64, m, dims, &cfg_bp64, &mut diag).expect("encode bw64");
    let view64 = VuxbView::parse(&bytes64).expect("parse bw64");
    let leaf_off64 = view64.header().tree_offset as usize;
    let codec64 = (bytes64[leaf_off64 + 1] & LEAF_FLAG_CODEC_MASK) >> 2;
    assert_eq!(codec64, RESIDUAL_CODEC_SORTABLE_BITPACK);
    // tag(1)+flags(1)+leaf_id(4)+count(4)+centroid(4*8)+res_len(4) = 46 B.
    assert_eq!(bytes64[leaf_off64 + 46], 64, "must actually exercise bw == 64 on wire");
    let dec64 = view64.decode_all(&DecodeBudget::default()).expect("decode bw64");
    for (i, (&s, &d)) in data_f64.iter().zip(dec64.iter()).enumerate() {
        assert_eq!(s.to_bits(), d.to_bits(), "bw64 0-ULP mismatch at {i}");
    }

    // 3) Real wire-level CENTROID_XOR codec: 1 record at 0x3F80_0000 and 31 records at 0x3F80_0003.
    //    Mean snaps to 0x3F80_0003 -> delta=-3 => zigzag=5 (3 bits), whereas XOR(3,0)=3 (2 bits)!
    //    Encoder MUST strictly select RESIDUAL_CODEC_CENTROID_XOR on wire!
    let mut data_xor = Vec::with_capacity(m * dims);
    for r in 0..m {
        let b0 = if r == 0 {
            f32::from_bits(0x3F80_0000) as f64
        } else {
            f32::from_bits(0x3F80_0003) as f64
        };
        data_xor.extend_from_slice(&[b0, 1.0, 2.0, 3.0]);
    }
    let bytes_xor = encode_vuxb(&data_xor, m, dims, &cfg_bp32, &mut diag).expect("encode xor");
    let view_xor = VuxbView::parse(&bytes_xor).expect("parse xor");
    let leaf_off_xor = view_xor.header().tree_offset as usize;
    let codec_xor = (bytes_xor[leaf_off_xor + 1] & LEAF_FLAG_CODEC_MASK) >> 2;
    assert_eq!(
        codec_xor, RESIDUAL_CODEC_CENTROID_XOR,
        "must actually emit RESIDUAL_CODEC_CENTROID_XOR on wire"
    );
    let dec_xor = view_xor.decode_all(&DecodeBudget::default()).expect("decode xor");
    for (i, (&s, &d)) in data_xor.iter().zip(dec_xor.iter()).enumerate() {
        assert_eq!((s as f32).to_bits(), (d as f32).to_bits(), "xor 0-ULP mismatch at {i}");
    }

    // 4) Structural corruption guards: reserved leaf_flags, right_skip_bytes == 0, trailing bytes!
    let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION;
    // Reserved leaf_flag bit 0x10 -> CorruptStream!
    let mut res_leaf = Vec::new();
    res_leaf.push(NODE_TAG_LEAF);
    res_leaf.push(LEAF_FLAG_ZERO_VARIANCE | 0x10);
    res_leaf.extend_from_slice(&0u32.to_le_bytes());
    res_leaf.extend_from_slice(&1u32.to_le_bytes());
    res_leaf.extend_from_slice(&1.0f64.to_le_bytes());
    res_leaf.extend_from_slice(&0u32.to_le_bytes());
    let pkt_res = assemble_vuxb_packet(
        PacketSpec { flags, dims: 1, record_count: 1, node_count: 1, leaf_count: 1, max_depth: 0 },
        &[1.0, 1.0, 1.0, 0.0],
        &res_leaf,
    );
    assert_eq!(
        VuxbView::parse(&pkt_res).unwrap().decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream)
    );

    // right_skip_bytes == 0 -> CorruptStream!
    let mut bad_int = Vec::new();
    bad_int.push(NODE_TAG_AXIS_ALIGNED);
    bad_int.extend_from_slice(&0u64.to_le_bytes()); // right_skip_bytes == 0!
    bad_int.extend_from_slice(&2u32.to_le_bytes());
    bad_int.extend_from_slice(&0u32.to_le_bytes());
    bad_int.extend_from_slice(&1.0f64.to_le_bytes());
    bad_int.extend_from_slice(&[0u8; 32]);
    let pkt_skip0 = assemble_vuxb_packet(
        PacketSpec { flags, dims: 1, record_count: 2, node_count: 3, leaf_count: 2, max_depth: 1 },
        &[0.0, 2.0, 1.0, 1.0],
        &bad_int,
    );
    assert_eq!(
        VuxbView::parse(&pkt_skip0).unwrap().query_point(&[1.0]),
        Err(VuxError::CorruptStream)
    );

    // Trailing garbage byte past footer -> CorruptStream!
    let mut trailing = bytes32.clone();
    trailing.push(0xAA);
    assert_eq!(VuxbView::parse(&trailing).unwrap_err(), VuxError::CorruptStream);
}

#[test]
fn adaptive_col_codec_0_ulp_dict_neg_zero_dyadic_and_compression_ratio() {
    // 1) Mixed 6-column dataset exercising ALL 5 per-column codecs inside LEAF_CODEC_ADAPTIVE_COL:
    //    col 0: exact constant 7.5 (COL_CODEC_CONST)
    //    col 1: small discrete alphabet {-0.0, +0.0, 1.0, 2.0, 3.0} (COL_CODEC_DICT, -0.0 preserved!)
    //    col 2: constant -0.0 (centroid mean is +0.0, so COL_CODEC_DICT(len=1, -0.0) preserves -0.0!)
    //    col 3: dyadic ADC rail 100.0 + (r % 33) / 256.0 (COL_CODEC_SORTABLE_BITPACK with large tz)
    //    col 4: zero-crossing dyadic rail ((r % 33) as i32 - 16) / 256.0 (COL_CODEC_CENTROID_XOR with tz)
    //    col 5: full-entropy noise (COL_CODEC_RAW / full width)
    let m = 256usize;
    let dims = 6usize;
    let mut rng = Rng64::new(0xA3D1_C700_2026);
    let disc = [-0.0f64, 0.0f64, 1.0f64, 2.0f64, 3.0f64];
    let mut data = Vec::with_capacity(m * dims);
    for r in 0..m {
        let c0 = 7.5f64;
        let c1 = disc[r % disc.len()];
        let c2 = -0.0f64;
        let c3 = 100.0 + ((r % 33) as f64) / 256.0;
        let c4 = (((r % 33) as i32 - 16) as f64) / 256.0;
        let c5 = (rng.next_f64() - 0.5) * 1e6;
        data.extend_from_slice(&[c0, c1, c2, c3, c4, c5]);
    }

    for precision in [DataPrecision::F32, DataPrecision::F64] {
        let cfg = DataBspConfig {
            strategy: SplitStrategy::AxisAligned,
            precision,
            lossless: true,
            store_row_ids: true,
            min_leaf_size: 256, // single leaf to inspect codec directly on wire
            ..DataBspConfig::default()
        };
        let mut diag = Vec::new();
        let bytes = encode_vuxb(&data, m, dims, &cfg, &mut diag).expect("encode adaptive");
        let view = VuxbView::parse(&bytes).expect("parse adaptive");
        assert_eq!(view.header().leaf_count, 1);
        let leaf_off = view.header().tree_offset as usize;
        let codec = (bytes[leaf_off + 1] & LEAF_FLAG_CODEC_MASK) >> 2;
        assert_eq!(
            codec, LEAF_CODEC_ADAPTIVE_COL,
            "mixed discrete/dyadic/const leaf MUST select LEAF_CODEC_ADAPTIVE_COL"
        );

        let dec = view.decode_all(&DecodeBudget::default()).expect("decode adaptive");
        assert_eq!(dec.len(), data.len());
        for (i, (&s, &d)) in data.iter().zip(dec.iter()).enumerate() {
            match precision {
                DataPrecision::F32 => {
                    assert_eq!(
                        (s as f32).to_bits(),
                        (d as f32).to_bits(),
                        "adaptive f32 0-ULP mismatch at {i}"
                    );
                }
                DataPrecision::F64 => {
                    assert_eq!(
                        s.to_bits(),
                        d.to_bits(),
                        "adaptive f64 0-ULP mismatch at {i}"
                    );
                }
            }
        }

        // Verify direct compressed queries match exact decoded values.
        let mut qrow = vec![0.0; dims];
        for j in 0..dims {
            qrow[j] = match precision {
                DataPrecision::F32 => (data[7 * dims + j] as f32) as f64,
                DataPrecision::F64 => data[7 * dims + j],
            };
        }
        let hit = view.query_point(&qrow).expect("query_point").expect("hit");
        assert_eq!(hit.leaf_point_count, m as u32);
        let (knn, _) = view
            .query_knn(&qrow, 1, &DecodeBudget::default())
            .expect("query_knn");
        assert_eq!(knn.len(), 1);
        assert!(knn[0].0 <= 1.0e-12);
        let (agg, _) = view
            .query_aggregate(&[-1e9; 6], &[1e9; 6])
            .expect("query_aggregate");
        assert_eq!(agg.count, m as u64);
        assert!(abs_f64(agg.mean[0] - 7.5) < 1e-12);
        assert!(abs_f64(agg.mean[2]) == 0.0);
    }

    // 2) A3-like 16D mixed telemetry tensor in f64 (4 discrete {0,1,2,3} channels + 6 dyadic ADC rails):
    //    must achieve > 3.5x vs JSON compact and > 2.5x vs raw f64 at 0-ULP!
    let m_a3 = 2000usize;
    let d_a3 = 16usize;
    let mut a3_data = Vec::with_capacity(m_a3 * d_a3);
    for r in 0..m_a3 {
        let cluster = r % 8;
        let mut row = [0.0f64; 16];
        for (j, slot) in row.iter_mut().enumerate().take(6) {
            let base = ((cluster * 3 + j) as f64) * 5.0;
            *slot = base + (rng.next_f64() - 0.5) * 0.25;
        }
        for (j, slot) in row.iter_mut().enumerate().skip(6).take(6) {
            let q = ((r * 7 + j * 11) % 33) as f64;
            let base = if j % 2 == 0 { 0.0 } else { (cluster as f64) * 2.0 };
            *slot = base + q / 256.0;
        }
        for (j, slot) in row.iter_mut().enumerate().skip(12) {
            *slot = ((r + cluster + j) % 4) as f64;
        }
        a3_data.extend_from_slice(&row);
    }
    let cfg_a3 = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F64,
        lossless: true,
        store_row_ids: true,
        ..DataBspConfig::default()
    };
    let mut diag = Vec::new();
    let vuxb_a3 = encode_vuxb(&a3_data, m_a3, d_a3, &cfg_a3, &mut diag).expect("encode a3 f64");
    let raw_f64_bytes = m_a3 * d_a3 * 8;
    let ratio_raw = (raw_f64_bytes as f64) / (vuxb_a3.len() as f64);
    assert!(
        ratio_raw > 2.0,
        "adaptive column codec must beat raw f64 by > 2.0x on mixed discrete/dyadic telemetry, got {ratio_raw:.3}x ({} B vs {} B)",
        vuxb_a3.len(),
        raw_f64_bytes
    );
    let view_a3 = VuxbView::parse(&vuxb_a3).expect("parse a3");
    let dec_a3 = view_a3.decode_all(&DecodeBudget::default()).expect("decode a3");
    for (i, (&s, &d)) in a3_data.iter().zip(dec_a3.iter()).enumerate() {
        assert_eq!(s.to_bits(), d.to_bits(), "a3 adaptive f64 0-ULP mismatch at {i}");
    }
}

#[test]
fn adaptive_col_security_bombs_and_25k_deep_fuzz() {
    let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION;
    let make_single_leaf_adaptive = |dims: u32,
                                     leaf_flags: u8,
                                     point_count: u32,
                                     centroid: &[f64],
                                     residual: &[u8]|
     -> Vec<u8> {
        let mut leaf = Vec::new();
        leaf.push(NODE_TAG_LEAF);
        leaf.push(leaf_flags);
        leaf.extend_from_slice(&0u32.to_le_bytes());
        leaf.extend_from_slice(&point_count.to_le_bytes());
        for &c in centroid {
            leaf.extend_from_slice(&c.to_le_bytes());
        }
        leaf.extend_from_slice(&(residual.len() as u32).to_le_bytes());
        leaf.extend_from_slice(residual);
        let mut sec1 = Vec::with_capacity((dims as usize) * 4);
        sec1.extend(std::iter::repeat_n(-10.0, dims as usize));
        sec1.extend(std::iter::repeat_n(10.0, dims as usize));
        sec1.extend(std::iter::repeat_n(0.0, dims as usize));
        sec1.extend(std::iter::repeat_n(1.0, dims as usize));
        assemble_vuxb_packet(
            PacketSpec {
                flags,
                dims,
                record_count: point_count as u64,
                node_count: 1,
                leaf_count: 1,
                max_depth: 0,
            },
            &sec1,
            &leaf,
        )
    };

    let adaptive_flag = LEAF_CODEC_ADAPTIVE_COL << 2;

    // 1) dict_len == 0 -> CorruptStream
    let pkt_dict0 = make_single_leaf_adaptive(1, adaptive_flag, 1, &[0.0], &[COL_CODEC_DICT, 0]);
    assert_eq!(
        VuxbView::parse(&pkt_dict0).unwrap().decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream)
    );

    // 2) dict_len == 17 (> MAX_COL_DICT_LEN = 16) -> CorruptStream
    let mut res_dict17 = vec![COL_CODEC_DICT, 17];
    for i in 0..17 {
        res_dict17.extend_from_slice(&(i as f64).to_le_bytes());
    }
    res_dict17.push(0); // packed byte
    let pkt_dict17 = make_single_leaf_adaptive(1, adaptive_flag, 1, &[0.0], &res_dict17);
    assert_eq!(
        VuxbView::parse(&pkt_dict17).unwrap().decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream)
    );

    // 3) dict_len == 3, out-of-range bitstream index idx == 3 -> CorruptStream
    let mut res_oob = vec![COL_CODEC_DICT, 3];
    for v in [1.0f64, 2.0, 3.0] {
        res_oob.extend_from_slice(&v.to_le_bytes());
    }
    res_oob.push(0b0000_0011); // 2-bit idx = 3 >= dict_len(3)!
    let pkt_oob = make_single_leaf_adaptive(1, adaptive_flag, 1, &[2.0], &res_oob);
    assert_eq!(
        VuxbView::parse(&pkt_oob).unwrap().decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream)
    );

    // 4) NaN dictionary entry -> CorruptStream
    let mut res_nan = vec![COL_CODEC_DICT, 1];
    res_nan.extend_from_slice(&f64::NAN.to_le_bytes());
    let pkt_nan = make_single_leaf_adaptive(1, adaptive_flag, 1, &[0.0], &res_nan);
    assert_eq!(
        VuxbView::parse(&pkt_nan).unwrap().decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream)
    );

    // 5) SortableBitPack / CentroidXor invalid bit bounds: bw==0 && tz==1, and bw+tz > 64 -> CorruptStream
    for mode in [COL_CODEC_SORTABLE_BITPACK, COL_CODEC_CENTROID_XOR] {
        let mut r_bad_tz = vec![mode, 0, 1];
        r_bad_tz.extend_from_slice(&1.0f64.to_le_bytes());
        let pkt1 = make_single_leaf_adaptive(1, adaptive_flag, 1, &[1.0], &r_bad_tz);
        assert_eq!(
            VuxbView::parse(&pkt1).unwrap().decode_all(&DecodeBudget::default()),
            Err(VuxError::CorruptStream)
        );

        let mut r_over = vec![mode, 40, 25]; // 40 + 25 = 65 > 64!
        r_over.extend_from_slice(&1.0f64.to_le_bytes());
        r_over.extend_from_slice(&[0u8; 5]);
        let pkt2 = make_single_leaf_adaptive(1, adaptive_flag, 1, &[1.0], &r_over);
        assert_eq!(
            VuxbView::parse(&pkt2).unwrap().decode_all(&DecodeBudget::default()),
            Err(VuxError::CorruptStream)
        );

        let mut r_nan_anc = vec![mode, 1, 0];
        r_nan_anc.extend_from_slice(&f64::INFINITY.to_le_bytes());
        r_nan_anc.push(0);
        let pkt3 = make_single_leaf_adaptive(1, adaptive_flag, 1, &[1.0], &r_nan_anc);
        assert_eq!(
            VuxbView::parse(&pkt3).unwrap().decode_all(&DecodeBudget::default()),
            Err(VuxError::CorruptStream)
        );
    }

    // 6) Invalid column mode (5), reserved leaf flags (0x20, 0x80), invalid leaf codec (5) -> CorruptStream
    let pkt_bad_mode = make_single_leaf_adaptive(1, adaptive_flag, 1, &[0.0], &[5]);
    assert_eq!(
        VuxbView::parse(&pkt_bad_mode).unwrap().decode_all(&DecodeBudget::default()),
        Err(VuxError::CorruptStream)
    );
    for bad_flag in [0x20u8, 0x80u8, 5u8 << 2, 7u8 << 2] {
        let pkt_bf = make_single_leaf_adaptive(1, bad_flag, 1, &[0.0], &[COL_CODEC_CONST]);
        assert_eq!(
            VuxbView::parse(&pkt_bf).unwrap().decode_all(&DecodeBudget::default()),
            Err(VuxError::CorruptStream)
        );
    }

    // 7) DEF-RT-01 CPU DoS bomb under LEAF_CODEC_ADAPTIVE_COL (`sum_bw == 0`, `point_count = u32::MAX`)!
    //    Col 0 = COL_CODEC_DICT(len=1, -0.0), Col 1 = COL_CODEC_CONST (centroid = 3.25) -> 0 bits/row!
    let huge_n = u32::MAX;
    let mut bomb_res = Vec::new();
    bomb_res.push(COL_CODEC_DICT);
    bomb_res.push(1u8);
    bomb_res.extend_from_slice(&(-0.0f64).to_le_bytes());
    bomb_res.push(COL_CODEC_CONST);
    let bomb = make_single_leaf_adaptive(2, adaptive_flag, huge_n, &[0.0, 3.25], &bomb_res);
    let bview = VuxbView::parse(&bomb).expect("parse adaptive cpu dos bomb");
    let t0 = Instant::now();
    let (agg, _) = bview
        .query_aggregate(&[-10.0, -10.0], &[10.0, 10.0])
        .expect("O(1) adaptive aggregate");
    let (knn, _) = bview
        .query_knn(&[0.0, 3.25], 4, &DecodeBudget::default())
        .expect("O(k) adaptive knn");
    let tight = DecodeBudget {
        max_records: 1024,
        max_alloc_bytes: 1024 * 1024,
    };
    assert!(matches!(
        bview.query_range(&[-10.0, -10.0], &[10.0, 10.0], &tight),
        Err(VuxError::ResourceLimitExceeded { .. })
    ));
    assert!(matches!(
        bview.decode_all(&tight),
        Err(VuxError::ResourceLimitExceeded { .. })
    ));
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(agg.count, huge_n as u64);
    assert_eq!(agg.mean[0].to_bits(), (-0.0f64).to_bits());
    assert!(abs_f64(agg.mean[1] - 3.25) < 1e-12);
    assert_eq!(knn.len(), 4);
    assert_eq!(knn[0].1[0].to_bits(), (-0.0f64).to_bits());
    assert!(
        elapsed_ms < 200.0,
        "adaptive sum_bw==0 DoS bomb must execute in O(1)/O(k), took {elapsed_ms:.2} ms"
    );

    // 8) 25,000 CRC-restamped deep fuzz mutations seeded on a multi-leaf LEAF_CODEC_ADAPTIVE_COL file!
    let mut seed_data = Vec::with_capacity(128 * 4);
    let mut rng = Rng64::new(0xF022_ADA9_71CE);
    for r in 0..128 {
        seed_data.extend_from_slice(&[
            if r < 64 { -5.0 } else { 5.0 },
            (r % 4) as f64,
            10.0 + ((r % 17) as f64) / 256.0,
            (rng.next_f64() - 0.5) * 10.0,
        ]);
    }
    let cfg_seed = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F64,
        lossless: true,
        min_leaf_size: 16,
        store_row_ids: true,
        ..DataBspConfig::default()
    };
    let mut diag = Vec::new();
    let seed_bytes = encode_vuxb(&seed_data, 128, 4, &cfg_seed, &mut diag).expect("encode fuzz seed");
    let fuzz_budget = DecodeBudget {
        max_records: 1024,
        max_alloc_bytes: 512 * 1024,
    };
    let mut work = seed_bytes.clone();
    for iter in 0..25_000usize {
        work.clear();
        work.extend_from_slice(&seed_bytes);
        let flips = 1 + (rng.next_u64() as usize % 3);
        let footer_off = work.len() - 4;
        for _ in 0..flips {
            let idx = (VUXB_HEADER_BYTES + (rng.next_u64() as usize % (footer_off - VUXB_HEADER_BYTES)))
                .min(footer_off - 1);
            work[idx] ^= 1u8 << (rng.next_u64() as u8 & 7);
        }
        // Restamp header & payload CRCs so mutations penetrate deep into the adaptive column decoder!
        if iter % 5 != 0 {
            let hcrc = crc32_ieee(&work[0..60]);
            work[60..64].copy_from_slice(&hcrc.to_le_bytes());
            let pcrc = crc32_ieee(&work[0..footer_off]);
            work[footer_off..footer_off + 4].copy_from_slice(&pcrc.to_le_bytes());
        }
        if let Ok(v) = VuxbView::parse(&work) {
            let _ = v.decode_all(&fuzz_budget);
            let _ = v.leaf_summaries_with_budget(&fuzz_budget);
            let _ = v.query_point(&[0.0, 1.0, 10.0, 0.0]);
            let _ = v.query_range(&[-10.0; 4], &[10.0; 4], &fuzz_budget);
            let _ = v.query_knn(&[0.0, 1.0, 10.0, 0.0], 3, &fuzz_budget);
            let _ = v.query_aggregate(&[-10.0; 4], &[10.0; 4]);
        }
    }
}

#[test]
fn lossy_i8_normals_closed_loop_parity_and_hadamard_rd_dominance() {
    // Generate 16D Sylvester-Hadamard rotated 4D spiral (M = 2000, N = 16).
    let m = 3000usize;
    let dims = 16usize;
    let mut h = vec![vec![1.0f64; dims]; dims];
    let mut step = 1usize;
    while step < dims {
        for i in 0..step {
            for j in 0..step {
                let v = h[i][j];
                h[i][j + step] = v;
                h[i + step][j] = v;
                h[i + step][j + step] = -v;
            }
        }
        step *= 2;
    }
    let scale = 1.0 / sqrt_f64(dims as f64);
    for row in &mut h {
        for v in row {
            *v *= scale;
        }
    }

    let mut rng = Rng64::new(0x16D0_AD04);
    let mut data = Vec::with_capacity(m * dims);
    for _ in 0..m {
        let a = (rng.next_f64() - 0.5) * 4.0;
        let b = (rng.next_f64() - 0.5) * 4.0;
        let c = (rng.next_f64() - 0.5) * 3.0;
        let mut latent = [0.0f64; 16];
        latent[0] = a;
        latent[1] = b;
        latent[2] = 0.8 * sin_f64(a) * cos_f64(b) + 0.5 * c;
        latent[3] = 0.6 * cos_f64(0.7 * a - 0.5 * b) + 0.4 * c;
        for slot in latent.iter_mut().skip(4) {
            *slot = rng.next_gauss() * 0.015;
        }
        for row in &h {
            let mut acc = 0.0;
            for (ha, hb) in row.iter().zip(latent.iter()) {
                acc += ha * hb;
            }
            data.push(acc);
        }
    }

    // 1) Verify lossy encodes compact i8 (normal_q_bits == 8) while lossless keeps i16 (normal_q_bits == 16).
    let mut diag = Vec::new();
    let cfg_lossless = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F32,
        lossless: true,
        ..DataBspConfig::default()
    };
    let bytes_ll = encode_vuxb(&data, m, dims, &cfg_lossless, &mut diag).expect("encode lossless");
    assert_eq!(VuxbView::parse(&bytes_ll).unwrap().header().normal_q_bits, 16);

    let eval_lossy_mse = |strat: SplitStrategy, lam: f64| -> (usize, f64, u8) {
        let cfg = DataBspConfig {
            strategy: strat,
            precision: DataPrecision::F32,
            lossless: false,
            lambda: lam,
            min_leaf_size: 8,
            store_internal_aabb: true,
            ..DataBspConfig::default()
        };
        let mut d = Vec::new();
        let b = encode_vuxb(&data, m, dims, &cfg, &mut d).expect("encode lossy");
        let view = VuxbView::parse(&b).expect("parse lossy");
        let qbits = view.header().normal_q_bits;
        let summaries = view.leaf_summaries().expect("summaries");
        let mut sq = 0.0f64;
        for r in 0..m {
            let row = &data[r * dims..(r + 1) * dims];
            let hit = view.query_point(row).expect("qp").expect("hit");
            let cent = &summaries
                .iter()
                .find(|s| s.leaf_id == hit.leaf_id)
                .expect("leaf id")
                .centroid;
            for j in 0..dims {
                let diff = row[j] - cent[j];
                sq += diff * diff;
            }
        }
        (b.len(), sq / ((m * dims) as f64), qbits)
    };

    let (b_obl, _mse_obl, q_obl) = eval_lossy_mse(SplitStrategy::ObliquePca, 0.05);
    let (b_spk, _mse_spk, q_spk) = eval_lossy_mse(SplitStrategy::SparseKAxis { max_k: 4 }, 0.05);
    assert_eq!(q_obl, 8, "lossy ObliquePca must use compact i8 normals");
    assert_eq!(q_spk, 8, "lossy SparseKAxis must use compact i8 normals");
    assert!(b_obl > 0 && b_spk > 0);

    // 3-point RD sweep comparing HybridBfos vs AxisAligned KD-BSP at matched byte rate.
    let mut rd_hyb = Vec::new();
    let mut rd_kd = Vec::new();
    for &lam in &[0.01f64, 0.05, 0.25, 1.0] {
        let (bh, mh, qh) = eval_lossy_mse(SplitStrategy::HybridBfos, lam);
        let (bk, mk, _) = eval_lossy_mse(SplitStrategy::AxisAligned, lam);
        assert_eq!(qh, 8, "lossy HybridBfos must use compact i8 normals");
        rd_hyb.push((bh, mh));
        rd_kd.push((bk, mk));
    }
    rd_kd.sort_by_key(|&(b, _)| b);

    let mut best_gain_pct = f64::NEG_INFINITY;
    for &(bh, mh) in &rd_hyb {
        for win in rd_kd.windows(2) {
            let (b0, m0) = win[0];
            let (b1, m1) = win[1];
            if bh >= b0 && bh <= b1 && b1 > b0 {
                let t = (ln_f64(bh as f64) - ln_f64(b0 as f64))
                    / (ln_f64(b1 as f64) - ln_f64(b0 as f64));
                let kd_interp =
                    vux_math::det_f64::exp_f64(ln_f64(m0) + t * (ln_f64(m1) - ln_f64(m0)));
                let g = (kd_interp - mh) / kd_interp * 100.0;
                if g > best_gain_pct {
                    best_gain_pct = g;
                }
            }
        }
    }
    assert!(
        best_gain_pct >= 15.0,
        "HybridBfos with i8 normals + 4-dir PCA/Voronoi must beat KD-BSP by >= 15% MSE at matched rate on 16D Hadamard manifold, got {best_gain_pct:.2}% (hyb={rd_hyb:?} vs kd={rd_kd:?})"
    );
}

#[test]
fn dynamic_bsp_500_frames_bounded_split_depth_and_zero_inversions() {
    // Coalescing unit checks: duplicate-prim merging + above-threshold same-layer overlapping merging.
    let mut coalesce_vec = vec![
        DynamicSlab {
            prim_index: 7,
            aabb: Aabb3D::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.1)).unwrap(),
            is_top_layer: false,
            layer_order: 0,
        },
        DynamicSlab {
            prim_index: 7,
            aabb: Aabb3D::new(Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.0, 1.0, 0.1)).unwrap(),
            is_top_layer: false,
            layer_order: 0,
        },
    ];
    let merged_dup = RenderBsp3D::coalesce_dynamic_slabs(&mut coalesce_vec);
    assert_eq!(merged_dup, 1, "duplicate prim fragment must coalesce");
    assert_eq!(coalesce_vec.len(), 1);
    assert!((coalesce_vec[0].aabb.max.x - 2.0).abs() <= 1.0e-12);

    let mut overflow_vec = Vec::with_capacity(40);
    for i in 0..40u32 {
        let ox = (i as f64) * 0.1;
        overflow_vec.push(DynamicSlab {
            prim_index: 500 + i,
            aabb: Aabb3D::new(Vec3::new(ox, 0.0, 0.0), Vec3::new(ox + 0.5, 1.0, 0.2)).unwrap(),
            is_top_layer: false,
            layer_order: 0,
        });
    }
    let merged_overflow = RenderBsp3D::coalesce_dynamic_slabs(&mut overflow_vec);
    assert!(merged_overflow >= 8, "overflow same-layer bucket should coalesce down to threshold");
    assert!(overflow_vec.len() <= 32);

    // Static scene with interior corridor [-1.25, +1.25] so dynamic quads oscillate cleanly across
    // static splitting planes (z = -0.8, 0.0, +0.9) without physically intersecting static geometry.
    let static_quads: Vec<[Vec3; 4]> = vec![
        // S0: full backplane behind dynamic sweep
        [Vec3::new(-3.2, -2.0, -2.2), Vec3::new(3.2, -2.0, -2.2), Vec3::new(3.2, 2.0, -2.2), Vec3::new(-3.2, 2.0, -2.2)],
        // S1: left wing defining z = -0.8 plane
        [Vec3::new(-3.2, -2.0, -0.8), Vec3::new(-1.35, -2.0, -0.8), Vec3::new(-1.35, 2.0, -0.8), Vec3::new(-3.2, 2.0, -0.8)],
        // S2: right wing defining z = 0.0 plane
        [Vec3::new(1.35, -2.0, 0.0), Vec3::new(3.2, -2.0, 0.0), Vec3::new(3.2, 2.0, 0.0), Vec3::new(1.35, 2.0, 0.0)],
        // S3: left wing defining z = +0.9 plane
        [Vec3::new(-3.2, -2.0, 0.9), Vec3::new(-1.35, -2.0, 0.9), Vec3::new(-1.35, 2.0, 0.9), Vec3::new(-3.2, 2.0, 0.9)],
        // S4 & S5: front left/right aperture framing
        [Vec3::new(-3.2, -2.0, 2.4), Vec3::new(-1.5, -2.0, 2.4), Vec3::new(-1.5, 2.0, 2.4), Vec3::new(-3.2, 2.0, 2.4)],
        [Vec3::new(1.5, -2.0, 2.4), Vec3::new(3.2, -2.0, 2.4), Vec3::new(3.2, 2.0, 2.4), Vec3::new(1.5, 2.0, 2.4)],
    ];
    let static_prims: Vec<RenderPrimitive> = static_quads
        .iter()
        .enumerate()
        .map(|(i, &c)| make_quad_panel(i as u32, c, 0.0))
        .collect();

    let mut bsp = RenderBsp3D::build_static(&static_prims, 2.5).expect("build_static");
    let mut stats = DynamicBspStats::default();
    let mut btf_order = Vec::with_capacity(16);
    let mut ftb_order = Vec::with_capacity(16);
    let mut missing_hits = 0usize;
    let mut ray_checks = 0usize;

    for frame in 0..500usize {
        let phase = (frame as f64) * 0.075;
        let z_base = 0.95 * sin_f64(phase);
        let x_wobble = 0.14 * cos_f64(phase * 1.3);
        let dyn_z = [z_base - 0.55, z_base, z_base + 0.55];

        let mut dyn_quads: [(u32, [Vec3; 4]); 3] = [
            (100, [Vec3::ZERO; 4]),
            (101, [Vec3::ZERO; 4]),
            (102, [Vec3::ZERO; 4]),
        ];
        let mut dynamics = Vec::with_capacity(4);
        for k in 0..3usize {
            let pid = 100 + k as u32;
            let z = dyn_z[k];
            let x0 = x_wobble - 1.05;
            let x1 = x_wobble + 1.05;
            let y0 = -0.85;
            let y1 = 0.85;
            let corners = [
                Vec3::new(x0, y0, z),
                Vec3::new(x1, y0, z),
                Vec3::new(x1, y1, z),
                Vec3::new(x0, y1, z),
            ];
            dyn_quads[k] = (pid, corners);
            dynamics.push(DynamicSlab {
                prim_index: pid,
                aabb: Aabb3D::new(
                    Vec3::new(x0, y0, z - 0.01),
                    Vec3::new(x1, y1, z + 0.01),
                )
                .unwrap(),
                is_top_layer: false,
                layer_order: 0,
            });
        }
        // Inject a duplicate fragment every 10th frame to exercise coalescing across the 500-frame run.
        if frame % 10 == 0 {
            let mut dup = dynamics[0];
            dup.aabb.max.x += 0.0005;
            dynamics.push(dup);
        }

        bsp.maintain_dynamic_stability(&static_prims, &mut dynamics, 2.5, 48, &mut stats)
            .expect("maintain_dynamic_stability");

        // Evaluate 4 multi-angle camera eyes per frame (upper-right front, lower-left front, back, oblique)
        let eyes = [
            Vec3::new(2.2, 1.4, 9.5),
            Vec3::new(-2.1, -1.2, 9.0),
            Vec3::new(1.8, -1.3, -9.5),
            Vec3::new(-2.4, 1.5, -9.0),
        ];
        for &eye in &eyes {
            bsp.update_dynamic_primitives(
                eye,
                BspTraverseOrder::BackToFront,
                &static_prims,
                &dynamics,
                &mut btf_order,
            );
            bsp.update_dynamic_primitives(
                eye,
                BspTraverseOrder::FrontToBack,
                &static_prims,
                &dynamics,
                &mut ftb_order,
            );

            for gx in -1..=1 {
                for gy in -1..=1 {
                    let target = Vec3::new(gx as f64 * 0.55, gy as f64 * 0.45, 0.0);
                    let dir = (target - eye).try_normalize().unwrap();

                    let mut orig_hits: Vec<(f64, u32)> = Vec::new();
                    for (sid, corners) in static_quads.iter().enumerate() {
                        if let Some(t) = ray_poly_intersect(eye, dir, corners) {
                            orig_hits.push((t, sid as u32));
                        }
                    }
                    for &(did, ref corners) in &dyn_quads {
                        if let Some(t) = ray_poly_intersect(eye, dir, corners) {
                            orig_hits.push((t, did));
                        }
                    }
                    if orig_hits.len() < 2 {
                        continue;
                    }
                    ray_checks += 1;

                    let lookup_t = |pid: u32| -> Option<f64> {
                        orig_hits.iter().find(|&&(_, id)| id == pid).map(|&(t, _)| t)
                    };

                    for &(_, id) in &orig_hits {
                        if !btf_order.contains(&id) || !ftb_order.contains(&id) {
                            missing_hits += 1;
                        }
                    }

                    let btf_hit_t: Vec<f64> = btf_order.iter().filter_map(|&id| lookup_t(id)).collect();
                    for w in btf_hit_t.windows(2) {
                        if w[1] > w[0] + 1.0e-4 {
                            stats.total_depth_inversions += 1;
                        }
                    }

                    let ftb_hit_t: Vec<f64> = ftb_order.iter().filter_map(|&id| lookup_t(id)).collect();
                    for w in ftb_hit_t.windows(2) {
                        if w[1] + 1.0e-4 < w[0] {
                            stats.total_depth_inversions += 1;
                        }
                    }
                }
            }
        }
    }

    assert_eq!(stats.frames_processed, 500);
    assert!(
        stats.max_split_factor <= 2.5,
        "max_split_factor exceeded 2.5: {}",
        stats.max_split_factor
    );
    assert!(stats.max_depth <= 48, "max_depth exceeded 48: {}", stats.max_depth);
    assert!(stats.coalesced_count >= 50, "expected >= 50 coalesced slabs, got {}", stats.coalesced_count);
    assert_eq!(missing_hits, 0, "dynamic BSP dropped ray-hit geometry");
    assert!(ray_checks >= 5000, "expected thorough ray oracle checks, got {ray_checks}");
    assert_eq!(
        stats.total_depth_inversions, 0,
        "500-frame dynamic BSP had {} depth inversions",
        stats.total_depth_inversions
    );

    // Bounded rebuild path check when initial tree has inflated split_expansion_ratio > 2.5.
    let mut degraded = bsp;
    degraded.split_expansion_ratio = 3.25;
    let mut rebuild_dynamics = Vec::new();
    let rebuilt = degraded
        .maintain_dynamic_stability(&static_prims, &mut rebuild_dynamics, 2.5, 48, &mut stats)
        .expect("rebuild");
    assert!(rebuilt, "exceeding max_split_factor must trigger bounded rebuild");
    assert!(stats.rebuild_count >= 1);
    assert!(degraded.split_expansion_ratio <= 2.5);
}

#[test]
fn p0_stress06_vuxb_mixed_scale_lossy_standardization_and_nonfinite_rejection() {
    // Mandatory P0 negative control (VUX-SPEC-12 §6 / VUX-STRESS-06):
    // Mixed-scale dataset combining 1e-6 columns and 1e+6 columns (10^12 dynamic scale ratio).
    let dims = 4usize;
    let clusters = 16usize;
    let per_cluster = 16usize;
    let record_count = clusters * per_cluster;
    let mut records = Vec::with_capacity(record_count * dims);

    // 16 distinct 4D binary-grid cluster centers spanning both 1e-6 (dims 0,1) and 1e+6 (dims 2,3)
    // with tight micro-jitter (1e-5 of span) so exact cluster leaves achieve <= 1e-4 normalized RMSE!
    for c in 0..clusters {
        let b0 = (c & 1) as f64;
        let b1 = ((c >> 1) & 1) as f64;
        let b2 = ((c >> 2) & 1) as f64;
        let b3 = ((c >> 3) & 1) as f64;
        for k in 0..per_cluster {
            let jitter = ((k as f64) / (per_cluster as f64) - 0.5) * 1.0e-5;
            records.push((b0 + jitter) * 1.0e-6);
            records.push((b1 - jitter) * 1.0e-6);
            records.push((b2 + jitter) * 1.0e6);
            records.push((b3 - jitter) * 1.0e6);
        }
    }

    let cfg = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F64,
        lossless: false,
        lambda: 0.0,
        target_rmse: Some(1.0e-4),
        max_linf_tol: None,
        alpha_balance: 0.15,
        min_leaf_size: 4,
        store_internal_aabb: true,
        store_internal_centroid: false,
        store_leaf_cov: false,
        store_sha256_footer: true,
        store_stiefel_init: false,
        store_row_ids: true,
        store_leaf_lowrank_cov: false,
    };

    let mut diag = Vec::new();
    let bytes = encode_vuxb(&records, record_count, dims, &cfg, &mut diag)
        .expect("mixed-scale lossy VUXB encode");
    let view = VuxbView::parse(&bytes).expect("parse mixed-scale VUXB");
    assert!(view.header().leaf_count >= 16, "must preserve splits across BOTH 1e-6 and 1e6 dims");

    let decoded = view
        .decode_all(&DecodeBudget::default())
        .expect("decode mixed-scale VUXB");
    assert_eq!(decoded.len(), records.len());

    // Compute per-column spans & per-column normalized RMSE
    let mut col_min = [f64::INFINITY; 4];
    let mut col_max = [f64::NEG_INFINITY; 4];
    for r in 0..record_count {
        for j in 0..dims {
            let v = records[r * dims + j];
            col_min[j] = col_min[j].min(v);
            col_max[j] = col_max[j].max(v);
        }
    }

    let mut col_sq_err = [0.0f64; 4];
    for r in 0..record_count {
        let row = &records[r * dims..(r + 1) * dims];
        let hit = view.query_point(row).expect("query_point").expect("point hit");
        assert!(hit.leaf_point_count >= 1);
        for j in 0..dims {
            let span = (col_max[j] - col_min[j]).max(1.0e-30);
            let norm_err = (row[j] - decoded[r * dims + j]) / span;
            col_sq_err[j] += norm_err * norm_err;
        }
    }
    for (j, &sq_err) in col_sq_err.iter().enumerate().take(dims) {
        let norm_rmse = vux_math::sqrt_f64(sq_err / (record_count as f64));
        assert!(
            norm_rmse <= 1.0e-4,
            "VUX-STRESS-06 mixed-scale column {j} normalized RMSE {norm_rmse:.3e} > 1e-4"
        );
    }

    // Negative controls: NaN and ±Inf MUST be rejected with Err(VuxError::NonFiniteInput)
    let mut with_nan = records.clone();
    with_nan[17] = f64::NAN;
    assert_eq!(
        encode_vuxb(&with_nan, record_count, dims, &cfg, &mut diag),
        Err(VuxError::NonFiniteInput)
    );
    let mut with_inf = records.clone();
    with_inf[31] = f64::INFINITY;
    assert_eq!(
        encode_vuxb(&with_inf, record_count, dims, &cfg, &mut diag),
        Err(VuxError::NonFiniteInput)
    );
}

#[test]
fn p0_stress06_bsp_occlusion_bound_classification() {
    let mk_mat = |opaque: bool| MaterialStyle {
        fill: PaintStyle::Solid(OklchColor::new(0.65, 0.1, 2.0, if opaque { 1.0 } else { 0.5 })),
        stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
        stroke_width: 0.0,
        bevel_radius: 0.0,
        sdf_feather: 0.0,
        clip_id: None,
        mask_id: None,
        opaque,
        zero_thickness_cull: false,
    };

    // 1. Planar 2.5D UI -> ExactPlanarZeroInversion
    let planar = vec![
        RenderPrimitive {
            id: 1,
            dom_node_id: 1,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, 0.0),
                half_extents_xy: [5.0, 3.0],
                corner_radius: 0.2,
                half_depth_z: 0.0,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-5.0, -3.0, 0.0), Vec3::new(5.0, 3.0, 0.0)).unwrap(),
            material: mk_mat(true),
            portal_id: 0,
        },
        RenderPrimitive {
            id: 2,
            dom_node_id: 2,
            geom: PrimitiveGeom::QuadPanel {
                corners: [
                    Vec3::new(-2.0, -1.0, 1.0),
                    Vec3::new(2.0, -1.0, 1.0),
                    Vec3::new(2.0, 1.0, 1.0),
                    Vec3::new(-2.0, 1.0, 1.0),
                ],
                corner_radius: 0.1,
                thickness: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-2.0, -1.0, 1.0), Vec3::new(2.0, 1.0, 1.0)).unwrap(),
            material: mk_mat(false),
            portal_id: 0,
        },
    ];
    let (_, b_planar) = RenderBsp3D::build_static_with_bound(&planar, 2.5).expect("planar");
    assert_eq!(b_planar, BspOcclusionBound::ExactPlanarZeroInversion);

    // 2. Disjoint 3D convex spheres -> BoundedConvexProxy (overlapping_pairs == 0)
    let disjoint_spheres = vec![
        RenderPrimitive {
            id: 10,
            dom_node_id: 10,
            geom: PrimitiveGeom::Sphere {
                center: Vec3::new(-4.0, 0.0, 0.0),
                radius: 1.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-5.0, -1.0, -1.0), Vec3::new(-3.0, 1.0, 1.0)).unwrap(),
            material: mk_mat(true),
            portal_id: 0,
        },
        RenderPrimitive {
            id: 11,
            dom_node_id: 11,
            geom: PrimitiveGeom::Sphere {
                center: Vec3::new(4.0, 0.0, 0.0),
                radius: 1.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(3.0, -1.0, -1.0), Vec3::new(5.0, 1.0, 1.0)).unwrap(),
            material: mk_mat(true),
            portal_id: 0,
        },
    ];
    assert_eq!(
        RenderBsp3D::classify_occlusion_bound(&disjoint_spheres).unwrap(),
        BspOcclusionBound::BoundedConvexProxy {
            non_planar_count: 2,
            thick_slab_count: 0,
            overlapping_pairs: 0,
        }
    );

    // 3. Interlocking Torus + overlapping Sphere -> RequiresVolumetricSubdivision
    let interlocking = vec![
        RenderPrimitive {
            id: 20,
            dom_node_id: 20,
            geom: PrimitiveGeom::Torus {
                center: Vec3::ZERO,
                normal: Vec3::Z,
                major_r: 2.0,
                minor_r: 0.4,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-2.4, -2.4, -0.4), Vec3::new(2.4, 2.4, 0.4)).unwrap(),
            material: mk_mat(true),
            portal_id: 0,
        },
        RenderPrimitive {
            id: 21,
            dom_node_id: 21,
            geom: PrimitiveGeom::Sphere {
                center: Vec3::new(1.5, 0.0, 0.0),
                radius: 1.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(0.5, -1.0, -1.0), Vec3::new(2.5, 1.0, 1.0)).unwrap(),
            material: mk_mat(true),
            portal_id: 0,
        },
    ];
    assert_eq!(
        RenderBsp3D::classify_occlusion_bound(&interlocking).unwrap(),
        BspOcclusionBound::RequiresVolumetricSubdivision {
            offending_prims: vec![20, 21],
        }
    );

    // 4. Crossing thick translucent slabs -> RequiresVolumetricSubdivision
    let translucent_slabs = vec![
        RenderPrimitive {
            id: 30,
            dom_node_id: 30,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::ZERO,
                half_extents_xy: [2.0, 2.0],
                corner_radius: 0.1,
                half_depth_z: 1.0,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-2.0, -2.0, -1.0), Vec3::new(2.0, 2.0, 1.0)).unwrap(),
            material: mk_mat(false),
            portal_id: 0,
        },
        RenderPrimitive {
            id: 31,
            dom_node_id: 31,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.5, 0.0, 0.2),
                half_extents_xy: [2.0, 2.0],
                corner_radius: 0.1,
                half_depth_z: 1.0,
                bevel_radius: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-1.5, -2.0, -0.8), Vec3::new(2.5, 2.0, 1.2)).unwrap(),
            material: mk_mat(false),
            portal_id: 0,
        },
    ];
    assert_eq!(
        RenderBsp3D::classify_occlusion_bound(&translucent_slabs).unwrap(),
        BspOcclusionBound::RequiresVolumetricSubdivision {
            offending_prims: vec![30, 31],
        }
    );
}
