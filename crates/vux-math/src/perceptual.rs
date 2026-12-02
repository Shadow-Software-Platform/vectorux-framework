//! Perceptual Effective Display (`ED`), Beer-Lambert Diffumination, Focus-Invariant Parallax,
//! `K-P-4` Motion-Profile Lattice, Dual-Tier Conformance (`DIR-07`), Canonical Easing Classes,
//! Uniform Cardinal Splines, and `r3` Portable Quantization (`VUX-SPEC-06` §1.2, §3, §4.3).
//!
//! Architectural guarantees:
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - Zero third-party dependencies (`core` / optional `alloc` only).
//! - All pure-integer `Q16.16` types and functions (`ConformanceTier`, `MotionProfile`,
//!   `resolve_motion_profile`, `EffectiveDisplayQ16`, `exp_neg_q16`, `sample_diffumination_q16`,
//!   `compute_parallax_q16`) compile under `--no-default-features` on `thumbv6m-none-eabi`
//!   with ZERO floating-point instructions, ZERO `u128` ops, and ZERO heap allocations.
//! - All `#[cfg(feature = "f64")]` equations use exclusively `vux_math::det_f64` (zero OS `libm`).

#[cfg(all(feature = "alloc", feature = "f64"))]
use alloc::string::String;

use crate::error::VuxError;
use crate::fixed::{
    Q16, Q16_DOMAIN_MAX_RAW, Q16_ONE, Q16_ZERO, q16_abs, q16_clamp, q16_max, q16_min, q16_mul,
    q16_sub,
};

#[cfg(feature = "f64")]
use crate::det_f64::{
    PI, abs_f64, atan_f64, cos_f64, exp_f64, expm1_f64, pow_f64, require_finite,
    round_ties_even_f64, sin_f64,
};
#[cfg(feature = "f64")]
use crate::kinematics::{SpringParams, SpringState, spring_eval_f64};
#[cfg(feature = "f64")]
use crate::vec::Vec3;

// ============================================================================
// 1. Dual-Tier Conformance (`DIR-07` / `ADR-15`) & Motion Profile (`K-P-4`)
// ============================================================================

/// Dual-tier conformance classification (`DIR-07`, `ADR-15`, `VUX-SPEC-06` §1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum ConformanceTier {
    /// 100% Full Vector (default): zero native widgets, zero HTML/CSS UI chrome,
    /// zero SVG `<text>`, zero raster assets, zero hardware Z-buffer (`DIR-01`, `DIR-05`).
    #[default]
    Certified = 0,
    /// Explicit opt-in non-certified host adapter strictly restricted to native runtime
    /// capabilities VectorUX cannot execute natively (e.g., OS IME candidate window,
    /// password-manager autofill, OS-sandboxed pickers). Emits `CERT-0001`.
    Compat = 1,
}

impl ConformanceTier {
    /// Canonical lowercase serialization token.
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Certified => "certified",
            Self::Compat => "compat",
        }
    }

    /// Returns `true` iff this tier is eligible for VectorUX Certified sealing.
    #[inline]
    pub const fn is_certified(self) -> bool {
        matches!(self, Self::Certified)
    }
}

/// Canonical motion profile enumeration (`R-11`, `VUX-SPEC-06` §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(u8)]
pub enum MotionProfile {
    /// Full motion: full transitions, un-clamped depth slider `beta`, parallax scale `1.0`.
    #[default]
    Full = 0,
    /// Reduced motion: damped transitions, `beta <= 0.6`, parallax scale `0.3`.
    Reduce = 1,
    /// Still motion (`ADR-15` / `CONTRA-01`): no transitions, `beta <= 0.6`, parallax scale `0.0`.
    Still = 2,
}

impl MotionProfile {
    /// Canonical OpenSpec v1.0 wire token (`full` | `reduce` | `still`).
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Reduce => "reduce",
            Self::Still => "still",
        }
    }

    /// Parses strictly canonical tokens (`full`, `reduce`, `still`).
    pub fn parse_canonical(s: &str) -> Result<Self, VuxError> {
        match s {
            "full" => Ok(Self::Full),
            "reduce" => Ok(Self::Reduce),
            "still" => Ok(Self::Still),
            _ => Err(VuxError::ParseFailure),
        }
    }

    /// Parses canonical tokens plus legacy OpenSpec R-11 aliases (`default`->`full`,
    /// `reduced`->`reduce`, `off`->`still`).
    pub fn parse_with_legacy_aliases(s: &str) -> Result<Self, VuxError> {
        match s {
            "full" | "default" => Ok(Self::Full),
            "reduce" | "reduced" => Ok(Self::Reduce),
            "still" | "off" => Ok(Self::Still),
            _ => Err(VuxError::ParseFailure),
        }
    }
}

/// Canonical `K-P-4` User-Agent motion authority resolution lattice (`VUX-SPEC-06` §3.1).
///
/// Precedence rules:
/// 1. Document effective preference is `override_profile.unwrap_or(app_profile)`.
/// 2. If `ua_prefers_reduced` is `true`, `Full` is strictly capped down to `Reduce`,
///    while `Reduce` stays `Reduce` and `Still` remains `Still` (UA reduced-motion
///    never weakens a stricter `Still` declaration).
#[inline]
pub const fn resolve_motion_profile(
    ua_prefers_reduced: bool,
    app_profile: MotionProfile,
    override_profile: Option<MotionProfile>,
) -> MotionProfile {
    let doc = match override_profile {
        Some(p) => p,
        None => app_profile,
    };
    if ua_prefers_reduced {
        match doc {
            MotionProfile::Full => MotionProfile::Reduce,
            MotionProfile::Reduce => MotionProfile::Reduce,
            MotionProfile::Still => MotionProfile::Still,
        }
    } else {
        doc
    }
}

/// Disjoint perceptual & conformance diagnostic codes (`VUX-SPEC-06` §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PerceptualDiagCode {
    /// `L-3002` (info): node depth exceeds far plane (`|z - z_f| > D`).
    OutOfSceneDepth = 0,
    /// `L-3003` (warn): parallax shift exceeds `200` ED-units.
    ParallaxExcessive = 1,
    /// `L-3004` (error): parallax precondition violated (`z_f + z_c <= 0`).
    ParallaxPrecondition = 2,
    /// `L-4006` (error): non-deterministic or out-of-range snapshot quantization.
    QuantizationFailure = 3,
    /// `CERT-0001` (warn): opt-in non-certified `Compat` host adapter active.
    CompatAdapterActive = 4,
}

