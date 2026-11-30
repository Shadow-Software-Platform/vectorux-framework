//! Parallel Team 2 (`w2_sections_text.rs`): Sections, Headings, Flow Containers, Lists,
//! Inline Phrasing, BiDi, Ruby, Edits & `contenteditable` (`VUX-SPEC-03` §3.4.2,
//! `VUX-SPEC-04` §3.2 `T-HTML-W2-001`..`T-HTML-W2-062` & `T-API-04`).
//!
//! Disjoint Owned HTML Tags (62):
//! `Body`, `Article`, `Section`, `Nav`, `Aside`, `Header`, `Footer`, `Main`, `Address`,
//! `Hgroup`, `Search`, `H1`, `H2`, `H3`, `H4`, `H5`, `H6`, `Div`, `P`, `Hr`, `Pre`,
//! `Blockquote`, `Ol`, `Ul`, `Menu`, `Li`, `Dl`, `Dt`, `Dd`, `Figure`, `Figcaption`,
//! `A`, `Em`, `Strong`, `Small`, `S`, `Cite`, `Q`, `Dfn`, `Abbr`, `Data`, `Time`, `Code`,
//! `Var`, `Samp`, `Kbd`, `Sub`, `Sup`, `I`, `B`, `U`, `Mark`, `Span`, `Bdi`, `Bdo`, `Br`,
//! `Wbr`, `Ruby`, `Rt`, `Rp`, `Ins`, `Del`.
//!
//! Owned Interactive APIs: `contenteditable` UTF-8 grapheme-safe editing SDFs (`T-API-04`),
//! Dual-Mode `vux-font` LTR/RTL/BiDi/Ruby shaping.
//!
//! Architectural & Physics Invariants (`DEF-P4-02`):
//! - 100% `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, strictly iterative (zero recursion).
//! - ZERO OS fonts, ZERO raster images, ZERO isotropic `RoundedBox` on thin UI slabs/pills
//!   (all slabs/pills/keycaps/cards use exact `ExtrudedRoundedRect`).
//! - Global right-handed **`+Y UP`** polarity everywhere (`<br>` steps `y_pen -= dy_line`,
//!   `<sub>` shifts `-0.22 * s` at `0.72x` scale, `<sup>` shifts `+0.38 * s` at `0.72x` scale,
//!   `<rt>` anchors dynamically at `base_aabb.max.y + 0.12 * s`, `<rp>` suppressed when active).
//! - `<dfn>` and `<abbr>` dotted underlines emit discrete `Sphere` primitives whose composite
//!   SDF is exact 1-Lipschitz `\min_k f_sphere` (NEVER `\sum_k`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use vux_font::{
    FontStyle, GlyphRunSpan, PositionedGlyph, StrokeSegmentF64, TextDirection,
    check_nyquist_legibility_px, for_each_stroke_f64, grapheme_clusters, lookup_glyph_mode1,
    measure_text_advance_f64, stroke_radius_em,
};
use vux_math::{
    Aabb3D, DisplayClass, MaterialStyle, OklchColor, SpringParams, SpringState, Transform3D, Vec3,
    VuxError, floor_f64, require_finite, sdf_sphere_f64,
};

use crate::aria::{AriaStates, VuxAriaNode};
use crate::layout3d::{CONTROL_Z_BIAS, LayoutBox3D, TEXT_Z_BIAS};
use crate::parser::{ComputedStyle3D, DomNode, DomNodeKind, DomTree, NodeId};
use crate::scene_ir::{ChildControl, CompileCtx, ElementEquations, SemanticElementRecord};
use crate::tags::{HtmlTag, InteractiveApiFlag, VuxElementKind};

// ============================================================================
// Normative W2 Typographic, Geometric & Kinematic Constants
// ============================================================================

/// Canonical planar Z-layer progression unit (`VUX-SPEC-04` §3.0 / §3.2).
pub const DELTA_Z_UNIT: f64 = 0.05;
/// Subscript / superscript font scale factor (`0.72x`).
pub const SCRIPT_SCALE_FACTOR: f64 = 0.72;
/// Right-handed `+Y UP` subscript baseline shift (`-0.22 * size`).
pub const SUB_Y_SHIFT_EM: f64 = -0.22;
/// Right-handed `+Y UP` superscript baseline shift (`+0.38 * size`).
pub const SUP_Y_SHIFT_EM: f64 = 0.38;
/// `<small>` scale factor relative to parent font size.
pub const SMALL_SCALE_FACTOR: f64 = 0.833;
/// `<figcaption>` scale factor relative to parent font size.
pub const FIGCAPTION_SCALE_FACTOR: f64 = 0.88;
/// `<rt>` phonetic annotation scale factor relative to Ruby base size.
pub const RT_SCALE_FACTOR: f64 = 0.50;
/// Dynamic `<rt>` vertical clearance above exact base AABB max Y (`+0.12 * size` in `+Y UP`).
pub const RT_CLEARANCE_EM: f64 = 0.12;
/// Fixed monospace glyph pitch in em units (`<pre>`, `<code>`, `<kbd>`, `<samp>`).
pub const MONO_ADVANCE_EM: f64 = 0.60;
/// Standard italic shear angle in radians (`0.21 rad ≈ 12°`).
pub const ITALIC_SLANT_RAD: f64 = 0.21;
/// Mathematical variable italic shear angle in radians (`<var>`).
pub const MATH_VAR_SLANT_RAD: f64 = 0.24;
/// Subtle caption italic shear angle in radians (`<figcaption>`).
pub const CAPTION_SLANT_RAD: f64 = 0.14;

/// Default spring tolerance thresholds.
const SPRING_EPS_POS: f64 = 1.0e-4;
const SPRING_EPS_VEL: f64 = 1.0e-4;

#[inline]
const fn spring_preset(omega0: f64, zeta: f64) -> SpringParams {
    SpringParams {
        omega0,
        zeta,
        eps_pos: SPRING_EPS_POS,
        eps_vel: SPRING_EPS_VEL,
    }
}

/// Critically damped scroll-offset spring (`<body>`, `<pre>`).
const SPRING_SCROLL: SpringParams = spring_preset(22.0, 1.0);
/// Focus-within / hover elevation lift spring (`<article>`, `<search>`, `<figure>`).
const SPRING_HOVER_LIFT: SpringParams = spring_preset(24.0, 0.90);
/// Roving-focus indicator spring (`<nav>`, `<menu>`).
const SPRING_ROVING_FOCUS: SpringParams = spring_preset(28.0, 0.90);
/// Critically damped sidebar drawer slide spring (`<aside>`).
const SPRING_DRAWER: SpringParams = spring_preset(18.0, 1.0);
/// Hyperlink hover/focus/press detent spring (`<a>`).
const SPRING_LINK_TAP: SpringParams = spring_preset(28.0, 0.85);
/// Critically damped tooltip reveal spring (`<abbr title="...">`).
const SPRING_TOOLTIP_REVEAL: SpringParams = spring_preset(24.0, 1.0);
/// Tactile keycap depression spring (`<kbd>`).
const SPRING_KEYCAP_TAP: SpringParams = spring_preset(32.0, 0.78);
/// Critically damped grapheme-safe caret glide spring (`contenteditable`).
const SPRING_CARET_GLIDE: SpringParams = spring_preset(28.0, 1.0);

// WCAG-validated OKLCH surface & semantic accent palette.
const COL_SURFACE_BODY: OklchColor = OklchColor::new(0.15, 0.014, 4.50, 1.0);
const COL_SURFACE_CARD: OklchColor = OklchColor::new(0.19, 0.018, 4.45, 1.0);
const COL_SURFACE_SECTION: OklchColor = OklchColor::new(0.17, 0.015, 4.48, 0.92);
const COL_SURFACE_NAV: OklchColor = OklchColor::new(0.21, 0.022, 4.40, 1.0);
const COL_SURFACE_ASIDE: OklchColor = OklchColor::new(0.18, 0.018, 4.55, 0.96);
const COL_SURFACE_BAND: OklchColor = OklchColor::new(0.20, 0.020, 4.45, 1.0);
const COL_SURFACE_CODE: OklchColor = OklchColor::new(0.22, 0.024, 4.60, 0.98);
const COL_SURFACE_SAMP: OklchColor = OklchColor::new(0.20, 0.020, 3.80, 0.95);
const COL_SURFACE_KBD_BASE: OklchColor = OklchColor::new(0.20, 0.018, 4.50, 1.0);
const COL_SURFACE_KBD_TOP: OklchColor = OklchColor::new(0.28, 0.022, 4.45, 1.0);
const COL_BORDER_SUBTLE: OklchColor = OklchColor::new(0.42, 0.025, 4.45, 0.85);
const COL_BORDER_ACCENT: OklchColor = OklchColor::new(0.68, 0.130, 4.30, 1.0);
const COL_LINK_ACCENT: OklchColor = OklchColor::new(0.76, 0.135, 4.32, 1.0);
const COL_QUOTE_ACCENT: OklchColor = OklchColor::new(0.70, 0.120, 4.10, 1.0);
const COL_HR_ROD: OklchColor = OklchColor::new(0.55, 0.030, 4.45, 0.95);
const COL_MARK_BG: OklchColor = OklchColor::new(0.88, 0.140, 1.70, 0.96);
const COL_MARK_TEXT: OklchColor = OklchColor::new(0.14, 0.020, 4.50, 1.0);
const COL_INS_BG: OklchColor = OklchColor::new(0.28, 0.080, 2.55, 0.45);
const COL_INS_LINE: OklchColor = OklchColor::new(0.76, 0.150, 2.55, 1.0);
const COL_DEL_BG: OklchColor = OklchColor::new(0.26, 0.090, 0.42, 0.45);
const COL_DEL_LINE: OklchColor = OklchColor::new(0.70, 0.160, 0.42, 1.0);
const COL_EDIT_RING: OklchColor = OklchColor::new(0.78, 0.150, 4.25, 1.0);
const COL_EDIT_CARET: OklchColor = OklchColor::new(0.92, 0.120, 3.60, 1.0);
const COL_EDIT_SELECT: OklchColor = OklchColor::new(0.50, 0.120, 4.30, 0.35);
const COL_TRANSPARENT: OklchColor = OklchColor::new(0.0, 0.0, 0.0, 0.0);

// ============================================================================
// Public Analytical Math, BiDi/Grapheme & Line-Break Utilities
// ============================================================================

/// Canonical right-handed **`+Y UP`** hard line-break operator (`T-HTML-W2-056`, `DEF-P4-02`).
///
/// Resets `x_pen <- origin_x` and steps downward `y_pen <- y_pen - dy_line`.
#[inline]
pub fn step_line_break_y_up(origin_x: f64, y_pen: f64, dy_line: f64) -> (f64, f64) {
    (origin_x, y_pen - dy_line.max(0.0))
}

/// Evaluates the exact 1-Lipschitz CSG-union dotted underline SDF (`T-HTML-W2-039`, `T-HTML-W2-040`,
/// `DEF-P4-02`):
///
/// `f_dots(p) = min_k (||p - c_k||_2 - r_d)` (NEVER arithmetic summation `\sum_k`!).
pub fn eval_dotted_underline_sdf(
    p: Vec3,
    centers: &[Vec3],
    radius: f64,
) -> Result<f64, VuxError> {
    p.require_finite()?;
    require_finite(radius)?;
    if radius <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    if centers.is_empty() {
        return Ok(f64::INFINITY);
    }
    let mut d_min = f64::INFINITY;
    for &c in centers {
        let d = sdf_sphere_f64(p - c, radius)?;
        if d < d_min {
            d_min = d;
        }
    }
    Ok(d_min)
}

/// Formats a signed `<ol>` ordinal value according to HTML `type` (`"1"`, `"a"`, `"A"`, `"i"`, `"I"`),
/// supporting negative reversed runs (e.g., `<ol reversed start="-5">` -> `"-5."`, `"-6."`, `"-7."`).
pub fn format_ol_marker(value: i64, list_type: &str) -> String {
    match list_type {
        "a" if value > 0 => format!("{}.", format_bijective_alpha(value as u64, false)),
        "A" if value > 0 => format!("{}.", format_bijective_alpha(value as u64, true)),
        "i" if (1..=3999).contains(&value) => format!("{}.", format_roman(value as u32, false)),
        "I" if (1..=3999).contains(&value) => format!("{}.", format_roman(value as u32, true)),
        _ => format!("{value}."),
    }
}

fn format_bijective_alpha(mut n: u64, upper: bool) -> String {
    let base = if upper { b'A' } else { b'a' };
    let mut rev: Vec<u8> = Vec::with_capacity(8);
    while n > 0 {
        let rem = ((n - 1) % 26) as u8;
        rev.push(base + rem);
        n = (n - 1) / 26;
    }
    rev.reverse();
    let mut out = String::with_capacity(rev.len());
    for b in rev {
        out.push(b as char);
    }
    out
}

fn format_roman(mut n: u32, upper: bool) -> String {
    const TABLE: [(u32, &str, &str); 13] = [
        (1000, "M", "m"),
        (900, "CM", "cm"),
        (500, "D", "d"),
        (400, "CD", "cd"),
        (100, "C", "c"),
        (90, "XC", "xc"),
        (50, "L", "l"),
        (40, "XL", "xl"),
        (10, "X", "x"),
        (9, "IX", "ix"),
        (5, "V", "v"),
        (4, "IV", "iv"),
        (1, "I", "i"),
    ];
    let mut out = String::with_capacity(12);
    for &(val, up, lo) in &TABLE {
        while n >= val {
            out.push_str(if upper { up } else { lo });
            n -= val;
        }
    }
    out
}

/// Computes the exact world-space 3D AABB of a shaped `GlyphRunSpan` by inspecting every
/// analytical centerline stroke and Minkowski stroke radius of each `PositionedGlyph` in `vux-font`.
///
/// Guarantees exact vertical clearance for `<ruby>` / `<rt>` against tall CJK Kanji and stacked
/// combining accents (`base_aabb.max.y + 0.12 * s`).
pub fn compute_glyph_run_aabb_2d(
    glyphs: &[PositionedGlyph],
    span: &GlyphRunSpan,
) -> Option<Aabb3D> {
    let start = span.start as usize;
    let end = start.checked_add(span.len as usize)?;
    if end > glyphs.len() || start == end {
        return None;
    }
    let origin = Vec3::new(
        span.transform.m[0][3],
        span.transform.m[1][3],
        span.transform.m[2][3],
    );
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut has_stroke = false;

    for g in &glyphs[start..end] {
        let s = g.scale.max(1.0e-6);
        let r_world = stroke_radius_em(g.weight) * s;
        let gx0 = origin.x + g.pen_x;
        let gy0 = origin.y + g.pen_y;

        let mut glyph_has_stroke = false;
        let mut include_pt = |px: f64, py: f64| {
            let wx = gx0 + px * s;
            let wy = gy0 + py * s;
            if wx - r_world < min_x {
                min_x = wx - r_world;
            }
            if wx + r_world > max_x {
                max_x = wx + r_world;
            }
            if wy - r_world < min_y {
                min_y = wy - r_world;
            }
            if wy + r_world > max_y {
                max_y = wy + r_world;
            }
            glyph_has_stroke = true;
            has_stroke = true;
        };

        for_each_stroke_f64(g.glyph_idx, |seg| match seg {
            StrokeSegmentF64::Line { p0, p1 } => {
                include_pt(p0.x, p0.y);
                include_pt(p1.x, p1.y);
            }
            StrokeSegmentF64::Quad { p0, p1, p2 } => {
                include_pt(p0.x, p0.y);
                include_pt(p1.x, p1.y);
                include_pt(p2.x, p2.y);
                // Include midpoint B(0.5) for tight convex hull bound
                include_pt(
                    0.25 * p0.x + 0.5 * p1.x + 0.25 * p2.x,
                    0.25 * p0.y + 0.5 * p1.y + 0.25 * p2.y,
                );
            }
            StrokeSegmentF64::Arc { p0, p1, bulge } => {
                include_pt(p0.x, p0.y);
                include_pt(p1.x, p1.y);
                // Include conservative arc sagitta point
                let dx = p1.x - p0.x;
                let dy = p1.y - p0.y;
                let mx = 0.5 * (p0.x + p1.x) - 0.5 * bulge * dy;
                let my = 0.5 * (p0.y + p1.y) + 0.5 * bulge * dx;
                include_pt(mx, my);
            }
        });

        if !glyph_has_stroke {
            let (_, meta, _) = lookup_glyph_mode1(g.codepoint);
            let adv = meta.advance_em() * s;
            if gx0 < min_x {
                min_x = gx0;
            }
            if gx0 + adv > max_x {
                max_x = gx0 + adv;
            }
            if gy0 - 0.20 * s < min_y {
                min_y = gy0 - 0.20 * s;
            }
            if gy0 + 0.80 * s > max_y {
                max_y = gy0 + 0.80 * s;
            }
            has_stroke = true;
        }
    }

    if !has_stroke || !min_x.is_finite() || !max_y.is_finite() {
        return None;
    }

    let half_z = 0.5 * span.style.extrude_depth.max(0.0);
    Some(Aabb3D {
        min: Vec3::new(min_x, min_y, origin.z - half_z),
        max: Vec3::new(max_x, max_y, origin.z + half_z),
    })
}

/// Computes UAX #29 grapheme cluster boundary byte offsets for any UTF-8 `&str`
/// (including CRLF GB3 pairing, combining-mark stacks, Hebrew/Arabic marks, and ZWJ emoji).
pub fn utf8_grapheme_boundaries(text: &str) -> Vec<usize> {
    let mut bounds = Vec::with_capacity(text.len().min(64) + 1);
    bounds.push(0);
    let mut offset = 0usize;
    let mut iter = grapheme_clusters(text).peekable();
    while let Some(cluster) = iter.next() {
        offset += cluster.slice.len();
        // UAX #29 GB3: keep CR + LF together as one grapheme cluster
        if cluster.slice == "\r"
            && let Some(next_cl) = iter.peek()
            && next_cl.slice == "\n"
        {
            let lf = iter.next();
            if let Some(lf_cl) = lf {
                offset += lf_cl.slice.len();
            }
        }
        bounds.push(offset);
    }
    bounds
}

/// Deterministic UAX #29 grapheme-safe UTF-8 text editing buffer backing `contenteditable`
/// (`T-API-04`, E4-S5).
///
/// Guarantees zero UTF-8 char-boundary panics, zero underflow at offset `0`, whole-grapheme
/// backspace and forward-delete across multi-byte Latin + combining marks + Hebrew + Arabic +
/// astral emoji clusters, IME composition buffering, and deterministic 3D caret positioning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentEditableBuffer {
    text: String,
    caret_grapheme: usize,
    selection_anchor_grapheme: Option<usize>,
    ime_preedit: Option<String>,
}

