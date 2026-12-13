//! Verification Suite for Milestone M1 `vux-bsp` (`VUXB` 0x0100 Low-Rank Cov, Stiefel Splat Projection, and `.vuxs`).

use vux_bsp::*;
use vux_math::det_f64::{PI, abs_f64, cos_f64, ln_f64, sin_f64, sqrt_f64};
use vux_math::{
    Camera3D, GaussianSplat3D, OKLCH_CYLINDER_C0, OklchColor, Vec3, Viewport, VuxError,
    crc32_ieee, oklch_to_linear_srgb_unclamped, sha256,
};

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

fn make_n16_manifold(m: usize, seed: u64) -> Vec<f64> {
    let dims = 16usize;
    let mut rng = Rng64::new(seed);
    let mut mix = vec![[0.0; 3]; dims];
    for (j, row) in mix.iter_mut().enumerate() {
        for (c, slot) in row.iter_mut().enumerate() {
            *slot = sin_f64(((j * 5 + c * 11 + 1) as f64) * 0.61)
                + 0.4 * cos_f64(((j * 3 + c * 13 + 2) as f64) * 0.37);
        }
    }
    let mut out = Vec::with_capacity(m * dims);
    for _ in 0..m {
        let u = (rng.next_f64() - 0.5) * 4.0;
        let v = (rng.next_f64() - 0.5) * 4.0;
        let w = sin_f64(u) * cos_f64(v);
        for row in &mix {
            out.push(row[0] * u + row[1] * v + row[2] * w + 0.05 * rng.next_gauss());
        }
    }
    out
}

#[test]
fn vuxb_backward_compat_and_lowrank_cov_0x0100_roundtrip() {
    assert_eq!(FLAG_HAS_LEAF_LOWRANK_COV, 0x0100);
    assert_eq!(FLAGS_KNOWN_MASK, 0x01FF);

    let data = make_n16_manifold(256, 20261212);
    let mut diag = Vec::new();

    // 1. Existing ADR-07 VUXB v1.0 stream (0x0100 unset) -> 0 overhead & deterministic SHA-256.
    let cfg_v1 = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F32,
        lossless: true,
        store_sha256_footer: true,
        store_leaf_lowrank_cov: false,
        ..DataBspConfig::default()
    };
    let bytes_a = encode_vuxb(&data, 256, 16, &cfg_v1, &mut diag).unwrap();
    let bytes_b = encode_vuxb(&data, 256, 16, &cfg_v1, &mut diag).unwrap();
    assert_eq!(sha256(&bytes_a), sha256(&bytes_b));
    let view_v1 = VuxbView::parse(&bytes_a).unwrap();
    assert!(!view_v1.header().has_leaf_lowrank_cov());
    assert_eq!(view_v1.header().flags & FLAG_HAS_LEAF_LOWRANK_COV, 0);
    assert_eq!(
        view_v1.leaf_lowrank_covariances(&DecodeBudget::default()),
        Err(VuxError::InvalidFormat)
    );

    // 2. FLAG_HAS_LEAF_LOWRANK_COV = 0x0100 enabled (f32 and f64).
    for prec in [DataPrecision::F32, DataPrecision::F64] {
        let cfg_lr = DataBspConfig {
            strategy: SplitStrategy::HybridBfos,
            precision: prec,
            lossless: true,
            min_leaf_size: 16,
            store_internal_aabb: true,
            store_stiefel_init: true,
            store_leaf_lowrank_cov: true,
            ..DataBspConfig::default()
        };
        let bytes_lr = encode_vuxb(&data, 256, 16, &cfg_lr, &mut diag).unwrap();
        let view_lr = VuxbView::parse(&bytes_lr).unwrap();
        assert!(view_lr.header().has_leaf_lowrank_cov());

        // Also test multi-leaf lossy mode with store_leaf_lowrank_cov = true (internal nodes + multiple leaves).
        let cfg_multi = DataBspConfig {
            strategy: SplitStrategy::HybridBfos,
            precision: prec,
            lossless: false,
            target_rmse: Some(0.15),
            min_leaf_size: 16,
            store_internal_aabb: true,
            store_stiefel_init: true,
            store_leaf_lowrank_cov: true,
            ..DataBspConfig::default()
        };
        let bytes_multi = encode_vuxb(&data, 256, 16, &cfg_multi, &mut diag).unwrap();
        let view_multi = VuxbView::parse(&bytes_multi).unwrap();
        assert!(view_multi.header().leaf_count > 1);
        let multi_covs = view_multi
            .leaf_lowrank_covariances(&DecodeBudget::default())
            .unwrap();
        assert_eq!(multi_covs.len(), view_multi.header().leaf_count as usize);

        // All existing query paths skip low-rank cov cleanly and decode identically!
        let dec = view_lr.decode_all(&DecodeBudget::default()).unwrap();
        assert_eq!(dec.len(), data.len());
        let probe = &dec[16..32];
        let hit = view_lr.query_point(probe).unwrap().unwrap();
        assert!(hit.leaf_point_count >= 1);
        let (knn, _) = view_lr.query_knn(probe, 4, &DecodeBudget::default()).unwrap();
        assert_eq!(knn.len(), 4);
        assert!(knn[0].0 <= 1.0e-12);

        let covs = view_lr
            .leaf_lowrank_covariances(&DecodeBudget::default())
            .unwrap();
        assert_eq!(covs.len(), view_lr.header().leaf_count as usize);
        for lc in &covs {
            assert!(lc.rank <= 3);
            assert!(lc.sigma_res_sq >= 0.0 && lc.sigma_res_sq.is_finite());
            assert_eq!(lc.factors.len(), lc.rank as usize);
            for f in &lc.factors {
                assert_eq!(f.len(), 16);
            }
        }
    }
}

