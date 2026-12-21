//! Integration tests for `vux_math::fixed` & `vux_math::scene_prim_q16` (Story E1-S1, V-01, V-02, V-06, V-07, V-12).

use core::mem::size_of;
use vux_math::*;

struct XorShift64(u64);
impl XorShift64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn next_f64_signed(&mut self) -> f64 {
        let u = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        2.0 * u - 1.0
    }
    fn next_range(&mut self, lo: f64, hi: f64) -> f64 {
        let u = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        lo + (hi - lo) * u
    }
}

#[test]
fn q16_portable_rne_shifts_and_extremes() {
    // Exact half-way ties round to even: +2.5 -> +2, +3.5 -> +4, -2.5 -> -2, -3.5 -> -4
    assert_eq!(round_rne_shift_i64(5, 1), 2);
    assert_eq!(round_rne_shift_i64(7, 1), 4);
    assert_eq!(round_rne_shift_i64(-5, 1), -2);
    assert_eq!(round_rne_shift_i64(-7, 1), -4);

    // Q16.16 shift=16 ties
    assert_eq!(round_rne_shift_i64((2 << 16) + (1 << 15), 16), 2);
    assert_eq!(round_rne_shift_i64((3 << 16) + (1 << 15), 16), 4);
    assert_eq!(round_rne_shift_i64(-((3 << 16) + (1 << 15)), 16), -4);

    // Boundary shifts and i64::MIN / i64::MAX (zero signed UB)
    assert_eq!(round_rne_shift_i64(i64::MIN, 0), i64::MIN);
    assert_eq!(round_rne_shift_i64(i64::MAX, 0), i64::MAX);
    assert_eq!(round_rne_shift_i64(i64::MIN, 1), -(1i64 << 62));
    assert_eq!(round_rne_shift_i64(i64::MAX, 1), 1i64 << 62);
    assert_eq!(round_rne_shift_i64(i64::MIN, 63), -1);
    assert_eq!(round_rne_shift_i64(i64::MIN, 64), 0);
    assert_eq!(round_rne_shift_i64(i64::MAX, 64), 0);
    assert_eq!(round_rne_shift_i64(i64::MIN, 128), 0);
}

#[test]
fn q16_arithmetic_div_and_i32_min_safety() {
    // Zero denominator saturation
    assert_eq!(round_div_q16(Q16(1), Q16(0)), Q16(i32::MAX));
    assert_eq!(round_div_q16(Q16(0), Q16(0)), Q16(i32::MAX));
    assert_eq!(round_div_q16(Q16(-1), Q16(0)), Q16(i32::MIN));
    assert_eq!(round_div_q16(Q16(i32::MIN), Q16(-1)), Q16(i32::MAX));

    // i32::MIN safety across dot64_q32, cross64_q32, norm_q16, bsp_eval_q46
    let min_v = Vec3Q16::from_raw(i32::MIN, i32::MIN, i32::MIN);
    let _ = dot64_q32(min_v, min_v);
    let _ = cross64_q32(min_v, Vec3Q16::from_raw(i32::MAX, i32::MIN, i32::MAX));
    assert_eq!(norm_q16(min_v), Q16(i32::MAX));
    let _ = bsp_eval_q46([Q30(i32::MIN), Q30(i32::MIN), Q30(i32::MIN)], Q16(i32::MIN), min_v);

    // Domain checks on dot64_q32_checked
    let ok_v = Vec3Q16::from_raw(Q16_DOMAIN_MAX_RAW, Q16_DOMAIN_MIN_RAW, 0);
    assert!(dot64_q32_checked(ok_v, ok_v).is_ok());
    let oob_v = Vec3Q16::from_raw(Q16_DOMAIN_MAX_RAW + 1, 0, 0);
    assert_eq!(dot64_q32_checked(oob_v, ok_v), Err(VuxError::OutOfDomainQ16));

    // RNE division accuracy across 10,000 random pairs
    let mut rng = XorShift64(20261127);
    let mut max_err = 0.0f64;
    for _ in 0..10_000 {
        let a = rng.next_range(-100.0, 100.0);
        let mut b = rng.next_range(-100.0, 100.0);
        if b.abs() < 0.5 {
            b = if b >= 0.0 { 0.5 } else { -0.5 };
        }
        let qa = q16_from_f64_checked(a).unwrap();
        let qb = q16_from_f64_checked(b).unwrap();
        let qd = round_div_q16(qa, qb);
        let exact = q16_to_f64(qa) / q16_to_f64(qb);
        let err = (q16_to_f64(qd) - exact).abs();
        if err > max_err {
            max_err = err;
        }
    }
    assert!(
        max_err <= 7.63e-6,
        "round_div_q16 max err {max_err} exceeded 2^-17"
    );
}