impl ContentEditableBuffer {
    /// Creates a new `ContentEditableBuffer` with caret positioned at the end of `initial`.
    pub fn new(initial: &str) -> Self {
        let count = utf8_grapheme_boundaries(initial).len().saturating_sub(1);
        Self {
            text: String::from(initial),
            caret_grapheme: count,
            selection_anchor_grapheme: None,
            ime_preedit: None,
        }
    }

    /// Returns the committed UTF-8 text content.
    #[inline]
    pub fn as_str(&self) -> &str {
        self.text.as_str()
    }

    /// Returns active IME preedit composition text, if currently composing.
    #[inline]
    pub fn ime_preedit(&self) -> Option<&str> {
        self.ime_preedit.as_deref()
    }

    /// Returns all UAX #29 grapheme cluster boundary UTF-8 byte offsets (`[0, ..., len]`).
    pub fn grapheme_boundaries(&self) -> Vec<usize> {
        utf8_grapheme_boundaries(&self.text)
    }

    /// Returns total UAX #29 grapheme cluster count.
    pub fn grapheme_count(&self) -> usize {
        self.grapheme_boundaries().len().saturating_sub(1)
    }

    /// Returns current caret index in grapheme clusters (`0..=grapheme_count()`).
    #[inline]
    pub fn caret_grapheme(&self) -> usize {
        self.caret_grapheme.min(self.grapheme_count())
    }

    /// Returns current caret byte offset (always a valid UTF-8 & UAX #29 grapheme boundary).
    pub fn caret_byte(&self) -> usize {
        let bounds = self.grapheme_boundaries();
        let idx = self.caret_grapheme.min(bounds.len().saturating_sub(1));
        bounds[idx]
    }

    /// Moves the caret to grapheme index `idx` (clamped safely to `[0, grapheme_count()]`).
    pub fn move_caret_to_grapheme(&mut self, idx: usize) {
        let count = self.grapheme_count();
        self.caret_grapheme = idx.min(count);
        self.selection_anchor_grapheme = None;
    }

    /// Moves caret one grapheme cluster left (clamped at `0`, zero underflow).
    pub fn move_left(&mut self) {
        self.caret_grapheme = self.caret_grapheme().saturating_sub(1);
        self.selection_anchor_grapheme = None;
    }

    /// Moves caret one grapheme cluster right (clamped at `grapheme_count()`).
    pub fn move_right(&mut self) {
        let count = self.grapheme_count();
        self.caret_grapheme = (self.caret_grapheme() + 1).min(count);
        self.selection_anchor_grapheme = None;
    }

    /// Sets an active grapheme-aligned selection range `[anchor, focus]`.
    pub fn set_selection(&mut self, anchor_grapheme: usize, focus_grapheme: usize) {
        let count = self.grapheme_count();
        let a = anchor_grapheme.min(count);
        let f = focus_grapheme.min(count);
        self.caret_grapheme = f;
        self.selection_anchor_grapheme = if a != f { Some(a) } else { None };
    }

    /// Returns ordered selection byte range `(start_byte, end_byte)` if a non-empty selection exists.
    pub fn selection_byte_range(&self) -> Option<(usize, usize)> {
        let anchor = self.selection_anchor_grapheme?;
        let bounds = self.grapheme_boundaries();
        let max_idx = bounds.len().saturating_sub(1);
        let a = anchor.min(max_idx);
        let f = self.caret_grapheme.min(max_idx);
        if a == f {
            return None;
        }
        let (lo, hi) = if a < f { (a, f) } else { (f, a) };
        Some((bounds[lo], bounds[hi]))
    }

    /// Deletes the active selection cleanly along grapheme boundaries.
    pub fn delete_selection(&mut self) -> bool {
        let Some(anchor) = self.selection_anchor_grapheme else {
            return false;
        };
        let bounds = self.grapheme_boundaries();
        let max_idx = bounds.len().saturating_sub(1);
        let a = anchor.min(max_idx);
        let f = self.caret_grapheme.min(max_idx);
        if a == f {
            self.selection_anchor_grapheme = None;
            return false;
        }
        let (lo, hi) = if a < f { (a, f) } else { (f, a) };
        self.text.replace_range(bounds[lo]..bounds[hi], "");
        self.caret_grapheme = lo;
        self.selection_anchor_grapheme = None;
        true
    }

    /// Inserts UTF-8 text at the current caret (replacing any active selection) and advances caret.
    pub fn insert_str(&mut self, s: &str) {
        let _ = self.delete_selection();
        let byte_pos = self.caret_byte();
        let inserted_clusters = utf8_grapheme_boundaries(s).len().saturating_sub(1);
        self.text.insert_str(byte_pos, s);
        self.caret_grapheme = (self.caret_grapheme + inserted_clusters).min(self.grapheme_count());
    }

    /// Deletes the whole UAX #29 grapheme cluster immediately before the caret (or active selection).
    ///
    /// Returns `false` with zero underflow/panic when at offset `0` or on an empty buffer.
    pub fn backspace(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        let bounds = self.grapheme_boundaries();
        let cur = self.caret_grapheme.min(bounds.len().saturating_sub(1));
        if cur == 0 {
            self.caret_grapheme = 0;
            return false;
        }
        let start_b = bounds[cur - 1];
        let end_b = bounds[cur];
        self.text.replace_range(start_b..end_b, "");
        self.caret_grapheme = cur - 1;
        true
    }

    /// Deletes the whole UAX #29 grapheme cluster immediately after the caret (or active selection).
    ///
    /// Returns `false` with zero overflow/panic when at the end of the buffer or when empty.
    pub fn delete_forward(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        let bounds = self.grapheme_boundaries();
        let max_idx = bounds.len().saturating_sub(1);
        let cur = self.caret_grapheme.min(max_idx);
        if cur >= max_idx {
            self.caret_grapheme = max_idx;
            return false;
        }
        let start_b = bounds[cur];
        let end_b = bounds[cur + 1];
        self.text.replace_range(start_b..end_b, "");
        self.caret_grapheme = cur.min(self.grapheme_count());
        true
    }

    /// Begins an IME composition session (`compositionstart`).
    pub fn composition_start(&mut self) {
        let _ = self.delete_selection();
        self.ime_preedit = Some(String::new());
    }

    /// Updates live IME preedit composition text (`compositionupdate`).
    pub fn composition_update(&mut self, preedit: &str) {
        self.ime_preedit = Some(String::from(preedit));
    }

    /// Commits live IME composition text into the buffer (`compositionend`).
    pub fn composition_end(&mut self) -> String {
        if let Some(pre) = self.ime_preedit.take() {
            self.insert_str(&pre);
            pre
        } else {
            String::new()
        }
    }

    /// Deterministic 1 Hz caret blink phase (`true` at `t = 0.0`, alternating every `0.5 s`).
    #[inline]
    pub fn caret_blink_visible(time_sec: f64) -> bool {
        if !time_sec.is_finite() {
            return true;
        }
        let half_secs = floor_f64(time_sec * 2.0) as i64;
        half_secs.rem_euclid(2) == 0
    }

    /// Computes exact deterministic 3D caret capsule anchor via `vux-font::measure_text_advance_f64`.
    pub fn caret_position_3d(
        &self,
        origin: Vec3,
        font_style: &FontStyle,
        diagnostics: &mut Vec<vux_math::VuxDiagnostic>,
    ) -> Result<Vec3, VuxError> {
        origin.require_finite()?;
        let byte_pos = self.caret_byte();
        let prefix = &self.text[..byte_pos];
        let adv = if prefix.is_empty() {
            0.0
        } else {
            measure_text_advance_f64(prefix, font_style, diagnostics)?
        };
        Ok(Vec3::new(origin.x + adv, origin.y, origin.z))
    }
}

// ============================================================================
// Main Workstream 2 Entry Point (62 HTML Elements + `contenteditable`)
// ============================================================================

/// Compiles a Workstream 2 HTML element (`T-HTML-W2-001`..`T-HTML-W2-062` + `T-API-04`)
/// into exact 3D VectorUX primitives, flat SoA `vux-font` glyph runs, closed-form spring-damper
/// state machines, and dual-representation Semantic AST records.
pub fn compile_w2(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let Some(tag) = node.html_tag() else {
        return Ok(ChildControl::Descend);
    };

    match tag {
        // ---- Sectioning Root & Landmark Containers (11) ----
        HtmlTag::Body => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 1.0,
                default_fill: COL_SURFACE_BODY,
                default_border: COL_BORDER_SUBTLE,
                default_border_w: 0.5,
                default_radius: 0.0,
                default_depth: 1.5,
                spring: Some(SPRING_SCROLL),
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::None,
                role_hint: "document",
            },
        ),
        HtmlTag::Article => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 2.0,
                default_fill: COL_SURFACE_CARD,
                default_border: COL_BORDER_SUBTLE,
                default_border_w: 1.0,
                default_radius: 8.0,
                default_depth: 3.0,
                spring: Some(SPRING_HOVER_LIFT),
                spring_offset: Vec3::new(0.0, 0.0, 0.0),
                decoration: LandmarkDecoration::None,
                role_hint: "article",
            },
        ),
        HtmlTag::Section => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 1.0,
                default_fill: COL_SURFACE_SECTION,
                default_border: COL_BORDER_SUBTLE,
                default_border_w: 0.5,
                default_radius: 4.0,
                default_depth: 2.0,
                spring: None,
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::BottomRuleLine,
                role_hint: "region",
            },
        ),
        HtmlTag::Nav => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 2.0,
                default_fill: COL_SURFACE_NAV,
                default_border: COL_BORDER_SUBTLE,
                default_border_w: 1.0,
                default_radius: 6.0,
                default_depth: 3.0,
                spring: Some(SPRING_ROVING_FOCUS),
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::NavRailCapsuleAndPill,
                role_hint: "navigation",
            },
        ),
        HtmlTag::Aside => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 1.5,
                default_fill: COL_SURFACE_ASIDE,
                default_border: COL_BORDER_SUBTLE,
                default_border_w: 1.0,
                default_radius: 6.0,
                default_depth: 2.5,
                spring: Some(SPRING_DRAWER),
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::LeftSeparatorCapsule,
                role_hint: "complementary",
            },
        ),
        HtmlTag::Header => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 2.0,
                default_fill: COL_SURFACE_BAND,
                default_border: COL_BORDER_SUBTLE,
                default_border_w: 0.5,
                default_radius: 4.0,
                default_depth: 2.5,
                spring: None,
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::BottomRuleLine,
                role_hint: "banner",
            },
        ),
        HtmlTag::Footer => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 1.0,
                default_fill: COL_SURFACE_BAND,
                default_border: COL_BORDER_SUBTLE,
                default_border_w: 0.5,
                default_radius: 4.0,
                default_depth: 2.0,
                spring: None,
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::TopRuleLine,
                role_hint: "contentinfo",
            },
        ),
        HtmlTag::Main => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 1.0,
                default_fill: COL_SURFACE_SECTION,
                default_border: COL_TRANSPARENT,
                default_border_w: 0.0,
                default_radius: 4.0,
                default_depth: 1.5,
                spring: None,
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::None,
                role_hint: "main",
            },
        ),
        HtmlTag::Address => compile_address(node, ctx),
        HtmlTag::Hgroup => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 1.0,
                default_fill: COL_SURFACE_SECTION,
                default_border: COL_TRANSPARENT,
                default_border_w: 0.0,
                default_radius: 4.0,
                default_depth: 1.5,
                spring: None,
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::None,
                role_hint: "group",
            },
        ),
        HtmlTag::Search => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 1.5,
                default_fill: COL_SURFACE_CARD,
                default_border: COL_BORDER_ACCENT,
                default_border_w: 1.0,
                default_radius: 8.0,
                default_depth: 2.5,
                spring: Some(SPRING_HOVER_LIFT),
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::None,
                role_hint: "search",
            },
        ),

        // ---- Headings H1..H6 (6) ----
        HtmlTag::H1 => compile_heading(node, ctx, tag, 1, 0.060, 2.5),
        HtmlTag::H2 => compile_heading(node, ctx, tag, 2, 0.045, 2.2),
        HtmlTag::H3 => compile_heading(node, ctx, tag, 3, 0.035, 2.0),
        HtmlTag::H4 => compile_heading(node, ctx, tag, 4, 0.025, 1.8),
        HtmlTag::H5 => compile_heading(node, ctx, tag, 5, 0.020, 1.6),
        HtmlTag::H6 => compile_heading(node, ctx, tag, 6, 0.015, 1.4),

        // ---- Flow Containers, Separator, Pre, Quote, Lists & Figures (14) ----
        HtmlTag::Div => compile_generic_container(node, ctx, tag, 0.0, "generic"),
        HtmlTag::P => compile_generic_container(node, ctx, tag, 1.0, "paragraph"),
        HtmlTag::Hr => compile_hr(node, ctx),
        HtmlTag::Pre => compile_pre(node, ctx),
        HtmlTag::Blockquote => compile_blockquote(node, ctx),
        HtmlTag::Ol => compile_list_container(node, ctx, tag, None),
        HtmlTag::Ul => compile_list_container(node, ctx, tag, None),
        HtmlTag::Menu => compile_list_container(node, ctx, tag, Some(SPRING_ROVING_FOCUS)),
        HtmlTag::Li => compile_li(node, ctx),
        HtmlTag::Dl => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 1.0,
                default_fill: COL_SURFACE_SECTION,
                default_border: COL_BORDER_SUBTLE,
                default_border_w: 0.5,
                default_radius: 4.0,
                default_depth: 1.5,
                spring: None,
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::None,
                role_hint: "list",
            },
        ),
        HtmlTag::Dt => compile_dt(node, ctx),
        HtmlTag::Dd => compile_dd(node, ctx),
        HtmlTag::Figure => compile_landmark_slab(
            node,
            ctx,
            tag,
            LandmarkConfig {
                z_mult: 2.0,
                default_fill: COL_SURFACE_CARD,
                default_border: COL_BORDER_SUBTLE,
                default_border_w: 1.0,
                default_radius: 8.0,
                default_depth: 3.0,
                spring: Some(SPRING_HOVER_LIFT),
                spring_offset: Vec3::ZERO,
                decoration: LandmarkDecoration::None,
                role_hint: "figure",
            },
        ),
        HtmlTag::Figcaption => compile_figcaption(node, ctx),

        // ---- Inline Phrasing, Decorations, Code/Kbd/Mark, Scripts, BiDi, Breaks, Ruby & Edits (31) ----
        HtmlTag::A => compile_anchor(node, ctx),
        HtmlTag::Em | HtmlTag::Cite | HtmlTag::I => compile_italic_phrase(node, ctx, tag),
        HtmlTag::Strong | HtmlTag::B => compile_bold_phrase(node, ctx, tag),
        HtmlTag::Small => compile_small(node, ctx),
        HtmlTag::S => compile_strikethrough_phrase(node, ctx, tag, false),
        HtmlTag::Q => compile_inline_quote(node, ctx),
        HtmlTag::Dfn => compile_dotted_underline_phrase(node, ctx, tag, true),
        HtmlTag::Abbr => compile_dotted_underline_phrase(node, ctx, tag, false),
        HtmlTag::Data => compile_metadata_phrase(node, ctx, tag, "value"),
        HtmlTag::Time => compile_metadata_phrase(node, ctx, tag, "datetime"),
        HtmlTag::Code => compile_code_or_samp(node, ctx, tag, true),
        HtmlTag::Var => compile_var(node, ctx),
        HtmlTag::Samp => compile_code_or_samp(node, ctx, tag, false),
        HtmlTag::Kbd => compile_kbd(node, ctx),
        HtmlTag::Sub => compile_script_shift(node, ctx, tag, SUB_Y_SHIFT_EM),
        HtmlTag::Sup => compile_script_shift(node, ctx, tag, SUP_Y_SHIFT_EM),
        HtmlTag::U => compile_underline_phrase(node, ctx, tag, false),
        HtmlTag::Mark => compile_mark(node, ctx),
        HtmlTag::Span => compile_generic_container(node, ctx, tag, 0.0, "generic"),
        HtmlTag::Bdi => compile_bdi(node, ctx),
        HtmlTag::Bdo => compile_bdo(node, ctx),
        HtmlTag::Br => compile_standalone_br(node, ctx),
        HtmlTag::Wbr => compile_standalone_wbr(node, ctx),
        HtmlTag::Ruby => compile_ruby(node, ctx),
        HtmlTag::Rt => compile_standalone_rt(node, ctx),
        HtmlTag::Rp => compile_standalone_rp(node, ctx),
        HtmlTag::Ins => compile_underline_phrase(node, ctx, tag, true),
        HtmlTag::Del => compile_strikethrough_phrase(node, ctx, tag, true),

        _ => Ok(ChildControl::Descend),
    }
}

// ============================================================================
// Internal Geometry & Optical Emission Primitives (Strictly ExtrudedRoundedRect)
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct SlabGeomParams {
    center: Vec3,
    half_xy: [f64; 2],
    corner_radius: f64,
    half_depth_z: f64,
    bevel_radius: f64,
    transform: Transform3D,
}

/// Emits a validated thin 3D `ExtrudedRoundedRect` slab (NEVER isotropic `RoundedBox`).
/// Enforces `hx > 0, hy > 0, hz >= 0.25, 0 <= cr <= min(hx, hy), 0 <= br <= min(hz, cr)`.
fn emit_slab(
    ctx: &mut CompileCtx<'_>,
    node_id: NodeId,
    geom: SlabGeomParams,
    material: MaterialStyle,
) -> Result<Option<u32>, VuxError> {
    if ctx.viewport.is_degenerate_zero() || geom.half_xy[0] <= 0.0 || geom.half_xy[1] <= 0.0 {
        return Ok(None);
    }
    let hx = geom.half_xy[0];
    let hy = geom.half_xy[1];
    let hz = geom.half_depth_z.max(0.25);
    let cr = geom.corner_radius.clamp(0.0, hx.min(hy));
    let br = geom.bevel_radius.clamp(0.0, hz.min(cr));
    let id = ctx.emit_extruded_rounded_rect(
        node_id,
        geom.center,
        [hx, hy],
        cr,
        hz,
        br,
        geom.transform,
        material,
    )?;
    Ok(Some(id))
}

/// Emits an analytical 3D capsule bar (`<hr>`, `<blockquote>` accent, underlines, strikethroughs,
/// focus caret) with `zero_thickness_cull = false` so it NEVER disappears at coplanar `s_v == 0`.
fn emit_capsule_bar(
    ctx: &mut CompileCtx<'_>,
    node_id: NodeId,
    a: Vec3,
    b: Vec3,
    radius: f64,
    color: OklchColor,
) -> Result<Option<u32>, VuxError> {
    if ctx.viewport.is_degenerate_zero() {
        return Ok(None);
    }
    let r = radius.max(0.5);
    let mut mat = CompileCtx::solid_material(color, COL_TRANSPARENT, 0.0, 0.0);
    mat.zero_thickness_cull = false;
    let id = ctx.emit_capsule(node_id, a, b, r, mat)?;
    Ok(Some(id))
}

