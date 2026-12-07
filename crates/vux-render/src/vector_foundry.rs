//! Closed-Outline Manifold Analytical Vector Font Foundry (`DIR-05`, `ADR-06`, `ADR-11`).
//!
//! Replaces centerline stick-line expansion with true typographic closed-contour silhouettes:
//! - Exact CCW outer contours + CW inner counter holes (`A, B, D, O, P, Q, R, 0, 4, 6, 8, 9, %`).
//! - Strictly flat horizontal terminals at baseline (`y = 0`) and cap-height (`y = 1`).
//! - Barr superellipse bowls (`exp = 0.62..1.05`) and optical thick/thin modulation across 4 styles:
//!   0. `01 NEO GEOMETRIC` — Clean modern web sans (Inter / Geist-inspired).
//!   1. `02 EUROSTILE CYBER` — Squarish superellipse sci-fi display (`exp = 0.62`, wide `1.14x`).
//!   2. `03 DIDONE SERIF` — High-contrast editorial serif with flat bracketed feet (`bh/sw = 0.44`).
//!   3. `04 TECHNICAL MONO` — Crisp monospace engineering grotesque (`1.0x`, uniform strokes).
//! - Deterministic Eberly rightmost-first hole bridging + ear-clipping (`triangulate_closed_contours_2d`),
//!   using strictly `vux_math::det_f64` transcendentals (`x86_64 == wasm32-unknown-unknown`).
//! - O(1) ASCII glyph mesh cache per frame (`GlyphMeshCache`) for sub-millisecond UI & 3D text!
//! - Graceful fallback to `vux-font` Mode 2 closed Bézier contours + Mode 1 strokes for all
//!   non-ASCII Unicode glyphs (Hebrew, CJK, MathML `∞∑∏λ`, arrows).

use alloc::vec;
use alloc::vec::Vec;

use vux_font::{
    StrokeSegmentF64, build_mode2_contours, for_each_stroke_f64, lookup_glyph_mode1,
};
use vux_math::{PI, Vec2, Vec3, abs_f64, pow_f64, sin_cos_f64, sqrt_f64};

use crate::tessellator::{
    LAYER_GLYPH, Scene3DTessellator, TessRenderMode, TriBuffer, triangulate_closed_contours_2d,
};

/// Total number of stylized vector font masters.
pub const VECTOR_FONT_COUNT: u32 = 4;

/// Parameterized typographic master style.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VectorFontMaster {
    pub id: u32,
    pub name: &'static str,
    pub short_name: &'static str,
    /// Vertical stem thickness in normalized cap-height units (`0..1`).
    pub stem_w: f64,
    /// Horizontal crossbar thickness in normalized cap-height units (`0..1`).
    pub bar_h: f64,
    /// Horizontal width scale multiplier.
    pub x_scale: f64,
    /// Italic slant shear (`x' = x + y * shear`).
    pub shear: f64,
    /// Barr superellipse exponent (`1.0` = ellipse, `0.62` = Eurostile squircle).
    pub super_exp: f64,
    /// Horizontal bracketed serif foot overhang (`0.0` for sans-serif).
    pub serif: f64,
    /// Inter-character tracking in cap-height units.
    pub tracking: f64,
    /// Curve flattening subdivisions per quarter-arc.
    pub curve_segs: usize,
}

impl VectorFontMaster {
    /// Returns the deterministic typographic master for style index `0..4`.
    #[inline]
    pub const fn from_id(id: u32) -> Self {
        match id % VECTOR_FONT_COUNT {
            0 => Self {
                id: 0,
                name: "01 NEO GEOMETRIC",
                short_name: "NEO GEOMETRIC",
                stem_w: 0.145,
                bar_h: 0.130,
                x_scale: 1.00,
                shear: 0.00,
                super_exp: 1.00,
                serif: 0.00,
                tracking: 0.135,
                curve_segs: 5,
            },
            1 => Self {
                id: 1,
                name: "02 EUROSTILE CYBER",
                short_name: "EUROSTILE",
                stem_w: 0.175,
                bar_h: 0.140,
                x_scale: 1.12,
                shear: 0.04,
                super_exp: 0.62,
                serif: 0.00,
                tracking: 0.145,
                curve_segs: 5,
            },
            2 => Self {
                id: 2,
                name: "03 DIDONE SERIF",
                short_name: "DIDONE SERIF",
                stem_w: 0.175,
                bar_h: 0.078,
                x_scale: 0.96,
                shear: 0.05,
                super_exp: 1.04,
                serif: 0.082,
                tracking: 0.145,
                curve_segs: 6,
            },
            _ => Self {
                id: 3,
                name: "04 TECHNICAL MONO",
                short_name: "TECH MONO",
                stem_w: 0.132,
                bar_h: 0.122,
                x_scale: 0.96,
                shear: 0.00,
                super_exp: 0.78,
                serif: 0.00,
                tracking: 0.150,
                curve_segs: 4,
            },
        }
    }
}

/// One pre-triangulated triangle in normalized unit cap-height glyph space (`y in [0, 1]`, Y-up).
#[derive(Debug, Clone, Copy)]
pub struct UnitGlyphTri {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub p2: [f32; 2],
    pub e0: f32,
    pub e1: f32,
    pub e2: f32,
}

/// Pre-triangulated closed-outline unit glyph mesh (`y in [0, 1]`).
#[derive(Debug, Clone)]
pub struct CachedGlyphMesh {
    pub advance: f64,
    pub tris: Vec<UnitGlyphTri>,
}

/// Per-frame O(1) lookup cache for ASCII closed-outline glyphs (`0x20..=0x7E`, 95 slots).
pub struct GlyphMeshCache {
    master: VectorFontMaster,
    ascii: Vec<Option<CachedGlyphMesh>>,
}

impl GlyphMeshCache {
    /// Creates an empty cache for the selected `VectorFontMaster`.
    pub fn new(font_style: u32) -> Self {
        Self {
            master: VectorFontMaster::from_id(font_style),
            ascii: vec![None; 96],
        }
    }

    #[inline]
    pub fn master(&self) -> VectorFontMaster {
        self.master
    }

    /// Retrieves (or builds once) the triangulated closed-outline unit mesh for `ch`.
    /// Preserves visual case distinction between uppercase (`A..=Z`) and lowercase (`a..=z`)
    /// using authentic x-height (`0.72`), ascender (`0.94`), and descender (`-0.20`) metrics.
    pub fn get_ascii(&mut self, ch: char) -> &CachedGlyphMesh {
        let code = ch as u32;
        let idx = if (32..=126).contains(&code) {
            (code - 32) as usize
        } else {
            0
        };
        if self.ascii[idx].is_none() {
            let up = ch.to_ascii_uppercase();
            let mut mesh = build_closed_glyph_mesh(up, self.master);
            if ch.is_ascii_lowercase() {
                let (sx, sy, dy) = match ch {
                    'b' | 'd' | 'f' | 'h' | 'k' | 'l' | 't' => (0.88f32, 0.94f32, 0.0f32),
                    'g' | 'j' | 'p' | 'q' | 'y' => (0.88f32, 0.72f32, -0.20f32),
                    _ => (0.88f32, 0.72f32, 0.0f32),
                };
                for t in &mut mesh.tris {
                    t.p0 = [t.p0[0] * sx, t.p0[1] * sy + dy];
                    t.p1 = [t.p1[0] * sx, t.p1[1] * sy + dy];
                    t.p2 = [t.p2[0] * sx, t.p2[1] * sy + dy];
                }
                mesh.advance *= sx as f64;
            }
            self.ascii[idx] = Some(mesh);
        }
        self.ascii[idx].as_ref().expect("just populated")
    }

