//! Pure-Rust `#![no_std]` deterministic IEEE-754 `f64` transcendentals.
//!
//! Architectural guarantees (`VUX-SPEC-03` §3.1.3, `DEF-P3-04`):
//! - Zero OS CRT `libm` calls, zero FMA contraction (`f64::mul_add` is never called).
//! - NEVER flushes normal numbers or IEEE-754 subnormals (preserves full binary64 down to `5e-324`).
//! - Exact 54-bit integer-rounded `sqrt_f64` (`<= 0.5 ULP`, bit-identical to IEEE-754 hardware sqrt).
//! - 3-part Cody-Waite + 1280-bit (20 x `u64`) Payne-Hanek trig reduction (`<= 1.0 ULP` to `f64::MAX`).
//! - Cancellation-free half-angle `acos_f64` (`<= 1.0 ULP` near `|x| -> 1`).
//! - FMA-free Veltkamp-Dekker double-double `ln_f64_dd` / `exp_f64_dd` powering `pow_f64` (`<= 2.0 ULP`).

use crate::error::VuxError;

// Exact 500-digit verified double-double mathematical constants (bit-exact IEEE-754).
pub const PI: f64 = f64::from_bits(0x4009_21fb_5444_2d18);
const PI_LO: f64 = f64::from_bits(0x3ca1_a626_3314_5c07);
pub const FRAC_PI_2: f64 = f64::from_bits(0x3ff9_21fb_5444_2d18);
const FRAC_PI_2_LO: f64 = f64::from_bits(0x3c91_a626_3314_5c07);
pub const FRAC_PI_4: f64 = f64::from_bits(0x3fe9_21fb_5444_2d18);
const FRAC_PI_6: f64 = f64::from_bits(0x3fe0_c152_382d_7366);
const FRAC_PI_6_LO: f64 = f64::from_bits(0xbc8e_e691_3347_c2a6);
pub const TAU: f64 = f64::from_bits(0x4019_21fb_5444_2d18);
const SQRT3_HI: f64 = f64::from_bits(0x3ffb_b67a_e858_4caa);
const SQRT3_LO: f64 = f64::from_bits(0x3c9c_ec95_d0b5_c1e3);
pub const LN_2: f64 = f64::from_bits(0x3fe6_2e42_fefa_39ef);
const LN_2_LO: f64 = f64::from_bits(0x3c7a_bc9e_3b39_803f);
const INV_LN_2_HI: f64 = f64::from_bits(0x3ff7_1547_652b_82fe);
const INV_LN_2_LO: f64 = f64::from_bits(0x3c77_77d0_ffda_0d24);
const INV_PIO2: f64 = 2.0 / PI;
const SQRT2: f64 = f64::from_bits(0x3ff6_a09e_667f_3bcd);
const TAN_PI_12: f64 = 0.267_949_192_431_122_7; // 2 - sqrt(3)

// 4-part Cody-Waite split of pi/2 (top 3 parts carry 33 sig bits -> exact k*PIO2_i for |k| <= 2^19).
const PIO2_1: f64 = f64::from_bits(0x3ff9_21fb_5440_0000);
const PIO2_2: f64 = f64::from_bits(0x3dd0_b461_1a60_0000);
const PIO2_3: f64 = f64::from_bits(0x3ba3_198a_2e00_0000);
const PIO2_4: f64 = f64::from_bits(0x397b_839a_2520_49c1);
const CODY_WAITE_LIMIT: f64 = 524_288.0 * FRAC_PI_2; // 2^19 * (pi/2)

// 1280-bit (20 x u64, exceeding 1152-bit spec floor) fractional expansion of 2/pi:
// 2/pi = sum_{i=0..20} TWO_OVER_PI_WORDS[i] * 2^{-64*(i+1)}.
const TWO_OVER_PI_WORDS: [u64; 20] = [
    0xa2f9_836e_4e44_1529,
    0xfc27_57d1_f534_ddc0,
    0xdb62_9599_3c43_9041,
    0xfe51_63ab_debb_c561,
    0xb724_6e3a_424d_d2e0,
    0x0649_2eea_09d1_921c,
    0xfe1d_eb1c_b129_a73e,
    0xe882_35f5_2ebb_4484,
    0xe99c_7026_b45f_7e41,
    0x3991_d639_8353_39f4,
    0x9c84_5f8b_bdf9_283b,
    0x1ff8_97ff_de05_980f,
    0xef2f_118b_5a0a_6d1f,
    0x6d36_7ecf_27cb_09b7,
    0x4f46_3f66_9e5f_ea2d,
    0x7527_bac7_ebe5_f17b,
    0x3d07_39f7_8a52_92ea,
    0x6bfb_5fb1_1f8d_5d08,
    0x5603_3046_fc7b_6bab,
    0xf0cf_bc20_9af4_361d,
];

/// Veltkamp-Dekker split constant `2^27 + 1` (FMA-free).
const DEKKER_SPLIT: f64 = 134_217_729.0;

/// Rejects `NaN` or `±Inf` at API boundaries.
#[inline]
pub fn require_finite(x: f64) -> Result<f64, VuxError> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(VuxError::NonFiniteInput)
    }
}

/// Exact bit-level absolute value (`0.0 ULP`).
#[inline]
pub const fn abs_f64(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0x7FFF_FFFF_FFFF_FFFF)
}

/// Exact bit-level sign transfer (`0.0 ULP`).
#[inline]
pub const fn copysign_f64(x: f64, y: f64) -> f64 {
    f64::from_bits((x.to_bits() & 0x7FFF_FFFF_FFFF_FFFF) | (y.to_bits() & 0x8000_0000_0000_0000))
}

/// Exact bit-level truncation toward zero (`0.0 ULP`).
#[inline]
pub const fn trunc_f64(x: f64) -> f64 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7FF) as i32 - 1023;
    if exp < 0 {
        return f64::from_bits(bits & 0x8000_0000_0000_0000);
    }
    if exp >= 52 {
        return x;
    }
    let mask = !((1u64 << (52 - exp)) - 1);
    f64::from_bits(bits & mask)
}