/// Emits discrete 3D vector dot spheres along `[origin.x, origin.x + span_w]` at
/// `(origin.y, origin.z)` for `<dfn>` and `<abbr>`, realizing exact 1-Lipschitz `\min_k f_sphere`
/// (NEVER `\sum_k`!).
fn emit_dotted_underline_spheres(
    ctx: &mut CompileCtx<'_>,
    node_id: NodeId,
    origin: Vec3,
    span_w: f64,
    font_size: f64,
    color: OklchColor,
) -> Result<usize, VuxError> {
    if ctx.viewport.is_degenerate_zero() || span_w <= 0.0 {
        return Ok(0);
    }
    let r_dot = (0.065 * font_size).max(0.75);
    let pitch = (4.0 * r_dot).max(3.5);
    let raw_count = floor_f64(span_w / pitch) as usize + 1;
    let count = raw_count.clamp(2, 128);
    let mut mat = CompileCtx::solid_material(color, COL_TRANSPARENT, 0.0, 0.0);
    mat.zero_thickness_cull = false;
    for k in 0..count {
        let cx = origin.x + r_dot + (k as f64) * pitch;
        if k > 1 && cx - r_dot > origin.x + span_w + r_dot {
            break;
        }
        ctx.emit_sphere(node_id, Vec3::new(cx, origin.y, origin.z), r_dot, mat)?;
    }
    Ok(count)
}

/// Emits a `vux-font` text run and snaps non-combining glyph advances onto an exact fixed
/// monospace pitch `MONO_ADVANCE_EM * size_em` (kerning disabled, combining marks centered).
fn emit_monospace_text_run(
    ctx: &mut CompileCtx<'_>,
    node_id: NodeId,
    text: &str,
    origin: Vec3,
    mut font_style: FontStyle,
    color: OklchColor,
) -> Result<(Option<GlyphRunSpan>, f64), VuxError> {
    if text.is_empty() || ctx.viewport.is_degenerate_zero() {
        return Ok((None, 0.0));
    }
    font_style.tracking = 0.0;
    let span = ctx.emit_text_run(node_id, text, origin, font_style, color)?;
    let Some(span) = span else {
        return Ok((None, 0.0));
    };
    let pitch = MONO_ADVANCE_EM * font_style.size_em;
    let start = span.start as usize;
    let end = start + (span.len as usize);
    let mut col = 0usize;
    let mut last_base_x = 0.0f64;
    if end <= ctx.positioned_glyphs.len() {
        for g in &mut ctx.positioned_glyphs[start..end] {
            if g.is_combining {
                g.pen_x = last_base_x + 0.5 * pitch;
            } else {
                last_base_x = (col as f64) * pitch;
                g.pen_x = last_base_x;
                col += 1;
            }
        }
    }
    let width = (col as f64) * pitch;
    Ok((Some(span), width))
}

/// Resolves the shared `+Y UP` inline baseline Y coordinate for an inline element inside its parent.
#[inline]
fn resolve_inline_baseline_y(
    node: &DomNode,
    ctx: &CompileCtx<'_>,
    lbox: LayoutBox3D,
    fallback_size: f64,
) -> (f64, f64) {
    let (parent_size, parent_lh) = match node.parent {
        Some(pid) => {
            let ps = ctx.style(pid);
            (ps.font_size.max(1.0), ps.line_height.max(1.0))
        }
        None => (fallback_size.max(1.0), 1.35),
    };
    let parent_line_h = (parent_size * parent_lh).max(8.0);
    let baseline_y = lbox.top() - parent_line_h + 0.2 * parent_size;
    (baseline_y, parent_size)
}

/// Checks if a node has at least one direct child matching `<br>` or `<wbr>`.
#[inline]
fn has_direct_line_break(node: &DomNode, dom: &DomTree) -> bool {
    node.children.iter().any(|&cid| {
        matches!(
            dom.get(cid).and_then(DomNode::html_tag),
            Some(HtmlTag::Br | HtmlTag::Wbr)
        )
    })
}

/// Checks if all direct children of `node` are `DomNodeKind::Text`.
#[inline]
fn all_children_are_text(node: &DomNode, dom: &DomTree) -> bool {
    !node.children.is_empty()
        && node
            .children
            .iter()
            .all(|&cid| matches!(dom.get(cid).map(|n| &n.kind), Some(DomNodeKind::Text(_))))
}

/// Checks if all direct children are text or inline W2 phrasing elements suitable for our
/// `+Y UP` line-break cursor (excludes block elements and W1/W3/W4/W5 subtrees).
fn all_children_inline_w2_or_text(node: &DomNode, dom: &DomTree) -> bool {
    node.children.iter().all(|&cid| match dom.get(cid).map(|n| &n.kind) {
        Some(DomNodeKind::Text(_)) => true,
        Some(DomNodeKind::Element { tag, .. }) => is_inline_w2_tag(*tag),
        _ => false,
    })
}

#[inline]
const fn is_inline_w2_tag(tag: HtmlTag) -> bool {
    matches!(
        tag,
        HtmlTag::A
            | HtmlTag::Em
            | HtmlTag::Strong
            | HtmlTag::Small
            | HtmlTag::S
            | HtmlTag::Cite
            | HtmlTag::Q
            | HtmlTag::Dfn
            | HtmlTag::Abbr
            | HtmlTag::Data
            | HtmlTag::Time
            | HtmlTag::Code
            | HtmlTag::Var
            | HtmlTag::Samp
            | HtmlTag::Kbd
            | HtmlTag::Sub
            | HtmlTag::Sup
            | HtmlTag::I
            | HtmlTag::B
            | HtmlTag::U
            | HtmlTag::Mark
            | HtmlTag::Span
            | HtmlTag::Bdi
            | HtmlTag::Bdo
            | HtmlTag::Br
            | HtmlTag::Wbr
            | HtmlTag::Ruby
            | HtmlTag::Ins
            | HtmlTag::Del
    )
}

/// Concatenates ONLY direct `DomNodeKind::Text` children (O(direct_children), zero deep traversal).
fn collect_direct_text(node: &DomNode, dom: &DomTree) -> String {
    let mut out = String::new();
    for &cid in &node.children {
        if let Some(DomNodeKind::Text(t)) = dom.get(cid).map(|n| &n.kind) {
            out.push_str(t);
        }
    }
    out
}

/// Emits Nyquist legibility diagnostic when a scaled glyph run falls below `3x5` px on discrete displays.
fn check_and_emit_nyquist(ctx: &mut CompileCtx<'_>, node_id: NodeId, font_size: f64) {
    let h_px = (font_size * ctx.viewport.dpi_scale).clamp(0.0, 65_535.0) as u16;
    let w_px = (font_size * 0.60 * ctx.viewport.dpi_scale).clamp(0.0, 65_535.0) as u16;
    let status = check_nyquist_legibility_px(w_px, h_px);
    if let Some(code) = status.warning()
        && matches!(
            ctx.display_class,
            DisplayClass::Class0BrailleTty | DisplayClass::Class1AMono1Bit
        )
    {
        ctx.emit_diagnostic(code, node_id, w_px as f64, h_px as f64);
    }
}

/// Appends `contenteditable` focus ring, blinking 3D caret capsule, selection slab, spring state,
/// ARIA `textbox` node, and UTF-8 grapheme metadata onto any W2 element when active (`T-API-04`).
fn attach_contenteditable_if_active(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    lbox: LayoutBox3D,
    style: &ComputedStyle3D,
    record: &mut SemanticElementRecord,
) -> Result<(), VuxError> {
    if !node.interactive_flags().contains(InteractiveApiFlag::CONTENTEDITABLE) {
        return Ok(());
    }

    ctx.register_focusable(node.id);

    let full_text = ctx.dom.collect_text_content(node.id);
    let trimmed = full_text.trim();
    let buffer = ContentEditableBuffer::new(trimmed);
    let bounds = buffer.grapheme_boundaries();
    let g_count = buffer.grapheme_count();
    let caret_byte = buffer.caret_byte();
    let caret_g = buffer.caret_grapheme();
    let blink_on = ContentEditableBuffer::caret_blink_visible(ctx.time_sec);
    let blink_alpha = if blink_on { 1.0 } else { 0.0 };

    // Format grapheme boundary byte offsets deterministically for machine readers
    let mut bounds_str = String::with_capacity(bounds.len() * 4);
    for (i, &b) in bounds.iter().enumerate() {
        if i > 0 {
            bounds_str.push(',');
        }
        bounds_str.push_str(&format!("{b}"));
    }

    let ce_mode = node
        .attr("contenteditable")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("true");

    record
        .attributes
        .insert(String::from("vux-aria-role"), String::from("textbox"));
    record
        .attributes
        .insert(String::from("aria-multiline"), String::from("true"));
    record
        .attributes
        .insert(String::from("vux-contenteditable-mode"), String::from(ce_mode));
    record
        .attributes
        .insert(String::from("vux-grapheme-count"), format!("{g_count}"));
    record
        .attributes
        .insert(String::from("vux-utf8-bytes"), format!("{}", buffer.as_str().len()));
    record
        .attributes
        .insert(String::from("vux-grapheme-boundaries"), bounds_str);
    record
        .attributes
        .insert(String::from("vux-caret-byte-offset"), format!("{caret_byte}"));
    record
        .attributes
        .insert(String::from("vux-caret-grapheme-index"), format!("{caret_g}"));
    record.attributes.insert(
        String::from("vux-caret-visible"),
        String::from(if blink_on { "true" } else { "false" }),
    );
    if record.text_content.is_empty() && !trimmed.is_empty() {
        record.text_content = String::from(trimmed);
    }

    // Critically damped caret-glide spring state (omega0=28, zeta=1.0)
    let caret_spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(node.html_tag().unwrap_or(HtmlTag::Div)),
        node.interactive_flags(),
        SPRING_CARET_GLIDE,
        SpringState::new(Vec3::new(0.0, 0.0, 0.0), Vec3::ZERO),
        CONTROL_Z_BIAS,
    )?;

    // Explicit ARIA textbox projection for Screen Readers & AI Agents
    let mut aria_states = AriaStates {
        focusable: true,
        ..AriaStates::default()
    };
    if node.has_attr("readonly") {
        aria_states.readonly = true;
    }
    ctx.emit_aria_node(VuxAriaNode {
        dom_node_id: node.id,
        role: "textbox",
        name: node
            .attr("aria-label")
            .map(String::from)
            .unwrap_or_else(|| String::from("Editable text")),
        value: String::from(buffer.as_str()),
        states: aria_states,
        bounds_3d: lbox.aabb(),
        tab_index: Some(0),
        live_region: None,
        is_password_masked: false,
        wcag_contrast: None,
        children: Vec::new(),
    });

    if lbox.visible && !ctx.viewport.is_degenerate_zero() {
        let w = lbox.width.max(style.font_size.max(16.0));
        let h = lbox.height.max((style.font_size * style.line_height).max(16.0));
        let z_ring = lbox.front_z() + CONTROL_Z_BIAS + caret_spring.spring_current.pos.z;

        // 1. Vectorized animated focus ring (`ExtrudedRoundedRect`)
        let ring_mat = CompileCtx::solid_material(
            OklchColor::new(0.20, 0.025, 4.30, 0.16),
            COL_EDIT_RING,
            2.0,
            0.5,
        );
        emit_slab(
            ctx,
            node.id,
            SlabGeomParams {
                center: Vec3::new(lbox.x + 0.5 * w, lbox.y + 0.5 * h, z_ring),
                half_xy: [0.5 * w, 0.5 * h],
                corner_radius: style.border_radius.max(4.0),
                half_depth_z: 0.5,
                bevel_radius: 0.25,
                transform: style.transform,
            },
            ring_mat,
        )?;

        // 2. Deterministic 3D blinking caret capsule (`Capsule`, zero_thickness_cull = false)
        let font_style = ctx.font_style_from_computed(style);
        let text_origin = Vec3::new(
            lbox.content_rect[0],
            lbox.content_rect[1] + 0.2 * style.font_size,
            z_ring + TEXT_Z_BIAS,
        );
        let caret_pos =
            buffer.caret_position_3d(text_origin, &font_style, &mut ctx.diagnostics)?;
        let caret_x = caret_pos.x.min(lbox.x + w - 2.0).max(lbox.x + 1.0);
        let caret_bot = lbox.y + 0.12 * style.font_size;
        let caret_top = (caret_bot + style.font_size * 1.10).min(lbox.y + h);
        let caret_col = OklchColor::new(
            COL_EDIT_CARET.l,
            COL_EDIT_CARET.c,
            COL_EDIT_CARET.h,
            blink_alpha,
        );
        emit_capsule_bar(
            ctx,
            node.id,
            Vec3::new(caret_x, caret_bot, caret_pos.z + 0.05),
            Vec3::new(caret_x, caret_top.max(caret_bot + 1.0), caret_pos.z + 0.05),
            1.0,
            caret_col,
        )?;

        // 3. Optional selection highlight slab when `data-selection="a..b"` is authored
        if let Some(sel_attr) = node.attr("data-selection")
            && let Some((a_s, b_s)) = sel_attr.split_once("..")
            && let (Ok(a_g), Ok(b_g)) = (a_s.trim().parse::<usize>(), b_s.trim().parse::<usize>())
            && a_g != b_g
        {
            let mut sel_buf = buffer;
            sel_buf.set_selection(a_g, b_g);
            if let Some((sb, eb)) = sel_buf.selection_byte_range() {
                let x_s = measure_text_advance_f64(
                    &sel_buf.as_str()[..sb],
                    &font_style,
                    &mut ctx.diagnostics,
                )?;
                let x_e = measure_text_advance_f64(
                    &sel_buf.as_str()[..eb],
                    &font_style,
                    &mut ctx.diagnostics,
                )?;
                let sel_w = (x_e - x_s).max(2.0);
                let sel_mat =
                    CompileCtx::solid_material(COL_EDIT_SELECT, COL_TRANSPARENT, 0.0, 0.0);
                emit_slab(
                    ctx,
                    node.id,
                    SlabGeomParams {
                        center: Vec3::new(
                            text_origin.x + x_s + 0.5 * sel_w,
                            0.5 * (caret_bot + caret_top),
                            z_ring + 0.05,
                        ),
                        half_xy: [0.5 * sel_w, 0.5 * (caret_top - caret_bot).max(2.0)],
                        corner_radius: 2.0,
                        half_depth_z: 0.25,
                        bevel_radius: 0.1,
                        transform: style.transform,
                    },
                    sel_mat,
                )?;
            }
        }
    }

    record.kinematics_equation = String::from(
        "contenteditable: u'' + 2*(1.0)*(28.0)*u' + (28.0)^2*u = 0; caret_vis(t) = (floor(2t) mod 2 == 0)",
    );
    Ok(())
}

// ============================================================================
// Landmark & Flow Container Compilers
// ============================================================================

#[derive(Debug, Clone, Copy)]
enum LandmarkDecoration {
    None,
    TopRuleLine,
    BottomRuleLine,
    LeftSeparatorCapsule,
    NavRailCapsuleAndPill,
}

#[derive(Debug, Clone, Copy)]
struct LandmarkConfig {
    z_mult: f64,
    default_fill: OklchColor,
    default_border: OklchColor,
    default_border_w: f64,
    default_radius: f64,
    default_depth: f64,
    spring: Option<SpringParams>,
    spring_offset: Vec3,
    decoration: LandmarkDecoration,
    role_hint: &'static str,
}