impl PerceptualDiagCode {
    /// Canonical diagnostic string identifier.
    #[inline]
    pub const fn code(self) -> &'static str {
        match self {
            Self::OutOfSceneDepth => "L-3002",
            Self::ParallaxExcessive => "L-3003",
            Self::ParallaxPrecondition => "L-3004",
            Self::QuantizationFailure => "L-4006",
            Self::CompatAdapterActive => "CERT-0001",
        }
    }
}

// ============================================================================
// 2. Pure-Integer Class 0/1A Perceptual Substrate (Zero `f64`, Zero `alloc`)
// ============================================================================

/// Exact integer multiplier `round(8*pi / (10800 * 25.4) * 2^40)` (`DEF-S6-01`).
pub const K40_RMAX_SCALE: u64 = 100_735_423;

/// `Q16.16` Beer-Lambert constants (exact rounded integer representations).
pub const BETA_MIN_Q16: Q16 = Q16(32_768); // 0.5
pub const BETA_MAX_Q16: Q16 = Q16(196_608); // 3.0
pub const BETA_RANGE_Q16: Q16 = Q16(163_840); // 2.5
pub const BETA_DEFAULT_SLIDER_Q16: Q16 = Q16(36_700); // round(0.56 * 65536) = 0.55999756
pub const BETA_STILL_CAP_Q16: Q16 = Q16(39_322); // round(0.6 * 65536) = 0.60000610
pub const SATURATION_KAPPA_Q16: Q16 = Q16(26_214); // round(0.4 * 65536) = 0.39999390
pub const PARALLAX_REDUCE_SCALE_Q16: Q16 = Q16(19_661); // round(0.3 * 65536) = 0.30000305
/// Maximum `Q16` exponent input `x = 12.0` beyond which `exp(-x) < 0.5` Q16 LSB.
const EXP_NEG_ZERO_CUTOFF_Q16: i32 = 12 * 65_536;
/// `3.0` in `Q16.16` (exact Beer-Lambert upper bound `beta_max * delta_max`).
const EXP_NEG_FAST_CUTOFF_Q16: i32 = 3 * 65_536;

/// Pure-integer Class 0/1A Effective Display descriptor (zero `f64`, zero `alloc`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveDisplayQ16 {
    pub width: u16,
    pub height: u16,
    pub rho_dpi: u16,
    pub viewing_distance_mm: u16,
    pub motion_profile: MotionProfile,
}

impl Default for EffectiveDisplayQ16 {
    #[inline]
    fn default() -> Self {
        Self {
            width: 1280,
            height: 800,
            rho_dpi: 96,
            viewing_distance_mm: 600,
            motion_profile: MotionProfile::Full,
        }
    }
}

impl EffectiveDisplayQ16 {
    /// Computes far-plane blur ceiling `r_max` in `Q16.16` ED-units without floating-point ops
    /// or `u128` intermediates (`VUX-SPEC-06` §3.2, `DEF-S6-01`, `DEF-S6-02`).
    ///
    /// Enforces `r_max <= 128.0` ED-units (`Q16_DOMAIN_MAX_RAW`), returning
    /// `Err(VuxError::OutOfDomainQ16)` on extreme `(rho_dpi, viewing_distance_mm)` products.
    pub fn r_max_q16(&self) -> Result<Q16, VuxError> {
        if self.width == 0
            || self.height == 0
            || self.rho_dpi == 0
            || self.viewing_distance_mm == 0
        {
            return Err(VuxError::InvalidDimension);
        }
        let prod = (self.rho_dpi as u64) * (self.viewing_distance_mm as u64);
        // prod <= 65535^2 = 4.29e9; prod * K40 <= 4.33e17 << u64::MAX (1.84e19).
        let scaled = prod * K40_RMAX_SCALE;
        let q16_raw = (scaled + (1u64 << 23)) >> 24;
        if q16_raw > Q16_DOMAIN_MAX_RAW as u64 {
            return Err(VuxError::OutOfDomainQ16);
        }
        Ok(Q16(q16_raw as i32))
    }
}

/// Pure-integer `#![no_std]` `exp(-x)` for `x >= 0` in `Q16.16` (zero floats, zero `u128`).
///
/// On the canonical Beer-Lambert domain `x in [0, 3]`, halves by `8` (`u = x/8 in [0, 0.375]`)
/// in `Q24`, evaluates the Padé(2,2) rational `(12 - 6u + u^2) / (12 + 6u + u^2)`, and performs
/// `3` `Q24` squarings with RNE rounding to `Q16` (empirically verified max error `0.917` LSB).
pub fn exp_neg_q16(x: Q16) -> Result<Q16, VuxError> {
    if x.0 < 0 {
        return Err(VuxError::InvalidDimension);
    }
    if x.0 == 0 {
        return Ok(Q16_ONE);
    }
    if x.0 >= EXP_NEG_ZERO_CUTOFF_Q16 {
        return Ok(Q16_ZERO);
    }

    let (u, squarings): (u64, u32) = if x.0 <= EXP_NEG_FAST_CUTOFF_Q16 {
        // u = x / 8 in Q24 => x_q16 << 5 (since 2^24 / (8 * 2^16) = 32)
        ((x.0 as u64) << 5, 3)
    } else {
        // x in (3, 12]: u = x / 32 in Q24 => x_q16 << 3 (u <= 0.375)
        ((x.0 as u64) << 3, 5)
    };

    // u <= 0.375 * 2^24 = 6_291_456; u * u <= 3.96e13 << 2^64.
    let u2 = (u * u + (1u64 << 23)) >> 24;
    let twelve = 12u64 << 24;
    let six_u = 6u64 * u;
    let num = twelve + u2 - six_u;
    let den = twelve + u2 + six_u;
    // num <= 2.02e8; num << 24 <= 3.38e15 << 2^64.
    let mut y = ((num << 24) + (den >> 1)) / den;

    let mut i = 0u32;
    while i < squarings {
        y = (y * y + (1u64 << 23)) >> 24;
        i += 1;
    }

    // Round Q24 -> Q16 (ties-to-even).
    let lo = y & 0xFF;
    let q = y >> 8;
    let rounded = if lo > 0x80 || (lo == 0x80 && (q & 1) != 0) {
        q + 1
    } else {
        q
    };
    Ok(Q16((rounded as i32).min(Q16_ONE.0)))
}

