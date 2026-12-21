//! Integration tests for `vux_math::kinematics`, `vux_math::color`, `vux_math::hash`, and `vux_math::dsp`
//! (Stories E1-S5 & E1-S6, Gates V-11, V-12, V-13).

use vux_math::*;

#[test]
fn spring_damper_v11_continuity_overflow_and_cyclic_q30() {
    let init = SpringState::new(Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0));

    // 1. C^inf Lyapunov T_settle continuity across zeta = nextafter(1, 0) .. 1.0 .. nextafter(1, 2)
    let z_lo = f64::from_bits(1.0_f64.to_bits() - 1);
    let z_hi = f64::from_bits(1.0_f64.to_bits() + 1);
    let t_lo = spring_settle_time(
        &SpringParams { omega0: 10.0, zeta: z_lo, eps_pos: 1e-4, eps_vel: 1e-4 },
        &init,
    )
    .unwrap();
    let t_mid = spring_settle_time(
        &SpringParams { omega0: 10.0, zeta: 1.0, eps_pos: 1e-4, eps_vel: 1e-4 },
        &init,
    )
    .unwrap();
    let t_hi = spring_settle_time(
        &SpringParams { omega0: 10.0, zeta: z_hi, eps_pos: 1e-4, eps_vel: 1e-4 },
        &init,
    )
    .unwrap();
    assert!(((t_lo - t_mid) / t_mid).abs() <= 1e-12);
    assert!(((t_hi - t_mid) / t_mid).abs() <= 1e-12);

    // 2. Rest state -> T_settle == 0.0 (zero ln(0) crash)
    assert_eq!(
        spring_settle_time(
            &SpringParams { omega0: 10.0, zeta: 0.7, eps_pos: 1e-4, eps_vel: 1e-4 },
            &SpringState::default(),
        )
        .unwrap(),
        0.0
    );

    // 3. Stiff spring bounds BOTH ||u|| <= eps_pos AND ||v|| <= eps_vel at T_settle
    let stiff = SpringParams {
        omega0: 1000.0,
        zeta: 0.5,
        eps_pos: 1e-3,
        eps_vel: 1e-2,
    };
    let ts = spring_settle_time(&stiff, &init).unwrap();
    let just_before = spring_eval_f64(&stiff, &init, ts * (1.0 - 1e-12)).unwrap();
    assert!(just_before.pos.length() <= stiff.eps_pos * 1.01);
    assert!(just_before.vel.length() <= stiff.eps_vel * 1.01);
    let at_ts = spring_eval_f64(&stiff, &init, ts).unwrap();
    assert_eq!(at_ts.pos, Vec3::ZERO);
    assert_eq!(at_ts.vel, Vec3::ZERO);

    // 4. Branch 1 dimensionless overflow immunity: (omega0 = 1e160, zeta = 1.0, t = 1e-160)
    let extreme_crit = SpringParams {
        omega0: 1.0e160,
        zeta: 1.0,
        eps_pos: 1e-12,
        eps_vel: 1e-12,
    };
    let s_crit = spring_eval_f64(
        &extreme_crit,
        &SpringState::new(Vec3::X, Vec3::ZERO),
        1.0e-160,
    )
    .unwrap();
    // Exact critical solution for u0=1, v0=0 at tau=1: u(t) = 2 * e^-1, v(t) = -omega0 * e^-1
    let exp_m1 = exp_f64(-1.0);
    assert!((s_crit.pos.x - 2.0 * exp_m1).abs() <= 1e-15);
    assert!(((s_crit.vel.x / (-1.0e160 * exp_m1)) - 1.0).abs() <= 1e-15);

    // 5. Branch 3 overdamped early transients: zeta = 1e9, v0 = 10, t in {1e-12, 1e-9}
    let overdamp = SpringParams {
        omega0: 1.0,
        zeta: 1.0e9,
        eps_pos: 1e-15,
        eps_vel: 1e-15,
    };
    for &t in &[1.0e-12, 1.0e-9] {
        let st = spring_eval_f64(
            &overdamp,
            &SpringState::new(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0)),
            t,
        )
        .unwrap();
        assert!(st.pos.x.is_finite() && st.vel.x.is_finite());
        // For huge zeta, u(t) ~ (v0 / (2*zeta*w0)) * (1 - exp(-2*zeta*w0*t)) = 5e-9 * (1 - exp(-2e9*t))
        let approx_u = 5.0e-9 * (-expm1_f64(-2.0e9 * t));
        assert!(
            ((st.pos.x - approx_u) / approx_u).abs() <= 1e-12,
            "high-zeta early transient mismatch at t={t:e}: got {:e}, approx {:e}",
            st.pos.x,
            approx_u
        );
    }

    // 6. Branch 3 near-critical overdamped zeta = 1 + 1e-8, t = 224.7 & (omega0=1e160, zeta=1e160, t=+Inf)
    let near_od = SpringParams {
        omega0: 1.0,
        zeta: 1.0 + 1.0e-8,
        eps_pos: 1e-300,
        eps_vel: 1e-300,
    };
    let s_od = spring_eval_f64(&near_od, &SpringState::new(Vec3::X, Vec3::ZERO), 224.7).unwrap();
    assert!(s_od.pos.x.is_finite() && s_od.pos.x > 0.0);

    let huge_od = SpringParams {
        omega0: 1.0e160,
        zeta: 1.0e160,
        eps_pos: 1e-12,
        eps_vel: 1e-12,
    };
    let s_inf = spring_eval_f64(&huge_od, &init, f64::INFINITY).unwrap();
    assert_eq!(s_inf.pos, Vec3::ZERO);
    assert_eq!(s_inf.vel, Vec3::ZERO);

    // 7. SpringStepperQ30 60-tick parity + exact (0,0) snap at N_settle + cyclic u32::MAX guard
    let sp = SpringParams {
        omega0: 12.0,
        zeta: 0.7,
        eps_pos: 1e-3,
        eps_vel: 1e-3,
    };
    let dt = 1.0 / 60.0;
    let mut stepper = SpringStepperQ30::from_params(&sp, 1.0, 0.0, dt).unwrap();
    assert!(stepper.settle_ticks < u32::MAX && stepper.settle_ticks > 10);
    let mut uq = Q16_ONE;
    let mut yq = Q16_ZERO;
    let mut max_q30_err = 0.0f64;
    for tick in 1..=60u32 {
        (uq, yq) = stepper.step(uq, yq);
        let exact = spring_eval_f64(&sp, &SpringState::new(Vec3::X, Vec3::ZERO), (tick as f64) * dt).unwrap();
        let err = (q16_to_f64(uq) - exact.pos.x).abs();
        max_q30_err = max_q30_err.max(err);
    }
    assert!(max_q30_err <= 5.0e-5, "Q30 stepper 60-tick drift {max_q30_err}");
    // Advance past settle_ticks -> exact (0, 0) snap!
    while stepper.tick < stepper.settle_ticks + 2 {
        (uq, yq) = stepper.step(uq, yq);
    }
    assert_eq!((uq, yq), (Q16_ZERO, Q16_ZERO));

    // Undamped cyclic zeta == 0 -> settle_ticks == u32::MAX (never snaps to zero!)
    let cyclic_p = SpringParams {
        omega0: 6.0,
        zeta: 0.0,
        eps_pos: 1e-3,
        eps_vel: 1e-3,
    };
    let mut cyc = SpringStepperQ30::from_params(&cyclic_p, 1.0, 0.0, dt).unwrap();
    assert_eq!(cyc.settle_ticks, u32::MAX);
    let (mut cu, mut cy) = (Q16_ONE, Q16_ZERO);
    for _ in 0..500 {
        (cu, cy) = cyc.step(cu, cy);
    }
    assert!(cu.0 != 0 || cy.0 != 0, "cyclic oscillator snapped to zero!");

    // Bounded PeriodicOscillator
    let osc = PeriodicOscillator::new(0.5, 0.5, TAU, 0.0).unwrap();
    let (p_osc, v_osc) = osc.evaluate(0.25).unwrap();
    assert!((p_osc - 0.5).abs() <= 1e-14);
    assert!((v_osc - (-0.5 * TAU)).abs() <= 1e-13);
}

