//! Pure-Rust `#![no_std]` UAX #9 BiDi run ordering, UAX #29 basic grapheme cluster iteration,
//! Zalgo combining-mark cap (`MAX_COMBINING_MARKS = 8`), orphan combining guard, astral `.notdef`
//! fallback, and zero-copy flat SoA text shapers (`PositionedGlyphQ16` and `PositionedGlyph`).

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(all(feature = "alloc", feature = "f64"))]
use alloc::vec::Vec;

use vux_math::{
    PositionedGlyphQ16, Q16, Q16_ZERO, VuxDiagnosticQ16, VuxError, VuxWarningCode, q16_add,
    q16_mul,
};

use crate::kerning::{effective_advance_q16, kern_pair_q16};
use crate::metrics::TextDirection;
use crate::rom_mode1::{GLYPH_FLAG_COMBINING, lookup_glyph_mode1};

#[cfg(all(feature = "alloc", feature = "f64"))]
use crate::kerning::{effective_advance_em, kern_pair_f64};
#[cfg(all(feature = "alloc", feature = "f64"))]
use crate::metrics::{FontStyle, MAX_SLANT_RAD};
#[cfg(all(feature = "alloc", feature = "f64"))]
use vux_math::{PositionedGlyph, VuxDiagnostic, abs_f64, require_finite};

/// Hard UAX #9 maximum explicit BiDi embedding / isolate nesting depth (`VUX-SPEC-03` §3.2.2).
pub const MAX_BIDI_DEPTH: u8 = 125;

/// Hard UAX #29 Zalgo defense combining-mark stack cap per base grapheme (`VUX-SPEC-03` §3.2.2).
pub const MAX_COMBINING_MARKS: u8 = 8;

/// Maximum grapheme clusters processed per zero-alloc Class 1A stack chunk.
const MAX_Q16_SHAPER_CLUSTERS: usize = 128;

/// Vertical em stacking step per additional combining mark on the same base glyph.
const COMBINING_STACK_STEP_Q16: Q16 = Q16(7_864); // 0.12 em
#[cfg(all(feature = "alloc", feature = "f64"))]
const COMBINING_STACK_STEP_EM: f64 = 0.12;

/// Safe synthetic cell advance for orphan combining marks with no base glyph (`0.40 em`).
const ORPHAN_CELL_ADVANCE_Q16: Q16 = Q16(26_214);
#[cfg(all(feature = "alloc", feature = "f64"))]
const ORPHAN_CELL_ADVANCE_EM: f64 = 0.40;

// ============================================================================
// Unicode Classification Helpers (UAX #9 BiDi + UAX #29 Combining/Grapheme)
// ============================================================================

/// Returns `true` for Unicode combining marks (diacritics, Hebrew nikud, Arabic harakat,
/// variation selectors).
#[inline]
pub const fn is_combining_mark(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06ED
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xE0100..=0xE01EF
    )
}

/// Returns `true` for invisible explicit BiDi formatting/isolate/override control characters.
#[inline]
pub const fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch as u32,
        0x061C | 0x200E | 0x200F | 0x202A..=0x202E | 0x2066..=0x2069
    )
}

/// Mirrors paired brackets/chevrons in RTL visual runs (UAX #9 L4).
#[inline]
pub const fn mirror_rtl_char(ch: char) -> char {
    match ch {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '（' => '）',
        '）' => '（',
        _ => ch,
    }
}

/// Simplified UAX #9 directional class (including numeric separators/terminators for W4–W7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BidiClass {
    L,   // Strong Left-to-Right
    R,   // Strong Right-to-Left (Hebrew)
    Al,  // Strong Right-to-Left Arabic
    En,  // European Number (0-9)
    An,  // Arabic-Indic Number (٠-٩)
    Es,  // European Number Separator (+, -)
    Et,  // European Number Terminator (#, $, %, °, ±, ¢, £, ¤, ¥, €)
    Cs,  // Common Number Separator (,, ., /, :, NBSP)
    Nsm, // Non-Spacing Mark
    Ws,  // Whitespace
    On,  // Other Neutral
    Lre,
    Rle,
    Lro,
    Rlo,
    Pdf,
    Lri,
    Rli,
    Fsi,
    Pdi,
}

/// Classifies a Unicode scalar value into its UAX #9 `BidiClass`.
#[inline]
pub const fn classify_bidi(ch: char) -> BidiClass {
    let cp = ch as u32;
    match cp {
        0x202A => BidiClass::Lre,
        0x202B => BidiClass::Rle,
        0x202C => BidiClass::Pdf,
        0x202D => BidiClass::Lro,
        0x202E => BidiClass::Rlo,
        0x2066 => BidiClass::Lri,
        0x2067 => BidiClass::Rli,
        0x2068 => BidiClass::Fsi,
        0x2069 => BidiClass::Pdi,
        0x200E => BidiClass::L,
        0x200F => BidiClass::R,
        0x061C => BidiClass::Al,
        0x0030..=0x0039 => BidiClass::En,
        0x0660..=0x0669 => BidiClass::An,
        0x002B | 0x002D => BidiClass::Es,
        0x0023..=0x0025 | 0x00A2..=0x00A5 | 0x00B0 | 0x00B1 | 0x20AC => BidiClass::Et,
        0x002C | 0x002E | 0x002F | 0x003A | 0x00A0 => BidiClass::Cs,
        0x0009 | 0x000C | 0x0020 | 0x3000 => BidiClass::Ws,
        _ if is_combining_mark(ch) => BidiClass::Nsm,
        0x0590..=0x05FF | 0xFB1D..=0xFB4F => BidiClass::R,
        0x0600..=0x06FF | 0x0750..=0x077F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => BidiClass::Al,
        0x0041..=0x005A
        | 0x0061..=0x007A
        | 0x00C0..=0x00D6
        | 0x00D8..=0x00F6
        | 0x00F8..=0x02FF
        | 0x0370..=0x058F
        | 0x3040..=0x30FF
        | 0x4E00..=0x9FFF => BidiClass::L,
        _ => BidiClass::On,
    }
}

/// Returns `true` for astral/Emoji/Extended_Pictographic scalar values eligible for
/// UAX #29 GB11 ZWJ (`U+200D`) grapheme cluster joining.
///
/// Strictly excludes ASCII, Latin, Arabic, Hebrew, CJK, and all BiDi formatting controls.
#[inline]
const fn is_zwj_emoji_scalar(ch: char) -> bool {
    let cp = ch as u32;
    matches!(cp, 0x2600..=0x27BF | 0x1F000..=0x1FAFF)
}

