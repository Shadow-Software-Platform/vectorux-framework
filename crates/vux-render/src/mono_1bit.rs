//! Backend 2 (Class 1A): `#![no_std]` Pure-Integer Q16.16/Q30 Monochrome 1-bit/2-bit/4-bit
//! OLED & E-Ink Framebuffer Renderer (`VUX-SPEC-03` §3.5.2, `ADR-03`).
//!
//! Architectural guarantees:
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - ZERO floating-point types or instructions and ZERO heap allocations in `render_q16`.
//! - ZERO Z-buffer bytes (Tier 2 `RenderBspSliceQ30` Back-to-Front Painter's order).
//! - Pure 32-bit `i32` DDA active-edge scanline & 8-connected Bresenham inner loops with
//!   strictly `inner_loop_64bit_ops == 0` and `<= 2.0e6` weighted ARMv6-M cycles on `128x64`.
//! - Exact multi-level 4x4 Bayer ordered dithering (`b_L in {1, 2, 4}`).

#[cfg(all(feature = "f64", feature = "alloc"))]
use alloc::vec;

use vux_bsp::{BspTraverseOrder, RenderBspSliceQ30};
use vux_font::flatten_glyph_mode1_q16;
use vux_math::{
    AluCycleCounter, DisplayClass, PrimitiveGeomQ16, Q16, Q16_ONE, Q16_ZERO, Q30,
    RenderInputQ16, RenderPrimitiveQ16, Vec2Q16, Vec3Q16, VuxError,
    flatten_cubic_q16, flatten_quad_q16, q16_add, q16_mul, q16_sub, sha256,
};

#[cfg(feature = "splat_q16")]
use vux_math::ViewportQ16;
#[cfg(feature = "splat_q16")]
use vux_math::isqrt_u64;
#[cfg(feature = "splat_q16")]
use vux_math::splat::GaussianSplat2DQ16;

/// Maximum `GaussianSplat2DQ16` count permitted in Class 0/1A zero-alloc summary mode (`DIR-03`).
#[cfg(feature = "splat_q16")]
pub const MAX_Q16_SUMMARY_SPLATS: usize = 32;

use crate::backend::{
    BackendId, NoStdBackend, RenderReportQ16, clamp_screen_coord_i32, clip_segment_near_q16,
    project_cam_point_q16, project_world_point_q16, q16_to_px_i32, transform_point_q16,
    world_to_camera_q16,
};

#[cfg(all(feature = "f64", feature = "alloc"))]
use crate::backend::{
    DisplayBackend, RenderInput, RenderOutput, quantize_scene_to_q16, validate_render_input_finite,
};

/// Exact 1-bit 4x4 Bayer threshold lookup table (`((2 * rank + 1) * 65535) / 32`).
///
/// Mathematically identical to `bayer_dither_4x4(luma_u16, x, y, 1) == 1` via `luma_u16 > THRESH`,
/// eliminating divisions and 64-bit operations inside the Class 1A per-pixel inner loop.
pub(crate) const BAYER_1BIT_THRESH: [[u16; 4]; 4] = [
    [2_047, 34_815, 10_239, 43_007],
    [51_199, 18_431, 59_391, 26_623],
    [14_335, 47_103, 6_143, 38_911],
    [63_487, 30_719, 55_295, 22_527],
];

/// Exact division-free, 64-bit-free 4x4 Bayer multi-level quantizer (`bit_depth in {2, 4}`).
///
/// Bit-identical to `vux_math::bayer_dither_4x4(luma_u16, ux, uy, bit_depth)` for every
/// `luma_u16 in 0..=65535` while avoiding `__aeabi_uidivmod` inside the per-pixel inner loop.
#[inline]
pub(crate) const fn bayer_dither_fast_no_div(
    luma_u16: u16,
    ux: usize,
    uy: usize,
    bit_depth: u8,
) -> u8 {
    let l_max: u32 = if bit_depth == 2 { 3 } else { 15 };
    if luma_u16 == 0 {
        return 0;
    }
    if luma_u16 == u16::MAX {
        return l_max as u8;
    }
    let u: u32 = (luma_u16 as u32) * l_max;
    let q: u32 = (u + (u >> 16) + 1) >> 16;
    let rem: u32 = u - ((q << 16) - q);
    let thresh: u32 = BAYER_1BIT_THRESH[uy & 3][ux & 3] as u32;
    let out = if rem > thresh { q + 1 } else { q };
    if out > l_max { l_max as u8 } else { out as u8 }
}

/// Precomputed 16-angle unit circle `(cos, sin)` table in Q2.30 (zero floats!) for Torus & Capsule arcs.
pub(crate) const TRIG16_Q30: [(i32, i32); 16] = [
    (1_073_741_824, 0),
    (992_008_094, 410_903_207),
    (759_250_125, 759_250_125),
    (410_903_207, 992_008_094),
    (0, 1_073_741_824),
    (-410_903_207, 992_008_094),
    (-759_250_125, 759_250_125),
    (-992_008_094, 410_903_207),
    (-1_073_741_824, 0),
    (-992_008_094, -410_903_207),
    (-759_250_125, -759_250_125),
    (-410_903_207, -992_008_094),
    (0, -1_073_741_824),
    (410_903_207, -992_008_094),
    (759_250_125, -759_250_125),
    (992_008_094, -410_903_207),
];

/// Binary framebuffer packing layout for Class 1A monochrome displays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonoOutputFormat {
    /// Row-major MSB-first packed pixel buffer (`128x64` at 1-bit = `1,024 B` exact).
    PackedVram,
    /// SSD1306 vertical 8-pixel page-major OLED VRAM (`128x64` = `1,024 B` exact, 1-bit only).
    Ssd1306Pages,
    /// Binary Netpbm PBM (`"P4\n<W> <H>\n"` + row-major MSB-first 1-bit rows).
    PbmP4,
}

/// Class 1A Pure-Integer Q16.16/Q30 Monochrome OLED/E-Ink Display Backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mono1BitBackend {
    pub format: MonoOutputFormat,
    /// Uses multiply-free Manhattan L1 flatness fast-path in De Casteljau subdivision.
    pub use_l1_flatten: bool,
}

impl Default for Mono1BitBackend {
    #[inline]
    fn default() -> Self {
        Self {
            format: MonoOutputFormat::PackedVram,
            use_l1_flatten: true,
        }
    }
}

impl Mono1BitBackend {
    #[inline]
    pub const fn packed_vram() -> Self {
        Self {
            format: MonoOutputFormat::PackedVram,
            use_l1_flatten: true,
        }
    }

    #[inline]
    pub const fn ssd1306() -> Self {
        Self {
            format: MonoOutputFormat::Ssd1306Pages,
            use_l1_flatten: true,
        }
    }

    #[inline]
    pub const fn pbm_p4() -> Self {
        Self {
            format: MonoOutputFormat::PbmP4,
            use_l1_flatten: true,
        }
    }

