//! $K = 8$ collision-safe analytical bandwise kerning (`VUX-SPEC-01` §5.2, `VUX-SPEC-03` §3.2.2).
//!
//! Features:
//! - Zero $O(|\mathcal{U}|^2)$ static kerning tables.
//! - Unconditional pure-integer `Q16.16` kerning (`kern_pair_q16`, zero floats, zero `exp`/`ln`).
//! - Full-precision `f64` LSE-stabilized optical salience kerning (`compute_kerning_em`, `kern_pair_f64`).
//! - Zero-overlap bypass ($\mathcal{O} = \emptyset \implies s\tau$, zero `ln(0)` crash).
//! - Non-inverting outer collision floor clamp guaranteeing `g_min + K_em >= d_coll > 0` across all
//!   weights `w in [100, 900]`, including bold `w = 900` where `d_coll - g_min > kappa_max`.

use vux_math::{Q16, q16_add, q16_max, q16_min, q16_mul, q16_sub};

use crate::rom_mode1::{BAND_COUNT, lookup_glyph_by_idx};

#[cfg(feature = "f64")]
use crate::metrics::FontStyle;
#[cfg(feature = "f64")]
use vux_math::{VuxError, exp_f64, ln_f64, pow_f64, require_finite};

/// Nominal regular (`w = 400`) Mode 1 Minkowski half-stroke radius in em (`[0.035, 0.055]`).
#[cfg(feature = "f64")]
pub const RHO_0_EM: f64 = 0.042;

/// Mode 1 isotropic stroke dilation exponent (`beta_w = 0.75`).
#[cfg(feature = "f64")]
pub const WEIGHT_BETA: f64 = 0.75;

/// Explicit pen-advance compensation factor (`alpha_w = 2.0`, left + right stroke expansion).
#[cfg(feature = "f64")]
pub const ALPHA_WEIGHT_ADVANCE: f64 = 2.0;

/// Minimum non-collision band clearance floor in em (`d_coll > 0`).
#[cfg(feature = "f64")]
pub const KERN_COLLISION_FLOOR_EM: f64 = 0.04;

/// Maximum positive optical kerning adjustment cap in em (`+kappa_max`).
#[cfg(feature = "f64")]
pub const KERN_MAX_POSITIVE_EM: f64 = 0.06;

/// Log-sum-exp optical smoothness parameter (`beta` in em^-1).
#[cfg(feature = "f64")]
pub const KERN_LSE_BETA: f64 = 12.0;

/// Optical band salience weights `v_k > 0` across `K = 8` horizontal bands.
#[cfg(feature = "f64")]
pub const BAND_SALIENCE: [f64; BAND_COUNT] = [0.60, 0.85, 1.00, 1.15, 1.15, 1.00, 0.90, 0.70];

/// Precomputed exact Q16.16 stroke radius table for `w = 100, 200, ..., 900`:
/// `round(0.042 * (w / 400.0)^0.75 * 65536)`.
const STROKE_RADIUS_Q16_KNOTS: [i32; 9] = [
    973,  // w = 100 -> 0.014849 em (973.160)
    1637, // w = 200 -> 0.024973 em (1636.653)
    2218, // w = 300 -> 0.033849 em (2218.325)
    2753, // w = 400 -> 0.042000 em (2752.512)
    3254, // w = 500 -> 0.049651 em (3253.956)
    3731, // w = 600 -> 0.056927 em (3730.763)
    4188, // w = 700 -> 0.063904 em (4188.010)
    4629, // w = 800 -> 0.070635 em (4629.155)
    5057, // w = 900 -> 0.077159 em (5056.687)
];

/// Regular (`w = 400`) stroke radius in Q16.16.
pub const RHO_0_Q16: Q16 = Q16(2753);

/// Collision safety floor `d_coll = 0.04 em` in Q16.16 (`round(0.04 * 65536)`).
pub const D_COLL_Q16: Q16 = Q16(2621);

/// Maximum positive optical kern cap `kappa_max = 0.06 em` in Q16.16 (`round(0.06 * 65536)`).
pub const KAPPA_MAX_Q16: Q16 = Q16(3932);