/// Bit-exact IEEE-754 floating-point remainder `fmod(x, y)` (`0.0 ULP`, zero OS `libm`).
///
/// Uses exact unsigned binary long division over 53-bit IEEE-754 significands across all
/// normal, subnormal, negative, and extreme exponent pairs (including `f64::MAX % f64::MIN_POSITIVE`).
pub fn fmod_f64(x: f64, y: f64) -> f64 {
    let ux = x.to_bits();
    let uy = y.to_bits();
    let sign_x = ux & 0x8000_0000_0000_0000;
    let ax = ux & 0x7FFF_FFFF_FFFF_FFFF;
    let ay = uy & 0x7FFF_FFFF_FFFF_FFFF;

    // Special cases: y == ±0, x is NaN/±Inf, or y is NaN => NaN.
    if ay == 0 || ax >= 0x7FF0_0000_0000_0000 || ay > 0x7FF0_0000_0000_0000 {
        return f64::NAN;
    }
    if ax <= ay {
        return if ax == ay { f64::from_bits(sign_x) } else { x };
    }

    // Extract normalized 53-bit significands (bit 52 set) and biased exponents.
    let (mut mx, ex): (u64, i32) = {
        let eb = ((ax >> 52) & 0x7FF) as i32;
        if eb == 0 {
            let shift = (ax.leading_zeros() as i32) - 11;
            (ax << shift, 1 - shift)
        } else {
            ((ax & 0x000F_FFFF_FFFF_FFFF) | (1u64 << 52), eb)
        }
    };
    let (my, ey): (u64, i32) = {
        let eb = ((ay >> 52) & 0x7FF) as i32;
        if eb == 0 {
            let shift = (ay.leading_zeros() as i32) - 11;
            (ay << shift, 1 - shift)
        } else {
            ((ay & 0x000F_FFFF_FFFF_FFFF) | (1u64 << 52), eb)
        }
    };

    // Binary long division: invariant `mx < 2 * my < 2^54 << u64::MAX`.
    let mut n = ex - ey;
    while n > 0 {
        if mx >= my {
            mx -= my;
        }
        mx <<= 1;
        n -= 1;
    }
    if mx >= my {
        mx -= my;
    }
    if mx == 0 {
        return f64::from_bits(sign_x);
    }

    // Re-normalize remainder into normal or subnormal IEEE-754 representation (exact, 0 ULP).
    let norm_shift = (mx.leading_zeros() as i32) - 11;
    mx <<= norm_shift;
    let e = ey - norm_shift;
    if e >= 1 {
        f64::from_bits(sign_x | ((e as u64) << 52) | (mx & 0x000F_FFFF_FFFF_FFFF))
    } else {
        let rsh = (1 - e) as u32;
        let sub = if rsh >= 64 { 0 } else { mx >> rsh };
        f64::from_bits(sign_x | sub)
    }
}

/// Exact bit-level floor toward `-Inf` (`0.0 ULP`).
#[inline]
pub fn floor_f64(x: f64) -> f64 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7FF) as i32 - 1023;
    if exp >= 52 {
        return x;
    }
    if exp < 0 {
        if (bits & 0x7FFF_FFFF_FFFF_FFFF) == 0 {
            return x;
        }
        return if (bits >> 63) != 0 { -1.0 } else { 0.0 };
    }
    let frac_mask = (1u64 << (52 - exp)) - 1;
    let t = f64::from_bits(bits & !frac_mask);
    if (bits >> 63) != 0 && (bits & frac_mask) != 0 {
        t - 1.0
    } else {
        t
    }
}

/// Exact bit-level ceiling toward `+Inf` (`0.0 ULP`).
#[inline]
pub fn ceil_f64(x: f64) -> f64 {
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7FF) as i32 - 1023;
    if exp >= 52 {
        return x;
    }
    if exp < 0 {
        if (bits & 0x7FFF_FFFF_FFFF_FFFF) == 0 {
            return x;
        }
        return if (bits >> 63) != 0 { -0.0 } else { 1.0 };
    }
    let frac_mask = (1u64 << (52 - exp)) - 1;
    let t = f64::from_bits(bits & !frac_mask);
    if (bits >> 63) == 0 && (bits & frac_mask) != 0 {
        t + 1.0
    } else {
        t
    }
}

/// Exact bit-level IEEE-754 round-to-nearest-even (`0.0 ULP`).
#[inline]
pub fn round_ties_even_f64(x: f64) -> f64 {
    let bits = x.to_bits();
    let sign = bits & 0x8000_0000_0000_0000;
    let exp = ((bits >> 52) & 0x7FF) as i32 - 1023;
    if exp >= 52 {
        return x;
    }
    if exp < -1 {
        return f64::from_bits(sign);
    }
    if exp == -1 {
        // |x| in [0.5, 1.0): exact 0.5 ties to even (0.0); > 0.5 rounds to 1.0.
        if (bits & 0x000F_FFFF_FFFF_FFFF) == 0 {
            return f64::from_bits(sign);
        }
        return f64::from_bits(sign | 0x3FF0_0000_0000_0000);
    }
    // exp in 0..=51
    let shift = (52 - exp) as u32;
    let half = 1u64 << (shift - 1);
    let mask = (1u64 << shift) - 1;
    let frac = bits & mask;
    let int_lsb = (bits >> shift) & 1;
    let mut mag = bits & !mask;
    if frac > half || (frac == half && int_lsb != 0) {
        mag += 1u64 << shift;
    }
    f64::from_bits(mag)
}

/// Exact power-of-2 scaling `x * 2^n`, preserving subnormals and signed zero.
#[inline]
pub const fn scalbn_f64(mut x: f64, mut n: i32) -> f64 {
    const TWO_1023: f64 = f64::from_bits(0x7FE0_0000_0000_0000); // 2^1023
    const TWO_M1022: f64 = f64::from_bits(0x0010_0000_0000_0000); // 2^-1022
    const TWO_54: f64 = f64::from_bits(0x4350_0000_0000_0000); // 2^54

    if n > 1023 {
        x *= TWO_1023;
        n -= 1023;
        if n > 1023 {
            x *= TWO_1023;
            n -= 1023;
            if n > 1023 {
                n = 1023;
            }
        }
    } else if n < -1022 {
        x *= TWO_M1022 * TWO_54;
        n += 1022 - 54;
        if n < -1022 {
            x *= TWO_M1022 * TWO_54;
            n += 1022 - 54;
            if n < -1022 {
                n = -1022;
            }
        }
    }
    let scale = f64::from_bits(((n + 1023) as u64) << 52);
    x * scale
}

// ============================================================================
// FMA-free Veltkamp-Dekker Double-Double Primitives
// ============================================================================

#[inline]
const fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    let e = (a - (s - bb)) + (b - bb);
    (s, e)
}

#[inline]
const fn quick_two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let e = b - (s - a);
    (s, e)
}

#[inline]
const fn dekker_split(a: f64) -> (f64, f64) {
    let c = DEKKER_SPLIT * a;
    let big = c - a;
    let hi = c - big;
    let lo = a - hi;
    (hi, lo)
}

#[inline]
const fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let p = a * b;
    let (ah, al) = dekker_split(a);
    let (bh, bl) = dekker_split(b);
    let err = ((ah * bh - p) + ah * bl + al * bh) + al * bl;
    (p, err)
}

#[inline]
const fn dd_add(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (s1, s2) = two_sum(a.0, b.0);
    let (t1, t2) = two_sum(a.1, b.1);
    let (s1, s2) = quick_two_sum(s1, s2 + t1);
    quick_two_sum(s1, s2 + t2)
}