    /// Measures exact rendered width of `text` at cap-height `size`.
    pub fn measure_text(&mut self, text: &str, size: f64) -> f64 {
        let mut x = 0.0;
        let x_scale = self.master.x_scale;
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            if ch == ' ' {
                x += size * 0.34 * x_scale;
            } else if ch.is_ascii() {
                let adv = self.get_ascii(ch).advance;
                x += size * adv;
            } else {
                let (_, meta, _) = lookup_glyph_mode1(ch as u32);
                x += size * (meta.advance_em().max(0.42) / VUX_CAP_EM + self.master.tracking) * x_scale;
            }
        }
        x
    }

    /// Emits 2D screen-space closed-outline vector text (`y_top` is top of cap-height, Y-down).
    pub fn emit_text_2d(
        &mut self,
        out: &mut TriBuffer,
        text: &str,
        x: f64,
        y_top: f64,
        size: f64,
        color: [f32; 4],
    ) -> f64 {
        let mut cx = x;
        let nrm = [0.0f32, 0.0, 1.0];
        let x_scale = self.master.x_scale;
        let sz = size as f32;
        let y_base = (y_top + size) as f32;

        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            if ch == ' ' {
                cx += size * 0.34 * x_scale;
                continue;
            }
            if ch.is_ascii() {
                let mesh = self.get_ascii(ch);
                let cx32 = cx as f32;
                for t in &mesh.tris {
                    let p0 = [cx32 + t.p0[0] * sz, y_base - t.p0[1] * sz, 0.0];
                    let p1 = [cx32 + t.p1[0] * sz, y_base - t.p1[1] * sz, 0.0];
                    let p2 = [cx32 + t.p2[0] * sz, y_base - t.p2[1] * sz, 0.0];
                    // Note: flipping Y in screen space flips winding; swap p1/p2 for CCW screen tris.
                    out.push_tri(
                        p0, p2, p1, nrm, nrm, nrm, color, t.e2, t.e1, t.e0, true, LAYER_GLYPH,
                    );
                }
                cx += size * mesh.advance;
            } else {
                cx += emit_unicode_vux_font_2d(out, ch, cx, y_top, size, color, self.master);
            }
        }
        cx - x
    }

    /// Emits 3D world-space closed-outline vector text (Y-up plane at `z`, monotonic `z_layer`).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_text_3d(
        &mut self,
        col: &mut Scene3DTessellator,
        text: &str,
        x: f64,
        y_base: f64,
        z: f64,
        size: f64,
        color: [f32; 4],
        z_layer: f64,
        mode: TessRenderMode,
        eye: Vec3,
    ) -> f64 {
        let mut cx = x;
        let x_scale = self.master.x_scale;
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            if ch == ' ' {
                cx += size * 0.34 * x_scale;
                continue;
            }
            if ch.is_ascii() {
                let mesh = self.get_ascii(ch);
                for t in &mesh.tris {
                    let p0 = Vec3::new(cx + (t.p0[0] as f64) * size, y_base + (t.p0[1] as f64) * size, z);
                    let p1 = Vec3::new(cx + (t.p1[0] as f64) * size, y_base + (t.p1[1] as f64) * size, z);
                    let p2 = Vec3::new(cx + (t.p2[0] as f64) * size, y_base + (t.p2[1] as f64) * size, z);
                    col.add_tri_layered(
                        p0, p1, p2, Vec3::Z, Vec3::Z, Vec3::Z, color, t.e0, t.e1, t.e2, true,
                        LAYER_GLYPH, false, mode, eye, z_layer,
                    );
                }
                cx += size * mesh.advance;
            } else {
                cx += emit_unicode_vux_font_3d(
                    col, ch, cx, y_base, z, size, color, z_layer, self.master, mode, eye,
                );
            }
        }
        cx - x
    }

    /// Direct O(N) zero-sort 2D Flatten emitter for world-space Live HTML text (`z = 0`).
    pub fn emit_text_flat_world(
        &mut self,
        out: &mut TriBuffer,
        text: &str,
        x: f64,
        y_base: f64,
        size: f64,
        color: [f32; 4],
    ) -> f64 {
        let mut cx = x;
        let nrm = [0.0f32, 0.0, 1.0];
        let x_scale = self.master.x_scale;
        let sz = size as f32;
        let yb = y_base as f32;
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            if ch == ' ' {
                cx += size * 0.34 * x_scale;
                continue;
            }
            if ch.is_ascii() {
                let mesh = self.get_ascii(ch);
                let cx32 = cx as f32;
                for t in &mesh.tris {
                    let p0 = [cx32 + t.p0[0] * sz, yb + t.p0[1] * sz, 0.0];
                    let p1 = [cx32 + t.p1[0] * sz, yb + t.p1[1] * sz, 0.0];
                    let p2 = [cx32 + t.p2[0] * sz, yb + t.p2[1] * sz, 0.0];
                    out.push_tri(
                        p0, p1, p2, nrm, nrm, nrm, color, t.e0, t.e1, t.e2, true, LAYER_GLYPH,
                    );
                }
                cx += size * mesh.advance;
            } else {
                cx += emit_unicode_vux_font_flat_world(out, ch, cx, y_base, size, color, self.master);
            }
        }
        cx - x
    }

    /// Emits a single glyph by Unicode codepoint in 3D world space (used for `vux-html` `PositionedGlyph`).
    #[allow(clippy::too_many_arguments)]
    pub fn emit_codepoint_3d(
        &mut self,
        col: &mut Scene3DTessellator,
        ch: char,
        x: f64,
        y_base: f64,
        z: f64,
        size: f64,
        color: [f32; 4],
        z_layer: f64,
        mode: TessRenderMode,
        eye: Vec3,
    ) {
        if ch == ' ' || ch.is_control() {
            return;
        }
        if ch.is_ascii() {
            let mesh = self.get_ascii(ch);
            for t in &mesh.tris {
                let p0 = Vec3::new(x + (t.p0[0] as f64) * size, y_base + (t.p0[1] as f64) * size, z);
                let p1 = Vec3::new(x + (t.p1[0] as f64) * size, y_base + (t.p1[1] as f64) * size, z);
                let p2 = Vec3::new(x + (t.p2[0] as f64) * size, y_base + (t.p2[1] as f64) * size, z);
                col.add_tri_layered(
                    p0, p1, p2, Vec3::Z, Vec3::Z, Vec3::Z, color, t.e0, t.e1, t.e2, true,
                    LAYER_GLYPH, false, mode, eye, z_layer,
                );
            }
        } else {
            let _ = emit_unicode_vux_font_3d(
                col, ch, x, y_base, z, size, color, z_layer, self.master, mode, eye,
            );
        }
    }

    /// Emits a single glyph by Unicode codepoint directly into 2D Flatten world `TriBuffer`.
    pub fn emit_codepoint_flat_world(
        &mut self,
        out: &mut TriBuffer,
        ch: char,
        x: f64,
        y_base: f64,
        size: f64,
        color: [f32; 4],
    ) {
        if ch == ' ' || ch.is_control() {
            return;
        }
        if ch.is_ascii() {
            let mesh = self.get_ascii(ch);
            let nrm = [0.0f32, 0.0, 1.0];
            let cx32 = x as f32;
            let yb = y_base as f32;
            let sz = size as f32;
            for t in &mesh.tris {
                let p0 = [cx32 + t.p0[0] * sz, yb + t.p0[1] * sz, 0.0];
                let p1 = [cx32 + t.p1[0] * sz, yb + t.p1[1] * sz, 0.0];
                let p2 = [cx32 + t.p2[0] * sz, yb + t.p2[1] * sz, 0.0];
                out.push_tri(
                    p0, p1, p2, nrm, nrm, nrm, color, t.e0, t.e1, t.e2, true, LAYER_GLYPH,
                );
            }
        } else {
            let _ = emit_unicode_vux_font_flat_world(out, ch, x, y_base, size, color, self.master);
        }
    }
}

// ============================================================================
// Closed-Contour Geometry Primitives & Winding Normalization
// ============================================================================

#[inline]
fn signed_area(pts: &[Vec2]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        s += a.x * b.y - b.x * a.y;
    }
    0.5 * s
}

fn clean_ring(raw: &[Vec2], want_ccw: bool) -> Vec<Vec2> {
    let mut out = Vec::with_capacity(raw.len());
    for &p in raw {
        let dup = out
            .last()
            .map(|last: &Vec2| (p - *last).length_sq() < 1.0e-10)
            .unwrap_or(false);
        if !dup {
            out.push(p);
        }
    }
    while out.len() > 2 && (out[0] - out[out.len() - 1]).length_sq() < 1.0e-10 {
        out.pop();
    }
    let area = signed_area(&out);
    if (want_ccw && area < 0.0) || (!want_ccw && area > 0.0) {
        out.reverse();
    }
    out
}

#[inline]
fn signed_pow(v: f64, e: f64) -> f64 {
    let a = abs_f64(v);
    if a < 1.0e-12 {
        0.0
    } else {
        let p = pow_f64(a, e);
        if v < 0.0 { -p } else { p }
    }
}

/// Samples a Barr superellipse arc (`a0..=a1`, omitting duplicate endpoint if full 2π circle).
#[allow(clippy::too_many_arguments)]
fn super_arc(
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    a0: f64,
    a1: f64,
    segs: usize,
    exp: f64,
) -> Vec<Vec2> {
    let s = segs.max(3);
    let full = abs_f64(abs_f64(a1 - a0) - 2.0 * PI) < 1.0e-4;
    let end = if full { s } else { s + 1 };
    let mut pts = Vec::with_capacity(end);
    for i in 0..end {
        let a = a0 + (a1 - a0) * (i as f64 / s as f64);
        let (sa, ca) = sin_cos_f64(a);
        pts.push(Vec2::new(
            cx + rx * signed_pow(ca, exp),
            cy + ry * signed_pow(sa, exp),
        ));
    }
    pts
}

fn cubic_arc(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, segs: usize) -> Vec<Vec2> {
    let s = segs.max(2);
    let mut pts = Vec::with_capacity(s + 1);
    for i in 0..=s {
        let t = i as f64 / s as f64;
        let mt = 1.0 - t;
        let c0 = mt * mt * mt;
        let c1 = 3.0 * mt * mt * t;
        let c2 = 3.0 * mt * t * t;
        let c3 = t * t * t;
        pts.push(Vec2::new(
            c0 * p0.x + c1 * p1.x + c2 * p2.x + c3 * p3.x,
            c0 * p0.y + c1 * p1.y + c2 * p2.y + c3 * p3.y,
        ));
    }
    pts
}

fn quad_arc(p0: Vec2, p1: Vec2, p2: Vec2, segs: usize) -> Vec<Vec2> {
    let s = segs.max(2);
    let mut pts = Vec::with_capacity(s + 1);
    for i in 0..=s {
        let t = i as f64 / s as f64;
        let mt = 1.0 - t;
        pts.push(Vec2::new(
            mt * mt * p0.x + 2.0 * mt * t * p1.x + t * t * p2.x,
            mt * mt * p0.y + 2.0 * mt * t * p1.y + t * t * p2.y,
        ));
    }
    pts
}

/// Converts a smooth open centerline spine (e.g. `S, 2, 3, 5, (, ), &`) into a single continuous
/// closed CCW outline polygon with anisotropic elliptical normal offset `(half_x, half_y)`.
pub fn build_closed_band_outline(spine: &[Vec2], half_x: f64, half_y: f64) -> Vec<Vec2> {
    let mut clean = Vec::with_capacity(spine.len());
    for &p in spine {
        if clean
            .last()
            .map(|l: &Vec2| (p - *l).length_sq() > 1.0e-10)
            .unwrap_or(true)
        {
            clean.push(p);
        }
    }
    let n = clean.len();
    if n < 2 {
        return Vec::new();
    }
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for i in 0..n {
        let prev = clean[i.saturating_sub(1)];
        let next = clean[(i + 1).min(n - 1)];
        let dx = next.x - prev.x;
        let dy = next.y - prev.y;
        let len = sqrt_f64(dx * dx + dy * dy).max(1.0e-9);
        let nx = -dy / len;
        let ny = dx / len;
        left.push(Vec2::new(clean[i].x + nx * half_x, clean[i].y + ny * half_y));
        right.push(Vec2::new(clean[i].x - nx * half_x, clean[i].y - ny * half_y));
    }
    right.reverse();
    left.extend_from_slice(&right);
    clean_ring(&left, true)
}