/// Pure-integer Mode 1 stroke radius `r_em(w)` in `Q16.16` (zero floats).
#[inline]
pub const fn stroke_radius_q16(weight: u16) -> Q16 {
    let w = if weight < 100 {
        100u32
    } else if weight > 900 {
        900u32
    } else {
        weight as u32
    };
    let seg = ((w - 100) / 100) as usize;
    if seg >= 8 {
        return Q16(STROKE_RADIUS_Q16_KNOTS[8]);
    }
    let rem = ((w - 100) % 100) as i64;
    let a = STROKE_RADIUS_Q16_KNOTS[seg] as i64;
    let b = STROKE_RADIUS_Q16_KNOTS[seg + 1] as i64;
    let interp = a + ((b - a) * rem + 50) / 100;
    Q16(interp as i32)
}

/// Pure-integer weight pen-advance compensation `alpha_w * (r(w) - r(400))` in `Q16.16`.
#[inline]
pub const fn weight_advance_delta_q16(weight: u16) -> Q16 {
    let r = stroke_radius_q16(weight).0 as i64;
    let r0 = RHO_0_Q16.0 as i64;
    let d = 2 * (r - r0);
    Q16(d as i32)
}

/// Pure-integer effective glyph advance `A_g + alpha_w * delta_r_em` in `Q16.16` (0 for combining).
#[inline]
pub fn effective_advance_q16(glyph_idx: u16, weight: u16) -> Q16 {
    let (_, meta, _) = lookup_glyph_by_idx(glyph_idx);
    if meta.is_combining() {
        return Q16(0);
    }
    let base = meta.advance_q16();
    let delta = weight_advance_delta_q16(weight);
    q16_max(Q16(0), q16_add(base, delta))
}

/// Pure-integer Class 0/1A analytical bandwise kerning in em units (`Q16.16`, zero floats!).
///
/// Uses exact piecewise minimum $g_{\text{opt}} \leftarrow g_{\min}$ over jointly occupied
/// bands $\mathcal{O}(g_L, g_R)$, bypassing `exp`/`ln` completely while enforcing the exact
/// non-inverting collision floor clamp.
pub fn kern_pair_em_q16(left: u16, right: u16, weight: u16, tracking: Q16) -> Q16 {
    let (_, meta_l, bands_l) = lookup_glyph_by_idx(left);
    let (_, meta_r, bands_r) = lookup_glyph_by_idx(right);

    if meta_l.is_combining() || meta_r.is_combining() {
        return tracking;
    }

    let overlap = meta_l.band_mask & meta_r.band_mask;
    if overlap == 0 {
        return tracking;
    }

    let r_q16 = stroke_radius_q16(weight);
    let two_r = q16_add(r_q16, r_q16);
    let adv_l = meta_l.advance_q16();
    let w_delta = weight_advance_delta_q16(weight);
    // Match the exact effective advance applied by the shaper (no bold double-counting!).
    let adv_base = q16_max(Q16(0), q16_add(adv_l, w_delta));

    let mut g_min = Q16(i32::MAX);
    let mut k = 0usize;
    while k < BAND_COUNT {
        if (overlap & (1u8 << k)) != 0 {
            let xr_l = Q16((bands_l.lr[k][1] as i32) << 10);
            let xl_r = Q16((bands_r.lr[k][0] as i32) << 10);
            let gap = q16_sub(q16_sub(q16_add(adv_base, xl_r), xr_l), two_r);
            if gap.0 < g_min.0 {
                g_min = gap;
            }
        }
        k += 1;
    }

    let w_clamped = if weight < 100 {
        100i64
    } else if weight > 900 {
        900i64
    } else {
        weight as i64
    };
    // d_0(w) = 0.08 + 0.02 * (w / 400) in Q16.16: 5243 + round(1310.72 * w / 400)
    let d0_q16 = Q16((5243i64 + (1311i64 * w_clamped + 200) / 400) as i32);

    let lo = q16_sub(D_COLL_Q16, g_min);
    let opt = q16_min(q16_sub(d0_q16, g_min), KAPPA_MAX_Q16);
    let kern_em = q16_max(lo, opt);
    q16_add(kern_em, tracking)
}

/// Unconditional zero-`f64` Class 0/1A scaled kerning (`VUX-SPEC-03` §3.2.2).
#[inline]
pub fn kern_pair_q16(left: u16, right: u16, size_q16: Q16, weight: u16, tracking: Q16) -> Q16 {
    let kern_em = kern_pair_em_q16(left, right, weight, tracking);
    q16_mul(size_q16, kern_em)
}