fn compile_landmark_slab(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
    cfg: LandmarkConfig,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let z_bias = cfg.z_mult * DELTA_Z_UNIT;
    let fill = if style.background.a > 0.01 {
        style.background
    } else {
        cfg.default_fill
    };
    let border_col = if style.border_width > 0.0 {
        style.border_color
    } else {
        cfg.default_border
    };
    let border_w = if style.border_width > 0.0 {
        style.border_width
    } else {
        cfg.default_border_w
    };
    let radius = if style.border_radius > 0.0 {
        style.border_radius
    } else {
        cfg.default_radius
    };
    let hz = (0.5 * lbox.depth.max(cfg.default_depth)).max(0.25);

    if let Some(sp) = cfg.spring {
        let _ = ctx.emit_spring_state(
            node.id,
            VuxElementKind::Html(tag),
            node.interactive_flags(),
            sp,
            SpringState::new(cfg.spring_offset, Vec3::ZERO),
            z_bias,
        )?;
    }

    if lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
        let mat = CompileCtx::solid_material(fill, border_col, border_w, (0.25 * radius).min(hz));
        let center = Vec3::new(
            lbox.x + 0.5 * lbox.width,
            lbox.y + 0.5 * lbox.height,
            lbox.z + 0.5 * lbox.depth + z_bias,
        );
        emit_slab(
            ctx,
            node.id,
            SlabGeomParams {
                center,
                half_xy: [0.5 * lbox.width, 0.5 * lbox.height],
                corner_radius: radius,
                half_depth_z: hz,
                bevel_radius: (0.25 * radius).min(hz),
                transform: style.transform,
            },
            mat,
        )?;

        let z_dec = lbox.front_z() + z_bias + 0.02;
        match cfg.decoration {
            LandmarkDecoration::None => {}
            LandmarkDecoration::TopRuleLine => {
                let line_mat = CompileCtx::solid_material(COL_TRANSPARENT, COL_BORDER_SUBTLE, 1.0, 0.0);
                ctx.emit_line(
                    node.id,
                    Vec3::new(lbox.x, lbox.top(), z_dec),
                    Vec3::new(lbox.right(), lbox.top(), z_dec),
                    line_mat,
                )?;
            }
            LandmarkDecoration::BottomRuleLine => {
                let line_mat = CompileCtx::solid_material(COL_TRANSPARENT, COL_BORDER_SUBTLE, 1.0, 0.0);
                ctx.emit_line(
                    node.id,
                    Vec3::new(lbox.x, lbox.y, z_dec),
                    Vec3::new(lbox.right(), lbox.y, z_dec),
                    line_mat,
                )?;
            }
            LandmarkDecoration::LeftSeparatorCapsule => {
                emit_capsule_bar(
                    ctx,
                    node.id,
                    Vec3::new(lbox.x + 1.5, lbox.y + 2.0, z_dec),
                    Vec3::new(lbox.x + 1.5, (lbox.top() - 2.0).max(lbox.y + 2.0), z_dec),
                    1.0,
                    COL_BORDER_SUBTLE,
                )?;
            }
            LandmarkDecoration::NavRailCapsuleAndPill => {
                // Edge hairline capsule along bottom of nav rail
                emit_capsule_bar(
                    ctx,
                    node.id,
                    Vec3::new(lbox.x + 2.0, lbox.y + 1.0, z_dec),
                    Vec3::new((lbox.right() - 2.0).max(lbox.x + 2.0), lbox.y + 1.0, z_dec),
                    0.75,
                    COL_BORDER_ACCENT,
                )?;
                // Roving-focus indicator pill slab clamped strictly inside nav bounds (1x1 viewport safe!)
                let pill_w = (lbox.width * 0.25).max(4.0_f64.min(lbox.width)).min(lbox.width);
                let pill_h = (lbox.height * 0.14).max(2.0_f64.min(lbox.height)).min(lbox.height);
                let pill_mat = CompileCtx::solid_material(COL_BORDER_ACCENT, COL_TRANSPARENT, 0.0, 0.25);
                emit_slab(
                    ctx,
                    node.id,
                    SlabGeomParams {
                        center: Vec3::new(lbox.x + 0.5 * pill_w, lbox.y + 0.5 * pill_h + 1.5, z_dec + 0.02),
                        half_xy: [0.5 * pill_w, 0.5 * pill_h],
                        corner_radius: 0.5 * pill_h,
                        half_depth_z: 0.35,
                        bevel_radius: 0.2,
                        transform: style.transform,
                    },
                    pill_mat,
                )?;
            }
        }
    }

    let control = if has_direct_line_break(node, ctx.dom) && all_children_inline_w2_or_text(node, ctx.dom) {
        compile_inline_flow_with_breaks(node, ctx, lbox, &style, z_bias)?;
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let boundary_eq = format!(
        "B(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w)",
        lbox.x, lbox.y, lbox.z, lbox.width, lbox.height, lbox.depth
    );
    let sdf_eq = format!(
        "f_slab = f_extrude(f_rbox_2D(p_xy; [{:.2},{:.2}], r={:.2}), p_z; hz={:.2})",
        0.5 * lbox.width,
        0.5 * lbox.height,
        radius,
        hz
    );
    let depth_eq = format!("z = z_parent + {:.2}*dz_0 ({:.3})", cfg.z_mult, lbox.z + z_bias);
    let kin_eq = match cfg.spring {
        Some(sp) => format!("u'' + 2*({:.2})*({:.1})*u' + ({:.1})^2*u = 0", sp.zeta, sp.omega0, sp.omega0),
        None => String::from("static (u(t) = 0)"),
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: &kin_eq,
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.attributes
        .entry(String::from("vux-aria-role"))
        .or_insert_with(|| String::from(cfg.role_hint));
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_generic_container(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
    z_mult: f64,
    role_hint: &'static str,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_bias = z_mult * DELTA_Z_UNIT;

    // Emit slab only when styled (keeps 10,000-nested transparent divs O(1) lightweight!)
    if lbox.visible
        && !ctx.viewport.is_degenerate_zero()
        && lbox.width > 0.0
        && lbox.height > 0.0
        && (style.background.a > 0.01 || style.border_width > 0.0)
    {
        let hz = (0.5 * lbox.depth).max(0.25);
        let mat = CompileCtx::solid_material(
            style.background,
            style.border_color,
            style.border_width,
            (0.25 * style.border_radius).min(hz),
        );
        emit_slab(
            ctx,
            node.id,
            SlabGeomParams {
                center: Vec3::new(
                    lbox.x + 0.5 * lbox.width,
                    lbox.y + 0.5 * lbox.height,
                    lbox.z + 0.5 * lbox.depth + z_bias,
                ),
                half_xy: [0.5 * lbox.width, 0.5 * lbox.height],
                corner_radius: style.border_radius,
                half_depth_z: hz,
                bevel_radius: (0.25 * style.border_radius).min(hz),
                transform: style.transform,
            },
            mat,
        )?;
    }

    let control = if has_direct_line_break(node, ctx.dom) && all_children_inline_w2_or_text(node, ctx.dom) {
        compile_inline_flow_with_breaks(node, ctx, lbox, &style, z_bias)?;
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let boundary_eq = format!(
        "B(u,v,w) = ({:.2},{:.2},{:.2}) + ({:.2}u,{:.2}v,{:.2}w)",
        lbox.x, lbox.y, lbox.z, lbox.width, lbox.height, lbox.depth
    );
    let sdf_eq = format!(
        "f_slab = f_extrude(f_rbox_2D(p_xy; [{:.2},{:.2}], r={:.2}), p_z; hz={:.2})",
        0.5 * lbox.width,
        0.5 * lbox.height,
        style.border_radius,
        (0.5 * lbox.depth).max(0.25)
    );
    let depth_eq = format!("z = z_parent + {:.2}*dz_0 ({:.3})", z_mult, lbox.z + z_bias);

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.attributes
        .entry(String::from("vux-aria-role"))
        .or_insert_with(|| String::from(role_hint));
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_address(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_bias = DELTA_Z_UNIT;

    if lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
        let fill = if style.background.a > 0.01 {
            style.background
        } else {
            COL_SURFACE_SECTION
        };
        let mat = CompileCtx::solid_material(fill, COL_BORDER_SUBTLE, 0.5, 0.25);
        emit_slab(
            ctx,
            node.id,
            SlabGeomParams {
                center: Vec3::new(
                    lbox.x + 0.5 * lbox.width,
                    lbox.y + 0.5 * lbox.height,
                    lbox.z + 0.5 * lbox.depth + z_bias,
                ),
                half_xy: [0.5 * lbox.width, 0.5 * lbox.height],
                corner_radius: style.border_radius.max(4.0),
                half_depth_z: (0.5 * lbox.depth).max(0.75),
                bevel_radius: 0.25,
                transform: style.transform,
            },
            mat,
        )?;
    }

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.slant_rad = ITALIC_SLANT_RAD;
            let origin = Vec3::new(
                lbox.content_rect[0],
                lbox.content_rect[1] + 0.2 * style.font_size,
                lbox.front_z() + z_bias + TEXT_Z_BIAS,
            );
            let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, style.color)?;
        }
        ChildControl::SkipChildren
    } else if has_direct_line_break(node, ctx.dom) && all_children_inline_w2_or_text(node, ctx.dom) {
        let mut slanted_style = style.clone();
        slanted_style.slant_rad = ITALIC_SLANT_RAD;
        compile_inline_flow_with_breaks(node, ctx, lbox, &slanted_style, z_bias)?;
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!(
        "min(f_slab(b_xy=[{:.2},{:.2}]), f_glyph(s={:.2}, w=400, psi=0.21))",
        0.5 * lbox.width,
        0.5 * lbox.height,
        style.font_size
    );
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Address),
        lbox,
        ElementEquations {
            boundary: "B_address(u,v) = slab + italic contact run (psi=0.21 rad)",
            sdf: &sdf_eq,
            depth: "z = z_parent + 1.0*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_heading(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
    level: u8,
    extrude_em: f64,
    z_mult: f64,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_bias = z_mult * DELTA_Z_UNIT;

    if lbox.visible
        && !ctx.viewport.is_degenerate_zero()
        && lbox.width > 0.0
        && lbox.height > 0.0
        && (style.background.a > 0.01 || style.border_width > 0.0)
    {
        let mat = CompileCtx::solid_material(style.background, style.border_color, style.border_width, 0.25);
        emit_slab(
            ctx,
            node.id,
            SlabGeomParams {
                center: lbox.center() + Vec3::new(0.0, 0.0, z_bias),
                half_xy: [0.5 * lbox.width, 0.5 * lbox.height],
                corner_radius: style.border_radius,
                half_depth_z: (0.5 * lbox.depth).max(0.25),
                bevel_radius: 0.25,
                transform: style.transform,
            },
            mat,
        )?;
    }

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.weight = style.font_weight.max(700);
            fs.extrude_depth = (extrude_em * fs.size_em).max(0.1);
            let origin = Vec3::new(
                lbox.content_rect[0],
                lbox.content_rect[1] + 0.2 * style.font_size,
                lbox.front_z() + z_bias + TEXT_Z_BIAS,
            );
            let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, style.color)?;
        }
        ChildControl::SkipChildren
    } else if has_direct_line_break(node, ctx.dom) && all_children_inline_w2_or_text(node, ctx.dom) {
        let mut h_style = style.clone();
        h_style.font_weight = style.font_weight.max(700);
        compile_inline_flow_with_breaks(node, ctx, lbox, &h_style, z_bias)?;
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let boundary_eq = format!("H{level}(u,v) = 3D extruded heading run at s={:.2}px", style.font_size);
    let sdf_eq = format!(
        "f_glyph(p; s={:.2}, w=700, psi={:.2}, d={:.3}*s)",
        style.font_size, style.slant_rad, extrude_em
    );
    let depth_eq = format!("z = z_parent + {:.1}*dz_0 ({:.3})", z_mult, lbox.front_z() + z_bias);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    rec.attributes
        .insert(String::from("aria-level"), format!("{level}"));
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_hr(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_hr = lbox.front_z() + DELTA_Z_UNIT;
    let r_hr = (0.05 * style.font_size).max(1.0);

    if lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 {
        let cy = lbox.y + 0.5 * lbox.height;
        let x_l = lbox.x + r_hr.min(0.5 * lbox.width);
        let x_r = (lbox.right() - r_hr).max(x_l);
        let col = if style.border_width > 0.0 {
            style.border_color
        } else {
            COL_HR_ROD
        };
        // CRITICAL: zero_thickness_cull = false so <hr> NEVER drops at coplanar eye s_v == 0!
        emit_capsule_bar(
            ctx,
            node.id,
            Vec3::new(x_l, cy, z_hr),
            Vec3::new(x_r, cy, z_hr),
            r_hr,
            col,
        )?;
    }

    let boundary_eq = format!(
        "L(t) = (1-t)*({:.2},{:.2},{:.2}) + t*({:.2},{:.2},{:.2})",
        lbox.x,
        lbox.y + 0.5 * lbox.height,
        z_hr,
        lbox.right(),
        lbox.y + 0.5 * lbox.height,
        z_hr
    );
    let sdf_eq = format!("f_cap(p; a_L, a_R, r_hr={:.3}) [zero_thickness_cull=false]", r_hr);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Hr),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: &sdf_eq,
            depth: "z = z_parent + 1.0*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, 0),
    );
    rec.attributes
        .insert(String::from("aria-orientation"), String::from("horizontal"));
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}

fn compile_pre(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_bias = DELTA_Z_UNIT;

    let _ = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Pre),
        node.interactive_flags(),
        SPRING_SCROLL,
        SpringState::default(),
        z_bias,
    )?;

    if lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
        let fill = if style.background.a > 0.01 {
            style.background
        } else {
            COL_SURFACE_CODE
        };
        let mat = CompileCtx::solid_material(fill, COL_BORDER_SUBTLE, 1.0, 0.5);
        emit_slab(
            ctx,
            node.id,
            SlabGeomParams {
                center: Vec3::new(
                    lbox.x + 0.5 * lbox.width,
                    lbox.y + 0.5 * lbox.height,
                    lbox.z + 0.5 * lbox.depth + z_bias,
                ),
                half_xy: [0.5 * lbox.width, 0.5 * lbox.height],
                corner_radius: style.border_radius.max(6.0),
                half_depth_z: (0.5 * lbox.depth).max(0.75),
                bevel_radius: 0.4,
                transform: style.transform,
            },
            mat,
        )?;
    }

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        text_payload = raw.clone();
        emit_preformatted_lines(node.id, &raw, lbox, &style, z_bias, ctx)?;
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!(
        "min(f_slab(b_xy=[{:.2},{:.2}]), f_glyph_mono(A_g=0.60*s, s={:.2}))",
        0.5 * lbox.width,
        0.5 * lbox.height,
        style.font_size
    );
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Pre),
        lbox,
        ElementEquations {
            boundary: "B_pre(u,v) = recessed slab + literal multi-line monospace runs (+Y UP)",
            sdf: &sdf_eq,
            depth: "z = z_parent + 1.0*dz_0",
            kinematics: "u'' + 2*(1.0)*(22.0)*u' + (22.0)^2*u = 0",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

/// Emits literal whitespace-preserving monospace lines stepping downward under `+Y UP`.
fn emit_preformatted_lines(
    node_id: NodeId,
    raw: &str,
    lbox: LayoutBox3D,
    style: &ComputedStyle3D,
    z_bias: f64,
    ctx: &mut CompileCtx<'_>,
) -> Result<(), VuxError> {
    if raw.is_empty() || !lbox.visible || ctx.viewport.is_degenerate_zero() {
        return Ok(());
    }
    let fs = ctx.font_style_from_computed(style);
    let dy_line = (style.font_size * style.line_height).max(8.0);
    let x0 = lbox.content_rect[0];
    let top_y = lbox.content_rect[1] + lbox.content_rect[3];
    let mut y_pen = top_y - dy_line + 0.2 * style.font_size;
    let z_text = lbox.front_z() + z_bias + TEXT_Z_BIAS;

    for raw_line in raw.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if !line.is_empty() {
            // Expand tabs deterministically to 4 spaces preserving literal alignment
            let expanded = if line.contains('\t') {
                let mut s = String::with_capacity(line.len() + 8);
                for ch in line.chars() {
                    if ch == '\t' {
                        s.push_str("    ");
                    } else {
                        s.push(ch);
                    }
                }
                s
            } else {
                String::from(line)
            };
            let _ = emit_monospace_text_run(
                ctx,
                node_id,
                &expanded,
                Vec3::new(x0, y_pen, z_text),
                fs,
                style.color,
            )?;
        }
        let (_, next_y) = step_line_break_y_up(x0, y_pen, dy_line);
        y_pen = next_y;
    }
    Ok(())
}

fn compile_blockquote(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_bias = 1.5 * DELTA_Z_UNIT;

    if lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
        let fill = if style.background.a > 0.01 {
            style.background
        } else {
            COL_SURFACE_CARD
        };
        let mat = CompileCtx::solid_material(fill, COL_BORDER_SUBTLE, 0.5, 0.4);
        emit_slab(
            ctx,
            node.id,
            SlabGeomParams {
                center: Vec3::new(
                    lbox.x + 0.5 * lbox.width,
                    lbox.y + 0.5 * lbox.height,
                    lbox.z + 0.5 * lbox.depth + z_bias,
                ),
                half_xy: [0.5 * lbox.width, 0.5 * lbox.height],
                corner_radius: style.border_radius.max(4.0),
                half_depth_z: (0.5 * lbox.depth).max(0.75),
                bevel_radius: 0.35,
                transform: style.transform,
            },
            mat,
        )?;

        // Left vertical accent bar capsule
        let r_q: f64 = 2.0;
        let x_bar = lbox.x + 6.0;
        let y_bot = lbox.y + r_q.min(0.5 * lbox.height);
        let y_top = (lbox.top() - r_q).max(y_bot);
        let z_bar = lbox.front_z() + z_bias + 0.05;
        emit_capsule_bar(
            ctx,
            node.id,
            Vec3::new(x_bar, y_bot, z_bar),
            Vec3::new(x_bar, y_top, z_bar),
            r_q,
            COL_QUOTE_ACCENT,
        )?;
    }

    let control = if has_direct_line_break(node, ctx.dom) && all_children_inline_w2_or_text(node, ctx.dom) {
        compile_inline_flow_with_breaks(node, ctx, lbox, &style, z_bias)?;
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!(
        "min(f_slab(b_xy=[{:.2},{:.2}]), f_cap(p; a_top, a_bot, r_q=2.0))",
        0.5 * lbox.width,
        0.5 * lbox.height
    );
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Blockquote),
        lbox,
        ElementEquations {
            boundary: "B_quote(u,v) = indented slab + left vertical accent capsule",
            sdf: &sdf_eq,
            depth: "z = z_parent + 1.5*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

// ============================================================================
// Lists (`<ol>`, `<ul>`, `<menu>`, `<li>`, `<dl>`, `<dt>`, `<dd>`) & `<figcaption>`
// ============================================================================

fn compile_list_container(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
    spring: Option<SpringParams>,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_mult = if tag == HtmlTag::Menu { 1.5 } else { 1.0 };
    let z_bias = z_mult * DELTA_Z_UNIT;

    if let Some(sp) = spring {
        let _ = ctx.emit_spring_state(
            node.id,
            VuxElementKind::Html(tag),
            node.interactive_flags(),
            sp,
            SpringState::default(),
            z_bias,
        )?;
    }

    if lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
        let fill = if style.background.a > 0.01 {
            style.background
        } else if tag == HtmlTag::Menu {
            COL_SURFACE_NAV
        } else {
            COL_SURFACE_SECTION
        };
        let mat = CompileCtx::solid_material(fill, COL_BORDER_SUBTLE, 0.5, 0.3);
        emit_slab(
            ctx,
            node.id,
            SlabGeomParams {
                center: Vec3::new(
                    lbox.x + 0.5 * lbox.width,
                    lbox.y + 0.5 * lbox.height,
                    lbox.z + 0.5 * lbox.depth + z_bias,
                ),
                half_xy: [0.5 * lbox.width, 0.5 * lbox.height],
                corner_radius: style.border_radius.max(4.0),
                half_depth_z: (0.5 * lbox.depth).max(0.5),
                bevel_radius: 0.25,
                transform: style.transform,
            },
            mat,
        )?;
    }

    let kin_eq = match spring {
        Some(sp) => format!("u'' + 2*({:.2})*({:.1})*u' + ({:.1})^2*u = 0", sp.zeta, sp.omega0, sp.omega0),
        None => String::from("static (u(t) = 0)"),
    };
    let sdf_eq = format!(
        "f_slab = f_extrude(f_rbox_2D(p_xy; [{:.2},{:.2}], r={:.2}), p_z; hz={:.2})",
        0.5 * lbox.width,
        0.5 * lbox.height,
        style.border_radius.max(4.0),
        (0.5 * lbox.depth).max(0.5)
    );
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: "B_list(u,v) = vertical stack container slab",
            sdf: &sdf_eq,
            depth: if tag == HtmlTag::Menu {
                "z = z_parent + 1.5*dz_0"
            } else {
                "z = z_parent + 1.0*dz_0"
            },
            kinematics: &kin_eq,
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, 0),
    );
    if tag == HtmlTag::Ol {
        let li_count = node
            .children
            .iter()
            .filter(|&&cid| ctx.dom.get(cid).and_then(DomNode::html_tag) == Some(HtmlTag::Li))
            .count() as i64;
        let reversed = node.has_attr("reversed");
        let start_val = node
            .attr("start")
            .and_then(|s| s.trim().parse::<i64>().ok())
            .unwrap_or(if reversed { li_count } else { 1 });
        rec.attributes
            .insert(String::from("vux-ol-start"), format!("{start_val}"));
        rec.attributes.insert(
            String::from("vux-ol-reversed"),
            String::from(if reversed { "true" } else { "false" }),
        );
    }
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::Descend)
}