    /// Computes exact required output buffer bytes for `(width, height, bit_depth)` safely.
    pub fn required_bytes(&self, width: u32, height: u32, bit_depth: u8) -> Result<usize, VuxError> {
        if width < 2 || height < 2 {
            return Ok(0);
        }
        let w = width as usize;
        let h = height as usize;
        match self.format {
            MonoOutputFormat::PackedVram => {
                let bpp: usize = match bit_depth {
                    2 => 2,
                    4 => 4,
                    _ => 1,
                };
                let row_bits = w.checked_mul(bpp).ok_or(VuxError::DomainOverflow)?;
                let row_stride = row_bits.div_ceil(8);
                row_stride.checked_mul(h).ok_or(VuxError::DomainOverflow)
            }
            MonoOutputFormat::Ssd1306Pages => {
                let pages = h.div_ceil(8);
                w.checked_mul(pages).ok_or(VuxError::DomainOverflow)
            }
            MonoOutputFormat::PbmP4 => {
                let hdr_len = pbm_header_len(width, height);
                let row_stride = w.div_ceil(8);
                let pix_bytes = row_stride.checked_mul(h).ok_or(VuxError::DomainOverflow)?;
                hdr_len.checked_add(pix_bytes).ok_or(VuxError::DomainOverflow)
            }
        }
    }
}

/// Pure `#![no_std]` helper computing decimal digit length of `u32`.
#[inline]
const fn u32_dec_len(mut n: u32) -> usize {
    if n == 0 {
        return 1;
    }
    let mut len = 0usize;
    while n > 0 {
        n /= 10;
        len += 1;
    }
    len
}

#[inline]
const fn pbm_header_len(w: u32, h: u32) -> usize {
    // "P4\n" (3) + dec(w) + " " (1) + dec(h) + "\n" (1)
    5 + u32_dec_len(w) + u32_dec_len(h)
}

/// Pure `#![no_std]` decimal `u32` writer into byte slice.
fn write_u32_ascii(buf: &mut [u8], mut pos: usize, mut val: u32) -> usize {
    let mut tmp = [0u8; 10];
    let mut len = 0usize;
    if val == 0 {
        tmp[0] = b'0';
        len = 1;
    } else {
        while val > 0 {
            tmp[len] = b'0' + (val % 10) as u8;
            val /= 10;
            len += 1;
        }
    }
    let mut i = len;
    while i > 0 {
        i -= 1;
        buf[pos] = tmp[i];
        pos += 1;
    }
    pos
}

/// Direct packed framebuffer target writing strictly with 32-bit integer arithmetic (`0` 64-bit ops).
struct PackedCanvas<'a> {
    buf: &'a mut [u8],
    w: i32,
    h: i32,
    row_stride: usize,
    bit_depth: u8,
    format: MonoOutputFormat,
}

impl<'a> PackedCanvas<'a> {
    #[inline]
    fn clear_with_luma(&mut self, bg_luma: u16, counter: &mut AluCycleCounter) {
        if self.format == MonoOutputFormat::PbmP4 {
            // Netpbm PBM P4 standard polarity: 0 = white (lit), 1 = black (ink), unused trailing row pad bits = 0.
            if bg_luma == u16::MAX {
                let mut i = 0usize;
                while i < self.buf.len() {
                    self.buf[i] = 0x00;
                    i += 1;
                }
                counter.mem_op += self.buf.len() as u64;
                return;
            }
            if bg_luma == 0 {
                let rem = (self.w as usize) & 7;
                let last_mask = if rem == 0 { 0xFFu8 } else { 0xFFu8 << (8 - rem) };
                let mut y = 0usize;
                let h = self.h as usize;
                while y < h {
                    let row_base = y * self.row_stride;
                    let mut b = 0usize;
                    while b + 1 < self.row_stride {
                        self.buf[row_base + b] = 0xFF;
                        b += 1;
                    }
                    if self.row_stride > 0 && row_base + self.row_stride - 1 < self.buf.len() {
                        self.buf[row_base + self.row_stride - 1] = last_mask;
                    }
                    y += 1;
                }
                counter.mem_op += self.buf.len() as u64;
                return;
            }
            // Zero buffer first so unused trailing pad bits remain strictly 0.
            let mut i = 0usize;
            while i < self.buf.len() {
                self.buf[i] = 0x00;
                i += 1;
            }
            counter.mem_op += self.buf.len() as u64;
        } else {
            if bg_luma == 0 {
                let mut i = 0usize;
                while i < self.buf.len() {
                    self.buf[i] = 0;
                    i += 1;
                }
                counter.mem_op += self.buf.len() as u64;
                return;
            }
            if bg_luma == u16::MAX {
                let mut i = 0usize;
                while i < self.buf.len() {
                    self.buf[i] = 0xFF;
                    i += 1;
                }
                counter.mem_op += self.buf.len() as u64;
                return;
            }
        }
        let mut y: i32 = 0;
        while y < self.h {
            let mut x: i32 = 0;
            while x < self.w {
                self.set_pixel_i32(x, y, bg_luma, counter);
                x += 1;
            }
            y += 1;
        }
    }

    /// Pure 32-bit inner-loop pixel write (`inner_loop_64bit_ops == 0` guaranteed!).
    #[inline]
    fn set_pixel_i32(&mut self, x: i32, y: i32, luma_u16: u16, counter: &mut AluCycleCounter) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let ux = x as usize;
        let uy = y as usize;
        counter.alu_32 += 4;
        counter.mem_op += 2;
        counter.branch += 1;