/// Exact `f64` Mode 1 isotropic Minkowski stroke radius `r_em(w) = rho_0 * (w/400)^0.75`.
#[cfg(feature = "f64")]
#[inline]
pub fn stroke_radius_em(weight: u16) -> f64 {
    let w = (weight.clamp(100, 900)) as f64;
    RHO_0_EM * pow_f64(w / 400.0, WEIGHT_BETA)
}

/// Exact `f64` stroke radius for continuous CSS weight `w_f64 in [100.0, 900.0]`.
/// Non-finite inputs (`NaN`, `±inf`) safely fall back to nominal regular weight (`RHO_0_EM`).
#[cfg(feature = "f64")]
#[inline]
pub fn stroke_radius_em_f64(weight_f64: f64) -> f64 {
    if !weight_f64.is_finite() {
        return RHO_0_EM;
    }
    let w = weight_f64.clamp(100.0, 900.0);
    RHO_0_EM * pow_f64(w / 400.0, WEIGHT_BETA)
}

/// Exact `f64` pen-advance weight delta `alpha_w * (r_em(w) - r_em(400))`.
#[cfg(feature = "f64")]
#[inline]
pub fn weight_advance_delta_em(weight: u16) -> f64 {
    ALPHA_WEIGHT_ADVANCE * (stroke_radius_em(weight) - RHO_0_EM)
}

/// Exact `f64` effective glyph advance `A_g + alpha_w * delta_r_em` (0.0 for combining).
#[cfg(feature = "f64")]
#[inline]
pub fn effective_advance_em(glyph_idx: u16, weight: u16) -> f64 {
    let (_, meta, _) = lookup_glyph_by_idx(glyph_idx);
    if meta.is_combining() {
        return 0.0;
    }
    let adv = meta.advance_em() + weight_advance_delta_em(weight);
    if adv > 0.0 { adv } else { 0.0 }
}

/// Non-inverting outer collision-floor clamp guaranteeing `g_min + K_em >= d_coll` even
/// when `d_coll - g_min > KERN_MAX_POSITIVE_EM`.
#[cfg(feature = "f64")]
#[inline]
pub(crate) fn clamp_kerning_non_inverting_em(g_min: f64, g_opt: f64, d0: f64) -> f64 {
    let lo = KERN_COLLISION_FLOOR_EM - g_min;
    let opt = (d0 - g_opt).min(KERN_MAX_POSITIVE_EM);
    if lo > opt { lo } else { opt }
}

/// Core `f64` $K = 8$ collision-safe analytical bandwise kerning in em units for CSS weight `w_f64 in [100, 900]`.
#[cfg(feature = "f64")]
fn compute_kerning_core_em(
    left_glyph: u16,
    right_glyph: u16,
    weight_f64: f64,
    tracking_em: f64,
) -> Result<f64, VuxError> {
    require_finite(weight_f64)?;
    require_finite(tracking_em)?;

    let (_, meta_l, bands_l) = lookup_glyph_by_idx(left_glyph);
    let (_, meta_r, bands_r) = lookup_glyph_by_idx(right_glyph);

    if meta_l.is_combining() || meta_r.is_combining() {
        return Ok(tracking_em);
    }

    let overlap = meta_l.band_mask & meta_r.band_mask;
    // Zero-Overlap Guard (O = empty, e.g. '.' + '\''): bypass ln completely!
    if overlap == 0 {
        return Ok(tracking_em);
    }

    let w_clamped = weight_f64.clamp(100.0, 900.0);
    let r_em = stroke_radius_em_f64(w_clamped);
    let adv_l = meta_l.advance_em();
    let w_delta = ALPHA_WEIGHT_ADVANCE * (r_em - RHO_0_EM);
    // Match the exact effective advance applied by the shaper (zero bold double-counting!).
    let adv_base = (adv_l + w_delta).max(0.0);

    let mut deltas = [0.0f64; BAND_COUNT];
    let mut g_min = f64::INFINITY;
    let mut k = 0usize;
    while k < BAND_COUNT {
        if (overlap & (1u8 << k)) != 0 {
            let xr_l = (bands_l.lr[k][1] as f64) / 64.0;
            let xl_r = (bands_r.lr[k][0] as f64) / 64.0;
            let gap = (adv_base + xl_r - r_em) - (xr_l + r_em);
            deltas[k] = gap;
            if gap < g_min {
                g_min = gap;
            }
        }
        k += 1;
    }

    // LSE-stabilized optical clearance normalized strictly over jointly occupied bands O.
    let mut num = 0.0f64;
    let mut den = 0.0f64;
    k = 0;
    while k < BAND_COUNT {
        if (overlap & (1u8 << k)) != 0 {
            let v_k = BAND_SALIENCE[k];
            let shifted = -KERN_LSE_BETA * (deltas[k] - g_min);
            num += v_k * exp_f64(shifted);
            den += v_k;
        }
        k += 1;
    }

    let ratio = (num / den).clamp(1.0e-300, 1.0);
    let g_opt = g_min - ln_f64(ratio) / KERN_LSE_BETA;

    let d0 = 0.08 + 0.02 * (w_clamped / 400.0);
    // Collision-safe non-inverting outer clamp: guarantees g_min + kern >= d_coll unconditionally!
    let kern_em = clamp_kerning_non_inverting_em(g_min, g_opt, d0);
    let out = kern_em + tracking_em;
    require_finite(out)?;
    Ok(out)
}