/// Computes the exact signed ordinal value for `li_node` inside its parent `<ol>`.
fn compute_ol_ordinal(li_node: &DomNode, ol_node: &DomNode, dom: &DomTree) -> i64 {
    let reversed = ol_node.has_attr("reversed");
    let total_lis = ol_node
        .children
        .iter()
        .filter(|&&cid| dom.get(cid).and_then(DomNode::html_tag) == Some(HtmlTag::Li))
        .count() as i64;
    let start_val = ol_node
        .attr("start")
        .and_then(|s| s.trim().parse::<i64>().ok())
        .unwrap_or(if reversed { total_lis } else { 1 });

    let mut counter = start_val;
    for &cid in &ol_node.children {
        let Some(child) = dom.get(cid) else {
            continue;
        };
        if child.html_tag() != Some(HtmlTag::Li) {
            continue;
        }
        if let Some(v) = child.attr("value").and_then(|s| s.trim().parse::<i64>().ok()) {
            counter = v;
        }
        if cid == li_node.id {
            return counter;
        }
        counter = if reversed {
            counter.saturating_sub(1)
        } else {
            counter.saturating_add(1)
        };
    }
    counter
}

/// Counts unordered list nesting depth iteratively (bounded, zero recursion).
fn count_ul_nesting_depth(node: &DomNode, dom: &DomTree) -> usize {
    let mut depth = 0usize;
    let mut cur = node.parent;
    let mut guard = 0usize;
    while let Some(pid) = cur {
        guard += 1;
        if guard > 64 {
            break;
        }
        let Some(pnode) = dom.get(pid) else {
            break;
        };
        if matches!(pnode.html_tag(), Some(HtmlTag::Ul | HtmlTag::Menu)) {
            depth += 1;
        }
        cur = pnode.parent;
    }
    depth.max(1)
}

