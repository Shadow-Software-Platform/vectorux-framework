//! Gate 2 Adversarial & Boundary Probes for `vux-bsp` (`VUXB` `0x0100`, `StiefelFrame`, `.vuxs`).

#[cfg(all(feature = "f64", feature = "alloc", feature = "splat"))]
mod challenger_bsp_probes {
    use vux_bsp::*;
    use vux_math::{
        Camera3D, GaussianSplat3D, OklchColor, Vec3, Viewport, VuxError, crc32_ieee,
    };

    fn craft_vuxb_lowrank(rank: u8, sigma_res_sq: f64, factor_val: f64, truncate_factors: usize, trailing_junk: usize) -> Vec<u8> {
        let dims = 1usize;
        let mut buf = vec![0u8; 64];
        // Global min, max, mean, scale (4 * 1 * 8 = 32 bytes)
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
        let total_factor_floats = (rank as usize) * dims;
        for i in 0..total_factor_floats.saturating_sub(truncate_factors) {
            let _ = i;
            buf.extend_from_slice(&factor_val.to_le_bytes());
        }
        buf.extend_from_slice(&0u32.to_le_bytes()); // residual_byte_len = 0
        buf.resize(buf.len() + trailing_junk, 0xAA);
        let footer_off = buf.len() as u64;
        let tree_len = footer_off - tree_off;

        let flags = FLAG_LOSSLESS | FLAG_F64_PRECISION | FLAG_HAS_LEAF_LOWRANK_COV;
        buf[0..6].copy_from_slice(&VUXB_MAGIC_VERSION);
        buf[6..8].copy_from_slice(&flags.to_le_bytes());
        buf[8..12].copy_from_slice(&(dims as u32).to_le_bytes());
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
    }

    #[test]
    fn vuxb_0x0100_rejects_malformed_rank_nan_truncation_and_trailing_garbage() {
        // rank = 4 (> 3)
        let bad_rank = craft_vuxb_lowrank(4, 0.01, 0.2, 0, 0);
        let vr = VuxbView::parse(&bad_rank).unwrap();
        assert_eq!(vr.query_point(&[1.5]), Err(VuxError::CorruptStream));
        assert_eq!(vr.decode_all(&DecodeBudget::default()), Err(VuxError::CorruptStream));
        assert_eq!(vr.leaf_lowrank_covariances(&DecodeBudget::default()), Err(VuxError::CorruptStream));

        // NaN sigma_res_sq
        let nan_var = craft_vuxb_lowrank(1, f64::NAN, 0.2, 0, 0);
        let vn = VuxbView::parse(&nan_var).unwrap();
        assert_eq!(vn.query_point(&[1.5]), Err(VuxError::CorruptStream));
        assert_eq!(vn.leaf_lowrank_covariances(&DecodeBudget::default()), Err(VuxError::CorruptStream));

        // Inf factor
        let inf_fac = craft_vuxb_lowrank(2, 0.01, f64::INFINITY, 0, 0);
        let vf = VuxbView::parse(&inf_fac).unwrap();
        assert_eq!(vf.query_point(&[1.5]), Err(VuxError::CorruptStream));
        assert_eq!(vf.leaf_lowrank_covariances(&DecodeBudget::default()), Err(VuxError::CorruptStream));

        // Truncated factor payload
        let trunc = craft_vuxb_lowrank(2, 0.01, 0.2, 1, 0);
        let vt = VuxbView::parse(&trunc).unwrap();
        assert_eq!(vt.query_point(&[1.5]), Err(VuxError::CorruptStream));
        assert_eq!(vt.decode_all(&DecodeBudget::default()), Err(VuxError::CorruptStream));

        // Trailing garbage inside leaf
        let junk = craft_vuxb_lowrank(1, 0.01, 0.2, 0, 3);
        let vj = VuxbView::parse(&junk).unwrap();
        assert_eq!(vj.query_point(&[1.5]), Err(VuxError::CorruptStream));
    }