/// Analytical $K = 8$ bandwise kerning in em units for normalized weight `weight_norm in [0.0, 1.0]`
/// (`0.0 -> 100`, `0.375 -> 400`, `0.75 -> 700`, `1.0 -> 900`).
#[cfg(feature = "f64")]
pub fn compute_kerning_em(
    left_glyph: u16,
    right_glyph: u16,
    weight_norm: f64,
    tracking_em: f64,
) -> Result<f64, VuxError> {
    require_finite(weight_norm)?;
    let w = 100.0 + 800.0 * weight_norm.clamp(0.0, 1.0);
    compute_kerning_core_em(left_glyph, right_glyph, w, tracking_em)
}

/// Analytical $K = 8$ bandwise kerning in em units for discrete CSS weight `weight in [100, 900]`.
#[cfg(feature = "f64")]
pub fn compute_kerning_weight_em(
    left_glyph: u16,
    right_glyph: u16,
    weight: u16,
    tracking_em: f64,
) -> Result<f64, VuxError> {
    compute_kerning_core_em(left_glyph, right_glyph, weight as f64, tracking_em)
}

/// Scaled `f64` analytical pair kerning (`VUX-SPEC-03` §3.2.2).
#[cfg(feature = "f64")]
pub fn kern_pair_f64(left: u16, right: u16, style: &FontStyle) -> Result<f64, VuxError> {
    require_finite(style.size_em)?;
    if style.size_em <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    let k_em = compute_kerning_weight_em(left, right, style.weight, style.tracking)?;
    let scaled = style.size_em * k_em;
    require_finite(scaled)?;
    Ok(scaled)
}

/// Audits the exact placed minimum band clearance (in em) between `left_glyph` and `right_glyph`
/// after applying pen advance (`A_g + alpha_w * delta_r`) and analytical kerning.
///
/// Returns `Ok(None)` when the pair has zero jointly occupied bands ($\mathcal{O} = \emptyset$)
/// or either glyph is a combining mark. Otherwise returns `Ok(Some(min_clearance_em))`, which
/// is mathematically guaranteed `>= KERN_COLLISION_FLOOR_EM` for all `tracking_em >= 0.0`.
#[cfg(feature = "f64")]
pub fn placed_min_band_clearance_em(
    left_glyph: u16,
    right_glyph: u16,
    weight: u16,
    tracking_em: f64,
) -> Result<Option<f64>, VuxError> {
    let (_, meta_l, bands_l) = lookup_glyph_by_idx(left_glyph);
    let (_, meta_r, bands_r) = lookup_glyph_by_idx(right_glyph);
    if meta_l.is_combining() || meta_r.is_combining() {
        return Ok(None);
    }
    let overlap = meta_l.band_mask & meta_r.band_mask;
    if overlap == 0 {
        return Ok(None);
    }
    let kern = compute_kerning_weight_em(left_glyph, right_glyph, weight, tracking_em)?;
    let pen_step = effective_advance_em(left_glyph, weight) + kern;
    let r_em = stroke_radius_em(weight);
    let mut min_gap = f64::INFINITY;
    let mut k = 0usize;
    while k < BAND_COUNT {
        if (overlap & (1u8 << k)) != 0 {
            let xr_l = (bands_l.lr[k][1] as f64) / 64.0 + r_em;
            let xl_r = pen_step + (bands_r.lr[k][0] as f64) / 64.0 - r_em;
            let gap = xl_r - xr_l;
            if gap < min_gap {
                min_gap = gap;
            }
        }
        k += 1;
    }
    Ok(Some(min_gap))
}
