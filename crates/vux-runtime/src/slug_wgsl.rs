//! Public-Domain Eric Lengyel **Slug** Analytical GPU Quadratic Bézier Renderer in WGSL
//! (`VUX-SPEC-14` §2.1.2).
//!
//! Algorithm Attribution & License:
//! - Implements Eric Lengyel's **Slug** analytical GPU quadratic Bézier curve winding algorithm
//!   (U.S. Patent 10,373,352 formally disclaimed to the public domain via USPTO Form SB/43 on
//!   March 17, 2026).
//! - Clean-room VectorUX Rust/WGSL implementation dual-licensed `MIT OR Apache-2.0`.
//!
//! Architectural Guarantees:
//! - **Zero OS Bitmap Fonts / Zero Raster Glyph Atlases (`DIR-01`)**: consumes analytical
//!   quadratic Bézier contours directly from Ring-0 `vux-font` Mode 2 (`vux_font::build_mode2_contours`)
//!   and `kurbo::BezPath` quadratic conversion.
//! - **Hardware `Rgba16Float` Curve Texture + `Rg16Uint` Descending-Sorted Band Texture**:
//!   packs control points into IEEE-754 binary16 texels (2 texels per curve) and builds 8H + 8V
//!   bands with `1/1024 em` overlap epsilon sorted in strictly descending `max_x` / `max_y` order
//!   for Lengyel's early-exit ray termination.
//! - **Exact Inverse-Jacobian Dynamic Vertex Dilation**: expands glyph quads in the vertex shader
//!   (handling arbitrary 4x4 perspective homographies!) so grazing 45° 3D perspective text and
//!   12 px micro-glyphs never clip anti-aliased edges.
//! - **`0 B` Hardware Z-Buffer (`depth_stencil: None`)** & `#![forbid(unsafe_code)]`.

use vello_cpu::kurbo::{BezPath, PathEl};
use vux_font::{ClosedContour2D, QuadCurve2D, SLUG_BAND_COUNT, build_mode2_contours};
use vux_math::Vec2;

/// Band overlap epsilon (`1 / 1024 em`) guaranteeing zero boundary cracks between adjacent bands.
pub const SLUG_BAND_OVERLAP_EPS: f32 = 1.0 / 1024.0;
/// Fixed width in texels of the 2D `Rgba16Float` curve texture & `Rg16Uint` band texture.
pub const SLUG_TEX_WIDTH: u32 = 256;

/// Packed Lengyel Slug GPU texture payload ready for upload to `wgpu::TextureFormat::Rgba16Float`
/// (curves) and `wgpu::TextureFormat::Rg16Uint` (band headers + descending-sorted curve coords).
#[derive(Debug, Clone, PartialEq)]
pub struct PackedSlugAtlas {
    /// Width in texels of both `curve_tex_rgba16f` and `band_tex_rg16u`.
    pub tex_width: u32,
    pub curve_tex_height: u32,
    pub band_tex_height: u32,
    /// Raw IEEE-754 `f16` bytes (`tex_width * curve_tex_height * 8` bytes, 4 x `u16` per texel).
    pub curve_tex_rgba16f_bytes: Vec<u8>,
    /// Unpacked `f32` copy of every `f16`-quantized curve `[p0.x, p0.y, p1.x, p1.y, p2.x, p2.y]`
    /// for bit-exact golden CPU reference evaluation.
    pub curves_f16_decoded: Vec<[f32; 6]>,
    /// Raw `Rg16Uint` bytes (`tex_width * band_tex_height * 4` bytes, 2 x `u16` per texel).
    pub band_tex_rg16u_bytes: Vec<u8>,
    /// Raw `(u16, u16)` texel pairs of the band texture for golden CPU reference evaluation.
    pub band_texels_rg16u: Vec<[u16; 2]>,
    /// Per-glyph band header starting texel index inside `band_tex_rg16u`.
    pub band_header_base: u32,
    /// Em-space bounding box `[min_x, min_y, max_x, max_y]`.
    pub bbox_em: [f32; 4],
    pub curve_count: u32,
}

/// A single positioned Slug glyph quad to render under an arbitrary 4x4 column-major MVP matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlugGlyphInstance {
    /// Em-space bounding box `[min_x, min_y, max_x, max_y]`.
    pub bbox_em: [f32; 4],
    /// Column-major 4x4 MVP matrix transforming `[em_x, em_y, 0.0, 1.0]` to clip space.
    pub mvp: [[f32; 4]; 4],
    /// Straight-alpha sRGB8 RGBA text color.
    pub color: [u8; 4],
}

/// Rendered output and parity metadata from [`SlugWgpuRenderer`].
#[derive(Debug, Clone)]
pub struct SlugRenderOutput {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    pub z_buffer_bytes: usize,
    pub curve_tex_format: &'static str,
    pub band_tex_format: &'static str,
    pub curve_count: u32,
}

/// Clean-room `#![forbid(unsafe_code)]` IEEE-754 binary32 (`f32`) -> binary16 (`u16`) encoder
/// (round-to-nearest-even).
#[inline]
pub fn f32_to_f16_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x007F_FFFF;

    if exp == 0xFF {
        return if mant != 0 {
            sign | 0x7E00
        } else {
            sign | 0x7C00
        };
    }
    let half_exp = exp - 127 + 15;
    if half_exp >= 31 {
        return sign | 0x7C00;
    }
    if half_exp <= 0 {
        if half_exp < -10 {
            return sign;
        }
        let m = mant | 0x0080_0000;
        let shift = (14 - half_exp) as u32;
        let round_bit = 1u32 << (shift - 1);
        let half_mant = (m + round_bit) >> shift;
        return sign | (half_mant as u16);
    }
    let rounded = mant + 0x0000_0FFF + ((mant >> 13) & 1);
    if (rounded & 0x0080_0000) != 0 {
        let next_exp = half_exp + 1;
        if next_exp >= 31 {
            sign | 0x7C00
        } else {
            sign | ((next_exp as u16) << 10)
        }
    } else {
        sign | ((half_exp as u16) << 10) | ((rounded >> 13) as u16)
    }
}

/// Clean-room `#![forbid(unsafe_code)]` IEEE-754 binary16 (`u16`) -> binary32 (`f32`) decoder.
#[inline]
pub fn f16_bits_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1F) as u32;
    let mant = (bits & 0x03FF) as u32;
    let f32_bits = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            let mut m = mant;
            let mut e = 127i32 - 14;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03FF;
            sign | ((e as u32) << 23) | (m << 13)
        }
    } else if exp == 31 {
        sign | 0x7F80_0000 | (mant << 13)
    } else {
        sign | ((exp + 127 - 15) << 23) | (mant << 13)
    };
    f32::from_bits(f32_bits)
}

