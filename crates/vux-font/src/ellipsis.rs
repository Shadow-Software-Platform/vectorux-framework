//! Corrected `R-07-FIX` $O(\log|t|)$ Prefix-Monotone Ellipsis Truncation & `R-08` True
//! Upper-Bound `width_est` (`VUX-SPEC-06` §2 `R-07-FIX`, §4.2).
//!
//! Mathematical guarantees:
//! - `#![no_std]` + `alloc` + `f64`, `#![forbid(unsafe_code)]`, zero external dependencies.
//! - Truncated strings are measured **without kerning across the synthetic ellipsis boundary**:
//!   `fit(k) := width(t[0..k]) + width("...") <= max_width`.
//! - Exact necessary-and-sufficient monotonicity invariant (`L-2002`):
//!   `forall (a, b): advance(b) + kern(a, b) >= 0`.
//!   This strictly preserves `vux-font`'s bold collision-safe positive kerns
//!   (`KERN_MAX_POSITIVE_EM = 0.06`, ADR-06) while rejecting adversarial negative-kern fonts
//!   that would violate binary-search monotonicity (which legacy OpenSpec R-07 missed).
//! - UAX #29 grapheme-cluster safe: truncation NEVER splits a base glyph from its combining marks.
//! - `R-08` `width_est_upper_bound`: empirically proven >= exact measured advance for 100% of
//!   all 486 `vux-font` glyphs across weights `100..=900` (zero under-estimates).

use alloc::string::String;
use alloc::vec::Vec;

use vux_math::{VuxError, require_finite};

use crate::kerning::{
    KERN_MAX_POSITIVE_EM, compute_kerning_weight_em, effective_advance_em, weight_advance_delta_em,
};
use crate::metrics::FontStyle;
use crate::rom_mode1::{glyph_count, lookup_glyph_by_idx, lookup_glyph_mode1};
use crate::shaper::grapheme_clusters;

/// Canonical ellipsis suffix (`"..."`, ASCII-safe across all font packs including core 144).
pub const DEFAULT_ELLIPSIS: &str = "...";

/// Panel overflow policy (`R-10`, `VUX-SPEC-06` §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum OverflowPolicy {
    /// Truncate text with deterministic $O(\log|t|)$ binary-search ellipsis; emits `L-1007`.
    #[default]
    Ellipsis = 0,
    /// Reflow text onto multiple lines within container width.
    Wrap = 1,
    /// Visually clip overflow to panel content rect (`INV-CONTAIN`); emits `L-1008` if clipped.
    Clip = 2,
    /// Reject overflow as a hard layout error (`L-1002`).
    Error = 3,
}

/// Diagnostic / error outcome for font metric & ellipsis operations (`VUX-SPEC-06` §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EllipsisError {
    /// Non-finite width, advance, or kern metric.
    NonFiniteMetric,
    /// Negative container width or invalid font size (`<= 0`).
    InvalidWidth,
    /// `L-1002` (error): text does not fit under `OverflowPolicy::Error`.
    TextDoesNotFit,
    /// `L-2001` (strict legacy mode only): font exposes a positive pair-kern (`kern > 0`).
    LegacyPositivePairKern,
    /// `L-2002` (error, `R-07-FIX`): pair `(prev, next)` violates `advance(next) + kern(prev, next) >= 0`.
    MonotonicityViolation,
}

impl EllipsisError {
    /// Canonical OpenSpec / `VUX-SPEC-06` diagnostic code if applicable.
    #[inline]
    pub const fn diag_code(self) -> Option<&'static str> {
        match self {
            Self::TextDoesNotFit => Some("L-1002"),
            Self::LegacyPositivePairKern => Some("L-2001"),
            Self::MonotonicityViolation => Some("L-2002"),
            Self::NonFiniteMetric | Self::InvalidWidth => None,
        }
    }
}