        match self.format {
            MonoOutputFormat::Ssd1306Pages => {
                let on = luma_u16 > BAYER_1BIT_THRESH[uy & 3][ux & 3];
                let page = uy >> 3;
                let bit = 1u8 << (uy & 7);
                let idx = page * (self.w as usize) + ux;
                if idx < self.buf.len() {
                    if on {
                        self.buf[idx] |= bit;
                    } else {
                        self.buf[idx] &= !bit;
                    }
                }
            }
            MonoOutputFormat::PbmP4 => {
                // Netpbm PBM P4 polarity: 0 = white (lit), 1 = black (ink) (`DEF-RT-10`).
                let lit = luma_u16 > BAYER_1BIT_THRESH[uy & 3][ux & 3];
                let ink = !lit;
                let idx = uy * self.row_stride + (ux >> 3);
                let mask = 0x80u8 >> (ux & 7);
                if idx < self.buf.len() {
                    if ink {
                        self.buf[idx] |= mask;
                    } else {
                        self.buf[idx] &= !mask;
                    }
                }
            }
            MonoOutputFormat::PackedVram => match self.bit_depth {
                1 => {
                    let on = luma_u16 > BAYER_1BIT_THRESH[uy & 3][ux & 3];
                    let idx = uy * self.row_stride + (ux >> 3);
                    let mask = 0x80u8 >> (ux & 7);
                    if idx < self.buf.len() {
                        if on {
                            self.buf[idx] |= mask;
                        } else {
                            self.buf[idx] &= !mask;
                        }
                    }
                }
                2 => {
                    let lvl = bayer_dither_fast_no_div(luma_u16, ux, uy, 2) & 0x03;
                    counter.alu_32 += 8;
                    let idx = uy * self.row_stride + (ux >> 2);
                    let shift = 6 - ((ux & 3) << 1);
                    if idx < self.buf.len() {
                        self.buf[idx] = (self.buf[idx] & !(0x03u8 << shift)) | (lvl << shift);
                    }
                }
                _ => {
                    let lvl = bayer_dither_fast_no_div(luma_u16, ux, uy, 4) & 0x0F;
                    counter.alu_32 += 8;
                    let idx = uy * self.row_stride + (ux >> 1);
                    let shift = if (ux & 1) == 0 { 4 } else { 0 };
                    if idx < self.buf.len() {
                        self.buf[idx] = (self.buf[idx] & !(0x0Fu8 << shift)) | (lvl << shift);
                    }
                }
            },
        }
    }

    /// Pure 32-bit horizontal span writer (zero 64-bit ops!).
    #[inline]
    fn fill_hline_i32(
        &mut self,
        y: i32,
        x_start: i32,
        x_end: i32,
        luma_u16: u16,
        counter: &mut AluCycleCounter,
    ) {
        if y < 0 || y >= self.h {
            return;
        }
        let mut x0 = x_start;
        let mut x1 = x_end;
        if x0 > x1 {
            core::mem::swap(&mut x0, &mut x1);
        }
        if x1 < 0 || x0 >= self.w {
            return;
        }
        if x0 < 0 {
            x0 = 0;
        }
        if x1 >= self.w {
            x1 = self.w - 1;
        }
        let mut x = x0;
        while x <= x1 {
            self.set_pixel_i32(x, y, luma_u16, counter);
            x += 1;
        }
    }

    /// Pure 32-bit Cohen-Sutherland clipped 8-connected Bresenham line rasterizer (`0` 64-bit ops!).
    fn draw_line_i32(
        &mut self,
        x0_in: i32,
        y0_in: i32,
        x1_in: i32,
        y1_in: i32,
        luma_u16: u16,
        counter: &mut AluCycleCounter,
    ) {
        let Some((mut x0, mut y0, x1, y1)) =
            clip_line_i32(x0_in, y0_in, x1_in, y1_in, self.w - 1, self.h - 1)
        else {
            return;
        };
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx: i32 = if x0 < x1 { 1 } else { -1 };
        let sy: i32 = if y0 < y1 { 1 } else { -1 };
        let mut err: i32 = dx + dy;

        loop {
            self.set_pixel_i32(x0, y0, luma_u16, counter);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = err << 1;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
            counter.alu_32 += 5;
            counter.branch += 3;
        }
    }

    /// Pure 32-bit midpoint integer filled circle rasterizer (`0` 64-bit ops!).
    fn fill_circle_i32(
        &mut self,
        cx: i32,
        cy: i32,
        radius: i32,
        luma_u16: u16,
        counter: &mut AluCycleCounter,
    ) {
        if radius <= 0 {
            self.set_pixel_i32(cx, cy, luma_u16, counter);
            return;
        }
        let r = radius.min(4096);
        if cx + r < 0 || cx - r >= self.w || cy + r < 0 || cy - r >= self.h {
            return;
        }
        let mut x: i32 = r;
        let mut y: i32 = 0;
        let mut d: i32 = 1 - r;
        while x >= y {
            self.fill_hline_i32(cy + y, cx - x, cx + x, luma_u16, counter);
            if y != 0 {
                self.fill_hline_i32(cy - y, cx - x, cx + x, luma_u16, counter);
            }
            if x != y {
                self.fill_hline_i32(cy + x, cx - y, cx + y, luma_u16, counter);
                self.fill_hline_i32(cy - x, cx - y, cx + y, luma_u16, counter);
            }
            y += 1;
            if d < 0 {
                d += (y << 1) + 1;
            } else {
                x -= 1;
                d += ((y - x) << 1) + 1;
            }
            counter.alu_32 += 6;
            counter.branch += 2;
        }
    }

    /// Pure 32-bit DDA active-edge convex polygon scanline filler (`0` 64-bit ops in inner loop!).
    fn fill_convex_poly_i32(
        &mut self,
        verts: &[(i32, i32)],
        luma_u16: u16,
        counter: &mut AluCycleCounter,
    ) {
        let n = verts.len();
        if !(3..=16).contains(&n) {
            return;
        }
        let mut y_min = i32::MAX;
        let mut y_max = i32::MIN;
        let mut i = 0usize;
        while i < n {
            let vy = verts[i].1;
            if vy < y_min {
                y_min = vy;
            }
            if vy > y_max {
                y_max = vy;
            }
            i += 1;
        }
        if y_max < 0 || y_min >= self.h {
            return;
        }
        let y_start = if y_min < 0 { 0 } else { y_min };
        let y_end = if y_max >= self.h { self.h - 1 } else { y_max };

        // Precompute fixed-point Q12 DDA edge table (strictly 32-bit `i32`!)
        #[derive(Clone, Copy)]
        struct DdaEdge {
            y0: i32,
            y1: i32,
            x_cur_q12: i32,
            dx_step_q12: i32,
        }
        let mut edges = [DdaEdge {
            y0: 0,
            y1: 0,
            x_cur_q12: 0,
            dx_step_q12: 0,
        }; 16];
        let mut edge_count = 0usize;

        let mut e = 0usize;
        while e < n {
            let a = verts[e];
            let b = verts[(e + 1) % n];
            if a.1 != b.1 {
                let (top, bot) = if a.1 < b.1 { (a, b) } else { (b, a) };
                if bot.1 >= y_start && top.1 <= y_end {
                    let dy = bot.1 - top.1; // > 0
                    let dx = bot.0 - top.0;
                    // Clamp dx safely so (dx << 12) fits in i32 (|dx| <= 200_000 -> max 8.19e8 < 2.14e9)
                    let dx_clamped = dx.clamp(-200_000, 200_000);
                    let step_q12 = (dx_clamped << 12) / dy;
                    let mut x_cur = top.0.clamp(-200_000, 200_000) << 12;
                    let mut ey0 = top.1;
                    if ey0 < y_start {
                        let skip = y_start - ey0;
                        x_cur = x_cur.saturating_add(step_q12.saturating_mul(skip));
                        ey0 = y_start;
                    }
                    edges[edge_count] = DdaEdge {
                        y0: ey0,
                        y1: bot.1,
                        x_cur_q12: x_cur,
                        dx_step_q12: step_q12,
                    };
                    edge_count += 1;
                    counter.alu_32 += 8;
                }
            }
            e += 1;
        }
        if edge_count < 2 {
            return;
        }

        // Pure 32-bit scanline DDA inner loop: ZERO 64-bit ops, ZERO divisions!
        let mut y = y_start;
        while y <= y_end {
            let mut x_lo = i32::MAX;
            let mut x_hi = i32::MIN;
            let mut k = 0usize;
            while k < edge_count {
                let ed = &mut edges[k];
                if y >= ed.y0 && y < ed.y1 {
                    let xi = ed.x_cur_q12 >> 12;
                    if xi < x_lo {
                        x_lo = xi;
                    }
                    if xi > x_hi {
                        x_hi = xi;
                    }
                    ed.x_cur_q12 = ed.x_cur_q12.saturating_add(ed.dx_step_q12);
                    counter.alu_32 += 4;
                    counter.branch += 2;
                }
                k += 1;
            }
            if x_lo <= x_hi {
                self.fill_hline_i32(y, x_lo, x_hi, luma_u16, counter);
            }
            y += 1;
        }
    }
}