/// Packs analytical Mode 2 quadratic Bézier contours directly from `vux-font` (`DIR-01`) into
/// `Rgba16Float` curve texels and descending-sorted `Rg16Uint` 8H + 8V band textures.
pub fn pack_slug_glyph_buffers(glyph_idx: u16, weight: u16) -> PackedSlugAtlas {
    let contours = build_mode2_contours(glyph_idx, weight);
    pack_slug_contours(&contours)
}

/// Converts any `kurbo::BezPath` (lines, quads, and cubics subdivided analytically into quadratics)
/// into closed [`ClosedContour2D`] quadratic Bézier contours and packs them into a [`PackedSlugAtlas`].
pub fn pack_slug_bezpath(path: &BezPath) -> PackedSlugAtlas {
    let mut contours: Vec<ClosedContour2D> = Vec::new();
    let mut cur_curves: Vec<QuadCurve2D> = Vec::new();
    let mut start = Vec2::ZERO;
    let mut cur = Vec2::ZERO;

    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if !cur_curves.is_empty() {
                    contours.push(ClosedContour2D {
                        curves: core::mem::take(&mut cur_curves),
                    });
                }
                start = Vec2::new(p.x, p.y);
                cur = start;
            }
            PathEl::LineTo(p) => {
                let np = Vec2::new(p.x, p.y);
                let q = QuadCurve2D::line(cur, np);
                if !q.is_degenerate() {
                    cur_curves.push(q);
                }
                cur = np;
            }
            PathEl::QuadTo(c, p) => {
                let np = Vec2::new(p.x, p.y);
                let q = QuadCurve2D::new(cur, Vec2::new(c.x, c.y), np);
                if !q.is_degenerate() {
                    cur_curves.push(q);
                }
                cur = np;
            }
            PathEl::CurveTo(c1, c2, p) => {
                // Midpoint cubic-to-2-quadratics subdivision (exact tangent & midpoint continuity)
                let p0 = cur;
                let p1 = Vec2::new(c1.x, c1.y);
                let p2 = Vec2::new(c2.x, c2.y);
                let p3 = Vec2::new(p.x, p.y);
                let qa = Vec2::new(0.75 * p1.x + 0.25 * p0.x, 0.75 * p1.y + 0.25 * p0.y);
                let qb = Vec2::new(0.75 * p2.x + 0.25 * p3.x, 0.75 * p2.y + 0.25 * p3.y);
                let mid = Vec2::new(0.5 * (qa.x + qb.x), 0.5 * (qa.y + qb.y));
                let q1 = QuadCurve2D::new(p0, qa, mid);
                let q2 = QuadCurve2D::new(mid, qb, p3);
                if !q1.is_degenerate() {
                    cur_curves.push(q1);
                }
                if !q2.is_degenerate() {
                    cur_curves.push(q2);
                }
                cur = p3;
            }
            PathEl::ClosePath => {
                if (cur - start).length_sq() > 1.0e-12 {
                    cur_curves.push(QuadCurve2D::line(cur, start));
                }
                if !cur_curves.is_empty() {
                    contours.push(ClosedContour2D {
                        curves: core::mem::take(&mut cur_curves),
                    });
                }
                cur = start;
            }
        }
    }
    if !cur_curves.is_empty() {
        contours.push(ClosedContour2D { curves: cur_curves });
    }
    pack_slug_contours(&contours)
}