/// Returns `true` for Unicode Fitzpatrick skin-tone emoji modifiers (`U+1F3FB..=U+1F3FF`).
#[inline]
pub const fn is_emoji_modifier(ch: char) -> bool {
    matches!(ch as u32, 0x1F3FB..=0x1F3FF)
}

/// Arabic contextual joining form for Mode 1 script shaping (`VUX-STRESS-07`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArabicJoiningForm {
    Isolated,
    Initial,
    Medial,
    Final,
}

/// Unicode Arabic joining class (subset covering `U+0621..=U+064A`, Tatweel `U+0640`, and harakat).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArabicJoiningType {
    NonJoining,
    RightJoining,
    DualJoining,
    Transparent,
}

/// Classifies an Arabic character into its Unicode ArabicShaping joining class.
#[inline]
pub const fn arabic_joining_type(ch: char) -> ArabicJoiningType {
    let cp = crate::rom_mode1::normalize_arabic_presentation_form(ch as u32);
    if is_combining_mark(ch) || cp == 0x200D {
        return ArabicJoiningType::Transparent;
    }
    match cp {
        // Right-joining Arabic letters (Alef, Teh Marbuta, Dal, Thal, Reh, Zain, Waw, Alef Maksura)
        0x0622..=0x0625 | 0x0627 | 0x0629 | 0x062F..=0x0632 | 0x0648 => {
            ArabicJoiningType::RightJoining
        }
        // Dual-joining Arabic letters + Tatweel (`U+0640`)
        0x0626
        | 0x0628
        | 0x062A..=0x062E
        | 0x0633..=0x063A
        | 0x0640..=0x0647
        | 0x0649..=0x064A => ArabicJoiningType::DualJoining,
        _ => ArabicJoiningType::NonJoining,
    }
}

/// Computes the deterministic Arabic contextual joining form of `curr` given logical
/// neighbors `prev` (preceding non-transparent char) and `next` (following non-transparent char).
#[inline]
pub const fn arabic_contextual_form(
    prev: Option<char>,
    curr: char,
    next: Option<char>,
) -> ArabicJoiningForm {
    let curr_t = arabic_joining_type(curr);
    let joins_right = match curr_t {
        ArabicJoiningType::RightJoining | ArabicJoiningType::DualJoining => match prev {
            Some(p) => matches!(arabic_joining_type(p), ArabicJoiningType::DualJoining),
            None => false,
        },
        _ => false,
    };
    let joins_left = match curr_t {
        ArabicJoiningType::DualJoining => match next {
            Some(n) => matches!(
                arabic_joining_type(n),
                ArabicJoiningType::RightJoining | ArabicJoiningType::DualJoining
            ),
            None => false,
        },
        _ => false,
    };
    match (joins_right, joins_left) {
        (true, true) => ArabicJoiningForm::Medial,
        (true, false) => ArabicJoiningForm::Final,
        (false, true) => ArabicJoiningForm::Initial,
        (false, false) => ArabicJoiningForm::Isolated,
    }
}

// ============================================================================
// UAX #29 Basic Grapheme Cluster Iterator (Zero-Alloc #![no_std])
// ============================================================================

/// A UAX #29 basic grapheme cluster parsed zero-copy from UTF-8 `&str`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphemeCluster<'a> {
    /// Original UTF-8 slice covering this cluster.
    pub slice: &'a str,
    /// Leading scalar value (base glyph, or leading orphan combining mark).
    pub base: char,
    /// `true` when this cluster began with an orphan combining mark without a preceding base.
    pub is_orphan_combining: bool,
    /// Total number of trailing combining marks attached (before clamping to `MAX_COMBINING_MARKS`).
    pub total_combining_marks: usize,
    /// Rendered combining marks capped strictly to `MAX_COMBINING_MARKS` (`8`).
    pub rendered_marks: [char; MAX_COMBINING_MARKS as usize],
    /// Count of valid entries in `rendered_marks` (`<= MAX_COMBINING_MARKS`).
    pub rendered_mark_len: u8,
}

/// Zero-allocation `#![no_std]` UAX #29 basic grapheme cluster iterator.
///
/// Groups base characters with trailing combining marks, folds ZWJ (`U+200D`) astral emoji
/// chains into a single cluster, isolates orphan leading combining marks cleanly, and caps
/// stored combining marks at `MAX_COMBINING_MARKS = 8` (while recording exact total count).
pub struct GraphemeClusterIter<'a> {
    rest: &'a str,
}

impl<'a> GraphemeClusterIter<'a> {
    #[inline]
    pub const fn new(text: &'a str) -> Self {
        Self { rest: text }
    }
}

impl<'a> Iterator for GraphemeClusterIter<'a> {
    type Item = GraphemeCluster<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut iter = self.rest.char_indices();
        let (_, first) = iter.next()?;
        let mut end = first.len_utf8();

        // BiDi controls are emitted as standalone 1-char control clusters so level state updates cleanly.
        if is_bidi_control(first) {
            let slice = &self.rest[..end];
            self.rest = &self.rest[end..];
            return Some(GraphemeCluster {
                slice,
                base: first,
                is_orphan_combining: false,
                total_combining_marks: 0,
                rendered_marks: ['\0'; MAX_COMBINING_MARKS as usize],
                rendered_mark_len: 0,
            });
        }

        let mut rendered_marks = ['\0'; MAX_COMBINING_MARKS as usize];
        let mut rendered_mark_len = 0u8;
        let mut total_combining = 0usize;
        let is_orphan = is_combining_mark(first);

        if is_orphan {
            // Orphan combining mark run: collect consecutive combining marks safely (capped at 8).
            rendered_marks[0] = first;
            rendered_mark_len = 1;
            total_combining = 1;
            for (idx, ch) in iter {
                if is_combining_mark(ch) {
                    total_combining += 1;
                    if (rendered_mark_len as usize) < (MAX_COMBINING_MARKS as usize) {
                        rendered_marks[rendered_mark_len as usize] = ch;
                        rendered_mark_len += 1;
                    }
                    end = idx + ch.len_utf8();
                } else {
                    break;
                }
            }
            let slice = &self.rest[..end];
            self.rest = &self.rest[end..];
            return Some(GraphemeCluster {
                slice,
                base: first,
                is_orphan_combining: true,
                total_combining_marks: total_combining,
                rendered_marks,
                rendered_mark_len,
            });
        }