/// Pure-integer Class 0/1A Beer-Lambert diffumination parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffuminationParamsQ16 {
    pub focus_z: Q16,
    pub depth_extent: Q16,
    /// Depth slider `t in [0, 1]` in `Q16.16` (default `0.56`).
    pub slider_t: Q16,
}

impl Default for DiffuminationParamsQ16 {
    #[inline]
    fn default() -> Self {
        Self {
            focus_z: Q16_ZERO,
            depth_extent: Q16::from_int(100),
            slider_t: BETA_DEFAULT_SLIDER_Q16,
        }
    }
}

/// Pure-integer Class 0/1A Beer-Lambert diffumination sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffuminationSampleQ16 {
    pub delta: Q16,
    pub beta_eff: Q16,
    pub alpha_air: Q16,
    pub r_blur: Q16,
    pub sigma_air: Q16,
    /// `true` iff `|z - focus_z| > depth_extent` (`L-3002` info).
    pub out_of_scene_depth: bool,
}

/// Computes pure-integer effective extinction `beta_eff(t, M)` in `Q16.16`.
#[inline]
pub fn effective_beta_q16(slider_t: Q16, profile: MotionProfile) -> Q16 {
    let t = q16_clamp(slider_t, Q16_ZERO, Q16_ONE);
    let raw = Q16(BETA_MIN_Q16.0 + q16_mul(t, BETA_RANGE_Q16).0);
    match profile {
        MotionProfile::Full => raw,
        MotionProfile::Reduce | MotionProfile::Still => q16_min(raw, BETA_STILL_CAP_Q16),
    }
}

/// Evaluates Beer-Lambert diffumination in pure `Q16.16` integer arithmetic (zero floats).
pub fn sample_diffumination_q16(
    ed: &EffectiveDisplayQ16,
    params: &DiffuminationParamsQ16,
    z: Q16,
) -> Result<DiffuminationSampleQ16, VuxError> {
    if params.depth_extent.0 <= 0 {
        return Err(VuxError::InvalidDimension);
    }
    let r_max = ed.r_max_q16()?;
    let beta_eff = effective_beta_q16(params.slider_t, ed.motion_profile);

    let dz_i64 = (z.0 as i64) - (params.focus_z.0 as i64);
    let abs_dz_i64 = dz_i64.unsigned_abs();
    let d_u64 = params.depth_extent.0 as u64;
    let out_of_scene_depth = abs_dz_i64 > d_u64;

    let delta = if out_of_scene_depth {
        Q16_ONE
    } else if abs_dz_i64 == 0 {
        Q16_ZERO
    } else {
        // abs_dz_i64 <= d_u64 <= i32::MAX; shift left 16 stays <= 2^47 << 2^64.
        let num = abs_dz_i64 << 16;
        let q = (num + (d_u64 >> 1)) / d_u64;
        Q16((q as i32).min(Q16_ONE.0))
    };

    let exponent = q16_mul(beta_eff, delta);
    let alpha_air = exp_neg_q16(exponent)?;
    let one_minus_alpha = q16_sub(Q16_ONE, alpha_air);
    let r_blur = q16_mul(r_max, one_minus_alpha);
    let sigma_air = q16_sub(Q16_ONE, q16_mul(SATURATION_KAPPA_Q16, one_minus_alpha));

    Ok(DiffuminationSampleQ16 {
        delta,
        beta_eff,
        alpha_air,
        r_blur,
        sigma_air,
        out_of_scene_depth,
    })
}

/// Pure-integer Class 0/1A parallax parameters (coordinates in `Q16.16` ED-units).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallaxParamsQ16 {
    pub focus_z: Q16,
    pub camera_to_focus_zc: Q16,
    pub gain: Q16,
}

/// Pure-integer Class 0/1A parallax offset result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallaxSampleQ16 {
    pub dx: Q16,
    pub dy: Q16,
    /// `true` iff `max(|dx|, |dy|) > 200` ED-units (`L-3003` warn).
    pub excessive_parallax: bool,
}

/// Evaluates focus-invariant affine parallax in pure `Q16.16` integer arithmetic (zero floats).
///
/// Honors `ADR-15` (`Still` => exact `(0, 0)`, `Reduce` => `0.3`, `Full` => `1.0`) and
/// enforces precondition `focus_z + camera_to_focus_zc > 0` (`L-3004`).
pub fn compute_parallax_q16(
    ed: &EffectiveDisplayQ16,
    params: &ParallaxParamsQ16,
    z: Q16,
    u: Q16,
    v: Q16,
) -> Result<ParallaxSampleQ16, VuxError> {
    if ed.width == 0 || ed.height == 0 {
        return Err(VuxError::InvalidDimension);
    }
    let denom = (params.focus_z.0 as i64) + (params.camera_to_focus_zc.0 as i64);
    if denom <= 0 {
        return Err(VuxError::InvalidDimension);
    }

    if matches!(ed.motion_profile, MotionProfile::Still) || z == params.focus_z {
        return Ok(ParallaxSampleQ16 {
            dx: Q16_ZERO,
            dy: Q16_ZERO,
            excessive_parallax: false,
        });
    }

    let w_q16 = Q16::from_int((ed.width as i32).min(32_767));
    let h_q16 = Q16::from_int((ed.height as i32).min(32_767));
    let uc = q16_clamp(u, Q16(-w_q16.0), w_q16);
    let vc = q16_clamp(v, Q16(-h_q16.0), h_q16);

    let scale = match ed.motion_profile {
        MotionProfile::Full => Q16_ONE,
        MotionProfile::Reduce => PARALLAX_REDUCE_SCALE_Q16,
        MotionProfile::Still => Q16_ZERO,
    };

    let dz = (params.focus_z.0 as i64) - (z.0 as i64);
    let dz_neg = dz < 0;
    let dz_abs = dz.unsigned_abs();
    let den_u64 = denom as u64;
    // dz_abs <= 2^32, so dz_abs << 16 <= 2^48 << u64::MAX (zero overflow, zero u128).
    let num = dz_abs << 16;
    let q_u64 = (num + (den_u64 >> 1)) / den_u64;
    if q_u64 > i32::MAX as u64 {
        return Err(VuxError::DomainOverflow);
    }
    let ratio = if dz_neg {
        Q16(-(q_u64 as i32))
    } else {
        Q16(q_u64 as i32)
    };
    let coeff = q16_mul(q16_mul(scale, params.gain), ratio);
    let dx = q16_mul(coeff, uc);
    let dy = q16_mul(coeff, vc);

    let max_shift = q16_max(q16_abs(dx), q16_abs(dy));
    let excessive_parallax = max_shift.0 > 200 * 65_536;

    Ok(ParallaxSampleQ16 {
        dx,
        dy,
        excessive_parallax,
    })
}