/// Packs closed quadratic Bézier contours into Lengyel's `Rgba16Float` curve texture +
/// `Rg16Uint` 8H + 8V descending early-exit band texture (`1/1024 em` band overlap epsilon).
pub fn pack_slug_contours(contours: &[ClosedContour2D]) -> PackedSlugAtlas {
    let mut curve_texels_f16: Vec<[u16; 4]> = Vec::new();
    let mut curves_decoded: Vec<[f32; 6]> = Vec::new();
    let mut flat_bounds: Vec<(u32, u16, u16, f32, f32, f32, f32)> = Vec::new();

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    let mut curve_idx = 0u32;
    for contour in contours {
        for c in &contour.curves {
            // Ensure each curve's 2 consecutive texels never wrap across a row boundary!
            if (curve_texels_f16.len() as u32) % SLUG_TEX_WIDTH == SLUG_TEX_WIDTH - 1 {
                curve_texels_f16.push([0, 0, 0, 0]);
            }
            let linear_texel = curve_texels_f16.len() as u32;
            let tx = (linear_texel % SLUG_TEX_WIDTH) as u16;
            let ty = (linear_texel / SLUG_TEX_WIDTH) as u16;

            let h_p0x = f32_to_f16_bits(c.p0.x as f32);
            let h_p0y = f32_to_f16_bits(c.p0.y as f32);
            let h_p1x = f32_to_f16_bits(c.p1.x as f32);
            let h_p1y = f32_to_f16_bits(c.p1.y as f32);
            let h_p2x = f32_to_f16_bits(c.p2.x as f32);
            let h_p2y = f32_to_f16_bits(c.p2.y as f32);

            curve_texels_f16.push([h_p0x, h_p0y, h_p1x, h_p1y]);
            curve_texels_f16.push([h_p2x, h_p2y, 0, 0]);

            // Quantized f16-exact coordinates used for band binning so GPU & CPU agree 100%!
            let p0x = f16_bits_to_f32(h_p0x);
            let p0y = f16_bits_to_f32(h_p0y);
            let p1x = f16_bits_to_f32(h_p1x);
            let p1y = f16_bits_to_f32(h_p1y);
            let p2x = f16_bits_to_f32(h_p2x);
            let p2y = f16_bits_to_f32(h_p2y);
            curves_decoded.push([p0x, p0y, p1x, p1y, p2x, p2y]);

            let x0 = p0x.min(p1x).min(p2x);
            let x1 = p0x.max(p1x).max(p2x);
            let y0 = p0y.min(p1y).min(p2y);
            let y1 = p0y.max(p1y).max(p2y);
            min_x = min_x.min(x0);
            max_x = max_x.max(x1);
            min_y = min_y.min(y0);
            max_y = max_y.max(y1);
            flat_bounds.push((curve_idx, tx, ty, x0, y0, x1, y1));
            curve_idx += 1;
        }
    }

    if curve_idx == 0 {
        min_x = 0.0;
        min_y = 0.0;
        max_x = 0.0;
        max_y = 0.0;
    }

    let span_x = (max_x - min_x).max(1.0e-5);
    let span_y = (max_y - min_y).max(1.0e-5);

    // Band texture layout (`Rg16Uint`):
    // - Texels 0..(2 * SLUG_BAND_COUNT): band headers [curve_count: u16, list_offset: u16]
    //   (0..8 = horizontal bands, 8..16 = vertical bands)
    // - Texels (2 * SLUG_BAND_COUNT)..: packed curve coords [curve_tx: u16, curve_ty: u16]
    let header_count = SLUG_BAND_COUNT * 2;
    let mut band_texels: Vec<[u16; 2]> = vec![[0u16, 0u16]; header_count];

    // 8 Horizontal bands (0..8), sorted strictly DESCENDING by max_x for early-exit ray termination
    for b in 0..SLUG_BAND_COUNT {
        let by0 = min_y + span_y * (b as f32) / (SLUG_BAND_COUNT as f32) - SLUG_BAND_OVERLAP_EPS;
        let by1 =
            min_y + span_y * ((b + 1) as f32) / (SLUG_BAND_COUNT as f32) + SLUG_BAND_OVERLAP_EPS;
        let mut entries: Vec<(u32, u16, u16, f32)> = Vec::new();
        for &(cid, tx, ty, _x0, y0, x1, y1) in &flat_bounds {
            if (y1 - y0) > 0.0 && y1 >= by0 && y0 <= by1 {
                entries.push((cid, tx, ty, x1));
            }
        }
        entries.sort_by(|a, b_it| b_it.3.total_cmp(&a.3).then_with(|| a.0.cmp(&b_it.0)));
        let list_offset = band_texels.len() as u16;
        let count = entries.len() as u16;
        band_texels[b] = [count, list_offset];
        for (_, tx, ty, _) in entries {
            band_texels.push([tx, ty]);
        }
    }

    // 8 Vertical bands (8..16), sorted strictly DESCENDING by max_y for early-exit ray termination
    for b in 0..SLUG_BAND_COUNT {
        let bx0 = min_x + span_x * (b as f32) / (SLUG_BAND_COUNT as f32) - SLUG_BAND_OVERLAP_EPS;
        let bx1 =
            min_x + span_x * ((b + 1) as f32) / (SLUG_BAND_COUNT as f32) + SLUG_BAND_OVERLAP_EPS;
        let mut entries: Vec<(u32, u16, u16, f32)> = Vec::new();
        for &(cid, tx, ty, x0, _y0, x1, y1) in &flat_bounds {
            if (x1 - x0) > 0.0 && x1 >= bx0 && x0 <= bx1 {
                entries.push((cid, tx, ty, y1));
            }
        }
        entries.sort_by(|a, b_it| b_it.3.total_cmp(&a.3).then_with(|| a.0.cmp(&b_it.0)));
        let list_offset = band_texels.len() as u16;
        let count = entries.len() as u16;
        band_texels[SLUG_BAND_COUNT + b] = [count, list_offset];
        for (_, tx, ty, _) in entries {
            band_texels.push([tx, ty]);
        }
    }

    let curve_tex_height = (curve_texels_f16.len().max(1) as u32).div_ceil(SLUG_TEX_WIDTH);
    let total_curve_texels = (SLUG_TEX_WIDTH * curve_tex_height) as usize;
    curve_texels_f16.resize(total_curve_texels, [0, 0, 0, 0]);
    let mut curve_bytes = Vec::with_capacity(total_curve_texels * 8);
    for t in &curve_texels_f16 {
        for &h in t {
            curve_bytes.extend_from_slice(&h.to_le_bytes());
        }
    }

    let band_tex_height = (band_texels.len().max(1) as u32).div_ceil(SLUG_TEX_WIDTH);
    let total_band_texels = (SLUG_TEX_WIDTH * band_tex_height) as usize;
    band_texels.resize(total_band_texels, [0, 0]);
    let mut band_bytes = Vec::with_capacity(total_band_texels * 4);
    for t in &band_texels {
        band_bytes.extend_from_slice(&t[0].to_le_bytes());
        band_bytes.extend_from_slice(&t[1].to_le_bytes());
    }

    PackedSlugAtlas {
        tex_width: SLUG_TEX_WIDTH,
        curve_tex_height,
        band_tex_height,
        curve_tex_rgba16f_bytes: curve_bytes,
        curves_f16_decoded: curves_decoded,
        band_tex_rg16u_bytes: band_bytes,
        band_texels_rg16u: band_texels,
        band_header_base: 0,
        bbox_em: [min_x, min_y, max_x, max_y],
        curve_count: curve_idx,
    }
}

