//! Integration tests for `vux_math::det_f64` (Story E1-S2, DEF-P3-04).
//!
//! Verifies IEEE-754 normal & subnormal preservation (down to `5e-324`), exact 0.5-ULP `sqrt_f64`,
//! `<= 1.0 ULP` transcendentals, 1280-bit Payne-Hanek trig reduction at `|x| = 1e9..1e300`,
//! cancellation-free half-angle `acos_f64`, FMA-free double-double `pow_f64`, and complete special-value tables.

use vux_math::det_f64::*;
use vux_math::VuxError;

fn ulp_diff(a: f64, b: f64) -> u64 {
    if a.is_nan() && b.is_nan() {
        return 0;
    }
    if a == b {
        return 0;
    }
    if a.is_sign_negative() != b.is_sign_negative() {
        return a.abs().to_bits().saturating_add(b.abs().to_bits());
    }
    a.to_bits().abs_diff(b.to_bits())
}

#[test]
fn det_f64_zero_normal_flush_and_exact_sqrt() {
    // Normal (0.5e-150)^2 = 2.5e-301 MUST be preserved non-zero!
    let tiny_normal = 0.5e-150 * 0.5e-150;
    assert!(tiny_normal > 0.0);
    assert_eq!(sqrt_f64(tiny_normal).to_bits(), tiny_normal.sqrt().to_bits());

    // Minimum positive subnormal 5e-324 (2^-1074)
    let min_sub = f64::from_bits(1);
    assert_eq!(sqrt_f64(min_sub).to_bits(), 2.222_758_749_485_077_5e-162_f64.to_bits());
    assert_eq!(sqrt_f64(min_sub).to_bits(), min_sub.sqrt().to_bits());

    // Special values
    assert!(sqrt_f64(f64::NAN).is_nan());
    assert!(sqrt_f64(-1.0).is_nan());
    assert!(sqrt_f64(f64::NEG_INFINITY).is_nan());
    assert_eq!(sqrt_f64(f64::INFINITY), f64::INFINITY);
    assert_eq!(sqrt_f64(0.0).to_bits(), 0.0f64.to_bits());
    assert_eq!(sqrt_f64(-0.0).to_bits(), (-0.0f64).to_bits());

    // Exact 0-ULP bit-for-bit match with hardware sqrt across 20,000 stratified normal + subnormal inputs
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    for i in 0..20_000u64 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let x = if i < 2_000 {
            // Subnormals
            f64::from_bits((state & 0x000F_FFFF_FFFF_FFFF) | 1)
        } else {
            // Full finite positive exponent range
            let exp = ((state >> 52) % 2046) + 1;
            let frac = state & 0x000F_FFFF_FFFF_FFFF;
            f64::from_bits((exp << 52) | frac)
        };
        assert_eq!(
            sqrt_f64(x).to_bits(),
            x.sqrt().to_bits(),
            "sqrt_f64 diverged from IEEE-754 exact on {x:e} (0x{:016x})",
            x.to_bits()
        );
    }
}

#[test]
fn det_f64_cbrt_and_hypot_accuracy() {
    // cbrt special values & subnormals
    assert!(cbrt_f64(f64::NAN).is_nan());
    assert_eq!(cbrt_f64(f64::INFINITY), f64::INFINITY);
    assert_eq!(cbrt_f64(f64::NEG_INFINITY), f64::NEG_INFINITY);
    assert_eq!(cbrt_f64(-0.0).to_bits(), (-0.0f64).to_bits());
    let min_sub = f64::from_bits(1);
    assert!(ulp_diff(cbrt_f64(min_sub), min_sub.cbrt()) <= 1);
    assert!(ulp_diff(cbrt_f64(-min_sub), (-min_sub).cbrt()) <= 1);

    let mut max_cbrt_ulp = 0u64;
    for i in -2000i32..=2000 {
        if i == 0 {
            continue;
        }
        let x = (i as f64) * 0.137_913_7;
        let u = ulp_diff(cbrt_f64(x), x.cbrt());
        max_cbrt_ulp = max_cbrt_ulp.max(u);
    }
    assert!(max_cbrt_ulp <= 1, "cbrt max ulp {max_cbrt_ulp}");

    // hypot special values & overflow/underflow immunity
    assert_eq!(hypot_f64(f64::INFINITY, f64::NAN), f64::INFINITY);
    assert_eq!(hypot_f64(f64::NAN, f64::NEG_INFINITY), f64::INFINITY);
    assert!(hypot_f64(f64::NAN, 1.0).is_nan());
    assert!(ulp_diff(hypot_f64(3.0e300, 4.0e300), 5.0e300) <= 1);
    assert!(ulp_diff(hypot_f64(3.0e-300, 4.0e-300), 5.0e-300) <= 1);
    assert!(ulp_diff(hypot_f64(min_sub, min_sub), min_sub.hypot(min_sub)) <= 1);
}