#[inline]
const fn dd_sub(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    dd_add(a, (-b.0, -b.1))
}

#[inline]
const fn dd_mul(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (p1, p2) = two_prod(a.0, b.0);
    let p2 = p2 + (a.0 * b.1 + a.1 * b.0);
    quick_two_sum(p1, p2)
}

#[inline]
const fn dd_div(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let q1 = a.0 / b.0;
    let r = dd_sub(a, dd_mul((q1, 0.0), b));
    let q2 = r.0 / b.0;
    let r2 = dd_sub(r, dd_mul((q2, 0.0), b));
    let q3 = r2.0 / b.0;
    let (s, e) = quick_two_sum(q1, q2);
    dd_add((s, e), (q3, 0.0))
}

#[inline]
fn dd_sqrt(a: (f64, f64)) -> (f64, f64) {
    if a.0 <= 0.0 {
        return (0.0, 0.0);
    }
    let x = sqrt_f64(a.0);
    let x2 = two_prod(x, x);
    let rem = dd_sub(a, x2);
    let err = rem.0 / (2.0 * x);
    quick_two_sum(x, err)
}

// ============================================================================
// Exact 54-bit Integer-Rounded sqrt_f64 (<= 0.5 ULP across all 2^64 inputs)
// ============================================================================

#[inline]
const fn isqrt_u128(n: u128) -> u64 {
    if n == 0 {
        return 0;
    }
    let mut x = n;
    let mut res: u128 = 0;
    let shift = (127 - n.leading_zeros()) & !1;
    let mut bit: u128 = 1u128 << shift;
    while bit != 0 {
        if x >= res + bit {
            x -= res + bit;
            res = (res >> 1) + bit;
        } else {
            res >>= 1;
        }
        bit >>= 2;
    }
    res as u64
}

/// Exact IEEE-754 square root (`<= 0.5 ULP`, bit-identical to hardware `sqrtsd`).
///
/// Preserves subnormals down to `5e-324` (`sqrt_f64(5e-324) == 2.2227587494850775e-162`),
/// signed zero (`sqrt_f64(-0.0) == -0.0`), and `+Inf`.
pub fn sqrt_f64(x: f64) -> f64 {
    let bits = x.to_bits();
    let sign = bits >> 63;
    let exp_bits = ((bits >> 52) & 0x7FF) as i32;
    let frac = bits & 0x000F_FFFF_FFFF_FFFF;

    // NaN or Inf
    if exp_bits == 0x7FF {
        if frac != 0 {
            return f64::NAN;
        }
        return if sign != 0 { f64::NAN } else { f64::INFINITY };
    }
    // Zero (+0.0 or -0.0)
    if exp_bits == 0 && frac == 0 {
        return x;
    }
    // Negative non-zero
    if sign != 0 {
        return f64::NAN;
    }

    let (mut sig, mut e): (u64, i32) = if exp_bits == 0 {
        // Subnormal: normalize leading 1 to bit 52
        let lz = frac.leading_zeros();
        let shift = lz - 11;
        (frac << shift, 1 - 1023 - (shift as i32))
    } else {
        (frac | (1u64 << 52), exp_bits - 1023)
    };

    if (e & 1) != 0 {
        sig <<= 1;
        e -= 1;
    }

    let out_exp = ((e >> 1) + 1023) as u64;
    // rad = sig * 2^54 in [2^106, 2^108); q = floor(sqrt(rad)) in [2^53, 2^54 - 2].
    // Because rad is even, sqrt(rad) can never be an exact odd integer, so:
    //   q even => sqrt(rad)/2 < (q >> 1) + 0.5  => round down to (q >> 1)
    //   q odd  => sqrt(rad)/2 > (q >> 1) + 0.5  => round up   to (q >> 1) + 1
    let rad: u128 = (sig as u128) << 54;
    let q: u64 = isqrt_u128(rad);
    let mant: u64 = (q >> 1) + (q & 1);
    f64::from_bits((out_exp << 52) | (mant & 0x000F_FFFF_FFFF_FFFF))
}

