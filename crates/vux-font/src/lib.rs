//! `vux-font` — Layer 1 Zero-Bitmap Dual-Mode Analytical Vector Font Engine.
//!
//! Architectural guarantees (`VUX-SPEC-01` §5, `VUX-SPEC-03` §3.2):
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - Zero third-party dependencies (`vux-math` + `core` / optional `alloc` only).
//! - Zero bitmap or OS font dependencies; 100% analytical parametric splines + Minkowski SDF
//!   centerlines (Mode 1) and Multi-Master closed quadratic Bézier outlines (Mode 2).
//! - Under `--no-default-features --features font-core-ascii-ui`, compiles cleanly on bare-metal
//!   ARMv6-M (`thumbv6m-none-eabi`) with ZERO floating-point instructions, ZERO heap allocations,
//!   and `<= 10 KB` static ROM.

#![no_std]
#![forbid(unsafe_code)]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "font-core-ascii-ui")]
pub mod rom_core;
#[cfg(feature = "font-latin1")]
pub mod rom_latin1;
#[cfg(feature = "font-rtl")]
pub mod rom_rtl;
#[cfg(feature = "font-cjk")]
pub mod rom_cjk;

#[cfg(all(feature = "alloc", feature = "f64"))]
pub mod ellipsis;
pub mod kerning;
pub mod metrics;
#[cfg(feature = "font-mode2")]
pub mod mode2_outline;
pub mod rom_mode1;
pub mod shaper;

/// Module aliases matching `VUX-SPEC-03` §2.1 (`vux_font::mode2_mm`, `vux_font::text_layout`).
#[cfg(feature = "font-mode2")]
pub use mode2_outline as mode2_mm;
pub use shaper as text_layout;

// Re-export Layer-0 Class 1A & Host positioned glyph types so `vux_font::*` and `vux_math::*`
// share identical zero-copy types across `vux-html` and `vux-render`.
pub use vux_math::{GlyphRunSpanQ16, PositionedGlyphQ16};
#[cfg(feature = "f64")]
pub use vux_math::PositionedGlyph;

// Unconditional zero-`f64` Mode 1 ROM, kerning, Nyquist, and Class 1A shaping APIs.
pub use kerning::{
    D_COLL_Q16, KAPPA_MAX_Q16, RHO_0_Q16, effective_advance_q16, kern_pair_em_q16, kern_pair_q16,
    stroke_radius_q16, weight_advance_delta_q16,
};
pub use metrics::{
    FontMode, NyquistStatus, TextDirection, check_nyquist_legibility_diag,
    check_nyquist_legibility_px,
};
pub use rom_mode1::{
    BAND_COUNT, BAND_EMPTY, CMD_ARC_TO, CMD_LINE_TO, CMD_MOVE_TO, CMD_QUAD_TO, CMD_SUB_U16,
    GLYPH_FLAG_COMBINING, GLYPH_FLAG_NOTDEF, GLYPH_FLAG_RTL_MIRROR, GlyphBands, GlyphMetaCompact,
    Mode1Pack, StrokeSegmentQ16, flatten_glyph_mode1_q16, for_each_stroke_q16, glyph_commands,
    glyph_count, i8_q6_to_q16, lookup_glyph_by_idx, lookup_glyph_mode1, mode1_rom_bytes,
    normalize_arabic_presentation_form, notdef_glyph_idx,
};
pub use shaper::{
    ArabicJoiningForm, ArabicJoiningType, BidiClass, GraphemeCluster, GraphemeClusterIter,
    MAX_BIDI_DEPTH, MAX_COMBINING_MARKS, arabic_contextual_form, arabic_joining_type,
    classify_bidi, grapheme_clusters, is_bidi_control, is_combining_mark, is_emoji_modifier,
    mirror_rtl_char, resolve_paragraph_level, shape_text_run_q16,
};

// Host `f64` typography metrics, kerning, and Mode 1 SDF APIs.
#[cfg(feature = "f64")]
pub use kerning::{
    ALPHA_WEIGHT_ADVANCE, BAND_SALIENCE, KERN_COLLISION_FLOOR_EM, KERN_LSE_BETA,
    KERN_MAX_POSITIVE_EM, RHO_0_EM, WEIGHT_BETA, compute_kerning_em, compute_kerning_weight_em,
    effective_advance_em, kern_pair_f64, placed_min_band_clearance_em, stroke_radius_em,
    stroke_radius_em_f64, weight_advance_delta_em,
};
#[cfg(feature = "f64")]
pub use metrics::{
    EMPTY_GLYPH_SDF_EM, FontStyle, GlyphRunSpan, MAX_SLANT_RAD, eval_glyph_3d_sdf_f64,
    eval_glyph_mode1_sdf_f64, typo_pullback_scale,
};
#[cfg(feature = "f64")]
pub use rom_mode1::{StrokeSegmentF64, for_each_stroke_f64};

// Host `alloc + f64` flat SoA text shaper & `R-07-FIX` ellipsis truncation.
#[cfg(all(feature = "alloc", feature = "f64"))]
pub use ellipsis::{
    DEFAULT_ELLIPSIS, EllipsisError, EllipsisOutcome, FontMetricSource, OverflowPolicy,
    VuxFontMetrics, measure_string_monotonic, rom_observed_max_advance_em,
    script_max_advance_ratio, truncate_with_ellipsis, verify_metric_monotonicity,
    width_est_upper_bound,
};
#[cfg(all(feature = "alloc", feature = "f64"))]
pub use metrics::CompiledMode1Glyph;
#[cfg(all(feature = "alloc", feature = "f64"))]
pub use shaper::{measure_text_advance_f64, shape_text_run};