fn compile_li(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_bias = DELTA_Z_UNIT;

    let parent_node = node.parent.and_then(|pid| ctx.dom.get(pid));
    let parent_tag = parent_node.and_then(DomNode::html_tag);

    let mut marker_desc = String::new();
    let mut marker_sdf = String::from("f_sphere(p - c_m; r_m)");

    if lbox.visible && !ctx.viewport.is_degenerate_zero() {
        let marker_z = lbox.front_z() + z_bias + TEXT_Z_BIAS;
        let marker_y = lbox.y + 0.5 * lbox.height;
        let marker_x = (lbox.x - 10.0).max(2.0);

        if parent_tag == Some(HtmlTag::Ol)
            && let Some(ol_node) = parent_node
        {
            let ordinal = compute_ol_ordinal(node, ol_node, ctx.dom);
            let list_type = node
                .attr("type")
                .or_else(|| ol_node.attr("type"))
                .unwrap_or("1");
            let marker = format_ol_marker(ordinal, list_type);
            let fs = ctx.font_style_from_computed(&style);
            let adv = measure_text_advance_f64(&marker, &fs, &mut ctx.diagnostics)?;
            let origin = Vec3::new(
                (lbox.x - adv - 4.0).max(0.0),
                lbox.y + 0.2 * style.font_size,
                marker_z,
            );
            let _ = ctx.emit_text_run(node.id, &marker, origin, fs, style.color)?;
            marker_desc = marker;
            marker_sdf = format!("f_glyph(ordinal={ordinal}, s={:.2})", style.font_size);
        } else {
            // Unordered <ul> / <menu> vectorized 3D bullet marker
            let ul_type = node
                .attr("type")
                .or_else(|| parent_node.and_then(|p| p.attr("type")));
            let depth = count_ul_nesting_depth(node, ctx.dom);
            let bullet_kind = match ul_type {
                Some(t) if t.eq_ignore_ascii_case("circle") => 1,
                Some(t) if t.eq_ignore_ascii_case("square") => 2,
                Some(t) if t.eq_ignore_ascii_case("disc") => 0,
                _ => (depth - 1) % 3,
            };
            let r_m = (0.18 * style.font_size).clamp(2.0, 4.5);
            let mut mat = CompileCtx::solid_material(style.color, COL_TRANSPARENT, 0.0, 0.0);
            mat.zero_thickness_cull = false;
            match bullet_kind {
                0 => {
                    ctx.emit_sphere(node.id, Vec3::new(marker_x, marker_y, marker_z), r_m, mat)?;
                    marker_desc = String::from("disc");
                    marker_sdf = format!("f_sphere(p - c_m; r_m={r_m:.2})");
                }
                1 => {
                    let minor = (0.35 * r_m).max(0.6);
                    let major = r_m.max(minor + 0.5);
                    ctx.emit_torus(
                        node.id,
                        Vec3::new(marker_x, marker_y, marker_z),
                        Vec3::Z,
                        major,
                        minor,
                        mat,
                    )?;
                    marker_desc = String::from("circle");
                    marker_sdf = format!("f_torus(p - c_m; R={major:.2}, r={minor:.2})");
                }
                _ => {
                    emit_slab(
                        ctx,
                        node.id,
                        SlabGeomParams {
                            center: Vec3::new(marker_x, marker_y, marker_z),
                            half_xy: [r_m, r_m],
                            corner_radius: 0.0,
                            half_depth_z: 0.5,
                            bevel_radius: 0.0,
                            transform: Transform3D::IDENTITY,
                        },
                        mat,
                    )?;
                    marker_desc = String::from("square");
                    marker_sdf = format!("f_slab(p - c_m; b_xy=[{r_m:.2},{r_m:.2}], r=0)");
                }
            }
        }
    }

    if parent_tag == Some(HtmlTag::Menu) {
        let _ = ctx.emit_spring_state(
            node.id,
            VuxElementKind::Html(HtmlTag::Li),
            node.interactive_flags(),
            SPRING_ROVING_FOCUS,
            SpringState::default(),
            z_bias,
        )?;
    }

    let control = if has_direct_line_break(node, ctx.dom) && all_children_inline_w2_or_text(node, ctx.dom) {
        compile_inline_flow_with_breaks(node, ctx, lbox, &style, z_bias)?;
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Li),
        lbox,
        ElementEquations {
            boundary: "B_li(u,v) = list item flow slab + analytical 3D marker",
            sdf: &marker_sdf,
            depth: "z = z_parent + 1.0*dz_0",
            kinematics: if parent_tag == Some(HtmlTag::Menu) {
                "u'' + 2*(0.90)*(28.0)*u' + (28.0)^2*u = 0"
            } else {
                "static (u(t) = 0)"
            },
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    if !marker_desc.is_empty() {
        rec.attributes
            .insert(String::from("vux-list-marker"), marker_desc);
    }
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_dt(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_bias = 1.2 * DELTA_Z_UNIT;

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.weight = style.font_weight.max(600);
            let origin = Vec3::new(
                lbox.content_rect[0],
                lbox.content_rect[1] + 0.2 * style.font_size,
                lbox.front_z() + z_bias + TEXT_Z_BIAS,
            );
            let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, style.color)?;
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!("f_glyph(p; s={:.2}, w=600, psi=0.0)", style.font_size);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Dt),
        lbox,
        ElementEquations {
            boundary: "B_dt(u,v) = left-anchored term glyph run",
            sdf: &sdf_eq,
            depth: "z = z_parent + 1.2*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    rec.attributes
        .insert(String::from("vux-aria-role"), String::from("term"));
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_dd(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_bias = DELTA_Z_UNIT;
    let indent_x = 2.0 * style.font_size;

    let mut indented_box = lbox;
    indented_box.x += indent_x;
    indented_box.width = (lbox.width - indent_x).max(style.font_size);
    indented_box.content_rect[0] += indent_x;
    indented_box.content_rect[2] = (lbox.content_rect[2] - indent_x).max(style.font_size);

    if lbox.visible && !ctx.viewport.is_degenerate_zero() && indented_box.width > 0.0 && lbox.height > 0.0 {
        let fill = if style.background.a > 0.01 {
            style.background
        } else {
            COL_SURFACE_SECTION
        };
        let mat = CompileCtx::solid_material(fill, COL_TRANSPARENT, 0.0, 0.25);
        emit_slab(
            ctx,
            node.id,
            SlabGeomParams {
                center: Vec3::new(
                    indented_box.x + 0.5 * indented_box.width,
                    indented_box.y + 0.5 * indented_box.height,
                    indented_box.z + 0.5 * indented_box.depth + z_bias,
                ),
                half_xy: [0.5 * indented_box.width, 0.5 * indented_box.height],
                corner_radius: style.border_radius.max(3.0),
                half_depth_z: (0.5 * indented_box.depth).max(0.5),
                bevel_radius: 0.2,
                transform: style.transform,
            },
            mat,
        )?;
    }

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let fs = ctx.font_style_from_computed(&style);
            let origin = Vec3::new(
                indented_box.content_rect[0],
                indented_box.content_rect[1] + 0.2 * style.font_size,
                indented_box.front_z() + z_bias + TEXT_Z_BIAS,
            );
            let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, style.color)?;
        }
        ChildControl::SkipChildren
    } else if has_direct_line_break(node, ctx.dom) && all_children_inline_w2_or_text(node, ctx.dom) {
        compile_inline_flow_with_breaks(node, ctx, indented_box, &style, z_bias)?;
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!(
        "f_slab(p - (c + [{indent_x:.2},0,0]); b_xy=[{:.2},{:.2}])",
        0.5 * indented_box.width,
        0.5 * indented_box.height
    );
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Dd),
        indented_box,
        ElementEquations {
            boundary: "B_dd(u,v) = indented (+2.0*em) definition flow slab",
            sdf: &sdf_eq,
            depth: "z = z_parent + 1.0*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    rec.attributes
        .insert(String::from("vux-aria-role"), String::from("definition"));
    attach_contenteditable_if_active(node, ctx, indented_box, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_figcaption(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_bias = DELTA_Z_UNIT;

    let parent_size = node
        .parent
        .map(|pid| ctx.style(pid).font_size)
        .unwrap_or(style.font_size)
        .max(1.0);
    let cap_size = (FIGCAPTION_SCALE_FACTOR * parent_size).max(1.0);

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.size_em = cap_size;
            fs.slant_rad = CAPTION_SLANT_RAD;
            let origin = Vec3::new(
                lbox.content_rect[0],
                lbox.content_rect[1] + 0.2 * cap_size,
                lbox.front_z() + z_bias + TEXT_Z_BIAS,
            );
            let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, style.color)?;
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!("f_glyph(p; s=0.88*s0={cap_size:.2}, w=400, psi=0.14)");
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Figcaption),
        lbox,
        ElementEquations {
            boundary: "B_figcaption(u,v) = figure-edge anchored caption run",
            sdf: &sdf_eq,
            depth: "z = z_parent + 1.0*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    rec.attributes
        .insert(String::from("vux-aria-role"), String::from("caption"));
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

// ============================================================================
// Inline Phrasing, Hyperlink, Decorations, Pills, Keycap, Scripts, BiDi & Edits
// ============================================================================

fn compile_anchor(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let has_href = node.has_attr("href");

    let mut dz_hover = DELTA_Z_UNIT;
    if has_href {
        ctx.register_focusable(node.id);
        let st = ctx.emit_spring_state(
            node.id,
            VuxElementKind::Html(HtmlTag::A),
            node.interactive_flags(),
            SPRING_LINK_TAP,
            SpringState::new(Vec3::new(0.0, 0.0, 0.0), Vec3::ZERO),
            CONTROL_Z_BIAS,
        )?;
        dz_hover = CONTROL_Z_BIAS + st.spring_current.pos.z;
    }

    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);
    let z_text = lbox.front_z() + dz_hover + TEXT_Z_BIAS;
    let mut text_payload = String::new();
    let mut measured_w = lbox.width;

    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let fs = ctx.font_style_from_computed(&style);
            let link_col = if has_href { COL_LINK_ACCENT } else { style.color };
            let _ = ctx.emit_text_run(
                node.id,
                trimmed,
                Vec3::new(lbox.x, baseline_y, z_text),
                fs,
                link_col,
            )?;
            let adv = measure_text_advance_f64(trimmed, &fs, &mut ctx.diagnostics)?;
            if adv > 0.0 {
                measured_w = adv;
            }
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    if has_href && lbox.visible && !ctx.viewport.is_degenerate_zero() && measured_w > 0.0 {
        // Analytical underline capsule
        let y_u = baseline_y - 0.14 * style.font_size;
        let r_u = (0.055 * style.font_size).max(0.75);
        emit_capsule_bar(
            ctx,
            node.id,
            Vec3::new(lbox.x, y_u, z_text),
            Vec3::new(lbox.x + measured_w, y_u, z_text),
            r_u,
            COL_LINK_ACCENT,
        )?;

        // Analytical focus halo slab (`ExtrudedRoundedRect`)
        let pad = 2.0;
        let ring_h = (style.font_size * 1.25).max(lbox.height).max(4.0);
        let ring_mat = CompileCtx::solid_material(COL_TRANSPARENT, COL_LINK_ACCENT, 1.0, 0.25);
        emit_slab(
            ctx,
            node.id,
            SlabGeomParams {
                center: Vec3::new(
                    lbox.x + 0.5 * measured_w,
                    baseline_y + 0.30 * style.font_size,
                    lbox.front_z() + dz_hover,
                ),
                half_xy: [0.5 * measured_w + pad, 0.5 * ring_h],
                corner_radius: 3.0,
                half_depth_z: 0.35,
                bevel_radius: 0.2,
                transform: style.transform,
            },
            ring_mat,
        )?;
    }

    let sdf_eq = if has_href {
        "min(f_glyph(p), f_cap_underline(p), f_slab_focus_ring(p))"
    } else {
        "f_glyph(p)"
    };
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::A),
        lbox,
        ElementEquations {
            boundary: "B_a(u,v) = hyperlink glyph run + underline capsule + focus ring",
            sdf: sdf_eq,
            depth: "z = z_parent + dz_hover(t)",
            kinematics: if has_href {
                "u'' + 2*(0.85)*(28.0)*u' + (28.0)^2*u = 0 [Idle->Hover->Active->Visited]"
            } else {
                "static (u(t) = 0)"
            },
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    rec.attributes.insert(
        String::from("vux-aria-role"),
        String::from(if has_href { "link" } else { "generic" }),
    );
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_italic_phrase(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.slant_rad = ITALIC_SLANT_RAD;
            let origin = Vec3::new(lbox.x, baseline_y, lbox.front_z() + 0.5 * DELTA_Z_UNIT + TEXT_Z_BIAS);
            let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, style.color)?;
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!(
        "f_glyph(p; s={:.2}, w={}, psi=0.21) * sigma_min(M_typo)",
        style.font_size, style.font_weight
    );
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: "B_italic(u,v) = sheared glyph run S_psi (psi=0.21 rad)",
            sdf: &sdf_eq,
            depth: "z = z_parent + 0.5*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_bold_phrase(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_mult = if tag == HtmlTag::Strong { 0.8 } else { 0.7 };
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.weight = style.font_weight.max(700);
            let origin = Vec3::new(
                lbox.x,
                baseline_y,
                lbox.front_z() + z_mult * DELTA_Z_UNIT + TEXT_Z_BIAS,
            );
            let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, style.color)?;
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!("f_glyph(p; s={:.2}, w=700, psi={:.2})", style.font_size, style.slant_rad);
    let depth_eq = format!("z = z_parent + {z_mult:.1}*dz_0");
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: "B_bold(u,v) = bold Minkowski/Multi-Master glyph run (w=700)",
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_small(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, parent_size) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);
    let small_size = (SMALL_SCALE_FACTOR * parent_size).max(1.0);
    check_and_emit_nyquist(ctx, node.id, small_size);

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.size_em = small_size;
            let origin = Vec3::new(lbox.x, baseline_y, lbox.front_z() + 0.5 * DELTA_Z_UNIT + TEXT_Z_BIAS);
            let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, style.color)?;
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!("f_glyph(p; s=0.833*s0={small_size:.2}, w={})", style.font_weight);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Small),
        lbox,
        ElementEquations {
            boundary: "B_small(u,v) = 0.833x Nyquist-guarded glyph run",
            sdf: &sdf_eq,
            depth: "z = z_parent + 0.5*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_underline_phrase(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
    is_ins: bool,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);
    let z_base = lbox.front_z() + 0.8 * DELTA_Z_UNIT;

    let mut text_payload = String::new();
    let mut measured_w = lbox.width;

    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let fs = ctx.font_style_from_computed(&style);
            let adv = measure_text_advance_f64(trimmed, &fs, &mut ctx.diagnostics)?;
            if adv > 0.0 {
                measured_w = adv;
            }
            if is_ins {
                let slab_h = (style.font_size * 1.25).max(4.0);
                let slab_mat = CompileCtx::solid_material(COL_INS_BG, COL_INS_LINE, 0.5, 0.25);
                emit_slab(
                    ctx,
                    node.id,
                    SlabGeomParams {
                        center: Vec3::new(
                            lbox.x + 0.5 * measured_w,
                            baseline_y + 0.30 * style.font_size,
                            z_base - 0.02,
                        ),
                        half_xy: [0.5 * measured_w + 2.0, 0.5 * slab_h],
                        corner_radius: (0.12 * style.font_size).min(0.5 * slab_h),
                        half_depth_z: 0.35,
                        bevel_radius: 0.15,
                        transform: style.transform,
                    },
                    slab_mat,
                )?;
            }
            let _ = ctx.emit_text_run(
                node.id,
                trimmed,
                Vec3::new(lbox.x, baseline_y, z_base + TEXT_Z_BIAS),
                fs,
                style.color,
            )?;
        }
        ChildControl::SkipChildren
    } else {
        if is_ins && lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
            let slab_mat = CompileCtx::solid_material(COL_INS_BG, COL_INS_LINE, 0.5, 0.25);
            emit_slab(
                ctx,
                node.id,
                SlabGeomParams {
                    center: lbox.center() + Vec3::new(0.0, 0.0, 0.5 * DELTA_Z_UNIT),
                    half_xy: [0.5 * lbox.width, 0.5 * lbox.height],
                    corner_radius: 3.0,
                    half_depth_z: 0.35,
                    bevel_radius: 0.15,
                    transform: style.transform,
                },
                slab_mat,
            )?;
        }
        ChildControl::Descend
    };

    if lbox.visible && !ctx.viewport.is_degenerate_zero() && measured_w > 0.0 {
        let y_u = baseline_y - 0.14 * style.font_size;
        let r_u = (0.055 * style.font_size).max(0.75);
        let line_col = if is_ins { COL_INS_LINE } else { style.color };
        emit_capsule_bar(
            ctx,
            node.id,
            Vec3::new(lbox.x, y_u, z_base + TEXT_Z_BIAS),
            Vec3::new(lbox.x + measured_w, y_u, z_base + TEXT_Z_BIAS),
            r_u,
            line_col,
        )?;
    }

    let sdf_eq = if is_ins {
        "min(f_slab_ins(p), f_glyph(p), f_cap_underline(p; y_u = y_0 - 0.14*s))"
    } else {
        "min(f_glyph(p), f_cap_underline(p; y_u = y_0 - 0.14*s))"
    };
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: "B_underline(u,v) = glyph run + underline capsule (+ ins slab)",
            sdf: sdf_eq,
            depth: "z = z_parent + 0.8*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_strikethrough_phrase(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
    is_del: bool,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);
    let z_mult = if is_del { 0.8 } else { 1.2 };
    let z_base = lbox.front_z() + z_mult * DELTA_Z_UNIT;

    let mut text_payload = String::new();
    let mut measured_w = lbox.width;

    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let fs = ctx.font_style_from_computed(&style);
            let adv = measure_text_advance_f64(trimmed, &fs, &mut ctx.diagnostics)?;
            if adv > 0.0 {
                measured_w = adv;
            }
            if is_del {
                let slab_h = (style.font_size * 1.25).max(4.0);
                let slab_mat = CompileCtx::solid_material(COL_DEL_BG, COL_DEL_LINE, 0.5, 0.25);
                emit_slab(
                    ctx,
                    node.id,
                    SlabGeomParams {
                        center: Vec3::new(
                            lbox.x + 0.5 * measured_w,
                            baseline_y + 0.30 * style.font_size,
                            z_base - 0.02,
                        ),
                        half_xy: [0.5 * measured_w + 2.0, 0.5 * slab_h],
                        corner_radius: (0.12 * style.font_size).min(0.5 * slab_h),
                        half_depth_z: 0.35,
                        bevel_radius: 0.15,
                        transform: style.transform,
                    },
                    slab_mat,
                )?;
            }
            let _ = ctx.emit_text_run(
                node.id,
                trimmed,
                Vec3::new(lbox.x, baseline_y, z_base + TEXT_Z_BIAS),
                fs,
                style.color,
            )?;
        }
        ChildControl::SkipChildren
    } else {
        if is_del && lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
            let slab_mat = CompileCtx::solid_material(COL_DEL_BG, COL_DEL_LINE, 0.5, 0.25);
            emit_slab(
                ctx,
                node.id,
                SlabGeomParams {
                    center: lbox.center() + Vec3::new(0.0, 0.0, 0.5 * DELTA_Z_UNIT),
                    half_xy: [0.5 * lbox.width, 0.5 * lbox.height],
                    corner_radius: 3.0,
                    half_depth_z: 0.35,
                    bevel_radius: 0.15,
                    transform: style.transform,
                },
                slab_mat,
            )?;
        }
        ChildControl::Descend
    };

    if lbox.visible && !ctx.viewport.is_degenerate_zero() && measured_w > 0.0 {
        let y_m = baseline_y + 0.30 * style.font_size;
        let r_s = (0.055 * style.font_size).max(0.75);
        let line_col = if is_del { COL_DEL_LINE } else { style.color };
        emit_capsule_bar(
            ctx,
            node.id,
            Vec3::new(lbox.x, y_m, z_base + TEXT_Z_BIAS + 0.05),
            Vec3::new(lbox.x + measured_w, y_m, z_base + TEXT_Z_BIAS + 0.05),
            r_s,
            line_col,
        )?;
    }

    let sdf_eq = if is_del {
        "min(f_slab_del(p), f_glyph(p), f_cap_strike(p; y_m = y_0 + 0.30*s))"
    } else {
        "min(f_glyph(p), f_cap_strike(p; y_m = y_0 + 0.30*s))"
    };
    let depth_eq = format!("z = z_parent + {z_mult:.1}*dz_0");
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: "B_strike(u,v) = glyph run + mid-x-height strikethrough capsule",
            sdf: sdf_eq,
            depth: &depth_eq,
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    rec.attributes
        .insert(String::from("vux-aria-role"), String::from("deletion"));
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_inline_quote(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);

    // Locale-aware analytical quotes guaranteed present in vux-font ROM (zero .notdef!)
    let use_guillemets = node
        .attr("lang")
        .is_some_and(|l| l.starts_with("fr") || l.starts_with("FR"));
    let (q_open, q_close) = if use_guillemets {
        ("«", "»")
    } else {
        ("\"", "\"")
    };

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        let quoted = format!("{q_open}{trimmed}{q_close}");
        text_payload = quoted.clone();
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let fs = ctx.font_style_from_computed(&style);
            let origin = Vec3::new(lbox.x, baseline_y, lbox.front_z() + 0.5 * DELTA_Z_UNIT + TEXT_Z_BIAS);
            let _ = ctx.emit_text_run(node.id, &quoted, origin, fs, style.color)?;
        }
        ChildControl::SkipChildren
    } else {
        // Bracket child elements with analytical open/close quote runs
        if lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let fs = ctx.font_style_from_computed(&style);
            let z = lbox.front_z() + 0.5 * DELTA_Z_UNIT + TEXT_Z_BIAS;
            let _ = ctx.emit_text_run(node.id, q_open, Vec3::new(lbox.x, baseline_y, z), fs, style.color)?;
            let _ = ctx.emit_text_run(
                node.id,
                q_close,
                Vec3::new((lbox.right() - 0.5 * style.font_size).max(lbox.x), baseline_y, z),
                fs,
                style.color,
            )?;
        }
        ChildControl::Descend
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Q),
        lbox,
        ElementEquations {
            boundary: "B_q(u,v) = locale-quoted analytical glyph run",
            sdf: "f_glyph(p; q_open + text + q_close)",
            depth: "z = z_parent + 0.5*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_dotted_underline_phrase(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
    italic: bool,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);
    let z_text = lbox.front_z() + 0.5 * DELTA_Z_UNIT + TEXT_Z_BIAS;

    let mut text_payload = String::new();
    let mut measured_w = lbox.width;

    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut fs = ctx.font_style_from_computed(&style);
            if italic {
                fs.slant_rad = ITALIC_SLANT_RAD;
            }
            let _ = ctx.emit_text_run(
                node.id,
                trimmed,
                Vec3::new(lbox.x, baseline_y, z_text),
                fs,
                style.color,
            )?;
            let adv = measure_text_advance_f64(trimmed, &fs, &mut ctx.diagnostics)?;
            if adv > 0.0 {
                measured_w = adv;
            }
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let mut dot_count = 0usize;
    if lbox.visible && !ctx.viewport.is_degenerate_zero() && measured_w > 0.0 {
        let y_dot = baseline_y - 0.16 * style.font_size;
        dot_count = emit_dotted_underline_spheres(
            ctx,
            node.id,
            Vec3::new(lbox.x, y_dot, z_text),
            measured_w,
            style.font_size,
            COL_BORDER_ACCENT,
        )?;
    }

    // <abbr title="..."> registers critically damped tooltip reveal spring (omega0=24, zeta=1.0)
    let has_title = tag == HtmlTag::Abbr
        && node
            .attr("title")
            .is_some_and(|t| !t.trim().is_empty());
    if has_title {
        let _ = ctx.emit_spring_state(
            node.id,
            VuxElementKind::Html(tag),
            node.interactive_flags(),
            SPRING_TOOLTIP_REVEAL,
            SpringState::default(),
            CONTROL_Z_BIAS,
        )?;
    }

    let sdf_eq = format!(
        "min(f_glyph(p), min_{{k=0..{dot_count}}} f_sphere(p - c_k; r_d={:.3}))",
        (0.065 * style.font_size).max(0.75)
    );
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: "B_dotted(u,v) = glyph run + discrete sphere dot centers c_k",
            sdf: &sdf_eq,
            depth: "z = z_parent + 0.5*dz_0",
            kinematics: if has_title {
                "u'' + 2*(1.0)*(24.0)*u' + (24.0)^2*u = 0 [tooltip opacity in [0,1]]"
            } else {
                "static (u(t) = 0)"
            },
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    if tag == HtmlTag::Dfn {
        rec.attributes
            .insert(String::from("vux-aria-role"), String::from("term"));
    }
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_metadata_phrase(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
    meta_attr: &'static str,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let fs = ctx.font_style_from_computed(&style);
            let _ = ctx.emit_text_run(
                node.id,
                trimmed,
                Vec3::new(lbox.x, baseline_y, lbox.front_z() + 0.5 * DELTA_Z_UNIT + TEXT_Z_BIAS),
                fs,
                style.color,
            )?;
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let meta_val = node.attr(meta_attr).unwrap_or("");
    let boundary_eq = format!("B_{}(u,v) = inline glyph run [{meta_attr}='{meta_val}']", tag.tag_name());
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: "f_glyph(p; s, w, psi)",
            depth: "z = z_parent + 0.5*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    if tag == HtmlTag::Time {
        rec.attributes
            .insert(String::from("vux-aria-role"), String::from("time"));
    }
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_code_or_samp(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
    is_code: bool,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_mult = if is_code { 0.8 } else { 0.6 };
    let z_base = lbox.front_z() + z_mult * DELTA_Z_UNIT;
    let in_pre = node
        .parent
        .and_then(|pid| ctx.dom.get(pid))
        .and_then(DomNode::html_tag)
        == Some(HtmlTag::Pre);

    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);
    let pad_x = 0.25 * style.font_size;
    let slab_h = (style.font_size * 1.30).max(4.0);
    let fill = if style.background.a > 0.01 {
        style.background
    } else if is_code {
        COL_SURFACE_CODE
    } else {
        COL_SURFACE_SAMP
    };

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        if in_pre {
            text_payload = raw.clone();
            emit_preformatted_lines(node.id, &raw, lbox, &style, z_mult * DELTA_Z_UNIT, ctx)?;
        } else {
            let trimmed = raw.trim();
            text_payload = String::from(trimmed);
            if lbox.visible && !ctx.viewport.is_degenerate_zero() {
                let fs = ctx.font_style_from_computed(&style);
                let (_, mono_w) = emit_monospace_text_run(
                    ctx,
                    node.id,
                    trimmed,
                    Vec3::new(lbox.x + pad_x, baseline_y, z_base + TEXT_Z_BIAS),
                    fs,
                    style.color,
                )?;
                let pill_w = (mono_w + 2.0 * pad_x).max(lbox.width).max(style.font_size);
                let hy = 0.5 * slab_h;
                let cr = (0.15 * style.font_size).min(hy);
                let hz = 0.75;
                let mat = CompileCtx::solid_material(fill, COL_BORDER_SUBTLE, 0.75, 0.35_f64.min(cr));
                emit_slab(
                    ctx,
                    node.id,
                    SlabGeomParams {
                        center: Vec3::new(
                            lbox.x + 0.5 * pill_w,
                            baseline_y + 0.30 * style.font_size,
                            z_base,
                        ),
                        half_xy: [0.5 * pill_w, hy],
                        corner_radius: cr,
                        half_depth_z: hz,
                        bevel_radius: 0.35_f64.min(hz).min(cr),
                        transform: style.transform,
                    },
                    mat,
                )?;
            }
        }
        ChildControl::SkipChildren
    } else {
        if !in_pre && lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
            let hy = 0.5 * lbox.height;
            let cr = (0.15 * style.font_size).min(hy);
            let mat = CompileCtx::solid_material(fill, COL_BORDER_SUBTLE, 0.75, 0.35_f64.min(cr));
            emit_slab(
                ctx,
                node.id,
                SlabGeomParams {
                    center: lbox.center() + Vec3::new(0.0, 0.0, z_mult * DELTA_Z_UNIT),
                    half_xy: [0.5 * lbox.width, hy],
                    corner_radius: cr,
                    half_depth_z: 0.75,
                    bevel_radius: 0.35_f64.min(cr),
                    transform: style.transform,
                },
                mat,
            )?;
        }
        ChildControl::Descend
    };

    let sdf_eq = format!(
        "min(f_slab(f_extrude(f_rbox_2D, p_z; hz=0.75)), f_glyph_mono(A_g=0.60*s, s={:.2}))",
        style.font_size
    );
    let depth_eq = format!("z = z_parent + {z_mult:.1}*dz_0");
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        lbox,
        ElementEquations {
            boundary: "B_code(u,v) = ExtrudedRoundedRect pill + fixed-advance monospace run",
            sdf: &sdf_eq,
            depth: &depth_eq,
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_var(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.slant_rad = MATH_VAR_SLANT_RAD;
            let _ = ctx.emit_text_run(
                node.id,
                trimmed,
                Vec3::new(lbox.x, baseline_y, lbox.front_z() + 0.5 * DELTA_Z_UNIT + TEXT_Z_BIAS),
                fs,
                style.color,
            )?;
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!("f_glyph(p; s={:.2}, w=400, psi=0.24)", style.font_size);
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Var),
        lbox,
        ElementEquations {
            boundary: "B_var(u,v) = math-italic glyph run (psi=0.24 rad)",
            sdf: &sdf_eq,
            depth: "z = z_parent + 0.5*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_kbd(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let z_base = lbox.front_z() + 1.5 * DELTA_Z_UNIT;

    let key_spring = ctx.emit_spring_state(
        node.id,
        VuxElementKind::Html(HtmlTag::Kbd),
        node.interactive_flags(),
        SPRING_KEYCAP_TAP,
        SpringState::default(),
        1.5 * DELTA_Z_UNIT,
    )?;
    let dz_press = key_spring.spring_current.pos.z;

    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);
    let pad_x = 0.35 * style.font_size;
    let key_h = (style.font_size * 1.40).max(lbox.height).max(8.0);
    let hy_base = 0.5 * key_h;

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let fs = ctx.font_style_from_computed(&style);
            let (_, mono_w) = emit_monospace_text_run(
                ctx,
                node.id,
                trimmed,
                Vec3::new(lbox.x + pad_x, baseline_y, z_base + dz_press + 2.5 + TEXT_Z_BIAS),
                fs,
                style.color,
            )?;
            let key_w = (mono_w + 2.0 * pad_x).max(lbox.width).max(style.font_size * 1.2);
            let hx_base = 0.5 * key_w;
            let cx = lbox.x + hx_base;
            let cy = baseline_y + 0.30 * style.font_size;
            emit_kbd_keycap_slabs(ctx, node.id, Vec3::new(cx, cy, z_base + dz_press), hx_base, hy_base, style.transform)?;
        }
        ChildControl::SkipChildren
    } else {
        if lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
            let cx = lbox.x + 0.5 * lbox.width;
            let cy = lbox.y + 0.5 * lbox.height;
            emit_kbd_keycap_slabs(
                ctx,
                node.id,
                Vec3::new(cx, cy, z_base + dz_press),
                0.5 * lbox.width,
                0.5 * lbox.height,
                style.transform,
            )?;
        }
        ChildControl::Descend
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Kbd),
        lbox,
        ElementEquations {
            boundary: "B_kbd(u,v) = dual-slab ExtrudedRoundedRect 3D keycap + monospace legend",
            sdf: "min(f_slab(p; b_top, r_k, h_t, r_b), f_slab(p - d_base; b_base, r_k, h_b, r_b))",
            depth: "z = z_parent + 1.5*dz_0 + dz_press(t)",
            kinematics: "u'' + 2*(0.78)*(32.0)*u' + (32.0)^2*u = 0",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

/// Emits the dual-slab beveled 3D keycap (`ExtrudedRoundedRect` base plinth + inset top face).
fn emit_kbd_keycap_slabs(
    ctx: &mut CompileCtx<'_>,
    node_id: NodeId,
    base_center: Vec3,
    hx_base: f64,
    hy_base: f64,
    transform: Transform3D,
) -> Result<(), VuxError> {
    let r_base = 4.0_f64.min(hx_base.min(hy_base));
    let hz_base = 1.25;
    let base_mat = CompileCtx::solid_material(COL_SURFACE_KBD_BASE, COL_BORDER_SUBTLE, 1.0, 0.5_f64.min(r_base));
    emit_slab(
        ctx,
        node_id,
        SlabGeomParams {
            center: base_center,
            half_xy: [hx_base, hy_base],
            corner_radius: r_base,
            half_depth_z: hz_base,
            bevel_radius: 0.5_f64.min(hz_base).min(r_base),
            transform,
        },
        base_mat,
    )?;

    let hx_top = (hx_base * 0.88).max(1.0);
    let hy_top = (hy_base * 0.84).max(1.0);
    let r_top = 3.0_f64.min(hx_top.min(hy_top));
    let hz_top = 0.85;
    let top_mat = CompileCtx::solid_material(COL_SURFACE_KBD_TOP, COL_BORDER_ACCENT, 0.75, 0.4_f64.min(r_top));
    emit_slab(
        ctx,
        node_id,
        SlabGeomParams {
            center: Vec3::new(base_center.x, base_center.y + 0.5, base_center.z + hz_base + hz_top * 0.5),
            half_xy: [hx_top, hy_top],
            corner_radius: r_top,
            half_depth_z: hz_top,
            bevel_radius: 0.4_f64.min(hz_top).min(r_top),
            transform,
        },
        top_mat,
    )?;
    Ok(())
}

fn compile_script_shift(
    node: &DomNode,
    ctx: &mut CompileCtx<'_>,
    tag: HtmlTag,
    y_shift_em: f64,
) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let (line_baseline_y, parent_size) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);
    let script_size = (SCRIPT_SCALE_FACTOR * parent_size).max(1.0);
    let shifted_y = line_baseline_y + y_shift_em * parent_size;
    check_and_emit_nyquist(ctx, node.id, script_size);

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut fs = ctx.font_style_from_computed(&style);
            fs.size_em = script_size;
            let origin = Vec3::new(lbox.x, shifted_y, lbox.front_z() + 0.5 * DELTA_Z_UNIT + TEXT_Z_BIAS);
            let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, style.color)?;
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!(
        "f_glyph(p - (0, {y_shift_em:+.2}*s, 0); s=0.72*s0={script_size:.2}, w={})",
        style.font_weight
    );
    let mut shifted_box = lbox;
    shifted_box.y = shifted_y - 0.2 * script_size;
    shifted_box.height = script_size * 1.1;

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(tag),
        shifted_box,
        ElementEquations {
            boundary: if tag == HtmlTag::Sub {
                "B_sub(u,v) = 0.72x glyph shifted -0.22*s (+Y UP)"
            } else {
                "B_sup(u,v) = 0.72x glyph shifted +0.38*s (+Y UP)"
            },
            sdf: &sdf_eq,
            depth: "z = z_parent + 0.5*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, shifted_box, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_mark(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);

    let z_slab = lbox.front_z() + 0.3 * DELTA_Z_UNIT;
    let z_text = lbox.front_z() + 0.8 * DELTA_Z_UNIT + TEXT_Z_BIAS;
    let bg_col = if style.background.a > 0.01 {
        style.background
    } else {
        COL_MARK_BG
    };
    let txt_col = if style.background.a > 0.01 {
        style.color
    } else {
        COL_MARK_TEXT
    };

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let fs = ctx.font_style_from_computed(&style);
            let adv = if trimmed.is_empty() {
                lbox.width
            } else {
                measure_text_advance_f64(trimmed, &fs, &mut ctx.diagnostics)?.max(style.font_size * 0.5)
            };
            let pad_x = 0.15 * style.font_size;
            let ribbon_w = (adv + 2.0 * pad_x).max(2.0);
            let ribbon_h = (style.font_size * 1.25).max(4.0);
            let hy = 0.5 * ribbon_h;
            let cr = (0.12 * style.font_size).min(hy);
            let hz = 0.45;
            let mat = CompileCtx::solid_material(bg_col, COL_TRANSPARENT, 0.0, 0.2_f64.min(cr));
            emit_slab(
                ctx,
                node.id,
                SlabGeomParams {
                    center: Vec3::new(
                        lbox.x + 0.5 * ribbon_w,
                        baseline_y + 0.30 * style.font_size,
                        z_slab,
                    ),
                    half_xy: [0.5 * ribbon_w, hy],
                    corner_radius: cr,
                    half_depth_z: hz,
                    bevel_radius: 0.2_f64.min(hz).min(cr),
                    transform: style.transform,
                },
                mat,
            )?;
            if !trimmed.is_empty() {
                let _ = ctx.emit_text_run(
                    node.id,
                    trimmed,
                    Vec3::new(lbox.x + pad_x, baseline_y, z_text),
                    fs,
                    txt_col,
                )?;
            }
        }
        ChildControl::SkipChildren
    } else {
        if lbox.visible && !ctx.viewport.is_degenerate_zero() && lbox.width > 0.0 && lbox.height > 0.0 {
            let hy = 0.5 * lbox.height;
            let cr = (0.12 * style.font_size).min(hy);
            let mat = CompileCtx::solid_material(bg_col, COL_TRANSPARENT, 0.0, 0.2_f64.min(cr));
            emit_slab(
                ctx,
                node.id,
                SlabGeomParams {
                    center: Vec3::new(lbox.x + 0.5 * lbox.width, lbox.y + 0.5 * lbox.height, z_slab),
                    half_xy: [0.5 * lbox.width, hy],
                    corner_radius: cr,
                    half_depth_z: 0.45,
                    bevel_radius: 0.2_f64.min(cr),
                    transform: style.transform,
                },
                mat,
            )?;
        }
        ChildControl::Descend
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Mark),
        lbox,
        ElementEquations {
            boundary: "B_mark(u,v) = ExtrudedRoundedRect highlighter ribbon + WCAG-AAA text",
            sdf: "min(f_slab(p; b_xy, min(0.12*s, b_y), hz=0.45), f_glyph(p))",
            depth: "z_slab = z_parent + 0.3*dz_0; z_text = z_parent + 0.8*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

// ============================================================================
// UAX #9 BiDi Elements (`<bdi>`, `<bdo>`)
// ============================================================================

fn compile_bdi(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);

    let dir_attr = node.attr("dir").map(str::trim);
    let (iso_open, resolved_dir) = match dir_attr {
        Some(d) if d.eq_ignore_ascii_case("rtl") => ('\u{2067}', TextDirection::Rtl), // RLI
        Some(d) if d.eq_ignore_ascii_case("ltr") => ('\u{2066}', TextDirection::Ltr), // LRI
        _ => ('\u{2068}', TextDirection::Auto),                                        // FSI
    };

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let mut isolated = String::with_capacity(trimmed.len() + 6);
            isolated.push(iso_open);
            isolated.push_str(trimmed);
            isolated.push('\u{2069}'); // PDI
            let mut fs = ctx.font_style_from_computed(&style);
            fs.direction = resolved_dir;
            let _ = ctx.emit_text_run(
                node.id,
                &isolated,
                Vec3::new(lbox.x, baseline_y, lbox.front_z() + 0.5 * DELTA_Z_UNIT + TEXT_Z_BIAS),
                fs,
                style.color,
            )?;
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Bdi),
        lbox,
        ElementEquations {
            boundary: "B_bdi(u,v) = UAX #9 isolated BiDi glyph run (FSI/LRI/RLI..PDI, cap=125)",
            sdf: "f_glyph(p; bidi_isolate=UAX9)",
            depth: "z = z_parent + 0.5*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    rec.attributes
        .insert(String::from("vux-bidi-mode"), String::from("isolate"));
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

fn compile_bdo(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, style.font_size);

    let dir_attr = node.attr("dir").map(str::trim);
    let (ov_open, resolved_dir, mode_label) = match dir_attr {
        Some(d) if d.eq_ignore_ascii_case("rtl") => (Some('\u{202E}'), TextDirection::Rtl, "override-rtl"), // RLO
        Some(d) if d.eq_ignore_ascii_case("ltr") => (Some('\u{202D}'), TextDirection::Ltr, "override-ltr"), // LRO
        _ => (None, style.direction, "override-inherit"),
    };

    let mut text_payload = String::new();
    let control = if all_children_are_text(node, ctx.dom) {
        let raw = collect_direct_text(node, ctx.dom);
        let trimmed = raw.trim();
        text_payload = String::from(trimmed);
        if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let shaped_input = if let Some(ctrl) = ov_open {
                let mut s = String::with_capacity(trimmed.len() + 6);
                s.push(ctrl);
                s.push_str(trimmed);
                s.push('\u{202C}'); // PDF
                s
            } else {
                String::from(trimmed)
            };
            let mut fs = ctx.font_style_from_computed(&style);
            fs.direction = resolved_dir;
            let _ = ctx.emit_text_run(
                node.id,
                &shaped_input,
                Vec3::new(lbox.x, baseline_y, lbox.front_z() + 0.5 * DELTA_Z_UNIT + TEXT_Z_BIAS),
                fs,
                style.color,
            )?;
        }
        ChildControl::SkipChildren
    } else {
        ChildControl::Descend
    };

    let sdf_eq = format!("f_glyph(p; bidi={mode_label})");
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Bdo),
        lbox,
        ElementEquations {
            boundary: "B_bdo(u,v) = UAX #9 explicit directional override (RLO/LRO..PDF)",
            sdf: &sdf_eq,
            depth: "z = z_parent + 0.5*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = text_payload;
    rec.attributes
        .insert(String::from("vux-bidi-mode"), String::from(mode_label));
    attach_contenteditable_if_active(node, ctx, lbox, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(control)
}

// ============================================================================
// Line Breaks (`<br>`, `<wbr>`) & `+Y UP` Inline Flow Compiler
// ============================================================================

fn compile_standalone_br(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id);
    let dy_line = (style.font_size * style.line_height).max(8.0);
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let boundary_eq = format!("x_pen <- x_0; y_pen <- y_pen - {dy_line:.2} (+Y UP)");
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Br),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: "empty (G_EQ = 0)",
            depth: "z = z_parent",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, 0),
    );
    rec.text_content = String::from("\n");
    rec.attributes
        .insert(String::from("vux-dy-line"), format!("{dy_line:.4}"));
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}