#[test]
fn vector_fields_and_rk4_stagnation_and_order4_v12() {
    // 1. Plummer gravity: stage-2 origin hit at p0=[0.5,0,0], h=1.0 -> clean Ok(None), zero NaN
    let plummer = PlummerGravityField::new(Vec3::ZERO, 1.0, 0.2).unwrap();
    let res = rk4_step_guarded(&plummer, Vec3::new(0.5, 0.0, 0.0), 1.0, 1.0).unwrap();
    assert!(res.is_none(), "Plummer stage-2 origin hit must halt cleanly with None");

    // Analytical curl == 0 and divergence match on Plummer
    let p_test = Vec3::new(1.0, 0.5, -0.3);
    let curl_p = fd_curl_f64(&plummer, p_test).unwrap();
    assert!(curl_p.length() <= 1e-9, "Plummer curl non-zero: {curl_p:?}");
    let div_p = fd_divergence_f64(&plummer, p_test).unwrap();
    let r2 = p_test.length_sq() + 0.04;
    let exact_div = -3.0 * 1.0 * 0.04 / (r2 * r2 * sqrt_f64(r2));
    assert!((div_p - exact_div).abs() <= 1e-8);

    // 2. Lamb-Oseen vortex: divergence == 0, RK4 convergence order p in [3.95, 4.05]
    let vortex = LambOseenVortexField::new(Vec3::ZERO, Vec3::Z, TAU, 0.5).unwrap();
    let div_v = fd_divergence_f64(&vortex, p_test).unwrap();
    assert!(div_v.abs() <= 1e-9, "Lamb-Oseen divergence non-zero: {div_v}");

    // Unit-speed circle orbit around Z axis at radius R = 2.0 (angle swept = total arc / R)
    let r_orbit = 2.0;
    let arc_total = 0.8;
    let exact_end = Vec3::new(
        r_orbit * cos_f64(arc_total / r_orbit),
        r_orbit * sin_f64(arc_total / r_orbit),
        0.0,
    );
    let run_fixed = |steps: usize| -> f64 {
        let h = arc_total / (steps as f64);
        let mut p = Vec3::new(r_orbit, 0.0, 0.0);
        for _ in 0..steps {
            // Large delta_d so trial step h is accepted without halving
            let (seg, h_used) = rk4_step_guarded(&vortex, p, h, 100.0).unwrap().unwrap();
            assert!((h_used - h).abs() <= 1e-15);
            p = seg.p3;
        }
        (p - exact_end).length()
    };
    let e1 = run_fixed(8);
    let e2 = run_fixed(16);
    let order = log2_f64(e1 / e2);
    assert!(
        (3.95..=4.05).contains(&order),
        "RK4 empirical order {order} outside [3.95, 4.05] (e1={e1:e}, e2={e2:e})"
    );

    // 3. Wendland C2 compact support
    let wend = WendlandCursorField::new(Vec3::ZERO, 2.0, 1.0).unwrap();
    assert_eq!(wend.evaluate(Vec3::new(2.5, 0.0, 0.0)).unwrap(), Vec3::ZERO);
    assert!(wend.evaluate(Vec3::new(1.0, 0.0, 0.0)).unwrap().x < 0.0);
}