#[inline]
fn rect_ring(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Vec2> {
    vec![
        Vec2::new(x0, y0),
        Vec2::new(x1, y0),
        Vec2::new(x1, y1),
        Vec2::new(x0, y1),
    ]
}

/// Diagonal bar with strictly flat horizontal terminals at `y0` and `y1`.
#[inline]
fn flat_diag_bar(x0: f64, y0: f64, x1: f64, y1: f64, w_horiz: f64) -> Vec<Vec2> {
    vec![
        Vec2::new(x0, y0),
        Vec2::new(x0 + w_horiz, y0),
        Vec2::new(x1 + w_horiz, y1),
        Vec2::new(x1, y1),
    ]
}

struct GlyphShape {
    outer: Vec<Vec2>,
    holes: Vec<Vec<Vec2>>,
}

/// Builds raw closed-outline contours (`(advance_w, shapes)`) for an ASCII glyph in `master`.
fn build_glyph_shapes(ch: char, master: VectorFontMaster) -> (f64, Vec<GlyphShape>) {
    let sw = master.stem_w;
    let bh = master.bar_h;
    let exp = master.super_exp;
    let sf = master.serif;
    let s = master.curve_segs;

    let mut shapes: Vec<GlyphShape> = Vec::with_capacity(4);
    let mut add = |outer: Vec<Vec2>, holes: Vec<Vec<Vec2>>| {
        let o = clean_ring(&outer, true);
        if o.len() >= 3 {
            let hs = holes
                .into_iter()
                .map(|h| clean_ring(&h, false))
                .filter(|h| h.len() >= 3)
                .collect();
            shapes.push(GlyphShape { outer: o, holes: hs });
        }
    };
    let add_rect = |shapes: &mut Vec<GlyphShape>, x0: f64, y0: f64, x1: f64, y1: f64| {
        let o = clean_ring(&rect_ring(x0, y0, x1, y1), true);
        if o.len() >= 3 {
            shapes.push(GlyphShape {
                outer: o,
                holes: Vec::new(),
            });
        }
    };
    let add_serifs = |shapes: &mut Vec<GlyphShape>, feet: &[(f64, f64)]| {
        if sf <= 0.001 {
            return;
        }
        let sh = (bh * 0.72).max(0.052);
        for &(cx, y_end) in feet {
            let y0 = if y_end <= 0.5 { 0.0 } else { 1.0 - sh };
            let y1 = if y_end <= 0.5 { sh } else { 1.0 };
            add_rect(shapes, cx - sw * 0.5 - sf, y0, cx + sw * 0.5 + sf, y1);
        }
    };

    let w: f64;
    match ch {
        'A' => {
            w = 0.72;
            let lw = sw * 1.06;
            let bar_y = 0.27;
            let outer = vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(lw, 0.0),
                Vec2::new(lw + (bar_y / 1.0) * (w * 0.5 - lw), bar_y),
                Vec2::new(w - lw - (bar_y / 1.0) * (w * 0.5 - lw), bar_y),
                Vec2::new(w - lw, 0.0),
                Vec2::new(w, 0.0),
                Vec2::new(w * 0.5 + sw * 0.56, 1.0),
                Vec2::new(w * 0.5 - sw * 0.56, 1.0),
            ];
            let yb = bar_y + bh;
            let xl = lw + yb * (w * 0.5 - lw);
            let xr = w - xl;
            let hole = vec![
                Vec2::new(xl, yb),
                Vec2::new(xr, yb),
                Vec2::new(w * 0.5, 1.0 - bh * 1.18),
            ];
            add(outer, vec![hole]);
            add_serifs(&mut shapes, &[(lw * 0.5, 0.0), (w - lw * 0.5, 0.0)]);
        }
        'B' => {
            w = 0.68;
            let mid_y = 0.52;
            let rx_top = 0.27;
            let ry_top = (1.0 - mid_y) * 0.5;
            let cy_top = 1.0 - ry_top;
            let cx_top = w - rx_top - 0.04;

            let rx_bot = 0.30;
            let ry_bot = mid_y * 0.5;
            let cy_bot = ry_bot;
            let cx_bot = w - rx_bot;

            // Keep bottom bowl strictly <= mid_y and top bowl strictly >= mid_y (0 waist self-intersections!).
            let mut outer = vec![Vec2::new(0.0, 0.0), Vec2::new(cx_bot, 0.0)];
            outer.extend(super_arc(cx_bot, cy_bot, rx_bot, ry_bot, -PI * 0.5, PI * 0.38, s, exp));
            outer.push(Vec2::new(cx_top + rx_top * 0.45, mid_y));
            outer.extend(super_arc(cx_top, cy_top, rx_top, ry_top, -PI * 0.38, PI * 0.5, s, exp));
            outer.push(Vec2::new(0.0, 1.0));

            let h_top_y0 = mid_y + bh * 0.45;
            let h_top_y1 = 1.0 - bh;
            let h_top_ry = ((h_top_y1 - h_top_y0) * 0.5).max(0.05);
            let h_top_cy = 0.5 * (h_top_y0 + h_top_y1);
            let mut h_top = vec![Vec2::new(sw, h_top_y0)];
            h_top.extend(super_arc(
                cx_top,
                h_top_cy,
                (rx_top - sw).max(0.05),
                h_top_ry,
                -PI * 0.5,
                PI * 0.5,
                s,
                exp,
            ));
            h_top.push(Vec2::new(sw, h_top_y1));

            let h_bot_y0 = bh;
            let h_bot_y1 = mid_y - bh * 0.45;
            let h_bot_ry = ((h_bot_y1 - h_bot_y0) * 0.5).max(0.05);
            let h_bot_cy = 0.5 * (h_bot_y0 + h_bot_y1);
            let mut h_bot = vec![Vec2::new(sw, h_bot_y0)];
            h_bot.extend(super_arc(
                cx_bot,
                h_bot_cy,
                (rx_bot - sw).max(0.05),
                h_bot_ry,
                -PI * 0.5,
                PI * 0.5,
                s,
                exp,
            ));
            h_bot.push(Vec2::new(sw, h_bot_y1));

            add(outer, vec![h_top, h_bot]);
            add_serifs(&mut shapes, &[(sw * 0.5, 0.0), (sw * 0.5, 1.0)]);
        }
        'C' => {
            w = 0.68;
            let cx = 0.36;
            let cy = 0.50;
            let rx = 0.36;
            let ry = 0.50;
            let a_top = 0.62;
            let a_bot = -0.62;
            let mut outer = super_arc(cx, cy, rx, ry, a_top, 2.0 * PI + a_bot, s * 2, exp);
            let mut inner = super_arc(
                cx,
                cy,
                rx - sw,
                ry - bh,
                2.0 * PI + a_bot,
                a_top,
                s * 2,
                exp,
            );
            outer.append(&mut inner);
            add(outer, Vec::new());
        }
        'D' => {
            w = 0.70;
            let rx = 0.42;
            let ry = 0.50;
            let cx = w - rx;
            let cy = 0.50;
            let mut outer = vec![Vec2::new(0.0, 0.0), Vec2::new(cx, 0.0)];
            outer.extend(super_arc(cx, cy, rx, ry, -PI * 0.5, PI * 0.5, s * 2, exp));
            outer.push(Vec2::new(0.0, 1.0));

            let mut hole = vec![Vec2::new(sw, bh), Vec2::new(cx, bh)];
            hole.extend(super_arc(cx, cy, rx - sw, ry - bh, -PI * 0.5, PI * 0.5, s * 2, exp));
            hole.push(Vec2::new(sw, 1.0 - bh));
            add(outer, vec![hole]);
            add_serifs(&mut shapes, &[(sw * 0.5, 0.0), (sw * 0.5, 1.0)]);
        }
        'E' => {
            w = 0.62;
            let mid_y = 0.50;
            add(
                vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(w, 0.0),
                    Vec2::new(w, bh),
                    Vec2::new(sw, bh),
                    Vec2::new(sw, mid_y - bh * 0.48),
                    Vec2::new(w * 0.84, mid_y - bh * 0.48),
                    Vec2::new(w * 0.84, mid_y + bh * 0.48),
                    Vec2::new(sw, mid_y + bh * 0.48),
                    Vec2::new(sw, 1.0 - bh),
                    Vec2::new(w, 1.0 - bh),
                    Vec2::new(w, 1.0),
                    Vec2::new(0.0, 1.0),
                ],
                Vec::new(),
            );
            add_serifs(&mut shapes, &[(sw * 0.5, 0.0), (sw * 0.5, 1.0)]);
        }
        'F' => {
            w = 0.60;
            let mid_y = 0.52;
            add(
                vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(sw, 0.0),
                    Vec2::new(sw, mid_y - bh * 0.48),
                    Vec2::new(w * 0.84, mid_y - bh * 0.48),
                    Vec2::new(w * 0.84, mid_y + bh * 0.48),
                    Vec2::new(sw, mid_y + bh * 0.48),
                    Vec2::new(sw, 1.0 - bh),
                    Vec2::new(w, 1.0 - bh),
                    Vec2::new(w, 1.0),
                    Vec2::new(0.0, 1.0),
                ],
                Vec::new(),
            );
            add_serifs(&mut shapes, &[(sw * 0.5, 0.0), (sw * 0.5, 1.0)]);
        }
        'G' => {
            w = 0.72;
            let cx = 0.36;
            let cy = 0.50;
            let rx = 0.36;
            let ry = 0.50;
            let bar_top = 0.48;
            let bar_bot = bar_top - bh;
            // Align outer & inner arc terminals strictly below bar_top / bar_bot across all 4 masters.
            let mut outer = super_arc(cx, cy, rx, ry, 0.56, 2.0 * PI - 0.16, s * 2, exp);
            outer.extend_from_slice(&[
                Vec2::new(w, bar_top),
                Vec2::new(0.36, bar_top),
                Vec2::new(0.36, bar_bot),
                Vec2::new(w - sw, bar_bot),
            ]);
            let inner_rx = rx - sw;
            let inner_ry = ry - bh;
            // Guarantee inner arc starts at y <= bar_bot - 0.01 so the horizontal crossbar never crosses it.
            let dy_frac = ((cy - (bar_bot - 0.015)) / inner_ry).clamp(0.25, 0.85);
            let a_in = vux_math::asin_f64(vux_math::pow_f64(dy_frac, exp * 0.5).clamp(0.0, 0.99));
            let mut inner = super_arc(
                cx,
                cy,
                inner_rx,
                inner_ry,
                2.0 * PI - a_in.max(0.45),
                0.56,
                s * 2,
                exp,
            );
            outer.append(&mut inner);
            add(outer, Vec::new());
        }
        'H' => {
            w = 0.70;
            let mid_y = 0.51;
            add(
                vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(sw, 0.0),
                    Vec2::new(sw, mid_y - bh * 0.5),
                    Vec2::new(w - sw, mid_y - bh * 0.5),
                    Vec2::new(w - sw, 0.0),
                    Vec2::new(w, 0.0),
                    Vec2::new(w, 1.0),
                    Vec2::new(w - sw, 1.0),
                    Vec2::new(w - sw, mid_y + bh * 0.5),
                    Vec2::new(sw, mid_y + bh * 0.5),
                    Vec2::new(sw, 1.0),
                    Vec2::new(0.0, 1.0),
                ],
                Vec::new(),
            );
            add_serifs(
                &mut shapes,
                &[
                    (sw * 0.5, 0.0),
                    (w - sw * 0.5, 0.0),
                    (sw * 0.5, 1.0),
                    (w - sw * 0.5, 1.0),
                ],
            );
        }
        'I' => {
            w = if sf > 0.0 { 0.40 } else { 0.28 };
            let cx = w * 0.5;
            add_rect(&mut shapes, cx - sw * 0.5, 0.0, cx + sw * 0.5, 1.0);
            if sf > 0.0 || master.id == 3 {
                add_rect(&mut shapes, 0.02, 0.0, w - 0.02, bh * 0.85);
                add_rect(&mut shapes, 0.02, 1.0 - bh * 0.85, w - 0.02, 1.0);
            }
        }
        'J' => {
            w = 0.56;
            let cx = 0.28;
            let rx = 0.28;
            let ry = 0.30;
            let cy = ry;
            let mut outer = vec![
                Vec2::new(w - sw, 1.0),
                Vec2::new(w, 1.0),
                Vec2::new(w, cy),
            ];
            outer.extend(super_arc(cx, cy, rx, ry, 0.0, -PI * 0.92, s * 2, exp));
            outer.extend(super_arc(
                cx,
                cy,
                rx - sw,
                (ry - bh).max(0.06),
                -PI * 0.92,
                0.0,
                s * 2,
                exp,
            ));
            add(outer, Vec::new());
            add_serifs(&mut shapes, &[(w - sw * 0.5, 1.0)]);
        }
        'K' => {
            w = 0.68;
            let diag_w = sw * 1.16;
            let j_y = 0.47;
            let k_x = sw + 0.14;
            add(
                vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(sw, 0.0),
                    Vec2::new(sw, j_y - 0.05),
                    Vec2::new(k_x - 0.03, j_y + 0.02),
                    Vec2::new(w - diag_w, 0.0),
                    Vec2::new(w, 0.0),
                    Vec2::new(k_x + diag_w * 0.45, j_y + 0.08),
                    Vec2::new(w, 1.0),
                    Vec2::new(w - diag_w, 1.0),
                    Vec2::new(sw, j_y + 0.09),
                    Vec2::new(sw, 1.0),
                    Vec2::new(0.0, 1.0),
                ],
                Vec::new(),
            );
            add_serifs(&mut shapes, &[(sw * 0.5, 0.0), (sw * 0.5, 1.0)]);
        }
        'L' => {
            w = 0.58;
            add(
                vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(w, 0.0),
                    Vec2::new(w, bh),
                    Vec2::new(sw, bh),
                    Vec2::new(sw, 1.0),
                    Vec2::new(0.0, 1.0),
                ],
                Vec::new(),
            );
            add_serifs(&mut shapes, &[(sw * 0.5, 0.0), (sw * 0.5, 1.0)]);
        }
        'M' => {
            w = 0.84;
            let lw = sw * 0.95;
            add(
                vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(lw, 0.0),
                    Vec2::new(lw, 0.74),
                    Vec2::new(w * 0.5 - lw * 0.42, 0.14),
                    Vec2::new(w * 0.5 + lw * 0.42, 0.14),
                    Vec2::new(w - lw, 0.74),
                    Vec2::new(w - lw, 0.0),
                    Vec2::new(w, 0.0),
                    Vec2::new(w, 1.0),
                    Vec2::new(w - lw * 1.15, 1.0),
                    Vec2::new(w * 0.5, 0.36),
                    Vec2::new(lw * 1.15, 1.0),
                    Vec2::new(0.0, 1.0),
                ],
                Vec::new(),
            );
            add_serifs(&mut shapes, &[(lw * 0.5, 0.0), (w - lw * 0.5, 0.0)]);
        }
        'N' => {
            w = 0.72;
            let diag_w = sw * 1.10;
            add(
                vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(sw, 0.0),
                    Vec2::new(sw, 0.76),
                    Vec2::new(w - sw, 0.0),
                    Vec2::new(w, 0.0),
                    Vec2::new(w, 1.0),
                    Vec2::new(w - sw, 1.0),
                    Vec2::new(w - sw, 0.24),
                    Vec2::new(diag_w, 1.0),
                    Vec2::new(0.0, 1.0),
                ],
                Vec::new(),
            );
            add_serifs(&mut shapes, &[(sw * 0.5, 0.0), (w - sw * 0.5, 1.0)]);
        }
        'O' => {
            w = 0.74;
            let cx = w * 0.5;
            let cy = 0.50;
            let rx = w * 0.5;
            let ry = 0.50;
            add(
                super_arc(cx, cy, rx, ry, 0.0, 2.0 * PI, s * 2, exp),
                vec![super_arc(cx, cy, rx - sw, ry - bh, 0.0, 2.0 * PI, s * 2, exp)],
            );
        }
        'P' => {
            w = 0.66;
            let mid_y = 0.44;
            let rx = 0.32;
            let ry = (1.0 - mid_y) * 0.5;
            let cy = 1.0 - ry;
            let cx = w - rx;
            let mut outer = vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(sw, 0.0),
                Vec2::new(sw, mid_y),
                Vec2::new(cx, mid_y),
            ];
            outer.extend(super_arc(cx, cy, rx, ry, -PI * 0.5, PI * 0.5, s * 2, exp));
            outer.push(Vec2::new(0.0, 1.0));

            let mut hole = vec![Vec2::new(sw, mid_y + bh), Vec2::new(cx, mid_y + bh)];
            hole.extend(super_arc(
                cx,
                cy,
                (rx - sw).max(0.05),
                (ry - bh).max(0.05),
                -PI * 0.5,
                PI * 0.5,
                s * 2,
                exp,
            ));
            hole.push(Vec2::new(sw, 1.0 - bh));
            add(outer, vec![hole]);
            add_serifs(&mut shapes, &[(sw * 0.5, 0.0), (sw * 0.5, 1.0)]);
        }
        'Q' => {
            w = 0.74;
            let cx = w * 0.5;
            let cy = 0.50;
            let rx = w * 0.5;
            let ry = 0.50;
            add(
                super_arc(cx, cy, rx, ry, 0.0, 2.0 * PI, s * 2, exp),
                vec![super_arc(cx, cy, rx - sw, ry - bh, 0.0, 2.0 * PI, s * 2, exp)],
            );
            add(flat_diag_bar(0.42, 0.24, 0.62, -0.06, sw * 0.90), Vec::new());
        }
        'R' => {
            w = 0.68;
            let mid_y = 0.46;
            let rx = 0.32;
            let ry = (1.0 - mid_y) * 0.5;
            let cy = 1.0 - ry;
            let cx = w - rx - 0.02;
            let leg_w = sw * 1.12;
            // Connect outer leg right edge directly to the super_arc start point (zero crossing!).
            let mut outer = vec![
                Vec2::new(0.0, 0.0),
                Vec2::new(sw, 0.0),
                Vec2::new(sw, mid_y),
                Vec2::new(cx - 0.02, mid_y),
                Vec2::new(w - leg_w, 0.0),
                Vec2::new(w, 0.0),
            ];
            outer.extend(super_arc(cx, cy, rx, ry, -PI * 0.34, PI * 0.5, s * 2, exp));
            outer.push(Vec2::new(0.0, 1.0));

            let mut hole = vec![Vec2::new(sw, mid_y + bh), Vec2::new(cx, mid_y + bh)];
            hole.extend(super_arc(
                cx,
                cy,
                (rx - sw).max(0.05),
                (ry - bh).max(0.05),
                -PI * 0.5,
                PI * 0.5,
                s * 2,
                exp,
            ));
            hole.push(Vec2::new(sw, 1.0 - bh));
            add(outer, vec![hole]);
            add_serifs(&mut shapes, &[(sw * 0.5, 0.0), (sw * 0.5, 1.0)]);
        }
        'S' => {
            w = 0.66;
            let mut spine = cubic_arc(
                Vec2::new(0.62, 0.80),
                Vec2::new(0.58, 0.96),
                Vec2::new(0.42, 0.94),
                Vec2::new(0.34, 0.935),
                s,
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.34, 0.935),
                    Vec2::new(0.10, 0.935),
                    Vec2::new(0.08, 0.78),
                    Vec2::new(0.10, 0.68),
                    s,
                )[1..],
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.10, 0.68),
                    Vec2::new(0.12, 0.56),
                    Vec2::new(0.34, 0.54),
                    Vec2::new(0.42, 0.51),
                    s,
                )[1..],
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.42, 0.51),
                    Vec2::new(0.62, 0.46),
                    Vec2::new(0.62, 0.32),
                    Vec2::new(0.60, 0.22),
                    s,
                )[1..],
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.60, 0.22),
                    Vec2::new(0.58, 0.06),
                    Vec2::new(0.36, 0.065),
                    Vec2::new(0.32, 0.065),
                    s,
                )[1..],
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.32, 0.065),
                    Vec2::new(0.14, 0.065),
                    Vec2::new(0.08, 0.14),
                    Vec2::new(0.06, 0.24),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&spine, sw * 0.50, bh * 0.52), Vec::new());
        }
        'T' => {
            w = 0.68;
            let cx = w * 0.5;
            add(
                vec![
                    Vec2::new(cx - sw * 0.5, 0.0),
                    Vec2::new(cx + sw * 0.5, 0.0),
                    Vec2::new(cx + sw * 0.5, 1.0 - bh),
                    Vec2::new(w, 1.0 - bh),
                    Vec2::new(w, 1.0),
                    Vec2::new(0.0, 1.0),
                    Vec2::new(0.0, 1.0 - bh),
                    Vec2::new(cx - sw * 0.5, 1.0 - bh),
                ],
                Vec::new(),
            );
            add_serifs(&mut shapes, &[(cx, 0.0)]);
        }
        'U' => {
            w = 0.72;
            let cx = w * 0.5;
            let rx = w * 0.5;
            let ry = 0.36;
            let cy = ry;
            let mut outer = vec![Vec2::new(0.0, 1.0), Vec2::new(sw, 1.0), Vec2::new(sw, cy)];
            outer.extend(super_arc(
                cx,
                cy,
                rx - sw,
                (ry - bh).max(0.06),
                PI,
                2.0 * PI,
                s * 2,
                exp,
            ));
            outer.extend_from_slice(&[Vec2::new(w - sw, 1.0), Vec2::new(w, 1.0), Vec2::new(w, cy)]);
            outer.extend(super_arc(cx, cy, rx, ry, 2.0 * PI, PI, s * 2, exp));
            add(outer, Vec::new());
            add_serifs(&mut shapes, &[(sw * 0.5, 1.0), (w - sw * 0.5, 1.0)]);
        }
        'V' => {
            w = 0.72;
            let hw = sw * 0.56;
            let leg_w = sw * 1.06;
            add(
                vec![
                    Vec2::new(0.0, 1.0),
                    Vec2::new(leg_w, 1.0),
                    Vec2::new(w * 0.5, bh * 1.25),
                    Vec2::new(w - leg_w, 1.0),
                    Vec2::new(w, 1.0),
                    Vec2::new(w * 0.5 + hw, 0.0),
                    Vec2::new(w * 0.5 - hw, 0.0),
                ],
                Vec::new(),
            );
            add_serifs(&mut shapes, &[(leg_w * 0.5, 1.0), (w - leg_w * 0.5, 1.0)]);
        }
        'W' => {
            w = 0.92;
            let lw = sw * 0.96;
            let hw = sw * 0.48;
            let x1 = w * 0.25;
            let x2 = w * 0.50;
            let x3 = w * 0.75;
            add(
                vec![
                    Vec2::new(0.0, 1.0),
                    Vec2::new(lw, 1.0),
                    Vec2::new(x1, 0.26),
                    Vec2::new(x2 - hw, 0.80),
                    Vec2::new(x2 + hw, 0.80),
                    Vec2::new(x3, 0.26),
                    Vec2::new(w - lw, 1.0),
                    Vec2::new(w, 1.0),
                    Vec2::new(x3 + hw, 0.0),
                    Vec2::new(x3 - hw, 0.0),
                    Vec2::new(x2, 0.56),
                    Vec2::new(x1 + hw, 0.0),
                    Vec2::new(x1 - hw, 0.0),
                ],
                Vec::new(),
            );
        }
        'X' => {
            w = 0.70;
            let lw = sw * 1.12;
            let cx = w * 0.5;
            let cy = 0.50;
            let dx = lw * 0.52;
            let dy = 0.14;
            add(
                vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(lw, 0.0),
                    Vec2::new(cx, cy - dy),
                    Vec2::new(w - lw, 0.0),
                    Vec2::new(w, 0.0),
                    Vec2::new(cx + dx, cy),
                    Vec2::new(w, 1.0),
                    Vec2::new(w - lw, 1.0),
                    Vec2::new(cx, cy + dy),
                    Vec2::new(lw, 1.0),
                    Vec2::new(0.0, 1.0),
                    Vec2::new(cx - dx, cy),
                ],
                Vec::new(),
            );
        }
        'Y' => {
            w = 0.70;
            let lw = sw * 1.08;
            let cx = w * 0.5;
            let mid_y = 0.44;
            add(
                vec![
                    Vec2::new(cx - sw * 0.5, 0.0),
                    Vec2::new(cx + sw * 0.5, 0.0),
                    Vec2::new(cx + sw * 0.5, mid_y),
                    Vec2::new(w, 1.0),
                    Vec2::new(w - lw, 1.0),
                    Vec2::new(cx, mid_y + 0.14),
                    Vec2::new(lw, 1.0),
                    Vec2::new(0.0, 1.0),
                    Vec2::new(cx - sw * 0.5, mid_y),
                ],
                Vec::new(),
            );
            add_serifs(&mut shapes, &[(cx, 0.0)]);
        }
        'Z' => {
            w = 0.66;
            let diag_w = sw * 1.14;
            add(
                vec![
                    Vec2::new(0.0, 0.0),
                    Vec2::new(w, 0.0),
                    Vec2::new(w, bh),
                    Vec2::new(diag_w * 1.06, bh),
                    Vec2::new(w, 1.0 - bh),
                    Vec2::new(w, 1.0),
                    Vec2::new(0.0, 1.0),
                    Vec2::new(0.0, 1.0 - bh),
                    Vec2::new(w - diag_w * 1.06, 1.0 - bh),
                    Vec2::new(0.0, bh),
                ],
                Vec::new(),
            );
        }
        '0' => {
            w = 0.68;
            let cx = w * 0.5;
            let cy = 0.50;
            let rx = w * 0.48;
            let ry = 0.50;
            add(
                super_arc(cx, cy, rx, ry, 0.0, 2.0 * PI, s * 2, exp),
                vec![super_arc(cx, cy, rx - sw, ry - bh, 0.0, 2.0 * PI, s * 2, exp)],
            );
            add(flat_diag_bar(0.18, 0.22, 0.44, 0.78, sw * 0.52), Vec::new());
        }
        '1' => {
            w = 0.52;
            let cx = 0.30;
            add(
                vec![
                    Vec2::new(0.06, 0.0),
                    Vec2::new(0.50, 0.0),
                    Vec2::new(0.50, bh),
                    Vec2::new(cx + sw * 0.5, bh),
                    Vec2::new(cx + sw * 0.5, 1.0),
                    Vec2::new(cx - sw * 0.35, 1.0),
                    Vec2::new(0.06, 0.78),
                    Vec2::new(0.12, 0.68),
                    Vec2::new(cx - sw * 0.5, 0.80),
                    Vec2::new(cx - sw * 0.5, bh),
                    Vec2::new(0.06, bh),
                ],
                Vec::new(),
            );
        }
        '2' => {
            w = 0.66;
            let mut spine = cubic_arc(
                Vec2::new(0.08, 0.74),
                Vec2::new(0.08, 0.94),
                Vec2::new(0.34, 0.94),
                Vec2::new(0.36, 0.94),
                s,
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.36, 0.94),
                    Vec2::new(0.58, 0.94),
                    Vec2::new(0.58, 0.74),
                    Vec2::new(0.56, 0.64),
                    s,
                )[1..],
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.56, 0.64),
                    Vec2::new(0.54, 0.50),
                    Vec2::new(0.22, 0.28),
                    Vec2::new(0.10, bh),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&spine, sw * 0.50, bh * 0.50), Vec::new());
            add_rect(&mut shapes, 0.02, 0.0, w, bh);
        }
        '3' => {
            w = 0.66;
            // Split into upper and lower smooth non-crossing lobes to eliminate the 180-deg midpoint cusp flip.
            let mut upper = cubic_arc(
                Vec2::new(0.08, 0.82),
                Vec2::new(0.16, 0.94),
                Vec2::new(0.34, 0.94),
                Vec2::new(0.36, 0.94),
                s,
            );
            upper.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.36, 0.94),
                    Vec2::new(0.58, 0.94),
                    Vec2::new(0.58, 0.72),
                    Vec2::new(0.54, 0.62),
                    s,
                )[1..],
            );
            upper.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.54, 0.62),
                    Vec2::new(0.50, 0.53),
                    Vec2::new(0.38, 0.52),
                    Vec2::new(0.24, 0.52),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&upper, sw * 0.50, bh * 0.50), Vec::new());

            let mut lower = cubic_arc(
                Vec2::new(0.24, 0.52),
                Vec2::new(0.44, 0.52),
                Vec2::new(0.60, 0.44),
                Vec2::new(0.60, 0.26),
                s,
            );
            lower.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.60, 0.26),
                    Vec2::new(0.60, 0.06),
                    Vec2::new(0.36, 0.06),
                    Vec2::new(0.32, 0.06),
                    s,
                )[1..],
            );
            lower.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.32, 0.06),
                    Vec2::new(0.16, 0.06),
                    Vec2::new(0.08, 0.14),
                    Vec2::new(0.06, 0.22),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&lower, sw * 0.50, bh * 0.50), Vec::new());
        }
        '4' => {
            w = 0.68;
            let bar_y = 0.26;
            let stem_x = 0.44;
            add(
                vec![
                    Vec2::new(stem_x, 0.0),
                    Vec2::new(stem_x + sw, 0.0),
                    Vec2::new(stem_x + sw, bar_y),
                    Vec2::new(w, bar_y),
                    Vec2::new(w, bar_y + bh),
                    Vec2::new(stem_x + sw, bar_y + bh),
                    Vec2::new(stem_x + sw, 1.0),
                    Vec2::new(stem_x - 0.04, 1.0),
                    Vec2::new(0.02, bar_y + bh),
                    Vec2::new(0.02, bar_y),
                    Vec2::new(stem_x, bar_y),
                ],
                vec![vec![
                    Vec2::new(0.16, bar_y + bh),
                    Vec2::new(stem_x, bar_y + bh),
                    Vec2::new(stem_x, 0.78),
                ]],
            );
        }
        '5' => {
            w = 0.66;
            let mut spine = cubic_arc(
                Vec2::new(0.08 + sw * 0.5, 0.54),
                Vec2::new(0.22, 0.59),
                Vec2::new(0.36, 0.59),
                Vec2::new(0.42, 0.58),
                s,
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.42, 0.58),
                    Vec2::new(0.60, 0.54),
                    Vec2::new(0.60, 0.34),
                    Vec2::new(0.58, 0.24),
                    s,
                )[1..],
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.58, 0.24),
                    Vec2::new(0.56, 0.06),
                    Vec2::new(0.34, 0.06),
                    Vec2::new(0.30, 0.06),
                    s,
                )[1..],
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.30, 0.06),
                    Vec2::new(0.14, 0.06),
                    Vec2::new(0.08, 0.14),
                    Vec2::new(0.06, 0.22),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&spine, sw * 0.50, bh * 0.50), Vec::new());
            add_rect(&mut shapes, 0.06, 1.0 - bh, 0.62, 1.0);
            add_rect(&mut shapes, 0.06, 0.50, 0.06 + sw, 1.0);
        }
        '6' => {
            w = 0.68;
            let cx = 0.34;
            let cy = 0.31;
            let rx = 0.32;
            let ry = 0.31;
            add(
                super_arc(cx, cy, rx, ry, 0.0, 2.0 * PI, s * 2, exp),
                vec![super_arc(cx, cy, rx - sw, ry - bh, 0.0, 2.0 * PI, s * 2, exp)],
            );
            let top_spine = cubic_arc(
                Vec2::new(0.09, 0.32),
                Vec2::new(0.07, 0.80),
                Vec2::new(0.24, 0.94),
                Vec2::new(0.56, 0.92),
                s * 2,
            );
            add(build_closed_band_outline(&top_spine, sw * 0.50, bh * 0.50), Vec::new());
        }
        '7' => {
            w = 0.64;
            let lw = sw * 1.12;
            add(
                vec![
                    Vec2::new(0.02, 1.0),
                    Vec2::new(w, 1.0),
                    Vec2::new(w, 1.0 - bh),
                    Vec2::new(0.18 + lw, 0.0),
                    Vec2::new(0.18, 0.0),
                    Vec2::new(w - lw * 1.15, 1.0 - bh),
                    Vec2::new(0.02, 1.0 - bh),
                ],
                Vec::new(),
            );
        }
        '8' => {
            w = 0.68;
            let cx = w * 0.5;
            let ry_top = 0.25;
            let cy_top = 1.0 - ry_top;
            let rx_top = 0.29;
            let ry_bot = 0.28;
            let cy_bot = ry_bot;
            let rx_bot = 0.33;
            add(
                super_arc(cx, cy_top, rx_top, ry_top, 0.0, 2.0 * PI, s * 2, exp),
                vec![super_arc(
                    cx,
                    cy_top,
                    rx_top - sw * 0.95,
                    ry_top - bh * 0.92,
                    0.0,
                    2.0 * PI,
                    s * 2,
                    exp,
                )],
            );
            add(
                super_arc(cx, cy_bot, rx_bot, ry_bot, 0.0, 2.0 * PI, s * 2, exp),
                vec![super_arc(
                    cx,
                    cy_bot,
                    rx_bot - sw * 0.95,
                    ry_bot - bh * 0.92,
                    0.0,
                    2.0 * PI,
                    s * 2,
                    exp,
                )],
            );
        }
        '9' => {
            w = 0.68;
            let cx = 0.34;
            let cy = 0.69;
            let rx = 0.32;
            let ry = 0.31;
            add(
                super_arc(cx, cy, rx, ry, 0.0, 2.0 * PI, s * 2, exp),
                vec![super_arc(cx, cy, rx - sw, ry - bh, 0.0, 2.0 * PI, s * 2, exp)],
            );
            let bot_spine = cubic_arc(
                Vec2::new(0.59, 0.68),
                Vec2::new(0.61, 0.20),
                Vec2::new(0.44, 0.06),
                Vec2::new(0.12, 0.08),
                s * 2,
            );
            add(build_closed_band_outline(&bot_spine, sw * 0.50, bh * 0.50), Vec::new());
        }
        '-' => {
            w = 0.44;
            add_rect(&mut shapes, 0.04, 0.44, 0.40, 0.44 + bh);
        }
        '_' => {
            w = 0.56;
            add_rect(&mut shapes, 0.0, 0.0, 0.56, bh * 0.92);
        }
        '.' => {
            w = 0.26;
            add_rect(&mut shapes, 0.06, 0.0, 0.21, 0.16);
        }
        ',' => {
            w = 0.26;
            add(
                vec![
                    Vec2::new(0.06, 0.16),
                    Vec2::new(0.21, 0.16),
                    Vec2::new(0.21, 0.0),
                    Vec2::new(0.10, -0.14),
                    Vec2::new(0.02, -0.14),
                    Vec2::new(0.09, 0.0),
                    Vec2::new(0.06, 0.0),
                ],
                Vec::new(),
            );
        }
        ':' => {
            w = 0.26;
            add_rect(&mut shapes, 0.06, 0.60, 0.21, 0.76);
            add_rect(&mut shapes, 0.06, 0.06, 0.21, 0.22);
        }
        ';' => {
            w = 0.26;
            add(
                vec![
                    Vec2::new(0.06, 0.22),
                    Vec2::new(0.21, 0.22),
                    Vec2::new(0.21, 0.06),
                    Vec2::new(0.10, -0.10),
                    Vec2::new(0.02, -0.10),
                    Vec2::new(0.09, 0.06),
                    Vec2::new(0.06, 0.06),
                ],
                Vec::new(),
            );
            add_rect(&mut shapes, 0.06, 0.60, 0.21, 0.76);
        }
        '/' => {
            w = 0.52;
            add(flat_diag_bar(0.04, 0.0, 0.36, 1.0, sw * 0.85), Vec::new());
        }
        '\\' => {
            w = 0.52;
            add(flat_diag_bar(0.36, 0.0, 0.04, 1.0, sw * 0.85), Vec::new());
        }
        '|' => {
            w = 0.26;
            add_rect(&mut shapes, 0.09, -0.04, 0.09 + sw * 0.56, 1.04);
        }
        '+' => {
            w = 0.58;
            let cx = 0.29;
            let cy = 0.50;
            let hw = sw * 0.48;
            let hh = bh * 0.50;
            add(
                vec![
                    Vec2::new(cx - hw, 0.18),
                    Vec2::new(cx + hw, 0.18),
                    Vec2::new(cx + hw, cy - hh),
                    Vec2::new(0.54, cy - hh),
                    Vec2::new(0.54, cy + hh),
                    Vec2::new(cx + hw, cy + hh),
                    Vec2::new(cx + hw, 0.82),
                    Vec2::new(cx - hw, 0.82),
                    Vec2::new(cx - hw, cy + hh),
                    Vec2::new(0.04, cy + hh),
                    Vec2::new(0.04, cy - hh),
                    Vec2::new(cx - hw, cy - hh),
                ],
                Vec::new(),
            );
        }
        '*' => {
            w = 0.54;
            let cx = 0.27;
            let cy = 0.54;
            let r = 0.25;
            let t = sw * 0.38;
            for a in 0..3 {
                let ang = (a as f64) * (PI / 3.0);
                let (uy, ux) = sin_cos_f64(ang);
                let nx = -uy * t;
                let ny = ux * t;
                add(
                    vec![
                        Vec2::new(cx - ux * r + nx, cy - uy * r + ny),
                        Vec2::new(cx + ux * r + nx, cy + uy * r + ny),
                        Vec2::new(cx + ux * r - nx, cy + uy * r - ny),
                        Vec2::new(cx - ux * r - nx, cy - uy * r - ny),
                    ],
                    Vec::new(),
                );
            }
        }
        '=' => {
            w = 0.58;
            add_rect(&mut shapes, 0.04, 0.62, 0.54, 0.62 + bh);
            add_rect(&mut shapes, 0.04, 0.30, 0.54, 0.30 + bh);
        }
        '#' => {
            w = 0.64;
            add(flat_diag_bar(0.10, 0.0, 0.20, 1.0, sw * 0.72), Vec::new());
            add(flat_diag_bar(0.38, 0.0, 0.48, 1.0, sw * 0.72), Vec::new());
            add_rect(&mut shapes, 0.02, 0.64, 0.62, 0.64 + bh * 0.88);
            add_rect(&mut shapes, 0.00, 0.26, 0.60, 0.26 + bh * 0.88);
        }
        '%' => {
            w = 0.74;
            add(flat_diag_bar(0.14, 0.0, 0.50, 1.0, sw * 0.78), Vec::new());
            add(
                super_arc(0.16, 0.80, 0.14, 0.18, 0.0, 2.0 * PI, 10, exp),
                vec![super_arc(0.16, 0.80, 0.06, 0.09, 0.0, 2.0 * PI, 10, exp)],
            );
            add(
                super_arc(0.58, 0.20, 0.14, 0.18, 0.0, 2.0 * PI, 10, exp),
                vec![super_arc(0.58, 0.20, 0.06, 0.09, 0.0, 2.0 * PI, 10, exp)],
            );
        }
        '>' => {
            w = 0.54;
            let d = sw * 0.92;
            add(
                vec![
                    Vec2::new(0.04, 0.84),
                    Vec2::new(0.04 + d, 0.84),
                    Vec2::new(0.50, 0.50),
                    Vec2::new(0.04 + d, 0.16),
                    Vec2::new(0.04, 0.16),
                    Vec2::new(0.50 - d * 1.05, 0.50),
                ],
                Vec::new(),
            );
        }
        '<' => {
            w = 0.54;
            let d = sw * 0.92;
            add(
                vec![
                    Vec2::new(0.50, 0.84),
                    Vec2::new(0.50 - d, 0.84),
                    Vec2::new(0.04, 0.50),
                    Vec2::new(0.50 - d, 0.16),
                    Vec2::new(0.50, 0.16),
                    Vec2::new(0.04 + d * 1.05, 0.50),
                ],
                Vec::new(),
            );
        }
        '(' => {
            w = 0.36;
            let spine = quad_arc(Vec2::new(0.30, 1.02), Vec2::new(0.04, 0.50), Vec2::new(0.30, -0.02), s);
            add(build_closed_band_outline(&spine, sw * 0.45, bh * 0.40), Vec::new());
        }
        ')' => {
            w = 0.36;
            let spine = quad_arc(Vec2::new(0.06, 1.02), Vec2::new(0.32, 0.50), Vec2::new(0.06, -0.02), s);
            add(build_closed_band_outline(&spine, sw * 0.45, bh * 0.40), Vec::new());
        }
        '[' => {
            w = 0.36;
            let tw = sw * 0.72;
            let th = bh * 0.85;
            add(
                vec![
                    Vec2::new(0.06, -0.04),
                    Vec2::new(0.32, -0.04),
                    Vec2::new(0.32, -0.04 + th),
                    Vec2::new(0.06 + tw, -0.04 + th),
                    Vec2::new(0.06 + tw, 1.04 - th),
                    Vec2::new(0.32, 1.04 - th),
                    Vec2::new(0.32, 1.04),
                    Vec2::new(0.06, 1.04),
                ],
                Vec::new(),
            );
        }
        ']' => {
            w = 0.36;
            let tw = sw * 0.72;
            let th = bh * 0.85;
            add(
                vec![
                    Vec2::new(0.04, -0.04),
                    Vec2::new(0.30, -0.04),
                    Vec2::new(0.30, 1.04),
                    Vec2::new(0.04, 1.04),
                    Vec2::new(0.04, 1.04 - th),
                    Vec2::new(0.30 - tw, 1.04 - th),
                    Vec2::new(0.30 - tw, -0.04 + th),
                    Vec2::new(0.04, -0.04 + th),
                ],
                Vec::new(),
            );
        }
        '&' => {
            w = 0.72;
            // Decompose figure-8 ampersand into 2 strictly simple, non-self-intersecting bands.
            let mut diag_loop = cubic_arc(
                Vec2::new(0.64, 0.02),
                Vec2::new(0.40, 0.28),
                Vec2::new(0.18, 0.56),
                Vec2::new(0.18, 0.78),
                s,
            );
            diag_loop.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.18, 0.78),
                    Vec2::new(0.18, 0.96),
                    Vec2::new(0.46, 0.96),
                    Vec2::new(0.46, 0.78),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&diag_loop, sw * 0.46, bh * 0.48), Vec::new());

            let mut lower_bowl = cubic_arc(
                Vec2::new(0.46, 0.78),
                Vec2::new(0.46, 0.62),
                Vec2::new(0.12, 0.46),
                Vec2::new(0.10, 0.24),
                s,
            );
            lower_bowl.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.10, 0.24),
                    Vec2::new(0.08, 0.04),
                    Vec2::new(0.44, 0.04),
                    Vec2::new(0.64, 0.40),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&lower_bowl, sw * 0.46, bh * 0.48), Vec::new());
        }
        '!' => {
            w = 0.28;
            add_rect(&mut shapes, 0.07, 0.26, 0.07 + sw * 0.9, 1.0);
            add_rect(&mut shapes, 0.07, 0.0, 0.07 + sw * 0.9, 0.16);
        }
        '?' => {
            w = 0.60;
            let mut spine = cubic_arc(
                Vec2::new(0.08, 0.76),
                Vec2::new(0.08, 0.94),
                Vec2::new(0.52, 0.94),
                Vec2::new(0.52, 0.72),
                s,
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.52, 0.72),
                    Vec2::new(0.52, 0.54),
                    Vec2::new(0.30, 0.48),
                    Vec2::new(0.30, 0.30),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&spine, sw * 0.48, bh * 0.48), Vec::new());
            add_rect(&mut shapes, 0.23, 0.0, 0.23 + sw * 0.9, 0.16);
        }
        '\'' | '"' => {
            w = if ch == '"' { 0.42 } else { 0.24 };
            add_rect(&mut shapes, 0.06, 0.70, 0.06 + sw * 0.75, 1.0);
            if ch == '"' {
                add_rect(&mut shapes, 0.24, 0.70, 0.24 + sw * 0.75, 1.0);
            }
        }
        '^' => {
            w = 0.54;
            let d = sw * 0.85;
            add(
                vec![
                    Vec2::new(0.06, 0.58),
                    Vec2::new(0.06 + d, 0.58),
                    Vec2::new(0.27, 0.88),
                    Vec2::new(0.48 - d, 0.58),
                    Vec2::new(0.48, 0.58),
                    Vec2::new(0.27, 1.0),
                ],
                Vec::new(),
            );
        }
        '{' => {
            w = 0.42;
            let mut spine = cubic_arc(
                Vec2::new(0.36, 0.98),
                Vec2::new(0.16, 0.98),
                Vec2::new(0.22, 0.56),
                Vec2::new(0.06, 0.50),
                s,
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.06, 0.50),
                    Vec2::new(0.22, 0.44),
                    Vec2::new(0.16, 0.02),
                    Vec2::new(0.36, 0.02),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&spine, sw * 0.44, bh * 0.44), Vec::new());
        }
        '}' => {
            w = 0.42;
            let mut spine = cubic_arc(
                Vec2::new(0.06, 0.98),
                Vec2::new(0.26, 0.98),
                Vec2::new(0.20, 0.56),
                Vec2::new(0.36, 0.50),
                s,
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.36, 0.50),
                    Vec2::new(0.20, 0.44),
                    Vec2::new(0.26, 0.02),
                    Vec2::new(0.06, 0.02),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&spine, sw * 0.44, bh * 0.44), Vec::new());
        }
        '$' => {
            w = 0.66;
            let mut spine = cubic_arc(
                Vec2::new(0.56, 0.80),
                Vec2::new(0.54, 0.95),
                Vec2::new(0.10, 0.95),
                Vec2::new(0.10, 0.72),
                s,
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.10, 0.72),
                    Vec2::new(0.10, 0.54),
                    Vec2::new(0.58, 0.48),
                    Vec2::new(0.58, 0.26),
                    s,
                )[1..],
            );
            spine.extend_from_slice(
                &cubic_arc(
                    Vec2::new(0.58, 0.26),
                    Vec2::new(0.58, 0.04),
                    Vec2::new(0.10, 0.04),
                    Vec2::new(0.08, 0.22),
                    s,
                )[1..],
            );
            add(build_closed_band_outline(&spine, sw * 0.46, bh * 0.46), Vec::new());
            add_rect(&mut shapes, 0.29, -0.06, 0.29 + sw * 0.68, 1.06);
        }
        '@' => {
            w = 0.78;
            let cx = 0.39;
            let cy = 0.50;
            add(
                super_arc(cx, cy, 0.35, 0.46, 0.0, 2.0 * PI, s * 2, exp),
                vec![super_arc(cx, cy, 0.35 - sw * 0.78, 0.46 - bh * 0.85, 0.0, 2.0 * PI, s * 2, exp)],
            );
            add(
                super_arc(cx - 0.02, cy, 0.17, 0.22, 0.0, 2.0 * PI, s * 2, exp),
                vec![super_arc(cx - 0.02, cy, 0.17 - sw * 0.65, 0.22 - bh * 0.75, 0.0, 2.0 * PI, s * 2, exp)],
            );
            add_rect(&mut shapes, cx + 0.10, 0.26, cx + 0.10 + sw * 0.65, 0.72);
        }
        '~' => {
            w = 0.60;
            let spine = cubic_arc(
                Vec2::new(0.04, 0.48),
                Vec2::new(0.18, 0.76),
                Vec2::new(0.42, 0.24),
                Vec2::new(0.56, 0.52),
                s * 2,
            );
            add(build_closed_band_outline(&spine, sw * 0.44, bh * 0.48), Vec::new());
        }
        '`' => {
            w = 0.32;
            add(flat_diag_bar(0.22, 0.72, 0.08, 1.0, sw * 0.75), Vec::new());
        }
        _ => {
            return (0.38, Vec::new());
        }
    }
    (w, shapes)
}