// ============================================================================
// 3. Full-Precision Deterministic `f64` Perceptual Substrate (`det_f64` only)
// ============================================================================

/// Canonical `f64` constants (`VUX-SPEC-06` §3.2–§3.5, §4.3).
#[cfg(feature = "f64")]
pub const ED_DEFAULT_WIDTH: f64 = 1280.0;
#[cfg(feature = "f64")]
pub const ED_DEFAULT_HEIGHT: f64 = 800.0;
#[cfg(feature = "f64")]
pub const ED_DEFAULT_RHO_DPI: f64 = 96.0;
#[cfg(feature = "f64")]
pub const ED_DEFAULT_VIEWING_DISTANCE_MM: f64 = 600.0;
#[cfg(feature = "f64")]
pub const ED_DEFAULT_GAMMA: f64 = 2.2;
#[cfg(feature = "f64")]
pub const MM_PER_INCH: f64 = 25.4;
#[cfg(feature = "f64")]
pub const ARCMIN_TO_RAD: f64 = PI / 10_800.0;
#[cfg(feature = "f64")]
pub const FAR_PLANE_BLUR_ARCMIN: f64 = 8.0;

#[cfg(feature = "f64")]
pub const DIFFUMINATION_DEFAULT_DEPTH_EXTENT: f64 = 100.0;
#[cfg(feature = "f64")]
pub const DIFFUMINATION_BETA_MIN: f64 = 0.5;
#[cfg(feature = "f64")]
pub const DIFFUMINATION_BETA_MAX: f64 = 3.0;
#[cfg(feature = "f64")]
pub const DIFFUMINATION_DEFAULT_SLIDER_T: f64 = 0.56;
#[cfg(feature = "f64")]
pub const DIFFUMINATION_BETA_STILL_CAP: f64 = 0.6;
#[cfg(feature = "f64")]
pub const DIFFUMINATION_SATURATION_KAPPA: f64 = 0.4;

#[cfg(feature = "f64")]
pub const PARALLAX_DEFAULT_GAIN: f64 = 1.0;
#[cfg(feature = "f64")]
pub const PARALLAX_DEFAULT_ZC: f64 = 600.0;
#[cfg(feature = "f64")]
pub const PARALLAX_EXCESSIVE_ED_LIMIT: f64 = 200.0;
#[cfg(feature = "f64")]
pub const PARALLAX_REDUCE_SCALE: f64 = 0.3;
#[cfg(feature = "f64")]
pub const PARALLAX_STILL_SCALE: f64 = 0.0;

/// Axiom E.1 endpoint tolerance `2^-45` (`VUX-SPEC-06` §3.5).
#[cfg(feature = "f64")]
pub const AXIOM_E1_TOL: f64 = 2.842_170_943_040_401e-14; // 2^-45 exact

/// Default `BackOut` overshoot constant (`VUX-SPEC-06` §3.5).
#[cfg(feature = "f64")]
pub const BACK_OUT_DEFAULT_OVERSHOOT: f64 = 1.701_58;

/// Maximum magnitude allowed by `r3(x)` (`floor(2^53 / 1000)`, `DEF-S6-03`).
#[cfg(feature = "f64")]
pub const R3_MAX_ABS: f64 = 9_007_199_254_740.0;

/// Normalizes `-0.0` to `+0.0`.
#[cfg(feature = "f64")]
#[inline]
pub fn normalize_neg_zero(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x }
}

/// Converts arcminutes to radians: `theta_arcmin(n) = n * pi / (180 * 60)`.
#[cfg(feature = "f64")]
#[inline]
pub fn theta_arcmin_rad(arcmin: f64) -> Result<f64, VuxError> {
    require_finite(arcmin)?;
    Ok(normalize_neg_zero(arcmin * ARCMIN_TO_RAD))
}

/// Effective Display tuple `ED := (W, H, rho, d_v, gamma, M)` (`VUX-SPEC-06` §3.2).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectiveDisplay {
    /// Surface width in ED-units (`> 0`).
    pub width: f64,
    /// Surface height in ED-units (`> 0`).
    pub height: f64,
    /// Pixel density in DPI (`> 0`).
    pub rho_dpi: f64,
    /// Viewing distance in millimetres (`> 0`).
    pub viewing_distance_mm: f64,
    /// Display gamma (`> 0`).
    pub gamma: f64,
    /// Resolved motion profile (`Full`, `Reduce`, `Still`).
    pub motion_profile: MotionProfile,
}

#[cfg(feature = "f64")]
impl Default for EffectiveDisplay {
    #[inline]
    fn default() -> Self {
        Self {
            width: ED_DEFAULT_WIDTH,
            height: ED_DEFAULT_HEIGHT,
            rho_dpi: ED_DEFAULT_RHO_DPI,
            viewing_distance_mm: ED_DEFAULT_VIEWING_DISTANCE_MM,
            gamma: ED_DEFAULT_GAMMA,
            motion_profile: MotionProfile::Full,
        }
    }
}

#[cfg(feature = "f64")]
impl EffectiveDisplay {
    /// Constructs a validated `EffectiveDisplay`.
    pub fn new(
        width: f64,
        height: f64,
        rho_dpi: f64,
        viewing_distance_mm: f64,
        gamma: f64,
        motion_profile: MotionProfile,
    ) -> Result<Self, VuxError> {
        let ed = Self {
            width,
            height,
            rho_dpi,
            viewing_distance_mm,
            gamma,
            motion_profile,
        };
        ed.validate()?;
        Ok(ed)
    }