        // Standard base character: attach trailing combining marks, Fitzpatrick skin-tone
        // modifiers (UAX #29 Extend), and strictly emoji ZWJ sequences (GB11).
        let is_emoji_base = is_zwj_emoji_scalar(first);
        let mut expect_emoji_after_zwj = false;
        for (idx, ch) in iter {
            if expect_emoji_after_zwj {
                expect_emoji_after_zwj = false;
                if is_zwj_emoji_scalar(ch) && !is_bidi_control(ch) {
                    // UAX #29 GB11: Extended_Pictographic Extend* ZWJ × Extended_Pictographic
                    end = idx + ch.len_utf8();
                    continue;
                }
                if is_combining_mark(ch) {
                    total_combining += 1;
                    if (rendered_mark_len as usize) < (MAX_COMBINING_MARKS as usize) {
                        rendered_marks[rendered_mark_len as usize] = ch;
                        rendered_mark_len += 1;
                    }
                    end = idx + ch.len_utf8();
                    continue;
                }
                break;
            }
            if is_emoji_base && is_emoji_modifier(ch) {
                // UAX #29 GB9: Attach Fitzpatrick skin-tone modifier (`U+1F3FB..=U+1F3FF`) to emoji base
                // without splitting the grapheme cluster or breaking a following ZWJ sequence!
                end = idx + ch.len_utf8();
            } else if ch == '\u{200D}' {
                // UAX #29 GB9: × ZWJ, but only arm GB11 joining when base is emoji/pictographic.
                end = idx + ch.len_utf8();
                if is_emoji_base {
                    expect_emoji_after_zwj = true;
                }
            } else if is_combining_mark(ch) {
                total_combining += 1;
                if (rendered_mark_len as usize) < (MAX_COMBINING_MARKS as usize) {
                    rendered_marks[rendered_mark_len as usize] = ch;
                    rendered_mark_len += 1;
                }
                end = idx + ch.len_utf8();
            } else {
                break;
            }
        }

        let slice = &self.rest[..end];
        self.rest = &self.rest[end..];
        Some(GraphemeCluster {
            slice,
            base: first,
            is_orphan_combining: false,
            total_combining_marks: total_combining,
            rendered_marks,
            rendered_mark_len,
        })
    }
}

/// Returns a zero-allocation iterator over UAX #29 basic grapheme clusters.
#[inline]
pub const fn grapheme_clusters(text: &str) -> GraphemeClusterIter<'_> {
    GraphemeClusterIter::new(text)
}

// ============================================================================
// Pure-Rust #![no_std] UAX #9 BiDi Level Resolver (Fixed Stack, Cap 125)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverrideStatus {
    Neutral,
    Ltr,
    Rtl,
}

#[derive(Debug, Clone, Copy)]
struct BidiStackEntry {
    level: u8,
    override_status: OverrideStatus,
    is_isolate: bool,
    isolate_seq: u16,
}

/// Internal visual item representing one displayable grapheme cluster with resolved BiDi level.
#[derive(Debug, Clone, Copy)]
struct BidiClusterItem {
    base: char,
    is_orphan_combining: bool,
    rendered_marks: [char; MAX_COMBINING_MARKS as usize],
    rendered_mark_len: u8,
    bidi_class: BidiClass,
    level: u8,
    isolate_seq: u16,
}

/// Resolves paragraph base level (`0` = LTR, `1` = RTL) for `direction`.
pub fn resolve_paragraph_level(text: &str, direction: TextDirection) -> u8 {
    match direction {
        TextDirection::Ltr => 0,
        TextDirection::Rtl => 1,
        TextDirection::Auto => {
            let mut isolate_depth = 0u32;
            for ch in text.chars() {
                match classify_bidi(ch) {
                    BidiClass::Lri | BidiClass::Rli | BidiClass::Fsi => {
                        isolate_depth = isolate_depth.saturating_add(1);
                    }
                    BidiClass::Pdi => {
                        isolate_depth = isolate_depth.saturating_sub(1);
                    }
                    BidiClass::L if isolate_depth == 0 => return 0,
                    BidiClass::R | BidiClass::Al if isolate_depth == 0 => return 1,
                    _ => {}
                }
            }
            0
        }
    }
}

/// Linear `O(N)` zero-alloc FSI (`U+2068`) direction table for `#![no_std]` Class 1A shaping.
///
/// Resolves up to 1024 `FSI` isolates per linear pass using a fixed `MAX_BIDI_DEPTH + 1` stack.
struct FsiTableQ16 {
    bits: [u64; 16],
    window_start: usize,
    window_end: usize,
}

impl FsiTableQ16 {
    const WINDOW_CAP: usize = 16 * 64;

    fn build_from(slice: &str, start_ord: usize) -> Self {
        let mut bits = [0u64; 16];
        let mut stack: [Option<(u16, bool)>; (MAX_BIDI_DEPTH as usize) + 1] =
            [None; (MAX_BIDI_DEPTH as usize) + 1];
        let mut sp = 0usize;
        let mut overflow = 0u32;
        let mut seen = 0usize;

        for ch in slice.chars() {
            match classify_bidi(ch) {
                BidiClass::Fsi => {
                    let slot = if seen < Self::WINDOW_CAP {
                        let s = Some((seen as u16, false));
                        seen += 1;
                        s
                    } else {
                        None
                    };
                    if overflow == 0 && sp < stack.len() {
                        stack[sp] = slot;
                        sp += 1;
                    } else {
                        overflow = overflow.saturating_add(1);
                    }
                }
                BidiClass::Lri | BidiClass::Rli => {
                    if overflow == 0 && sp < stack.len() {
                        stack[sp] = None;
                        sp += 1;
                    } else {
                        overflow = overflow.saturating_add(1);
                    }
                }
                BidiClass::Pdi => {
                    if overflow > 0 {
                        overflow -= 1;
                    } else {
                        sp = sp.saturating_sub(1);
                    }
                    if seen >= Self::WINDOW_CAP && sp == 0 && overflow == 0 {
                        break;
                    }
                }
                BidiClass::L if overflow == 0 && sp > 0 => {
                    if let Some((_, resolved)) = &mut stack[sp - 1]
                        && !*resolved
                    {
                        *resolved = true;
                    }
                }
                BidiClass::R | BidiClass::Al if overflow == 0 && sp > 0 => {
                    if let Some((slot_idx, resolved)) = &mut stack[sp - 1]
                        && !*resolved
                    {
                        *resolved = true;
                        let idx = *slot_idx as usize;
                        bits[idx >> 6] |= 1u64 << (idx & 63);
                    }
                }
                _ => {}
            }
        }

        Self {
            bits,
            window_start: start_ord,
            window_end: start_ord.saturating_add(seen),
        }
    }