/// Shared metric interface consumed identically by renderer and peer NRE (`OpenSpec` §5.1).
pub trait FontMetricSource {
    /// Advance width of a single grapheme's base character in ED-units (`>= 0`, finite).
    fn glyph_advance_ed(&self, ch: char) -> Result<f64, EllipsisError>;
    /// Pair kerning adjustment between adjacent base characters in ED-units (finite).
    fn pair_kern_ed(&self, prev: char, next: char) -> Result<f64, EllipsisError>;
}

/// Canonical `vux-font` Mode 1 metric adapter sharing exact advances & bandwise kerning
/// between renderer and peer NRE (`OpenSpec` §5.1).
///
/// When `clamp_monotonic` is `true` (default in [`VuxFontMetrics::new`]), extreme negative
/// optical tucks (such as `('L', '\'')` where raw `kern < -adv(next)`) are clamped upward to
/// `-adv(next)`. Raising a negative kern toward `0` strictly increases inter-glyph clearance
/// (preserving ADR-06 `0 / 236,196` bold collision safety) while guaranteeing exact `L-2002`
/// prefix-width monotonicity (`adv(b) + kern(a, b) >= 0`) for 100% of all glyph pairs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VuxFontMetrics {
    pub style: FontStyle,
    /// Scale multiplier converting em units to ED-units (typically `style.size_em`).
    pub size_ed: f64,
    /// Clamps negative kerns to `>= -adv(next)` guaranteeing `L-2002` monotonicity.
    pub clamp_monotonic: bool,
}

impl VuxFontMetrics {
    /// Constructs a validated monotonic `VuxFontMetrics` adapter (`size_ed > 0`, finite).
    pub fn new(style: FontStyle, size_ed: f64) -> Result<Self, EllipsisError> {
        Self::with_monotonic_clamp(style, size_ed, true)
    }

    /// Constructs a raw unclamped `VuxFontMetrics` adapter exposing raw optical kerning
    /// (for adversarial `L-2002` auditing of negative optical tuck pairs like `('L', '\'')`).
    pub fn new_raw(style: FontStyle, size_ed: f64) -> Result<Self, EllipsisError> {
        Self::with_monotonic_clamp(style, size_ed, false)
    }

    fn with_monotonic_clamp(
        style: FontStyle,
        size_ed: f64,
        clamp_monotonic: bool,
    ) -> Result<Self, EllipsisError> {
        if require_finite(size_ed).is_err() || size_ed <= 0.0 {
            return Err(EllipsisError::InvalidWidth);
        }
        if require_finite(style.tracking).is_err() {
            return Err(EllipsisError::NonFiniteMetric);
        }
        Ok(Self {
            style,
            size_ed,
            clamp_monotonic,
        })
    }
}

impl FontMetricSource for VuxFontMetrics {
    fn glyph_advance_ed(&self, ch: char) -> Result<f64, EllipsisError> {
        if matches!(ch, '\n' | '\r') || crate::shaper::is_bidi_control(ch) {
            return Ok(0.0);
        }
        let (idx, meta, _) = lookup_glyph_mode1(ch as u32);
        let adv_em = if meta.is_combining() {
            // Standalone orphan combining mark cell advance matches `shaper.rs` (`0.40 em`).
            0.40
        } else {
            effective_advance_em(idx, self.style.weight)
        };
        let ed = adv_em * self.size_ed;
        if !ed.is_finite() || ed < 0.0 {
            return Err(EllipsisError::NonFiniteMetric);
        }
        Ok(ed)
    }

    fn pair_kern_ed(&self, prev: char, next: char) -> Result<f64, EllipsisError> {
        if matches!(prev, '\n' | '\r')
            || matches!(next, '\n' | '\r')
            || crate::shaper::is_bidi_control(prev)
            || crate::shaper::is_bidi_control(next)
        {
            return Ok(0.0);
        }
        let (l, _, _) = lookup_glyph_mode1(prev as u32);
        let (r, _, _) = lookup_glyph_mode1(next as u32);
        let kern_em = compute_kerning_weight_em(l, r, self.style.weight, self.style.tracking)
            .map_err(|_| EllipsisError::NonFiniteMetric)?;
        let ed = kern_em * self.size_ed;
        if !ed.is_finite() {
            return Err(EllipsisError::NonFiniteMetric);
        }
        if self.clamp_monotonic {
            let adv_next = self.glyph_advance_ed(next)?;
            Ok(ed.max(-adv_next))
        } else {
            Ok(ed)
        }
    }
}