#[test]
fn q16_norm_and_core_sdf_parity_10k_plus_adversarial() {
    let mut rng = XorShift64(20261127);
    let delta_q = 1.0 / 65_536.0;

    // 1. 10,000 stratified norm_q16 queries (zero 181.02 saturation cliff, exact down to 1 ULP)
    let mut max_norm_err = 0.0f64;
    for _ in 0..10_000 {
        let p = Vec3::new(
            rng.next_range(-128.0, 128.0),
            rng.next_range(-128.0, 128.0),
            rng.next_range(-128.0, 128.0),
        );
        let pq = vec3_to_q16_checked(p).unwrap();
        let exact_from_q = Vec3::new(q16_to_f64(pq.x), q16_to_f64(pq.y), q16_to_f64(pq.z)).length();
        let nq = q16_to_f64(norm_q16(pq));
        let err = (nq - exact_from_q).abs();
        if err > max_norm_err {
            max_norm_err = err;
        }
    }
    assert!(max_norm_err <= 0.5 * delta_q + 1e-12, "norm err {max_norm_err}");
    // 1 ULP vector exactness
    assert_eq!(norm_q16(Vec3Q16::from_raw(1, 0, 0)), Q16(1));
    assert_eq!(norm_q16(Vec3Q16::from_raw(1, 1, 1)), Q16(2));

    // 2. 10,000 random D_Q SDF queries across sphere, box, capsule, torus (<= 3 * Delta_Q)
    let mut max_sdf_err = 0.0f64;
    for _ in 0..2_500 {
        let p = Vec3::new(
            rng.next_range(-128.0, 128.0),
            rng.next_range(-128.0, 128.0),
            rng.next_range(-128.0, 128.0),
        );
        let pq = vec3_to_q16_checked(p).unwrap();
        let pf = Vec3::new(q16_to_f64(pq.x), q16_to_f64(pq.y), q16_to_f64(pq.z));

        // Sphere
        let r = q16_from_f64_checked(rng.next_range(0.002, 50.0)).unwrap();
        let e_sph = (q16_to_f64(q16_sdf_sphere(pq, r)) - sdf_sphere(pf, q16_to_f64(r)).unwrap()).abs();
        max_sdf_err = max_sdf_err.max(e_sph);

        // Rounded box
        let he = vec3_to_q16_checked(Vec3::new(
            rng.next_range(1.0, 40.0),
            rng.next_range(1.0, 40.0),
            rng.next_range(1.0, 40.0),
        ))
        .unwrap();
        let min_he = q16_to_f64(he.x).min(q16_to_f64(he.y)).min(q16_to_f64(he.z));
        let br = q16_from_f64_checked(rng.next_range(0.0, min_he)).unwrap();
        let hef = Vec3::new(q16_to_f64(he.x), q16_to_f64(he.y), q16_to_f64(he.z));
        let e_box = (q16_to_f64(q16_sdf_box(pq, he, br)) - sdf_rounded_box(pf, hef, q16_to_f64(br)).unwrap()).abs();
        max_sdf_err = max_sdf_err.max(e_box);

        // Capsule
        let a = vec3_to_q16_checked(Vec3::new(
            rng.next_range(-128.0, 128.0),
            rng.next_range(-128.0, 128.0),
            rng.next_range(-128.0, 128.0),
        ))
        .unwrap();
        let b = vec3_to_q16_checked(Vec3::new(
            rng.next_range(-128.0, 128.0),
            rng.next_range(-128.0, 128.0),
            rng.next_range(-128.0, 128.0),
        ))
        .unwrap();
        let af = Vec3::new(q16_to_f64(a.x), q16_to_f64(a.y), q16_to_f64(a.z));
        let bf = Vec3::new(q16_to_f64(b.x), q16_to_f64(b.y), q16_to_f64(b.z));
        let e_cap = (q16_to_f64(q16_sdf_capsule(pq, a, b, r)) - sdf_capsule(pf, af, bf, q16_to_f64(r)).unwrap()).abs();
        max_sdf_err = max_sdf_err.max(e_cap);

        // Torus
        let major = q16_from_f64_checked(rng.next_range(5.0, 60.0)).unwrap();
        let minor = q16_from_f64_checked(rng.next_range(0.05, q16_to_f64(major))).unwrap();
        let e_tor = (q16_to_f64(q16_sdf_torus(pq, major, minor))
            - sdf_torus(pf, q16_to_f64(major), q16_to_f64(minor)).unwrap())
        .abs();
        max_sdf_err = max_sdf_err.max(e_tor);
    }

    // 3. Adversarial full-span near-axis capsules (V-01 counterexamples) + 1,000 near-axis sweep
    let full_a = Vec3Q16::new(Q16::from_int(-128), Q16::from_int(-128), Q16::from_int(-128));
    let full_b = Vec3Q16::new(Q16::from_int(128), Q16::from_int(128), Q16::from_int(128));
    let full_p = Vec3Q16::new(Q16::from_int(127), Q16::from_int(128), Q16::from_int(128));
    let d_full_q = q16_to_f64(q16_sdf_capsule(full_p, full_a, full_b, Q16::from_int(1)));
    let d_full_f = sdf_capsule(
        Vec3::new(127.0, 128.0, 128.0),
        Vec3::new(-128.0, -128.0, -128.0),
        Vec3::new(128.0, 128.0, 128.0),
        1.0,
    )
    .unwrap();
    max_sdf_err = max_sdf_err.max((d_full_q - d_full_f).abs());

    // Small 0.00275 sphere/capsule & large (150, 150, 0) torus
    let p_small = vec3_to_q16_checked(Vec3::new(0.00275, 0.0, 0.0)).unwrap();
    let r_small = q16_from_f64_checked(0.001).unwrap();
    let e_small = (q16_to_f64(q16_sdf_sphere(p_small, r_small))
        - sdf_sphere(Vec3::new(q16_to_f64(p_small.x), 0.0, 0.0), q16_to_f64(r_small)).unwrap())
    .abs();
    max_sdf_err = max_sdf_err.max(e_small);

    let p_large_tor = Vec3Q16::new(Q16::from_int(150), Q16::from_int(150), Q16_ZERO);
    let e_large_tor = (q16_to_f64(q16_sdf_torus(p_large_tor, Q16::from_int(100), Q16::from_int(10)))
        - sdf_torus(Vec3::new(150.0, 150.0, 0.0), 100.0, 10.0).unwrap())
    .abs();
    max_sdf_err = max_sdf_err.max(e_large_tor);

    for _ in 0..1_000 {
        let t = rng.next_range(0.0, 1.0);
        let ax = -120.0;
        let bx = 120.0;
        let p = Vec3::new(
            ax + (bx - ax) * t + rng.next_range(-0.05, 0.05),
            ax + (bx - ax) * t + rng.next_range(-0.05, 0.05),
            ax + (bx - ax) * t + rng.next_range(-0.05, 0.05),
        );
        let pq = vec3_to_q16_checked(p).unwrap();
        let pf = Vec3::new(q16_to_f64(pq.x), q16_to_f64(pq.y), q16_to_f64(pq.z));
        let aq = Vec3Q16::new(Q16::from_int(-120), Q16::from_int(-120), Q16::from_int(-120));
        let bq = Vec3Q16::new(Q16::from_int(120), Q16::from_int(120), Q16::from_int(120));
        let e = (q16_to_f64(q16_sdf_capsule(pq, aq, bq, Q16::from_int(1)))
            - sdf_capsule(
                pf,
                Vec3::new(-120.0, -120.0, -120.0),
                Vec3::new(120.0, 120.0, 120.0),
                1.0,
            )
            .unwrap())
        .abs();
        max_sdf_err = max_sdf_err.max(e);
    }

    assert!(
        max_sdf_err <= 3.0 * delta_q,
        "max SDF parity error {max_sdf_err} exceeded 3*Delta_Q ({})",
        3.0 * delta_q
    );
}