#[test]
fn oklch_65k_gamut_sweep_bijection_operator_b_and_wcag_v13() {
    // 1. Exhaustive 65,160 (L, H) sweep of Operator A (C_0 = 0.08): 100% strictly in (0, 1)^3
    let mut min_lin = f64::INFINITY;
    let mut max_lin = f64::NEG_INFINITY;
    for li in 0..=180 {
        let l = 0.35 + (0.80 - 0.35) * (li as f64) / 180.0;
        let c = oklch_cylinder_chroma_env(l);
        for hi in 0..360 {
            let h = TAU * (hi as f64) / 360.0;
            let rgb = oklch_to_linear_srgb_unclamped(OklchColor::new(l, c, h, 1.0)).unwrap();
            min_lin = min_lin.min(rgb.r).min(rgb.g).min(rgb.b);
            max_lin = max_lin.max(rgb.r).max(rgb.g).max(rgb.b);
        }
    }
    assert!(
        min_lin > 0.0012 && min_lin < 0.0014,
        "Operator A min linear {min_lin} diverged from 0.00130"
    );
    assert!(
        max_lin > 0.7100 && max_lin < 0.7110,
        "Operator A max linear {max_lin} diverged from 0.71043"
    );

    // 2. Non-saturating algebraic bijection at u in {-1e6, -20, 0, 20, 1e6}
    for &u in &[-1.0e6, -20.0, -1.0, 0.0, 1.0, 20.0, 1.0e6] {
        let v = algebraic_bijection(u).unwrap();
        assert!(v > 0.0 && v < 1.0, "bijection saturated at u={u}: v={v}");
        let u_back = algebraic_bijection_inv(v).unwrap();
        let rel = if u == 0.0 {
            u_back.abs()
        } else {
            ((u_back - u) / u).abs()
        };
        assert!(rel <= 1.0e-10, "bijection round-trip err {rel} at u={u}");
    }
    let col_cyl = oklch_data_cylinder(0.0, 1.0, 0.5).unwrap();
    assert!((0.35..=0.80).contains(&col_cyl.l));

    // 3. Operator B: exact round-trip of all sRGB primaries + 2D L-C slice SDF sign & boundary
    let primaries = [
        Srgb8::new(255, 0, 0, 255),
        Srgb8::new(0, 255, 0, 255),
        Srgb8::new(0, 0, 255, 255),
        Srgb8::new(0, 0, 0, 255),
        Srgb8::new(255, 255, 255, 255),
        Srgb8::new(0, 255, 255, 255),
        Srgb8::new(255, 0, 255, 255),
        Srgb8::new(255, 255, 0, 255),
    ];
    for &p in &primaries {
        let ok = srgb8_to_oklch(p);
        let lin = oklch_to_linear_srgb_clamped(ok).unwrap();
        let back = linear_srgb_to_srgb8(lin);
        assert_eq!(back, p, "sRGB primary {p:?} failed OKLCH round-trip -> {back:?}");
    }

    let hue_red = 29.23 * PI / 180.0;
    let cmax_red = oklch_srgb_max_chroma(0.628, hue_red).unwrap();
    assert!(cmax_red > 0.25 && cmax_red < 0.265, "red cusp cmax {cmax_red}");
    assert!(oklch_lc_slice_sdf(0.5, 0.05, hue_red).unwrap() < 0.0);
    assert!(oklch_lc_slice_sdf(0.5, 0.35, hue_red).unwrap() > 0.0);
    assert!(oklch_lc_slice_sdf(0.628, cmax_red, hue_red).unwrap().abs() <= 1e-3);

    // Operator B 360-hue x 20-L sweep (+ blue pinch H=264.055 deg):
    // MUST satisfy in_srgb_unit_cube() == true AND boundary tightness at cm + 1e-12 everywhere!
    for hi in 0..360 {
        let h = TAU * (hi as f64) / 360.0;
        assert_eq!(oklch_srgb_max_chroma(0.0, h).unwrap(), 0.0);
        assert_eq!(oklch_srgb_max_chroma(1.0, h).unwrap(), 0.0);
        for li in 1..20 {
            let l = (li as f64) / 20.0;
            let cm = oklch_srgb_max_chroma(l, h).unwrap();
            assert!(cm.is_finite() && cm > 0.0 && cm < 0.35);
            let rgb = oklch_to_linear_srgb_unclamped(OklchColor::new(l, cm, h, 1.0)).unwrap();
            assert!(
                rgb.in_srgb_unit_cube(),
                "DEF-W0-03/06: out-of-gamut rgb {rgb:?} at L={l}, H={hi} deg, C_max={cm}"
            );
            let rgb_out =
                oklch_to_linear_srgb_unclamped(OklchColor::new(l, cm + 1.0e-12, h, 1.0)).unwrap();
            assert!(
                !rgb_out.in_srgb_unit_cube(),
                "DEF-W0-03/06: C_max={cm} not tight at L={l}, H={hi} deg (cm+1e-12 still inside: {rgb_out:?})"
            );
        }
    }

    // 4. [0,1]^3-clamped WCAG 2.1 luminance & contrast ratio
    let pure_black = OklchColor::new(0.0, 0.0, 0.0, 1.0);
    let pure_white = OklchColor::new(1.0, 0.0, 0.0, 1.0);
    assert!((wcag_contrast_ratio(pure_black, pure_white).unwrap() - 21.0).abs() <= 1e-12);
    let black = srgb8_to_oklch(Srgb8::new(0, 0, 0, 255));
    let white = srgb8_to_oklch(Srgb8::new(255, 255, 255, 255));
    assert!((wcag_contrast_ratio(black, white).unwrap() - 21.0).abs() <= 1e-6);
    assert!((wcag_contrast_ratio(white, white).unwrap() - 1.0).abs() <= 1e-12);

    let oob_col = OklchColor::new(0.6, 0.45, 0.5, 1.0);
    let lum = wcag_relative_luminance(oob_col).unwrap();
    assert!((0.0..=1.0).contains(&lum));
    let cr = wcag_contrast_ratio(oob_col, black).unwrap();
    assert!((1.0..=21.0).contains(&cr));
}