    #[test]
    fn stiefel_project_leaf_splat_boundary_rejections() {
        let frame = StiefelFrame::canonical(6).unwrap();
        let zero6 = [0.0; 6];
        let one6 = [1.0; 6];

        // >3 lowrank factors rejected
        assert_eq!(
            frame.project_leaf_splat(0, &zero6, &[&zero6, &zero6, &zero6, &zero6], 0.1, &zero6, &one6, 0.5),
            Err(VuxError::InvalidDimension)
        );
        // Negative residual_var rejected
        assert_eq!(
            frame.project_leaf_splat(0, &zero6, &[&zero6], -1.0e-6, &zero6, &one6, 0.5),
            Err(VuxError::InvalidDimension)
        );
        // NaN factor rejected
        let nan6 = [0.0, f64::NAN, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(
            frame.project_leaf_splat(0, &zero6, &[&nan6], 0.1, &zero6, &one6, 0.5),
            Err(VuxError::NonFiniteInput)
        );
        // Factor dimension mismatch rejected
        assert_eq!(
            frame.project_leaf_splat(0, &zero6, &[&[0.0; 5]], 0.1, &zero6, &one6, 0.5),
            Err(VuxError::InvalidDimension)
        );
    }

    #[test]
    fn vuxs_header_lod_and_oob_fuzz_rejections() {
        let mut splats = Vec::new();
        for i in 0..64usize {
            splats.push(
                GaussianSplat3D::new_checked(
                    Vec3::new((i as f64) * 0.1, ((i % 8) as f64) * 0.2, -1.0),
                    Vec3::new(0.05, 0.05, 0.05),
                    [1.0, 0.0, 0.0, 0.0],
                    0.8,
                    OklchColor::new(0.6, 0.05, 1.0, 1.0),
                    0,
                    0,
                    i as u32,
                )
                .unwrap(),
            );
        }
        let valid = encode_vuxs(&splats).unwrap();

        let resign = |mut buf: Vec<u8>| -> Vec<u8> {
            let hcrc = crc32_ieee(&buf[0..72]);
            buf[72..76].copy_from_slice(&hcrc.to_le_bytes());
            let end = buf.len() - 4;
            let pcrc = crc32_ieee(&buf[0..end]);
            buf[end..].copy_from_slice(&pcrc.to_le_bytes());
            buf
        };

        // 1. Truncated stream
        assert_eq!(VuxsView::parse(&valid[..40]).unwrap_err(), VuxError::InvalidFormat);
        assert_eq!(VuxsView::parse(&valid[..valid.len() - 1]).unwrap_err(), VuxError::CorruptStream);

        // 2. Unsupported flags
        let mut bad_flags = valid.clone();
        bad_flags[6..8].copy_from_slice(&0x0002u16.to_le_bytes());
        assert_eq!(
            VuxsView::parse(&resign(bad_flags)).unwrap_err(),
            VuxError::UnsupportedFlags(0x0002)
        );

        // 3. Invalid sh_degree = 4
        let mut bad_sh = valid.clone();
        bad_sh[20] = 4;
        assert_eq!(VuxsView::parse(&resign(bad_sh)).unwrap_err(), VuxError::CorruptStream);

        // 4. Forged splat_count = u32::MAX (integer overflow / length mismatch)
        let mut forged_cnt = valid.clone();
        forged_cnt[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(
            VuxsView::parse(&resign(forged_cnt)).unwrap_err(),
            VuxError::CorruptStream
        );

        // 5. Inverted pos_max < pos_min
        let mut inv_bounds = valid.clone();
        inv_bounds[24..28].copy_from_slice(&100.0f32.to_le_bytes());
        assert_eq!(
            VuxsView::parse(&resign(inv_bounds)).unwrap_err(),
            VuxError::CorruptStream
        );

        // 6. NaN log_scale_max
        let mut nan_ls = valid.clone();
        nan_ls[60..64].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(VuxsView::parse(&resign(nan_ls)).unwrap_err(), VuxError::CorruptStream);

        // 7. Mismatched lod_count
        let mut bad_lod = valid.clone();
        let orig_lod = u32::from_le_bytes([bad_lod[12], bad_lod[13], bad_lod[14], bad_lod[15]]);
        bad_lod[12..16].copy_from_slice(&(orig_lod + 1).to_le_bytes());
        assert_eq!(
            VuxsView::parse(&resign(bad_lod)).unwrap_err(),
            VuxError::CorruptStream
        );

        // 8. Empty splat_count == 0 with non-zero vuxb_byte_len
        let mut empty_forged = encode_vuxs(&[]).unwrap();
        empty_forged[16..20].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(
            VuxsView::parse(&resign(empty_forged)).unwrap_err(),
            VuxError::CorruptStream
        );

        // 9. Boundary decode_lod(0), decode_lod(1), and query_knn(k=0) / budget limits
        let view = VuxsView::parse(&valid).unwrap();
        let b_ok = DecodeBudget::default();
        assert!(view.decode_lod(0, &b_ok).unwrap().is_empty());
        assert_eq!(view.decode_lod(1, &b_ok).unwrap().len(), 1);
        assert!(view.query_knn(Vec3::ZERO, 0, &b_ok).unwrap().is_empty());

        let tiny = DecodeBudget {
            max_records: 4,
            max_alloc_bytes: 512,
        };
        assert!(matches!(
            view.decode_lod(10, &tiny),
            Err(VuxError::ResourceLimitExceeded { .. })
        ));
        assert!(matches!(
            view.query_knn(Vec3::ZERO, 10, &tiny),
            Err(VuxError::ResourceLimitExceeded { .. })
        ));
        let cam = Camera3D {
            eye: Vec3::new(3.0, 0.5, 10.0),
            target: Vec3::new(3.0, 0.5, -1.0),
            up: Vec3::Y,
            fov_y_rad: 1.0,
            z_near: 0.1,
            z_far: 50.0,
            zoom: 1.0,
            orthographic: false,
        };
        assert!(matches!(
            view.query_frustum(&cam, Viewport::new(320, 240, 1.0, 8), &tiny),
            Err(VuxError::ResourceLimitExceeded { .. })
        ));
    }
}