    /// Preset for handheld phone (`390x844`, `460 DPI`, `300 mm`).
    #[inline]
    pub const fn phone(motion_profile: MotionProfile) -> Self {
        Self {
            width: 390.0,
            height: 844.0,
            rho_dpi: 460.0,
            viewing_distance_mm: 300.0,
            gamma: ED_DEFAULT_GAMMA,
            motion_profile,
        }
    }

    /// Preset for desktop monitor (`1280x800`, `96 DPI`, `600 mm`).
    #[inline]
    pub const fn desktop(motion_profile: MotionProfile) -> Self {
        Self {
            width: ED_DEFAULT_WIDTH,
            height: ED_DEFAULT_HEIGHT,
            rho_dpi: ED_DEFAULT_RHO_DPI,
            viewing_distance_mm: ED_DEFAULT_VIEWING_DISTANCE_MM,
            gamma: ED_DEFAULT_GAMMA,
            motion_profile,
        }
    }

    /// Preset for living-room TV (`1920x1080`, `40 DPI`, `3000 mm`).
    #[inline]
    pub const fn tv(motion_profile: MotionProfile) -> Self {
        Self {
            width: 1920.0,
            height: 1080.0,
            rho_dpi: 40.0,
            viewing_distance_mm: 3000.0,
            gamma: ED_DEFAULT_GAMMA,
            motion_profile,
        }
    }

    /// Preset for XR headset (`2048x2048`, `1000 DPI`, `500 mm`).
    #[inline]
    pub const fn xr(motion_profile: MotionProfile) -> Self {
        Self {
            width: 2048.0,
            height: 2048.0,
            rho_dpi: 1000.0,
            viewing_distance_mm: 500.0,
            gamma: ED_DEFAULT_GAMMA,
            motion_profile,
        }
    }

    /// Validates finiteness and strict positivity of all scalar ED parameters.
    pub fn validate(&self) -> Result<(), VuxError> {
        require_finite(self.width)?;
        require_finite(self.height)?;
        require_finite(self.rho_dpi)?;
        require_finite(self.viewing_distance_mm)?;
        require_finite(self.gamma)?;
        if self.width <= 0.0
            || self.height <= 0.0
            || self.rho_dpi <= 0.0
            || self.viewing_distance_mm <= 0.0
            || self.gamma <= 0.0
        {
            return Err(VuxError::InvalidDimension);
        }
        Ok(())
    }

    /// Returns a new `EffectiveDisplay` with `(W, H)` scaled by `lambda > 0`, leaving angular
    /// quantities (`theta_1`, `r_max`) strictly invariant (Responsive Theorem, OpenSpec §2).
    pub fn scale_surface(&self, lambda: f64) -> Result<Self, VuxError> {
        self.validate()?;
        require_finite(lambda)?;
        if lambda <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        let next = Self {
            width: self.width * lambda,
            height: self.height * lambda,
            ..*self
        };
        next.validate()?;
        Ok(next)
    }

    /// Returns a new `EffectiveDisplay` with motion profile resolved through the `K-P-4` lattice.
    #[inline]
    pub const fn with_resolved_motion(
        self,
        ua_prefers_reduced: bool,
        override_profile: Option<MotionProfile>,
    ) -> Self {
        Self {
            motion_profile: resolve_motion_profile(
                ua_prefers_reduced,
                self.motion_profile,
                override_profile,
            ),
            ..self
        }
    }

    /// Angular ED-unit `theta_1 = 2 * atan(25.4 / (2 * rho * d_v))` in radians (`det_f64`).
    pub fn theta_1_rad(&self) -> Result<f64, VuxError> {
        self.validate()?;
        let denom = 2.0 * self.rho_dpi * self.viewing_distance_mm;
        if !denom.is_finite() || denom <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(2.0 * atan_f64(MM_PER_INCH / denom))
    }

    /// Angular ED-unit `theta_1` in arcminutes.
    pub fn theta_1_arcmin(&self) -> Result<f64, VuxError> {
        Ok(self.theta_1_rad()? / ARCMIN_TO_RAD)
    }

    /// Corrected far-plane blur ceiling `r_max = theta_arcmin(8) / theta_1` in ED-units (`R-05`).
    pub fn r_max_ed(&self) -> Result<f64, VuxError> {
        let t1 = self.theta_1_rad()?;
        if t1 <= 0.0 || !t1.is_finite() {
            return Err(VuxError::InvalidDimension);
        }
        let r_max = (FAR_PLANE_BLUR_ARCMIN * ARCMIN_TO_RAD) / t1;
        require_finite(r_max)?;
        Ok(r_max)
    }
}

/// Beer-Lambert diffumination scene parameters (`VUX-SPEC-06` §3.3).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiffuminationParams {
    /// Focal plane Z coordinate (`default 0.0`).
    pub focus_z: f64,
    /// Far-plane distance normalizer `D > 0` (`default 100.0`, `R-03`).
    pub depth_extent: f64,
    /// Depth-strength slider `t in [0, 1]` (`default 0.56 => beta = 1.9`).
    pub slider_t: f64,
}

#[cfg(feature = "f64")]
impl Default for DiffuminationParams {
    #[inline]
    fn default() -> Self {
        Self {
            focus_z: 0.0,
            depth_extent: DIFFUMINATION_DEFAULT_DEPTH_EXTENT,
            slider_t: DIFFUMINATION_DEFAULT_SLIDER_T,
        }
    }
}

#[cfg(feature = "f64")]
impl DiffuminationParams {
    /// Validates finiteness and `depth_extent > 0`.
    pub fn validate(&self) -> Result<(), VuxError> {
        require_finite(self.focus_z)?;
        require_finite(self.depth_extent)?;
        require_finite(self.slider_t)?;
        if self.depth_extent <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(())
    }
}

/// Output of Beer-Lambert diffumination sampling at depth `z`.
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DiffuminationSample {
    /// Clamped normalized depth offset `Delta(z) in [0, 1]`.
    pub delta: f64,
    /// Effective extinction coefficient `beta_eff` (clamped to `0.6` under `Reduce`/`Still`).
    pub beta_eff: f64,
    /// Beer-Lambert opacity `alpha_air = exp(-beta_eff * Delta) in (0, 1]`.
    pub alpha_air: f64,
    /// Analytic blur radius `r_blur = r_max * (1 - exp(-beta_eff * Delta))` in ED-units.
    pub r_blur: f64,
    /// Aerial-perspective saturation factor `sigma_air = 1 - 0.4 * (1 - exp(-beta_eff * Delta))`.
    pub sigma_air: f64,
    /// `true` iff `|z - focus_z| > depth_extent` (emits diagnostic `L-3002`, info).
    pub out_of_scene_depth: bool,
}