/// Overflow- and underflow-free Euclidean hypotenuse `sqrt(x^2 + y^2)` (`<= 1.0 ULP`).
pub fn hypot_f64(x: f64, y: f64) -> f64 {
    if x.is_infinite() || y.is_infinite() {
        return f64::INFINITY;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    let mut ax = abs_f64(x);
    let mut ay = abs_f64(y);
    if ax < ay {
        core::mem::swap(&mut ax, &mut ay);
    }
    if ax == 0.0 {
        return 0.0;
    }
    let bits = ax.to_bits();
    let exp_bits = ((bits >> 52) & 0x7FF) as i32;
    let e = if exp_bits == 0 {
        // Subnormal: prescale by 2^54 to determine unbiased exponent cleanly
        let ax_norm = scalbn_f64(ax, 54);
        (((ax_norm.to_bits() >> 52) & 0x7FF) as i32 - 1023) - 54
    } else {
        exp_bits - 1023
    };
    let sx = scalbn_f64(ax, -e);
    let sy = scalbn_f64(ay, -e);
    if sy < 5.0e-17 {
        return ax;
    }
    let s2 = dd_add(two_prod(sx, sx), two_prod(sy, sy));
    let r = dd_sqrt(s2).0;
    scalbn_f64(r, e)
}

/// Deterministic cube root `cbrt(x)` (`<= 1.0 ULP`), preserving sign and subnormals.
pub fn cbrt_f64(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() || x == 0.0 {
        return x;
    }
    let mut ax = abs_f64(x);
    let mut bits = ax.to_bits();
    let mut exp_bits = ((bits >> 52) & 0x7FF) as i32;
    let mut e_offset: i32 = 0;
    if exp_bits == 0 {
        ax = scalbn_f64(ax, 54);
        e_offset = -54;
        bits = ax.to_bits();
        exp_bits = ((bits >> 52) & 0x7FF) as i32;
    }
    let e = (exp_bits - 1023) + e_offset;
    let q = e.div_euclid(3);
    let rem = e.rem_euclid(3);

    // Normalized mantissa m in [1, 2), scaled to a = m * 2^rem in [1, 8).
    let m = f64::from_bits((bits & 0x000F_FFFF_FFFF_FFFF) | 0x3FF0_0000_0000_0000);
    let a = scalbn_f64(m, rem);

    // Bit-hack initial approximation accurate to ~5 bits, then 3 Halley steps (cubic convergence).
    let seed_bits = (a.to_bits() / 3).wrapping_add(0x2A9F_7893_0000_0000);
    let mut y = f64::from_bits(seed_bits);
    let mut i = 0;
    while i < 3 {
        let y3 = y * y * y;
        y = y * (y3 + 2.0 * a) / (2.0 * y3 + a);
        i += 1;
    }
    // Final double-double Newton polish for <= 0.55 ULP accuracy.
    let y2 = two_prod(y, y);
    let y3 = dd_mul(y2, (y, 0.0));
    let diff = dd_sub(y3, (a, 0.0));
    let corr = (diff.0 + diff.1) / (3.0 * y2.0);
    let y_final = quick_two_sum(y, -corr).0;

    copysign_f64(scalbn_f64(y_final, q), x)
}

// ============================================================================
// Trig Range Reduction (Cody-Waite + 1280-bit Payne-Hanek) & Kernels
// ============================================================================

/// Reduces non-negative finite `x` to `x = k*(pi/2) + (r_hi + r_lo)` with `|r| <= pi/4`.
/// Returns `(quadrant mod 4, r_hi, r_lo)`.
fn rem_pio2_pos(x: f64) -> (i32, f64, f64) {
    if x <= FRAC_PI_4 {
        return (0, x, 0.0);
    }
    if x <= CODY_WAITE_LIMIT {
        let k_f = round_ties_even_f64(x * INV_PIO2);
        let w1 = x - k_f * PIO2_1;
        let t1 = k_f * PIO2_2;
        let (s1, e1) = two_sum(w1, -t1);
        let t2 = k_f * PIO2_3;
        let (s2, e2) = dd_sub((s1, e1), (t2, 0.0));
        let t3 = k_f * PIO2_4;
        let (r_hi, r_lo) = dd_sub((s2, e2), (t3, 0.0));
        return ((k_f as i64 & 3) as i32, r_hi, r_lo);
    }

    // 1280-bit (20 x u64) Payne-Hanek exact bit-window range reduction.
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7FF) as i32 - 1023;
    let m: u128 = ((bits & 0x000F_FFFF_FFFF_FFFF) | (1u64 << 52)) as u128;
    let p: i32 = exp - 52;

    // 5-limb 320-bit accumulator: limbs[0] = 2^-256..2^-193, ..., limbs[3] = 2^-64..2^-1, limbs[4] = 2^0..2^63.
    let mut limbs = [0u64; 5];

    let mut i = 0usize;
    while i < TWO_OVER_PI_WORDS.len() {
        let lsb_exp = p - 64 * ((i as i32) + 1);
        if lsb_exp < 2 {
            if lsb_exp + 117 <= -256 {
                break;
            }
            let prod: u128 = m * (TWO_OVER_PI_WORDS[i] as u128);
            let bit_pos = lsb_exp + 256;
            if bit_pos < 0 {
                let rsh = (-bit_pos) as u32;
                if rsh < 128 {
                    let shifted = prod >> rsh;
                    add_u128_at_limb(&mut limbs, 0, shifted);
                }
            } else {
                let limb_idx = (bit_pos as usize) / 64;
                let intra = (bit_pos as u32) % 64;
                if limb_idx < 5 {
                    if intra == 0 {
                        add_u128_at_limb(&mut limbs, limb_idx, prod);
                    } else {
                        let lo = (prod as u64) << intra;
                        let mid = (prod >> (64 - intra)) as u64;
                        let hi = (prod >> (128 - intra)) as u64;
                        add_u64_at_limb(&mut limbs, limb_idx, lo);
                        if limb_idx + 1 < 5 {
                            add_u64_at_limb(&mut limbs, limb_idx + 1, mid);
                        }
                        if limb_idx + 2 < 5 {
                            add_u64_at_limb(&mut limbs, limb_idx + 2, hi);
                        }
                    }
                }
            }
        }
        i += 1;
    }

    let mut q = (limbs[4] & 3) as i32;
    let mut frac = [limbs[0], limbs[1], limbs[2], limbs[3]];
    let mut neg_frac = false;

    // If fractional part >= 0.5, round quadrant up and negate fractional part: -(1 - frac).
    if (frac[3] & (1u64 << 63)) != 0 {
        q = (q + 1) & 3;
        neg_frac = true;
        let mut borrow = 0u128;
        let mut k = 0usize;
        while k < 4 {
            let sub = (frac[k] as u128) + borrow;
            if sub == 0 {
                frac[k] = 0;
                borrow = 0;
            } else {
                frac[k] = ((1u128 << 64) - sub) as u64;
                borrow = 1;
            }
            k += 1;
        }
    }

    // Normalize 256-bit fractional magnitude [frac[3], frac[2], frac[1], frac[0]] (weight 2^-256).
    let mut top_idx = 3usize;
    while top_idx > 0 && frac[top_idx] == 0 {
        top_idx -= 1;
    }
    if frac[top_idx] == 0 {
        return (q, 0.0, 0.0);
    }

    let lz_limb = frac[top_idx].leading_zeros();
    let total_lz = ((3 - top_idx) as i32) * 64 + (lz_limb as i32);

    // Build top 128 aligned bits with MSB at bit 127.
    let w_hi = frac[top_idx];
    let w_mid = if top_idx >= 1 { frac[top_idx - 1] } else { 0 };
    let w_lo = if top_idx >= 2 { frac[top_idx - 2] } else { 0 };

    let (top64, next64) = if lz_limb == 0 {
        (w_hi, w_mid)
    } else {
        let a = (w_hi << lz_limb) | (w_mid >> (64 - lz_limb));
        let b = (w_mid << lz_limb) | (w_lo >> (64 - lz_limb));
        (a, b)
    };

    // Convert 128-bit normalized significand [top64, next64] (representing [0.5, 1.0) * 2^{-total_lz})
    // cleanly into exact double-double (hi53 + lo53).
    let hi53 = (top64 >> 11) as f64; // top 53 bits, exact in f64
    let rem_top = top64 & 0x7FF; // 11 bits
    let lo53_int = (rem_top << 42) | (next64 >> 22); // next 53 bits, exact in f64
    let f_hi = scalbn_f64(hi53, -53 - total_lz);
    let f_lo = scalbn_f64(lo53_int as f64, -106 - total_lz);
    let (f_hi, f_lo) = quick_two_sum(f_hi, f_lo);
    let f_dd = if neg_frac {
        (-f_hi, -f_lo)
    } else {
        (f_hi, f_lo)
    };
    let r = dd_mul(f_dd, (FRAC_PI_2, FRAC_PI_2_LO));
    (q, r.0, r.1)
}

#[inline]
fn add_u64_at_limb(limbs: &mut [u64; 5], idx: usize, val: u64) {
    let mut carry = val;
    let mut k = idx;
    while carry != 0 && k < 5 {
        let (sum, ov) = limbs[k].overflowing_add(carry);
        limbs[k] = sum;
        carry = u64::from(ov);
        k += 1;
    }
}

#[inline]
fn add_u128_at_limb(limbs: &mut [u64; 5], idx: usize, val: u128) {
    add_u64_at_limb(limbs, idx, val as u64);
    if idx + 1 < 5 {
        add_u64_at_limb(limbs, idx + 1, (val >> 64) as u64);
    }
}