/// Exact integer Cohen-Sutherland line clipper to `[0, max_x] x [0, max_y]`.
///
/// Uses pure 32-bit `i32` arithmetic for in-range endpoints (`[-16_383, +16_383]`) and
/// exact un-clamped `i64` ray-boundary intersection for high-zoom offscreen endpoints
/// (`DEF-RT-11`) — strictly outside the per-pixel Bresenham inner loop (`inner_loop_64bit_ops == 0`).
pub(crate) fn clip_line_i32(
    x0_orig: i32,
    y0_orig: i32,
    x1_orig: i32,
    y1_orig: i32,
    max_x: i32,
    max_y: i32,
) -> Option<(i32, i32, i32, i32)> {
    const INSIDE: u8 = 0;
    const LEFT: u8 = 1;
    const RIGHT: u8 = 2;
    const BOTTOM: u8 = 4;
    const TOP: u8 = 8;

    let code = |x: i32, y: i32| -> u8 {
        let mut c = INSIDE;
        if x < 0 {
            c |= LEFT;
        } else if x > max_x {
            c |= RIGHT;
        }
        if y < 0 {
            c |= TOP;
        } else if y > max_y {
            c |= BOTTOM;
        }
        c
    };

    let mut x0 = x0_orig;
    let mut y0 = y0_orig;
    let mut x1 = x1_orig;
    let mut y1 = y1_orig;
    let mut c0 = code(x0, y0);
    let mut c1 = code(x1, y1);

    if (c0 | c1) == 0 {
        return Some((x0, y0, x1, y1));
    }
    if (c0 & c1) != 0 {
        return None;
    }

    let fits_i32 = (-16_383..=16_383).contains(&x0_orig)
        && (-16_383..=16_383).contains(&y0_orig)
        && (-16_383..=16_383).contains(&x1_orig)
        && (-16_383..=16_383).contains(&y1_orig)
        && max_x <= 16_383
        && max_y <= 16_383;

    if fits_i32 {
        let dx = x1_orig - x0_orig;
        let dy = y1_orig - y0_orig;
        let div_round_i32 = |num: i32, den: i32| -> i32 {
            let half = den / 2;
            if (num >= 0) == (den >= 0) {
                (num + half) / den
            } else {
                (num - half) / den
            }
        };
        let mut iters = 0u8;
        while iters < 16 {
            iters += 1;
            if (c0 | c1) == 0 {
                return Some((x0, y0, x1, y1));
            }
            if (c0 & c1) != 0 {
                return None;
            }
            let out = if c0 != 0 { c0 } else { c1 };
            let (nx, ny) = if (out & TOP) != 0 {
                if dy == 0 {
                    return None;
                }
                (x0_orig + div_round_i32(dx * (-y0_orig), dy), 0)
            } else if (out & BOTTOM) != 0 {
                if dy == 0 {
                    return None;
                }
                (x0_orig + div_round_i32(dx * (max_y - y0_orig), dy), max_y)
            } else if (out & RIGHT) != 0 {
                if dx == 0 {
                    return None;
                }
                (max_x, y0_orig + div_round_i32(dy * (max_x - x0_orig), dx))
            } else {
                if dx == 0 {
                    return None;
                }
                (0, y0_orig + div_round_i32(dy * (-x0_orig), dx))
            };
            if out == c0 {
                x0 = nx;
                y0 = ny;
                c0 = code(x0, y0);
            } else {
                x1 = nx;
                y1 = ny;
                c1 = code(x1, y1);
            }
        }
        return None;
    }

    // Wide high-zoom path (NO pre-clamping!): exact i64 ray-boundary intersection.
    let ox0 = x0_orig as i64;
    let oy0 = y0_orig as i64;
    let odx_raw = (x1_orig as i64) - ox0;
    let ody_raw = (y1_orig as i64) - oy0;
    let mut odx = odx_raw;
    let mut ody = ody_raw;
    while odx.abs() > (1i64 << 30) || ody.abs() > (1i64 << 30) {
        odx >>= 1;
        ody >>= 1;
    }
    if odx_raw != 0 && odx == 0 {
        odx = odx_raw.signum();
    }
    if ody_raw != 0 && ody == 0 {
        ody = ody_raw.signum();
    }

    let div_round_i64 = |num: i64, den: i64| -> i64 {
        let half = den / 2;
        if (num >= 0) == (den >= 0) {
            num.saturating_add(half) / den
        } else {
            num.saturating_sub(half) / den
        }
    };
    let clamp_i32 = |v: i64| -> i32 {
        if v < (i32::MIN as i64) {
            i32::MIN
        } else if v > (i32::MAX as i64) {
            i32::MAX
        } else {
            v as i32
        }
    };

    let mut iters = 0u8;
    while iters < 16 {
        iters += 1;
        if (c0 | c1) == 0 {
            return Some((x0, y0, x1, y1));
        }
        if (c0 & c1) != 0 {
            return None;
        }
        let out = if c0 != 0 { c0 } else { c1 };
        let (nx, ny) = if (out & TOP) != 0 {
            if ody == 0 {
                return None;
            }
            let x = ox0.saturating_add(div_round_i64(odx.saturating_mul(-oy0), ody));
            (clamp_i32(x), 0)
        } else if (out & BOTTOM) != 0 {
            if ody == 0 {
                return None;
            }
            let x = ox0.saturating_add(div_round_i64(
                odx.saturating_mul((max_y as i64) - oy0),
                ody,
            ));
            (clamp_i32(x), max_y)
        } else if (out & RIGHT) != 0 {
            if odx == 0 {
                return None;
            }
            let y = oy0.saturating_add(div_round_i64(
                ody.saturating_mul((max_x as i64) - ox0),
                odx,
            ));
            (max_x, clamp_i32(y))
        } else {
            if odx == 0 {
                return None;
            }
            let y = oy0.saturating_add(div_round_i64(ody.saturating_mul(-ox0), odx));
            (0, clamp_i32(y))
        };
        if out == c0 {
            x0 = nx;
            y0 = ny;
            c0 = code(x0, y0);
        } else {
            x1 = nx;
            y1 = ny;
            c1 = code(x1, y1);
        }
    }
    None
}

/// Computes the 2D convex hull of up to 8 projected integer points (pure `i32`, zero alloc).
pub(crate) fn convex_hull_8_i32(pts: &[(i32, i32)], out: &mut [(i32, i32); 16]) -> usize {
    let n = pts.len().min(8);
    if n <= 2 {
        let mut i = 0usize;
        while i < n {
            out[i] = pts[i];
            i += 1;
        }
        return n;
    }
    let mut sorted = [(0i32, 0i32); 8];
    let mut i = 0usize;
    while i < n {
        sorted[i] = pts[i];
        i += 1;
    }
    // Insertion sort lexicographically by (x, y).
    let mut a = 1usize;
    while a < n {
        let key = sorted[a];
        let mut b = a;
        while b > 0 && (sorted[b - 1].0 > key.0 || (sorted[b - 1].0 == key.0 && sorted[b - 1].1 > key.1))
        {
            sorted[b] = sorted[b - 1];
            b -= 1;
        }
        sorted[b] = key;
        a += 1;
    }

    let cross = |o: (i32, i32), p: (i32, i32), q: (i32, i32)| -> i32 {
        (p.0 - o.0)
            .saturating_mul(q.1 - o.1)
            .saturating_sub((p.1 - o.1).saturating_mul(q.0 - o.0))
    };

    let mut k = 0usize;
    // Lower hull
    let mut idx = 0usize;
    while idx < n {
        while k >= 2 && cross(out[k - 2], out[k - 1], sorted[idx]) <= 0 {
            k -= 1;
        }
        out[k] = sorted[idx];
        k += 1;
        idx += 1;
    }
    // Upper hull
    let t = k + 1;
    let mut r = n - 1;
    while r > 0 {
        r -= 1;
        while k >= t && cross(out[k - 2], out[k - 1], sorted[r]) <= 0 {
            k -= 1;
        }
        out[k] = sorted[r];
        k += 1;
    }
    if k > 1 { k - 1 } else { k }
}

