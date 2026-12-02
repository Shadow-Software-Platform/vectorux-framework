//! Verification & adversarial tests for `vux_font::ellipsis` (`VUX-SPEC-06` §2 `R-07-FIX`, §4.2, `R-08`).

#![cfg(all(feature = "f64", feature = "alloc"))]

use vux_font::{
    DEFAULT_ELLIPSIS, EllipsisError, FontMetricSource, FontStyle, OverflowPolicy, VuxFontMetrics,
    glyph_count, grapheme_clusters, lookup_glyph_by_idx, measure_string_monotonic,
    rom_observed_max_advance_em, truncate_with_ellipsis, verify_metric_monotonicity,
    width_est_upper_bound,
};

struct AdversarialNegKernFont;

impl FontMetricSource for AdversarialNegKernFont {
    fn glyph_advance_ed(&self, ch: char) -> Result<f64, EllipsisError> {
        Ok(match ch {
            'i' => 2.0,
            '.' => 2.5,
            _ => 10.0,
        })
    }

    fn pair_kern_ed(&self, prev: char, next: char) -> Result<f64, EllipsisError> {
        // Passes legacy R-07 (all kerns <= 0), YET adv('i') + kern('T','i') = 2.0 - 3.0 = -1.0 < 0!
        Ok(if prev == 'T' && next == 'i' {
            -3.0
        } else {
            0.0
        })
    }
}

struct BoldPositiveKernFont;

impl FontMetricSource for BoldPositiveKernFont {
    fn glyph_advance_ed(&self, ch: char) -> Result<f64, EllipsisError> {
        Ok(match ch {
            '.' => 4.0,
            _ => 10.0,
        })
    }

    fn pair_kern_ed(&self, prev: char, next: char) -> Result<f64, EllipsisError> {
        // Positive kern (+1.0) preserves adv(b) + kern(a,b) = 11.0 >= 0.
        Ok(if prev == 'A' && next == 'V' {
            1.0
        } else {
            0.0
        })
    }
}

#[test]
fn r07_fix_rejects_negative_kern_violation_and_accepts_vux_font_bold_positive_kerns() {
    // 1. Adversarial negative-kern font passes legacy kern<=0 check, MUST fail L-2002!
    let neg = AdversarialNegKernFont;
    assert_eq!(
        verify_metric_monotonicity(&neg, &['T', 'i', '.'], false),
        Err(EllipsisError::MonotonicityViolation)
    );
    assert_eq!(EllipsisError::MonotonicityViolation.diag_code(), Some("L-2002"));
    assert_eq!(
        truncate_with_ellipsis("Tiabcdef", 20.0, OverflowPolicy::Ellipsis, &neg),
        Err(EllipsisError::MonotonicityViolation)
    );

    // 2. Positive-kern font passes R-07-FIX (L-2002), while optional legacy strict check emits L-2001.
    let pos = BoldPositiveKernFont;
    assert_eq!(verify_metric_monotonicity(&pos, &['A', 'V', '.'], false), Ok(()));
    assert_eq!(
        verify_metric_monotonicity(&pos, &['A', 'V', '.'], true),
        Err(EllipsisError::LegacyPositivePairKern)
    );
    assert_eq!(EllipsisError::LegacyPositivePairKern.diag_code(), Some("L-2001"));

    // 3. Real vux-font at bold weight 900:
    //    (a) Raw optical kerning proves our mathematical R-07 critique on real glyph pair ('L', '\'')!
    let bold_style = FontStyle {
        weight: 900,
        ..FontStyle::default()
    };
    let vux_bold_raw = VuxFontMetrics::new_raw(bold_style, 16.0).unwrap();
    assert_eq!(
        verify_metric_monotonicity(&vux_bold_raw, &['L', '\''], false),
        Err(EllipsisError::MonotonicityViolation),
        "raw ('L', '\\'') negative optical tuck must trigger L-2002"
    );

    //    (b) Monotonic-clamped VuxFontMetrics::new passes L-2002 across ALL 95x95 = 9,025 ASCII pairs!
    let vux_bold = VuxFontMetrics::new(bold_style, 16.0).unwrap();
    let sample_chars: Vec<char> = (' '..='~').collect();
    assert_eq!(verify_metric_monotonicity(&vux_bold, &sample_chars, false), Ok(()));
}