/// Builds a 4x4 column-major orthographic pixel-to-NDC MVP mapping em-space glyph bbox onto
/// pixel rectangle `[x_px, y_px]` with `font_size_px` scale (y-up em-space -> y-down screen).
pub fn slug_ortho_mvp(
    x_px: f32,
    y_baseline_px: f32,
    font_size_px: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> [[f32; 4]; 4] {
    // screen_x = x_px + em_x * font_size_px
    // screen_y = y_baseline_px - em_y * font_size_px
    // ndc_x = (2 * screen_x / W) - 1
    // ndc_y = 1 - (2 * screen_y / H)
    let sx = 2.0 * font_size_px / viewport_w;
    let sy = 2.0 * font_size_px / viewport_h;
    let tx = (2.0 * x_px / viewport_w) - 1.0;
    let ty = 1.0 - (2.0 * y_baseline_px / viewport_h);
    [
        [sx, 0.0, 0.0, 0.0],
        [0.0, sy, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [tx, ty, 0.0, 1.0],
    ]
}

/// Builds a real 3D perspective 4x4 column-major MVP tilting a glyph plane by `tilt_y_rad`
/// (e.g. `45°` = `FRAC_PI_4`) to stress-test inverse-Jacobian dynamic vertex dilation!
pub fn slug_perspective_tilted_mvp(
    tilt_y_rad: f32,
    distance: f32,
    scale_world: f32,
    viewport_w: f32,
    viewport_h: f32,
) -> [[f32; 4]; 4] {
    let aspect = (viewport_w / viewport_h).max(0.1);
    let f = 1.0 / (core::f32::consts::FRAC_PI_6).tan();
    let cy = tilt_y_rad.cos();
    let sy = tilt_y_rad.sin();
    // Center glyph roughly around em (0.35, 0.35), rotate around Y by tilt_y_rad, push by distance.
    // X_cam = (em_x - 0.35) * scale * cy
    // Y_cam = (em_y - 0.35) * scale
    // Z_cam = distance + (em_x - 0.35) * scale * sy
    // clip = [X_cam * (f / aspect), Y_cam * f, 0.5 * Z_cam, Z_cam]
    let fx = f / aspect;
    let cx = 0.35f32;
    let cy_off = 0.35f32;
    let col0 = [scale_world * cy * fx, 0.0, 0.5 * scale_world * sy, scale_world * sy];
    let col1 = [0.0, scale_world * f, 0.0, 0.0];
    let col2 = [0.0, 0.0, 1.0, 0.0];
    let tx = -cx * scale_world * cy * fx;
    let ty = -cy_off * scale_world * f;
    let tz_w = distance - cx * scale_world * sy;
    let col3 = [tx, ty, 0.5 * tz_w, tz_w];
    [col0, col1, col2, col3]
}

/// Computes exact inverse-Jacobian dynamic vertex dilation (`em_pos + delta_em`) in `det_f64`
/// for a quad corner `(em_x, em_y)` with outward unit normal `(nx, ny)` (`±1`).
/// Guarantees >= `pad_px` screen-space expansion even under strong 3D perspective foreshortening!
#[allow(clippy::too_many_arguments)]
pub fn slug_dilate_vertex_cpu(
    em_x: f64,
    em_y: f64,
    nx: f64,
    ny: f64,
    mvp: &[[f32; 4]; 4],
    viewport_w: f64,
    viewport_h: f64,
    pad_px: f64,
) -> ([f64; 2], [f64; 4]) {
    let m = |col: usize, row: usize| mvp[col][row] as f64;
    let cx = m(0, 0) * em_x + m(1, 0) * em_y + m(3, 0);
    let cy = m(0, 1) * em_x + m(1, 1) * em_y + m(3, 1);
    let cw = (m(0, 3) * em_x + m(1, 3) * em_y + m(3, 3)).max(1.0e-5);

    // Exact screen-pixel Jacobian d(screen_x, screen_y) / d(em_x, em_y) via perspective quotient rule
    let inv_w2 = 1.0 / (cw * cw);
    let dndc_x_du = (cw * m(0, 0) - cx * m(0, 3)) * inv_w2;
    let dndc_x_dv = (cw * m(1, 0) - cx * m(1, 3)) * inv_w2;
    let dndc_y_du = (cw * m(0, 1) - cy * m(0, 3)) * inv_w2;
    let dndc_y_dv = (cw * m(1, 1) - cy * m(1, 3)) * inv_w2;

    let j00 = dndc_x_du * (0.5 * viewport_w);
    let j01 = dndc_x_dv * (0.5 * viewport_w);
    let j10 = dndc_y_du * (0.5 * viewport_h);
    let j11 = dndc_y_dv * (0.5 * viewport_h);

    // Screen-pixel step lengths along u and v axes -> em-space dilation per axis >= pad_px
    let col_u_px = (j00 * j00 + j10 * j10).sqrt().max(1.0e-4);
    let col_v_px = (j01 * j01 + j11 * j11).sqrt().max(1.0e-4);
    let du = nx * (pad_px / col_u_px);
    let dv = ny * (pad_px / col_v_px);

    let ex = em_x + du;
    let ey = em_y + dv;
    let out_clip = [
        m(0, 0) * ex + m(1, 0) * ey + m(3, 0),
        m(0, 1) * ex + m(1, 1) * ey + m(3, 1),
        m(0, 2) * ex + m(1, 2) * ey + m(3, 2),
        m(0, 3) * ex + m(1, 3) * ey + m(3, 3),
    ];
    ([ex, ey], out_clip)
}

/// Evaluates Lengyel's exact horizontal + vertical quadratic Bézier coverage equation in `det_f64`
/// over the packed `Rgba16Float` / `Rg16Uint` atlas at `(em_x, em_y)` with pixel footprint
/// `(pixels_per_em_x, pixels_per_em_y)`.
pub fn eval_slug_coverage_cpu(
    atlas: &PackedSlugAtlas,
    em_x: f64,
    em_y: f64,
    pixels_per_em_x: f64,
    pixels_per_em_y: f64,
) -> f64 {
    if atlas.curve_count == 0 {
        return 0.0;
    }
    let min_x = atlas.bbox_em[0] as f64;
    let min_y = atlas.bbox_em[1] as f64;
    let span_x = ((atlas.bbox_em[2] - atlas.bbox_em[0]) as f64).max(1.0e-5);
    let span_y = ((atlas.bbox_em[3] - atlas.bbox_em[1]) as f64).max(1.0e-5);

    let h_band = (((em_y - min_y) / span_y) * (SLUG_BAND_COUNT as f64))
        .floor()
        .clamp(0.0, (SLUG_BAND_COUNT - 1) as f64) as usize;
    let v_band = (((em_x - min_x) / span_x) * (SLUG_BAND_COUNT as f64))
        .floor()
        .clamp(0.0, (SLUG_BAND_COUNT - 1) as f64) as usize;

    let read_curve = |tx: u16, ty: u16| -> ([f64; 2], [f64; 2], [f64; 2]) {
        let lin0 = (ty as usize) * (atlas.tex_width as usize) + (tx as usize);
        let b0 = lin0 * 8;
        let b1 = (lin0 + 1) * 8;
        let h = |off: usize| -> f64 {
            f16_bits_to_f32(u16::from_le_bytes([
                atlas.curve_tex_rgba16f_bytes[off],
                atlas.curve_tex_rgba16f_bytes[off + 1],
            ])) as f64
        };
        ([h(b0), h(b0 + 2)], [h(b0 + 4), h(b0 + 6)], [h(b1), h(b1 + 2)])
    };

    // Horizontal ray pass (descending max_x early-exit)
    let [h_count, h_off] = atlas.band_texels_rg16u[atlas.band_header_base as usize + h_band];
    let mut xcov = 0.0f64;
    let mut xweight = 0.0f64;
    for i in 0..h_count as usize {
        let [tx, ty] = atlas.band_texels_rg16u[h_off as usize + i];
        let (p0r, p1r, p2r) = read_curve(tx, ty);
        let p0 = [p0r[0] - em_x, p0r[1] - em_y];
        let p1 = [p1r[0] - em_x, p1r[1] - em_y];
        let p2 = [p2r[0] - em_x, p2r[1] - em_y];

        if p0[0].max(p1[0]).max(p2[0]) * pixels_per_em_x < -0.5 {
            break;
        }
        let code = calc_root_code_u32(p0[1], p1[1], p2[1]);
        if code == 0 {
            continue;
        }
        let (t1, t2) = solve_horiz_poly_f64(p0, p1, p2);
        let a_x = p0[0] - 2.0 * p1[0] + p2[0];
        let b_x = p0[0] - p1[0];
        let c_x = p0[0];
        if (code & 1) != 0 {
            let x1 = (a_x * t1 - 2.0 * b_x) * t1 + c_x;
            xcov += (x1 * pixels_per_em_x + 0.5).clamp(0.0, 1.0);
            xweight = xweight.max((1.0 - x1.abs() * pixels_per_em_x * 2.0).clamp(0.0, 1.0));
        }
        if (code & 2) != 0 {
            let x2 = (a_x * t2 - 2.0 * b_x) * t2 + c_x;
            xcov -= (x2 * pixels_per_em_x + 0.5).clamp(0.0, 1.0);
            xweight = xweight.max((1.0 - x2.abs() * pixels_per_em_x * 2.0).clamp(0.0, 1.0));
        }
    }

    // Vertical ray pass (descending max_y early-exit)
    let [v_count, v_off] =
        atlas.band_texels_rg16u[atlas.band_header_base as usize + SLUG_BAND_COUNT + v_band];
    let mut ycov = 0.0f64;
    let mut yweight = 0.0f64;
    for i in 0..v_count as usize {
        let [tx, ty] = atlas.band_texels_rg16u[v_off as usize + i];
        let (p0r, p1r, p2r) = read_curve(tx, ty);
        let p0 = [p0r[0] - em_x, p0r[1] - em_y];
        let p1 = [p1r[0] - em_x, p1r[1] - em_y];
        let p2 = [p2r[0] - em_x, p2r[1] - em_y];

        if p0[1].max(p1[1]).max(p2[1]) * pixels_per_em_y < -0.5 {
            break;
        }
        // Swap (x, y) -> (y, x) for symmetric vertical band evaluation
        let code = calc_root_code_u32(p0[0], p1[0], p2[0]);
        if code == 0 {
            continue;
        }
        let (t1, t2) = solve_horiz_poly_f64([p0[1], p0[0]], [p1[1], p1[0]], [p2[1], p2[0]]);
        let a_y = p0[1] - 2.0 * p1[1] + p2[1];
        let b_y = p0[1] - p1[1];
        let c_y = p0[1];
        if (code & 1) != 0 {
            let y1 = (a_y * t1 - 2.0 * b_y) * t1 + c_y;
            ycov -= (y1 * pixels_per_em_y + 0.5).clamp(0.0, 1.0);
            yweight = yweight.max((1.0 - y1.abs() * pixels_per_em_y * 2.0).clamp(0.0, 1.0));
        }
        if (code & 2) != 0 {
            let y2 = (a_y * t2 - 2.0 * b_y) * t2 + c_y;
            ycov += (y2 * pixels_per_em_y + 0.5).clamp(0.0, 1.0);
            yweight = yweight.max((1.0 - y2.abs() * pixels_per_em_y * 2.0).clamp(0.0, 1.0));
        }
    }

    let d = (xweight + yweight).max(1.0 / 65_536.0);
    let combined = ((xcov * xweight + ycov * yweight).abs() / d).max(xcov.abs().min(ycov.abs()));
    combined.clamp(0.0, 1.0)
}

#[inline]
fn calc_root_code_u32(y0: f64, y1: f64, y2: f64) -> u32 {
    let shift = u32::from(y0 > 0.0) | (u32::from(y1 > 0.0) << 1) | (u32::from(y2 > 0.0) << 2);
    (0x2E74u32 >> (shift * 2)) & 3
}

#[inline]
fn solve_horiz_poly_f64(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2]) -> (f64, f64) {
    let ay = p0[1] - 2.0 * p1[1] + p2[1];
    let by = p0[1] - p1[1];
    let cy = p0[1];
    if ay.abs() < 1.0e-5 {
        let denom = 2.0 * by;
        let t = if denom.abs() < 1.0e-9 { 0.0 } else { cy / denom };
        (t, t)
    } else {
        let disc = (by * by - ay * cy).max(0.0).sqrt();
        ((by - disc) / ay, (by + disc) / ay)
    }
}

/// Deterministic `det_f64` golden CPU reference rasterizer for [`SlugGlyphInstance`] using the
/// exact homography inverse (maps screen pixel center back to em-space + exact screen Jacobian).
pub fn render_slug_reference_cpu(
    atlas: &PackedSlugAtlas,
    inst: &SlugGlyphInstance,
    bg: [u8; 4],
    width: u32,
    height: u32,
) -> SlugRenderOutput {
    let mut rgba8 = vec![0u8; (width as usize) * (height as usize) * 4];
    for px in rgba8.as_chunks_mut::<4>().0 {
        px.copy_from_slice(&bg);
    }

    // Invert 2D planar homography H: [ndc_x * w, ndc_y * w, w]^T = H * [u, v, 1]^T
    let m = |col: usize, row: usize| inst.mvp[col][row] as f64;
    let h = [
        [m(0, 0), m(1, 0), m(3, 0)],
        [m(0, 1), m(1, 1), m(3, 1)],
        [m(0, 3), m(1, 3), m(3, 3)],
    ];
    let Some(h_inv) = invert_3x3_f64(h) else {
        return SlugRenderOutput {
            width,
            height,
            rgba8,
            z_buffer_bytes: 0,
            curve_tex_format: "Rgba16Float",
            band_tex_format: "Rg16Uint",
            curve_count: atlas.curve_count,
        };
    };

    // Compute dilated quad screen-space bounding box to match GPU vertex dilation bounds
    let corners = [
        (inst.bbox_em[0] as f64, inst.bbox_em[1] as f64, -1.0, -1.0),
        (inst.bbox_em[2] as f64, inst.bbox_em[1] as f64, 1.0, -1.0),
        (inst.bbox_em[2] as f64, inst.bbox_em[3] as f64, 1.0, 1.0),
        (inst.bbox_em[0] as f64, inst.bbox_em[3] as f64, -1.0, 1.0),
    ];
    let mut min_sx = f64::INFINITY;
    let mut max_sx = f64::NEG_INFINITY;
    let mut min_sy = f64::INFINITY;
    let mut max_sy = f64::NEG_INFINITY;
    for (ex, ey, nx, ny) in corners {
        let (_, clip) = slug_dilate_vertex_cpu(
            ex,
            ey,
            nx,
            ny,
            &inst.mvp,
            width as f64,
            height as f64,
            1.5,
        );
        if clip[3] > 1.0e-5 {
            let sx = (clip[0] / clip[3] * 0.5 + 0.5) * width as f64;
            let sy = (0.5 - clip[1] / clip[3] * 0.5) * height as f64;
            min_sx = min_sx.min(sx);
            max_sx = max_sx.max(sx);
            min_sy = min_sy.min(sy);
            max_sy = max_sy.max(sy);
        }
    }
    let x0 = (min_sx.floor().max(0.0) as u32).min(width);
    let x1 = (max_sx.ceil().max(0.0) as u32).min(width);
    let y0 = (min_sy.floor().max(0.0) as u32).min(height);
    let y1 = (max_sy.ceil().max(0.0) as u32).min(height);

    let bg_f = [
        bg[0] as f64 / 255.0,
        bg[1] as f64 / 255.0,
        bg[2] as f64 / 255.0,
        bg[3] as f64 / 255.0,
    ];
    let fg_f = [
        inst.color[0] as f64 / 255.0,
        inst.color[1] as f64 / 255.0,
        inst.color[2] as f64 / 255.0,
        inst.color[3] as f64 / 255.0,
    ];

    let map_px_to_em = |px: f64, py: f64| -> Option<(f64, f64)> {
        let ndc_x = (px / width as f64) * 2.0 - 1.0;
        let ndc_y = 1.0 - (py / height as f64) * 2.0;
        let u = h_inv[0][0] * ndc_x + h_inv[0][1] * ndc_y + h_inv[0][2];
        let v = h_inv[1][0] * ndc_x + h_inv[1][1] * ndc_y + h_inv[1][2];
        let w = h_inv[2][0] * ndc_x + h_inv[2][1] * ndc_y + h_inv[2][2];
        if w.abs() < 1.0e-9 {
            None
        } else {
            Some((u / w, v / w))
        }
    };

    for y in y0..y1 {
        let py = y as f64 + 0.5;
        for x in x0..x1 {
            let px = x as f64 + 0.5;
            let Some((eu, ev)) = map_px_to_em(px, py) else {
                continue;
            };
            let (eu_dx, ev_dx) = map_px_to_em(px + 1.0, py).unwrap_or((eu, ev));
            let (eu_dy, ev_dy) = map_px_to_em(px, py + 1.0).unwrap_or((eu, ev));
            let ems_per_px_x = ((eu_dx - eu).abs() + (eu_dy - eu).abs()).max(1.0e-6);
            let ems_per_px_y = ((ev_dx - ev).abs() + (ev_dy - ev).abs()).max(1.0e-6);
            let cov = eval_slug_coverage_cpu(atlas, eu, ev, 1.0 / ems_per_px_x, 1.0 / ems_per_px_y);
            let a = (cov * fg_f[3]).clamp(0.0, 1.0);
            let idx = ((y * width + x) * 4) as usize;
            rgba8[idx] = ((fg_f[0] * a + bg_f[0] * (1.0 - a)).clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba8[idx + 1] =
                ((fg_f[1] * a + bg_f[1] * (1.0 - a)).clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba8[idx + 2] =
                ((fg_f[2] * a + bg_f[2] * (1.0 - a)).clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba8[idx + 3] =
                ((a + bg_f[3] * (1.0 - a)).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    SlugRenderOutput {
        width,
        height,
        rgba8,
        z_buffer_bytes: 0,
        curve_tex_format: "Rgba16Float",
        band_tex_format: "Rg16Uint",
        curve_count: atlas.curve_count,
    }
}

fn invert_3x3_f64(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if det.abs() < 1.0e-14 {
        return None;
    }
    let inv = 1.0 / det;
    Some([
        [
            c00 * inv,
            -(m[0][1] * m[2][2] - m[0][2] * m[2][1]) * inv,
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv,
        ],
        [
            c01 * inv,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv,
            -(m[0][0] * m[1][2] - m[0][2] * m[1][0]) * inv,
        ],
        [
            c02 * inv,
            -(m[0][0] * m[2][1] - m[0][1] * m[2][0]) * inv,
            (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv,
        ],
    ])
}

/// Computes Peak Signal-to-Noise Ratio (PSNR, dB) between two identical-size RGBA8 frames
/// (`100.0` dB when MSE == 0).
pub fn compute_psnr_db(a: &[u8], b: &[u8]) -> f64 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut sum_sq = 0.0f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let d = (x as f64) - (y as f64);
        sum_sq += d * d;
    }
    let mse = sum_sq / (a.len() as f64);
    if mse <= 1.0e-12 {
        100.0
    } else {
        10.0 * ((255.0 * 255.0) / mse).log10()
    }
}

/// Public-Domain Eric Lengyel Slug WGSL Shader (`MIT OR Apache-2.0`; U.S. Patent 10,373,352
/// disclaimed to the public domain via USPTO Form SB/43, March 17, 2026).
/// - Vertex shader: Exact inverse-Jacobian dynamic vertex dilation (perspective-safe!).
/// - Fragment shader: Exact quadratic Bézier winding root solver over `Rgba16Float` curve texture
///   and descending-sorted `Rg16Uint` 8H + 8V acceleration bands (`depth_stencil: None`, `0 B` Z-buf).
#[cfg(feature = "native-window")]
pub const SLUG_WGSL: &str = r#"
// Public-Domain Eric Lengyel Slug Analytical GPU Quadratic Bezier Shader (WGSL Port)
// Credit: Eric Lengyel (U.S. Patent 10,373,352 disclaimed to public domain 2026-03-17, Form SB/43)
// VectorUX Clean-Room Implementation — Dual-Licensed MIT OR Apache-2.0 — 0 B Z-Buffer

struct SlugUniforms {
    mvp_c0        : vec4<f32>,
    mvp_c1        : vec4<f32>,
    mvp_c2        : vec4<f32>,
    mvp_c3        : vec4<f32>,
    bbox_em       : vec4<f32>, // (min_x, min_y, max_x, max_y)
    viewport_meta : vec4<f32>, // (vp_w, vp_h, band_header_base, tex_width)
    fg_color      : vec4<f32>, // straight sRGB [0..1]
};

@group(0) @binding(0) var<uniform> u : SlugUniforms;
@group(0) @binding(1) var curve_tex : texture_2d<f32>;
@group(0) @binding(2) var band_tex  : texture_2d<u32>;

struct VsOut {
    @builtin(position) clip_pos : vec4<f32>,
    @location(0) em_pos         : vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid : u32) -> VsOut {
    // 2 triangles covering glyph em-space bounding box with outward corner normals
    var corners = array<vec4<f32>, 6>(
        vec4<f32>(0.0, 0.0, -1.0, -1.0),
        vec4<f32>(1.0, 0.0,  1.0, -1.0),
        vec4<f32>(1.0, 1.0,  1.0,  1.0),
        vec4<f32>(0.0, 0.0, -1.0, -1.0),
        vec4<f32>(1.0, 1.0,  1.0,  1.0),
        vec4<f32>(0.0, 1.0, -1.0,  1.0),
    );
    let c = corners[vid];
    let em_x = mix(u.bbox_em.x, u.bbox_em.z, c.x);
    let em_y = mix(u.bbox_em.y, u.bbox_em.w, c.y);
    let nx = c.z;
    let ny = c.w;

    // Exact inverse-Jacobian dynamic vertex dilation (perspective quotient rule!)
    let clip0 = u.mvp_c0 * em_x + u.mvp_c1 * em_y + u.mvp_c3;
    let cw = max(clip0.w, 1e-5);
    let inv_w2 = 1.0 / (cw * cw);
    let dndc_x_du = (cw * u.mvp_c0.x - clip0.x * u.mvp_c0.w) * inv_w2;
    let dndc_x_dv = (cw * u.mvp_c1.x - clip0.x * u.mvp_c1.w) * inv_w2;
    let dndc_y_du = (cw * u.mvp_c0.y - clip0.y * u.mvp_c0.w) * inv_w2;
    let dndc_y_dv = (cw * u.mvp_c1.y - clip0.y * u.mvp_c1.w) * inv_w2;

    let j00 = dndc_x_du * (0.5 * u.viewport_meta.x);
    let j01 = dndc_x_dv * (0.5 * u.viewport_meta.x);
    let j10 = dndc_y_du * (0.5 * u.viewport_meta.y);
    let j11 = dndc_y_dv * (0.5 * u.viewport_meta.y);

    let col_u_px = max(length(vec2<f32>(j00, j10)), 1e-4);
    let col_v_px = max(length(vec2<f32>(j01, j11)), 1e-4);
    let pad_px = 1.5;
    let dil_em = vec2<f32>(em_x + nx * (pad_px / col_u_px), em_y + ny * (pad_px / col_v_px));

    var out : VsOut;
    out.clip_pos = u.mvp_c0 * dil_em.x + u.mvp_c1 * dil_em.y + u.mvp_c3;
    out.em_pos = dil_em;
    return out;
}

fn calc_root_code(y0 : f32, y1 : f32, y2 : f32) -> u32 {
    let shift = select(0u, 1u, y0 > 0.0) | select(0u, 2u, y1 > 0.0) | select(0u, 4u, y2 > 0.0);
    return (0x2E74u >> (shift * 2u)) & 3u;
}

fn solve_horiz_poly(p0 : vec2<f32>, p1 : vec2<f32>, p2 : vec2<f32>) -> vec2<f32> {
    let ay = p0.y - 2.0 * p1.y + p2.y;
    let by = p0.y - p1.y;
    let cy = p0.y;
    if (abs(ay) < 1e-5) {
        let denom = 2.0 * by;
        let t = select(0.0, cy / denom, abs(denom) >= 1e-9);
        return vec2<f32>(t, t);
    }
    let disc = sqrt(max(by * by - ay * cy, 0.0));
    return vec2<f32>((by - disc) / ay, (by + disc) / ay);
}

fn load_band_texel(linear_idx : u32, tex_w : u32) -> vec2<u32> {
    let bx = i32(linear_idx % tex_w);
    let by = i32(linear_idx / tex_w);
    return textureLoad(band_tex, vec2<i32>(bx, by), 0).xy;
}

@fragment
fn fs_main(in : VsOut) -> @location(0) vec4<f32> {
    let em = in.em_pos;
    // Exact screen-space em footprint via hardware quad derivatives (fwidth)
    let ems_per_pixel = max(fwidth(em), vec2<f32>(1e-6));
    let pixels_per_em = 1.0 / ems_per_pixel;

    let min_x = u.bbox_em.x;
    let min_y = u.bbox_em.y;
    let span_x = max(u.bbox_em.z - min_x, 1e-5);
    let span_y = max(u.bbox_em.w - min_y, 1e-5);
    let band_base = u32(u.viewport_meta.z + 0.5);
    let tex_w = u32(u.viewport_meta.w + 0.5);

    let h_band = u32(clamp(floor(((em.y - min_y) / span_y) * 8.0), 0.0, 7.0));
    let v_band = u32(clamp(floor(((em.x - min_x) / span_x) * 8.0), 0.0, 7.0));

    // Horizontal ray pass (descending max_x early-exit)
    let h_hdr = load_band_texel(band_base + h_band, tex_w);
    var xcov : f32 = 0.0;
    var xweight : f32 = 0.0;
    for (var i : u32 = 0u; i < h_hdr.x; i = i + 1u) {
        let loc = load_band_texel(h_hdr.y + i, tex_w);
        let c01 = textureLoad(curve_tex, vec2<i32>(i32(loc.x), i32(loc.y)), 0);
        let c2  = textureLoad(curve_tex, vec2<i32>(i32(loc.x) + 1, i32(loc.y)), 0);
        let p0 = c01.xy - em;
        let p1 = c01.zw - em;
        let p2 = c2.xy - em;

        if (max(max(p0.x, p1.x), p2.x) * pixels_per_em.x < -0.5) {
            break;
        }
        let code = calc_root_code(p0.y, p1.y, p2.y);
        if (code == 0u) {
            continue;
        }
        let roots = solve_horiz_poly(p0, p1, p2);
        let ax = p0.x - 2.0 * p1.x + p2.x;
        let bx = p0.x - p1.x;
        let cx = p0.x;
        if ((code & 1u) != 0u) {
            let x1 = (ax * roots.x - 2.0 * bx) * roots.x + cx;
            xcov += clamp(x1 * pixels_per_em.x + 0.5, 0.0, 1.0);
            xweight = max(xweight, clamp(1.0 - abs(x1) * pixels_per_em.x * 2.0, 0.0, 1.0));
        }
        if ((code & 2u) != 0u) {
            let x2 = (ax * roots.y - 2.0 * bx) * roots.y + cx;
            xcov -= clamp(x2 * pixels_per_em.x + 0.5, 0.0, 1.0);
            xweight = max(xweight, clamp(1.0 - abs(x2) * pixels_per_em.x * 2.0, 0.0, 1.0));
        }
    }

    // Vertical ray pass (descending max_y early-exit)
    let v_hdr = load_band_texel(band_base + 8u + v_band, tex_w);
    var ycov : f32 = 0.0;
    var yweight : f32 = 0.0;
    for (var i : u32 = 0u; i < v_hdr.x; i = i + 1u) {
        let loc = load_band_texel(v_hdr.y + i, tex_w);
        let c01 = textureLoad(curve_tex, vec2<i32>(i32(loc.x), i32(loc.y)), 0);
        let c2  = textureLoad(curve_tex, vec2<i32>(i32(loc.x) + 1, i32(loc.y)), 0);
        let p0 = c01.xy - em;
        let p1 = c01.zw - em;
        let p2 = c2.xy - em;

        if (max(max(p0.y, p1.y), p2.y) * pixels_per_em.y < -0.5) {
            break;
        }
        let code = calc_root_code(p0.x, p1.x, p2.x);
        if (code == 0u) {
            continue;
        }
        let roots = solve_horiz_poly(p0.yx, p1.yx, p2.yx);
        let ay = p0.y - 2.0 * p1.y + p2.y;
        let by = p0.y - p1.y;
        let cy = p0.y;
        if ((code & 1u) != 0u) {
            let y1 = (ay * roots.x - 2.0 * by) * roots.x + cy;
            ycov -= clamp(y1 * pixels_per_em.y + 0.5, 0.0, 1.0);
            yweight = max(yweight, clamp(1.0 - abs(y1) * pixels_per_em.y * 2.0, 0.0, 1.0));
        }
        if ((code & 2u) != 0u) {
            let y2 = (ay * roots.y - 2.0 * by) * roots.y + cy;
            ycov += clamp(y2 * pixels_per_em.y + 0.5, 0.0, 1.0);
            yweight = max(yweight, clamp(1.0 - abs(y2) * pixels_per_em.y * 2.0, 0.0, 1.0));
        }
    }

    let d = max(xweight + yweight, 1.0 / 65536.0);
    let cov = clamp(max(abs(xcov * xweight + ycov * yweight) / d, min(abs(xcov), abs(ycov))), 0.0, 1.0);
    let a = clamp(cov * u.fg_color.a, 0.0, 1.0);
    return vec4<f32>(u.fg_color.rgb, a);
}
"#;

/// Native `wgpu 30` Eric Lengyel Slug Analytical Quadratic Bézier Renderer (`0 B` Z-buffer).
#[cfg(feature = "native-window")]
pub struct SlugWgpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
}

#[cfg(feature = "native-window")]
impl SlugWgpuRenderer {
    /// Initializes using [`crate::gpu_cache::SharedOffscreenGpu`] and records SHA-256 into
    /// [`crate::gpu_cache::ShaderManifestCache`].
    pub fn new_shared() -> Result<Self, String> {
        let (device, queue, _, _, _) = crate::gpu_cache::SharedOffscreenGpu::device_and_queue(None)?;
        let _ = crate::gpu_cache::SharedOffscreenGpu::register_shader_validated(
            "lengyel_slug_wgsl",
            SLUG_WGSL,
            3,
            None,
        );
        Self::new_for_device(device, queue)
    }

    pub fn new_for_device(device: wgpu::Device, queue: wgpu::Queue) -> Result<Self, String> {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vux-lengyel-slug-wgsl"),
            source: wgpu::ShaderSource::Wgsl(SLUG_WGSL.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vux-slug-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vux-slug-pipeline-layout"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vux-slug-pipeline-zero-z"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self {
            device,
            queue,
            pipeline,
            bgl,
        })
    }

    /// Renders a packed [`PackedSlugAtlas`] + [`SlugGlyphInstance`] headlessly on `wgpu 30`
    /// (`Rgba16Float` curve texture, `Rg16Uint` band texture, `depth_stencil: None`, `0 B` Z-buffer).
    pub fn render_offscreen(
        &self,
        atlas: &PackedSlugAtlas,
        inst: &SlugGlyphInstance,
        bg: [u8; 4],
        width: u32,
        height: u32,
    ) -> Result<SlugRenderOutput, String> {
        if width < 1 || height < 1 || width > 8192 || height > 8192 {
            return Err(format!("invalid Slug viewport {width}x{height}"));
        }

        let curve_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vux-slug-curves-rgba16f"),
            size: wgpu::Extent3d {
                width: atlas.tex_width,
                height: atlas.curve_tex_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &curve_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.curve_tex_rgba16f_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.tex_width * 8),
                rows_per_image: Some(atlas.curve_tex_height),
            },
            wgpu::Extent3d {
                width: atlas.tex_width,
                height: atlas.curve_tex_height,
                depth_or_array_layers: 1,
            },
        );

        let band_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vux-slug-bands-rg16u"),
            size: wgpu::Extent3d {
                width: atlas.tex_width,
                height: atlas.band_tex_height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg16Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &band_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.band_tex_rg16u_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas.tex_width * 4),
                rows_per_image: Some(atlas.band_tex_height),
            },
            wgpu::Extent3d {
                width: atlas.tex_width,
                height: atlas.band_tex_height,
                depth_or_array_layers: 1,
            },
        );

        let mut u_bytes = Vec::with_capacity(28 * 4);
        for col in &inst.mvp {
            for &v in col {
                u_bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        for v in inst.bbox_em {
            u_bytes.extend_from_slice(&v.to_le_bytes());
        }
        for v in [
            width as f32,
            height as f32,
            atlas.band_header_base as f32,
            atlas.tex_width as f32,
        ] {
            u_bytes.extend_from_slice(&v.to_le_bytes());
        }
        for c in inst.color {
            u_bytes.extend_from_slice(&(c as f32 / 255.0).to_le_bytes());
        }

        let u_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vux-slug-uniforms"),
            size: u_bytes.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: true,
        });
        u_buf
            .slice(..)
            .get_mapped_range_mut()
            .map_err(|e| format!("slug uniform map failed: {e:?}"))?
            .copy_from_slice(&u_bytes);
        u_buf.unmap();

        let curve_view = curve_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let band_view = band_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bg_bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vux-slug-bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: u_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&curve_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&band_view),
                },
            ],
        });

        let target_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vux-slug-target-rgba8"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("vux-slug-enc"),
            });
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("vux-slug-pass-zero-z"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: bg[0] as f64 / 255.0,
                            g: bg[1] as f64 / 255.0,
                            b: bg[2] as f64 / 255.0,
                            a: bg[3] as f64 / 255.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.pipeline);
            rpass.set_bind_group(0, &bg_bind, &[]);
            rpass.draw(0..6, 0..1);
        }

        let rgba8 = crate::vector_feather::readback_rgba8_texture(
            &self.device,
            &self.queue,
            encoder,
            &target_tex,
            width,
            height,
        )?;
        Ok(SlugRenderOutput {
            width,
            height,
            rgba8,
            z_buffer_bytes: 0,
            curve_tex_format: "Rgba16Float",
            band_tex_format: "Rg16Uint",
            curve_count: atlas.curve_count,
        })
    }
}