#[test]
fn q30_depth16_rigid_chain_and_bsp_sign_parity() {
    let mut rng = XorShift64(20261127);

    // 1. 500 depth-16 SO(3) rigid chains at R_max = 128.0 (including theta = 0.37 rad)
    let mut max_drift = 0.0f64;
    for chain in 0..500 {
        let dir = Vec3::new(
            rng.next_f64_signed(),
            rng.next_f64_signed(),
            rng.next_f64_signed(),
        )
        .try_normalize()
        .unwrap();
        let p0 = dir * 128.0;
        // Ensure within [-128, 128] cube even along any rotated step: radius <= 128 keeps ||p||_inf <= 128!
        let mut pf = p0;
        let mut pq = vec3_to_q16_checked(p0).unwrap();

        for step in 0..16 {
            let axis = Vec3::new(
                rng.next_f64_signed(),
                rng.next_f64_signed(),
                rng.next_f64_signed(),
            )
            .try_normalize()
            .unwrap();
            let angle = if chain == 0 && step == 0 {
                0.37
            } else {
                rng.next_range(-PI, PI)
            };
            let m = Mat3::from_axis_angle(axis, angle).unwrap();
            let mq = Mat3Q30 {
                rows: [
                    [
                        q30_from_f64_checked(m.m[0][0]).unwrap(),
                        q30_from_f64_checked(m.m[0][1]).unwrap(),
                        q30_from_f64_checked(m.m[0][2]).unwrap(),
                    ],
                    [
                        q30_from_f64_checked(m.m[1][0]).unwrap(),
                        q30_from_f64_checked(m.m[1][1]).unwrap(),
                        q30_from_f64_checked(m.m[1][2]).unwrap(),
                    ],
                    [
                        q30_from_f64_checked(m.m[2][0]).unwrap(),
                        q30_from_f64_checked(m.m[2][1]).unwrap(),
                        q30_from_f64_checked(m.m[2][2]).unwrap(),
                    ],
                ],
            };
            pf = m.mul_vec(pf);
            pq = mat3_q30_vec(&mq, Vec3Q16::zero(), pq);
        }

        let pq_f = Vec3::new(q16_to_f64(pq.x), q16_to_f64(pq.y), q16_to_f64(pq.z));
        let drift = (pq_f - pf).length();
        if drift > max_drift {
            max_drift = drift;
        }
    }
    assert!(
        max_drift <= 4.3894e-4,
        "depth-16 SO(3) drift {max_drift} exceeded analytical ceiling 4.3894e-4"
    );

    // 2. Q2.30 BSP sign agreement across 40,000 queries outside |s_v| < 2^-14 (0 flips!)
    let slab = 1.0 / 16_384.0;
    let mut tested = 0usize;
    let mut flips = 0usize;
    while tested < 40_000 {
        let n = Vec3::new(
            rng.next_f64_signed(),
            rng.next_f64_signed(),
            rng.next_f64_signed(),
        )
        .try_normalize()
        .unwrap();
        let d = rng.next_range(-100.0, 100.0);
        let p = Vec3::new(
            rng.next_range(-128.0, 128.0),
            rng.next_range(-128.0, 128.0),
            rng.next_range(-128.0, 128.0),
        );
        let s_f = n.dot(p) - d;
        if s_f.abs() < slab {
            continue;
        }
        tested += 1;
        let nq = [
            q30_from_f64_checked(n.x).unwrap(),
            q30_from_f64_checked(n.y).unwrap(),
            q30_from_f64_checked(n.z).unwrap(),
        ];
        let dq = q16_from_f64_checked(d).unwrap();
        let pq = vec3_to_q16_checked(p).unwrap();
        let s_q = bsp_eval_q46(nq, dq, pq);
        if (s_f > 0.0 && s_q <= 0) || (s_f < 0.0 && s_q >= 0) {
            flips += 1;
        }
    }
    assert_eq!(flips, 0, "Q2.30 BSP had {flips}/{tested} sign flips outside 2^-14 slab");
}