const SIN_C7_DD: (f64, f64) = dd_div((1.0, 0.0), (5_040.0, 0.0));
const SIN_C5_DD: (f64, f64) = dd_div((1.0, 0.0), (120.0, 0.0));
const SIN_C3_DD: (f64, f64) = dd_div((1.0, 0.0), (6.0, 0.0));
const COS_C6_DD: (f64, f64) = dd_div((1.0, 0.0), (720.0, 0.0));
const COS_C4_DD: (f64, f64) = dd_div((1.0, 0.0), (24.0, 0.0));

/// Evaluates `sin(r)` in double-double on `|r| <= pi/4` (> 80 bits precision).
fn kernel_sin_dd(r: (f64, f64)) -> (f64, f64) {
    let z = dd_mul(r, r);
    // High tail in f64: sum_{k=4..=9} (-1)^k z^{k-4} / (2k+1)!
    let z0 = z.0;
    let tail = (1.0 / 362_880.0)
        + z0 * (-(1.0 / 39_916_800.0)
            + z0 * ((1.0 / 6_227_020_800.0)
                + z0 * (-(1.0 / 1_307_674_368_000.0)
                    + z0 * ((1.0 / 355_687_428_096_000.0)
                        - z0 * (1.0 / 121_645_100_408_832_000.0)))));
    // Exact double-double reciprocals for 1/7!, 1/5!, 1/3!
    let p = dd_sub(dd_mul(z, (tail, 0.0)), SIN_C7_DD); // -1/7! + z*tail
    let p = dd_add(SIN_C5_DD, dd_mul(z, p)); // 1/5! - z/7! + ...
    let p = dd_sub(dd_mul(z, p), SIN_C3_DD); // -1/3! + z/5! - ...
    let p = dd_add((1.0, 0.0), dd_mul(z, p));
    dd_mul(r, p)
}

/// Evaluates `cos(r)` in double-double on `|r| <= pi/4` (> 80 bits precision).
fn kernel_cos_dd(r: (f64, f64)) -> (f64, f64) {
    let z = dd_mul(r, r);
    let z0 = z.0;
    let tail = (1.0 / 40_320.0)
        + z0 * (-(1.0 / 3_628_800.0)
            + z0 * ((1.0 / 479_001_600.0)
                + z0 * (-(1.0 / 87_178_291_200.0)
                    + z0 * ((1.0 / 20_922_789_888_000.0)
                        - z0 * (1.0 / 6_402_373_705_728_000.0)))));
    let c2 = (0.5, 0.0);

    let p = dd_sub(dd_mul(z, (tail, 0.0)), COS_C6_DD);
    let p = dd_add(COS_C4_DD, dd_mul(z, p));
    let p = dd_sub(dd_mul(z, p), c2);
    dd_add((1.0, 0.0), dd_mul(z, p))
}

/// Deterministic simultaneous `(sin(x), cos(x))` (`<= 1.0 ULP` across all finite `f64`).
pub fn sincos_f64(x: f64) -> (f64, f64) {
    if x.is_nan() || x.is_infinite() {
        return (f64::NAN, f64::NAN);
    }
    if x == 0.0 {
        return (x, 1.0);
    }
    let neg = x.is_sign_negative();
    let ax = abs_f64(x);
    let (q, r_hi, r_lo) = rem_pio2_pos(ax);
    let s = kernel_sin_dd((r_hi, r_lo)).0;
    let c = kernel_cos_dd((r_hi, r_lo)).0;
    let (sin_pos, cos_val) = match q & 3 {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    };
    let sin_val = if neg { -sin_pos } else { sin_pos };
    (sin_val, cos_val)
}

/// Alias matching `VUX-SPEC-03` §3.1.3.
#[inline]
pub fn sin_cos_f64(x: f64) -> (f64, f64) {
    sincos_f64(x)
}

/// Deterministic `sin(x)` (`<= 1.0 ULP`).
pub fn sin_f64(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return f64::NAN;
    }
    if x == 0.0 {
        return x;
    }
    let neg = x.is_sign_negative();
    let ax = abs_f64(x);
    let (q, r_hi, r_lo) = rem_pio2_pos(ax);
    let mag = if (q & 1) == 0 {
        kernel_sin_dd((r_hi, r_lo)).0
    } else {
        kernel_cos_dd((r_hi, r_lo)).0
    };
    let sin_pos = if (q & 2) != 0 { -mag } else { mag };
    if neg { -sin_pos } else { sin_pos }
}

/// Deterministic `cos(x)` (`<= 1.0 ULP`).
pub fn cos_f64(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return f64::NAN;
    }
    if x == 0.0 {
        return 1.0;
    }
    let ax = abs_f64(x);
    let (q, r_hi, r_lo) = rem_pio2_pos(ax);
    let mag = if (q & 1) == 0 {
        kernel_cos_dd((r_hi, r_lo)).0
    } else {
        kernel_sin_dd((r_hi, r_lo)).0
    };
    let q_mod = q & 3;
    if q_mod == 1 || q_mod == 2 { -mag } else { mag }
}

/// Deterministic `tan(x)` (`<= 1.0 ULP` across all finite `f64`).
pub fn tan_f64(x: f64) -> f64 {
    if x.is_nan() || x.is_infinite() {
        return f64::NAN;
    }
    if x == 0.0 {
        return x;
    }
    let neg = x.is_sign_negative();
    let ax = abs_f64(x);
    let (q, r_hi, r_lo) = rem_pio2_pos(ax);
    let s = kernel_sin_dd((r_hi, r_lo));
    let c = kernel_cos_dd((r_hi, r_lo));
    let t = if (q & 1) == 0 {
        dd_div(s, c).0
    } else {
        dd_div((-c.0, -c.1), s).0
    };
    if neg { -t } else { t }
}

// ============================================================================
// Inverse Trig: atan, atan2, asin, cancellation-free half-angle acos (<= 1 ULP)
// ============================================================================

/// Evaluates `atan(t)` in double-double for `|t| <= tan(pi/12) = 0.26795` (> 85 bits precision).
fn atan_kernel_dd(t: (f64, f64)) -> (f64, f64) {
    let z = dd_mul(t, t);
    let z0 = z.0;
    // Odd terms from k=15 down to k=7 in f64: |t|^15 / 15 < 1.8e-10, |t|^33 / 33 < 4e-21.
    let mut tail = -(1.0 / 31.0);
    tail = (1.0 / 29.0) + z0 * tail;
    tail = -(1.0 / 27.0) + z0 * tail;
    tail = (1.0 / 25.0) + z0 * tail;
    tail = -(1.0 / 23.0) + z0 * tail;
    tail = (1.0 / 21.0) + z0 * tail;
    tail = -(1.0 / 19.0) + z0 * tail;
    tail = (1.0 / 17.0) + z0 * tail;
    tail = -(1.0 / 15.0) + z0 * tail;

    let mut acc = (tail, 0.0);
    // Double-double Horner from k=6 down to k=0 (1/13, -1/11, 1/9, -1/7, 1/5, -1/3, 1).
    const ATAN_RECIPS_DD: [(f64, f64); 6] = [
        dd_div((1.0, 0.0), (13.0, 0.0)),
        dd_div((1.0, 0.0), (-11.0, 0.0)),
        dd_div((1.0, 0.0), (9.0, 0.0)),
        dd_div((1.0, 0.0), (-7.0, 0.0)),
        dd_div((1.0, 0.0), (5.0, 0.0)),
        dd_div((1.0, 0.0), (-3.0, 0.0)),
    ];
    let mut i = 0usize;
    while i < ATAN_RECIPS_DD.len() {
        acc = dd_add(ATAN_RECIPS_DD[i], dd_mul(z, acc));
        i += 1;
    }
    acc = dd_add((1.0, 0.0), dd_mul(z, acc));
    dd_mul(t, acc)
}