// Mode 2 Multi-Master closed outlines & Lengyel/Slug GPU band buffers.
#[cfg(feature = "font-mode2")]
pub use mode2_outline::{
    ClosedContour2D, CompiledMode2Glyph, Mode2GlyphMeta, QuadCurve2D, SLUG_BAND_COUNT,
    SlugGlyphBuffers, build_mode2_contours, eval_glyph_mode2_sdf_f64, mode2_glyph_meta,
    pack_slug_bands_f32,
};

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;
    use vux_math::VuxWarningCode;
    #[cfg(feature = "font-core-ascii-ui")]
    use vux_math::{Q16, Q16_ONE, Q16_ZERO, Vec2Q16, VuxDiagnosticQ16, VuxError};

    #[test]
    fn compact_meta_is_exact_8_bytes_and_rom_within_budget() {
        assert_eq!(size_of::<GlyphMetaCompact>(), 8);

        let total_bytes = mode1_rom_bytes();
        let total_glyphs = glyph_count();
        assert!(total_bytes > 0);
        assert!(total_glyphs >= 1);

        #[cfg(all(
            feature = "font-core-ascii-ui",
            not(feature = "font-latin1"),
            not(feature = "font-rtl"),
            not(feature = "font-cjk")
        ))]
        {
            assert_eq!(total_glyphs, 144);
            assert!(
                total_bytes <= 10 * 1024,
                "core ROM {} B exceeded 10 KB target",
                total_bytes
            );
        }

        #[cfg(all(
            feature = "font-core-ascii-ui",
            feature = "font-latin1",
            feature = "font-rtl",
            feature = "font-cjk"
        ))]
        {
            assert!(
                total_glyphs >= 455,
                "full Tier-1 glyph count {} < 455",
                total_glyphs
            );
            assert!(
                total_bytes <= 32 * 1024,
                "full Tier-1 ROM {} B exceeded 32 KB cap",
                total_bytes
            );
            // Audit individual pack budgets & modular Class 1A combinations <= 24 KB
            let b_core = rom_core::PACK.rom_bytes();
            let b_lat = rom_latin1::PACK.rom_bytes();
            let b_rtl = rom_rtl::PACK.rom_bytes();
            let b_cjk = rom_cjk::PACK.rom_bytes();
            assert!(b_core <= 10 * 1024, "core ROM {} B > 10 KB", b_core);
            assert!(b_core + b_lat <= 24 * 1024);
            assert!(b_core + b_rtl <= 24 * 1024);
            assert!(b_core + b_cjk <= 24 * 1024);
            assert_eq!(b_core + b_lat + b_rtl + b_cjk, total_bytes);
        }
    }

    #[test]
    fn nyquist_legibility_enforces_theorem_3_2_floors() {
        assert_eq!(
            check_nyquist_legibility_px(5, 7),
            NyquistStatus::FullAsciiLegible
        );
        assert_eq!(check_nyquist_legibility_px(5, 7).warning(), None);
        assert_eq!(check_nyquist_legibility_diag(8, 12), (true, None));

        assert_eq!(
            check_nyquist_legibility_px(4, 7),
            NyquistStatus::DegradedUppercase
        );
        assert_eq!(
            check_nyquist_legibility_px(5, 6),
            NyquistStatus::DegradedUppercase
        );
        assert_eq!(
            check_nyquist_legibility_px(3, 5),
            NyquistStatus::DegradedUppercase
        );
        assert_eq!(
            check_nyquist_legibility_px(3, 5).warning(),
            Some(VuxWarningCode::NyquistBrailleFallback)
        );

        assert_eq!(
            check_nyquist_legibility_px(2, 5),
            NyquistStatus::SymbolicBrailleFallback
        );
        assert_eq!(
            check_nyquist_legibility_px(3, 4),
            NyquistStatus::SymbolicBrailleFallback
        );
        assert_eq!(
            check_nyquist_legibility_px(0, 0),
            NyquistStatus::SymbolicBrailleFallback
        );
        assert_eq!(
            check_nyquist_legibility_diag(1, 1),
            (false, Some(VuxWarningCode::NyquistBrailleFallback))
        );
    }

    #[cfg(feature = "font-core-ascii-ui")]
    #[test]
    fn core_ascii_and_48_symbols_all_present_and_distinct() {
        let nd_idx = notdef_glyph_idx();
        let nd_cmds = glyph_commands(nd_idx);
        assert!(!nd_cmds.is_empty());

        // All 95 printable ASCII (0x20..=0x7E)
        for cp in 0x20u32..=0x7Eu32 {
            let (idx, meta, _) = lookup_glyph_mode1(cp);
            assert_ne!(idx, nd_idx, "ASCII U+{:04X} mapped to .notdef", cp);
            if cp != 0x20 {
                let cmds = glyph_commands(idx);
                assert!(!cmds.is_empty(), "ASCII U+{:04X} has empty commands", cp);
                assert_ne!(
                    cmds, nd_cmds,
                    "ASCII U+{:04X} copied .notdef placeholder!",
                    cp
                );
                assert_ne!(meta.band_mask, 0, "ASCII U+{:04X} has empty band_mask", cp);
            }
        }

        // Exact 48 Math/UI/Box/Arrow symbols mandated by specification
        const SYMS: &str = "∞∑∏∫∂√≤≥≠≈±×÷→←↑↓↔✓✗●○■□▲▼◀▶★☆⌘⚙⌕⚠ℹ•…—–«»°µπΔΩλθ";
        assert_eq!(SYMS.chars().count(), 48);
        for ch in SYMS.chars() {
            let (idx, meta, _) = lookup_glyph_mode1(ch as u32);
            assert_ne!(
                idx, nd_idx,
                "Symbol '{}' U+{:04X} mapped to .notdef",
                ch, ch as u32
            );
            assert_ne!(glyph_commands(idx), nd_cmds);
            assert_ne!(meta.band_mask, 0);
        }

        // Astral fallback in O(1) to .notdef
        let (e_idx, e_meta, _) = lookup_glyph_mode1(0x1F600);
        assert_eq!(e_idx, nd_idx);
        assert!(e_meta.is_notdef());
    }

    #[cfg(feature = "font-core-ascii-ui")]
    #[test]
    fn no_std_class1a_q16_shaper_and_flattener_work_without_floats_or_alloc() {
        let mut out_g = [PositionedGlyphQ16 {
            glyph_idx: 0,
            pen_x: Q16_ZERO,
            pen_y: Q16_ZERO,
            scale_q16: Q16_ONE,
            weight: 400,
            flags: 0,
        }; 64];
        let mut out_d = [VuxDiagnosticQ16 {
            code: VuxWarningCode::DepthCapExceeded,
            node_id: 0,
            metric_a: Q16_ZERO,
            metric_b: Q16_ZERO,
        }; 8];

        let (ng, nd, adv) = shape_text_run_q16(
            "AV Vector 2026!",
            Q16_ONE,
            700,
            Q16_ZERO,
            TextDirection::Ltr,
            &mut out_g,
            &mut out_d,
        )
        .expect("Q16 shaping succeeded");
        assert_eq!(ng, 15);
        assert_eq!(nd, 0);
        assert!(adv.0 > 0);
        // Strictly monotonic pen_x across LTR non-combining string
        for i in 1..ng {
            assert!(out_g[i].pen_x.0 > out_g[i - 1].pen_x.0);
        }

        // Flatten glyph 'O' and '⌘' purely in Q16 integer math
        let (o_idx, _, _) = lookup_glyph_mode1('O' as u32);
        let mut segs = 0usize;
        flatten_glyph_mode1_q16(
            o_idx,
            Vec2Q16::new(Q16_ZERO, Q16_ZERO),
            Q16::from_int(16),
            Q16(1 << 14),
            |_, _| segs += 1,
        );
        assert!(segs >= 8);

        let (cmd_idx, _, _) = lookup_glyph_mode1('⌘' as u32);
        let mut cmd_segs = 0usize;
        let mut min_dist_top_left_sq = i128::MAX;
        // Top-left outer loop apex of U+2318 ('⌘') at scale 16: (7/64, 39/64) * 16 = (1.75, 9.75) in Q16
        let apex_x = ((7i64 * 16) << 10) as i128;
        let apex_y = ((39i64 * 16) << 10) as i128;
        flatten_glyph_mode1_q16(
            cmd_idx,
            Vec2Q16::new(Q16_ZERO, Q16_ZERO),
            Q16::from_int(16),
            Q16(1 << 14),
            |a, b| {
                cmd_segs += 1;
                for pt in [a, b] {
                    let dx = (pt.x.0 as i128) - apex_x;
                    let dy = (pt.y.0 as i128) - apex_y;
                    let dsq = dx * dx + dy * dy;
                    if dsq < min_dist_top_left_sq {
                        min_dist_top_left_sq = dsq;
                    }
                }
            },
        );
        assert!(cmd_segs >= 12);
        // Q16 flattener MUST pass through the outer corner loop apex (within 0.02 scaled units)!
        let tol_sq = ((Q16::from_int(1).0 as i128) / 50).pow(2);
        assert!(
            min_dist_top_left_sq <= tol_sq,
            "Q16 '⌘' arc missed outer apex (7/64, 39/64): dsq={}",
            min_dist_top_left_sq
        );

        // Multi-number LTR Q16 shaping regression check (DEF-FONT-01)
        for sample in ["3.14", "2026-11-27", "1 + 2 = 3", "v1.2.3", "$100.50"] {
            let (n_out, _, _) = shape_text_run_q16(
                sample,
                Q16_ONE,
                400,
                Q16_ZERO,
                TextDirection::Auto,
                &mut out_g,
                &mut out_d,
            )
            .expect("Q16 multi-number LTR shaping");
            assert_eq!(n_out, sample.chars().count());
            for (i, ch) in sample.chars().enumerate() {
                let (expected_idx, _, _) = lookup_glyph_mode1(ch as u32);
                assert_eq!(
                    out_g[i].glyph_idx, expected_idx,
                    "Q16 shaper reordered LTR '{}' at idx {}",
                    sample, i
                );
            }
        }

        // Zero-overlap '.' + '\'' in Q16 returns exact tracking
        let (dot_idx, _, _) = lookup_glyph_mode1('.' as u32);
        let (apos_idx, _, _) = lookup_glyph_mode1('\'' as u32);
        let track = Q16(655);
        assert_eq!(
            kern_pair_q16(dot_idx, apos_idx, Q16_ONE, 900, track),
            track
        );
        // Zero size rejected cleanly in Class 1A Q16 shaper
        assert_eq!(
            shape_text_run_q16(
                "A",
                Q16_ZERO,
                400,
                Q16_ZERO,
                TextDirection::Ltr,
                &mut out_g,
                &mut out_d,
            ),
            Err(VuxError::InvalidDimension)
        );
    }

    #[cfg(all(
        feature = "f64",
        feature = "alloc",
        feature = "font-latin1",
        feature = "font-rtl",
        feature = "font-cjk"
    ))]
    mod full_tier1_tests {
        use super::*;
        use alloc::string::String;
        use alloc::vec::Vec;
        use vux_math::{Sha256Hasher, Vec2, Vec3, abs_f64};

        #[test]
        fn all_tier1_scripts_have_zero_notdef_and_zero_placeholder_clones() {
            let nd_idx = notdef_glyph_idx();
            let nd_cmds = glyph_commands(nd_idx);

            // 1. All 96 Latin-1 Supplement (0xA0..=0xFF)
            for cp in 0x00A0u32..=0x00FFu32 {
                let (idx, _, _) = lookup_glyph_mode1(cp);
                assert_ne!(idx, nd_idx, "Latin-1 U+{:04X} missing", cp);
                if cp != 0x00A0 {
                    assert_ne!(glyph_commands(idx), nd_cmds);
                }
            }

            // 2. All 27 Hebrew letters (0x05D0..=0x05EA)
            for cp in 0x05D0u32..=0x05EAu32 {
                let (idx, _, _) = lookup_glyph_mode1(cp);
                assert_ne!(idx, nd_idx, "Hebrew U+{:04X} missing", cp);
                assert_ne!(glyph_commands(idx), nd_cmds);
            }

            // 3. Arabic base letters (0x0621..=0x063A, 0x0640..=0x064A) + Arabic-Indic digits (0x0660..=0x0669)
            for cp in (0x0621u32..=0x063Au32)
                .chain(0x0640u32..=0x064Au32)
                .chain(0x0660u32..=0x0669u32)
            {
                let (idx, _, _) = lookup_glyph_mode1(cp);
                assert_ne!(idx, nd_idx, "Arabic U+{:04X} missing", cp);
                assert_ne!(glyph_commands(idx), nd_cmds);
            }

            // 4. All 46 Hiragana, 46 Katakana, Ruby demo Kanji, 16 combining marks (0x0300..=0x030F)
            const CJK_SAMPLE: &str = "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをん\
                アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン\
                漢字日本語東京山川日月火水木金土人大小中上下左右";
            for ch in CJK_SAMPLE.chars() {
                let (idx, _, _) = lookup_glyph_mode1(ch as u32);
                assert_ne!(idx, nd_idx, "CJK '{}' U+{:04X} missing", ch, ch as u32);
                assert_ne!(glyph_commands(idx), nd_cmds);
            }
            for cp in 0x0300u32..=0x030Fu32 {
                let (idx, meta, _) = lookup_glyph_mode1(cp);
                assert_ne!(idx, nd_idx, "Combining U+{:04X} missing", cp);
                assert!(meta.is_combining());
                assert_eq!(meta.advance_u8, 0);
            }
        }

        #[test]
        fn exhaustive_n_squared_bold_kerning_zero_collisions_and_optical_invariants() {
            let n = glyph_count();
            assert!(n >= 455);
            let total_pairs = n * n;
            assert!(
                total_pairs >= 193_600,
                "Expected >= 193,600 pairs, got {}",
                total_pairs
            );

            // Exhaustive N^2 audit across ALL pairs at bold w=900 (both f64 AND Q16!)
            let mut overlap_pairs = 0usize;
            let mut zero_overlap_pairs = 0usize;
            let mut collision_floor_engaged = 0usize;

            for l in 0..(n as u16) {
                let (_, meta_l, bands_l) = lookup_glyph_by_idx(l);
                for r in 0..(n as u16) {
                    let (_, meta_r, bands_r) = lookup_glyph_by_idx(r);

                    // 1. f64 bold w=900 (weight_norm = 1.0)
                    let k_f64 = compute_kerning_em(l, r, 1.0, 0.0).expect("finite f64 kern");
                    assert!(k_f64.is_finite(), "Non-finite kern on ({}, {})", l, r);

                    match placed_min_band_clearance_em(l, r, 900, 0.0).unwrap() {
                        Some(gap) => {
                            overlap_pairs += 1;
                            if (gap - KERN_COLLISION_FLOOR_EM).abs() <= 1.0e-9 {
                                collision_floor_engaged += 1;
                            }
                            assert!(
                                gap >= KERN_COLLISION_FLOOR_EM - 1.0e-12,
                                "Bold f64 collision on ({}, {}): gap={} < {}",
                                l,
                                r,
                                gap,
                                KERN_COLLISION_FLOOR_EM
                            );
                        }
                        None => {
                            zero_overlap_pairs += 1;
                            assert_eq!(k_f64, 0.0);
                        }
                    }

                    // 2. Pure-integer Q16 bold w=900 audit
                    let k_q16 = kern_pair_em_q16(l, r, 900, Q16_ZERO);
                    let mask = meta_l.band_mask & meta_r.band_mask;
                    if !meta_l.is_combining() && !meta_r.is_combining() && mask != 0 {
                        let step_q16 = effective_advance_q16(l, 900).0 as i64 + k_q16.0 as i64;
                        let two_r = 2i64 * (stroke_radius_q16(900).0 as i64);
                        for band in 0..BAND_COUNT {
                            if (mask & (1u8 << band)) != 0 {
                                let xr_l = (bands_l.lr[band][1] as i64) << 10;
                                let xl_r = (bands_r.lr[band][0] as i64) << 10;
                                let gap_q16 = (step_q16 + xl_r) - xr_l - two_r;
                                assert!(
                                    gap_q16 >= D_COLL_Q16.0 as i64,
                                    "Bold Q16 collision on ({}, {}) band {}: gap_q16={} < {}",
                                    l,
                                    r,
                                    band,
                                    gap_q16,
                                    D_COLL_Q16.0
                                );
                            }
                        }
                    }
                }
            }

            assert!(overlap_pairs > 150_000);
            assert!(zero_overlap_pairs > 0);
            // Verify collision safety floor genuinely prevents collisions on real tight pairs
            assert!(
                collision_floor_engaged > 1_000,
                "Expected collision floor to actively engage on tight pairs, got {}",
                collision_floor_engaged
            );
            // Verify non-inverting outer clamp mathematically when d_coll - g_min > kappa_max
            let clamped_tight = kerning::clamp_kerning_non_inverting_em(-0.05, -0.05, 0.125);
            assert!(
                (clamped_tight - 0.09).abs() < 1.0e-12 && clamped_tight > KERN_MAX_POSITIVE_EM,
                "Non-inverting outer clamp failed: got {}",
                clamped_tight
            );

            // Light weight w=100 spot-check across every 5th pair (also zero collisions)
            for l in (0..(n as u16)).step_by(5) {
                for r in (0..(n as u16)).step_by(5) {
                    if let Some(gap) = placed_min_band_clearance_em(l, r, 100, 0.0).unwrap() {
                        assert!(
                            gap >= KERN_COLLISION_FLOOR_EM - 1.0e-12,
                            "Light w=100 collision on ({}, {}): gap={}",
                            l,
                            r,
                            gap
                        );
                    }
                }
            }

            // Optical kerning verification: 'A' + 'V' kerns negatively at regular weight!
            let (a_idx, _, _) = lookup_glyph_mode1('A' as u32);
            let (v_idx, _, _) = lookup_glyph_mode1('V' as u32);
            let k_av = compute_kerning_weight_em(a_idx, v_idx, 400, 0.0).unwrap();
            assert!(
                k_av < -0.02,
                "Expected negative optical kern for AV, got {}",
                k_av
            );

            // Zero-overlap '.' + '\'' returns exact tracking without ln(0) crash
            let (dot_idx, _, _) = lookup_glyph_mode1('.' as u32);
            let (apos_idx, _, _) = lookup_glyph_mode1('\'' as u32);
            assert_eq!(
                compute_kerning_weight_em(dot_idx, apos_idx, 400, 0.05).unwrap(),
                0.05
            );

            // Non-finite rejection
            assert_eq!(
                compute_kerning_em(a_idx, v_idx, f64::NAN, 0.0),
                Err(VuxError::NonFiniteInput)
            );
            assert_eq!(
                compute_kerning_em(a_idx, v_idx, 0.5, f64::INFINITY),
                Err(VuxError::NonFiniteInput)
            );
        }

        #[test]
        fn shaper_bidi_rtl_isolates_overrides_zalgo500_orphan_empty_and_astral() {
            let mut glyphs = Vec::new();
            let mut diags = Vec::new();
            let style = FontStyle::default();

            // 1. Empty string -> 0 ops, len == 0
            let (s0, l0) = shape_text_run("", &style, &mut glyphs, &mut diags).unwrap();
            assert_eq!((s0, l0), (0, 0));
            assert!(diags.is_empty());

            // 2. Single glyph -> exact advance, no kerning call
            let (s1, l1) = shape_text_run("H", &style, &mut glyphs, &mut diags).unwrap();
            assert_eq!(l1, 1);
            assert_eq!(glyphs[s1 as usize].pen_x, 0.0);

            // 3. Hebrew RTL reversal + LTR digits inside RTL + bracket mirroring!
            glyphs.clear();
            diags.clear();
            let rtl_style = FontStyle {
                direction: TextDirection::Auto,
                ..FontStyle::default()
            };
            let (_, l_rtl) = shape_text_run("(שלום 123)", &rtl_style, &mut glyphs, &mut diags).unwrap();
            assert_eq!(l_rtl, 10);
            // Visual order of "(שלום 123)" in RTL:
            // Logical: '(', 'ש', 'ל', 'ו', 'ם', ' ', '1', '2', '3', ')'
            // Visual RTL (with L4 bracket mirroring and LTR numbers):
            // '(', '1', '2', '3', ' ', 'ם', 'ו', 'ל', 'ש', ')'
            let vis: String = glyphs
                .iter()
                .map(|g| char::from_u32(g.codepoint).unwrap())
                .collect();
            assert_eq!(vis, "(123 םולש)");

            // 4. Explicit <bdo dir="rtl"> via RLO (U+202E) .. PDF (U+202C)
            glyphs.clear();
            diags.clear();
            let (_, _) = shape_text_run("\u{202E}ABC\u{202C}", &style, &mut glyphs, &mut diags).unwrap();
            let vis_rlo: String = glyphs
                .iter()
                .map(|g| char::from_u32(g.codepoint).unwrap())
                .collect();
            assert_eq!(vis_rlo, "CBA");

            // 5. Explicit <bdi> isolate (U+2066 LRI .. U+2069 PDI) inside RTL
            glyphs.clear();
            diags.clear();
            let (_, _) =
                shape_text_run("שלום \u{2066}Hi!\u{2069}", &rtl_style, &mut glyphs, &mut diags)
                    .unwrap();
            let vis_bdi: String = glyphs
                .iter()
                .map(|g| char::from_u32(g.codepoint).unwrap())
                .collect();
            assert!(vis_bdi.contains("Hi!"), "Isolate broke LTR span: {}", vis_bdi);

            // 6. BiDi depth-200 overflow bomb -> clamped strictly to 125 + BidiDepthClamped diag
            glyphs.clear();
            diags.clear();
            let mut deep = String::new();
            for _ in 0..200 {
                deep.push('\u{202B}'); // RLE
            }
            deep.push('X');
            for _ in 0..200 {
                deep.push('\u{202C}'); // PDF
            }
            let (_, l_deep) = shape_text_run(&deep, &style, &mut glyphs, &mut diags).unwrap();
            assert_eq!(l_deep, 1);
            assert!(
                diags
                    .iter()
                    .any(|d| d.code == VuxWarningCode::BidiDepthClamped)
            );

            // 7. Zalgo-500 torture -> strictly capped at 1 base + 8 combining marks = 9 glyphs!
            glyphs.clear();
            diags.clear();
            let mut zalgo = String::from("a");
            for i in 0..500u32 {
                zalgo.push(char::from_u32(0x0300 + (i % 16)).unwrap());
            }
            let (_, l_zalgo) = shape_text_run(&zalgo, &style, &mut glyphs, &mut diags).unwrap();
            assert_eq!(l_zalgo, 1 + MAX_COMBINING_MARKS as u32);
            assert!(!glyphs[0].is_combining);
            for g in &glyphs[1..] {
                assert!(g.is_combining);
            }
            assert!(
                diags
                    .iter()
                    .any(|d| d.code == VuxWarningCode::ZalgoCombiningClamped)
            );

            // 8. Orphan combining marks (both single and 30-mark orphan Zalgo)
            glyphs.clear();
            diags.clear();
            let mut orphan = String::new();
            for _ in 0..30 {
                orphan.push('\u{0301}');
            }
            let (_, l_orp) = shape_text_run(&orphan, &style, &mut glyphs, &mut diags).unwrap();
            assert_eq!(l_orp, MAX_COMBINING_MARKS as u32);
            assert!(glyphs.iter().all(|g| g.is_combining));
            assert!(
                diags
                    .iter()
                    .any(|d| d.code == VuxWarningCode::ZalgoCombiningClamped)
            );

            // 9. Astral emoji + ZWJ sequence -> deterministic .notdef, zero panic
            glyphs.clear();
            diags.clear();
            let (_, l_emo) =
                shape_text_run("😀👨‍👩‍👧\u{10FFFF}", &style, &mut glyphs, &mut diags).unwrap();
            assert_eq!(l_emo, 3);
            let nd_idx = notdef_glyph_idx();
            assert!(glyphs.iter().all(|g| g.glyph_idx == nd_idx));

            // 10. Arabic + CJK shaping
            glyphs.clear();
            diags.clear();
            let (_, l_cjk) = shape_text_run("漢字日本語東京あいうアイウ", &style, &mut glyphs, &mut diags).unwrap();
            assert_eq!(l_cjk, 13);
            assert!(glyphs.iter().all(|g| g.glyph_idx != nd_idx));
            for i in 1..glyphs.len() {
                assert!(glyphs[i].pen_x > glyphs[i - 1].pen_x);
            }
        }

        #[test]
        fn pullback_invariant_b_fixes_3d_lipschitz_overshoot_and_handles_d_zero() {
            // Red-team counterexample from VUX-SPEC-01 §5.2: s = 10, psi = 0, d = 1 => scale = 1.0!
            let s1 = typo_pullback_scale(10.0, 0.0, 1.0).unwrap();
            assert!((s1 - 1.0).abs() < 1.0e-15);

            // Planar 2D safe d == 0.0 branch (no singular 4x4 inversion!)
            let s0 = typo_pullback_scale(10.0, 0.0, 0.0).unwrap();
            assert!((s0 - 10.0).abs() < 1.0e-15);

            // Slant validation & non-finite guards
            assert_eq!(
                typo_pullback_scale(f64::NAN, 0.0, 1.0),
                Err(VuxError::NonFiniteInput)
            );
            assert_eq!(
                typo_pullback_scale(0.0, 0.0, 1.0),
                Err(VuxError::InvalidDimension)
            );
            assert_eq!(
                typo_pullback_scale(1.0, 0.0, -1.0),
                Err(VuxError::InvalidDimension)
            );
            assert_eq!(
                typo_pullback_scale(1.0, vux_math::PI / 3.0, 1.0),
                Err(VuxError::SingularTransform)
            );

            // Empirical 3D finite-difference gradient audit: ||grad_world f||_2 <= 1.0 across X, Y, Z!
            let (e_idx, _, _) = lookup_glyph_mode1('E' as u32);
            let style = FontStyle {
                size_em: 10.0,
                weight: 400,
                slant_rad: 0.35,
                extrude_depth: 1.0,
                tracking: 0.0,
                mode: FontMode::Mode1MinkowskiStroke,
                direction: TextDirection::Ltr,
            };
            let origin = Vec3::ZERO;
            let eps = 1.0e-5;
            let samples = [
                Vec3::new(2.0, 3.0, 2.0),
                Vec3::new(8.0, 4.0, 0.2),
                Vec3::new(-1.5, 1.0, 0.0),
                Vec3::new(3.5, 10.0, -1.5),
                Vec3::new(1.25, 3.6, 0.49),
            ];
            for p in samples {
                let fx_p = eval_glyph_3d_sdf_f64(e_idx, p + Vec3::new(eps, 0.0, 0.0), origin, &style, 0.05).unwrap();
                let fx_m = eval_glyph_3d_sdf_f64(e_idx, p - Vec3::new(eps, 0.0, 0.0), origin, &style, 0.05).unwrap();
                let fy_p = eval_glyph_3d_sdf_f64(e_idx, p + Vec3::new(0.0, eps, 0.0), origin, &style, 0.05).unwrap();
                let fy_m = eval_glyph_3d_sdf_f64(e_idx, p - Vec3::new(0.0, eps, 0.0), origin, &style, 0.05).unwrap();
                let fz_p = eval_glyph_3d_sdf_f64(e_idx, p + Vec3::new(0.0, 0.0, eps), origin, &style, 0.05).unwrap();
                let fz_m = eval_glyph_3d_sdf_f64(e_idx, p - Vec3::new(0.0, 0.0, eps), origin, &style, 0.05).unwrap();
                let gx = (fx_p - fx_m) / (2.0 * eps);
                let gy = (fy_p - fy_m) / (2.0 * eps);
                let gz = (fz_p - fz_m) / (2.0 * eps);
                let gnorm = vux_math::sqrt_f64(gx * gx + gy * gy + gz * gz);
                assert!(
                    gnorm <= 1.0 + 1.0e-4,
                    "3D Pullback Lipschitz violated at {:?}: ||grad|| = {}",
                    p,
                    gnorm
                );
            }

            // Also verify d == 0.0 3D evaluator is exact 1-Lipschitz Euclidean sheet distance
            let style_2d = FontStyle {
                extrude_depth: 0.0,
                ..style
            };
            let d2_on = eval_glyph_3d_sdf_f64(e_idx, Vec3::new(1.25, 0.0, 0.0), origin, &style_2d, 0.0).unwrap();
            assert_eq!(d2_on, 0.0, "On-sheet 3D d=0 distance must be 0.0, got {}", d2_on);
            let d2_off = eval_glyph_3d_sdf_f64(e_idx, Vec3::new(1.25, 0.0, 2.0), origin, &style_2d, 0.0).unwrap();
            assert!((d2_off - 2.0).abs() < 1.0e-12);
            // Finite-difference gradient check at d == 0.0 across z == 0 and z == 1e-6!
            let d2_z_samples = [
                Vec3::new(1.25, 0.0, 0.0),
                Vec3::new(1.25, 0.0, 1.0e-6),
                Vec3::new(5.0, 2.0, 0.0),
                Vec3::new(5.0, 2.0, 1.0e-5),
            ];
            for p in d2_z_samples {
                let h = 1.0e-6;
                let gx = (eval_glyph_3d_sdf_f64(e_idx, p + Vec3::new(h, 0.0, 0.0), origin, &style_2d, 0.0).unwrap()
                    - eval_glyph_3d_sdf_f64(e_idx, p - Vec3::new(h, 0.0, 0.0), origin, &style_2d, 0.0).unwrap())
                    / (2.0 * h);
                let gy = (eval_glyph_3d_sdf_f64(e_idx, p + Vec3::new(0.0, h, 0.0), origin, &style_2d, 0.0).unwrap()
                    - eval_glyph_3d_sdf_f64(e_idx, p - Vec3::new(0.0, h, 0.0), origin, &style_2d, 0.0).unwrap())
                    / (2.0 * h);
                let gz = (eval_glyph_3d_sdf_f64(e_idx, p + Vec3::new(0.0, 0.0, h), origin, &style_2d, 0.0).unwrap()
                    - eval_glyph_3d_sdf_f64(e_idx, p - Vec3::new(0.0, 0.0, h), origin, &style_2d, 0.0).unwrap())
                    / (2.0 * h);
                let gnorm = vux_math::sqrt_f64(gx * gx + gy * gy + gz * gz);
                assert!(
                    gnorm <= 1.0 + 1.0e-4,
                    "d == 0.0 3D sheet Lipschitz violated at {:?}: ||grad|| = {}",
                    p,
                    gnorm
                );
            }
        }

        #[cfg(feature = "font-mode2")]
        #[test]
        fn mode2_multi_master_closed_outlines_winding_and_slug_bands() {
            // 1. Native sharp-cornered Multi-Master glyphs ('E', 'L', 'H', 'O', 'T', 'V')
            for ch in ['E', 'F', 'H', 'I', 'L', 'O', 'T', 'V'] {
                let (idx, _, _) = lookup_glyph_mode1(ch as u32);
                for weight in [100u16, 400, 700, 900] {
                    let contours = build_mode2_contours(idx, weight);
                    assert!(!contours.is_empty(), "Empty Mode 2 contour for '{}'", ch);
                    for c in &contours {
                        assert!(!c.curves.is_empty());
                        let m = c.curves.len();
                        for i in 0..m {
                            let end = c.curves[i].p2;
                            let next_start = c.curves[(i + 1) % m].p0;
                            assert!(
                                (end - next_start).length() < 1.0e-12,
                                "Open contour on '{}' w={}",
                                ch,
                                weight
                            );
                        }
                    }
                }
            }

            // 2. 'O' counter hole check: ring solid < 0, inner center > 0, far exterior > 0
            let (o_idx, _, _) = lookup_glyph_mode1('O' as u32);
            let o_center = Vec2::new(23.0 / 64.0, 23.0 / 64.0);
            let o_ring = Vec2::new((23.0 + 16.0) / 64.0, 23.0 / 64.0);
            let o_ext = Vec2::new(2.0, 0.5);
            assert!(eval_glyph_mode2_sdf_f64(o_idx, 400, o_center).unwrap() > 0.05);
            assert!(eval_glyph_mode2_sdf_f64(o_idx, 400, o_ring).unwrap() < -0.02);
            assert!(eval_glyph_mode2_sdf_f64(o_idx, 400, o_ext).unwrap() > 1.0);

            // 3. Monotonic weight growth on 'L' vertical stem edge across w=100, 400, 900
            let (l_idx, _, _) = lookup_glyph_mode1('L' as u32);
            let probe = Vec2::new(8.0 / 64.0 + 0.04, 0.35);
            let d_light = eval_glyph_mode2_sdf_f64(l_idx, 100, probe).unwrap();
            let d_reg = eval_glyph_mode2_sdf_f64(l_idx, 400, probe).unwrap();
            let d_bold = eval_glyph_mode2_sdf_f64(l_idx, 900, probe).unwrap();
            assert!(
                d_bold < d_reg && d_reg < d_light,
                "Expected monotonic boldness: bold={} < reg={} < light={}",
                d_bold,
                d_reg,
                d_light
            );

            // 4. General synthesized Minkowski capsule contours on non-native glyphs ('S', '∞', '漢')
            for ch in ['S', '∞', '漢', 'ש', 'م'] {
                let (idx, _, _) = lookup_glyph_mode1(ch as u32);
                let contours = build_mode2_contours(idx, 400);
                assert!(!contours.is_empty());
                for c in &contours {
                    let m = c.curves.len();
                    for i in 0..m {
                        let gap = (c.curves[i].p2 - c.curves[(i + 1) % m].p0).length();
                        assert!(gap < 1.0e-11, "Capsule closure gap {} on '{}'", gap, ch);
                    }
                }
                let ext_d = eval_glyph_mode2_sdf_f64(idx, 400, Vec2::new(5.0, 5.0)).unwrap();
                assert!(ext_d > 3.0);
            }

            // 5. Lengyel/Slug GPU band packing verification
            let slug = pack_slug_bands_f32(o_idx, 700).unwrap();
            assert_eq!(slug.band_headers.len(), SLUG_BAND_COUNT * 2);
            assert!(slug.curve_texels.len() >= 16);
            assert!(slug.bbox_em[2] > slug.bbox_em[0]);
            assert!(slug.bbox_em[3] > slug.bbox_em[1]);
            // Verify descending max_x sort invariant inside horizontal Slug bands
            for h in 0..SLUG_BAND_COUNT {
                let [off, cnt, axis, _] = slug.band_headers[h];
                assert_eq!(axis, 0);
                let mut prev_max_x = f32::INFINITY;
                for j in 0..cnt {
                    let c_idx = slug.band_indices[(off + j) as usize] as usize;
                    let t0 = slug.curve_texels[c_idx * 2];
                    let t1 = slug.curve_texels[c_idx * 2 + 1];
                    let mx = t0[0].max(t0[2]).max(t1[0]);
                    assert!(mx <= prev_max_x);
                    prev_max_x = mx;
                }
            }
            let meta = mode2_glyph_meta(o_idx);
            assert_eq!(meta.contour_count, 2);
            assert_eq!(meta.curve_count, 16);

            // 6. Adversarial bold dot '.' (U+002E) & bullet '•' (U+2022) pinhole check:
            // At w=900 (r > center radius), center MUST remain strictly interior (< 0), zero pinhole!
            let (dot_idx, _, _) = lookup_glyph_mode1('.' as u32);
            let dot_center = Vec2::new(10.0 / 64.0, 3.0 / 64.0);
            let dot_sdf_900 = eval_glyph_mode2_sdf_f64(dot_idx, 900, dot_center).unwrap();
            assert!(
                dot_sdf_900 < -0.05,
                "Bold '.' center pinhole defect: sdf={}",
                dot_sdf_900
            );

            // 7. Exhaustive ALL-486-glyph Mode 1 & Mode 2 watertightness + Slug sanity check!
            let n = glyph_count();
            for g_idx in 0..(n as u16) {
                let d1 = eval_glyph_mode1_sdf_f64(g_idx, Vec2::new(0.25, 0.35), 0.042).unwrap();
                if glyph_commands(g_idx).is_empty() {
                    assert_eq!(
                        d1,
                        f64::INFINITY,
                        "Empty glyph {} must return +INF in Mode 1 SDF",
                        g_idx
                    );
                } else {
                    assert!(d1.is_finite(), "Non-finite Mode 1 SDF on glyph {}", g_idx);
                }
                let contours = build_mode2_contours(g_idx, 400);
                for c in &contours {
                    let m = c.curves.len();
                    for i in 0..m {
                        assert_eq!(
                            c.curves[i].p2,
                            c.curves[(i + 1) % m].p0,
                            "Non-watertight contour on glyph {}",
                            g_idx
                        );
                    }
                }
                let slug_g = pack_slug_bands_f32(g_idx, 400).unwrap();
                assert_eq!(slug_g.band_headers.len(), SLUG_BAND_COUNT * 2);
                for h in 0..SLUG_BAND_COUNT {
                    assert_eq!(slug_g.band_headers[h][2], 0);
                    assert_eq!(slug_g.band_headers[SLUG_BAND_COUNT + h][2], 1);
                }
                assert!(slug_g.bbox_em.iter().all(|v| v.is_finite()));
            }
        }

        #[test]
        fn adversarial_boundary_errors_rtl_marks_and_oob_glyph_safety() {
            let mut glyphs = Vec::new();
            let mut diags = Vec::new();

            // 1. Invalid FontStyle rejections
            let bad_styles = [
                FontStyle { size_em: 0.0, ..FontStyle::default() },
                FontStyle { size_em: -1.0, ..FontStyle::default() },
                FontStyle { size_em: f64::NAN, ..FontStyle::default() },
                FontStyle { slant_rad: vux_math::PI / 2.0, ..FontStyle::default() },
                FontStyle { extrude_depth: -0.5, ..FontStyle::default() },
                FontStyle { tracking: f64::INFINITY, ..FontStyle::default() },
            ];
            for st in &bad_styles {
                assert!(shape_text_run("A", st, &mut glyphs, &mut diags).is_err());
            }

            // 2. BiDi control-only string produces 0 glyphs cleanly
            let style = FontStyle::default();
            let (_, len_ctrl) =
                shape_text_run("\u{202E}\u{202C}\u{2066}\u{2069}", &style, &mut glyphs, &mut diags)
                    .unwrap();
            assert_eq!(len_ctrl, 0);

            // 3. RTL Hebrew with combining nikud: combining marks MUST stay attached to their own base!
            glyphs.clear();
            diags.clear();
            let rtl_auto = FontStyle {
                direction: TextDirection::Auto,
                ..FontStyle::default()
            };
            // Logical: 'ש' + qamats (U+05B8), 'ל', 'ו', 'ם'
            // Visual RTL: 'ם', 'ו', 'ל', 'ש' + qamats (mark anchored right over 'ש' at end!)
            let (_, len_nikud) =
                shape_text_run("ש\u{05B8}לום", &rtl_auto, &mut glyphs, &mut diags).unwrap();
            assert_eq!(len_nikud, 5);
            assert_eq!(glyphs[3].codepoint, 'ש' as u32);
            assert_eq!(glyphs[4].codepoint, 0x05B8);
            assert!(glyphs[4].is_combining);
            assert!(glyphs[4].pen_x > glyphs[3].pen_x);

            // 4. Paragraph auto-detection skips isolate prefixes
            assert_eq!(
                resolve_paragraph_level("\u{2067}שלום\u{2069} Hello", TextDirection::Auto),
                0
            );
            assert_eq!(resolve_paragraph_level("12345", TextDirection::Auto), 0);
            assert_eq!(resolve_paragraph_level("مرحبا", TextDirection::Auto), 1);

            // 5. Out-of-bounds glyph_idx safely maps to .notdef everywhere (zero panic!)
            let oob = 60_000u16;
            let (cp, meta, _) = lookup_glyph_by_idx(oob);
            assert_eq!(cp, 0xFFFD);
            assert!(meta.is_notdef());
            assert!(eval_glyph_mode1_sdf_f64(oob, Vec2::ZERO, 0.04).unwrap().is_finite());
            #[cfg(feature = "font-mode2")]
            assert!(eval_glyph_mode2_sdf_f64(oob, 400, Vec2::ZERO).unwrap().is_finite());
            assert!(compute_kerning_em(oob, oob, 0.5, 0.0).unwrap().is_finite());

            // 6. Class 1A Q16 shaper BufferTooSmall & InvalidDimension guards
            let mut tiny = [PositionedGlyphQ16 {
                glyph_idx: 0,
                pen_x: Q16_ZERO,
                pen_y: Q16_ZERO,
                scale_q16: Q16_ONE,
                weight: 400,
                flags: 0,
            }; 2];
            let mut d_buf = [VuxDiagnosticQ16 {
                code: VuxWarningCode::DepthCapExceeded,
                node_id: 0,
                metric_a: Q16_ZERO,
                metric_b: Q16_ZERO,
            }; 2];
            assert!(matches!(
                shape_text_run_q16("ABCD", Q16_ONE, 400, Q16_ZERO, TextDirection::Ltr, &mut tiny, &mut d_buf),
                Err(VuxError::BufferTooSmall { .. })
            ));
            assert_eq!(
                shape_text_run_q16("A", Q16_ZERO, 400, Q16_ZERO, TextDirection::Ltr, &mut tiny, &mut d_buf),
                Err(VuxError::InvalidDimension)
            );
        }

        #[test]
        fn bit_exact_determinism_sha256_across_repeated_runs() {
            let run = || -> [u8; 32] {
                let mut h = Sha256Hasher::new();
                let style = FontStyle {
                    size_em: 1.5,
                    weight: 700,
                    slant_rad: 0.15,
                    extrude_depth: 0.25,
                    tracking: 0.01,
                    mode: FontMode::Mode1MinkowskiStroke,
                    direction: TextDirection::Auto,
                };
                let mut glyphs = Vec::new();
                let mut diags = Vec::new();
                let _ = shape_text_run(
                    "AV VectorUX ∞ שלום مرحبا 漢字 2026!",
                    &style,
                    &mut glyphs,
                    &mut diags,
                )
                .unwrap();
                for g in &glyphs {
                    h.update(&g.codepoint.to_le_bytes());
                    h.update(&g.glyph_idx.to_le_bytes());
                    h.update(&g.pen_x.to_bits().to_le_bytes());
                    h.update(&g.pen_y.to_bits().to_le_bytes());
                    let d = eval_glyph_mode1_sdf_f64(g.glyph_idx, Vec2::new(0.25, 0.35), 0.05)
                        .unwrap();
                    h.update(&d.to_bits().to_le_bytes());
                }
                h.finalize()
            };

            let a = run();
            let b = run();
            assert_eq!(a, b);
            assert_ne!(a, [0u8; 32]);
            let _ = abs_f64(0.0);
        }

        // ====================================================================
        // Wave 1A Red-Team Regression Suite (DEF-FONT-01 .. DEF-FONT-11)
        // ====================================================================

        fn shape_vis_f64(text: &str, dir: TextDirection) -> String {
            let mut glyphs = Vec::new();
            let mut diags = Vec::new();
            let style = FontStyle {
                direction: dir,
                ..FontStyle::default()
            };
            shape_text_run(text, &style, &mut glyphs, &mut diags).unwrap();
            glyphs
                .iter()
                .map(|g| char::from_u32(g.codepoint).unwrap())
                .collect()
        }

        fn shape_vis_q16(text: &str, dir: TextDirection) -> String {
            let mut out_g = [PositionedGlyphQ16 {
                glyph_idx: 0,
                pen_x: Q16_ZERO,
                pen_y: Q16_ZERO,
                scale_q16: Q16_ONE,
                weight: 400,
                flags: 0,
            }; 128];
            let mut out_d = [VuxDiagnosticQ16 {
                code: VuxWarningCode::DepthCapExceeded,
                node_id: 0,
                metric_a: Q16_ZERO,
                metric_b: Q16_ZERO,
            }; 16];
            let (ng, _, _) =
                shape_text_run_q16(text, Q16_ONE, 400, Q16_ZERO, dir, &mut out_g, &mut out_d)
                    .unwrap();
            out_g[..ng]
                .iter()
                .map(|g| {
                    let (cp, _, _) = lookup_glyph_by_idx(g.glyph_idx);
                    char::from_u32(cp as u32).unwrap()
                })
                .collect()
        }

        #[test]
        fn regression_def_font_01_uax9_numbers_separators_and_rtl_parity() {
            // All LTR multi-number/separator strings MUST remain in exact LTR order across
            // both Ltr and Auto directions AND both f64 and Q16 shapers!
            let ltr_cases = [
                "3.14",
                "2026-11-27",
                "1 + 2 = 3",
                "v1.2.3",
                "$100.50",
                "12:30:45",
                "(123) (456)",
                "1 2 3",
            ];
            for &s in &ltr_cases {
                for dir in [TextDirection::Ltr, TextDirection::Auto] {
                    assert_eq!(
                        shape_vis_f64(s, dir),
                        s,
                        "f64 UAX#9 broke LTR '{}' ({:?})",
                        s,
                        dir
                    );
                    assert_eq!(
                        shape_vis_q16(s, dir),
                        s,
                        "Q16 UAX#9 broke LTR '{}' ({:?})",
                        s,
                        dir
                    );
                }
            }

            // True RTL runs MUST reverse RTL letters while keeping embedded numbers LTR!
            let rtl_cases = [
                ("(שלום 123)", "(123 םולש)"),
                ("שלום 3.14", "3.14 םולש"),
                ("שלום 2026-11-27", "2026-11-27 םולש"),
                ("שלום $100.50", "$100.50 םולש"),
                ("مرحبا 3.14", "3.14 ابحرم"),
                ("Hello שלום 123", "Hello 123 םולש"),
                ("\u{2066}שלום\u{2069}\u{2066}123\u{2069}", "םולש123"),
            ];
            for &(inp, exp) in &rtl_cases {
                assert_eq!(
                    shape_vis_f64(inp, TextDirection::Auto),
                    exp,
                    "f64 UAX#9 RTL mismatch on '{}'",
                    inp
                );
                assert_eq!(
                    shape_vis_q16(inp, TextDirection::Auto),
                    exp,
                    "Q16 UAX#9 RTL mismatch on '{}'",
                    inp
                );
            }
        }

        #[test]
        fn regression_def_font_02_arc_bulge_parity_and_command_symbol_outward() {
            let (cmd_idx, meta, bands) = lookup_glyph_mode1('⌘' as u32);
            // Precomputed ROM bands MUST cover outward corner loops [5, 43]
            assert_eq!(meta.band_mask, 0x7C);
            assert_eq!(bands.lr[2], [5, 43]);
            assert_eq!(bands.lr[3], [5, 43]);
            assert_eq!(bands.lr[4], [15, 33]);
            assert_eq!(bands.lr[5], [5, 43]);
            assert_eq!(bands.lr[6], [5, 43]);

            // Collect all Q16 flattened segments in em-space (scale = 1.0)
            let mut q16_segs: Vec<(Vec2, Vec2)> = Vec::new();
            flatten_glyph_mode1_q16(
                cmd_idx,
                Vec2Q16::new(Q16_ZERO, Q16_ZERO),
                Q16_ONE,
                Q16(1 << 9),
                |a, b| {
                    q16_segs.push((
                        Vec2::new((a.x.0 as f64) / 65536.0, (a.y.0 as f64) / 65536.0),
                        Vec2::new((b.x.0 as f64) / 65536.0, (b.y.0 as f64) / 65536.0),
                    ));
                },
            );

            // All 4 outer loop apexes MUST lie ON the arc centerline in Q16, Mode 1 f64, AND Mode 2!
            let outer_apexes = [
                Vec2::new(7.0 / 64.0, 39.0 / 64.0),  // top-left outer apex
                Vec2::new(41.0 / 64.0, 39.0 / 64.0), // top-right outer apex
                Vec2::new(41.0 / 64.0, 7.0 / 64.0),  // bottom-right outer apex
                Vec2::new(7.0 / 64.0, 7.0 / 64.0),   // bottom-left outer apex
            ];
            for apex in outer_apexes {
                let d_m1 = eval_glyph_mode1_sdf_f64(cmd_idx, apex, 0.0).unwrap();
                assert!(
                    d_m1 < 1.0e-12,
                    "Mode 1 f64 '⌘' missed outer apex {:?}: d={}",
                    apex,
                    d_m1
                );
                let mut d_q16 = f64::INFINITY;
                for &(a, b) in &q16_segs {
                    let d = metrics::dist_segment_2d_f64(apex, a, b);
                    if d < d_q16 {
                        d_q16 = d;
                    }
                }
                assert!(
                    d_q16 < 2.0e-3,
                    "Q16 flattener '⌘' missed outer apex {:?}: d={}",
                    apex,
                    d_q16
                );
                #[cfg(feature = "font-mode2")]
                {
                    let d_m2 = eval_glyph_mode2_sdf_f64(cmd_idx, 400, apex).unwrap();
                    assert!(
                        d_m2 < -0.03,
                        "Mode 2 '⌘' missed outer apex {:?}: sdf={}",
                        apex,
                        d_m2
                    );
                }
            }

            // Center hollow square (24/64, 23/64) MUST remain strictly exterior air!
            let center = Vec2::new(24.0 / 64.0, 23.0 / 64.0);
            assert!(eval_glyph_mode1_sdf_f64(cmd_idx, center, 0.042).unwrap() > 0.05);
            #[cfg(feature = "font-mode2")]
            assert!(eval_glyph_mode2_sdf_f64(cmd_idx, 400, center).unwrap() > 0.05);
        }

        #[test]
        fn regression_def_font_03_mode1_sdf_no_1000em_clip_and_empty_space_infinity() {
            let (e_idx, _, _) = lookup_glyph_mode1('E' as u32);
            let d_far = eval_glyph_mode1_sdf_f64(e_idx, Vec2::new(5000.0, 0.0), 0.042).unwrap();
            assert!(
                (d_far - 4999.458).abs() < 0.01,
                "Mode 1 SDF clipped far query > 1000 em: got {}",
                d_far
            );

            // Empty glyphs (' ' and NBSP) MUST return +INFINITY regardless of stroke radius!
            let (sp_idx, _, _) = lookup_glyph_mode1(' ' as u32);
            let (nbsp_idx, _, _) = lookup_glyph_mode1(0x00A0);
            assert_eq!(
                eval_glyph_mode1_sdf_f64(sp_idx, Vec2::ZERO, 2000.0).unwrap(),
                f64::INFINITY
            );
            assert_eq!(
                eval_glyph_mode1_sdf_f64(sp_idx, Vec2::ZERO, 0.042).unwrap(),
                f64::INFINITY
            );
            assert_eq!(
                eval_glyph_mode1_sdf_f64(nbsp_idx, Vec2::ZERO, 5000.0).unwrap(),
                f64::INFINITY
            );
        }

        #[test]
        fn regression_def_font_04_3d_sdf_d_zero_1_lipschitz_continuous() {
            let (e_idx, _, _) = lookup_glyph_mode1('E' as u32);
            let origin = Vec3::ZERO;
            for slant_rad in [0.0, 0.35] {
                let style = FontStyle {
                    size_em: 10.0,
                    weight: 400,
                    slant_rad,
                    extrude_depth: 0.0,
                    tracking: 0.0,
                    mode: FontMode::Mode1MinkowskiStroke,
                    direction: TextDirection::Ltr,
                };
                // Red-team counterexample: z = 0.0 vs z = 1e-6 on interior stroke point
                let f0 = eval_glyph_3d_sdf_f64(e_idx, Vec3::new(1.25, 0.0, 0.0), origin, &style, 0.0)
                    .unwrap();
                let f1 =
                    eval_glyph_3d_sdf_f64(e_idx, Vec3::new(1.25, 0.0, 1.0e-6), origin, &style, 0.0)
                        .unwrap();
                assert_eq!(f0, 0.0);
                assert!((f1 - 1.0e-6).abs() < 1.0e-12);
                let dz = (f1 - f0) / 1.0e-6;
                assert!(
                    (dz - 1.0).abs() < 1.0e-6,
                    "Discontinuous z-gradient at d=0: df/dz = {}",
                    dz
                );

                // Central finite-difference ||grad||_2 <= 1.0 across 3D space
                let probes = [
                    Vec3::new(1.25, 0.0, 0.0),
                    Vec3::new(1.25, 0.0, 1.0e-5),
                    Vec3::new(1.25, 0.0, -1.0e-5),
                    Vec3::new(0.0, 0.0, 0.0),
                    Vec3::new(5.0, 3.0, 0.0),
                    Vec3::new(5.0, 3.0, 2.0),
                    Vec3::new(-2.0, 4.0, -0.5),
                ];
                let h = 1.0e-6;
                for p in probes {
                    let gx = (eval_glyph_3d_sdf_f64(e_idx, p + Vec3::new(h, 0.0, 0.0), origin, &style, 0.0).unwrap()
                        - eval_glyph_3d_sdf_f64(e_idx, p - Vec3::new(h, 0.0, 0.0), origin, &style, 0.0).unwrap())
                        / (2.0 * h);
                    let gy = (eval_glyph_3d_sdf_f64(e_idx, p + Vec3::new(0.0, h, 0.0), origin, &style, 0.0).unwrap()
                        - eval_glyph_3d_sdf_f64(e_idx, p - Vec3::new(0.0, h, 0.0), origin, &style, 0.0).unwrap())
                        / (2.0 * h);
                    let gz = (eval_glyph_3d_sdf_f64(e_idx, p + Vec3::new(0.0, 0.0, h), origin, &style, 0.0).unwrap()
                        - eval_glyph_3d_sdf_f64(e_idx, p - Vec3::new(0.0, 0.0, h), origin, &style, 0.0).unwrap())
                        / (2.0 * h);
                    let gnorm = vux_math::sqrt_f64(gx * gx + gy * gy + gz * gz);
                    assert!(
                        gnorm <= 1.0 + 1.0e-4,
                        "d=0 Lipschitz violated (slant={}) at {:?}: ||grad||={}",
                        slant_rad,
                        p,
                        gnorm
                    );
                }
            }
        }

        #[cfg(feature = "font-mode2")]
        #[test]
        fn regression_def_font_05_mode2_m0_m1_topology_parity_and_dot_symmetry() {
            // 1. M0 (w=100) and M1 (w=900) MUST have identical contour and curve counts for all 486 glyphs!
            let n = glyph_count();
            for g_idx in 0..(n as u16) {
                let c0 = build_mode2_contours(g_idx, 100);
                let c1 = build_mode2_contours(g_idx, 900);
                assert_eq!(
                    c0.len(),
                    c1.len(),
                    "M0/M1 contour count mismatch on glyph {}",
                    g_idx
                );
                for (k, (a, b)) in c0.iter().zip(c1.iter()).enumerate() {
                    assert_eq!(
                        a.curves.len(),
                        b.curves.len(),
                        "M0/M1 curve count mismatch on glyph {} contour {}",
                        g_idx,
                        k
                    );
                }
            }

            // 2. Sweep '.' (U+002E) across w = 100, 200, 400, 700, 900: exact concentric disk,
            // zero concave notch at (0.1840, 0.0027), and radial symmetry around (10/64, 3/64)!
            let (dot_idx, _, _) = lookup_glyph_mode1('.' as u32);
            let center = Vec2::new(10.0 / 64.0, 3.0 / 64.0);
            let notch_pt = Vec2::new(0.1840, 0.0027);
            assert!(
                eval_glyph_mode2_sdf_f64(dot_idx, 400, notch_pt).unwrap() < -0.01,
                "Concave notch persisted on '.' at w=400"
            );

            let r_min = stroke_radius_em(100);
            let r_max = stroke_radius_em(900);
            for weight in [100u16, 200, 400, 700, 900] {
                let mu = ((weight as f64) - 100.0) / 800.0;
                let expected_r = 2.0 / 64.0 + (r_min + mu * (r_max - r_min));
                let sdf_c = eval_glyph_mode2_sdf_f64(dot_idx, weight, center).unwrap();
                assert!(
                    (sdf_c + expected_r).abs() < 2.0e-3,
                    "'.' center SDF mismatch at w={}: got {}, expected {}",
                    weight,
                    sdf_c,
                    -expected_r
                );
                // Check 8 directions at 0.7 * expected_r (interior) and 1.3 * expected_r (exterior)
                for step in 0..8 {
                    let ang = (step as f64) * (vux_math::PI / 4.0);
                    let dir = Vec2::new(vux_math::cos_f64(ang), vux_math::sin_f64(ang));
                    let d_in = eval_glyph_mode2_sdf_f64(
                        dot_idx,
                        weight,
                        center + dir * (0.7 * expected_r),
                    )
                    .unwrap();
                    let d_out = eval_glyph_mode2_sdf_f64(
                        dot_idx,
                        weight,
                        center + dir * (1.3 * expected_r),
                    )
                    .unwrap();
                    assert!(
                        d_in < -0.25 * expected_r,
                        "'.' w={} dir {} not symmetrically interior: {}",
                        weight,
                        step,
                        d_in
                    );
                    assert!(
                        d_out > 0.25 * expected_r,
                        "'.' w={} dir {} not symmetrically exterior: {}",
                        weight,
                        step,
                        d_out
                    );
                }
            }
        }

        #[cfg(feature = "font-mode2")]
        #[test]
        fn regression_def_font_06_mode2_csg_union_crossing_and_zero_swallowtails() {
            // 1. '+' (U+002B) interior crossing point & 3D beveled prism MUST have zero seam/air crack!
            let (plus_idx, _, _) = lookup_glyph_mode1('+' as u32);
            let p_seam = Vec2::new(0.296875, 0.397590);
            let sdf_2d = eval_glyph_mode2_sdf_f64(plus_idx, 400, p_seam).unwrap();
            assert!(
                sdf_2d < -0.03,
                "Mode 2 '+' crossing zero-seam persisted: sdf={}",
                sdf_2d
            );
            let style_3d = FontStyle {
                size_em: 1.0,
                weight: 400,
                slant_rad: 0.0,
                extrude_depth: 1.0,
                tracking: 0.0,
                mode: FontMode::Mode2MultiMasterClosed,
                direction: TextDirection::Ltr,
            };
            let sdf_3d = eval_glyph_3d_sdf_f64(
                plus_idx,
                Vec3::new(0.296875, 0.397590, 0.48),
                Vec3::ZERO,
                &style_3d,
                0.05,
            )
            .unwrap();
            assert!(
                sdf_3d < -0.01,
                "Mode 2 '+' 3D bevel air crack persisted: sdf_3d={}",
                sdf_3d
            );

            // Also verify 'X' and '#' crossings are strictly interior negative
            let (x_idx, _, _) = lookup_glyph_mode1('X' as u32);
            assert!(
                eval_glyph_mode2_sdf_f64(x_idx, 400, Vec2::new(21.0 / 64.0, 23.0 / 64.0)).unwrap()
                    < -0.03
            );
            let (hash_idx, _, _) = lookup_glyph_mode1('#' as u32);
            assert!(
                eval_glyph_mode2_sdf_f64(hash_idx, 400, Vec2::new(12.0 / 64.0, 16.0 / 64.0))
                    .unwrap()
                    < -0.03
            );

            // 2. Exhaustive ZERO-swallowtail self-intersection audit across ALL 486 glyphs at w = 500, 700, 900!
            fn orient(p: Vec2, q: Vec2, r: Vec2) -> f64 {
                (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)
            }
            fn segs_strictly_cross(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
                let o1 = orient(a, b, c);
                let o2 = orient(a, b, d);
                let o3 = orient(c, d, a);
                let o4 = orient(c, d, b);
                (o1 * o2 < -1.0e-12) && (o3 * o4 < -1.0e-12)
            }

            let n = glyph_count();
            for weight in [500u16, 700, 900] {
                for g_idx in 0..(n as u16) {
                    let contours = build_mode2_contours(g_idx, weight);
                    for (ci, c) in contours.iter().enumerate() {
                        let mut pts = Vec::with_capacity(c.curves.len() * 4);
                        for q in &c.curves {
                            for k in 0..4 {
                                let u = (k as f64) * 0.25;
                                let mu = 1.0 - u;
                                pts.push(
                                    q.p0 * (mu * mu) + q.p1 * (2.0 * mu * u) + q.p2 * (u * u),
                                );
                            }
                        }
                        let m = pts.len();
                        for i in 0..m {
                            let a = pts[i];
                            let b = pts[(i + 1) % m];
                            for j in (i + 2)..m {
                                if i == 0 && j == m - 1 {
                                    continue;
                                }
                                assert!(
                                    !segs_strictly_cross(a, b, pts[j], pts[(j + 1) % m]),
                                    "Self-intersecting swallowtail on glyph {} contour {} at w={}",
                                    g_idx,
                                    ci,
                                    weight
                                );
                            }
                        }
                    }
                }
            }
        }

        #[test]
        fn regression_def_font_07_zwj_restricts_joining_to_emoji_only() {
            // BMP ASCII/Latin and Arabic letters MUST NOT be consumed across ZWJ!
            assert_eq!(shape_vis_f64("a\u{200D}b", TextDirection::Ltr), "ab");
            assert_eq!(shape_vis_q16("a\u{200D}b", TextDirection::Ltr), "ab");
            assert_eq!(shape_vis_f64("ب\u{200D}ت", TextDirection::Auto), "تب");
            assert_eq!(shape_vis_q16("ب\u{200D}ت", TextDirection::Auto), "تب");

            // BiDi format controls (RLO) MUST NOT be swallowed after ZWJ!
            assert_eq!(
                shape_vis_f64("a\u{200D}\u{202E}BC\u{202C}", TextDirection::Ltr),
                "aCB"
            );
            assert_eq!(
                shape_vis_q16("a\u{200D}\u{202E}BC\u{202C}", TextDirection::Ltr),
                "aCB"
            );
            assert_eq!(
                shape_vis_f64("👨\u{200D}\u{202E}BC\u{202C}", TextDirection::Ltr),
                "👨CB"
            );
            assert_eq!(
                shape_vis_q16("👨\u{200D}\u{202E}BC\u{202C}", TextDirection::Ltr),
                "\u{FFFD}CB"
            );
            assert_eq!(
                shape_vis_f64("😀\u{200D}a", TextDirection::Ltr),
                "😀a"
            );
            assert_eq!(
                shape_vis_q16("😀\u{200D}a", TextDirection::Ltr),
                "\u{FFFD}a"
            );

            // True emoji ZWJ sequences STILL fold into a single cluster mapped to .notdef
            assert_eq!(shape_vis_f64("👨‍👩‍👧", TextDirection::Ltr), "👨");
            assert_eq!(shape_vis_q16("👨‍👩‍👧", TextDirection::Ltr), "\u{FFFD}");
        }

        #[test]
        fn regression_def_font_09_nan_and_overflow_non_finite_guards() {
            // 1. stroke_radius_em_f64 guards NaN & ±Inf cleanly
            assert_eq!(stroke_radius_em_f64(f64::NAN), RHO_0_EM);
            assert_eq!(stroke_radius_em_f64(f64::INFINITY), RHO_0_EM);
            assert_eq!(stroke_radius_em_f64(f64::NEG_INFINITY), RHO_0_EM);

            // 2. kern_pair_f64 rejects finite-input overflow to +Inf
            let (a_idx, _, _) = lookup_glyph_mode1('A' as u32);
            let (v_idx, _, _) = lookup_glyph_mode1('V' as u32);
            let huge_kern_style = FontStyle {
                size_em: f64::MAX,
                tracking: 10.0,
                ..FontStyle::default()
            };
            assert_eq!(
                kern_pair_f64(a_idx, v_idx, &huge_kern_style),
                Err(VuxError::NonFiniteInput)
            );

            // 3. shape_text_run rejects size_em = 1e308 overflow and rolls back out_glyphs cleanly
            let mut glyphs = Vec::new();
            let mut diags = Vec::new();
            let huge_style = FontStyle {
                size_em: 1.0e308,
                ..FontStyle::default()
            };
            assert_eq!(
                shape_text_run("ABCD", &huge_style, &mut glyphs, &mut diags),
                Err(VuxError::NonFiniteInput)
            );
            assert!(
                glyphs.is_empty(),
                "Overflowed shape_text_run leaked partial glyphs: {}",
                glyphs.len()
            );

            // 4. eval_glyph_3d_sdf_f64 rejects size_em = 1e308 overflow on empty space glyph
            let (sp_idx, _, _) = lookup_glyph_mode1(' ' as u32);
            assert_eq!(
                eval_glyph_3d_sdf_f64(sp_idx, Vec3::ZERO, Vec3::ZERO, &huge_style, 0.0),
                Err(VuxError::NonFiniteInput)
            );
        }

        #[cfg(feature = "font-mode2")]
        #[test]
        fn regression_def_font_10_slug_empty_axis_and_zero_f32_band_misses() {
            let n = glyph_count();
            for weight in [100u16, 400, 700, 900] {
                for g_idx in 0..(n as u16) {
                    let slug = pack_slug_bands_f32(g_idx, weight).unwrap();
                    assert_eq!(slug.band_headers.len(), SLUG_BAND_COUNT * 2);
                    // Verify axis flags on ALL glyphs including empty glyphs (U+0020, U+00A0)
                    for b in 0..SLUG_BAND_COUNT {
                        assert_eq!(
                            slug.band_headers[b][2], 0,
                            "Horizontal band {} wrong axis on glyph {} w={}",
                            b, g_idx, weight
                        );
                        assert_eq!(
                            slug.band_headers[SLUG_BAND_COUNT + b][2], 1,
                            "Vertical band {} wrong axis on glyph {} w={}",
                            b, g_idx, weight
                        );
                    }

                    let num_curves = slug.curve_texels.len() / 2;
                    if num_curves == 0 {
                        continue;
                    }
                    let [min_x, min_y, max_x, max_y] = slug.bbox_em;
                    let span_x = (max_x - min_x).max(1.0e-6);
                    let span_y = (max_y - min_y).max(1.0e-6);

                    // Verify 0 horizontal band misses and exact descending f32 max_x sort
                    for b in 0..SLUG_BAND_COUNT {
                        let [off, cnt, _, _] = slug.band_headers[b];
                        let slice = &slug.band_indices[(off as usize)..((off + cnt) as usize)];
                        let mut prev_mx = f32::INFINITY;
                        for &c_id in slice {
                            let t0 = slug.curve_texels[(c_id as usize) * 2];
                            let t1 = slug.curve_texels[(c_id as usize) * 2 + 1];
                            let mx = t0[0].max(t0[2]).max(t1[0]);
                            assert!(mx <= prev_mx, "Unsorted H-band on glyph {} w={}", g_idx, weight);
                            prev_mx = mx;
                        }
                        let h0 = min_y + span_y * (b as f32) / (SLUG_BAND_COUNT as f32);
                        let h1 = min_y + span_y * ((b + 1) as f32) / (SLUG_BAND_COUNT as f32);
                        for c_id in 0..(num_curves as u32) {
                            let t0 = slug.curve_texels[(c_id as usize) * 2];
                            let t1 = slug.curve_texels[(c_id as usize) * 2 + 1];
                            let cy0 = t0[1].min(t0[3]).min(t1[1]);
                            let cy1 = t0[1].max(t0[3]).max(t1[1]);
                            if cy1 > cy0 && cy1 >= h0 && cy0 <= h1 {
                                assert!(
                                    slice.contains(&c_id),
                                    "H-band {} miss on glyph {} w={} curve {} (cy=[{},{}], h=[{},{}])",
                                    b, g_idx, weight, c_id, cy0, cy1, h0, h1
                                );
                            }
                        }
                    }

                    // Verify 0 vertical band misses and exact descending f32 max_y sort
                    for b in 0..SLUG_BAND_COUNT {
                        let [off, cnt, _, _] = slug.band_headers[SLUG_BAND_COUNT + b];
                        let slice = &slug.band_indices[(off as usize)..((off + cnt) as usize)];
                        let mut prev_my = f32::INFINITY;
                        for &c_id in slice {
                            let t0 = slug.curve_texels[(c_id as usize) * 2];
                            let t1 = slug.curve_texels[(c_id as usize) * 2 + 1];
                            let my = t0[1].max(t0[3]).max(t1[1]);
                            assert!(my <= prev_my, "Unsorted V-band on glyph {} w={}", g_idx, weight);
                            prev_my = my;
                        }
                        let v0 = min_x + span_x * (b as f32) / (SLUG_BAND_COUNT as f32);
                        let v1 = min_x + span_x * ((b + 1) as f32) / (SLUG_BAND_COUNT as f32);
                        for c_id in 0..(num_curves as u32) {
                            let t0 = slug.curve_texels[(c_id as usize) * 2];
                            let t1 = slug.curve_texels[(c_id as usize) * 2 + 1];
                            let cx0 = t0[0].min(t0[2]).min(t1[0]);
                            let cx1 = t0[0].max(t0[2]).max(t1[0]);
                            if cx1 > cx0 && cx1 >= v0 && cx0 <= v1 {
                                assert!(
                                    slice.contains(&c_id),
                                    "V-band {} miss on glyph {} w={} curve {} (cx=[{},{}], v=[{},{}])",
                                    b, g_idx, weight, c_id, cx0, cx1, v0, v1
                                );
                            }
                        }
                    }
                }
            }
        }

        #[test]
        fn regression_def_font_11_bold_kerning_knots_bidi_peak_and_linear_fsi() {
            // 1. Bold w=900 'H' + 'H' placed clearance MUST match target d0(900) = 0.125 em (no double-count!)
            let (h_idx, _, _) = lookup_glyph_mode1('H' as u32);
            let hh_gap_900 = placed_min_band_clearance_em(h_idx, h_idx, 900, 0.0)
                .unwrap()
                .expect("HH overlaps");
            let target_900 = 0.08 + 0.02 * (900.0 / 400.0);
            assert!(
                (hh_gap_900 - target_900).abs() < 1.0e-6,
                "Bold w=900 HH double-counted: gap={} vs target={}",
                hh_gap_900,
                target_900
            );

            // 2. All 9 STROKE_RADIUS_Q16_KNOTS match exact rounded f64 stroke_radius_em(w) * 65536
            for w in (100u16..=900).step_by(100) {
                let exact_q16 = (stroke_radius_em(w) * 65536.0 + 0.5) as i32;
                assert_eq!(
                    stroke_radius_q16(w).0,
                    exact_q16,
                    "STROKE_RADIUS_Q16_KNOTS mismatch at w={}",
                    w
                );
            }

            // 3. Peak BiDi depth reporting (250 alternating RLE/LRE -> metric_a == 250, NOT 126!)
            let mut alt_250 = String::with_capacity(501 * 3);
            for i in 0..250 {
                alt_250.push(if i % 2 == 0 { '\u{202B}' } else { '\u{202A}' });
            }
            alt_250.push('X');
            for _ in 0..250 {
                alt_250.push('\u{202C}');
            }
            let mut glyphs = Vec::new();
            let mut diags = Vec::new();
            let style = FontStyle::default();
            let (_, len_f64) = shape_text_run(&alt_250, &style, &mut glyphs, &mut diags).unwrap();
            assert_eq!(len_f64, 1);
            let clamp_diag = diags
                .iter()
                .find(|d| d.code == VuxWarningCode::BidiDepthClamped)
                .expect("BidiDepthClamped emitted");
            assert_eq!(
                clamp_diag.metric_a, 250.0,
                "Expected peak BiDi depth 250.0, got {}",
                clamp_diag.metric_a
            );

            // Same peak BiDi depth check on Class 1A Q16 shaper
            let mut out_g = [PositionedGlyphQ16 {
                glyph_idx: 0,
                pen_x: Q16_ZERO,
                pen_y: Q16_ZERO,
                scale_q16: Q16_ONE,
                weight: 400,
                flags: 0,
            }; 8];
            let mut out_d = [VuxDiagnosticQ16 {
                code: VuxWarningCode::DepthCapExceeded,
                node_id: 0,
                metric_a: Q16_ZERO,
                metric_b: Q16_ZERO,
            }; 8];
            let (ng_q, nd_q, _) = shape_text_run_q16(
                &alt_250,
                Q16_ONE,
                400,
                Q16_ZERO,
                TextDirection::Ltr,
                &mut out_g,
                &mut out_d,
            )
            .unwrap();
            assert_eq!(ng_q, 1);
            assert!(out_d[..nd_q].iter().any(|d| {
                d.code == VuxWarningCode::BidiDepthClamped && d.metric_a == Q16::from_int(250)
            }));

            // 4. Linear O(N) FSI resolver handles nested 5000-FSI chain + shielded inner isolates!
            assert_eq!(
                shape_vis_f64("\u{2068}   \u{2066}Hi\u{2069} שלום\u{2069}", TextDirection::Ltr),
                "םולש Hi   "
            );
            assert_eq!(
                shape_vis_q16("\u{2068}   \u{2066}Hi\u{2069} שלום\u{2069}", TextDirection::Ltr),
                "םולש Hi   "
            );

            let mut deep_fsi = String::with_capacity(10_005 * 3);
            for _ in 0..5_000 {
                deep_fsi.push('\u{2068}');
            }
            deep_fsi.push('ש');
            for _ in 0..5_000 {
                deep_fsi.push('\u{2069}');
            }
            glyphs.clear();
            diags.clear();
            let (_, lf) = shape_text_run(&deep_fsi, &style, &mut glyphs, &mut diags).unwrap();
            assert_eq!(lf, 1);
            assert!(
                diags
                    .iter()
                    .any(|d| d.code == VuxWarningCode::BidiDepthClamped && d.metric_a >= 5000.0)
            );
            let (ng_fsi, nd_fsi, _) = shape_text_run_q16(
                &deep_fsi,
                Q16_ONE,
                400,
                Q16_ZERO,
                TextDirection::Ltr,
                &mut out_g,
                &mut out_d,
            )
            .unwrap();
            assert_eq!(ng_fsi, 1);
            assert!(out_d[..nd_fsi].iter().any(|d| {
                d.code == VuxWarningCode::BidiDepthClamped && d.metric_a.0 >= Q16::from_int(5000).0
            }));
        }

        #[test]
        fn p0_stress07_mode1_fitzpatrick_clustering_and_arabic_presentation_forms() {
            // 1. Fitzpatrick skin-tone modifiers (`U+1F3FB..=U+1F3FF`) attach to emoji base
            //    without emitting stray `.notdef` boxes or breaking emoji ZWJ sequences!
            assert!(is_emoji_modifier('\u{1F3FD}'));
            let thumbs: Vec<_> = grapheme_clusters("👍🏽").collect();
            assert_eq!(thumbs.len(), 1, "emoji + Fitzpatrick modifier must form 1 cluster");
            assert_eq!(thumbs[0].slice, "👍🏽");

            let scientist: Vec<_> = grapheme_clusters("👩🏽‍🔬").collect();
            assert_eq!(
                scientist.len(),
                1,
                "emoji + Fitzpatrick modifier + ZWJ + emoji must form 1 cluster"
            );
            assert_eq!(scientist[0].slice, "👩🏽‍🔬");

            // Shaping via both f64 and Q16 produces exactly 1 positioned glyph per modified emoji cluster
            let style = FontStyle::default();
            let mut glyphs = Vec::new();
            let mut diags = Vec::new();
            let (_, n_f64) = shape_text_run("A👍🏽B👩🏽‍🔬C", &style, &mut glyphs, &mut diags).unwrap();
            assert_eq!(n_f64, 5, "A + 👍🏽 + B + 👩🏽‍🔬 + C must emit exactly 5 clusters (zero stray modifiers)");

            let mut out_g = [PositionedGlyphQ16 {
                glyph_idx: 0,
                pen_x: Q16_ZERO,
                pen_y: Q16_ZERO,
                scale_q16: Q16_ONE,
                weight: 400,
                flags: 0,
            }; 16];
            let mut out_d = [VuxDiagnosticQ16 {
                code: VuxWarningCode::DepthCapExceeded,
                node_id: 0,
                metric_a: Q16_ZERO,
                metric_b: Q16_ZERO,
            }; 8];
            let (n_q16, _, _) = shape_text_run_q16(
                "A👍🏽B👩🏽‍🔬C",
                Q16_ONE,
                400,
                Q16_ZERO,
                TextDirection::Ltr,
                &mut out_g,
                &mut out_d,
            )
            .unwrap();
            assert_eq!(n_q16, 5);

            // 2. Arabic Presentation Forms-B resolve to exact Mode 1 analytical base strokes (not .notdef!)
            let (beh_base_idx, beh_base_meta, _) = lookup_glyph_mode1(0x0628);
            let (beh_init_idx, beh_init_meta, _) = lookup_glyph_mode1(0xFE91);
            let (beh_med_idx, _, _) = lookup_glyph_mode1(0xFE92);
            assert!(!beh_base_meta.is_notdef(), "Arabic Beh must exist in Mode 1 ROM");
            assert_eq!(beh_init_idx, beh_base_idx, "U+FE91 Beh Initial must map to Mode 1 Beh");
            assert_eq!(beh_med_idx, beh_base_idx, "U+FE92 Beh Medial must map to Mode 1 Beh");
            assert!(!beh_init_meta.is_notdef());

            let (meem_base_idx, _, _) = lookup_glyph_mode1(0x0645);
            let (meem_init_idx, meem_init_meta, _) = lookup_glyph_mode1(0xFEE3);
            assert_eq!(meem_init_idx, meem_base_idx);
            assert!(!meem_init_meta.is_notdef());

            // 3. Deterministic Arabic contextual joining forms for "مرحبا" (Meem-Reh-Hah-Beh-Alef)
            assert_eq!(
                arabic_contextual_form(None, 'م', Some('ر')),
                ArabicJoiningForm::Initial
            );
            assert_eq!(
                arabic_contextual_form(Some('م'), 'ر', Some('ح')),
                ArabicJoiningForm::Final
            );
            assert_eq!(
                arabic_contextual_form(Some('ر'), 'ح', Some('ب')),
                ArabicJoiningForm::Initial
            );
            assert_eq!(
                arabic_contextual_form(Some('ح'), 'ب', Some('ا')),
                ArabicJoiningForm::Medial
            );
            assert_eq!(
                arabic_contextual_form(Some('ب'), 'ا', None),
                ArabicJoiningForm::Final
            );
        }
    }
}