    #[inline]
    fn is_rtl(&self, ord: usize) -> bool {
        if ord < self.window_start || ord >= self.window_end {
            return false;
        }
        let rel = ord - self.window_start;
        (self.bits[rel >> 6] & (1u64 << (rel & 63))) != 0
    }
}

/// Linear `O(N)` single-pass FSI (`U+2068`) direction precomputation for host `alloc` shaping.
#[cfg(all(feature = "alloc", feature = "f64"))]
fn precompute_fsi_rtl_alloc(text: &str) -> Vec<bool> {
    let mut out = Vec::new();
    let mut open_stack: Vec<Option<(usize, bool)>> = Vec::new();
    for ch in text.chars() {
        match classify_bidi(ch) {
            BidiClass::Fsi => {
                let ord = out.len();
                out.push(false);
                open_stack.push(Some((ord, false)));
            }
            BidiClass::Lri | BidiClass::Rli => {
                open_stack.push(None);
            }
            BidiClass::Pdi => {
                let _ = open_stack.pop();
            }
            BidiClass::L => {
                if let Some(Some((_, resolved))) = open_stack.last_mut()
                    && !*resolved
                {
                    *resolved = true;
                }
            }
            BidiClass::R | BidiClass::Al => {
                if let Some(Some((ord, resolved))) = open_stack.last_mut()
                    && !*resolved
                {
                    *resolved = true;
                    out[*ord] = true;
                }
            }
            _ => {}
        }
    }
    out
}

#[inline]
fn next_even_level(lvl: u8) -> Option<u8> {
    let next = (lvl + 2) & !1;
    if next <= MAX_BIDI_DEPTH {
        Some(next)
    } else {
        None
    }
}

#[inline]
fn next_odd_level(lvl: u8) -> Option<u8> {
    let next = (lvl + 1) | 1;
    if next <= MAX_BIDI_DEPTH {
        Some(next)
    } else {
        None
    }
}

/// Resolves UAX #9 weak types (W1–W7) and neutrals (N1–N2) on a single isolating level run.
fn resolve_weak_and_neutral_run(run: &mut [BidiClusterItem], run_level: u8) {
    let len = run.len();
    if len == 0 {
        return;
    }
    let emb_dir = if (run_level & 1) == 0 {
        BidiClass::L
    } else {
        BidiClass::R
    };
    let sos = emb_dir;
    let eos = emb_dir;

    // W1: Nonspacing marks (NSM) take the type of the preceding character (or sos).
    let mut prev = sos;
    for item in run.iter_mut() {
        if item.bidi_class == BidiClass::Nsm {
            item.bidi_class = prev;
        } else {
            prev = item.bidi_class;
        }
    }

    // W2: European numbers (EN) change to Arabic numbers (AN) when preceded by strong AL.
    let mut last_strong_w2 = sos;
    for item in run.iter_mut() {
        match item.bidi_class {
            BidiClass::L | BidiClass::R | BidiClass::Al => last_strong_w2 = item.bidi_class,
            BidiClass::En if last_strong_w2 == BidiClass::Al => {
                item.bidi_class = BidiClass::An;
            }
            _ => {}
        }
    }

    // W3: Change all ALs to R.
    for item in run.iter_mut() {
        if item.bidi_class == BidiClass::Al {
            item.bidi_class = BidiClass::R;
        }
    }

    // W4: Single ES between EN..EN -> EN; single CS between EN..EN -> EN or AN..AN -> AN.
    if len >= 3 {
        for i in 1..(len - 1) {
            let p = run[i - 1].bidi_class;
            let nx = run[i + 1].bidi_class;
            match run[i].bidi_class {
                BidiClass::Es if p == BidiClass::En && nx == BidiClass::En => {
                    run[i].bidi_class = BidiClass::En;
                }
                BidiClass::Cs if p == BidiClass::En && nx == BidiClass::En => {
                    run[i].bidi_class = BidiClass::En;
                }
                BidiClass::Cs if p == BidiClass::An && nx == BidiClass::An => {
                    run[i].bidi_class = BidiClass::An;
                }
                _ => {}
            }
        }
    }

    // W5: Sequence of European terminators (ET) adjacent to EN changes to all EN.
    let mut i = 0usize;
    while i < len {
        if run[i].bidi_class == BidiClass::Et {
            let start = i;
            while i < len && run[i].bidi_class == BidiClass::Et {
                i += 1;
            }
            let adj_before = start > 0 && run[start - 1].bidi_class == BidiClass::En;
            let adj_after = i < len && run[i].bidi_class == BidiClass::En;
            if adj_before || adj_after {
                for it in &mut run[start..i] {
                    it.bidi_class = BidiClass::En;
                }
            }
        } else {
            i += 1;
        }
    }

    // W6: Remaining separators and terminators (ES, ET, CS) change to ON.
    for item in run.iter_mut() {
        if matches!(
            item.bidi_class,
            BidiClass::Es | BidiClass::Et | BidiClass::Cs
        ) {
            item.bidi_class = BidiClass::On;
        }
    }

    // W7: Search backward from each EN to first strong type (L, R, or sos); if L -> EN becomes L.
    let mut last_strong_w7 = sos;
    for item in run.iter_mut() {
        match item.bidi_class {
            BidiClass::L => last_strong_w7 = BidiClass::L,
            BidiClass::R => last_strong_w7 = BidiClass::R,
            BidiClass::En if last_strong_w7 == BidiClass::L => {
                item.bidi_class = BidiClass::L;
            }
            _ => {}
        }
    }

    // N1–N2: Resolve contiguous runs of neutrals (WS, ON) in O(N) time.
    // Surrounding EN/AN act as R per UAX #9 N1; mismatched sides adopt emb_dir per N2.
    let mut j = 0usize;
    while j < len {
        if matches!(run[j].bidi_class, BidiClass::Ws | BidiClass::On) {
            let start = j;
            while j < len && matches!(run[j].bidi_class, BidiClass::Ws | BidiClass::On) {
                j += 1;
            }
            let prev_dir = if start == 0 {
                sos
            } else {
                match run[start - 1].bidi_class {
                    BidiClass::L => BidiClass::L,
                    BidiClass::R | BidiClass::En | BidiClass::An => BidiClass::R,
                    _ => emb_dir,
                }
            };
            let next_dir = if j >= len {
                eos
            } else {
                match run[j].bidi_class {
                    BidiClass::L => BidiClass::L,
                    BidiClass::R | BidiClass::En | BidiClass::An => BidiClass::R,
                    _ => emb_dir,
                }
            };
            let resolved = if prev_dir == next_dir {
                prev_dir
            } else {
                emb_dir
            };
            for it in &mut run[start..j] {
                it.bidi_class = resolved;
            }
        } else {
            j += 1;
        }
    }
}