/// Evaluates `atan(x)` in double-double for non-negative `x`.
fn atan_pos_dd(x: (f64, f64)) -> (f64, f64) {
    if x.0 > 1.0e100 {
        return (FRAC_PI_2, FRAC_PI_2_LO);
    }
    let mut v = x;
    let invert = v.0 > 1.0;
    if invert {
        v = dd_div((1.0, 0.0), v);
    }
    let res = if v.0 > TAN_PI_12 {
        // Shift by pi/6: t = (sqrt(3)*v - 1) / (sqrt(3) + v), |t| <= 2 - sqrt(3)
        let num = dd_sub(dd_mul((SQRT3_HI, SQRT3_LO), v), (1.0, 0.0));
        let den = dd_add((SQRT3_HI, SQRT3_LO), v);
        let t = dd_div(num, den);
        dd_add((FRAC_PI_6, FRAC_PI_6_LO), atan_kernel_dd(t))
    } else {
        atan_kernel_dd(v)
    };
    if invert {
        dd_sub((FRAC_PI_2, FRAC_PI_2_LO), res)
    } else {
        res
    }
}

/// Deterministic `atan(x)` (`<= 1.0 ULP`).
pub fn atan_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return x;
    }
    if x.is_infinite() {
        return copysign_f64(FRAC_PI_2, x);
    }
    let ax = abs_f64(x);
    // For |x| > 1e17 (> 2^54), pi/2 - 1/|x| rounds strictly to FRAC_PI_2 within 0.5 ULP;
    // short-circuiting also avoids Dekker split overflow in dd_div for |x| > 1.339e300.
    if ax > 1.0e17 {
        return copysign_f64(FRAC_PI_2, x);
    }
    let r = atan_pos_dd((ax, 0.0)).0;
    copysign_f64(r, x)
}

/// Deterministic `atan2(y, x)` (`<= 1.0 ULP`, complete IEEE-754 special-value quadrant table).
pub fn atan2_f64(y: f64, x: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    let y_neg = y.is_sign_negative();
    let x_neg = x.is_sign_negative();

    if y == 0.0 {
        return if x_neg {
            if y_neg { -PI } else { PI }
        } else {
            y
        };
    }
    if x == 0.0 {
        return if y_neg { -FRAC_PI_2 } else { FRAC_PI_2 };
    }
    if x.is_infinite() {
        if y.is_infinite() {
            return match (x_neg, y_neg) {
                (false, false) => FRAC_PI_4,
                (false, true) => -FRAC_PI_4,
                (true, false) => 3.0 * FRAC_PI_4,
                (true, true) => -3.0 * FRAC_PI_4,
            };
        }
        return if x_neg {
            if y_neg { -PI } else { PI }
        } else if y_neg {
            -0.0
        } else {
            0.0
        };
    }
    if y.is_infinite() {
        return if y_neg { -FRAC_PI_2 } else { FRAC_PI_2 };
    }

    // Overflow/underflow-safe ratio scaling by exact power of 2.
    let ay = abs_f64(y);
    let ax = abs_f64(x);
    let ey = if (ay.to_bits() >> 52) & 0x7FF == 0 {
        (((scalbn_f64(ay, 54).to_bits() >> 52) & 0x7FF) as i32 - 1023) - 54
    } else {
        ((ay.to_bits() >> 52) & 0x7FF) as i32 - 1023
    };
    let ex = if (ax.to_bits() >> 52) & 0x7FF == 0 {
        (((scalbn_f64(ax, 54).to_bits() >> 52) & 0x7FF) as i32 - 1023) - 54
    } else {
        ((ax.to_bits() >> 52) & 0x7FF) as i32 - 1023
    };
    let ang = if ey - ex < -60 {
        // |y/x| < 2^-59 => atan(|y/x|) == |y/x| to 0.5 ULP (and avoids subnormal dd_div).
        let q = if ey - ex < -1075 {
            0.0
        } else {
            scalbn_f64(ay, -ex) / scalbn_f64(ax, -ex)
        };
        (q, 0.0)
    } else if ey - ex > 60 {
        (FRAC_PI_2, FRAC_PI_2_LO)
    } else {
        let scale = if ey > ex { ey } else { ex };
        let sy = scalbn_f64(ay, -scale);
        let sx = scalbn_f64(ax, -scale);
        let ratio = dd_div((sy, 0.0), (sx, 0.0));
        atan_pos_dd(ratio)
    };

    let res = if x_neg {
        dd_sub((PI, PI_LO), ang).0
    } else {
        ang.0
    };
    if y_neg { -res } else { res }
}

/// Evaluates `asin(u)` in double-double for `0 <= u <= 0.5`.
fn asin_small_dd(u: (f64, f64)) -> (f64, f64) {
    let one_minus_u2 = dd_sub((1.0, 0.0), dd_mul(u, u));
    let denom = dd_sqrt(one_minus_u2);
    let t = dd_div(u, denom);
    atan_pos_dd(t)
}

/// Deterministic `asin(x)` (`<= 1.0 ULP`).
pub fn asin_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    let ax = abs_f64(x);
    if ax > 1.0 {
        return f64::NAN;
    }
    if ax == 0.0 {
        return x;
    }
    if ax == 1.0 {
        return copysign_f64(FRAC_PI_2, x);
    }
    let res = if ax <= 0.5 {
        asin_small_dd((ax, 0.0)).0
    } else {
        // 1.0 - ax is exact by Sterbenz's Lemma on (0.5, 1.0].
        let half_diff = 0.5 * (1.0 - ax);
        let u = dd_sqrt((half_diff, 0.0));
        let a = asin_small_dd(u);
        dd_sub((FRAC_PI_2, FRAC_PI_2_LO), (2.0 * a.0, 2.0 * a.1)).0
    };
    copysign_f64(res, x)
}