/// Projects and rasterizes a single `RenderPrimitiveQ16` onto `PackedCanvas`.
fn draw_primitive_q16(
    canvas: &mut PackedCanvas<'_>,
    prim: &RenderPrimitiveQ16,
    input: &RenderInputQ16<'_>,
    use_l1_flatten: bool,
    counter: &mut AluCycleCounter,
) {
    let w = canvas.w;
    let h = canvas.h;
    let cam = &input.camera;
    let xf = &prim.transform;
    let fill_luma = prim.material.fill_luma_u16;
    let stroke_luma = prim.material.stroke_luma_u16;
    let stroke_only = prim.material.is_stroke_only();
    let has_stroke = prim.material.stroke_width_q16.0 > 0 || stroke_only;
    let tol_q16 = Q16(1 << 15); // 0.5 px chordal flatness tolerance

    match prim.geom {
        PrimitiveGeomQ16::Line { p0, p1 } => {
            let ca = world_to_camera_q16(cam, transform_point_q16(xf, p0), Some(counter));
            let cb = world_to_camera_q16(cam, transform_point_q16(xf, p1), Some(counter));
            if let Some((a, b)) = clip_segment_near_q16(ca, cb, cam.z_near, Some(counter))
                && let (Some(sa), Some(sb)) = (
                    project_cam_point_q16(cam, a, w, h, Some(counter)),
                    project_cam_point_q16(cam, b, w, h, Some(counter)),
                )
            {
                let luma = if stroke_luma > 0 { stroke_luma } else { fill_luma };
                canvas.draw_line_i32(
                    q16_to_px_i32(sa.x),
                    q16_to_px_i32(sa.y),
                    q16_to_px_i32(sb.x),
                    q16_to_px_i32(sb.y),
                    luma,
                    counter,
                );
            }
        }
        PrimitiveGeomQ16::QuadBezier { p0, p1, p2 } => {
            if let (Some(s0), Some(s1), Some(s2)) = (
                project_world_point_q16(cam, transform_point_q16(xf, p0), w, h, Some(counter)),
                project_world_point_q16(cam, transform_point_q16(xf, p1), w, h, Some(counter)),
                project_world_point_q16(cam, transform_point_q16(xf, p2), w, h, Some(counter)),
            ) {
                let luma = if stroke_luma > 0 { stroke_luma } else { fill_luma };
                let mut seg_cnt = AluCycleCounter::new();
                let _ = flatten_quad_q16(
                    [s0, s1, s2],
                    tol_q16,
                    use_l1_flatten,
                    Some(&mut seg_cnt),
                    |a, b| {
                        canvas.draw_line_i32(
                            q16_to_px_i32(a.x),
                            q16_to_px_i32(a.y),
                            q16_to_px_i32(b.x),
                            q16_to_px_i32(b.y),
                            luma,
                            counter,
                        );
                    },
                );
                counter.alu_32 += seg_cnt.alu_32;
                counter.mem_op += seg_cnt.mem_op;
                counter.branch += seg_cnt.branch;
                counter.mul_64 += seg_cnt.mul_64;
            }
        }
        PrimitiveGeomQ16::CubicBezier { p0, p1, p2, p3 } => {
            if let (Some(s0), Some(s1), Some(s2), Some(s3)) = (
                project_world_point_q16(cam, transform_point_q16(xf, p0), w, h, Some(counter)),
                project_world_point_q16(cam, transform_point_q16(xf, p1), w, h, Some(counter)),
                project_world_point_q16(cam, transform_point_q16(xf, p2), w, h, Some(counter)),
                project_world_point_q16(cam, transform_point_q16(xf, p3), w, h, Some(counter)),
            ) {
                let luma = if stroke_luma > 0 { stroke_luma } else { fill_luma };
                let mut seg_cnt = AluCycleCounter::new();
                let _ = flatten_cubic_q16(
                    [s0, s1, s2, s3],
                    tol_q16,
                    use_l1_flatten,
                    Some(&mut seg_cnt),
                    |a, b| {
                        canvas.draw_line_i32(
                            q16_to_px_i32(a.x),
                            q16_to_px_i32(a.y),
                            q16_to_px_i32(b.x),
                            q16_to_px_i32(b.y),
                            luma,
                            counter,
                        );
                    },
                );
                counter.alu_32 += seg_cnt.alu_32;
                counter.mem_op += seg_cnt.mem_op;
                counter.branch += seg_cnt.branch;
                counter.mul_64 += seg_cnt.mul_64;
            }
        }
        PrimitiveGeomQ16::Sphere { center, radius } => {
            let wc = transform_point_q16(xf, center);
            let we = transform_point_q16(
                xf,
                Vec3Q16::new(q16_add(center.x, radius), center.y, center.z),
            );
            if let (Some(sc), Some(se)) = (
                project_world_point_q16(cam, wc, w, h, Some(counter)),
                project_world_point_q16(cam, we, w, h, Some(counter)),
            ) {
                let cx = q16_to_px_i32(sc.x);
                let cy = q16_to_px_i32(sc.y);
                let ex = q16_to_px_i32(se.x);
                let ey = q16_to_px_i32(se.y);
                let r_px = (ex - cx).abs().max((ey - cy).abs()).max(1);
                if !stroke_only {
                    canvas.fill_circle_i32(cx, cy, r_px, fill_luma, counter);
                }
            }
        }
        PrimitiveGeomQ16::RoundedBox {
            center,
            half_extents,
            ..
        } => {
            let signs: [(i32, i32, i32); 8] = [
                (-1, -1, -1),
                (1, -1, -1),
                (-1, 1, -1),
                (1, 1, -1),
                (-1, -1, 1),
                (1, -1, 1),
                (-1, 1, 1),
                (1, 1, 1),
            ];
            let mut proj = [(0i32, 0i32); 8];
            let mut p_len = 0usize;
            let mut i = 0usize;
            while i < 8 {
                let (sx, sy, sz) = signs[i];
                let corner = Vec3Q16::new(
                    if sx < 0 {
                        q16_sub(center.x, half_extents.x)
                    } else {
                        q16_add(center.x, half_extents.x)
                    },
                    if sy < 0 {
                        q16_sub(center.y, half_extents.y)
                    } else {
                        q16_add(center.y, half_extents.y)
                    },
                    if sz < 0 {
                        q16_sub(center.z, half_extents.z)
                    } else {
                        q16_add(center.z, half_extents.z)
                    },
                );
                let wp = transform_point_q16(xf, corner);
                if let Some(sp) = project_world_point_q16(cam, wp, w, h, Some(counter)) {
                    proj[p_len] = (
                        clamp_screen_coord_i32(q16_to_px_i32(sp.x), w),
                        clamp_screen_coord_i32(q16_to_px_i32(sp.y), h),
                    );
                    p_len += 1;
                }
                i += 1;
            }
            if p_len >= 3 {
                let mut hull = [(0i32, 0i32); 16];
                let h_len = convex_hull_8_i32(&proj[..p_len], &mut hull);
                if !stroke_only && h_len >= 3 {
                    canvas.fill_convex_poly_i32(&hull[..h_len], fill_luma, counter);
                }
                if has_stroke && h_len >= 2 {
                    let mut e = 0usize;
                    while e < h_len {
                        let a = hull[e];
                        let b = hull[(e + 1) % h_len];
                        canvas.draw_line_i32(a.0, a.1, b.0, b.1, stroke_luma, counter);
                        e += 1;
                    }
                }
            }
        }
        PrimitiveGeomQ16::QuadPanel { corners, .. } => {
            let mut poly = [(0i32, 0i32); 4];
            let mut p_len = 0usize;
            let mut i = 0usize;
            while i < 4 {
                let wp = transform_point_q16(xf, corners[i]);
                if let Some(sp) = project_world_point_q16(cam, wp, w, h, Some(counter)) {
                    poly[p_len] = (
                        clamp_screen_coord_i32(q16_to_px_i32(sp.x), w),
                        clamp_screen_coord_i32(q16_to_px_i32(sp.y), h),
                    );
                    p_len += 1;
                }
                i += 1;
            }
            if p_len >= 3 {
                if !stroke_only {
                    canvas.fill_convex_poly_i32(&poly[..p_len], fill_luma, counter);
                }
                if has_stroke {
                    let mut e = 0usize;
                    while e < p_len {
                        let a = poly[e];
                        let b = poly[(e + 1) % p_len];
                        canvas.draw_line_i32(a.0, a.1, b.0, b.1, stroke_luma, counter);
                        e += 1;
                    }
                }
            }
        }
        PrimitiveGeomQ16::Capsule { a, b, radius } => {
            let wa = transform_point_q16(xf, a);
            let wb = transform_point_q16(xf, b);
            let wr = transform_point_q16(xf, Vec3Q16::new(q16_add(a.x, radius), a.y, a.z));
            if let (Some(sa), Some(sb)) = (
                project_world_point_q16(cam, wa, w, h, Some(counter)),
                project_world_point_q16(cam, wb, w, h, Some(counter)),
            ) {
                let ax = q16_to_px_i32(sa.x);
                let ay = q16_to_px_i32(sa.y);
                let bx = q16_to_px_i32(sb.x);
                let by = q16_to_px_i32(sb.y);
                let r_px = if let Some(sr) = project_world_point_q16(cam, wr, w, h, Some(counter)) {
                    (q16_to_px_i32(sr.x) - ax)
                        .abs()
                        .max((q16_to_px_i32(sr.y) - ay).abs())
                        .clamp(1, 256)
                } else {
                    1
                };
                canvas.fill_circle_i32(ax, ay, r_px, fill_luma, counter);
                canvas.fill_circle_i32(bx, by, r_px, fill_luma, counter);
                canvas.draw_line_i32(ax, ay, bx, by, fill_luma, counter);
            }
        }
        PrimitiveGeomQ16::Torus { center, major_r, .. } => {
            let mut ring = [(0i32, 0i32); 16];
            let mut r_len = 0usize;
            let mut i = 0usize;
            while i < 16 {
                let (c_q30, s_q30) = TRIG16_Q30[i];
                let rx = q16_mul(major_r, Q16(Q30(c_q30).0 >> 14));
                let ry = q16_mul(major_r, Q16(Q30(s_q30).0 >> 14));
                let pt = Vec3Q16::new(q16_add(center.x, rx), q16_add(center.y, ry), center.z);
                let wp = transform_point_q16(xf, pt);
                if let Some(sp) = project_world_point_q16(cam, wp, w, h, Some(counter)) {
                    ring[r_len] = (q16_to_px_i32(sp.x), q16_to_px_i32(sp.y));
                    r_len += 1;
                }
                i += 1;
            }
            if r_len >= 2 {
                let luma = if stroke_luma > 0 { stroke_luma } else { fill_luma };
                let mut e = 0usize;
                while e < r_len {
                    let a = ring[e];
                    let b = ring[(e + 1) % r_len];
                    canvas.draw_line_i32(a.0, a.1, b.0, b.1, luma, counter);
                    e += 1;
                }
            }
        }
    }
}