#[test]
fn vuxb_lowrank_cov_rejects_corrupt_rank_or_negative_residual_var() {
    // Hand-craft a minimal 1-leaf f64 VUXB with FLAG_HAS_LEAF_LOWRANK_COV = 0x0100, then corrupt rank=4 and sigma_res_sq=-1.
    let make_lr_vuxb = |rank: u8, sigma_res_sq: f64| -> Vec<u8> {
        let mut buf = vec![0u8; 64];
        for v in [1.0f64, 2.0, 1.5, 0.5] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        let tree_off = buf.len() as u64;
        buf.push(NODE_TAG_LEAF);
        buf.push(LEAF_FLAG_ZERO_VARIANCE);
        buf.extend_from_slice(&0u32.to_le_bytes()); // leaf_id
        buf.extend_from_slice(&2u32.to_le_bytes()); // point_count
        buf.extend_from_slice(&1.5f64.to_le_bytes()); // centroid
        buf.push(rank);
        buf.extend_from_slice(&sigma_res_sq.to_le_bytes());
        for _ in 0..rank {
            buf.extend_from_slice(&0.25f64.to_le_bytes());
        }
        buf.extend_from_slice(&0u32.to_le_bytes()); // residual_byte_len = 0
        let footer_off = buf.len() as u64;
        let tree_len = footer_off - tree_off;

        let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION | FLAG_HAS_LEAF_LOWRANK_COV;
        buf[0..6].copy_from_slice(&VUXB_MAGIC_VERSION);
        buf[6..8].copy_from_slice(&flags.to_le_bytes());
        buf[8..12].copy_from_slice(&1u32.to_le_bytes());
        buf[12..20].copy_from_slice(&2u64.to_le_bytes());
        buf[20..24].copy_from_slice(&1u32.to_le_bytes());
        buf[24..28].copy_from_slice(&1u32.to_le_bytes());
        buf[30] = 16;
        buf[31] = 16;
        buf[32..36].copy_from_slice(&64u32.to_le_bytes());
        buf[36..44].copy_from_slice(&tree_off.to_le_bytes());
        buf[44..52].copy_from_slice(&tree_len.to_le_bytes());
        buf[52..60].copy_from_slice(&footer_off.to_le_bytes());
        let hc = crc32_ieee(&buf[0..60]);
        buf[60..64].copy_from_slice(&hc.to_le_bytes());
        let pc = crc32_ieee(&buf[0..footer_off as usize]);
        buf.extend_from_slice(&pc.to_le_bytes());
        buf
    };

    let valid = make_lr_vuxb(1, 0.01);
    let vv = VuxbView::parse(&valid).unwrap();
    assert!(vv.query_point(&[1.5]).unwrap().is_some());

    let bad_rank = make_lr_vuxb(4, 0.01);
    let vr = VuxbView::parse(&bad_rank).unwrap();
    assert_eq!(vr.query_point(&[1.5]), Err(VuxError::CorruptStream));

    let neg_var = make_lr_vuxb(1, -0.01);
    let vn = VuxbView::parse(&neg_var).unwrap();
    assert_eq!(vn.query_point(&[1.5]), Err(VuxError::CorruptStream));
}