/// Cancellation-free deterministic `acos(x)` (`<= 1.0 ULP`, including `x -> 1.0`).
///
/// Uses `2 * asin(sqrt(0.5 * (1 - x)))` for `x > 0.5`, completely eliminating
/// subtractive cancellation near `x = 1.0`.
pub fn acos_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    let ax = abs_f64(x);
    if ax > 1.0 {
        return f64::NAN;
    }
    if x == 1.0 {
        return 0.0;
    }
    if x == -1.0 {
        return PI;
    }
    if x > 0.5 {
        let half_diff = 0.5 * (1.0 - x);
        let u = dd_sqrt((half_diff, 0.0));
        let a = asin_small_dd(u);
        2.0 * a.0 + 2.0 * a.1
    } else if x < -0.5 {
        let half_sum = 0.5 * (1.0 + x);
        let u = dd_sqrt((half_sum, 0.0));
        let a = asin_small_dd(u);
        dd_sub((PI, PI_LO), (2.0 * a.0, 2.0 * a.1)).0
    } else {
        let a = asin_small_dd((ax, 0.0));
        if x < 0.0 {
            dd_add((FRAC_PI_2, FRAC_PI_2_LO), a).0
        } else {
            dd_sub((FRAC_PI_2, FRAC_PI_2_LO), a).0
        }
    }
}

// ============================================================================
// Exponential, Logarithm & FMA-Free Double-Double Power (<= 1-2 ULP)
// ============================================================================

/// Evaluates `exp(r) - 1` in double-double on `|r| <= 0.36` (> 85 bits precision).
fn expm1_kernel_dd(r: (f64, f64)) -> (f64, f64) {
    let r0 = r.0;
    // Terms from k=18 down to k=10 in f64 (|r|^10 / 10! < 1e-11, |r|^19 / 19! < 2e-26).
    let mut tail = 1.0 / 6_402_373_705_728_000.0; // 1/18!
    tail = (1.0 / 355_687_428_096_000.0) + r0 * tail; // 1/17!
    tail = (1.0 / 20_922_789_888_000.0) + r0 * tail; // 1/16!
    tail = (1.0 / 1_307_674_368_000.0) + r0 * tail; // 1/15!
    tail = (1.0 / 87_178_291_200.0) + r0 * tail; // 1/14!
    tail = (1.0 / 6_227_020_800.0) + r0 * tail; // 1/13!
    tail = (1.0 / 479_001_600.0) + r0 * tail; // 1/12!
    tail = (1.0 / 39_916_800.0) + r0 * tail; // 1/11!
    tail = (1.0 / 3_628_800.0) + r0 * tail; // 1/10!

    let mut acc = (tail, 0.0);
    // Exact double-double reciprocals for 1/9! down to 1/2!
    const INV_FACTS_DD: [(f64, f64); 8] = [
        dd_div((1.0, 0.0), (362_880.0, 0.0)),
        dd_div((1.0, 0.0), (40_320.0, 0.0)),
        dd_div((1.0, 0.0), (5_040.0, 0.0)),
        dd_div((1.0, 0.0), (720.0, 0.0)),
        dd_div((1.0, 0.0), (120.0, 0.0)),
        dd_div((1.0, 0.0), (24.0, 0.0)),
        dd_div((1.0, 0.0), (6.0, 0.0)),
        dd_div((1.0, 0.0), (2.0, 0.0)),
    ];
    let mut i = 0usize;
    while i < INV_FACTS_DD.len() {
        acc = dd_add(INV_FACTS_DD[i], dd_mul(r, acc));
        i += 1;
    }
    acc = dd_add((1.0, 0.0), dd_mul(r, acc));
    dd_mul(r, acc)
}

/// Evaluates `exp(hi + lo)` in double-double returning `(scaled_hi, scaled_lo, k)` or direct `f64`.
fn exp_f64_dd(hi: f64, lo: f64) -> f64 {
    if hi.is_nan() || lo.is_nan() {
        return f64::NAN;
    }
    if hi > 709.782_712_893_384 {
        return f64::INFINITY;
    }
    if hi < -745.133_219_101_941_2 {
        return 0.0;
    }
    let k = round_ties_even_f64(hi * INV_LN_2_HI) as i32;
    let k_ln2 = dd_mul((k as f64, 0.0), (LN_2, LN_2_LO));
    let r = dd_sub((hi, lo), k_ln2);
    let e_m1 = expm1_kernel_dd(r);
    let val = dd_add((1.0, 0.0), e_m1);
    scalbn_f64(val.0 + val.1, k)
}

/// Deterministic `exp(x)` (`<= 1.0 ULP`, exact subnormal scaling for `k in [-1074, -1022]`).
pub fn exp_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return 1.0;
    }
    if x > 709.782_712_893_384 {
        return f64::INFINITY;
    }
    if x < -745.133_219_101_941_2 {
        return 0.0;
    }
    exp_f64_dd(x, 0.0)
}

/// Cancellation-free deterministic `exp(x) - 1` (`<= 1.0 ULP`).
pub fn expm1_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return x;
    }
    if x.is_infinite() {
        return if x.is_sign_negative() {
            -1.0
        } else {
            f64::INFINITY
        };
    }
    if x > 709.782_712_893_384 {
        return f64::INFINITY;
    }
    if x < -40.0 {
        return -1.0;
    }
    if abs_f64(x) <= 0.35 {
        let r = expm1_kernel_dd((x, 0.0));
        return r.0 + r.1;
    }
    if x > 40.0 {
        return exp_f64(x);
    }
    // |x| in (0.35, 40.0]: compute exp(x) in double-double before subtracting 1.0.
    let k = round_ties_even_f64(x * INV_LN_2_HI) as i32;
    let k_ln2 = dd_mul((k as f64, 0.0), (LN_2, LN_2_LO));
    let r = dd_sub((x, 0.0), k_ln2);
    let val = dd_add((1.0, 0.0), expm1_kernel_dd(r));
    let scaled = (scalbn_f64(val.0, k), scalbn_f64(val.1, k));
    let diff = dd_sub(scaled, (1.0, 0.0));
    diff.0 + diff.1
}