#[test]
fn ellipsis_binary_search_matches_bruteforce_oracle_across_scripts_and_bold_weights() {
    let strings = [
        "VectorUX Analytical Precision Engine",
        "AVAVAVAVAVAVAVAVAVAV",
        "e\u{0301}a\u{0300}o\u{0302}u\u{0308} combining clusters stay intact!",
        "Hello שלום العربية 日本語 2026",
        "W",
        "",
    ];

    for weight in [400u16, 900u16] {
        let style = FontStyle {
            weight,
            ..FontStyle::default()
        };
        let metrics = VuxFontMetrics::new(style, 16.0).unwrap();
        let w_ell = measure_string_monotonic(DEFAULT_ELLIPSIS, &metrics).unwrap();

        for &s in &strings {
            let full_w = measure_string_monotonic(s, &metrics).unwrap();
            let clusters: Vec<_> = grapheme_clusters(s).collect();
            let n = clusters.len();

            // Sweep budgets from 0 up to full_w + 10 in deterministic steps.
            for step in 0..=24 {
                let budget = (full_w + 12.0) * (step as f64) / 24.0;
                let res =
                    truncate_with_ellipsis(s, budget, OverflowPolicy::Ellipsis, &metrics).unwrap();

                assert!(
                    res.measured_width_ed <= budget + 1.0e-12,
                    "overflow for weight={weight} s={s:?} budget={budget}: got {}",
                    res.measured_width_ed
                );

                // Verify logarithmic probe cap: <= ceil(log2(n+1)) + 1.
                let max_probes = if n == 0 {
                    0
                } else {
                    (usize::BITS - n.leading_zeros()) as usize + 1
                };
                assert!(res.binary_search_probes <= max_probes);

                // Brute-force linear oracle over grapheme boundaries!
                if full_w <= budget {
                    assert!(!res.truncated);
                    assert_eq!(res.text, s);
                    assert_eq!(res.retained_graphemes, n);
                } else if w_ell > budget {
                    assert!(res.truncated);
                    assert!(res.text.is_empty());
                    assert_eq!(res.retained_graphemes, 0);
                } else {
                    let mut oracle_k = 0usize;
                    let mut byte_end = 0usize;
                    for (idx, cl) in clusters.iter().enumerate() {
                        byte_end += cl.slice.len();
                        let w_pref = measure_string_monotonic(&s[..byte_end], &metrics).unwrap();
                        if w_pref + w_ell <= budget {
                            oracle_k = idx + 1;
                        }
                    }
                    assert!(res.truncated);
                    assert_eq!(
                        res.retained_graphemes, oracle_k,
                        "binary search != brute-force oracle for weight={weight} s={s:?} budget={budget}"
                    );
                    assert!(res.text.ends_with(DEFAULT_ELLIPSIS));
                }
            }
        }
    }

    // OverflowPolicy::Error returns L-1002 when text exceeds budget.
    let m = VuxFontMetrics::new(FontStyle::default(), 16.0).unwrap();
    assert_eq!(
        truncate_with_ellipsis("Overflow Error Test", 20.0, OverflowPolicy::Error, &m),
        Err(EllipsisError::TextDoesNotFit)
    );
    assert_eq!(EllipsisError::TextDoesNotFit.diag_code(), Some("L-1002"));
}

#[test]
fn r08_width_est_is_true_upper_bound_across_all_486_glyphs_and_weights() {
    let total = glyph_count();
    assert!(total >= 455);

    for weight in [100u16, 400, 700, 900] {
        let style = FontStyle {
            weight,
            tracking: 0.02,
            ..FontStyle::default()
        };
        let metrics = VuxFontMetrics::new(style, 20.0).unwrap();
        let dyn_max = rom_observed_max_advance_em(&style);
        assert!(dyn_max > 0.5 && dyn_max < 1.5);

        // Verify EVERY SINGLE glyph in the 486-glyph ROM individually & repeated!
        for idx in 0..(total as u16) {
            let (cp, meta, _) = lookup_glyph_by_idx(idx);
            if meta.is_combining() {
                continue;
            }
            if let Some(ch) = char::from_u32(cp as u32) {
                let mut s = String::new();
                for _ in 0..5 {
                    s.push(ch);
                }
                let exact = measure_string_monotonic(&s, &metrics).unwrap();
                let est = width_est_upper_bound(&s, 20.0, style.tracking).unwrap();
                assert!(
                    est + 1.0e-9 >= exact,
                    "R-08 VIOLATION! U+{cp:04X} weight={weight}: est={est} < exact={exact}"
                );
            }
        }
    }
}