/// Maps depth-strength slider `t in [0, 1]` (clamped) to raw extinction `beta in [0.5, 3.0]`.
#[cfg(feature = "f64")]
pub fn beta_from_slider(slider_t: f64) -> Result<f64, VuxError> {
    require_finite(slider_t)?;
    let t = slider_t.clamp(0.0, 1.0);
    Ok(DIFFUMINATION_BETA_MIN + t * (DIFFUMINATION_BETA_MAX - DIFFUMINATION_BETA_MIN))
}

/// Computes motion-clamped extinction coefficient `beta_eff(t, M)` (`R-02`).
///
/// Idempotent clamp: `Reduce`/`Still` compute `min(beta_raw, 0.6)` so reduced motion
/// retains a subtle depth cue (`beta > 0`) without ever strengthening attenuation.
#[cfg(feature = "f64")]
pub fn effective_beta(slider_t: f64, profile: MotionProfile) -> Result<f64, VuxError> {
    let raw = beta_from_slider(slider_t)?;
    Ok(match profile {
        MotionProfile::Full => raw,
        MotionProfile::Reduce | MotionProfile::Still => raw.min(DIFFUMINATION_BETA_STILL_CAP),
    })
}

/// Samples Beer-Lambert aerial perspective at depth `z` (`VUX-SPEC-06` §3.3).
///
/// Uses cancellation-free `expm1_f64` from `vux_math::det_f64` (zero OS `libm`).
#[cfg(feature = "f64")]
pub fn sample_diffumination(
    ed: &EffectiveDisplay,
    params: &DiffuminationParams,
    z: f64,
) -> Result<DiffuminationSample, VuxError> {
    ed.validate()?;
    params.validate()?;
    require_finite(z)?;

    let r_max = ed.r_max_ed()?;
    let beta_eff = effective_beta(params.slider_t, ed.motion_profile)?;
    let dist = abs_f64(z - params.focus_z);
    let out_of_scene_depth = dist > params.depth_extent;
    let delta = if out_of_scene_depth {
        1.0
    } else if dist == 0.0 {
        0.0
    } else {
        (dist / params.depth_extent).min(1.0)
    };

    if delta == 0.0 {
        return Ok(DiffuminationSample {
            delta: 0.0,
            beta_eff,
            alpha_air: 1.0,
            r_blur: 0.0,
            sigma_air: 1.0,
            out_of_scene_depth: false,
        });
    }

    let neg_x = -(beta_eff * delta);
    let alpha_air = exp_f64(neg_x);
    let one_minus_alpha = -expm1_f64(neg_x);
    let r_blur = r_max * one_minus_alpha;
    let sigma_air = 1.0 - DIFFUMINATION_SATURATION_KAPPA * one_minus_alpha;

    Ok(DiffuminationSample {
        delta,
        beta_eff,
        alpha_air,
        r_blur,
        sigma_air,
        out_of_scene_depth,
    })
}

/// Focus-invariant affine parallax scene parameters (`VUX-SPEC-06` §3.4).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParallaxParams {
    /// Focal plane Z coordinate (`default 0.0`).
    pub focus_z: f64,
    /// Camera-to-focus constant `z_c` in ED-units (`default 600.0`; requires `focus_z + z_c > 0`).
    pub camera_to_focus_zc: f64,
    /// Scene `parallaxGain` scalar `k` (`default 1.0`).
    pub gain: f64,
    /// Optional minimum scene depth `z_min` for worst-case `L-3003` nausea check.
    pub z_min: Option<f64>,
}

#[cfg(feature = "f64")]
impl Default for ParallaxParams {
    #[inline]
    fn default() -> Self {
        Self {
            focus_z: 0.0,
            camera_to_focus_zc: PARALLAX_DEFAULT_ZC,
            gain: PARALLAX_DEFAULT_GAIN,
            z_min: None,
        }
    }
}

#[cfg(feature = "f64")]
impl ParallaxParams {
    /// Validates finiteness and `focus_z + camera_to_focus_zc > 0` (`R-13` / `L-3004`).
    pub fn validate(&self) -> Result<(), VuxError> {
        require_finite(self.focus_z)?;
        require_finite(self.camera_to_focus_zc)?;
        require_finite(self.gain)?;
        if let Some(zm) = self.z_min {
            require_finite(zm)?;
        }
        let denom = self.focus_z + self.camera_to_focus_zc;
        if !denom.is_finite() || denom <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        Ok(())
    }
}

/// Parallax evaluation output (`VUX-SPEC-06` §3.4).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParallaxSample {
    /// Horizontal parallax offset in real ED-units (`-0.0` normalized to `0.0`).
    pub dx: f64,
    /// Vertical parallax offset in real ED-units (`-0.0` normalized to `0.0`).
    pub dy: f64,
    /// `true` iff worst-case or evaluated shift exceeds `200.0` ED-units (`L-3003` warn).
    pub excessive_parallax: bool,
}

/// Returns canonical motion-profile parallax scale (`ADR-15` / `CONTRA-01`).
///
/// - `Full`   => `1.0`
/// - `Reduce` => `0.3`
/// - `Still`  => `0.0`
#[cfg(feature = "f64")]
#[inline]
pub const fn motion_parallax_scale(profile: MotionProfile) -> f64 {
    match profile {
        MotionProfile::Full => 1.0,
        MotionProfile::Reduce => PARALLAX_REDUCE_SCALE,
        MotionProfile::Still => PARALLAX_STILL_SCALE,
    }
}