fn compile_standalone_wbr(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id);
    let dy_line = (style.font_size * style.line_height).max(8.0);
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;

    let boundary_eq = format!("if x_pen + w_next > W_max => y_pen <- y_pen - {dy_line:.2} (+Y UP)");
    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Wbr),
        lbox,
        ElementEquations {
            boundary: &boundary_eq,
            sdf: "empty (G_EQ = 0)",
            depth: "z = z_parent",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, 0),
    );
    rec.attributes
        .insert(String::from("vux-wrap-opportunity"), String::from("true"));
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}

/// Compiles inline children of a container holding `<br>` or `<wbr>` using a strict
/// right-handed **`+Y UP`** line-progression pen (`<br>` steps `y_pen -= dy_line`,
/// `<wbr>` wraps downward iff the subsequent inline token overflows `max_w`).
fn compile_inline_flow_with_breaks(
    container: &DomNode,
    ctx: &mut CompileCtx<'_>,
    lbox: LayoutBox3D,
    style: &ComputedStyle3D,
    z_bias: f64,
) -> Result<(), VuxError> {
    let x0 = lbox.content_rect[0];
    let max_w = lbox.content_rect[2].max(lbox.width);
    let top_y = lbox.content_rect[1] + lbox.content_rect[3];
    let dy_line = (style.font_size * style.line_height).max(8.0);
    let z_text = lbox.front_z() + z_bias + TEXT_Z_BIAS;

    let mut x_pen = x0;
    let mut y_pen = top_y - dy_line + 0.2 * style.font_size;

    let child_ids: Vec<NodeId> = container.children.clone();
    for (idx, &cid) in child_ids.iter().enumerate() {
        let Some(child) = ctx.dom.get(cid) else {
            continue;
        };
        let cstyle = ctx.style(cid).clone();
        let clbox = ctx.layout_box(cid);

        match &child.kind {
            DomNodeKind::Text(raw_text) => {
                let trimmed = raw_text.trim();
                if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
                    let mut fs = ctx.font_style_from_computed(&cstyle);
                    if style.slant_rad != 0.0 && fs.slant_rad == 0.0 {
                        fs.slant_rad = style.slant_rad;
                    }
                    if style.font_weight > fs.weight {
                        fs.weight = style.font_weight;
                    }
                    let _ = ctx.emit_text_run(
                        cid,
                        trimmed,
                        Vec3::new(x_pen, y_pen, z_text),
                        fs,
                        cstyle.color,
                    )?;
                    let adv = measure_text_advance_f64(trimmed, &fs, &mut ctx.diagnostics)?;
                    x_pen += adv;
                }
            }
            DomNodeKind::Element { tag: HtmlTag::Br, .. } => {
                let (nx, ny) = step_line_break_y_up(x0, y_pen, dy_line);
                x_pen = nx;
                y_pen = ny;
                let mut br_box = clbox;
                br_box.x = x_pen;
                br_box.y = y_pen;
                let prim_start = ctx.primitives.len() as u32;
                let run_start = ctx.glyph_runs.len() as u32;
                let boundary_eq = format!("x_pen <- {x0:.2}; y_pen <- {y_pen:.2} (dy=-{dy_line:.2}, +Y UP)");
                let mut rec = SemanticElementRecord::from_dom_node(
                    child,
                    VuxElementKind::Html(HtmlTag::Br),
                    br_box,
                    ElementEquations {
                        boundary: &boundary_eq,
                        sdf: "empty (G_EQ = 0)",
                        depth: "z = z_parent",
                        kinematics: "static (u(t) = 0)",
                    },
                    (prim_start, 0),
                    (run_start, 0),
                );
                rec.text_content = String::from("\n");
                rec.attributes
                    .insert(String::from("vux-dy-line"), format!("{dy_line:.4}"));
                ctx.emit_semantic_record(rec);
            }
            DomNodeKind::Element { tag: HtmlTag::Wbr, .. } => {
                let next_w = estimate_next_inline_width(&child_ids[idx + 1..], ctx)?;
                let mut wrapped = false;
                if max_w > 0.0 && x_pen > x0 && (x_pen - x0) + next_w > max_w {
                    let (nx, ny) = step_line_break_y_up(x0, y_pen, dy_line);
                    x_pen = nx;
                    y_pen = ny;
                    wrapped = true;
                }
                let mut wbr_box = clbox;
                wbr_box.x = x_pen;
                wbr_box.y = y_pen;
                let prim_start = ctx.primitives.len() as u32;
                let run_start = ctx.glyph_runs.len() as u32;
                let mut rec = SemanticElementRecord::from_dom_node(
                    child,
                    VuxElementKind::Html(HtmlTag::Wbr),
                    wbr_box,
                    ElementEquations {
                        boundary: "optional wrap opportunity (+Y UP)",
                        sdf: "empty (G_EQ = 0)",
                        depth: "z = z_parent",
                        kinematics: "static (u(t) = 0)",
                    },
                    (prim_start, 0),
                    (run_start, 0),
                );
                rec.attributes.insert(
                    String::from("vux-wbr-wrapped"),
                    String::from(if wrapped { "true" } else { "false" }),
                );
                ctx.emit_semantic_record(rec);
            }
            DomNodeKind::Element { tag, .. } => {
                // Emit inline phrasing child anchored directly at the live `(x_pen, y_pen)` cursor
                let raw = ctx.dom.collect_text_content(cid);
                let trimmed = raw.trim();
                let prim_start = ctx.primitives.len() as u32;
                let run_start = ctx.glyph_runs.len() as u32;
                let mut fs = ctx.font_style_from_computed(&cstyle);
                let mut y_emit = y_pen;
                let mut text_color = cstyle.color;
                let mut shaped_str = String::from(trimmed);
                let mut is_mono = false;

                match *tag {
                    HtmlTag::Sub => {
                        fs.size_em = (SCRIPT_SCALE_FACTOR * style.font_size).max(1.0);
                        y_emit = y_pen + SUB_Y_SHIFT_EM * style.font_size;
                    }
                    HtmlTag::Sup => {
                        fs.size_em = (SCRIPT_SCALE_FACTOR * style.font_size).max(1.0);
                        y_emit = y_pen + SUP_Y_SHIFT_EM * style.font_size;
                    }
                    HtmlTag::Strong | HtmlTag::B => fs.weight = cstyle.font_weight.max(700),
                    HtmlTag::Em | HtmlTag::I | HtmlTag::Cite | HtmlTag::Dfn => {
                        fs.slant_rad = ITALIC_SLANT_RAD;
                    }
                    HtmlTag::Var => fs.slant_rad = MATH_VAR_SLANT_RAD,
                    HtmlTag::Small => fs.size_em = (SMALL_SCALE_FACTOR * style.font_size).max(1.0),
                    HtmlTag::Code | HtmlTag::Samp | HtmlTag::Kbd => is_mono = true,
                    HtmlTag::Mark => text_color = COL_MARK_TEXT,
                    HtmlTag::A if child.has_attr("href") => {
                        ctx.register_focusable(cid);
                        text_color = COL_LINK_ACCENT;
                    }
                    HtmlTag::Q => {
                        shaped_str = format!("\"{trimmed}\"");
                    }
                    HtmlTag::Bdi => {
                        let iso_open = match child.attr("dir").map(str::trim) {
                            Some(d) if d.eq_ignore_ascii_case("rtl") => {
                                fs.direction = TextDirection::Rtl;
                                '\u{2067}'
                            }
                            Some(d) if d.eq_ignore_ascii_case("ltr") => {
                                fs.direction = TextDirection::Ltr;
                                '\u{2066}'
                            }
                            _ => {
                                fs.direction = TextDirection::Auto;
                                '\u{2068}'
                            }
                        };
                        shaped_str = format!("{iso_open}{trimmed}\u{2069}");
                    }
                    HtmlTag::Bdo => {
                        match child.attr("dir").map(str::trim) {
                            Some(d) if d.eq_ignore_ascii_case("rtl") => {
                                fs.direction = TextDirection::Rtl;
                                shaped_str = format!("\u{202E}{trimmed}\u{202C}");
                            }
                            Some(d) if d.eq_ignore_ascii_case("ltr") => {
                                fs.direction = TextDirection::Ltr;
                                shaped_str = format!("\u{202D}{trimmed}\u{202C}");
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }

                let mut adv = 0.0f64;
                if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
                    if is_mono {
                        let (_, mono_w) = emit_monospace_text_run(
                            ctx,
                            cid,
                            &shaped_str,
                            Vec3::new(x_pen, y_emit, z_text),
                            fs,
                            text_color,
                        )?;
                        adv = mono_w;
                    } else {
                        let _ = ctx.emit_text_run(
                            cid,
                            &shaped_str,
                            Vec3::new(x_pen, y_emit, z_text),
                            fs,
                            text_color,
                        )?;
                        adv = measure_text_advance_f64(&shaped_str, &fs, &mut ctx.diagnostics)?;
                    }
                    // Emit inline decoration primitives anchored to `(x_pen, y_emit)`
                    match *tag {
                        HtmlTag::A if child.has_attr("href") => {
                            let y_u = y_emit - 0.14 * fs.size_em;
                            emit_capsule_bar(
                                ctx,
                                cid,
                                Vec3::new(x_pen, y_u, z_text),
                                Vec3::new(x_pen + adv, y_u, z_text),
                                (0.055 * fs.size_em).max(0.75),
                                COL_LINK_ACCENT,
                            )?;
                        }
                        HtmlTag::U | HtmlTag::Ins => {
                            let y_u = y_emit - 0.14 * fs.size_em;
                            let col = if *tag == HtmlTag::Ins { COL_INS_LINE } else { cstyle.color };
                            emit_capsule_bar(
                                ctx,
                                cid,
                                Vec3::new(x_pen, y_u, z_text),
                                Vec3::new(x_pen + adv, y_u, z_text),
                                (0.055 * fs.size_em).max(0.75),
                                col,
                            )?;
                        }
                        HtmlTag::S | HtmlTag::Del => {
                            let y_m = y_emit + 0.30 * fs.size_em;
                            let col = if *tag == HtmlTag::Del { COL_DEL_LINE } else { cstyle.color };
                            emit_capsule_bar(
                                ctx,
                                cid,
                                Vec3::new(x_pen, y_m, z_text + 0.05),
                                Vec3::new(x_pen + adv, y_m, z_text + 0.05),
                                (0.055 * fs.size_em).max(0.75),
                                col,
                            )?;
                        }
                        HtmlTag::Dfn | HtmlTag::Abbr => {
                            let y_dot = y_emit - 0.16 * fs.size_em;
                            emit_dotted_underline_spheres(
                                ctx,
                                cid,
                                Vec3::new(x_pen, y_dot, z_text),
                                adv,
                                fs.size_em,
                                COL_BORDER_ACCENT,
                            )?;
                        }
                        HtmlTag::Mark => {
                            let slab_h = (fs.size_em * 1.25).max(4.0);
                            let mat = CompileCtx::solid_material(COL_MARK_BG, COL_TRANSPARENT, 0.0, 0.2);
                            emit_slab(
                                ctx,
                                cid,
                                SlabGeomParams {
                                    center: Vec3::new(x_pen + 0.5 * adv, y_emit + 0.30 * fs.size_em, z_text - 0.08),
                                    half_xy: [0.5 * adv.max(2.0), 0.5 * slab_h],
                                    corner_radius: (0.12 * fs.size_em).min(0.5 * slab_h),
                                    half_depth_z: 0.45,
                                    bevel_radius: 0.2,
                                    transform: cstyle.transform,
                                },
                                mat,
                            )?;
                        }
                        HtmlTag::Kbd => {
                            emit_kbd_keycap_slabs(
                                ctx,
                                cid,
                                Vec3::new(x_pen + 0.5 * adv, y_emit + 0.30 * fs.size_em, z_text - 0.2),
                                (0.5 * adv + 3.0).max(4.0),
                                (0.7 * fs.size_em).max(4.0),
                                cstyle.transform,
                            )?;
                        }
                        HtmlTag::Code | HtmlTag::Samp => {
                            let fill = if *tag == HtmlTag::Code { COL_SURFACE_CODE } else { COL_SURFACE_SAMP };
                            let slab_h = (fs.size_em * 1.25).max(4.0);
                            let mat = CompileCtx::solid_material(fill, COL_BORDER_SUBTLE, 0.75, 0.3);
                            emit_slab(
                                ctx,
                                cid,
                                SlabGeomParams {
                                    center: Vec3::new(x_pen + 0.5 * adv, y_emit + 0.30 * fs.size_em, z_text - 0.08),
                                    half_xy: [(0.5 * adv + 2.0).max(2.0), 0.5 * slab_h],
                                    corner_radius: (0.15 * fs.size_em).min(0.5 * slab_h),
                                    half_depth_z: 0.75,
                                    bevel_radius: 0.3,
                                    transform: cstyle.transform,
                                },
                                mat,
                            )?;
                        }
                        _ => {}
                    }
                }
                let mut inline_box = clbox;
                inline_box.x = x_pen;
                inline_box.y = y_emit;
                inline_box.width = adv.max(clbox.width);
                let mut rec = SemanticElementRecord::from_dom_node(
                    child,
                    VuxElementKind::Html(*tag),
                    inline_box,
                    ElementEquations {
                        boundary: "B_inline_flow(u,v) = inline run at live +Y UP pen",
                        sdf: "f_glyph(p; s, w, psi)",
                        depth: "z = z_parent + dz_0",
                        kinematics: "static (u(t) = 0)",
                    },
                    (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
                    (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
                );
                rec.text_content = String::from(trimmed);
                ctx.emit_semantic_record(rec);
                x_pen += adv;
            }
            _ => {}
        }
    }
    Ok(())
}

fn estimate_next_inline_width(rest: &[NodeId], ctx: &mut CompileCtx<'_>) -> Result<f64, VuxError> {
    for &cid in rest {
        let Some(node) = ctx.dom.get(cid) else {
            continue;
        };
        match &node.kind {
            DomNodeKind::Text(t) => {
                let trimmed = t.trim();
                if !trimmed.is_empty() {
                    let st = ctx.style(cid).clone();
                    let fs = ctx.font_style_from_computed(&st);
                    return measure_text_advance_f64(trimmed, &fs, &mut ctx.diagnostics);
                }
            }
            DomNodeKind::Element {
                tag: HtmlTag::Br | HtmlTag::Wbr,
                ..
            } => return Ok(0.0),
            DomNodeKind::Element { .. } => {
                let t = ctx.dom.collect_text_content(cid);
                let trimmed = t.trim();
                if !trimmed.is_empty() {
                    let st = ctx.style(cid).clone();
                    let fs = ctx.font_style_from_computed(&st);
                    return measure_text_advance_f64(trimmed, &fs, &mut ctx.diagnostics);
                }
            }
            _ => {}
        }
    }
    Ok(0.0)
}

// ============================================================================
// Interlinear Ruby Typography (`<ruby>`, `<rt>`, `<rp>`)
// ============================================================================

#[inline]
fn is_degraded_linear_ruby_tty(ctx: &CompileCtx<'_>) -> bool {
    ctx.display_class == DisplayClass::Class0BrailleTty && ctx.viewport.height <= 2
}

struct RubySegment {
    base_nodes: Vec<NodeId>,
    rt_nodes: Vec<NodeId>,
    rp_nodes: Vec<NodeId>,
}

fn compile_ruby(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let base_size = style.font_size.max(1.0);
    let rt_size = (RT_SCALE_FACTOR * base_size).max(1.0);
    let clearance = RT_CLEARANCE_EM * base_size;

    let (baseline_y, _) = resolve_inline_baseline_y(node, ctx, lbox, base_size);
    let z_base = lbox.front_z() + 0.6 * DELTA_Z_UNIT + TEXT_Z_BIAS;
    let z_rt = lbox.front_z() + 0.9 * DELTA_Z_UNIT + TEXT_Z_BIAS;
    let linear_fallback = is_degraded_linear_ruby_tty(ctx);

    // Partition <ruby> children into ordered (base, rt, rp) interlinear pairs
    let mut segments: Vec<RubySegment> = Vec::new();
    let mut cur = RubySegment {
        base_nodes: Vec::new(),
        rt_nodes: Vec::new(),
        rp_nodes: Vec::new(),
    };
    let mut seen_rt = false;

    for &cid in &node.children {
        let Some(child) = ctx.dom.get(cid) else {
            continue;
        };
        match child.html_tag() {
            Some(HtmlTag::Rt) => {
                seen_rt = true;
                cur.rt_nodes.push(cid);
            }
            Some(HtmlTag::Rp) => {
                cur.rp_nodes.push(cid);
            }
            _ => {
                // Ignore inter-tag whitespace-only text nodes between </rt> and next base
                if let DomNodeKind::Text(t) = &child.kind
                    && t.trim().is_empty()
                {
                    continue;
                }
                if seen_rt {
                    segments.push(cur);
                    cur = RubySegment {
                        base_nodes: Vec::new(),
                        rt_nodes: Vec::new(),
                        rp_nodes: Vec::new(),
                    };
                    seen_rt = false;
                }
                cur.base_nodes.push(cid);
            }
        }
    }
    if !cur.base_nodes.is_empty() || !cur.rt_nodes.is_empty() || !cur.rp_nodes.is_empty() {
        segments.push(cur);
    }

    let mut cursor_x = lbox.x;
    let mut overall_min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut overall_max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);

    let mut base_fs = ctx.font_style_from_computed(&style);
    base_fs.size_em = base_size;

    for seg in segments {
        // 1. Collect & emit base run(s)
        let mut base_text = String::new();
        for &bid in &seg.base_nodes {
            if let Some(bnode) = ctx.dom.get(bid) {
                match &bnode.kind {
                    DomNodeKind::Text(t) => base_text.push_str(t.trim()),
                    DomNodeKind::Element { .. } => {
                        base_text.push_str(ctx.dom.collect_text_content(bid).trim());
                    }
                    _ => {}
                }
            }
        }

        let mut base_aabb = Aabb3D {
            min: Vec3::new(cursor_x, baseline_y - 0.20 * base_size, z_base),
            max: Vec3::new(cursor_x + base_size, baseline_y + 0.80 * base_size, z_base),
        };

        if !base_text.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
            let base_dom_id = seg.base_nodes.first().copied().unwrap_or(node.id);
            let base_run_start = ctx.glyph_runs.len() as u32;
            if let Some(base_span) = ctx.emit_text_run(
                base_dom_id,
                &base_text,
                Vec3::new(cursor_x, baseline_y, z_base),
                base_fs,
                style.color,
            )? && let Some(exact) = compute_glyph_run_aabb_2d(&ctx.positioned_glyphs, &base_span)
            {
                base_aabb = exact;
            }
            // Emit semantic record for any wrapped base element (e.g. `<span>漢</span>`)
            for &bid in &seg.base_nodes {
                if let Some(bnode) = ctx.dom.get(bid)
                    && let Some(btag) = bnode.html_tag()
                {
                    let b_box = LayoutBox3D {
                        x: base_aabb.min.x,
                        y: base_aabb.min.y,
                        z: base_aabb.min.z,
                        width: (base_aabb.max.x - base_aabb.min.x).max(0.0),
                        height: (base_aabb.max.y - base_aabb.min.y).max(0.0),
                        depth: (base_aabb.max.z - base_aabb.min.z).max(0.0),
                        content_rect: [
                            base_aabb.min.x,
                            base_aabb.min.y,
                            (base_aabb.max.x - base_aabb.min.x).max(0.0),
                            (base_aabb.max.y - base_aabb.min.y).max(0.0),
                        ],
                        visible: lbox.visible,
                    };
                    let mut brec = SemanticElementRecord::from_dom_node(
                        bnode,
                        VuxElementKind::Html(btag),
                        b_box,
                        ElementEquations {
                            boundary: "B_ruby_base(u,v) = ruby base phrasing element",
                            sdf: "f_glyph_base(p; s)",
                            depth: "z = z_parent + 0.6*dz_0",
                            kinematics: "static (u(t) = 0)",
                        },
                        (ctx.primitives.len() as u32, 0),
                        (base_run_start, (ctx.glyph_runs.len() as u32).saturating_sub(base_run_start)),
                    );
                    brec.text_content = base_text.clone();
                    ctx.emit_semantic_record(brec);
                }
            }
        }

        overall_min = overall_min.min(base_aabb.min);
        overall_max = overall_max.max(base_aabb.max);

        // 2. Emit <rt> phonetic annotations dynamically anchored at `base_aabb.max.y + 0.12 * s`
        let mut seg_max_x = base_aabb.max.x;
        let base_center_x = 0.5 * (base_aabb.min.x + base_aabb.max.x);

        for &rt_id in &seg.rt_nodes {
            let Some(rt_node) = ctx.dom.get(rt_id) else {
                continue;
            };
            let rt_style = ctx.style(rt_id).clone();
            let rt_raw = ctx.dom.collect_text_content(rt_id);
            let rt_text = rt_raw.trim();
            let rt_prim_start = ctx.primitives.len() as u32;
            let rt_run_start = ctx.glyph_runs.len() as u32;

            check_and_emit_nyquist(ctx, rt_id, rt_size);

            let mut rt_fs = ctx.font_style_from_computed(&rt_style);
            rt_fs.size_em = rt_size;

            let mut rt_aabb = Aabb3D {
                min: Vec3::new(cursor_x, base_aabb.max.y + clearance, z_rt),
                max: Vec3::new(
                    cursor_x + rt_size,
                    base_aabb.max.y + clearance + rt_size,
                    z_rt,
                ),
            };

            if !rt_text.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
                // Probe local vertical extent and width so even descending <rt> glyphs satisfy
                // `rt_aabb.min.y >= base_aabb.max.y + 0.12 * base_size > base_aabb.max.y`!
                let mut probe_glyphs = Vec::new();
                let mut probe_diag = Vec::new();
                let (p_start, p_len) =
                    vux_font::shape_text_run(rt_text, &rt_fs, &mut probe_glyphs, &mut probe_diag)?;
                let probe_span = GlyphRunSpan {
                    start: p_start,
                    len: p_len,
                    style: rt_fs,
                    transform: Transform3D::IDENTITY,
                    color: rt_style.color,
                    dom_node_id: rt_id.0,
                };
                let (local_min_y, rt_w) = match compute_glyph_run_aabb_2d(&probe_glyphs, &probe_span)
                {
                    Some(pa) => (pa.min.y, (pa.max.x - pa.min.x).max(0.0)),
                    None => (0.0, measure_text_advance_f64(rt_text, &rt_fs, &mut ctx.diagnostics)?),
                };

                let rt_origin_y = base_aabb.max.y + clearance + (-local_min_y).max(0.0);
                let rt_origin_x = (base_center_x - 0.5 * rt_w).max(cursor_x);

                if let Some(rt_span) = ctx.emit_text_run(
                    rt_id,
                    rt_text,
                    Vec3::new(rt_origin_x, rt_origin_y, z_rt),
                    rt_fs,
                    rt_style.color,
                )? && let Some(exact_rt) =
                    compute_glyph_run_aabb_2d(&ctx.positioned_glyphs, &rt_span)
                {
                    rt_aabb = exact_rt;
                }
            }

            if rt_aabb.max.x > seg_max_x {
                seg_max_x = rt_aabb.max.x;
            }
            overall_min = overall_min.min(rt_aabb.min);
            overall_max = overall_max.max(rt_aabb.max);

            let rt_box = LayoutBox3D {
                x: rt_aabb.min.x,
                y: rt_aabb.min.y,
                z: rt_aabb.min.z,
                width: (rt_aabb.max.x - rt_aabb.min.x).max(0.0),
                height: (rt_aabb.max.y - rt_aabb.min.y).max(0.0),
                depth: (rt_aabb.max.z - rt_aabb.min.z).max(0.0),
                content_rect: [
                    rt_aabb.min.x,
                    rt_aabb.min.y,
                    (rt_aabb.max.x - rt_aabb.min.x).max(0.0),
                    (rt_aabb.max.y - rt_aabb.min.y).max(0.0),
                ],
                visible: lbox.visible,
            };
            let rt_boundary_eq = format!(
                "y_rt_base = base_aabb.max_y({:.3}) + 0.12*s({:.3}) => rt_min_y={:.3}",
                base_aabb.max.y, clearance, rt_aabb.min.y
            );
            let rt_sdf_eq = format!("f_glyph(p; s=0.50*s0={rt_size:.2}, dynamic_ruby_clearance)");
            let mut rt_rec = SemanticElementRecord::from_dom_node(
                rt_node,
                VuxElementKind::Html(HtmlTag::Rt),
                rt_box,
                ElementEquations {
                    boundary: &rt_boundary_eq,
                    sdf: &rt_sdf_eq,
                    depth: "z = z_parent + 0.9*dz_0",
                    kinematics: "static (u(t) = 0)",
                },
                (rt_prim_start, (ctx.primitives.len() as u32).saturating_sub(rt_prim_start)),
                (rt_run_start, (ctx.glyph_runs.len() as u32).saturating_sub(rt_run_start)),
            );
            rt_rec.text_content = String::from(rt_text);
            rt_rec
                .attributes
                .insert(String::from("vux-base-max-y"), format!("{:.4}", base_aabb.max.y));
            rt_rec
                .attributes
                .insert(String::from("vux-rt-min-y"), format!("{:.4}", rt_aabb.min.y));
            ctx.emit_semantic_record(rt_rec);
        }

        // 3. Process <rp> fallback parentheses: suppressed when spatial Ruby active!
        for &rp_id in &seg.rp_nodes {
            let Some(rp_node) = ctx.dom.get(rp_id) else {
                continue;
            };
            let rp_prim_start = ctx.primitives.len() as u32;
            let rp_run_start = ctx.glyph_runs.len() as u32;
            let rp_raw = ctx.dom.collect_text_content(rp_id);
            let rp_text = rp_raw.trim();

            if linear_fallback && !rp_text.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
                let _ = ctx.emit_text_run(
                    rp_id,
                    rp_text,
                    Vec3::new(seg_max_x, baseline_y, z_base),
                    base_fs,
                    style.color,
                )?;
            }

            let mut rp_rec = SemanticElementRecord::from_dom_node(
                rp_node,
                VuxElementKind::Html(HtmlTag::Rp),
                ctx.layout_box(rp_id),
                ElementEquations {
                    boundary: "B_rp = suppressed (G_EQ = 0 when spatial ruby active)",
                    sdf: "empty (G_EQ = 0)",
                    depth: "z = z_parent",
                    kinematics: "static (u(t) = 0)",
                },
                (rp_prim_start, (ctx.primitives.len() as u32).saturating_sub(rp_prim_start)),
                (rp_run_start, (ctx.glyph_runs.len() as u32).saturating_sub(rp_run_start)),
            );
            rp_rec.text_content = String::from(rp_text);
            rp_rec.attributes.insert(
                String::from("vux-rp-suppressed"),
                String::from(if linear_fallback { "false" } else { "true" }),
            );
            ctx.emit_semantic_record(rp_rec);
        }

        cursor_x = seg_max_x + 0.08 * base_size;
    }

    let composite_box = if overall_min.x.is_finite() && overall_max.x.is_finite() {
        LayoutBox3D {
            x: overall_min.x,
            y: overall_min.y,
            z: overall_min.z,
            width: (overall_max.x - overall_min.x).max(0.0),
            height: (overall_max.y - overall_min.y).max(0.0),
            depth: (overall_max.z - overall_min.z).max(0.0),
            content_rect: [
                overall_min.x,
                overall_min.y,
                (overall_max.x - overall_min.x).max(0.0),
                (overall_max.y - overall_min.y).max(0.0),
            ],
            visible: lbox.visible,
        }
    } else {
        lbox
    };

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Ruby),
        composite_box,
        ElementEquations {
            boundary: "B_ruby(u,v) = interlinear base + rt at base_aabb.max_y + 0.12*s (+Y UP)",
            sdf: "min(f_glyph_base(p; s), f_glyph_rt(p; 0.50*s))",
            depth: "z_base = z_parent + 0.6*dz_0; z_rt = z_parent + 0.9*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, (ctx.primitives.len() as u32).saturating_sub(prim_start)),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    attach_contenteditable_if_active(node, ctx, composite_box, &style, &mut rec)?;
    rec.primitive_range.1 = (ctx.primitives.len() as u32).saturating_sub(prim_start);
    rec.glyph_run_range.1 = (ctx.glyph_runs.len() as u32).saturating_sub(run_start);
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}