/// Builds exact closed-outline contours + ear-clipped triangles for an ASCII glyph in `master`.
pub fn build_closed_glyph_mesh(ch: char, master: VectorFontMaster) -> CachedGlyphMesh {
    let (w, shapes) = build_glyph_shapes(ch, master);
    if shapes.is_empty() {
        return CachedGlyphMesh {
            advance: 0.38 * master.x_scale,
            tris: Vec::new(),
        };
    }

    // Apply master x_scale + italic shear and ear-clip every closed shape ONCE!
    let xform = |p: Vec2| Vec2::new(p.x * master.x_scale + p.y * master.shear, p.y);
    let mut tris_out = Vec::new();
    for sh in shapes {
        let mut rings = Vec::with_capacity(1 + sh.holes.len());
        let outer: Vec<Vec2> = sh.outer.into_iter().map(xform).collect();
        rings.push(outer);
        for h in sh.holes {
            rings.push(h.into_iter().map(xform).collect());
        }
        let clipped = triangulate_closed_contours_2d(&rings);
        for [a, b, c] in clipped {
            let e0 = if is_ring_boundary_edge(&rings, a, b) { 1.0 } else { 0.25 };
            let e1 = if is_ring_boundary_edge(&rings, b, c) { 1.0 } else { 0.25 };
            let e2 = if is_ring_boundary_edge(&rings, c, a) { 1.0 } else { 0.25 };
            tris_out.push(UnitGlyphTri {
                p0: [a.x as f32, a.y as f32],
                p1: [b.x as f32, b.y as f32],
                p2: [c.x as f32, c.y as f32],
                e0,
                e1,
                e2,
            });
        }
    }

    CachedGlyphMesh {
        advance: (w + master.tracking) * master.x_scale,
        tris: tris_out,
    }
}