/// Computes focus-invariant affine parallax offset `Delta p(z, u, v)` (`VUX-SPEC-06` §3.4).
///
/// Rejects `z_f + z_c <= 0` (`L-3004`), caps `|u| <= W` and `|v| <= H`, enforces exact
/// `(0.0, 0.0)` at `z == focus_z` or `MotionProfile::Still`, and detects excessive shift
/// `> 200.0` ED-units (`L-3003`).
#[cfg(feature = "f64")]
pub fn compute_parallax(
    ed: &EffectiveDisplay,
    params: &ParallaxParams,
    z: f64,
    u: f64,
    v: f64,
) -> Result<ParallaxSample, VuxError> {
    ed.validate()?;
    params.validate()?;
    require_finite(z)?;
    require_finite(u)?;
    require_finite(v)?;

    let denom = params.focus_z + params.camera_to_focus_zc;
    let scale = motion_parallax_scale(ed.motion_profile);
    if scale == 0.0 {
        return Ok(ParallaxSample {
            dx: 0.0,
            dy: 0.0,
            excessive_parallax: false,
        });
    }
    let max_dim = ed.width.max(ed.height);

    let worst_case_excessive = match params.z_min {
        Some(zm) => {
            let max_shift = scale * abs_f64(params.gain) * abs_f64((params.focus_z - zm) / denom) * max_dim;
            max_shift > PARALLAX_EXCESSIVE_ED_LIMIT
        }
        None => false,
    };

    if z == params.focus_z {
        return Ok(ParallaxSample {
            dx: 0.0,
            dy: 0.0,
            excessive_parallax: worst_case_excessive,
        });
    }

    let uc = u.clamp(-ed.width, ed.width);
    let vc = v.clamp(-ed.height, ed.height);
    let coeff = scale * params.gain * ((params.focus_z - z) / denom);
    let dx = normalize_neg_zero(coeff * uc);
    let dy = normalize_neg_zero(coeff * vc);
    require_finite(dx)?;
    require_finite(dy)?;

    let node_excessive = abs_f64(dx).max(abs_f64(dy)) > PARALLAX_EXCESSIVE_ED_LIMIT;
    Ok(ParallaxSample {
        dx,
        dy,
        excessive_parallax: worst_case_excessive || node_excessive,
    })
}

// ============================================================================
// 4. Canonical Easing Classes & Uniform Cardinal Spline (`R-19`, §3.5)
// ============================================================================

/// Unit-interval Axiom E.1 easing families (`E(0) = 0`, `E(1) = 1` within `2^-45`).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EasingCurve {
    Linear,
    CubicInOut,
    /// OpenSpec `E.2.3`: `(1 - cos(pi * t)) / 2`.
    Cosine,
    /// OpenSpec `E.2.4`: `6t^5 - 15t^4 + 10t^3`.
    SmootherStep,
    /// OpenSpec `E.2.5`: zero-end-acceleration quintic Hermite with slopes `(m0, m1)`.
    QuinticHermite { m0: f64, m1: f64 },
    /// Overshoot easing (`s = 1.70158` default): endpoint-exact `E(0)=0, E(1)=1`.
    BackOut { overshoot: f64 },
    /// Damped elastic out easing: endpoint-exact `E(0)=0, E(1)=1`.
    ElasticOut,
}

/// Evaluates a canonical unit-interval easing curve (`VUX-SPEC-06` §3.5).
///
/// Rejects non-finite `t` (or non-finite curve parameters) and clamps `t` into `[0.0, 1.0]`.
#[cfg(feature = "f64")]
pub fn sample_easing(curve: EasingCurve, t: f64) -> Result<f64, VuxError> {
    require_finite(t)?;
    let u = t.clamp(0.0, 1.0);
    let out = match curve {
        EasingCurve::Linear => u,
        EasingCurve::CubicInOut => {
            if u < 0.5 {
                4.0 * u * u * u
            } else {
                let s = -2.0 * u + 2.0;
                1.0 - 0.5 * s * s * s
            }
        }
        EasingCurve::Cosine => {
            if u == 0.0 {
                0.0
            } else if u == 1.0 {
                1.0
            } else {
                0.5 * (1.0 - cos_f64(PI * u))
            }
        }
        EasingCurve::SmootherStep => u * u * u * (u * (6.0 * u - 15.0) + 10.0),
        EasingCurve::QuinticHermite { m0, m1 } => {
            require_finite(m0)?;
            require_finite(m1)?;
            let u2 = u * u;
            let u3 = u2 * u;
            let u4 = u3 * u;
            let u5 = u4 * u;
            let h01 = 10.0 * u3 - 15.0 * u4 + 6.0 * u5;
            let h10 = u - 6.0 * u3 + 8.0 * u4 - 3.0 * u5;
            let h11 = -4.0 * u3 + 7.0 * u4 - 3.0 * u5;
            h01 + m0 * h10 + m1 * h11
        }
        EasingCurve::BackOut { overshoot } => {
            require_finite(overshoot)?;
            let s = u - 1.0;
            1.0 + (overshoot + 1.0) * s * s * s + overshoot * s * s
        }
        EasingCurve::ElasticOut => {
            if u == 0.0 {
                0.0
            } else if u == 1.0 {
                1.0
            } else {
                let decay = pow_f64(2.0, -10.0 * u);
                let phase = (10.0 * u - 0.75) * (2.0 * PI / 3.0);
                decay * sin_f64(phase) + 1.0
            }
        }
    };
    require_finite(out)?;
    Ok(normalize_neg_zero(out))
}

/// Endpoint-pinned spring curves (`R-19b`: `E(0) = 0`, `E(1) := 1` by definition).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpringEasing {
    /// Critically damped spring (`zeta = 1.0`).
    Critical { omega0: f64, duration_s: f64 },
    /// Underdamped spring (`0 < zeta < 1`).
    Damped { omega0: f64, zeta: f64, duration_s: f64 },
}

/// Evaluates an endpoint-pinned spring easing via `vux_math::kinematics::spring_eval_f64`.
#[cfg(feature = "f64")]
pub fn sample_spring_easing(spring: SpringEasing, t: f64) -> Result<f64, VuxError> {
    require_finite(t)?;
    let (omega0, zeta, duration_s) = match spring {
        SpringEasing::Critical { omega0, duration_s } => (omega0, 1.0, duration_s),
        SpringEasing::Damped {
            omega0,
            zeta,
            duration_s,
        } => {
            require_finite(zeta)?;
            if zeta <= 0.0 || zeta >= 1.0 {
                return Err(VuxError::InvalidDimension);
            }
            (omega0, zeta, duration_s)
        }
    };
    require_finite(omega0)?;
    require_finite(duration_s)?;
    if omega0 <= 0.0 || duration_s <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }

    let u = t.clamp(0.0, 1.0);
    if u == 0.0 {
        return Ok(0.0);
    }
    if u == 1.0 {
        return Ok(1.0);
    }

    let params = SpringParams {
        omega0,
        zeta,
        eps_pos: 1.0e-4,
        eps_vel: 1.0e-4,
    };
    let init = SpringState::new(Vec3::new(-1.0, 0.0, 0.0), Vec3::ZERO);
    let state = spring_eval_f64(&params, &init, u * duration_s)?;
    let out = 1.0 + state.pos.x;
    require_finite(out)?;
    Ok(normalize_neg_zero(out))
}