/// Resolves weak/neutral classes per isolating level run and applies UAX #9 I1–I2, L4, L2 in place.
fn resolve_and_reorder_bidi(items: &mut [BidiClusterItem], base_level: u8) {
    let n = items.len();
    if n == 0 {
        return;
    }

    // Scope W1–W7 and N1–N2 strictly per contiguous (level, isolate_seq) run so strong types
    // never leak across isolate (LRI/RLI/FSI/PDI) or explicit embedding boundaries.
    let mut r_start = 0usize;
    while r_start < n {
        let run_level = items[r_start].level;
        let run_seq = items[r_start].isolate_seq;
        let mut r_end = r_start + 1;
        while r_end < n && items[r_end].level == run_level && items[r_end].isolate_seq == run_seq {
            r_end += 1;
        }
        resolve_weak_and_neutral_run(&mut items[r_start..r_end], run_level);
        r_start = r_end;
    }

    // I1–I2: Implicit resolved levels
    let mut max_level = base_level;
    let mut min_odd = u8::MAX;
    for item in items.iter_mut() {
        let lvl = item.level;
        let new_lvl = if (lvl & 1) == 0 {
            match item.bidi_class {
                BidiClass::R => lvl.saturating_add(1),
                BidiClass::An | BidiClass::En => lvl.saturating_add(2),
                _ => lvl,
            }
        } else {
            match item.bidi_class {
                BidiClass::L | BidiClass::En | BidiClass::An => lvl.saturating_add(1),
                _ => lvl,
            }
        };
        let clamped = if new_lvl > MAX_BIDI_DEPTH + 2 {
            MAX_BIDI_DEPTH + 2
        } else {
            new_lvl
        };
        item.level = clamped;
        if clamped > max_level {
            max_level = clamped;
        }
        if (clamped & 1) == 1 && clamped < min_odd {
            min_odd = clamped;
        }
    }

    // L4: Mirror paired brackets on odd (RTL) visual levels
    for item in items.iter_mut() {
        if (item.level & 1) == 1 && !item.is_orphan_combining {
            item.base = mirror_rtl_char(item.base);
        }
    }

    // L2: Visual reordering from max_level down to min_odd
    if min_odd <= max_level {
        let mut target = max_level;
        while target >= min_odd {
            let mut idx = 0usize;
            while idx < n {
                if items[idx].level >= target {
                    let start = idx;
                    while idx < n && items[idx].level >= target {
                        idx += 1;
                    }
                    items[start..idx].reverse();
                } else {
                    idx += 1;
                }
            }
            if target == 0 {
                break;
            }
            target -= 1;
        }
    }
}

/// Explicit BiDi stack processor feeding `BidiClusterItem`s into a caller callback (zero heap!).
struct BidiStateMachine {
    stack: [BidiStackEntry; (MAX_BIDI_DEPTH as usize) + 1],
    sp: usize,
    overflow_isolate_count: u32,
    overflow_embedding_count: u32,
    valid_isolate_count: u32,
    depth_clamped_max: u32,
    next_isolate_seq: u16,
}

impl BidiStateMachine {
    fn new(base_level: u8) -> Self {
        let mut stack = [BidiStackEntry {
            level: base_level,
            override_status: OverrideStatus::Neutral,
            is_isolate: false,
            isolate_seq: 0,
        }; (MAX_BIDI_DEPTH as usize) + 1];
        stack[0].level = base_level;
        Self {
            stack,
            sp: 0,
            overflow_isolate_count: 0,
            overflow_embedding_count: 0,
            valid_isolate_count: 0,
            depth_clamped_max: 0,
            next_isolate_seq: 1,
        }
    }

    #[inline]
    fn top(&self) -> BidiStackEntry {
        self.stack[self.sp]
    }

    #[inline]
    fn will_overflow_isolate(&self) -> bool {
        self.overflow_isolate_count > 0
            || self.overflow_embedding_count > 0
            || self.sp + 1 >= self.stack.len()
    }