fn is_ring_boundary_edge(rings: &[Vec<Vec2>], a: Vec2, b: Vec2) -> bool {
    for r in rings {
        let n = r.len();
        for i in 0..n {
            let u = r[i];
            let v = r[(i + 1) % n];
            if ((a - u).length_sq() < 1.0e-10 && (b - v).length_sq() < 1.0e-10)
                || ((a - v).length_sq() < 1.0e-10 && (b - u).length_sq() < 1.0e-10)
            {
                return true;
            }
        }
    }
    false
}

// ============================================================================
// Unicode Fallback via Real 486-Glyph `vux-font` Mode 2 Closed / Mode 1 ROM
// ============================================================================

const VUX_CAP_EM: f64 = 46.0 / 64.0;

fn flatten_vux_mode2_rings(ch: char, weight: u16) -> (f64, Vec<Vec<Vec2>>) {
    let (idx, meta, _) = lookup_glyph_mode1(ch as u32);
    let contours = build_mode2_contours(idx, weight);
    let mut rings = Vec::with_capacity(contours.len());
    for c in &contours {
        let mut ring = Vec::new();
        for q in &c.curves {
            for step in 0..3 {
                let t = step as f64 / 3.0;
                let mt = 1.0 - t;
                let p = Vec2::new(
                    (mt * mt * q.p0.x + 2.0 * mt * t * q.p1.x + t * t * q.p2.x) / VUX_CAP_EM,
                    (mt * mt * q.p0.y + 2.0 * mt * t * q.p1.y + t * t * q.p2.y) / VUX_CAP_EM,
                );
                if ring.last().map(|l: &Vec2| (*l - p).length_sq() > 1.0e-10).unwrap_or(true) {
                    ring.push(p);
                }
            }
        }
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    (meta.advance_em().max(0.42) / VUX_CAP_EM, rings)
}

fn emit_unicode_vux_font_2d(
    out: &mut TriBuffer,
    ch: char,
    x: f64,
    y_top: f64,
    size: f64,
    color: [f32; 4],
    master: VectorFontMaster,
) -> f64 {
    let (adv_u, rings) = flatten_vux_mode2_rings(ch, 600);
    let nrm = [0.0f32, 0.0, 1.0];
    let tris = triangulate_closed_contours_2d(&rings);
    if !tris.is_empty() {
        for [a, b, c] in tris {
            let p0 = [(x + a.x * size) as f32, (y_top + size - a.y * size) as f32, 0.0];
            let p1 = [(x + b.x * size) as f32, (y_top + size - b.y * size) as f32, 0.0];
            let p2 = [(x + c.x * size) as f32, (y_top + size - c.y * size) as f32, 0.0];
            out.push_tri(p0, p2, p1, nrm, nrm, nrm, color, 0.6, 0.6, 0.6, true, LAYER_GLYPH);
        }
    } else {
        // Stroke fallback for thin symbols
        let (idx, _, _) = lookup_glyph_mode1(ch as u32);
        let sc = size / VUX_CAP_EM;
        let hw = (size * master.stem_w * 0.45).max(0.6);
        for_each_stroke_f64(idx, |seg| {
            let (a, b) = match seg {
                StrokeSegmentF64::Line { p0, p1 } => (p0, p1),
                StrokeSegmentF64::Quad { p0, p2, .. } => (p0, p2),
                StrokeSegmentF64::Arc { p0, p1, .. } => (p0, p1),
            };
            let ax = x + a.x * sc;
            let ay = y_top + size - a.y * sc;
            let bx = x + b.x * sc;
            let by = y_top + size - b.y * sc;
            let dx = bx - ax;
            let dy = by - ay;
            let len = sqrt_f64(dx * dx + dy * dy);
            if len > 1.0e-4 {
                let nx = (-dy / len) * hw;
                let ny = (dx / len) * hw;
                let q0 = [(ax + nx) as f32, (ay + ny) as f32, 0.0];
                let q1 = [(ax - nx) as f32, (ay - ny) as f32, 0.0];
                let q2 = [(bx - nx) as f32, (by - ny) as f32, 0.0];
                let q3 = [(bx + nx) as f32, (by + ny) as f32, 0.0];
                out.push_tri(q0, q1, q2, nrm, nrm, nrm, color, 1.0, 1.0, 0.25, true, LAYER_GLYPH);
                out.push_tri(q0, q2, q3, nrm, nrm, nrm, color, 0.25, 1.0, 1.0, true, LAYER_GLYPH);
            }
        });
    }
    size * (adv_u + master.tracking) * master.x_scale
}

#[allow(clippy::too_many_arguments)]
fn emit_unicode_vux_font_3d(
    col: &mut Scene3DTessellator,
    ch: char,
    x: f64,
    y_base: f64,
    z: f64,
    size: f64,
    color: [f32; 4],
    z_layer: f64,
    master: VectorFontMaster,
    mode: TessRenderMode,
    eye: Vec3,
) -> f64 {
    let (adv_u, rings) = flatten_vux_mode2_rings(ch, 600);
    let tris = triangulate_closed_contours_2d(&rings);
    if !tris.is_empty() {
        for [a, b, c] in tris {
            col.add_tri_layered(
                Vec3::new(x + a.x * size, y_base + a.y * size, z),
                Vec3::new(x + b.x * size, y_base + b.y * size, z),
                Vec3::new(x + c.x * size, y_base + c.y * size, z),
                Vec3::Z,
                Vec3::Z,
                Vec3::Z,
                color,
                0.8,
                0.8,
                0.8,
                true,
                LAYER_GLYPH,
                false,
                mode,
                eye,
                z_layer,
            );
        }
    } else {
        // Mode 1 analytical stroke fallback for thin symbols
        let (idx, _, _) = lookup_glyph_mode1(ch as u32);
        let sc = size / VUX_CAP_EM;
        let hw = (size * master.stem_w * 0.45).max(0.01);
        for_each_stroke_f64(idx, |seg| {
            let (a, b) = match seg {
                StrokeSegmentF64::Line { p0, p1 } => (p0, p1),
                StrokeSegmentF64::Quad { p0, p2, .. } => (p0, p2),
                StrokeSegmentF64::Arc { p0, p1, .. } => (p0, p1),
            };
            let ax = x + a.x * sc;
            let ay = y_base + a.y * sc;
            let bx = x + b.x * sc;
            let by = y_base + b.y * sc;
            let dx = bx - ax;
            let dy = by - ay;
            let len = sqrt_f64(dx * dx + dy * dy);
            if len > 1.0e-4 {
                let nx = (-dy / len) * hw;
                let ny = (dx / len) * hw;
                let q0 = Vec3::new(ax + nx, ay + ny, z);
                let q1 = Vec3::new(ax - nx, ay - ny, z);
                let q2 = Vec3::new(bx - nx, by - ny, z);
                let q3 = Vec3::new(bx + nx, by + ny, z);
                col.add_tri_layered(q0, q1, q2, Vec3::Z, Vec3::Z, Vec3::Z, color, 1.0, 1.0, 0.25, true, LAYER_GLYPH, false, mode, eye, z_layer);
                col.add_tri_layered(q0, q2, q3, Vec3::Z, Vec3::Z, Vec3::Z, color, 0.25, 1.0, 1.0, true, LAYER_GLYPH, false, mode, eye, z_layer);
            }
        });
    }
    size * (adv_u + master.tracking) * master.x_scale
}

fn emit_unicode_vux_font_flat_world(
    out: &mut TriBuffer,
    ch: char,
    x: f64,
    y_base: f64,
    size: f64,
    color: [f32; 4],
    master: VectorFontMaster,
) -> f64 {
    let (adv_u, rings) = flatten_vux_mode2_rings(ch, 600);
    let nrm = [0.0f32, 0.0, 1.0];
    let tris = triangulate_closed_contours_2d(&rings);
    if !tris.is_empty() {
        for [a, b, c] in tris {
            out.push_tri(
                [(x + a.x * size) as f32, (y_base + a.y * size) as f32, 0.0],
                [(x + b.x * size) as f32, (y_base + b.y * size) as f32, 0.0],
                [(x + c.x * size) as f32, (y_base + c.y * size) as f32, 0.0],
                nrm,
                nrm,
                nrm,
                color,
                0.8,
                0.8,
                0.8,
                true,
                LAYER_GLYPH,
            );
        }
    } else {
        // Mode 1 analytical stroke fallback for thin symbols
        let (idx, _, _) = lookup_glyph_mode1(ch as u32);
        let sc = size / VUX_CAP_EM;
        let hw = (size * master.stem_w * 0.45).max(0.01);
        for_each_stroke_f64(idx, |seg| {
            let (a, b) = match seg {
                StrokeSegmentF64::Line { p0, p1 } => (p0, p1),
                StrokeSegmentF64::Quad { p0, p2, .. } => (p0, p2),
                StrokeSegmentF64::Arc { p0, p1, .. } => (p0, p1),
            };
            let ax = x + a.x * sc;
            let ay = y_base + a.y * sc;
            let bx = x + b.x * sc;
            let by = y_base + b.y * sc;
            let dx = bx - ax;
            let dy = by - ay;
            let len = sqrt_f64(dx * dx + dy * dy);
            if len > 1.0e-4 {
                let nx = (-dy / len) * hw;
                let ny = (dx / len) * hw;
                let q0 = [(ax + nx) as f32, (ay + ny) as f32, 0.0];
                let q1 = [(ax - nx) as f32, (ay - ny) as f32, 0.0];
                let q2 = [(bx - nx) as f32, (by - ny) as f32, 0.0];
                let q3 = [(bx + nx) as f32, (by + ny) as f32, 0.0];
                out.push_tri(q0, q1, q2, nrm, nrm, nrm, color, 1.0, 1.0, 0.25, true, LAYER_GLYPH);
                out.push_tri(q0, q2, q3, nrm, nrm, nrm, color, 0.25, 1.0, 1.0, true, LAYER_GLYPH);
            }
        });
    }
    size * (adv_u + master.tracking) * master.x_scale
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_4_masters_triangulate_all_alphanumerics_with_flat_baseline_and_holes() {
        for style_id in 0..VECTOR_FONT_COUNT {
            let mut cache = GlyphMeshCache::new(style_id);
            for code in 33u8..=126u8 {
                let ch = code as char;
                let m = cache.get_ascii(ch);
                assert!(
                    !m.tris.is_empty(),
                    "style {} char '{}' produced 0 triangles",
                    style_id,
                    ch
                );
                assert!(m.advance > 0.1, "style {} char '{}' zero advance", style_id, ch);
                // Verify all vertices finite and baseline glyphs ('B','A','C','K','E','N','D') stay on y >= -0.01
                for t in &m.tris {
                    for p in [t.p0, t.p1, t.p2] {
                        assert!(p[0].is_finite() && p[1].is_finite());
                        if matches!(ch, 'B' | 'A' | 'C' | 'K' | 'E' | 'N' | 'D') {
                            assert!(
                                p[1] >= -0.005 && p[1] <= 1.005,
                                "style {} char '{}' out-of-bounds terminal y={}",
                                style_id,
                                ch,
                                p[1]
                            );
                        }
                    }
                }
            }
        }
    }

    fn segs_strictly_intersect(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
        let cross = |o: Vec2, u: Vec2, v: Vec2| (u.x - o.x) * (v.y - o.y) - (u.y - o.y) * (v.x - o.x);
        let d1 = cross(a, b, c);
        let d2 = cross(a, b, d);
        let d3 = cross(c, d, a);
        let d4 = cross(c, d, b);
        const EPS: f64 = 1.0e-7;
        ((d1 > EPS && d2 < -EPS) || (d1 < -EPS && d2 > EPS))
            && ((d3 > EPS && d4 < -EPS) || (d3 < -EPS && d4 > EPS))
    }

    fn ring_self_intersections(ring: &[Vec2]) -> usize {
        let n = ring.len();
        if n < 4 {
            return 0;
        }
        let mut count = 0usize;
        for i in 0..n {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            for j in (i + 2)..n {
                if i == 0 && j + 1 == n {
                    continue;
                }
                let c = ring[j];
                let d = ring[(j + 1) % n];
                if segs_strictly_intersect(a, b, c, d) {
                    count += 1;
                }
            }
        }
        count
    }

    #[test]
    fn adv2_22_all_94_ascii_glyphs_across_all_4_masters_have_zero_self_intersections() {
        let poly_area = |ring: &[Vec2]| -> f64 {
            let mut sum = 0.0;
            for i in 0..ring.len() {
                let a = ring[i];
                let b = ring[(i + 1) % ring.len()];
                sum += a.x * b.y - b.x * a.y;
            }
            0.5 * sum.abs()
        };
        for style_id in 0..VECTOR_FONT_COUNT {
            let master = VectorFontMaster::from_id(style_id);
            let xform = |p: Vec2| Vec2::new(p.x * master.x_scale + p.y * master.shear, p.y);
            for code in 33u8..=126u8 {
                let ch = (code as char).to_ascii_uppercase();
                let (_w, shapes) = build_glyph_shapes(ch, master);
                assert!(!shapes.is_empty(), "empty shapes on '{}' master {}", ch, style_id);
                for (si, sh) in shapes.iter().enumerate() {
                    let outer_x: Vec<Vec2> = sh.outer.iter().copied().map(xform).collect();
                    let self_x = ring_self_intersections(&outer_x);
                    assert_eq!(
                        self_x, 0,
                        "glyph '{}' master {} shape {} outer ring has {} self-intersections!",
                        ch, style_id, si, self_x
                    );
                    let mut expected_area = poly_area(&outer_x);
                    let mut rings = vec![outer_x];
                    for (hi, h) in sh.holes.iter().enumerate() {
                        let hx: Vec<Vec2> = h.iter().copied().map(xform).collect();
                        let hx_self = ring_self_intersections(&hx);
                        assert_eq!(
                            hx_self, 0,
                            "glyph '{}' master {} shape {} hole {} has {} self-intersections!",
                            ch, style_id, si, hi, hx_self
                        );
                        expected_area -= poly_area(&hx);
                        rings.push(hx);
                    }
                    let tris = triangulate_closed_contours_2d(&rings);
                    let mut tri_area = 0.0;
                    for [a, b, c] in &tris {
                        let area2 = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
                        assert!(area2 >= -1.0e-6, "inverted tri on '{}' master {}", ch, style_id);
                        tri_area += 0.5 * area2.abs();
                    }
                    let rel_err = (tri_area - expected_area).abs() / expected_area.max(1.0e-6);
                    assert!(
                        rel_err < 0.015,
                        "glyph '{}' master {} shape {} triangulation area drift {:.2}% (tri={tri_area:.5}, poly={expected_area:.5})",
                        ch,
                        style_id,
                        si,
                        rel_err * 100.0
                    );
                }
            }
        }
    }
}
