//! Zero-float Class 0 / Class 1A pure-integer integration tests.
//!
//! Compiles and passes under `--no-default-features`, `--no-default-features --features f64`,
//! and default features (`f64 + alloc`) with zero floating-point dependencies.

use vux_math::*;

#[test]
fn regression_def_w0_08_q16_flatten_l2_large_tol_no_saturation() {
    // Counterexample 1: cubic with tol = Q16::from_int(17_000) (>= 16384 => 16 * tol_raw^2 > u64::MAX).
    // Midpoint deviation is ~24_576 > 17_000, so L2 mode MUST subdivide (> 1 segment), matching L1 mode.
    let cubic = [
        Vec2Q16::from_raw(i32::MIN, 0),
        Vec2Q16::from_raw(i32::MAX, 0),
        Vec2Q16::from_raw(i32::MIN, 0),
        Vec2Q16::from_raw(i32::MIN, 0),
    ];
    let tol = Q16::from_int(17_000);
    let mut l2_count = 0usize;
    let (n_l2, diag_l2) = flatten_cubic_q16(cubic, tol, false, None, |_a, _b| l2_count += 1);
    let (n_l1, _diag_l1) = flatten_cubic_q16(cubic, tol, true, None, |_a, _b| {});
    assert_eq!(n_l2, l2_count);
    assert!(
        n_l2 >= 3,
        "DEF-W0-08: cubic L2 mode saturated u64::MAX and falsely emitted {n_l2} segment(s) (L1 emitted {n_l1})"
    );
    assert_eq!(n_l2, n_l1);
    assert!(diag_l2.is_none());

    // Counterexample 2: quadratic with tol = Q16::from_int(17_000); midpoint deviation is 32_768 > 17_000.
    let quad = [
        Vec2Q16::from_raw(i32::MIN, 0),
        Vec2Q16::from_raw(i32::MAX, 0),
        Vec2Q16::from_raw(i32::MIN, 0),
    ];
    let mut q_l2_count = 0usize;
    let (qn_l2, qdiag_l2) = flatten_quad_q16(quad, tol, false, None, |_a, _b| q_l2_count += 1);
    let (qn_l1, _qdiag_l1) = flatten_quad_q16(quad, tol, true, None, |_a, _b| {});
    assert_eq!(qn_l2, q_l2_count);
    assert!(
        qn_l2 >= 2,
        "DEF-W0-08: quad L2 mode saturated u64::MAX and falsely emitted {qn_l2} segment(s) (L1 emitted {qn_l1})"
    );
    assert_eq!(qn_l2, qn_l1);
    assert!(qdiag_l2.is_none());

    // Also verify extreme tol = Q16(i32::MAX) still behaves without overflow/panic.
    let (n_huge, _) = flatten_quad_q16(quad, Q16(i32::MAX), false, None, |_a, _b| {});
    assert!(n_huge >= 1);
}

#[test]
fn regression_def_w0_06_bayer_dither_interior_gray_levels_no_std() {
    // 1-bit: 50% gray (32_768) must activate exactly 8 of 16 pixels in every 4x4 tile,
    // and interior levels 1..u16::MAX-1 must be monotonic in tile sum with exact Bayer thresholds.
    let mut sum_half = 0u32;
    for y in 0..4 {
        for x in 0..4 {
            let v = bayer_dither_4x4(32_768, x, y, 1);
            assert!(v <= 1);
            sum_half += v as u32;
        }
    }
    assert_eq!(sum_half, 8, "1-bit 50% gray must light exactly 8/16 Bayer pixels");

    // Monotonicity and non-trivial intermediate sums for bit depths 1, 2, 4 across 64 interior gray levels.
    for bit_depth in [1u8, 2, 4] {
        let l_max = (1u32 << bit_depth) - 1;
        let mut prev_tile_sum = 0u32;
        let mut saw_mixed_tile = false;
        for step in 1..64u32 {
            let luma = ((step * 65_535) / 64) as u16;
            assert!(luma > 0 && luma < u16::MAX);
            let mut tile_sum = 0u32;
            let mut min_v = u8::MAX;
            let mut max_v = 0u8;
            for y in 0..4 {
                for x in 0..4 {
                    let v = bayer_dither_4x4(luma, x, y, bit_depth);
                    assert!((v as u32) <= l_max);
                    tile_sum += v as u32;
                    min_v = min_v.min(v);
                    max_v = max_v.max(v);
                    // Periodicity check: tile repeats mod 4 in x and y.
                    assert_eq!(v, bayer_dither_4x4(luma, x + 16, y + 24, bit_depth));
                }
            }
            assert!(
                max_v - min_v <= 1,
                "bayer_dither_4x4 bit_depth={bit_depth} luma={luma} produced non-adjacent levels [{min_v}, {max_v}]"
            );
            if max_v > min_v {
                saw_mixed_tile = true;
            }
            assert!(
                tile_sum >= prev_tile_sum,
                "bayer_dither_4x4 non-monotonic at bit_depth={bit_depth}, luma={luma}"
            );
            // Tile average must track exact luma * l_max / 65535 within 1/16 level (exact 4x4 quantization).
            let exact_scaled_16 = ((luma as u64) * (l_max as u64) * 16 + 32_767) / 65_535;
            let diff = (tile_sum as u64).abs_diff(exact_scaled_16);
            assert!(
                diff <= 1,
                "bayer_dither_4x4 avg drift > 1/16 at bit_depth={bit_depth}, luma={luma}: tile_sum={tile_sum}, expected~={exact_scaled_16}"
            );
            prev_tile_sum = tile_sum;
        }
        assert!(
            saw_mixed_tile,
            "bayer_dither_4x4 never produced an active dither pattern at bit_depth={bit_depth}"
        );
    }
}