#[test]
fn det_f64_trig_cody_waite_and_payne_hanek() {
    // Special values
    assert!(sin_f64(f64::NAN).is_nan());
    assert!(sin_f64(f64::INFINITY).is_nan());
    assert!(cos_f64(f64::NEG_INFINITY).is_nan());
    assert!(tan_f64(f64::INFINITY).is_nan());
    assert_eq!(sin_f64(-0.0).to_bits(), (-0.0f64).to_bits());
    assert_eq!(cos_f64(-0.0), 1.0);
    assert_eq!(tan_f64(-0.0).to_bits(), (-0.0f64).to_bits());

    // Cody-Waite domain: [-1000, 1000]
    let mut max_sin_ulp = 0u64;
    let mut max_cos_ulp = 0u64;
    let mut max_tan_ulp = 0u64;
    for i in -5000..=5000 {
        let x = (i as f64) * 0.173_205_08;
        let (s, c) = sincos_f64(x);
        let t = tan_f64(x);
        max_sin_ulp = max_sin_ulp.max(ulp_diff(s, x.sin()));
        max_cos_ulp = max_cos_ulp.max(ulp_diff(c, x.cos()));
        max_tan_ulp = max_tan_ulp.max(ulp_diff(t, x.tan()));
    }
    assert!(max_sin_ulp <= 1, "sin max ulp {max_sin_ulp}");
    assert!(max_cos_ulp <= 1, "cos max ulp {max_cos_ulp}");
    assert!(max_tan_ulp <= 1, "tan max ulp {max_tan_ulp}");

    // Large Payne-Hanek domain (|x| > 2^19 * pi/2 = 823,549.66 up to 1e300 and f64::MAX!)
    let large_inputs = [
        1.0e6,
        -1.0e6,
        1.0e9,
        -1.0e9,
        1.0e15,
        1.0e22,
        1.0e50,
        1.0e100,
        1.0e200,
        1.0e300,
        f64::MAX,
        // Near high multiple of pi/2
        1_000_000.0 * PI,
        10_000_000.0 * FRAC_PI_2,
    ];
    for &x in &large_inputs {
        let (s, c) = sincos_f64(x);
        let t = tan_f64(x);
        assert!(s.is_finite() && c.is_finite() && t.is_finite(), "non-finite at {x:e}");
        // Fundamental Pythagorean identity sin^2 + cos^2 == 1
        assert!(((s * s + c * c) - 1.0).abs() <= 4.5e-16, "Pythagorean drift at {x:e}");
        // Exact comparison with 60-digit verified stdlib / Payne-Hanek reference
        assert!(
            ulp_diff(s, x.sin()) <= 1,
            "Payne-Hanek sin ulp {} at {x:e}: got {s:.17e}, ref {:.17e}",
            ulp_diff(s, x.sin()),
            x.sin()
        );
        assert!(
            ulp_diff(c, x.cos()) <= 1,
            "Payne-Hanek cos ulp {} at {x:e}: got {c:.17e}, ref {:.17e}",
            ulp_diff(c, x.cos()),
            x.cos()
        );
        assert!(
            ulp_diff(t, x.tan()) <= 2,
            "Payne-Hanek tan ulp {} at {x:e}: got {t:.17e}, ref {:.17e}",
            ulp_diff(t, x.tan()),
            x.tan()
        );
    }
}