fn compile_standalone_rt(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let parent_size = node
        .parent
        .map(|pid| ctx.style(pid).font_size)
        .unwrap_or(16.0)
        .max(1.0);
    let rt_size = (RT_SCALE_FACTOR * parent_size).max(1.0);
    check_and_emit_nyquist(ctx, node.id, rt_size);

    let raw = ctx.dom.collect_text_content(node.id);
    let trimmed = raw.trim();
    if !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
        let mut fs = ctx.font_style_from_computed(&style);
        fs.size_em = rt_size;
        let origin = Vec3::new(
            lbox.x,
            lbox.y + 0.80 * parent_size + RT_CLEARANCE_EM * parent_size,
            lbox.front_z() + 0.9 * DELTA_Z_UNIT + TEXT_Z_BIAS,
        );
        let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, style.color)?;
    }

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Rt),
        lbox,
        ElementEquations {
            boundary: "y_rt_base = base_aabb.max_y + 0.12*s (+Y UP)",
            sdf: "f_glyph(p; s=0.50*s0)",
            depth: "z = z_parent + 0.9*dz_0",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = String::from(trimmed);
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}

fn compile_standalone_rp(node: &DomNode, ctx: &mut CompileCtx<'_>) -> Result<ChildControl, VuxError> {
    let lbox = ctx.layout_box(node.id);
    let style = ctx.style(node.id).clone();
    let prim_start = ctx.primitives.len() as u32;
    let run_start = ctx.glyph_runs.len() as u32;
    let raw = ctx.dom.collect_text_content(node.id);
    let trimmed = raw.trim();
    let linear_fallback = is_degraded_linear_ruby_tty(ctx);

    if linear_fallback && !trimmed.is_empty() && lbox.visible && !ctx.viewport.is_degenerate_zero() {
        let fs = ctx.font_style_from_computed(&style);
        let _ = ctx.emit_text_run(
            node.id,
            trimmed,
            Vec3::new(lbox.x, lbox.y + 0.2 * style.font_size, lbox.front_z() + TEXT_Z_BIAS),
            fs,
            style.color,
        )?;
    }

    let mut rec = SemanticElementRecord::from_dom_node(
        node,
        VuxElementKind::Html(HtmlTag::Rp),
        lbox,
        ElementEquations {
            boundary: "B_rp = suppressed when spatial ruby active",
            sdf: "empty (G_EQ = 0)",
            depth: "z = z_parent",
            kinematics: "static (u(t) = 0)",
        },
        (prim_start, 0),
        (run_start, (ctx.glyph_runs.len() as u32).saturating_sub(run_start)),
    );
    rec.text_content = String::from(trimmed);
    rec.attributes.insert(
        String::from("vux-rp-suppressed"),
        String::from(if linear_fallback { "false" } else { "true" }),
    );
    ctx.emit_semantic_record(rec);
    Ok(ChildControl::SkipChildren)
}