/// Envelope / pulse curves (`R-19b`: `E(0) = 0` and `E(1) = 0`, exempt from Axiom E.1).
#[cfg(feature = "f64")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeCurve {
    /// Symmetric linear pulse `1 - |2t - 1|`.
    Triangle,
    /// Smooth half-sine pulse `sin(pi * t)`.
    HalfSine,
}

/// Evaluates a registered envelope curve on `t in [0, 1]`.
#[cfg(feature = "f64")]
pub fn sample_envelope(env: EnvelopeCurve, t: f64) -> Result<f64, VuxError> {
    require_finite(t)?;
    let u = t.clamp(0.0, 1.0);
    if u == 0.0 || u == 1.0 {
        return Ok(0.0);
    }
    let out = match env {
        EnvelopeCurve::Triangle => 1.0 - abs_f64(2.0 * u - 1.0),
        EnvelopeCurve::HalfSine => sin_f64(PI * u),
    };
    Ok(normalize_neg_zero(out))
}

/// Evaluates the scalar uniform cardinal spline with tension `alpha = 0.5` (`R-19a`).
///
/// Distinct from centripetal Catmull-Rom (`vux_math::curve::catmull_rom_centripetal`).
/// Interpolates `p1` at `u = 0` and `p2` at `u = 1` with `C^1` continuity.
#[cfg(feature = "f64")]
pub fn sample_uniform_cardinal_spline_f64(
    p0: f64,
    p1: f64,
    p2: f64,
    p3: f64,
    u: f64,
) -> Result<f64, VuxError> {
    require_finite(p0)?;
    require_finite(p1)?;
    require_finite(p2)?;
    require_finite(p3)?;
    require_finite(u)?;
    let t = u.clamp(0.0, 1.0);
    let t2 = t * t;
    let t3 = t2 * t;
    let c0 = 2.0 * p1;
    let c1 = -p0 + p2;
    let c2 = 2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3;
    let c3 = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let out = 0.5 * (c0 + c1 * t + c2 * t2 + c3 * t3);
    require_finite(out)?;
    Ok(normalize_neg_zero(out))
}

/// Evaluates the 3D uniform cardinal spline (`alpha = 0.5`, `R-19a`).
#[cfg(feature = "f64")]
pub fn sample_uniform_cardinal_spline_vec3(
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    u: f64,
) -> Result<Vec3, VuxError> {
    Ok(Vec3::new(
        sample_uniform_cardinal_spline_f64(p0.x, p1.x, p2.x, p3.x, u)?,
        sample_uniform_cardinal_spline_f64(p0.y, p1.y, p2.y, p3.y, u)?,
        sample_uniform_cardinal_spline_f64(p0.z, p1.z, p2.z, p3.z, u)?,
    ))
}

// ============================================================================
// 5. Deterministic `r3` Portable Parity Quantization (`R-12`, §4.3, `L-4006`)
// ============================================================================

/// Quantizes `x` to 3 decimal places using IEEE-754 ties-to-even (`r3`, `L-4006` on failure).
///
/// Rejects `NaN`, `±Inf`, and `|x| > R3_MAX_ABS` (`2^53 / 1000`, `DEF-S6-03`), and normalizes
/// `-0.0` to `+0.0`.
#[cfg(feature = "f64")]
pub fn quantize_r3(x: f64) -> Result<f64, VuxError> {
    require_finite(x)?;
    if abs_f64(x) > R3_MAX_ABS {
        return Err(VuxError::DomainOverflow);
    }
    let clean = normalize_neg_zero(x);
    let scaled = round_ties_even_f64(clean * 1000.0);
    Ok(normalize_neg_zero(scaled / 1000.0))
}

/// Formats `x` using exact `r3` rounding into a fixed `#![no_std]` stack buffer (`-?digits.ddd`).
#[cfg(feature = "f64")]
pub fn format_r3_buf(x: f64, buf: &mut [u8; 32]) -> Result<&str, VuxError> {
    require_finite(x)?;
    if abs_f64(x) > R3_MAX_ABS {
        return Err(VuxError::DomainOverflow);
    }
    let scaled_f = round_ties_even_f64(normalize_neg_zero(x) * 1000.0);
    let scaled = scaled_f as i64;
    let negative = scaled < 0;
    let mag = scaled.unsigned_abs();
    let int_part = mag / 1000;
    let frac_part = (mag % 1000) as u32;

    let mut tmp = [0u8; 24];
    let mut tlen = 0usize;
    let mut n = int_part;
    if n == 0 {
        tmp[0] = b'0';
        tlen = 1;
    } else {
        while n > 0 {
            tmp[tlen] = b'0' + (n % 10) as u8;
            tlen += 1;
            n /= 10;
        }
    }

    let mut pos = 0usize;
    if negative && mag > 0 {
        buf[pos] = b'-';
        pos += 1;
    }
    let mut i = tlen;
    while i > 0 {
        i -= 1;
        buf[pos] = tmp[i];
        pos += 1;
    }
    buf[pos] = b'.';
    buf[pos + 1] = b'0' + ((frac_part / 100) % 10) as u8;
    buf[pos + 2] = b'0' + ((frac_part / 10) % 10) as u8;
    buf[pos + 3] = b'0' + (frac_part % 10) as u8;
    pos += 4;

    core::str::from_utf8(&buf[..pos]).map_err(|_| VuxError::InvalidFormat)
}

/// Allocates a canonical `r3`-formatted string (`-?digits.ddd`, `L-4006` on failure).
#[cfg(all(feature = "alloc", feature = "f64"))]
pub fn format_r3(x: f64) -> Result<String, VuxError> {
    let mut buf = [0u8; 32];
    let s = format_r3_buf(x, &mut buf)?;
    Ok(String::from(s))
}