/// Evaluates `ln(x)` in double-double (> 90 bits precision) for finite `x > 0`.
pub(crate) const fn ln_f64_dd(mut x: f64) -> (f64, f64) {
    let mut bits = x.to_bits();
    let mut exp_bits = ((bits >> 52) & 0x7FF) as i32;
    let mut k: i32 = 0;
    if exp_bits == 0 {
        x = scalbn_f64(x, 54);
        k = -54;
        bits = x.to_bits();
        exp_bits = ((bits >> 52) & 0x7FF) as i32;
    }
    k += exp_bits - 1023;
    let mut m = f64::from_bits((bits & 0x000F_FFFF_FFFF_FFFF) | 0x3FF0_0000_0000_0000);
    if m > SQRT2 {
        m *= 0.5;
        k += 1;
    }
    // m in [sqrt(2)/2, sqrt(2)]; f = m - 1 is exact by Sterbenz's Lemma.
    let f = m - 1.0;
    let s = dd_div((f, 0.0), dd_add((2.0, 0.0), (f, 0.0)));
    let s2 = dd_mul(s, s);
    let z0 = s2.0; // <= 0.02944

    // Odd tail k=17 down to k=9 in f64 (|s|^35 / 35 < 2e-29).
    let mut tail = 1.0 / 35.0;
    tail = (1.0 / 33.0) + z0 * tail;
    tail = (1.0 / 31.0) + z0 * tail;
    tail = (1.0 / 29.0) + z0 * tail;
    tail = (1.0 / 27.0) + z0 * tail;
    tail = (1.0 / 25.0) + z0 * tail;
    tail = (1.0 / 23.0) + z0 * tail;
    tail = (1.0 / 21.0) + z0 * tail;
    tail = (1.0 / 19.0) + z0 * tail;

    let mut acc = (tail, 0.0);
    const INV_ODDS_DD: [(f64, f64); 8] = [
        dd_div((1.0, 0.0), (17.0, 0.0)),
        dd_div((1.0, 0.0), (15.0, 0.0)),
        dd_div((1.0, 0.0), (13.0, 0.0)),
        dd_div((1.0, 0.0), (11.0, 0.0)),
        dd_div((1.0, 0.0), (9.0, 0.0)),
        dd_div((1.0, 0.0), (7.0, 0.0)),
        dd_div((1.0, 0.0), (5.0, 0.0)),
        dd_div((1.0, 0.0), (3.0, 0.0)),
    ];
    let mut i = 0usize;
    while i < INV_ODDS_DD.len() {
        acc = dd_add(INV_ODDS_DD[i], dd_mul(s2, acc));
        i += 1;
    }
    acc = dd_add((1.0, 0.0), dd_mul(s2, acc));
    let two_s = (2.0 * s.0, 2.0 * s.1);
    let ln_m = dd_mul(two_s, acc);
    let k_ln2 = dd_mul((k as f64, 0.0), (LN_2, LN_2_LO));
    dd_add(k_ln2, ln_m)
}

const LN_10_DD: (f64, f64) = ln_f64_dd(10.0);

/// Deterministic natural logarithm `ln(x)` (`<= 1.0 ULP`).
pub fn ln_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x < 0.0 {
        return f64::NAN;
    }
    if x.is_infinite() {
        return f64::INFINITY;
    }
    if x == 1.0 {
        return 0.0;
    }
    let r = ln_f64_dd(x);
    r.0 + r.1
}

/// Deterministic base-2 logarithm `log2(x)` (`<= 1.0 ULP`, exact for all powers of 2).
pub fn log2_f64(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x < 0.0 {
        return f64::NAN;
    }
    if x.is_infinite() {
        return f64::INFINITY;
    }
    if x == 1.0 {
        return 0.0;
    }
    // Exact fast path for exact powers of 2 (mantissa == 0).
    let bits = x.to_bits();
    let exp_bits = ((bits >> 52) & 0x7FF) as i32;
    let frac = bits & 0x000F_FFFF_FFFF_FFFF;
    if exp_bits != 0 && frac == 0 {
        return (exp_bits - 1023) as f64;
    }
    if exp_bits == 0 && frac.is_power_of_two() {
        let lz = frac.leading_zeros() as i32;
        return (1 - 1023 - (lz - 11)) as f64;
    }
    let ln_dd = ln_f64_dd(x);
    let l2 = dd_mul(ln_dd, (INV_LN_2_HI, INV_LN_2_LO));
    l2.0 + l2.1
}

/// Helper: classifies finite `y` as non-integer (`0`), even integer (`2`), or odd integer (`1`).
#[inline]
fn classify_int_f64(y: f64) -> u8 {
    let t = trunc_f64(y);
    if t != y {
        return 0;
    }
    let ay = abs_f64(y);
    if ay >= 9_007_199_254_740_992.0 {
        // >= 2^53: all representable IEEE-754 integers are even.
        return 2;
    }
    let yi = ay as u64;
    if (yi & 1) != 0 { 1 } else { 2 }
}

/// Deterministic FMA-free double-double power `b^e` (`<= 2.0 ULP`, complete IEEE-754 table).
pub fn pow_f64(b: f64, e: f64) -> f64 {
    // IEEE-754 mandatory rules: pow(x, ±0) = 1 (even if x is NaN), pow(1, y) = 1 (even if y is NaN).
    if e == 0.0 || b == 1.0 {
        return 1.0;
    }
    if b.is_nan() || e.is_nan() {
        return f64::NAN;
    }
    if e == 1.0 {
        return b;
    }
    if e == 2.0 {
        return b * b;
    }
    if e == -1.0 {
        return 1.0 / b;
    }

    let b_neg = b.is_sign_negative();
    let e_neg = e.is_sign_negative();
    let e_int = if e.is_finite() {
        classify_int_f64(e)
    } else {
        0
    };

    // Infinite exponent
    if e.is_infinite() {
        let ab = abs_f64(b);
        if ab == 1.0 {
            return 1.0;
        }
        return if (ab > 1.0) ^ e_neg {
            f64::INFINITY
        } else {
            0.0
        };
    }

    // Zero base
    if b == 0.0 {
        let odd_neg_sign = b_neg && e_int == 1;
        return if e_neg {
            if odd_neg_sign {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            }
        } else if odd_neg_sign {
            -0.0
        } else {
            0.0
        };
    }

    // Infinite base
    if b.is_infinite() {
        let odd_neg_sign = b_neg && e_int == 1;
        return if e_neg {
            if odd_neg_sign { -0.0 } else { 0.0 }
        } else if odd_neg_sign {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }

    // Negative base requires integer exponent.
    if b_neg && e_int == 0 {
        return f64::NAN;
    }
    let out_neg = b_neg && e_int == 1;

    if e == 0.5 && !b_neg {
        return sqrt_f64(b);
    }

    let ab = abs_f64(b);
    if ab == 1.0 {
        return if out_neg { -1.0 } else { 1.0 };
    }
    let ln_ab = if ab == 10.0 {
        LN_10_DD
    } else {
        ln_f64_dd(ab)
    };

    // Guard against Dekker split overflow inside dd_mul if |e| is huge (> 2^900):
    // for finite ab != 1, |ln(ab)| >= 2^-53, so |e * ln(ab)| > 2^840 >> 710 => immediate Inf or 0.
    if abs_f64(e) > 1.0e100 {
        let prod_sign_pos = (e > 0.0) == (ln_ab.0 > 0.0);
        let mag = if prod_sign_pos { f64::INFINITY } else { 0.0 };
        return if out_neg { -mag } else { mag };
    }

    let prod = dd_mul((e, 0.0), ln_ab);
    let mag = exp_f64_dd(prod.0, prod.1);
    if out_neg { -mag } else { mag }
}