/// Renders Mode 1 vector glyph centerlines purely in Q16.16/i32 onto `PackedCanvas`.
fn draw_glyphs_q16(
    canvas: &mut PackedCanvas<'_>,
    input: &RenderInputQ16<'_>,
    counter: &mut AluCycleCounter,
) -> u32 {
    let tol_q16 = Q16(1 << 15); // 0.5 px tolerance
    let mut drawn = 0u32;

    let mut draw_one = |glyph_idx: u16,
                        pen_x: Q16,
                        pen_y: Q16,
                        scale_q16: Q16,
                        weight: u16,
                        luma: u16| {
        if scale_q16.0 <= 0 {
            return;
        }
        let bold = weight >= 600;
        flatten_glyph_mode1_q16(
            glyph_idx,
            Vec2Q16::new(Q16_ZERO, Q16_ZERO),
            scale_q16,
            tol_q16,
            |a, b| {
                // Glyph em-space has +Y up; framebuffer has +Y down.
                let x0 = q16_to_px_i32(q16_add(pen_x, a.x));
                let y0 = q16_to_px_i32(q16_sub(pen_y, a.y));
                let x1 = q16_to_px_i32(q16_add(pen_x, b.x));
                let y1 = q16_to_px_i32(q16_sub(pen_y, b.y));
                canvas.draw_line_i32(x0, y0, x1, y1, luma, counter);
                if bold {
                    canvas.draw_line_i32(x0 + 1, y0, x1 + 1, y1, luma, counter);
                }
            },
        );
        drawn = drawn.saturating_add(1);
    };

    if !input.glyph_runs.is_empty() {
        let mut r = 0usize;
        while r < input.glyph_runs.len() {
            let run = input.glyph_runs[r];
            let start = run.start as usize;
            let end = start.saturating_add(run.len as usize).min(input.glyphs.len());
            let mut gi = start;
            while gi < end {
                let g = input.glyphs[gi];
                let sc = if g.scale_q16.0 > 0 {
                    g.scale_q16
                } else {
                    run.size_q16
                };
                draw_one(g.glyph_idx, g.pen_x, g.pen_y, sc, g.weight.max(run.weight), run.luma_u16);
                gi += 1;
            }
            r += 1;
        }
    } else {
        let default_luma = if input.bg_luma_u16 < 32_768 {
            u16::MAX
        } else {
            0
        };
        let mut gi = 0usize;
        while gi < input.glyphs.len() {
            let g = input.glyphs[gi];
            let sc = if g.scale_q16.0 > 0 { g.scale_q16 } else { Q16_ONE };
            draw_one(g.glyph_idx, g.pen_x, g.pen_y, sc, g.weight, default_luma);
            gi += 1;
        }
    }

    drawn
}