#[test]
fn q16_smin_flatten_fd_bayer_and_sizes() {
    // V-07 Q16 smin_quad_q16 boundary (+16384, -16384): zero i32::MIN wraparound
    let a = Q16::from_int(16_384);
    let b = Q16::from_int(-16_384);
    assert_eq!(smin_quad_q16(a, b, Q16_ONE), b);
    let sm = smin_quad_q16(Q16_ONE, Q16_ONE, Q16_ONE);
    // min(1,1) - 0.25*1*1^2 = 0.75
    assert_eq!(sm, Q16((3 << 16) / 4));

    // Flatten quad & cubic with L1 fastpath (0 mul_64!) and depth cap warning
    let mut cnt = AluCycleCounter::new();
    let mut segs = 0usize;
    let (n_q, d_q) = flatten_quad_q16(
        [
            Vec2Q16::new(Q16_ZERO, Q16_ZERO),
            Vec2Q16::new(Q16::from_int(5), Q16::from_int(10)),
            Vec2Q16::new(Q16::from_int(10), Q16_ZERO),
        ],
        Q16(1 << 12), // 0.0625
        true,
        Some(&mut cnt),
        |_a, _b| segs += 1,
    );
    assert_eq!(n_q, segs);
    assert!(n_q >= 4);
    assert!(d_q.is_none());
    assert_eq!(cnt.mul_64, 0, "L1 fastpath must use zero 64-bit multiplies");
    assert_eq!(cnt.inner_loop_64bit_ops, 0);

    // Trigger depth cap with tiny 1-ULP tolerance on huge cubic span
    let (_n_c, d_c) = flatten_cubic_q16(
        [
            Vec2Q16::new(Q16::from_int(-128), Q16::from_int(-128)),
            Vec2Q16::new(Q16::from_int(-128), Q16::from_int(128)),
            Vec2Q16::new(Q16::from_int(128), Q16::from_int(-128)),
            Vec2Q16::new(Q16::from_int(128), Q16::from_int(128)),
        ],
        Q16(1), // 2^-16 tolerance -> requires > depth 16? Let's test extreme raw i32 span
        false,
        None,
        |_a, _b| {},
    );
    // For D_Q=[-128,128], ||u|| <= 1024, 1024 / 4^16 = 2.38e-7 < 2^-16 = 1.5e-5!
    // To exceed D_max = 16 (4^16 = 4.29e9 contraction), use extreme raw coords with ||u||_1 = 24e9 > 4*4^16:
    let (_n_cap, diag_cap) = flatten_cubic_q16(
        [
            Vec2Q16::from_raw(-2_000_000_000, -2_000_000_000),
            Vec2Q16::from_raw(2_000_000_000, 2_000_000_000),
            Vec2Q16::from_raw(-2_000_000_000, -2_000_000_000),
            Vec2Q16::from_raw(-2_000_000_000, -2_000_000_000),
        ],
        Q16(1),
        true,
        None,
        |_a, _b| {},
    );
    let _ = d_c;
    assert!(
        matches!(
            diag_cap,
            Some(VuxDiagnosticQ16 {
                code: VuxWarningCode::DepthCapExceeded,
                ..
            })
        ),
        "Extreme cubic must trigger DepthCapExceeded diagnostic"
    );

    // V-12 Q16 fixed finite-difference step h = 2^-6 at x = 1000 on sin(x)
    let x_q = Q16::from_int(1000);
    let deriv_q = q16_central_diff(x_q, |xq| {
        let v = sin_f64(q16_to_f64(xq));
        Q16(round_ties_even_f64(v * 65_536.0) as i32)
    });
    let err_fd = (q16_to_f64(deriv_q) - cos_f64(1000.0)).abs();
    assert!(err_fd <= 2.0e-4, "Q16 FD error at x=1000 was {err_fd}");

    // V-06 Multi-level Bayer ordered dithering (endpoints + interior gray levels 1..u16::MAX-1)
    for b in [1u8, 2, 4] {
        let lmax = (1u8 << b) - 1;
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(bayer_dither_4x4(0, x, y, b), 0);
                assert_eq!(bayer_dither_4x4(u16::MAX, x, y, b), lmax);
            }
        }
        // Interior gray sweep verifying Bayer threshold matrix lines are exercised & exact
        let mut prev_sum = 0u32;
        let mut saw_dither = false;
        for step in 1..32u32 {
            let luma = ((step * 65_535) / 32) as u16;
            let mut sum = 0u32;
            let mut min_v = u8::MAX;
            let mut max_v = 0u8;
            for y in 0..4 {
                for x in 0..4 {
                    let v = bayer_dither_4x4(luma, x, y, b);
                    assert!(v <= lmax);
                    sum += v as u32;
                    min_v = min_v.min(v);
                    max_v = max_v.max(v);
                }
            }
            assert!(max_v - min_v <= 1);
            if max_v > min_v {
                saw_dither = true;
            }
            assert!(sum >= prev_sum);
            prev_sum = sum;
        }
        assert!(saw_dither, "bayer_dither_4x4 must dither interior gray levels for bit_depth={b}");
    }

    // AluCycleCounter exact ARMv6-M weights & compact Class 1A struct sizes
    let c = AluCycleCounter {
        alu_32: 10,
        mem_op: 5,
        branch: 3,
        mul_64: 2,
        div_64: 1,
        isqrt_64: 1,
        inner_loop_64bit_ops: 0,
    };
    assert_eq!(c.weighted_armv6m_cycles(), 10 + 10 + 9 + 90 + 200 + 250);
    assert_eq!(c.total_raw_ops(), 22);
    assert_eq!(size_of::<Plane3DQ30>(), 16);
    assert!(
        size_of::<RenderPrimitiveQ16>() <= 128,
        "RenderPrimitiveQ16 size {} exceeded 128 B",
        size_of::<RenderPrimitiveQ16>()
    );

    // q16_from_f64_checked boundary guards
    assert_eq!(q16_from_f64_checked(f64::NAN), Err(VuxError::NonFiniteInput));
    assert_eq!(q16_from_f64_checked(f64::INFINITY), Err(VuxError::NonFiniteInput));
    assert_eq!(q16_from_f64_checked(f64::NEG_INFINITY), Err(VuxError::NonFiniteInput));
    assert_eq!(q16_from_f64_checked(128.0001), Err(VuxError::OutOfDomainQ16));
    assert_eq!(q16_from_f64_checked(-128.0001), Err(VuxError::OutOfDomainQ16));
    assert_eq!(q16_from_f64_checked(128.0), Ok(Q16(Q16_DOMAIN_MAX_RAW)));
    assert_eq!(q16_from_f64_checked(-128.0), Ok(Q16(Q16_DOMAIN_MIN_RAW)));

    // ViewportQ16 admissibility boundaries
    assert!(ViewportQ16::new(0, 10, 1).is_degenerate_zero());
    assert!(ViewportQ16::new(1, 1, 1).is_semantic_only());
    assert!(ViewportQ16::new(10000, 1, 1).is_semantic_only());
    assert!(ViewportQ16::new(2, 2, 1).is_admissible());
}