    fn process_control(&mut self, cls: BidiClass, fsi_is_rtl: bool) -> bool {
        let cur = self.top();
        let mut clamped_now = false;
        match cls {
            BidiClass::Lre | BidiClass::Rle | BidiClass::Lro | BidiClass::Rlo => {
                let next_lvl = match cls {
                    BidiClass::Lre | BidiClass::Lro => next_even_level(cur.level),
                    _ => next_odd_level(cur.level),
                };
                let ov = match cls {
                    BidiClass::Lro => OverrideStatus::Ltr,
                    BidiClass::Rlo => OverrideStatus::Rtl,
                    _ => OverrideStatus::Neutral,
                };
                if let Some(nl) = next_lvl {
                    if self.overflow_isolate_count == 0
                        && self.overflow_embedding_count == 0
                        && self.sp + 1 < self.stack.len()
                    {
                        self.sp += 1;
                        self.stack[self.sp] = BidiStackEntry {
                            level: nl,
                            override_status: ov,
                            is_isolate: false,
                            isolate_seq: cur.isolate_seq,
                        };
                    } else if self.overflow_isolate_count == 0 {
                        self.overflow_embedding_count += 1;
                        clamped_now = true;
                    }
                } else if self.overflow_isolate_count == 0 {
                    self.overflow_embedding_count += 1;
                    clamped_now = true;
                }
            }
            BidiClass::Lri | BidiClass::Rli | BidiClass::Fsi => {
                let want_rtl = match cls {
                    BidiClass::Rli => true,
                    BidiClass::Lri => false,
                    BidiClass::Fsi => fsi_is_rtl,
                    _ => false,
                };
                let next_lvl = if want_rtl {
                    next_odd_level(cur.level)
                } else {
                    next_even_level(cur.level)
                };
                if let Some(nl) = next_lvl {
                    if self.overflow_isolate_count == 0
                        && self.overflow_embedding_count == 0
                        && self.sp + 1 < self.stack.len()
                    {
                        self.valid_isolate_count += 1;
                        let seq = self.next_isolate_seq;
                        self.next_isolate_seq = self.next_isolate_seq.wrapping_add(1);
                        self.sp += 1;
                        self.stack[self.sp] = BidiStackEntry {
                            level: nl,
                            override_status: OverrideStatus::Neutral,
                            is_isolate: true,
                            isolate_seq: seq,
                        };
                    } else {
                        self.overflow_isolate_count += 1;
                        clamped_now = true;
                    }
                } else {
                    self.overflow_isolate_count += 1;
                    clamped_now = true;
                }
            }
            BidiClass::Pdf => {
                if self.overflow_isolate_count > 0 {
                    // Ignored inside overflow isolate
                } else if self.overflow_embedding_count > 0 {
                    self.overflow_embedding_count -= 1;
                } else if self.sp > 0 && !self.stack[self.sp].is_isolate {
                    self.sp -= 1;
                }
            }
            BidiClass::Pdi => {
                if self.overflow_isolate_count > 0 {
                    self.overflow_isolate_count -= 1;
                } else if self.valid_isolate_count > 0 {
                    self.overflow_embedding_count = 0;
                    while self.sp > 0 && !self.stack[self.sp].is_isolate {
                        self.sp -= 1;
                    }
                    if self.sp > 0 {
                        self.sp -= 1;
                    }
                    self.valid_isolate_count -= 1;
                }
            }
            _ => {}
        }
        if clamped_now {
            let req = (MAX_BIDI_DEPTH as u32)
                + self.overflow_embedding_count
                + self.overflow_isolate_count;
            if req > self.depth_clamped_max {
                self.depth_clamped_max = req;
            }
        }
        clamped_now
    }

    #[inline]
    fn apply_override(&self, raw: BidiClass) -> BidiClass {
        match self.top().override_status {
            OverrideStatus::Neutral => raw,
            OverrideStatus::Ltr => BidiClass::L,
            OverrideStatus::Rtl => BidiClass::R,
        }
    }
}

// ============================================================================
// Class 0 / Class 1A Pure-Integer Zero-Alloc Shaper (`PositionedGlyphQ16`)
// ============================================================================

/// Shapes UTF-8 text into a caller-provided flat `PositionedGlyphQ16` buffer with ZERO floats
/// and ZERO heap allocations (`#![no_std]` Class 0 / Class 1A).
///
/// Enforces UAX #9 BiDi (cap `125`), UAX #29 grapheme clusters, Zalgo combining-mark cap (`8`),
/// orphan combining-mark safe attachment, astral `.notdef` fallback, and collision-safe Q16.16
/// kerning. Returns `(glyphs_written, diags_written, total_advance_q16)`.
pub fn shape_text_run_q16(
    text: &str,
    size_q16: Q16,
    weight: u16,
    tracking_q16: Q16,
    direction: TextDirection,
    out_glyphs: &mut [PositionedGlyphQ16],
    out_diags: &mut [VuxDiagnosticQ16],
) -> Result<(usize, usize, Q16), VuxError> {
    if size_q16.0 <= 0 {
        return Err(VuxError::InvalidDimension);
    }
    if text.is_empty() {
        return Ok((0, 0, Q16_ZERO));
    }

    let base_level = resolve_paragraph_level(text, direction);
    let mut bidi = BidiStateMachine::new(base_level);
    let mut fsi_table = FsiTableQ16::build_from(text, 0);
    let mut fsi_ord = 0usize;

    let mut items = [BidiClusterItem {
        base: '\0',
        is_orphan_combining: false,
        rendered_marks: ['\0'; MAX_COMBINING_MARKS as usize],
        rendered_mark_len: 0,
        bidi_class: BidiClass::L,
        level: base_level,
        isolate_seq: 0,
    }; MAX_Q16_SHAPER_CLUSTERS];
    let mut item_count = 0usize;
    let mut diag_count = 0usize;

    let mut push_diag = |code: VuxWarningCode, a: i32, b: i32| {
        if diag_count < out_diags.len() {
            out_diags[diag_count] = VuxDiagnosticQ16 {
                code,
                node_id: 0,
                metric_a: Q16::from_int(a),
                metric_b: Q16::from_int(b),
            };
            diag_count += 1;
        }
    };

    let mut byte_cursor = 0usize;
    for cluster in grapheme_clusters(text) {
        let cluster_start = byte_cursor;
        byte_cursor += cluster.slice.len();
        let raw_cls = classify_bidi(cluster.base);
        if is_bidi_control(cluster.base) {
            let fsi_is_rtl = if raw_cls == BidiClass::Fsi {
                let rtl = if bidi.will_overflow_isolate() {
                    false
                } else {
                    if fsi_ord >= fsi_table.window_end {
                        fsi_table = FsiTableQ16::build_from(&text[cluster_start..], fsi_ord);
                    }
                    fsi_table.is_rtl(fsi_ord)
                };
                fsi_ord += 1;
                rtl
            } else {
                false
            };
            let _ = bidi.process_control(raw_cls, fsi_is_rtl);
            continue;
        }
        if cluster.total_combining_marks > (MAX_COMBINING_MARKS as usize) {
            push_diag(
                VuxWarningCode::ZalgoCombiningClamped,
                cluster.total_combining_marks.min(32767) as i32,
                MAX_COMBINING_MARKS as i32,
            );
        }
        if item_count >= MAX_Q16_SHAPER_CLUSTERS {
            return Err(VuxError::BufferTooSmall {
                required: item_count + 1,
                provided: MAX_Q16_SHAPER_CLUSTERS,
            });
        }
        let top = bidi.top();
        items[item_count] = BidiClusterItem {
            base: cluster.base,
            is_orphan_combining: cluster.is_orphan_combining,
            rendered_marks: cluster.rendered_marks,
            rendered_mark_len: cluster.rendered_mark_len,
            bidi_class: bidi.apply_override(raw_cls),
            level: top.level,
            isolate_seq: top.isolate_seq,
        };
        item_count += 1;
    }

    if bidi.depth_clamped_max > 0 {
        push_diag(
            VuxWarningCode::BidiDepthClamped,
            bidi.depth_clamped_max.min(32767) as i32,
            MAX_BIDI_DEPTH as i32,
        );
    }

    if item_count == 0 {
        return Ok((0, diag_count, Q16_ZERO));
    }

    resolve_and_reorder_bidi(&mut items[..item_count], base_level);

    // Emit positioned Q16 glyphs in visual left-to-right order
    let mut out_len = 0usize;
    let mut pen_x = Q16_ZERO;

    for i in 0..item_count {
        let it = items[i];
        if it.is_orphan_combining {
            // Safe synthetic base anchor for orphan combining marks
            let anchor_x = q16_add(pen_x, q16_mul(size_q16, Q16(13_107))); // +0.20 em center
            for (m, &mc) in it.rendered_marks[..(it.rendered_mark_len as usize)].iter().enumerate() {
                if out_len >= out_glyphs.len() {
                    return Err(VuxError::BufferTooSmall {
                        required: out_len + 1,
                        provided: out_glyphs.len(),
                    });
                }
                let (m_idx, _, _) = lookup_glyph_mode1(mc as u32);
                let stack_y = q16_mul(size_q16, Q16(COMBINING_STACK_STEP_Q16.0 * (m as i32)));
                out_glyphs[out_len] = PositionedGlyphQ16 {
                    glyph_idx: m_idx,
                    pen_x: anchor_x,
                    pen_y: stack_y,
                    scale_q16: size_q16,
                    weight,
                    flags: GLYPH_FLAG_COMBINING,
                };
                out_len += 1;
            }
            pen_x = q16_add(pen_x, q16_mul(size_q16, ORPHAN_CELL_ADVANCE_Q16));
            continue;
        }

        if out_len >= out_glyphs.len() {
            return Err(VuxError::BufferTooSmall {
                required: out_len + 1,
                provided: out_glyphs.len(),
            });
        }

        let (g_idx, meta, _) = lookup_glyph_mode1(it.base as u32);
        let base_pen_x = pen_x;
        out_glyphs[out_len] = PositionedGlyphQ16 {
            glyph_idx: g_idx,
            pen_x: base_pen_x,
            pen_y: Q16_ZERO,
            scale_q16: size_q16,
            weight,
            flags: meta.flags,
        };
        out_len += 1;

        // Attach up to MAX_COMBINING_MARKS combining marks centered over base glyph
        let half_adv = Q16(meta.advance_q16().0 >> 1);
        let anchor_x = q16_add(base_pen_x, q16_mul(size_q16, half_adv));
        for (m, &mc) in it.rendered_marks[..(it.rendered_mark_len as usize)].iter().enumerate() {
            if out_len >= out_glyphs.len() {
                return Err(VuxError::BufferTooSmall {
                    required: out_len + 1,
                    provided: out_glyphs.len(),
                });
            }
            let (m_idx, _, _) = lookup_glyph_mode1(mc as u32);
            let stack_y = q16_mul(size_q16, Q16(COMBINING_STACK_STEP_Q16.0 * (m as i32)));
            out_glyphs[out_len] = PositionedGlyphQ16 {
                glyph_idx: m_idx,
                pen_x: anchor_x,
                pen_y: stack_y,
                scale_q16: size_q16,
                weight,
                flags: GLYPH_FLAG_COMBINING,
            };
            out_len += 1;
        }

        let adv = q16_mul(size_q16, effective_advance_q16(g_idx, weight));
        pen_x = q16_add(pen_x, adv);

        if i + 1 < item_count && !items[i + 1].is_orphan_combining {
            let (next_idx, _, _) = lookup_glyph_mode1(items[i + 1].base as u32);
            let kern = kern_pair_q16(g_idx, next_idx, size_q16, weight, tracking_q16);
            pen_x = q16_add(pen_x, kern);
        }
    }

    Ok((out_len, diag_count, pen_x))
}