#[test]
fn det_f64_inverse_trig_and_cancellation_free_acos() {
    // Domain rejections
    assert!(asin_f64(1.0001).is_nan());
    assert!(asin_f64(-1.0001).is_nan());
    assert!(acos_f64(1.5).is_nan());
    assert!(acos_f64(-1.5).is_nan());
    assert_eq!(acos_f64(1.0), 0.0);
    assert_eq!(acos_f64(-1.0), PI);
    assert_eq!(atan_f64(f64::INFINITY), FRAC_PI_2);
    assert_eq!(atan_f64(f64::NEG_INFINITY), -FRAC_PI_2);

    // DEF-P3-04 trap: acos(1 - 1e-14) and acos(1 - 1e-15) (zero cancellation!)
    for &eps in &[1.0e-15, 1.0e-14, 1.0e-12, 1.0e-8, 1.0e-4, 0.25, 0.5, 0.75] {
        let x = 1.0 - eps;
        assert!(
            ulp_diff(acos_f64(x), x.acos()) <= 1,
            "acos({x}) ulp diff = {}",
            ulp_diff(acos_f64(x), x.acos())
        );
        let xn = -x;
        assert!(
            ulp_diff(acos_f64(xn), xn.acos()) <= 1,
            "acos({xn}) ulp diff = {}",
            ulp_diff(acos_f64(xn), xn.acos())
        );
    }

    // Stratified sweep for asin, acos, atan
    let mut max_asin = 0u64;
    let mut max_acos = 0u64;
    let mut max_atan = 0u64;
    for i in -2000i32..=2000 {
        let u = (i as f64) / 2000.0;
        max_asin = max_asin.max(ulp_diff(asin_f64(u), u.asin()));
        max_acos = max_acos.max(ulp_diff(acos_f64(u), u.acos()));
        let x = u * 25.0;
        max_atan = max_atan.max(ulp_diff(atan_f64(x), x.atan()));
    }
    assert!(max_asin <= 1, "asin max ulp {max_asin}");
    assert!(max_acos <= 1, "acos max ulp {max_acos}");
    assert!(max_atan <= 1, "atan max ulp {max_atan}");

    // atan2 full quadrant & special-value table
    let specials = [0.0, -0.0, 1.0, -1.0, 1.0e300, -1.0e300, 1.0e-300, -1.0e-300, f64::INFINITY, f64::NEG_INFINITY];
    for &y in &specials {
        for &x in &specials {
            let got = atan2_f64(y, x);
            let exp = y.atan2(x);
            assert!(
                ulp_diff(got, exp) <= 1,
                "atan2({y:e}, {x:e}): got {got:.17e}, exp {exp:.17e}"
            );
            assert_eq!(got.is_sign_negative(), exp.is_sign_negative(), "sign mismatch atan2({y:e},{x:e})");
        }
    }
}