#[cfg(feature = "f64")]
#[test]
fn q16_rebase_transform_deep_world_1e6_and_ultra_deep_zoom_005() {
    let mat = MaterialStyle {
        fill: PaintStyle::Solid(OklchColor::new(0.7, 0.1, 2.0, 1.0)),
        stroke: PaintStyle::Solid(OklchColor::new(0.9, 0.05, 2.0, 1.0)),
        stroke_width: 0.001,
        bevel_radius: 0.0,
        sdf_feather: 0.0,
        clip_id: None,
        mask_id: None,
        opaque: true,
        zero_thickness_cull: false,
    };

    // 1. Deep-world 1e6 offset scene (unrebased fails OutOfDomainQ16, rebased quantizes & recovers SDF!)
    let deep_center = Vec3::new(1_000_000.0, -500_000.0, 250_000.0);
    let deep_prim = RenderPrimitive {
        id: 7,
        dom_node_id: 7,
        geom: PrimitiveGeom::Sphere {
            center: deep_center,
            radius: 12.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3 {
            min: deep_center - Vec3::new(12.0, 12.0, 12.0),
            max: deep_center + Vec3::new(12.0, 12.0, 12.0),
        },
        material: mat,
        portal_id: 0,
    };
    assert_eq!(
        quantize_primitive_to_q16(&deep_prim),
        Err(VuxError::OutOfDomainQ16)
    );
    let deep_eye = deep_center + Vec3::new(0.0, 0.0, 36.0);
    let xf_deep = Q16RebaseTransform::from_bounds(deep_prim.aabb, deep_eye).unwrap();
    let rp_deep = rebase_primitive_to_q16_domain(&deep_prim, &xf_deep).unwrap();
    let qp_deep = quantize_primitive_to_q16(&rp_deep).unwrap();
    let cam_deep = rebase_camera_to_q16_domain(
        Camera3D {
            eye: deep_eye,
            target: deep_center,
            up: Vec3::Y,
            fov_y_rad: PI / 3.0,
            z_near: 0.5,
            z_far: 500.0,
            zoom: 1.0,
            orthographic: false,
        },
        &xf_deep,
    )
    .unwrap();
    assert!(cam_deep.eye.z.abs() <= 64.0 + 1.0e-6);
    if let PrimitiveGeomQ16::Sphere { center, radius } = qp_deep.geom {
        let probe_world = deep_center + Vec3::new(20.0, 0.0, 0.0);
        let probe_q = vec3_to_q16_checked(xf_deep.transform_point(probe_world)).unwrap();
        let rel_q = Vec3Q16::new(
            q16_sub(probe_q.x, center.x),
            q16_sub(probe_q.y, center.y),
            q16_sub(probe_q.z, center.z),
        );
        let d_world_recovered = q16_to_f64(q16_sdf_sphere(rel_q, radius)) * xf_deep.scale;
        let d_exact = 20.0 - 12.0;
        assert!(
            (d_world_recovered - d_exact).abs() <= 1.0e-3,
            "deep-world rebased SDF err={}",
            (d_world_recovered - d_exact).abs()
        );
    } else {
        panic!("expected SphereQ16");
    }

    // 2. Ultra-deep-zoom 0.005 span scene (rebased scales up into [-64, 64] gaining >1000x Q16 resolution!)
    let zoom_center = Vec3::new(0.001, -0.002, 0.0);
    let zoom_prim = RenderPrimitive {
        id: 8,
        dom_node_id: 8,
        geom: PrimitiveGeom::RoundedBox {
            center: zoom_center,
            half_extents: Vec3::new(0.0025, 0.0025, 0.001),
            radius: 0.0005,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3 {
            min: zoom_center - Vec3::new(0.0025, 0.0025, 0.001),
            max: zoom_center + Vec3::new(0.0025, 0.0025, 0.001),
        },
        material: mat,
        portal_id: 0,
    };
    let zoom_eye = zoom_center + Vec3::new(0.0, 0.0, 0.01);
    let xf_zoom = Q16RebaseTransform::from_bounds(zoom_prim.aabb, zoom_eye).unwrap();
    assert!(xf_zoom.inv_scale > 1000.0);
    let rp_zoom = rebase_primitive_to_q16_domain(&zoom_prim, &xf_zoom).unwrap();
    let qp_zoom = quantize_primitive_to_q16(&rp_zoom).unwrap();
    if let PrimitiveGeomQ16::RoundedBox { half_extents, .. } = qp_zoom.geom {
        assert!(half_extents.x.0 > Q16::from_int(8).0);
    } else {
        panic!("expected RoundedBoxQ16");
    }

    // 3. Pure rotation (t == 0, R != I) at deep-world origin keeps R*q_local + (-origin)*s invariant!
    let rot_m = Mat3::from_axis_angle(Vec3::Z, 0.5).unwrap();
    let rot_prim = RenderPrimitive {
        id: 9,
        dom_node_id: 9,
        geom: PrimitiveGeom::Sphere {
            center: deep_center,
            radius: 4.0,
        },
        transform: Transform3D::from_mat3_translation(&rot_m, Vec3::ZERO).unwrap(),
        aabb: Aabb3 {
            min: deep_center - Vec3::new(4.0, 4.0, 4.0),
            max: deep_center + Vec3::new(4.0, 4.0, 4.0),
        },
        material: mat,
        portal_id: 0,
    };
    let rp_rot = rebase_primitive_to_q16_domain(&rot_prim, &xf_deep).unwrap();
    let p_world_rot = rot_prim.transform.transform_point(deep_center);
    let p_rebased_expected = xf_deep.transform_point(p_world_rot);
    if let PrimitiveGeom::Sphere { center, .. } = rp_rot.geom {
        let p_rebased_actual = rp_rot.transform.transform_point(center);
        assert!((p_rebased_actual - p_rebased_expected).length() <= 1.0e-9);
    } else {
        panic!("expected Sphere");
    }
}

#[test]
fn p0_stress05_q16_rigidity_uniform_scale_factoring_and_contour_diagnostics() {
    let mat = MaterialStyle {
        fill: PaintStyle::Solid(OklchColor::new(0.7, 0.1, 2.0, 1.0)),
        stroke: PaintStyle::Solid(OklchColor::new(0.1, 0.0, 0.0, 0.0)),
        stroke_width: 0.25,
        bevel_radius: 0.0,
        sdf_feather: 0.1,
        clip_id: None,
        mask_id: None,
        opaque: true,
        zero_thickness_cull: false,
    };

    // 1. Uniformly scaled rigid rotation (3.5x > Q30 max 2.0): factored cleanly into geometry so Q16/Q30 succeeds!
    let rot_m = Mat3::from_axis_angle(Vec3::Z, 0.7).unwrap();
    let scaled_xf = Transform3D::from_rows([
        [rot_m.m[0][0] * 3.5, rot_m.m[0][1] * 3.5, rot_m.m[0][2] * 3.5, 10.0],
        [rot_m.m[1][0] * 3.5, rot_m.m[1][1] * 3.5, rot_m.m[1][2] * 3.5, -6.0],
        [rot_m.m[2][0] * 3.5, rot_m.m[2][1] * 3.5, rot_m.m[2][2] * 3.5, 2.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    assert!(matches!(
        classify_linear_3x3_rigidity(&scaled_xf),
        Linear3x3Rigidity::UniformScaleOrthonormal { scale } if (scale - 3.5).abs() < 1.0e-9
    ));
    let sph = RenderPrimitive {
        id: 101,
        dom_node_id: 101,
        geom: PrimitiveGeom::Sphere {
            center: Vec3::new(1.0, 0.0, 0.0),
            radius: 2.0,
        },
        transform: scaled_xf,
        aabb: Aabb3::new(Vec3::new(0.0, -15.0, -8.0), Vec3::new(20.0, 5.0, 12.0)).unwrap(),
        material: mat,
        portal_id: 0,
    };
    let (rebased_sph, diag_sph) =
        rebase_primitive_to_q16_checked(&sph, &Q16RebaseTransform::IDENTITY).unwrap();
    assert!(diag_sph.is_none(), "uniform rigid scale must factor cleanly without warning");
    assert!(matches!(
        classify_linear_3x3_rigidity(&rebased_sph.transform),
        Linear3x3Rigidity::Orthonormal
    ));
    let q_sph = quantize_primitive_to_q16(&rebased_sph).expect("factored uniform scale must quantize into Q16/Q30");
    if let PrimitiveGeomQ16::Sphere { radius, .. } = q_sph.geom {
        assert!((q16_to_f64(radius) - 7.0).abs() <= 1.0e-4, "radius must absorb uniform scale 2.0 * 3.5 = 7.0");
    } else {
        panic!("expected SphereQ16");
    }

    // 2. Non-rigid sheared/anisotropic 3x3 transform emits explicit NonRigidQ16Transform diagnostic
    let shear_xf = Transform3D::from_rows([
        [1.5, 0.6, 0.0, 0.0],
        [0.0, 0.5, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    assert!(matches!(
        classify_linear_3x3_rigidity(&shear_xf),
        Linear3x3Rigidity::NonRigid { .. }
    ));
    let sheared_prim = RenderPrimitive {
        id: 102,
        transform: shear_xf,
        ..sph
    };
    let (_, diag_shear) =
        rebase_primitive_to_q16_checked(&sheared_prim, &Q16RebaseTransform::IDENTITY).unwrap();
    assert_eq!(
        diag_shear.map(|d| d.code),
        Some(VuxWarningCode::NonRigidQ16Transform),
        "sheared/anisotropic 3x3 transform must emit NonRigidQ16Transform"
    );

    // 3. ClosedContour2D rebased with non-identity transform emits ClosedContourRebaseApproximated
    let contour_prim = RenderPrimitive {
        id: 103,
        dom_node_id: 103,
        geom: PrimitiveGeom::ClosedContour2D {
            seg_offset: 0,
            seg_len: 12,
            z_center: 0.0,
            half_depth_z: 0.0,
            fill_rule_evenodd: false,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3::new(Vec3::new(1000.0, 1000.0, -1.0), Vec3::new(1020.0, 1020.0, 1.0)).unwrap(),
        material: mat,
        portal_id: 0,
    };
    let xf_far = Q16RebaseTransform::from_bounds(contour_prim.aabb, Vec3::new(1010.0, 1010.0, 50.0)).unwrap();
    let (_, diag_contour) = rebase_primitive_to_q16_checked(&contour_prim, &xf_far).unwrap();
    assert_eq!(
        diag_contour.map(|d| d.code),
        Some(VuxWarningCode::ClosedContourRebaseApproximated),
        "ClosedContour2D under non-identity rebase must emit ClosedContourRebaseApproximated"
    );
}