#[test]
fn stiefel_project_leaf_splat_reconstructs_exact_marginal_covariance_and_gamut() {
    let dims = 16usize;
    let data = make_n16_manifold(128, 777);
    let mut diag = Vec::new();
    let cfg = DataBspConfig {
        strategy: SplitStrategy::HybridBfos,
        precision: DataPrecision::F64,
        lossless: true,
        min_leaf_size: 16,
        store_stiefel_init: true,
        store_leaf_lowrank_cov: true,
        ..DataBspConfig::default()
    };
    let bytes = encode_vuxb(&data, 128, dims, &cfg, &mut diag).unwrap();
    let view = VuxbView::parse(&bytes).unwrap();
    let frame0 = view.stiefel_init().unwrap().unwrap();
    let (g_mean, g_scale) = view.global_mean_and_scale();
    let covs = view
        .leaf_lowrank_covariances(&DecodeBudget::default())
        .unwrap();

    // Evolve along a deterministic N=16 tangent to test non-PCA arbitrary Stiefel frame too.
    let mut tangent = vec![[0.0; 3]; dims];
    for (j, row) in tangent.iter_mut().enumerate() {
        row[0] = 0.05 * sin_f64((j + 1) as f64);
        row[1] = 0.04 * cos_f64((j + 2) as f64);
        row[2] = 0.03 * sin_f64((j * 2 + 1) as f64);
    }
    let frame_evolved = frame0.evolve_geodesic(&tangent, 0.85).unwrap();

    for frame in [&frame0, &frame_evolved] {
        for lc in &covs {
            let factor_refs: Vec<&[f64]> = lc.factors.iter().map(|v| v.as_slice()).collect();
            // Add explicit residual_var >= 0.05 so all 3 eigenvalues stay well above the 1e-4 floor.
            let res_var = lc.sigma_res_sq.max(0.05);
            let proj = frame
                .project_leaf_splat(
                    lc.leaf_id,
                    &lc.centroid,
                    &factor_refs,
                    res_var,
                    &g_mean,
                    &g_scale,
                    0.8,
                )
                .unwrap();

            assert_eq!(proj.leaf_id, lc.leaf_id);
            assert!(proj.splat.color.c <= OKLCH_CYLINDER_C0 + 1.0e-12);
            assert!(oklch_to_linear_srgb_unclamped(proj.splat.color).unwrap().in_srgb_unit_cube());

            // Independently compute exact Y^T (U_k U_k^T + res_var * I_N) Y.
            let mut exact = [[0.0f64; 3]; 3];
            for (r, row) in exact.iter_mut().enumerate() {
                row[r] = res_var;
            }
            for f in &factor_refs {
                let mut yt_f = [0.0f64; 3];
                for j in 0..dims {
                    yt_f[0] += frame.basis[j][0] * f[j];
                    yt_f[1] += frame.basis[j][1] * f[j];
                    yt_f[2] += frame.basis[j][2] * f[j];
                }
                for r in 0..3 {
                    for c in 0..3 {
                        exact[r][c] += yt_f[r] * yt_f[c];
                    }
                }
            }

            let recon = proj.splat.covariance_3d();
            let mut frob_err_sq = 0.0f64;
            for (r, exact_row) in exact.iter().enumerate() {
                for (c, &ex_val) in exact_row.iter().enumerate() {
                    let d = recon.m[r][c] - ex_val;
                    frob_err_sq += d * d;
                }
            }
            let frob_err = sqrt_f64(frob_err_sq);
            assert!(
                frob_err <= 1.0e-11,
                "marginal 3D covariance Frobenius error {frob_err} > 1e-11"
            );
        }
    }
}