#[test]
fn hash_nist_sha256_and_ieee_crc32_vectors() {
    // IEEE 802.3 CRC32 standard test vector
    assert_eq!(crc32(b""), 0x0000_0000);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    let mut hc = Crc32Hasher::new();
    hc.update(b"1234");
    hc.update(b"56789");
    assert_eq!(hc.finalize(), 0xCBF4_3926);

    // NIST FIPS 180-4 SHA-256 vectors
    let hex = |d: [u8; 32]| -> String {
        let mut s = String::with_capacity(64);
        for b in d {
            use std::fmt::Write;
            let _ = write!(&mut s, "{b:02x}");
        }
        s
    };

    assert_eq!(
        hex(sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex(sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hex(sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );

    // Streaming SHA-256 across 1,000,000 'a' bytes (NIST long vector)
    let mut sh = Sha256Hasher::new();
    let chunk = [b'a'; 1000];
    for _ in 0..1000 {
        sh.update(&chunk);
    }
    assert_eq!(
        hex(sh.finalize()),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn dsp_wav_pcm16_and_radix2_fft_parseval_and_negative_controls() {
    // Build a valid 440 Hz + 1760 Hz PCM-16 mono WAV at 16384 Hz (exact bins: k=440*1024/16384? Pick fs=8192, N=1024 -> bin 55=440Hz, bin 220=1760Hz!)
    let fs: u32 = 8192;
    let n: usize = 1024;
    let data_bytes = (n * 2) as u32;
    let riff_size = 4 + (8 + 16) + (8 + data_bytes);
    let mut wav = Vec::with_capacity((riff_size + 8) as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&fs.to_le_bytes());
    wav.extend_from_slice(&(fs * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    for i in 0..n {
        let t = (i as f64) / (fs as f64);
        let s = 0.5 * sin_f64(TAU * 440.0 * t) + 0.25 * sin_f64(TAU * 1760.0 * t);
        let q = (s * 32_767.0).round() as i16;
        wav.extend_from_slice(&q.to_le_bytes());
    }

    let mut re = vec![0.0; n];
    let mut im = vec![0.0; n];
    let (rate, count) = parse_wav_pcm16_mono(&wav, &mut re).unwrap();
    assert_eq!(rate, fs);
    assert_eq!(count, n);

    let time_energy: f64 = re.iter().map(|&x| x * x).sum();
    fft_radix2(&mut re, &mut im).unwrap();
    let freq_energy: f64 = re.iter().zip(im.iter()).map(|(&r, &i)| r * r + i * i).sum::<f64>() / (n as f64);
    assert!(
        (time_energy - freq_energy).abs() <= 1e-12,
        "Parseval drift: time={time_energy}, freq={freq_energy}"
    );

    // Verify spectral peaks at exact bins 55 (440 Hz) and 220 (1760 Hz)
    let mag = |k: usize| hypot_f64(re[k], im[k]);
    assert!(mag(55) > 200.0, "440 Hz bin 55 mag {}", mag(55));
    assert!(mag(220) > 100.0, "1760 Hz bin 220 mag {}", mag(220));
    assert!(mag(100) < 1.0, "off-tone bin 100 mag {}", mag(100));

    // Negative controls: non-power-of-2, empty, mismatched, NaN
    let mut bad3 = [1.0, 2.0, 3.0];
    let mut bad3i = [0.0, 0.0, 0.0];
    assert_eq!(fft_radix2(&mut bad3, &mut bad3i), Err(VuxError::InvalidDimension));
    assert_eq!(fft_radix2(&mut [], &mut []), Err(VuxError::InvalidDimension));
    let mut bad_nan = [1.0, f64::NAN];
    let mut bad_nani = [0.0, 0.0];
    assert_eq!(fft_radix2(&mut bad_nan, &mut bad_nani), Err(VuxError::NonFiniteInput));

    // Corrupt/truncated WAV negative controls (0 panics!)
    let mut out_buf = [0.0; 16];
    assert_eq!(parse_wav_pcm16(b"", &mut out_buf), Err(VuxError::InvalidFormat));
    assert_eq!(parse_wav_pcm16(b"RIFF\x00\x00\x00\x00WAVE", &mut out_buf), Err(VuxError::InvalidFormat));
    assert_eq!(parse_wav_pcm16(&wav[..20], &mut out_buf), Err(VuxError::InvalidFormat));
    assert_eq!(parse_wav_pcm16(&wav[..wav.len() - 1], &mut out_buf), Err(VuxError::InvalidFormat));
}

#[test]
fn regression_def_w0_03_oklch_blue_pinch_gamut() {
    let h_pinch = 264.055 * PI / 180.0;

    // Counterexample 1: L = 0.47, H = 264.055 deg -> true first-exit C_max ~= 0.27638462 (NOT 0.301048).
    let cm_47 = oklch_srgb_max_chroma(0.47, h_pinch).unwrap();
    let rgb_47 = oklch_to_linear_srgb_unclamped(OklchColor::new(0.47, cm_47, h_pinch, 1.0)).unwrap();
    assert!(rgb_47.in_srgb_unit_cube(), "L=0.47 pinch rgb={rgb_47:?}");
    assert!(
        (cm_47 - 0.276_384_62).abs() <= 1.0e-5,
        "DEF-W0-03: L=0.47 pinch C_max={cm_47}"
    );
    let rgb_47_out =
        oklch_to_linear_srgb_unclamped(OklchColor::new(0.47, cm_47 + 1.0e-12, h_pinch, 1.0))
            .unwrap();
    assert!(!rgb_47_out.in_srgb_unit_cube());
    // Out-of-gamut pinch point C = 0.301027 (rgb.r < 0) MUST have positive (outside) SDF!
    let sdf_pinch = oklch_lc_slice_sdf(0.47, 0.301_027, h_pinch).unwrap();
    assert!(
        sdf_pinch > 0.0,
        "DEF-W0-03: out-of-gamut blue pinch point must have positive SDF, got {sdf_pinch}"
    );

    // Counterexample 2: L = 0.45, H = 264.055 deg -> true C_max ~= 0.26462357 (NOT 0.311810).
    let cm_45 = oklch_srgb_max_chroma(0.45, h_pinch).unwrap();
    let rgb_45 = oklch_to_linear_srgb_unclamped(OklchColor::new(0.45, cm_45, h_pinch, 1.0)).unwrap();
    assert!(rgb_45.in_srgb_unit_cube(), "L=0.45 pinch rgb={rgb_45:?}");
    assert!(
        (cm_45 - 0.264_623_57).abs() <= 1.0e-5,
        "DEF-W0-03: L=0.45 pinch C_max={cm_45}"
    );
    assert!(oklch_lc_slice_sdf(0.45, 0.29, h_pinch).unwrap() > 0.0);

    // Dense sweep across the entire blue-pinch neighborhood [263.5, 264.5] deg and H ~ 300 deg (all k >= 0).
    for deg_i in 0..=100 {
        let h = (263.5 + 0.01 * (deg_i as f64)) * PI / 180.0;
        for li in 1..20 {
            let l = (li as f64) / 20.0;
            let cm = oklch_srgb_max_chroma(l, h).unwrap();
            assert!(cm.is_finite() && cm > 0.0);
            let rgb = oklch_to_linear_srgb_unclamped(OklchColor::new(l, cm, h, 1.0)).unwrap();
            assert!(
                rgb.in_srgb_unit_cube(),
                "blue pinch out-of-gamut at H={} deg, L={l}: {rgb:?}",
                263.5 + 0.01 * (deg_i as f64)
            );
        }
    }
    for deg in [299.0, 300.0, 301.0] {
        let h = deg * PI / 180.0;
        let cm = oklch_srgb_max_chroma(0.5, h).unwrap();
        assert!(cm.is_finite() && cm > 0.05);
        assert!(
            oklch_to_linear_srgb_unclamped(OklchColor::new(0.5, cm, h, 1.0))
                .unwrap()
                .in_srgb_unit_cube()
        );
    }
}

#[test]
fn regression_def_w0_04_spring_extreme_and_q30_overflow() {
    // Counterexample 1: SpringStepperQ30::from_params at omega0=1e160, zeta=1.0, dt=0.1 -> exact zero Phi.
    let p_huge_crit = SpringParams {
        omega0: 1.0e160,
        zeta: 1.0,
        eps_pos: 1.0e-3,
        eps_vel: 1.0e-3,
    };
    let stepper = SpringStepperQ30::from_params(&p_huge_crit, 1.0, 0.0, 0.1).unwrap();
    assert_eq!(stepper.phi, [[Q30_ZERO, Q30_ZERO], [Q30_ZERO, Q30_ZERO]]);
    assert!(stepper.settle_ticks < u32::MAX);

    // Counterexample 2: spring_eval at omega0=1e160, zeta=1.0, eps=1e-300, t=0.1 -> clean rest (zero NaN).
    let p_eps300 = SpringParams {
        omega0: 1.0e160,
        zeta: 1.0,
        eps_pos: 1.0e-300,
        eps_vel: 1.0e-300,
    };
    let st_crit = spring_eval(&p_eps300, &SpringState::new(Vec3::X, Vec3::ZERO), 0.1).unwrap();
    assert_eq!(st_crit, SpringState::default());

    // Counterexample 3: undamped zeta=0.0 when w0*t overflows to +Inf -> Err(NonFiniteInput) (zero NaN).
    let p_undamp = SpringParams {
        omega0: 1.0e200,
        zeta: 0.0,
        eps_pos: 1.0e-3,
        eps_vel: 1.0e-3,
    };
    assert_eq!(
        spring_eval(&p_undamp, &SpringState::new(Vec3::X, Vec3::ZERO), 1.0e200),
        Err(VuxError::NonFiniteInput)
    );

    // Counterexample 4: damped spring with tiny zeta=1e-308 (t_settle overflows f64) MUST NOT
    // disable settle snap via u32::MAX sentinel; must clamp to u32::MAX - 1.
    let p_tiny_z = SpringParams {
        omega0: 1.0,
        zeta: 1.0e-308,
        eps_pos: 1.0e-3,
        eps_vel: 1.0e-3,
    };
    let st_tiny_z = SpringStepperQ30::from_params(&p_tiny_z, 1.0, 0.0, 1.0 / 60.0).unwrap();
    assert_eq!(
        st_tiny_z.settle_ticks,
        u32::MAX - 1,
        "DEF-W0-04: damped overflow must clamp to u32::MAX - 1, reserving u32::MAX strictly for zeta == 0.0"
    );
}

#[test]
fn regression_def_w0_07_plummer_tiny_softening_and_wendland_c2() {
    // 1. PlummerGravityField with softening_r0 = 1e-200 at origin -> exact Vec3::ZERO (no NaN!).
    let plummer_tiny = PlummerGravityField::new(Vec3::ZERO, 1.0, 1.0e-200).unwrap();
    assert_eq!(plummer_tiny.evaluate(Vec3::ZERO).unwrap(), Vec3::ZERO);
    // Scaled finite evaluation at r = (1e-100, 0, 0), r0 = 1e-100 (r0^2 alone would underflow at 1e-200).
    let plummer_100 = PlummerGravityField::new(Vec3::ZERO, 1.0, 1.0e-100).unwrap();
    let f_100 = plummer_100.evaluate(Vec3::new(1.0e-100, 0.0, 0.0)).unwrap();
    let expected_x = -1.0 / (2.0 * sqrt_f64(2.0) * 1.0e-200);
    assert!(f_100.is_finite());
    assert!(((f_100.x - expected_x) / expected_x).abs() <= 1e-14);
    // Lamb-Oseen tiny core_r0 at origin -> exact Vec3::ZERO (no NaN!).
    let vortex_tiny = LambOseenVortexField::new(Vec3::ZERO, Vec3::Z, 1.0, 1.0e-200).unwrap();
    assert_eq!(vortex_tiny.evaluate(Vec3::ZERO).unwrap(), Vec3::ZERO);

    // 2. WendlandCursorField genuinely C^2 across origin AND compact support boundary!
    let wend = WendlandCursorField::new(Vec3::ZERO, 2.0, 1.0).unwrap();
    let f_pos = wend.evaluate(Vec3::new(1.0e-14, 0.0, 0.0)).unwrap();
    let f_zero = wend.evaluate(Vec3::ZERO).unwrap();
    let f_neg = wend.evaluate(Vec3::new(-1.0e-14, 0.0, 0.0)).unwrap();
    // C^0 continuity across origin (no jump of 2.0!)
    assert_eq!(f_zero, Vec3::ZERO);
    assert!((f_pos - Vec3::new(-0.5e-14, 0.0, 0.0)).length() <= 1e-25);
    assert!((f_neg - Vec3::new(0.5e-14, 0.0, 0.0)).length() <= 1e-25);
    assert!((f_pos - f_neg).length() <= 2e-14);

    // C^1 and C^2 continuity across origin via left/right finite differences:
    // F_x(x) = -strength * (x/R) * (1 - |x|/R)^4 * (4*|x|/R + 1)
    // => F_x'(0) = -strength / R = -0.5, F_x''(0) = 0.0 from both sides!
    let h = 1.0e-5;
    let fx = |x: f64| wend.evaluate(Vec3::new(x, 0.0, 0.0)).unwrap().x;
    let d1_right = (fx(h) - fx(0.0)) / h;
    let d1_left = (fx(0.0) - fx(-h)) / h;
    assert!((d1_right - (-0.5)).abs() <= 1e-8, "right deriv {d1_right}");
    assert!((d1_left - (-0.5)).abs() <= 1e-8, "left deriv {d1_left}");
    let d2_zero = (fx(h) - 2.0 * fx(0.0) + fx(-h)) / (h * h);
    assert!(d2_zero.abs() <= 1e-8, "2nd deriv at origin must be 0, got {d2_zero}");

    // C^2 continuity across compact support boundary x = R = 2.0: F(R) = F'(R) = F''(R) = 0
    let eps = 1.0e-4;
    let d2_bnd = (fx(2.0 + eps) - 2.0 * fx(2.0) + fx(2.0 - eps)) / (eps * eps);
    assert!(d2_bnd.abs() <= 1e-7, "2nd deriv across R=2.0 must be 0, got {d2_bnd}");
}

#[test]
fn regression_def_w0_11_oklch_lc_slice_sdf_exact_cusp() {
    // Across all 360 hues + blue pinch 264.055 deg, the gamut cusp vertex MUST be included
    // directly in oklch_lc_slice_sdf's polyline so |sdf(l_cusp, c_max(l_cusp, h), h)| == 0
    // (previously truncated by up to 1.57e-3!).
    let mut hues: Vec<f64> = (0..360).map(|hi| TAU * (hi as f64) / 360.0).collect();
    hues.push(264.055 * PI / 180.0);

    let mut max_cusp_sdf_err = 0.0f64;
    let mut max_lower_sdf_err = 0.0f64;
    for &h in &hues {
        // Locate exact cusp lightness via dense golden/ternary search on C_max(L, H)
        let mut best_l = 0.5;
        let mut best_c = 0.0;
        for li in 1..400 {
            let l = (li as f64) / 400.0;
            let c = oklch_srgb_max_chroma(l, h).unwrap();
            if c > best_c {
                best_c = c;
                best_l = l;
            }
        }
        // Refine cusp L within [best_l - 1/400, best_l + 1/400] via golden-section search
        let mut lo = (best_l - 1.0 / 400.0).max(1e-6);
        let mut hi = (best_l + 1.0 / 400.0).min(1.0 - 1e-6);
        let phi = 0.618_033_988_749_894_9;
        for _ in 0..60 {
            let m1 = hi - phi * (hi - lo);
            let m2 = lo + phi * (hi - lo);
            if oklch_srgb_max_chroma(m1, h).unwrap() < oklch_srgb_max_chroma(m2, h).unwrap() {
                lo = m1;
            } else {
                hi = m2;
            }
        }
        let l_cusp = 0.5 * (lo + hi);
        let c_cusp = oklch_srgb_max_chroma(l_cusp, h).unwrap();
        let d_cusp = oklch_lc_slice_sdf(l_cusp, c_cusp, h).unwrap().abs();
        if d_cusp > max_cusp_sdf_err {
            max_cusp_sdf_err = d_cusp;
        }
        // Lower boundary midpoint (0.5 * l_cusp, C_max) must also have ~0 SDF!
        let l_mid = 0.5 * l_cusp;
        let c_mid = oklch_srgb_max_chroma(l_mid, h).unwrap();
        let d_mid = oklch_lc_slice_sdf(l_mid, c_mid, h).unwrap().abs();
        if d_mid > max_lower_sdf_err {
            max_lower_sdf_err = d_mid;
        }
    }
    assert!(
        max_cusp_sdf_err <= 1.0e-7,
        "DEF-W0-11: cusp SDF truncation err {max_cusp_sdf_err:e} exceeded 1e-7"
    );
    assert!(
        max_lower_sdf_err <= 1.0e-12,
        "DEF-W0-11: linear lower boundary SDF err {max_lower_sdf_err:e} exceeded 1e-12"
    );
}

#[test]
fn regression_def_w0_12_wav_header_block_align_and_byte_rate() {
    let build_wav = |channels: u16, sample_rate: u32, byte_rate: u32, block_align: u16| -> Vec<u8> {
        let data_bytes: u32 = (channels as u32) * 2 * 4; // 4 frames
        let riff_size = 4 + (8 + 16) + (8 + data_bytes);
        let mut wav = Vec::with_capacity((riff_size + 8) as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&riff_size.to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&byte_rate.to_le_bytes());
        wav.extend_from_slice(&block_align.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.resize(wav.len() + data_bytes as usize, 0);
        wav
    };

    let mut out = [0.0f64; 8];
    // Valid stereo header: channels=2, block_align=4, byte_rate=44100*4=176400
    let ok_wav = build_wav(2, 44_100, 176_400, 4);
    assert_eq!(parse_wav_pcm16(&ok_wav, &mut out), Ok((44_100, 4)));

    // Corrupt block_align = 0, byte_rate = 0 must be rejected!
    let bad_zero = build_wav(1, 8_000, 0, 0);
    assert_eq!(parse_wav_pcm16(&bad_zero, &mut out), Err(VuxError::InvalidFormat));

    // Wrong block_align (3 instead of 4)
    let bad_align = build_wav(2, 44_100, 176_400, 3);
    assert_eq!(parse_wav_pcm16(&bad_align, &mut out), Err(VuxError::InvalidFormat));

    // Wrong byte_rate (88_200 instead of 176_400)
    let bad_rate = build_wav(2, 44_100, 88_200, 4);
    assert_eq!(parse_wav_pcm16(&bad_rate, &mut out), Err(VuxError::InvalidFormat));
}

#[test]
fn spring_params_invalid_dimension_and_settle_inf() {
    let init = SpringState::new(Vec3::new(1.0, -0.5, 0.25), Vec3::new(0.2, 0.0, -0.1));
    let dt = 1.0 / 60.0;

    let invalid_cases = [
        // omega0 <= 0
        SpringParams { omega0: 0.0, zeta: 0.8, eps_pos: 1e-4, eps_vel: 1e-4 },
        SpringParams { omega0: -2.0, zeta: 0.8, eps_pos: 1e-4, eps_vel: 1e-4 },
        // zeta < 0
        SpringParams { omega0: 12.0, zeta: -0.01, eps_pos: 1e-4, eps_vel: 1e-4 },
        SpringParams { omega0: 12.0, zeta: -1.0, eps_pos: 1e-4, eps_vel: 1e-4 },
        // eps_pos <= 0
        SpringParams { omega0: 12.0, zeta: 0.8, eps_pos: 0.0, eps_vel: 1e-4 },
        SpringParams { omega0: 12.0, zeta: 0.8, eps_pos: -1e-4, eps_vel: 1e-4 },
        // eps_vel <= 0
        SpringParams { omega0: 12.0, zeta: 0.8, eps_pos: 1e-4, eps_vel: 0.0 },
        SpringParams { omega0: 12.0, zeta: 0.8, eps_pos: 1e-4, eps_vel: -1e-4 },
    ];
    for p in invalid_cases {
        assert_eq!(p.validate(), Err(VuxError::InvalidDimension));
        assert_eq!(spring_settle_time(&p, &init), Err(VuxError::InvalidDimension));
        assert_eq!(spring_eval_f64(&p, &init, 0.1), Err(VuxError::InvalidDimension));
        assert_eq!(
            SpringStepperQ30::from_params(&p, 1.0, 0.0, dt).err(),
            Some(VuxError::InvalidDimension)
        );
    }

    let non_finite_cases = [
        SpringParams { omega0: f64::NAN, zeta: 0.8, eps_pos: 1e-4, eps_vel: 1e-4 },
        SpringParams { omega0: f64::INFINITY, zeta: 0.8, eps_pos: 1e-4, eps_vel: 1e-4 },
        SpringParams { omega0: 12.0, zeta: f64::NAN, eps_pos: 1e-4, eps_vel: 1e-4 },
        SpringParams { omega0: 12.0, zeta: f64::NEG_INFINITY, eps_pos: 1e-4, eps_vel: 1e-4 },
        SpringParams { omega0: 12.0, zeta: 0.8, eps_pos: f64::NAN, eps_vel: 1e-4 },
        SpringParams { omega0: 12.0, zeta: 0.8, eps_pos: 1e-4, eps_vel: f64::INFINITY },
    ];
    for p in non_finite_cases {
        assert_eq!(p.validate(), Err(VuxError::NonFiniteInput));
        assert_eq!(spring_settle_time(&p, &init), Err(VuxError::NonFiniteInput));
        assert_eq!(spring_eval_f64(&p, &init, 0.1), Err(VuxError::NonFiniteInput));
        assert_eq!(
            SpringStepperQ30::from_params(&p, 1.0, 0.0, dt).err(),
            Some(VuxError::NonFiniteInput)
        );
    }

    let valid = SpringParams {
        omega0: 16.0,
        zeta: 0.85,
        eps_pos: 1e-4,
        eps_vel: 1e-4,
    };
    assert_eq!(spring_eval_f64(&valid, &init, f64::NAN), Err(VuxError::NonFiniteInput));
    assert_eq!(
        spring_eval_f64(&valid, &init, f64::NEG_INFINITY),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(spring_eval_f64(&valid, &init, f64::INFINITY), Ok(SpringState::default()));

    // Undamped cyclic spring (zeta == 0.0) -> +Inf settling time & u32::MAX Q30 cyclic guard
    let undamped = SpringParams {
        omega0: 12.0,
        zeta: 0.0,
        eps_pos: 1e-4,
        eps_vel: 1e-4,
    };
    assert!(undamped.validate().is_ok());
    assert_eq!(spring_settle_time(&undamped, &init), Ok(f64::INFINITY));
    assert_eq!(
        spring_settle_time(&undamped, &SpringState::default()),
        Ok(f64::INFINITY)
    );
    assert_eq!(
        spring_eval_f64(&undamped, &init, f64::INFINITY),
        Err(VuxError::NonFiniteInput)
    );
    let q30_cyc = SpringStepperQ30::from_params(&undamped, 1.0, 0.0, dt).unwrap();
    assert_eq!(q30_cyc.settle_ticks, u32::MAX);

    // Damped equilibrium rest -> Ok(0.0) settle time and SpringState::default() across t >= 0
    assert_eq!(spring_settle_time(&valid, &SpringState::default()), Ok(0.0));
    assert_eq!(
        spring_eval_f64(&valid, &SpringState::default(), 0.25),
        Ok(SpringState::default())
    );
}

#[test]
fn t2_f1_04_challenger_overflow_and_nan_immunity() {
    let check_eval_no_inf_nan = |p: SpringParams, init: SpringState, t: f64| -> Result<SpringState, VuxError> {
        let ts = spring_settle_time(&p, &init)?;
        assert!(!ts.is_nan(), "spring_settle_time returned Ok(NaN) for {p:?}, {init:?}");
        if p.zeta == 0.0 {
            assert_eq!(ts, f64::INFINITY);
        }
        let res = spring_eval_f64(&p, &init, t);
        if let Ok(st) = res {
            assert!(
                st.pos.is_finite() && st.vel.is_finite(),
                "spring_eval_f64 returned non-finite Ok({st:?}) for {p:?}, {init:?}, t={t}"
            );
        } else {
            assert_eq!(res, Err(VuxError::DomainOverflow));
        }
        res
    };

    // 1-4: omega0=1e-100, zeta=0.8, v0=1e300 at t in {1e-160, 0.01, 1.0, 1e10}
    let p_slow = SpringParams { omega0: 1.0e-100, zeta: 0.8, eps_pos: 1.0e-4, eps_vel: 1.0e-4 };
    let st_v300 = SpringState::new(Vec3::ZERO, Vec3::new(1.0e300, 0.0, 0.0));
    let ts_slow = spring_settle_time(&p_slow, &st_v300).unwrap();
    assert!(ts_slow.is_finite() && ts_slow > 1.0e100, "ts_slow={ts_slow}");
    for t in [1.0e-160, 0.01, 1.0] {
        let out = check_eval_no_inf_nan(p_slow, st_v300, t).unwrap();
        assert!(out.pos.x.is_finite() && out.vel.x.is_finite());
    }
    assert_eq!(
        check_eval_no_inf_nan(p_slow, st_v300, 1.0e10),
        Err(VuxError::DomainOverflow)
    );

    // 5: omega0=1e160, zeta=1.0, u0=1e300, t=1e-160 -> true vel = -3.68e459 => Err(DomainOverflow)
    let p_crit = SpringParams { omega0: 1.0e160, zeta: 1.0, eps_pos: 1.0e-4, eps_vel: 1.0e-4 };
    let st_u300 = SpringState::new(Vec3::new(1.0e300, 0.0, 0.0), Vec3::ZERO);
    assert_eq!(
        check_eval_no_inf_nan(p_crit, st_u300, 1.0e-160),
        Err(VuxError::DomainOverflow)
    );

    // 6-7: omega0=12.0, zeta=1e12, u0=1e300 or v0=1e300, t=1e-160 -> true outputs finite!
    let p_high_z = SpringParams { omega0: 12.0, zeta: 1.0e12, eps_pos: 1.0e-4, eps_vel: 1.0e-4 };
    let r6 = check_eval_no_inf_nan(p_high_z, st_u300, 1.0e-160).unwrap();
    assert!((r6.pos.x - 1.0e300).abs() / 1.0e300 <= 1.0e-12);
    let r7 = check_eval_no_inf_nan(p_high_z, st_v300, 1.0e-160).unwrap();
    assert!((r7.vel.x - 1.0e300).abs() / 1.0e300 <= 1.0e-12);

    // 8-10: omega0=1e10, zeta=1e-12, u0=1e300 at t in {1e-160, 0.01, 1.0}
    let p_under = SpringParams { omega0: 1.0e10, zeta: 1.0e-12, eps_pos: 1.0e-4, eps_vel: 1.0e-4 };
    let r8 = check_eval_no_inf_nan(p_under, st_u300, 1.0e-160).unwrap();
    assert!(r8.vel.x.is_finite());
    assert_eq!(check_eval_no_inf_nan(p_under, st_u300, 0.01), Err(VuxError::DomainOverflow));
    assert_eq!(check_eval_no_inf_nan(p_under, st_u300, 1.0), Err(VuxError::DomainOverflow));

    // Branch 3 extreme cases
    let p_b3_a = SpringParams { omega0: 1.0e-200, zeta: 1.0e200, eps_pos: 1.0e-4, eps_vel: 1.0e-4 };
    let st_b3_a = SpringState::new(Vec3::ZERO, Vec3::new(1.0e200, 0.0, 0.0));
    let r_b3_a = check_eval_no_inf_nan(p_b3_a, st_b3_a, 1.0).unwrap();
    assert!((r_b3_a.pos.x - 4.323_323_583_816_936e199).abs() / 1.0e199 <= 1.0e-10);

    let p_b3_b = SpringParams { omega0: 1.0e308, zeta: 1.1, eps_pos: 1.0e-4, eps_vel: 1.0e-4 };
    let st_b3_b = SpringState::new(Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0));
    let r_b3_b = check_eval_no_inf_nan(p_b3_b, st_b3_b, 1.0e-308).unwrap();
    assert!(r_b3_b.pos.is_finite() && r_b3_b.vel.is_finite());

    let p_b3_c = SpringParams { omega0: 1.0e160, zeta: 1.0e308, eps_pos: 1.0e-4, eps_vel: 1.0e-4 };
    let r_b3_c = check_eval_no_inf_nan(p_b3_c, SpringState::new(Vec3::X, Vec3::ZERO), 1.0e150).unwrap();
    assert!(r_b3_c.pos.x > 0.0 && r_b3_c.pos.x < 1.0);

    // PeriodicOscillator hardening
    let osc1 = PeriodicOscillator::new(0.0, 1.0, 1.0e200, 0.0).unwrap();
    assert_eq!(osc1.evaluate(1.0e200), Err(VuxError::DomainOverflow));
    let osc2 = PeriodicOscillator::new(0.0, 1.0e200, 1.0e200, 0.0).unwrap();
    assert_eq!(osc2.evaluate(0.0), Ok((1.0e200, 0.0)));
    assert_eq!(osc2.evaluate(0.1), Err(VuxError::DomainOverflow));
    let osc3 = PeriodicOscillator::new(1.5e308, 1.5e308, 1.0, 0.0).unwrap();
    assert_eq!(osc3.evaluate(0.0), Err(VuxError::DomainOverflow));

    // PlummerGravityField hardening
    let pf_far = PlummerGravityField::new(Vec3::new(-1.0e308, 0.0, 0.0), 1.0, 1.0).unwrap();
    let f_far = pf_far.evaluate(Vec3::new(1.0e308, 0.0, 0.0)).unwrap();
    assert!(f_far.is_finite() && f_far.x <= 0.0);
    let pf_far_pos = PlummerGravityField::new(Vec3::new(-1.0e100, 0.0, 0.0), 1.0e308, 1.0).unwrap();
    let f_far_pos = pf_far_pos.evaluate(Vec3::new(1.0e100, 0.0, 0.0)).unwrap();
    assert!(f_far_pos.is_finite() && f_far_pos.x < 0.0);
    let pf_ov = PlummerGravityField::new(Vec3::ZERO, 1.0, 1.0e-200).unwrap();
    assert_eq!(pf_ov.evaluate(Vec3::new(1.0e-200, 0.0, 0.0)), Err(VuxError::DomainOverflow));

    // LambOseenVortexField hardening
    let vf_far = LambOseenVortexField::new(
        Vec3::new(-1.0e308, -1.0e308, -1.0e308),
        Vec3::new(1.0, 1.0, 1.0),
        1.0,
        1.0,
    )
    .unwrap();
    let v_far = vf_far.evaluate(Vec3::new(1.0e308, 1.0e308, 1.0e308)).unwrap();
    assert!(v_far.is_finite());
    let vf_ov = LambOseenVortexField::new(Vec3::ZERO, Vec3::Z, 1.0e200, 1.0e-200).unwrap();
    assert_eq!(vf_ov.evaluate(Vec3::new(1.0e-200, 0.0, 0.0)), Err(VuxError::DomainOverflow));

    // fd_divergence_f64 / fd_curl_f64 overflow guard
    struct HugeSignField;
    impl VectorField3D for HugeSignField {
        fn evaluate(&self, p: Vec3) -> Result<Vec3, VuxError> {
            let s = |v: f64| if v >= 0.0 { 1.0e308 } else { -1.0e308 };
            Ok(Vec3::new(s(p.x) + s(p.y), s(p.y) + s(p.z), s(p.z) + s(p.x)))
        }
    }
    assert_eq!(fd_divergence_f64(&HugeSignField, Vec3::ZERO), Err(VuxError::DomainOverflow));
    assert_eq!(fd_curl_f64(&HugeSignField, Vec3::ZERO), Err(VuxError::DomainOverflow));

    // rk4_step_guarded subnormal underflow guard (h_try = 5e-324)
    let pf_ok = PlummerGravityField::new(Vec3::ZERO, 1.0, 1.0).unwrap();
    assert_eq!(
        rk4_step_guarded(&pf_ok, Vec3::new(2.0, 0.0, 0.0), 5.0e-324, 1.0e-3),
        Err(VuxError::InvalidDimension)
    );
    let tiny_ok = rk4_step_guarded(&pf_ok, Vec3::new(2.0, 0.0, 0.0), 1.0e-322, 1.0e-3).unwrap();
    assert!(tiny_ok.is_some());
}