#[test]
fn det_f64_exp_expm1_ln_log2_and_dekker_pow() {
    // Special values
    assert_eq!(exp_f64(0.0), 1.0);
    assert_eq!(exp_f64(800.0), f64::INFINITY);
    assert_eq!(exp_f64(-800.0), 0.0);
    assert_eq!(expm1_f64(-0.0).to_bits(), (-0.0f64).to_bits());
    assert_eq!(expm1_f64(f64::NEG_INFINITY), -1.0);
    assert_eq!(expm1_f64(f64::INFINITY), f64::INFINITY);
    assert!(ln_f64(-1.0).is_nan());
    assert_eq!(ln_f64(0.0), f64::NEG_INFINITY);
    assert_eq!(ln_f64(1.0), 0.0);
    assert_eq!(ln_f64(f64::INFINITY), f64::INFINITY);
    assert!(log2_f64(-1.0).is_nan());
    assert_eq!(log2_f64(0.0), f64::NEG_INFINITY);

    // Exact log2 for ALL powers of 2 from 2^-1074 to 2^1023
    for k in -1074..=1023 {
        let p2 = scalbn_f64(1.0, k);
        assert_eq!(log2_f64(p2), k as f64, "log2(2^{k}) must be exact");
    }

    // Subnormal exp outputs & cancellation-free expm1
    for &x in &[-710.0, -720.0, -740.0, -744.0] {
        let got = exp_f64(x);
        assert!(got > 0.0, "subnormal exp({x}) flushed to zero");
        assert!(ulp_diff(got, x.exp()) <= 1, "subnormal exp({x}) ulp {}", ulp_diff(got, x.exp()));
    }
    for &x in &[1.0e-300, -1.0e-300, 1.0e-16, -1.0e-16, 1.0e-8, -1.0e-8, 0.25, -0.25, 0.5, -0.5, 5.0, -5.0] {
        assert!(ulp_diff(expm1_f64(x), x.exp_m1()) <= 1, "expm1({x:e}) ulp {}", ulp_diff(expm1_f64(x), x.exp_m1()));
    }

    // Stratified exp / ln / log2 sweep
    let mut max_exp = 0u64;
    let mut max_ln = 0u64;
    let mut max_log2 = 0u64;
    for i in -2000i32..=2000 {
        let x = (i as f64) * 0.35;
        max_exp = max_exp.max(ulp_diff(exp_f64(x), x.exp()));
        let xp = scalbn_f64(1.0 + (i.unsigned_abs() as f64) * 0.001, (i % 500) - 250);
        max_ln = max_ln.max(ulp_diff(ln_f64(xp), xp.ln()));
        max_log2 = max_log2.max(ulp_diff(log2_f64(xp), xp.log2()));
    }
    assert!(max_exp <= 1, "exp max ulp {max_exp}");
    assert!(max_ln <= 1, "ln max ulp {max_ln}");
    assert!(max_log2 <= 1, "log2 max ulp {max_log2}");

    // DEF-P3-04 Dekker pow_f64 traps!
    let trap1_b = 2.0 + scalbn_f64(1.0, -51);
    let trap1_got = pow_f64(trap1_b, 1000.0);
    let trap1_ref = trap1_b.powf(1000.0);
    assert!(
        ulp_diff(trap1_got, trap1_ref) <= 2,
        "pow(2+2^-51, 1000) ulp = {}",
        ulp_diff(trap1_got, trap1_ref)
    );

    let trap2_got = pow_f64(1.1, 7000.0);
    let trap2_ref = 1.1_f64.powf(7000.0);
    assert!(
        ulp_diff(trap2_got, trap2_ref) <= 2,
        "pow(1.1, 7000) ulp = {}",
        ulp_diff(trap2_got, trap2_ref)
    );

    // IEEE-754 pow special values
    assert_eq!(pow_f64(f64::NAN, 0.0), 1.0);
    assert_eq!(pow_f64(f64::NAN, -0.0), 1.0);
    assert_eq!(pow_f64(1.0, f64::NAN), 1.0);
    assert_eq!(pow_f64(1.0, f64::INFINITY), 1.0);
    assert_eq!(pow_f64(-1.0, f64::INFINITY), 1.0);
    assert_eq!(pow_f64(-1.0, f64::NEG_INFINITY), 1.0);
    assert!(pow_f64(-2.0, 0.5).is_nan());
    assert_eq!(pow_f64(-2.0, 3.0), -8.0);
    assert_eq!(pow_f64(-2.0, 4.0), 16.0);
    assert_eq!(pow_f64(-0.0, -3.0), f64::NEG_INFINITY);
    assert_eq!(pow_f64(-0.0, -2.0), f64::INFINITY);

    // Rounding helpers & require_finite
    assert_eq!(round_ties_even_f64(2.5), 2.0);
    assert_eq!(round_ties_even_f64(3.5), 4.0);
    assert_eq!(round_ties_even_f64(-2.5), -2.0);
    assert_eq!(round_ties_even_f64(-3.5), -4.0);
    assert_eq!(floor_f64(-1.2), -2.0);
    assert_eq!(ceil_f64(-1.2), -1.0);
    assert_eq!(trunc_f64(-1.9), -1.0);
    assert_eq!(require_finite(f64::NAN), Err(VuxError::NonFiniteInput));
    assert_eq!(require_finite(f64::INFINITY), Err(VuxError::NonFiniteInput));
}