impl NoStdBackend for Mono1BitBackend {
    #[inline]
    fn backend_id(&self) -> BackendId {
        BackendId::Mono1Bit
    }

    #[inline]
    fn display_class(&self) -> DisplayClass {
        DisplayClass::Class1AMono1Bit
    }

    fn render_q16(
        &self,
        input: &RenderInputQ16<'_>,
        bsp: Option<&RenderBspSliceQ30<'_>>,
        out_buf: &mut [u8],
    ) -> Result<RenderReportQ16, VuxError> {
        let vw = input.viewport.width as u32;
        let vh = input.viewport.height as u32;
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderReportQ16::empty_semantic(BackendId::Mono1Bit, vw, vh));
        }

        let bit_depth = match self.format {
            MonoOutputFormat::Ssd1306Pages | MonoOutputFormat::PbmP4 => 1u8,
            MonoOutputFormat::PackedVram => match input.viewport.bit_depth {
                2 => 2,
                4 => 4,
                _ => 1,
            },
        };

        let required = self.required_bytes(vw, vh, bit_depth)?;
        if out_buf.len() < required {
            return Err(VuxError::BufferTooSmall {
                required,
                provided: out_buf.len(),
            });
        }

        let pix_offset = match self.format {
            MonoOutputFormat::PbmP4 => {
                out_buf[0] = b'P';
                out_buf[1] = b'4';
                out_buf[2] = b'\n';
                let pos = write_u32_ascii(out_buf, 3, vw);
                out_buf[pos] = b' ';
                let pos = write_u32_ascii(out_buf, pos + 1, vh);
                out_buf[pos] = b'\n';
                pos + 1
            }
            MonoOutputFormat::PackedVram | MonoOutputFormat::Ssd1306Pages => 0,
        };

        let row_stride = match self.format {
            MonoOutputFormat::Ssd1306Pages => vw as usize,
            MonoOutputFormat::PackedVram | MonoOutputFormat::PbmP4 => {
                ((vw as usize) * (bit_depth as usize)).div_ceil(8)
            }
        };

        let mut counter = AluCycleCounter::new();
        let mut primitives_drawn = 0u32;
        let mut max_depth = 0u8;

        {
            let mut canvas = PackedCanvas {
                buf: &mut out_buf[pix_offset..required],
                w: vw as i32,
                h: vh as i32,
                row_stride,
                bit_depth,
                format: self.format,
            };
            canvas.clear_with_luma(input.bg_luma_u16, &mut counter);

            if let Some(tree) = bsp {
                max_depth = tree.traverse_q16_with_stats(
                    input.camera.eye,
                    BspTraverseOrder::BackToFront,
                    |prim_idx| {
                        let idx = prim_idx as usize;
                        if idx < input.primitives.len() {
                            draw_primitive_q16(
                                &mut canvas,
                                &input.primitives[idx],
                                input,
                                self.use_l1_flatten,
                                &mut counter,
                            );
                            primitives_drawn = primitives_drawn.saturating_add(1);
                        }
                    },
                );
            } else {
                let mut i = 0usize;
                while i < input.primitives.len() {
                    draw_primitive_q16(
                        &mut canvas,
                        &input.primitives[i],
                        input,
                        self.use_l1_flatten,
                        &mut counter,
                    );
                    primitives_drawn = primitives_drawn.saturating_add(1);
                    i += 1;
                }
            }

            let glyphs_drawn = draw_glyphs_q16(&mut canvas, input, &mut counter);
            let digest = sha256(&out_buf[..required]);

            Ok(RenderReportQ16 {
                backend: BackendId::Mono1Bit,
                display_class: DisplayClass::Class1AMono1Bit,
                viewport_w: vw,
                viewport_h: vh,
                bytes_written: required,
                sha256: digest,
                z_buffer_bytes: 0,
                max_bsp_depth_visited: max_depth,
                inner_loop_64bit_ops: counter.inner_loop_64bit_ops,
                alu_cycles: counter.weighted_armv6m_cycles(),
                alu_counter: counter,
                primitives_drawn,
                glyphs_drawn,
                semantic_only: false,
            })
        }
    }
}

#[cfg(all(feature = "f64", feature = "alloc"))]
impl DisplayBackend for Mono1BitBackend {
    #[inline]
    fn backend_id(&self) -> BackendId {
        BackendId::Mono1Bit
    }

    #[inline]
    fn display_class(&self) -> DisplayClass {
        DisplayClass::Class1AMono1Bit
    }

    fn render(&self, input: &RenderInput<'_>) -> Result<RenderOutput, VuxError> {
        validate_render_input_finite(input)?;
        let mime = match self.format {
            MonoOutputFormat::PbmP4 => "image/x-portable-bitmap",
            MonoOutputFormat::PackedVram | MonoOutputFormat::Ssd1306Pages => {
                "application/octet-stream"
            }
        };
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::Mono1Bit,
                mime,
                input.viewport,
            ));
        }

        let owned = quantize_scene_to_q16(input)?;
        let required = self.required_bytes(
            input.viewport.width,
            input.viewport.height,
            owned.viewport.bit_depth,
        )?;
        let mut buf = vec![0u8; required];
        let report = self.render_q16(&owned.as_ref(), owned.bsp_slice().as_ref(), &mut buf)?;
        buf.truncate(report.bytes_written);

        Ok(RenderOutput::from_bytes(
            BackendId::Mono1Bit,
            mime,
            input.viewport,
            buf,
            report.primitives_drawn,
            report.glyphs_drawn,
            report.max_bsp_depth_visited,
            Some(report.alu_counter),
        ))
    }
}

/// Computes pure-integer 3-sigma pixel half-extents `(rx, ry)` for a validated `GaussianSplat2DQ16`.
#[cfg(feature = "splat_q16")]
pub(crate) fn q16_splat_3sigma_radii(splat: &GaussianSplat2DQ16) -> Result<(i32, i32), VuxError> {
    let cxx = splat.inv_cov_q16[0].0 as i64;
    let cxy = splat.inv_cov_q16[1].0 as i64;
    let cyy = splat.inv_cov_q16[2].0 as i64;
    let det_q32 = cxx * cyy - cxy * cxy;
    if cxx <= 0 || cyy <= 0 || det_q32 <= 0 {
        return Err(VuxError::SingularTransform);
    }
    let det_u = det_q32 as u64;
    let axis_rad = |diag_opp: i64| -> i32 {
        let num = (diag_opp as u64).saturating_mul(9);
        let r = if num <= (1u64 << 39) {
            let var_q8 = (num << 24) / det_u;
            (isqrt_u64(var_q8) >> 4) + 2
        } else {
            let var_q0 = (num << 16) / det_u;
            isqrt_u64(var_q0) + 2
        };
        r.min(4096) as i32
    };
    Ok((axis_rad(cyy), axis_rad(cxx)))
}