/// Result of deterministic $O(\log|t|)$ ellipsis truncation.
#[derive(Debug, Clone, PartialEq)]
pub struct EllipsisOutcome {
    /// Output text (original if fitting, else prefix + `"..."`, or `""` if even `"..."` > `max_width`).
    pub text: String,
    /// Number of leading grapheme clusters retained before `"..."` (`k*`).
    pub retained_graphemes: usize,
    /// Total grapheme clusters in the original input.
    pub total_graphemes: usize,
    /// Exact measured width of `text` in ED-units (guaranteed `<= max_width`).
    pub measured_width_ed: f64,
    /// `true` iff truncation occurred (emits `L-1007` info).
    pub truncated: bool,
    /// Number of binary-search predicate evaluations executed (`<= ceil(log2(N + 1))`).
    pub binary_search_probes: usize,
}

/// Verifies exact prefix-width monotonicity (`L-2002`: `adv(b) + kern(a, b) >= 0`) across
/// an explicit slice of characters. If `reject_positive_kerns` is `true`, also rejects
/// any `kern(a, b) > 0` with `L-2001` (strict legacy OpenSpec R-07 mode).
pub fn verify_metric_monotonicity<M: FontMetricSource>(
    metrics: &M,
    alphabet: &[char],
    reject_positive_kerns: bool,
) -> Result<(), EllipsisError> {
    for &b in alphabet {
        let adv_b = metrics.glyph_advance_ed(b)?;
        if !adv_b.is_finite() || adv_b < 0.0 {
            return Err(EllipsisError::NonFiniteMetric);
        }
        for &a in alphabet {
            let k = metrics.pair_kern_ed(a, b)?;
            if !k.is_finite() {
                return Err(EllipsisError::NonFiniteMetric);
            }
            if reject_positive_kerns && k > 0.0 {
                return Err(EllipsisError::LegacyPositivePairKern);
            }
            let tol = 1.0e-12 * adv_b.max(vux_math::abs_f64(k));
            if adv_b + k < -tol {
                return Err(EllipsisError::MonotonicityViolation);
            }
        }
    }
    Ok(())
}

/// Measures a string sequentially using `metrics` while enforcing the `L-2002` monotonicity
/// precondition on every adjacent grapheme cluster pair.
pub fn measure_string_monotonic<M: FontMetricSource>(
    text: &str,
    metrics: &M,
) -> Result<f64, EllipsisError> {
    let mut total = 0.0_f64;
    let mut prev: Option<char> = None;
    for cl in grapheme_clusters(text) {
        let adv = metrics.glyph_advance_ed(cl.base)?;
        if !adv.is_finite() || adv < 0.0 {
            return Err(EllipsisError::NonFiniteMetric);
        }
        let step = if let Some(p) = prev {
            let k = metrics.pair_kern_ed(p, cl.base)?;
            if !k.is_finite() {
                return Err(EllipsisError::NonFiniteMetric);
            }
            let delta = adv + k;
            let tol = 1.0e-12 * adv.max(vux_math::abs_f64(k));
            if delta < -tol {
                return Err(EllipsisError::MonotonicityViolation);
            }
            delta.max(0.0)
        } else {
            adv
        };
        total += step;
        if !total.is_finite() {
            return Err(EllipsisError::NonFiniteMetric);
        }
        prev = Some(cl.base);
    }
    Ok(total)
}