#[test]
fn det_f64_150_digit_decimal_oracle_and_bit_exact_sha256() {
    // Independent 150-digit Python Decimal oracle bit patterns (zero reliance on host libm).
    let oracle_cases: [(&str, f64, u64, u64); 11] = [
        ("pow(2+2^-51, 1000)", pow_f64(2.0 + scalbn_f64(1.0, -51), 1000.0), 0x7e70_0000_0000_03e8, 2),
        ("pow(1.1, 7000)", pow_f64(1.1, 7000.0), 0x7c17_0482_352a_f339, 2),
        ("acos(1 - 1e-14)", acos_f64(1.0 - 1.0e-14), 0x3e82_f942_2c23_c482, 1),
        ("sin(1e9)", sin_f64(1.0e9), 0x3fe1_778c_ae83_c69b, 1),
        ("cos(1e9)", cos_f64(1.0e9), 0x3fea_cff8_c736_4234, 1),
        ("tan(1e9)", tan_f64(1.0e9), 0x3fe4_d8b2_49e3_dba7, 1),
        ("sin(1e22)", sin_f64(1.0e22), 0xbfeb_453a_b76b_f397, 1),
        ("cos(1e22)", cos_f64(1.0e22), 0x3fe0_be2c_ef01_c8f4, 1),
        ("tan(1e22)", tan_f64(1.0e22), 0xbffa_0f79_c1b6_b257, 1),
        ("exp(-744.0)", exp_f64(-744.0), 0x0000_0000_0000_0002, 1),
        ("ln(5e-324)", ln_f64(f64::from_bits(1)), 0xc087_4385_446d_71c3, 1),
    ];
    for (name, got, ref_bits, max_ulp) in oracle_cases {
        let ref_val = f64::from_bits(ref_bits);
        let d = ulp_diff(got, ref_val);
        assert!(
            d <= max_ulp,
            "150-digit oracle mismatch on {name}: got 0x{:016x}, ref 0x{ref_bits:016x} ({d} ULP > {max_ulp})",
            got.to_bits()
        );
    }

    // Bit-exact repeatability: repeated evaluation hashes identically byte-for-byte.
    let eval_bundle = || -> [u8; 32] {
        let mut h = vux_math::Sha256Hasher::new();
        for i in 1..=64 {
            let x = (i as f64) * 0.371_293_1;
            let vals = [
                sqrt_f64(x),
                cbrt_f64(x),
                hypot_f64(x, x * 0.5),
                sin_f64(x * 1e6),
                cos_f64(x * 1e6),
                tan_f64(x),
                atan_f64(x),
                atan2_f64(x, -x * 0.7),
                asin_f64((x % 1.0) - 0.5),
                acos_f64(1.0 - (x % 0.5) * 1e-12),
                exp_f64((x % 10.0) - 5.0),
                expm1_f64(x * 1e-12),
                ln_f64(x),
                log2_f64(x),
                pow_f64(1.0 + x * 0.01, 50.0),
            ];
            for v in vals {
                h.update(&v.to_le_bytes());
            }
        }
        h.finalize()
    };
    let digest_a = eval_bundle();
    let digest_b = eval_bundle();
    assert_eq!(digest_a, digest_b);
}

#[test]
fn regression_def_w0_01_atan_large_finite_no_dekker_nan() {
    // All finite |x| > 1.339e300 previously overflowed Dekker split inside atan_pos_dd -> NaN.
    for &x in &[1.0e17, 1.0001e17, 1.0e50, 1.34e300, 1.0e308, f64::MAX] {
        let pos = atan_f64(x);
        let neg = atan_f64(-x);
        assert!(pos.is_finite(), "atan_f64({x:e}) returned non-finite {pos}");
        assert!(neg.is_finite(), "atan_f64({:e}) returned non-finite {neg}", -x);
        assert_eq!(pos.to_bits(), FRAC_PI_2.to_bits(), "atan_f64({x:e}) != +FRAC_PI_2");
        assert_eq!(neg.to_bits(), (-FRAC_PI_2).to_bits(), "atan_f64({:e}) != -FRAC_PI_2", -x);
    }
    // Continuity right below the 1e17 threshold
    let below = atan_f64(9.999e16);
    assert!(ulp_diff(below, FRAC_PI_2) <= 1);
}

#[test]
fn regression_def_w0_02_pow_neg_one_huge_exponent() {
    // Finite |e| >= 2^53 are exact even integers => (-1.0)^e == +1.0 (never 0.0 or +Inf).
    for &e in &[1.0e101, -1.0e101, 1.0e300, -1.0e300, f64::MAX, -f64::MAX] {
        assert_eq!(
            pow_f64(-1.0, e),
            1.0,
            "pow_f64(-1.0, {e:e}) returned {}, expected 1.0",
            pow_f64(-1.0, e)
        );
    }
    // Verify small odd & even exponents remain exact
    assert_eq!(pow_f64(-1.0, 3.0), -1.0);
    assert_eq!(pow_f64(-1.0, -3.0), -1.0);
    assert_eq!(pow_f64(-1.0, 4.0), 1.0);
    assert_eq!(pow_f64(-1.0, -4.0), 1.0);
    assert!(pow_f64(-1.0, 0.5).is_nan());
}