/// Computes pure-integer 16-vertex Q16 `2*sigma` ellipse ring (`TRIG16_Q30`, zero floats).
#[cfg(feature = "splat_q16")]
pub(crate) fn q16_splat_2sigma_ring(splat: &GaussianSplat2DQ16) -> Result<[(i32, i32); 16], VuxError> {
    let cxx = splat.inv_cov_q16[0].0 as i64;
    let cxy = splat.inv_cov_q16[1].0 as i64;
    let cyy = splat.inv_cov_q16[2].0 as i64;
    if cxx <= 0 || cyy <= 0 || cxx * cyy <= cxy * cxy {
        return Err(VuxError::SingularTransform);
    }
    let mut ring = [(0i32, 0i32); 16];
    let mut i = 0usize;
    while i < 16 {
        let (c_q30, s_q30) = TRIG16_Q30[i];
        let ux = (c_q30 >> 14) as i64; // Q16
        let uy = (s_q30 >> 14) as i64; // Q16
        let uxx = (ux * ux + 32_768) >> 16;
        let uyy = (uy * uy + 32_768) >> 16;
        let uxy = (ux * uy) >> 16;
        let q_dir_q32 = (cxx * uxx + 2 * cxy * uxy + cyy * uyy).max(1) as u64;
        let denom_q16 = (isqrt_u64(q_dir_q32) as u64).max(1);
        let r_q16 = ((2u64 << 32) / denom_q16).min(4096u64 << 16) as i64;
        let dx_q16 = (r_q16 * ux) >> 16;
        let dy_q16 = (r_q16 * uy) >> 16;
        ring[i] = (
            q16_to_px_i32(Q16((splat.center.x.0 as i64 + dx_q16).clamp(i32::MIN as i64, i32::MAX as i64) as i32)),
            q16_to_px_i32(Q16((splat.center.y.0 as i64 + dy_q16).clamp(i32::MIN as i64, i32::MAX as i64) as i32)),
        );
        i += 1;
    }
    Ok(ring)
}

#[cfg(feature = "splat_q16")]
impl Mono1BitBackend {
    /// Renders up to `MAX_Q16_SUMMARY_SPLATS = 32` pure-integer `GaussianSplat2DQ16` splats
    /// onto a Class 1A monochrome framebuffer using `exp_neg_q16` + 4x4 Bayer dithering and
    /// optional pure-integer `2*sigma` ellipse outlines (zero floats, zero alloc, `0 B` Z-buffer).
    pub fn render_splats_q16(
        &self,
        splats: &[GaussianSplat2DQ16],
        viewport: ViewportQ16,
        bg_luma_u16: u16,
        wireframe: bool,
        out_buf: &mut [u8],
    ) -> Result<RenderReportQ16, VuxError> {
        if splats.len() > MAX_Q16_SUMMARY_SPLATS {
            return Err(VuxError::ResourceLimitExceeded {
                limit: MAX_Q16_SUMMARY_SPLATS,
                requested: splats.len(),
            });
        }
        let vw = viewport.width as u32;
        let vh = viewport.height as u32;
        if viewport.is_degenerate_zero() || viewport.is_semantic_only() {
            return Ok(RenderReportQ16::empty_semantic(BackendId::Mono1Bit, vw, vh));
        }

        let bit_depth = match self.format {
            MonoOutputFormat::Ssd1306Pages | MonoOutputFormat::PbmP4 => 1u8,
            MonoOutputFormat::PackedVram => match viewport.bit_depth {
                2 => 2,
                4 => 4,
                _ => 1,
            },
        };
        let required = self.required_bytes(vw, vh, bit_depth)?;
        if out_buf.len() < required {
            return Err(VuxError::BufferTooSmall {
                required,
                provided: out_buf.len(),
            });
        }

        let pix_offset = match self.format {
            MonoOutputFormat::PbmP4 => {
                out_buf[0] = b'P';
                out_buf[1] = b'4';
                out_buf[2] = b'\n';
                let pos = write_u32_ascii(out_buf, 3, vw);
                out_buf[pos] = b' ';
                let pos = write_u32_ascii(out_buf, pos + 1, vh);
                out_buf[pos] = b'\n';
                pos + 1
            }
            MonoOutputFormat::PackedVram | MonoOutputFormat::Ssd1306Pages => 0,
        };
        let row_stride = match self.format {
            MonoOutputFormat::Ssd1306Pages => vw as usize,
            MonoOutputFormat::PackedVram | MonoOutputFormat::PbmP4 => {
                ((vw as usize) * (bit_depth as usize)).div_ceil(8)
            }
        };

        let mut counter = AluCycleCounter::new();
        let mut splats_drawn = 0u32;

        {
            let mut canvas = PackedCanvas {
                buf: &mut out_buf[pix_offset..required],
                w: vw as i32,
                h: vh as i32,
                row_stride,
                bit_depth,
                format: self.format,
            };
            canvas.clear_with_luma(bg_luma_u16, &mut counter);

            let mut si = 0usize;
            while si < splats.len() {
                let s = &splats[si];
                let (rx, ry) = q16_splat_3sigma_radii(s)?;
                let cx = q16_to_px_i32(s.center.x);
                let cy = q16_to_px_i32(s.center.y);
                let x0 = cx.saturating_sub(rx).max(0);
                let y0 = cy.saturating_sub(ry).max(0);
                let x1 = cx.saturating_add(rx).min(canvas.w - 1);
                let y1 = cy.saturating_add(ry).min(canvas.h - 1);

                let mut py = y0;
                while py <= y1 {
                    let mut px = x0;
                    while px <= x1 {
                        let a_q16 = s.eval_alpha_q16(Vec2Q16::new(
                            Q16::from_int(px),
                            Q16::from_int(py),
                        ))?;
                        if a_q16.0 > 0 {
                            let eff_u16 = ((((a_q16.0 as u64) * (s.luma_u16 as u64)) + 32_768) >> 16)
                                .min(65_535) as u16;
                            if eff_u16 > BAYER_1BIT_THRESH[(py as usize) & 3][(px as usize) & 3] {
                                canvas.set_pixel_i32(px, py, eff_u16, &mut counter);
                            }
                        }
                        px += 1;
                    }
                    py += 1;
                }

                if wireframe {
                    let ring = q16_splat_2sigma_ring(s)?;
                    let wire_luma = s.luma_u16.max(49_152);
                    let mut e = 0usize;
                    while e < 16 {
                        let a = ring[e];
                        let b = ring[(e + 1) & 15];
                        canvas.draw_line_i32(a.0, a.1, b.0, b.1, wire_luma, &mut counter);
                        e += 1;
                    }
                }
                splats_drawn = splats_drawn.saturating_add(1);
                si += 1;
            }
        }

        let digest = sha256(&out_buf[..required]);
        Ok(RenderReportQ16 {
            backend: BackendId::Mono1Bit,
            display_class: DisplayClass::Class1AMono1Bit,
            viewport_w: vw,
            viewport_h: vh,
            bytes_written: required,
            sha256: digest,
            z_buffer_bytes: 0,
            max_bsp_depth_visited: 0,
            inner_loop_64bit_ops: counter.inner_loop_64bit_ops,
            alu_cycles: counter.weighted_armv6m_cycles(),
            alu_counter: counter,
            primitives_drawn: splats_drawn,
            glyphs_drawn: 0,
            semantic_only: false,
        })
    }
}