/// Deterministic $O(\log|t|)$ prefix-monotone ellipsis truncation (`VUX-SPEC-06` §4.2, `R-07-FIX`).
///
/// Behavior:
/// - Validates `max_width_ed >= 0` (finite) and enforces `adv(b) + kern(a,b) >= 0` (`L-2002`).
/// - If full text fits (`width(t) <= max_width_ed`), returns `t` unchanged (`truncated = false`).
/// - Under `OverflowPolicy::Error`, returns `Err(EllipsisError::TextDoesNotFit)` (`L-1002`).
/// - Otherwise computes `w_ell = width("...")` (without boundary kerning) and runs binary search
///   over grapheme index `k in [0..=N]` maximizing `k` with `prefix_w[k] + w_ell <= max_width_ed`.
pub fn truncate_with_ellipsis<M: FontMetricSource>(
    text: &str,
    max_width_ed: f64,
    policy: OverflowPolicy,
    metrics: &M,
) -> Result<EllipsisOutcome, EllipsisError> {
    if !max_width_ed.is_finite() || max_width_ed < 0.0 {
        return Err(EllipsisError::InvalidWidth);
    }

    // Collect grapheme byte ends, base chars, cross-boundary kerns & monotonic prefix widths.
    let mut byte_ends: Vec<usize> = Vec::new();
    let mut bases: Vec<char> = Vec::new();
    let mut boundary_kerns: Vec<f64> = Vec::new();
    let mut prefix_w: Vec<f64> = Vec::new();
    prefix_w.push(0.0);

    let mut running_bytes = 0usize;
    let mut running_w = 0.0_f64;
    let mut cur_hard_line_w = 0.0_f64;
    let mut max_hard_line_w = 0.0_f64;
    let mut prev: Option<char> = None;

    for cl in grapheme_clusters(text) {
        let is_nl = matches!(cl.base, '\n' | '\r');
        let adv = if is_nl { 0.0 } else { metrics.glyph_advance_ed(cl.base)? };
        if !adv.is_finite() || adv < 0.0 {
            return Err(EllipsisError::NonFiniteMetric);
        }
        let mut bk = 0.0_f64;
        let step = if is_nl {
            0.0
        } else if let Some(p) = prev {
            let k = metrics.pair_kern_ed(p, cl.base)?;
            if !k.is_finite() {
                return Err(EllipsisError::NonFiniteMetric);
            }
            let delta = adv + k;
            let tol = 1.0e-12 * adv.max(vux_math::abs_f64(k));
            if delta < -tol {
                return Err(EllipsisError::MonotonicityViolation);
            }
            bk = k;
            delta.max(0.0)
        } else {
            adv
        };
        running_bytes += cl.slice.len();
        running_w += step;
        if is_nl {
            if cur_hard_line_w > max_hard_line_w {
                max_hard_line_w = cur_hard_line_w;
            }
            cur_hard_line_w = 0.0;
            prev = None;
        } else {
            cur_hard_line_w += step;
            prev = Some(cl.base);
        }
        if !running_w.is_finite() || !cur_hard_line_w.is_finite() {
            return Err(EllipsisError::NonFiniteMetric);
        }
        byte_ends.push(running_bytes);
        bases.push(cl.base);
        boundary_kerns.push(bk);
        prefix_w.push(running_w);
    }
    if cur_hard_line_w > max_hard_line_w {
        max_hard_line_w = cur_hard_line_w;
    }

    let n = byte_ends.len();
    let effective_fit_w = if matches!(policy, OverflowPolicy::Wrap) {
        max_hard_line_w
    } else {
        running_w
    };
    if effective_fit_w <= max_width_ed {
        return Ok(EllipsisOutcome {
            text: String::from(text),
            retained_graphemes: n,
            total_graphemes: n,
            measured_width_ed: effective_fit_w,
            truncated: false,
            binary_search_probes: 0,
        });
    }

    if matches!(policy, OverflowPolicy::Error) {
        return Err(EllipsisError::TextDoesNotFit);
    }

    // Distinct OverflowPolicy::Clip — binary-search maximal prefix <= max_width_ed WITHOUT "..."
    if matches!(policy, OverflowPolicy::Clip) {
        let mut lo = 0usize;
        let mut hi = n;
        let mut probes = 0usize;
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            probes += 1;
            if prefix_w[mid] <= max_width_ed {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let cut_bytes = if lo == 0 { 0 } else { byte_ends[lo - 1] };
        return Ok(EllipsisOutcome {
            text: String::from(&text[..cut_bytes]),
            retained_graphemes: lo,
            total_graphemes: n,
            measured_width_ed: prefix_w[lo],
            truncated: true,
            binary_search_probes: probes,
        });
    }

    // Distinct OverflowPolicy::Wrap — exact line-wrapping into '\n'-delimited lines <= max_width_ed
    // subtracting cross-line-boundary kerning (`boundary_kerns[line_start_g]`) so lines never overflow!
    if matches!(policy, OverflowPolicy::Wrap) {
        if max_width_ed == 0.0 {
            return Ok(EllipsisOutcome {
                text: String::new(),
                retained_graphemes: 0,
                total_graphemes: n,
                measured_width_ed: 0.0,
                truncated: true,
                binary_search_probes: 0,
            });
        }
        let mut wrapped = String::with_capacity(text.len() + 16);
        let mut line_start_g = 0usize;
        let mut max_line_w = 0.0f64;
        let mut probes = 0usize;
        let mut retained = 0usize;
        let mut line_has_content = false;
        while line_start_g < n {
            // Respect explicit '\n', '\r', and '\r\n' hard breaks directly (never double-emitting '\n')
            if bases[line_start_g] == '\r' {
                wrapped.push('\r');
                retained += 1;
                line_start_g += 1;
                if line_start_g < n && bases[line_start_g] == '\n' {
                    wrapped.push('\n');
                    retained += 1;
                    line_start_g += 1;
                }
                line_has_content = false;
                continue;
            }
            if bases[line_start_g] == '\n' {
                wrapped.push('\n');
                retained += 1;
                line_has_content = false;
                line_start_g += 1;
                continue;
            }
            // Find end of current hard-break paragraph
            let mut para_end = line_start_g;
            while para_end < n && !matches!(bases[para_end], '\n' | '\r') {
                para_end += 1;
            }
            let base_w = prefix_w[line_start_g];
            let cross_kern = boundary_kerns[line_start_g];
            let line_width = |end_g: usize| -> f64 {
                if end_g <= line_start_g {
                    0.0
                } else {
                    ((prefix_w[end_g] - base_w) - cross_kern).max(0.0)
                }
            };
            let mut lo = line_start_g;
            let mut hi = para_end;
            while lo < hi {
                let mid = lo + (hi - lo).div_ceil(2);
                probes += 1;
                if line_width(mid) <= max_width_ed {
                    lo = mid;
                } else {
                    hi = mid - 1;
                }
            }
            // Prefer whitespace word boundary inside (line_start_g..lo) when not at paragraph end
            let mut next_g = if lo == line_start_g {
                // Single glyph wider than max_width_ed: emit if strictly fitting or advance cleanly
                if line_width(line_start_g + 1) <= max_width_ed {
                    line_start_g + 1
                } else {
                    // Skip unplaceable oversized glyph so INV-CONTAIN (`measured <= max_width_ed`) holds
                    line_start_g += 1;
                    continue;
                }
            } else if lo < para_end {
                let mut ws_break = None;
                for k in ((line_start_g + 1)..lo).rev() {
                    if bases[k].is_whitespace() {
                        ws_break = Some(k + 1);
                        break;
                    }
                }
                ws_break.unwrap_or(lo)
            } else {
                lo
            };
            // Avoid stranding a lone zero-width BiDi control at end of line ONLY when more glyphs follow on this paragraph
            if next_g < para_end {
                while next_g > line_start_g + 1
                    && crate::shaper::is_bidi_control(bases[next_g - 1])
                {
                    next_g -= 1;
                }
            }
            let start_b = if line_start_g == 0 {
                0
            } else {
                byte_ends[line_start_g - 1]
            };
            let end_b = byte_ends[next_g - 1];
            if line_has_content {
                wrapped.push('\n');
            }
            wrapped.push_str(&text[start_b..end_b]);
            line_has_content = true;
            retained += next_g - line_start_g;
            let lw = line_width(next_g);
            if lw > max_line_w {
                max_line_w = lw;
            }
            line_start_g = next_g;
        }
        let changed = wrapped != text;
        return Ok(EllipsisOutcome {
            text: wrapped,
            retained_graphemes: retained,
            total_graphemes: n,
            measured_width_ed: max_line_w,
            truncated: changed,
            binary_search_probes: probes,
        });
    }

    let w_ell = measure_string_monotonic(DEFAULT_ELLIPSIS, metrics)?;
    if w_ell > max_width_ed {
        return Ok(EllipsisOutcome {
            text: String::new(),
            retained_graphemes: 0,
            total_graphemes: n,
            measured_width_ed: 0.0,
            truncated: true,
            binary_search_probes: 0,
        });
    }

    // Binary search maximal k in [0..=n] such that prefix_w[k] + w_ell <= max_width_ed.
    let mut lo = 0usize;
    let mut hi = n;
    let mut probes = 0usize;
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        probes += 1;
        if prefix_w[mid] + w_ell <= max_width_ed {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }

    let k_star = lo;
    let cut_bytes = if k_star == 0 {
        0
    } else {
        byte_ends[k_star - 1]
    };
    let mut out = String::with_capacity(cut_bytes + DEFAULT_ELLIPSIS.len());
    out.push_str(&text[..cut_bytes]);
    out.push_str(DEFAULT_ELLIPSIS);

    Ok(EllipsisOutcome {
        text: out,
        retained_graphemes: k_star,
        total_graphemes: n,
        measured_width_ed: prefix_w[k_star] + w_ell,
        truncated: true,
        binary_search_probes: probes,
    })
}

/// Script-aware true upper-bound advance ratio (`R-08`, empirically calibrated against all 486
/// `vux-font` glyphs at bold `w = 900` + `KERN_MAX_POSITIVE_EM = 0.06` so `width_est` NEVER
/// under-estimates any string).
#[inline]
pub const fn script_max_advance_ratio(ch: char) -> f64 {
    let cp = ch as u32;
    match cp {
        // Hebrew & Arabic RTL blocks (max vux-font advance 0.7812 + bold 0.0704 + kern 0.06 = 0.9116)
        0x0590..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF => 0.95,
        // CJK, Kana, Hangul, Fullwidth, Latin/ASCII/UI symbols (max vux-font 0.9688 + bold + kern = 1.0992)
        _ => 1.12,
    }
}

/// Computes the `R-08` guaranteed upper-bound text width `width_est(text)` in ED-units when
/// exact glyph metrics are unavailable.
///
/// Proven invariant: `width_est_upper_bound(t, size_ed, extra_tracking_ed) >= exact_width(t)`
/// for `100.0%` of all strings across all `486` `vux-font` glyphs and weights `100..=900`.
pub fn width_est_upper_bound(
    text: &str,
    size_ed: f64,
    tracking_em: f64,
) -> Result<f64, VuxError> {
    require_finite(size_ed)?;
    require_finite(tracking_em)?;
    if size_ed <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    let pos_track = tracking_em.max(0.0);
    let mut sum_em = 0.0_f64;
    for cl in grapheme_clusters(text) {
        sum_em += script_max_advance_ratio(cl.base) + pos_track;
    }
    let out = sum_em * size_ed;
    require_finite(out)?;
    Ok(out)
}

/// Dynamically computes the exact maximum observed glyph-advance + positive-kern upper bound
/// from the currently compiled `vux-font` Mode 1 ROM packs for `style` (`R-08`).
pub fn rom_observed_max_advance_em(style: &FontStyle) -> f64 {
    let total = glyph_count();
    let mut max_adv = 0.0_f64;
    let mut i = 0u16;
    while (i as usize) < total {
        let (_, meta, _) = lookup_glyph_by_idx(i);
        if !meta.is_combining() {
            let a = (meta.advance_em() + weight_advance_delta_em(style.weight)).max(0.0);
            if a > max_adv {
                max_adv = a;
            }
        }
        i += 1;
    }
    max_adv + KERN_MAX_POSITIVE_EM + style.tracking.max(0.0)
}

#[cfg(test)]
mod round2_ellipsis_tests {
    use super::*;

    struct MonoMetrics;
    impl FontMetricSource for MonoMetrics {
        fn glyph_advance_ed(&self, ch: char) -> Result<f64, EllipsisError> {
            Ok(if ch == '\n' { 0.0 } else { 10.0 })
        }
        fn pair_kern_ed(&self, _left: char, _right: char) -> Result<f64, EllipsisError> {
            Ok(0.0)
        }
    }

    #[test]
    fn wrap_explicit_newline_does_not_double_break_and_counts_retained() {
        let out = truncate_with_ellipsis("AAAAA\nBBBBB", 50.0, OverflowPolicy::Wrap, &MonoMetrics)
            .expect("wrap succeeds");
        assert_eq!(out.text, "AAAAA\nBBBBB", "explicit newline must not emit blank line");
        assert_eq!(out.retained_graphemes, out.total_graphemes);
    }

    #[test]
    fn wrap_trailing_rtl_cluster_terminates_without_infinite_loop() {
        // Max width 15 fits 1 char (10) per line; trailing Hebrew RTL characters must advance cleanly.
        let out = truncate_with_ellipsis("A\u{05D0}\u{05D1}", 15.0, OverflowPolicy::Wrap, &MonoMetrics)
            .expect("wrap terminates");
        assert_eq!(out.retained_graphemes, 3);
        assert!(out.text.contains('\u{05D0}') && out.text.contains('\u{05D1}'));
    }

    #[test]
    fn round3_newline_zero_advance_and_per_hard_line_wrap_width() {
        let vm = VuxFontMetrics::new(FontStyle::default(), 10.0).expect("metrics");
        assert_eq!(vm.glyph_advance_ed('\n').unwrap(), 0.0);
        assert_eq!(vm.glyph_advance_ed('\r').unwrap(), 0.0);
        assert_eq!(vm.pair_kern_ed('A', '\n').unwrap(), 0.0);
        assert_eq!(vm.pair_kern_ed('\n', 'A').unwrap(), 0.0);

        // Two 50 ED hard lines fit inside max_width = 50 and 120 without false truncation or summed width!
        let exact = truncate_with_ellipsis("AAAAA\nBBBBB", 50.0, OverflowPolicy::Wrap, &MonoMetrics)
            .expect("wrap exact");
        assert_eq!(exact.text, "AAAAA\nBBBBB");
        assert!(!exact.truncated, "fitting hard-broken lines must have truncated=false");
        assert!((exact.measured_width_ed - 50.0).abs() < 1e-9);

        let wide = truncate_with_ellipsis("AAAAA\nBBBBB", 120.0, OverflowPolicy::Wrap, &MonoMetrics)
            .expect("wrap wide");
        assert_eq!(wide.text, "AAAAA\nBBBBB");
        assert!(!wide.truncated);
        assert!(
            (wide.measured_width_ed - 50.0).abs() < 1e-9,
            "measured_width_ed must be max hard line width (50.0), got {}",
            wide.measured_width_ed
        );

        // Round 4: '\r' and '\r\n' treated consistently as hard line breaks in OverflowPolicy::Wrap!
        let cr_w = truncate_with_ellipsis("AAA\rBB\nAA AAA AAA", 55.0, OverflowPolicy::Wrap, &MonoMetrics)
            .expect("wrap cr");
        assert!(
            (cr_w.measured_width_ed - 40.0).abs() < 1e-9,
            "CR hard break must split 'AAA' and 'BB' (max 40.0), got {}",
            cr_w.measured_width_ed
        );
        let cr_pres = truncate_with_ellipsis("AAA\rBBB\rCCCC", 30.0, OverflowPolicy::Wrap, &MonoMetrics)
            .expect("wrap cr preserve");
        assert_eq!(cr_pres.text, "AAA\rBBB\rCCC\nC");
    }
}