#[test]
fn vuxs_roundtrip_18_bytes_per_splat_and_exact_knn_frustum_lod() {
    let mut rng = Rng64::new(0x5655_5853);
    let n = 1_024usize;
    let mut splats = Vec::with_capacity(n);
    for i in 0..n {
        let theta = rng.next_f64() * 2.0 * PI;
        let r = 0.5 + 3.5 * rng.next_f64();
        let center = Vec3::new(
            r * cos_f64(theta),
            (rng.next_f64() - 0.5) * 3.0,
            r * sin_f64(theta),
        );
        let scale = Vec3::new(
            0.02 + 0.25 * rng.next_f64(),
            0.02 + 0.25 * rng.next_f64(),
            0.02 + 0.25 * rng.next_f64(),
        );
        let q = [
            rng.next_gauss(),
            rng.next_gauss(),
            rng.next_gauss(),
            rng.next_gauss(),
        ];
        let color = OklchColor::new(
            0.25 + 0.65 * rng.next_f64(),
            0.02 + 0.16 * rng.next_f64(),
            rng.next_f64() * 2.0 * PI,
            1.0,
        );
        splats.push(
            GaussianSplat3D::new_normalized(
                center,
                scale,
                q,
                0.1 + 0.85 * rng.next_f64(),
                color,
                0,
                0,
                i as u32,
            )
            .unwrap(),
        );
    }

    let encoded = encode_vuxs(&splats).unwrap();
    let bytes_per_splat = (encoded.len() as f64) / (n as f64);
    assert!(
        bytes_per_splat <= 18.0,
        ".vuxs exceeded 18 B/splat budget: {bytes_per_splat:.3} B/splat ({} B)",
        encoded.len()
    );

    let view = VuxsView::parse(&encoded).unwrap();
    assert_eq!(view.splat_count(), n);
    let budget = DecodeBudget::default();
    let decoded = view.decode_all(&budget).unwrap();
    assert_eq!(decoded.len(), n);

    // Verify k-NN exact parity vs brute force across 5 probe locations & k values.
    for (ti, target) in [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(2.5, 0.8, -1.2),
        Vec3::new(-3.0, -1.0, 2.0),
        Vec3::new(10.0, 5.0, 10.0),
        Vec3::new(0.2, -0.3, 1.7),
    ]
    .iter()
    .enumerate()
    {
        for k in [1usize, 8, 32] {
            let got = view.query_knn(*target, k, &budget).unwrap();
            let mut brute: Vec<f64> = decoded
                .iter()
                .map(|s| (s.center - *target).length())
                .collect();
            brute.sort_by(|a, b| a.total_cmp(b));
            assert_eq!(got.len(), k);
            for (rank, (d_got, _)) in got.iter().enumerate() {
                assert!(
                    abs_f64(*d_got - brute[rank]) <= 1.0e-12,
                    "k-NN mismatch probe {ti} k={k} rank={rank}: got={d_got} brute={}",
                    brute[rank]
                );
            }
        }
    }

    // Verify frustum query exact parity vs brute force (perspective + orthographic).
    let vp = Viewport::new(640, 480, 1.0, 8);
    let cam_persp = Camera3D {
        eye: Vec3::new(0.0, 0.5, 6.0),
        target: Vec3::new(0.5, 0.0, 0.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        fov_y_rad: PI / 4.0,
        z_near: 2.0,
        z_far: 9.0,
        zoom: 1.0,
        orthographic: false,
    };
    let mut cam_ortho = cam_persp;
    cam_ortho.orthographic = true;

    for cam in [cam_persp, cam_ortho] {
        let got = view.query_frustum(&cam, vp, &budget).unwrap();
        let brute: Vec<GaussianSplat3D> = decoded
            .iter()
            .copied()
            .filter(|s| point_in_frustum(&cam, vp, s.center).unwrap())
            .collect();
        assert_eq!(
            got.len(),
            brute.len(),
            "frustum count mismatch: got={} vs brute={}",
            got.len(),
            brute.len()
        );
        // Verify exact coordinate multiset match (no missing/extra splats).
        let mut got_pos: Vec<[u64; 3]> = got
            .iter()
            .map(|s| [s.center.x.to_bits(), s.center.y.to_bits(), s.center.z.to_bits()])
            .collect();
        let mut brute_pos: Vec<[u64; 3]> = brute
            .iter()
            .map(|s| [s.center.x.to_bits(), s.center.y.to_bits(), s.center.z.to_bits()])
            .collect();
        got_pos.sort();
        brute_pos.sort();
        assert_eq!(got_pos, brute_pos);
    }

    // Verify multi-scale LOD decoding
    for max_s in [1usize, 8, 16, 128, 2000] {
        let lod = view.decode_lod(max_s, &budget).unwrap();
        assert!(!lod.is_empty());
        assert!(lod.len() <= max_s.min(n));
    }

    // Verify empty round-trip & corruption/budget rejection
    let empty_bytes = encode_vuxs(&[]).unwrap();
    let empty_view = VuxsView::parse(&empty_bytes).unwrap();
    assert_eq!(empty_view.splat_count(), 0);
    assert!(empty_view.decode_all(&budget).unwrap().is_empty());
    assert!(empty_view.query_knn(Vec3::ZERO, 4, &budget).unwrap().is_empty());

    let mut bad_crc = encoded.clone();
    bad_crc[100] ^= 0xFF;
    assert_eq!(VuxsView::parse(&bad_crc).unwrap_err(), VuxError::ChecksumMismatch);

    let tiny_budget = DecodeBudget {
        max_records: 10,
        max_alloc_bytes: 1024,
    };
    assert!(matches!(
        view.decode_all(&tiny_budget),
        Err(VuxError::ResourceLimitExceeded { .. })
    ));
}