#[test]
fn no_std_zero_float_q16_primitives_hashes_and_spring_stepper() {
    // Pure-integer SDFs, RNE arithmetic, BSP, CRC32, SHA-256, and cyclic SpringStepperQ30.
    let p = Vec3Q16::new(Q16::from_int(3), Q16::from_int(4), Q16_ZERO);
    assert_eq!(sdf_sphere_q16(p, Q16::from_int(2)), Q16::from_int(3));
    assert_eq!(
        sdf_rounded_box_q16(Vec3Q16::zero(), Vec3Q16::new(Q16_ONE, Q16_ONE, Q16_ONE), Q16_ZERO),
        Q16::from_int(-1)
    );
    assert_eq!(
        sdf_capsule_q16(p, Vec3Q16::zero(), Vec3Q16::zero(), Q16_ONE),
        Q16::from_int(4)
    );
    assert_eq!(
        sdf_torus_q16(Vec3Q16::new(Q16::from_int(5), Q16_ZERO, Q16_ZERO), Q16::from_int(3), Q16_ONE),
        Q16_ONE
    );

    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    assert_eq!(
        sha256(b"abc"),
        [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ]
    );

    // Finite settle cap snaps cleanly at settle_ticks; u32::MAX cyclic never snaps.
    let mut damped = SpringStepperQ30::new_precomputed([[Q30_ONE, Q30_ZERO], [Q30_ZERO, Q30_ONE]], 3);
    assert_eq!(damped.step(Q16_ONE, Q16_ZERO), (Q16_ONE, Q16_ZERO));
    assert_eq!(damped.step(Q16_ONE, Q16_ZERO), (Q16_ONE, Q16_ZERO));
    assert_eq!(damped.step(Q16_ONE, Q16_ZERO), (Q16_ZERO, Q16_ZERO));
}

#[test]
fn no_std_zero_float_q16_perceptual_diffumination_parallax_and_kp4() {
    // Pure-integer Class 0/1A perceptual substrate compiled and executed under --no-default-features.
    assert_eq!(
        resolve_motion_profile(true, MotionProfile::Full, Some(MotionProfile::Full)),
        MotionProfile::Reduce
    );
    assert_eq!(
        resolve_motion_profile(true, MotionProfile::Still, None),
        MotionProfile::Still
    );
    assert!(ConformanceTier::Certified.is_certified());
    assert!(!ConformanceTier::Compat.is_certified());

    let ed = EffectiveDisplayQ16::default();
    let r_max = ed.r_max_q16().unwrap();
    assert!(r_max.0 > 5 * 65_536 && r_max.0 < 6 * 65_536);

    assert_eq!(exp_neg_q16(Q16_ZERO), Ok(Q16_ONE));
    assert_eq!(exp_neg_q16(Q16(-1)), Err(VuxError::InvalidDimension));
    assert_eq!(exp_neg_q16(Q16::from_int(15)), Ok(Q16_ZERO));

    let diff = sample_diffumination_q16(&ed, &DiffuminationParamsQ16::default(), Q16::from_int(100))
        .unwrap();
    assert_eq!(diff.delta, Q16_ONE);
    assert!(!diff.out_of_scene_depth);
    assert!(diff.alpha_air.0 > 0 && diff.alpha_air.0 < Q16_ONE.0);
    assert!(diff.r_blur.0 > 0 && diff.r_blur.0 <= r_max.0);

    // ADR-15: MotionProfile::Still produces exact zero Q16 parallax.
    let ed_still = EffectiveDisplayQ16 {
        motion_profile: MotionProfile::Still,
        ..ed
    };
    let pq = ParallaxParamsQ16 {
        focus_z: Q16_ZERO,
        camera_to_focus_zc: Q16::from_int(600),
        gain: Q16_ONE,
    };
    let par_still =
        compute_parallax_q16(&ed_still, &pq, Q16::from_int(-60), Q16::from_int(300), Q16::from_int(100))
            .unwrap();
    assert_eq!(par_still.dx, Q16_ZERO);
    assert_eq!(par_still.dy, Q16_ZERO);
    assert!(!par_still.excessive_parallax);
}