// ============================================================================
// Host f64 + alloc Flat SoA Text Shaper (`VUX-SPEC-03` §3.2.2)
// ============================================================================

/// Shapes UTF-8 text into a flat SoA `Vec<PositionedGlyph>` buffer (`VUX-SPEC-03` §3.2.2).
///
/// Appends shaped glyphs directly into `out_glyphs` and returns `(start, len)` indexing the
/// contiguous slice for a `GlyphRunSpan`. Handles:
/// - Empty strings (`""` -> 0 ops, `(start, 0)`).
/// - Single glyphs (no kerning call, exact `s * (A_g + alpha_w * delta_r)` advance).
/// - UAX #9 BiDi (`Ltr`, `Rtl`, `Auto`, explicit isolates `<bdi>`, overrides `<bdo>`, depth cap `125`).
/// - UAX #29 grapheme clusters with Zalgo cap `8`, orphan combining marks, and astral/ZWJ `.notdef`.
#[cfg(all(feature = "alloc", feature = "f64"))]
pub fn shape_text_run(
    text: &str,
    style: &FontStyle,
    out_glyphs: &mut Vec<PositionedGlyph>,
    diagnostics: &mut Vec<VuxDiagnostic>,
) -> Result<(u32, u32), VuxError> {
    require_finite(style.size_em)?;
    require_finite(style.slant_rad)?;
    require_finite(style.extrude_depth)?;
    require_finite(style.tracking)?;
    if style.size_em <= 0.0 || style.extrude_depth < 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    if abs_f64(style.slant_rad) >= MAX_SLANT_RAD {
        return Err(VuxError::SingularTransform);
    }

    let start = u32::try_from(out_glyphs.len()).map_err(|_| VuxError::ResourceLimitExceeded {
        limit: u32::MAX as usize,
        requested: out_glyphs.len(),
    })?;

    if text.is_empty() {
        return Ok((start, 0));
    }

    let base_level = resolve_paragraph_level(text, style.direction);
    let mut bidi = BidiStateMachine::new(base_level);
    let fsi_rtl_table = precompute_fsi_rtl_alloc(text);
    let mut fsi_ord = 0usize;
    let mut items: Vec<BidiClusterItem> = Vec::new();

    for cluster in grapheme_clusters(text) {
        let raw_cls = classify_bidi(cluster.base);
        if is_bidi_control(cluster.base) {
            let fsi_is_rtl = if raw_cls == BidiClass::Fsi {
                let rtl = fsi_rtl_table.get(fsi_ord).copied().unwrap_or(false);
                fsi_ord += 1;
                rtl
            } else {
                false
            };
            let _ = bidi.process_control(raw_cls, fsi_is_rtl);
            continue;
        }
        if cluster.total_combining_marks > (MAX_COMBINING_MARKS as usize) {
            diagnostics.push(VuxDiagnostic {
                code: VuxWarningCode::ZalgoCombiningClamped,
                node_id: 0,
                metric_a: cluster.total_combining_marks as f64,
                metric_b: MAX_COMBINING_MARKS as f64,
            });
        }
        let top = bidi.top();
        items.push(BidiClusterItem {
            base: cluster.base,
            is_orphan_combining: cluster.is_orphan_combining,
            rendered_marks: cluster.rendered_marks,
            rendered_mark_len: cluster.rendered_mark_len,
            bidi_class: bidi.apply_override(raw_cls),
            level: top.level,
            isolate_seq: top.isolate_seq,
        });
    }

    if bidi.depth_clamped_max > 0 {
        diagnostics.push(VuxDiagnostic {
            code: VuxWarningCode::BidiDepthClamped,
            node_id: 0,
            metric_a: bidi.depth_clamped_max as f64,
            metric_b: MAX_BIDI_DEPTH as f64,
        });
    }

    if items.is_empty() {
        return Ok((start, 0));
    }

    resolve_and_reorder_bidi(&mut items, base_level);

    let mut pen_x = 0.0f64;
    let item_count = items.len();
    let start_usize = start as usize;

    for i in 0..item_count {
        let it = items[i];
        if it.is_orphan_combining {
            let anchor_x = pen_x + style.size_em * 0.20;
            if let Err(e) = require_finite(anchor_x) {
                out_glyphs.truncate(start_usize);
                return Err(e);
            }
            for (m, &mc) in it.rendered_marks[..(it.rendered_mark_len as usize)].iter().enumerate() {
                let (m_idx, _, _) = lookup_glyph_mode1(mc as u32);
                let pen_y = style.size_em * COMBINING_STACK_STEP_EM * (m as f64);
                if let Err(e) = require_finite(pen_y) {
                    out_glyphs.truncate(start_usize);
                    return Err(e);
                }
                out_glyphs.push(PositionedGlyph {
                    codepoint: mc as u32,
                    glyph_idx: m_idx,
                    pen_x: anchor_x,
                    pen_y,
                    pen_z: 0.0,
                    scale: style.size_em,
                    weight: style.weight,
                    slant_rad: style.slant_rad,
                    is_combining: true,
                });
            }
            pen_x += style.size_em * ORPHAN_CELL_ADVANCE_EM;
            if let Err(e) = require_finite(pen_x) {
                out_glyphs.truncate(start_usize);
                return Err(e);
            }
            continue;
        }

        let (g_idx, meta, _) = lookup_glyph_mode1(it.base as u32);
        let base_pen_x = pen_x;
        if let Err(e) = require_finite(base_pen_x) {
            out_glyphs.truncate(start_usize);
            return Err(e);
        }
        out_glyphs.push(PositionedGlyph {
            codepoint: it.base as u32,
            glyph_idx: g_idx,
            pen_x: base_pen_x,
            pen_y: 0.0,
            pen_z: 0.0,
            scale: style.size_em,
            weight: style.weight,
            slant_rad: style.slant_rad,
            is_combining: false,
        });

        // Attach up to MAX_COMBINING_MARKS combining marks centered over base glyph
        let anchor_x = base_pen_x + style.size_em * (0.5 * meta.advance_em());
        if let Err(e) = require_finite(anchor_x) {
            out_glyphs.truncate(start_usize);
            return Err(e);
        }
        for (m, &mc) in it.rendered_marks[..(it.rendered_mark_len as usize)].iter().enumerate() {
            let (m_idx, _, _) = lookup_glyph_mode1(mc as u32);
            let pen_y = style.size_em * COMBINING_STACK_STEP_EM * (m as f64);
            if let Err(e) = require_finite(pen_y) {
                out_glyphs.truncate(start_usize);
                return Err(e);
            }
            out_glyphs.push(PositionedGlyph {
                codepoint: mc as u32,
                glyph_idx: m_idx,
                pen_x: anchor_x,
                pen_y,
                pen_z: 0.0,
                scale: style.size_em,
                weight: style.weight,
                slant_rad: style.slant_rad,
                is_combining: true,
            });
        }

        pen_x += style.size_em * effective_advance_em(g_idx, style.weight);
        if let Err(e) = require_finite(pen_x) {
            out_glyphs.truncate(start_usize);
            return Err(e);
        }

        if i + 1 < item_count && !items[i + 1].is_orphan_combining {
            let (next_idx, _, _) = lookup_glyph_mode1(items[i + 1].base as u32);
            let kern = match kern_pair_f64(g_idx, next_idx, style) {
                Ok(k) => k,
                Err(e) => {
                    out_glyphs.truncate(start_usize);
                    return Err(e);
                }
            };
            pen_x += kern;
            if let Err(e) = require_finite(pen_x) {
                out_glyphs.truncate(start_usize);
                return Err(e);
            }
        }
    }

    let end = u32::try_from(out_glyphs.len()).map_err(|_| VuxError::ResourceLimitExceeded {
        limit: u32::MAX as usize,
        requested: out_glyphs.len(),
    })?;
    Ok((start, end - start))
}

/// Measures the total visual horizontal advance of `text` under `style` in `f64` units.
#[cfg(all(feature = "alloc", feature = "f64"))]
pub fn measure_text_advance_f64(
    text: &str,
    style: &FontStyle,
    diagnostics: &mut Vec<VuxDiagnostic>,
) -> Result<f64, VuxError> {
    let mut glyphs = Vec::new();
    let (start, len) = shape_text_run(text, style, &mut glyphs, diagnostics)?;
    if len == 0 {
        return Ok(0.0);
    }
    let slice = &glyphs[(start as usize)..((start + len) as usize)];
    // Find last non-combining glyph to compute total pen advance
    let mut max_right = 0.0f64;
    for g in slice {
        let right = if g.is_combining {
            g.pen_x + style.size_em * 0.20
        } else {
            g.pen_x + style.size_em * effective_advance_em(g.glyph_idx, style.weight)
        };
        require_finite(right)?;
        if right > max_right {
            max_right = right;
        }
    }
    require_finite(max_right)?;
    Ok(max_right)
}
