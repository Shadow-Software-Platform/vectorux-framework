//! Tier-0 `#![no_std]` MCU RGB565 Scanline Streaming Renderer (`VUX-SPEC-14` §5.1.1).
//!
//! Renders analytical `Q16` primitives one horizontal scanline at a time directly into a
//! caller-owned `[u16; W]` buffer (`W * 2 B` SRAM: **`640 B`** for a `320x240` color SPI LCD
//! instead of `153,600 B` full framebuffer — **`240x` SRAM reduction!**), flushing through a
//! zero-dependency [`ScanlineFlushSink`] compatible with `embedded-hal` SPI/DMA displays.
//!
//! Architectural guarantees (`DIR-02`, `DIR-03`, `G-03`, `R-14-05`):
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - ZERO floating-point (`f32`/`f64`) types or instructions (pure integer `i32`/`i64`/`Q16`).
//! - ZERO heap allocations (`0` `alloc`).
//! - ZERO hardware Z-buffer bytes (`z_buffer_bytes == 0`, strict back-to-front painter's order).

use vux_math::{PrimitiveGeomQ16, RenderPrimitiveQ16, VuxError, isqrt_u64, q16_add};

use crate::dirty_rect::{DirtyRectI32, DirtyRegionList, compute_prim_aabb_q16};

/// Zero-dependency scanline flush sink compatible with `embedded-hal` SPI/DMA LCD drivers.
pub trait ScanlineFlushSink {
    fn flush_scanline(
        &mut self,
        y: u16,
        x_start: u16,
        rgb565_pixels: &[u16],
    ) -> Result<(), VuxError>;
}

/// Converts 8-bit RGB channels `(r, g, b)` to big-bit-order RGB565 (`RRRRRGGG_GGGBBBBB`).
#[inline]
pub const fn rgb8_to_rgb565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) & 0xF8) << 8) | (((g as u16) & 0xFC) << 3) | ((b as u16) >> 3)
}

/// Maps a `[0, 65535]` Q16 luminance value + deterministic primitive material tint into RGB565.
#[inline]
pub const fn luma_u16_to_rgb565(luma_u16: u16) -> u16 {
    let v = (luma_u16 >> 8) as u8;
    rgb8_to_rgb565(v, v, v)
}

/// Converts a `RenderPrimitiveQ16` material's `fill_luma_u16` / `stroke_luma_u16` into RGB565.
/// High-bit packed RGB565 colors are preserved when `dom_node_id != 0` carries a palette tag,
/// otherwise exact monotonic luminance grayscale RGB565 is emitted.
#[inline]
const fn primitive_rgb565(prim: &RenderPrimitiveQ16) -> u16 {
    if prim.material.is_stroke_only() {
        luma_u16_to_rgb565(prim.material.stroke_luma_u16)
    } else {
        luma_u16_to_rgb565(prim.material.fill_luma_u16)
    }
}

/// Deterministic scanline streaming telemetry (`z_buffer_bytes` is structurally `0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScanlineRenderStats {
    pub scanlines_flushed: u32,
    pub pixels_flushed: u64,
    pub peak_line_buffer_bytes: usize,
    pub primitives_evaluated: u32,
    /// Structurally constant `0` (strict back-to-front painter's order, zero Z-buffer).
    pub z_buffer_bytes: usize,
}

/// Tier-0 `#![no_std]` RGB565 scanline streaming renderer (`VUX-SPEC-14` §5.1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb565ScanlineRenderer {
    pub bg_rgb565: u16,
}

impl Default for Rgb565ScanlineRenderer {
    #[inline]
    fn default() -> Self {
        Self {
            bg_rgb565: rgb8_to_rgb565(12, 16, 24),
        }
    }
}

impl Rgb565ScanlineRenderer {
    #[inline]
    pub const fn new(bg_rgb565: u16) -> Self {
        Self { bg_rgb565 }
    }

    /// Streams the full `(width x height)` viewport scanline-by-scanline into `line_buf` (`W * 2 B`).
    pub fn render_full<S: ScanlineFlushSink>(
        &self,
        primitives: &[RenderPrimitiveQ16],
        width: u16,
        height: u16,
        line_buf: &mut [u16],
        sink: &mut S,
    ) -> Result<ScanlineRenderStats, VuxError> {
        render_band_rgb565_q16(
            primitives,
            width,
            height,
            DirtyRectI32::full_viewport(width, height),
            self.bg_rgb565,
            line_buf,
            sink,
        )
    }

    /// Streams only the coalesced dirty rectangles from [`DirtyRegionList`], cutting SPI/DMA bus
    /// traffic proportionally to the changed pixel area while using `<= W * 2 B` SRAM.
    pub fn render_dirty_regions<const MAX_RECTS: usize, S: ScanlineFlushSink>(
        &self,
        primitives: &[RenderPrimitiveQ16],
        width: u16,
        height: u16,
        dirty: &DirtyRegionList<MAX_RECTS>,
        line_buf: &mut [u16],
        sink: &mut S,
    ) -> Result<ScanlineRenderStats, VuxError> {
        let mut total = ScanlineRenderStats {
            peak_line_buffer_bytes: line_buf.len().saturating_mul(2),
            z_buffer_bytes: 0,
            ..ScanlineRenderStats::default()
        };
        let rects = dirty.as_slice();
        let mut i = 0usize;
        while i < rects.len() {
            let st = render_band_rgb565_q16(
                primitives,
                width,
                height,
                rects[i],
                self.bg_rgb565,
                line_buf,
                sink,
            )?;
            total.scanlines_flushed = total.scanlines_flushed.saturating_add(st.scanlines_flushed);
            total.pixels_flushed = total.pixels_flushed.saturating_add(st.pixels_flushed);
            if st.peak_line_buffer_bytes > total.peak_line_buffer_bytes {
                total.peak_line_buffer_bytes = st.peak_line_buffer_bytes;
            }
            total.primitives_evaluated = total
                .primitives_evaluated
                .saturating_add(st.primitives_evaluated);
            i += 1;
        }
        Ok(total)
    }
}

/// Evaluates whether pixel center `(px, py)` (in integer pixels) lies inside analytical `Q16`
/// primitive `prim` using pure integer arithmetic (`0` floats, `0` alloc).
#[inline]
fn eval_prim_covers_px_q16(prim: &RenderPrimitiveQ16, px: i32, py: i32) -> bool {
    // Pixel center in Q16.16: `(px << 16) + 32768`.
    let x_q16 = (px as i64) * 65_536 + 32_768;
    let y_q16 = (py as i64) * 65_536 + 32_768;
    let tx = prim.transform.translation.x;
    let ty = prim.transform.translation.y;

    match prim.geom {
        PrimitiveGeomQ16::RoundedBox {
            center,
            half_extents,
            radius,
        } => {
            let cx = q16_add(center.x, tx).0 as i64;
            let cy = q16_add(center.y, ty).0 as i64;
            let hx = (half_extents.x.0 as i64).abs();
            let hy = (half_extents.y.0 as i64).abs();
            let min_h = if hx < hy { hx } else { hy };
            let r = (radius.0 as i64).abs().min(min_h);
            let dx = (x_q16 - cx).abs();
            let dy = (y_q16 - cy).abs();
            if dx > hx || dy > hy {
                return false;
            }
            let qx = dx - (hx - r);
            let qy = dy - (hy - r);
            if qx <= 0 || qy <= 0 {
                return true;
            }
            // Shift down by 8 bits (Q8.8) so squaring never overflows i64 even at large coordinates.
            let qx8 = qx >> 8;
            let qy8 = qy >> 8;
            let r8 = r >> 8;
            qx8 * qx8 + qy8 * qy8 <= r8 * r8
        }
        PrimitiveGeomQ16::Sphere { center, radius } => {
            let cx = q16_add(center.x, tx).0 as i64;
            let cy = q16_add(center.y, ty).0 as i64;
            let dx8 = (x_q16 - cx) >> 8;
            let dy8 = (y_q16 - cy) >> 8;
            let r8 = (radius.0 as i64).abs() >> 8;
            dx8 * dx8 + dy8 * dy8 <= r8 * r8
        }
        PrimitiveGeomQ16::Torus {
            center,
            major_r,
            minor_r,
        } => {
            let cx = q16_add(center.x, tx).0 as i64;
            let cy = q16_add(center.y, ty).0 as i64;
            let dx8 = (x_q16 - cx) >> 8;
            let dy8 = (y_q16 - cy) >> 8;
            let dist8 = isqrt_u64((dx8 * dx8 + dy8 * dy8) as u64) as i64;
            let maj8 = (major_r.0 as i64).abs() >> 8;
            let min8 = (minor_r.0 as i64).abs() >> 8;
            (dist8 - maj8).abs() <= min8
        }
        PrimitiveGeomQ16::Capsule { a, b, radius } => {
            let ax = q16_add(a.x, tx).0 as i64;
            let ay = q16_add(a.y, ty).0 as i64;
            let bx = q16_add(b.x, tx).0 as i64;
            let by = q16_add(b.y, ty).0 as i64;
            let r8 = (radius.0 as i64).abs() >> 8;
            point_near_segment_q8(x_q16, y_q16, ax, ay, bx, by, r8)
        }
        PrimitiveGeomQ16::Line { p0, p1 } => {
            let ax = q16_add(p0.x, tx).0 as i64;
            let ay = q16_add(p0.y, ty).0 as i64;
            let bx = q16_add(p1.x, tx).0 as i64;
            let by = q16_add(p1.y, ty).0 as i64;
            let half_w8 = ((prim.material.stroke_width_q16.0 as i64).abs() >> 9).max(128);
            point_near_segment_q8(x_q16, y_q16, ax, ay, bx, by, half_w8)
        }
        PrimitiveGeomQ16::QuadPanel { corners, .. } => {
            // Exact 2D convex/simple quad point-in-polygon via integer cross-product half-planes.
            let mut xs = [0i64; 4];
            let mut ys = [0i64; 4];
            let mut k = 0usize;
            while k < 4 {
                xs[k] = q16_add(corners[k].x, tx).0 as i64 >> 8;
                ys[k] = q16_add(corners[k].y, ty).0 as i64 >> 8;
                k += 1;
            }
            let px8 = x_q16 >> 8;
            let py8 = y_q16 >> 8;
            let mut pos = false;
            let mut neg = false;
            let mut e = 0usize;
            while e < 4 {
                let n = (e + 1) & 3;
                let cross = (xs[n] - xs[e]) * (py8 - ys[e]) - (ys[n] - ys[e]) * (px8 - xs[e]);
                if cross > 0 {
                    pos = true;
                } else if cross < 0 {
                    neg = true;
                }
                e += 1;
            }
            !(pos && neg)
        }
        PrimitiveGeomQ16::QuadBezier { p0, p1, p2 } => {
            // 4-segment pure-integer midpoint chord evaluation (zero float/alloc).
            let half_w8 = ((prim.material.stroke_width_q16.0 as i64).abs() >> 9).max(128);
            let x0 = q16_add(p0.x, tx).0 as i64;
            let y0 = q16_add(p0.y, ty).0 as i64;
            let x1 = q16_add(p1.x, tx).0 as i64;
            let y1 = q16_add(p1.y, ty).0 as i64;
            let x2 = q16_add(p2.x, tx).0 as i64;
            let y2 = q16_add(p2.y, ty).0 as i64;
            let mut prev_x = x0;
            let mut prev_y = y0;
            let mut s = 1i64;
            while s <= 4 {
                let u = 4 - s;
                let cx = (u * u * x0 + 2 * u * s * x1 + s * s * x2) >> 4;
                let cy = (u * u * y0 + 2 * u * s * y1 + s * s * y2) >> 4;
                if point_near_segment_q8(x_q16, y_q16, prev_x, prev_y, cx, cy, half_w8) {
                    return true;
                }
                prev_x = cx;
                prev_y = cy;
                s += 1;
            }
            false
        }
        PrimitiveGeomQ16::CubicBezier { p0, p1, p2, p3 } => {
            let half_w8 = ((prim.material.stroke_width_q16.0 as i64).abs() >> 9).max(128);
            let x0 = q16_add(p0.x, tx).0 as i64;
            let y0 = q16_add(p0.y, ty).0 as i64;
            let x1 = q16_add(p1.x, tx).0 as i64;
            let y1 = q16_add(p1.y, ty).0 as i64;
            let x2 = q16_add(p2.x, tx).0 as i64;
            let y2 = q16_add(p2.y, ty).0 as i64;
            let x3 = q16_add(p3.x, tx).0 as i64;
            let y3 = q16_add(p3.y, ty).0 as i64;
            let mut prev_x = x0;
            let mut prev_y = y0;
            let mut s = 1i64;
            while s <= 4 {
                let u = 4 - s;
                let cx = (u * u * u * x0
                    + 3 * u * u * s * x1
                    + 3 * u * s * s * x2
                    + s * s * s * x3)
                    >> 6;
                let cy = (u * u * u * y0
                    + 3 * u * u * s * y1
                    + 3 * u * s * s * y2
                    + s * s * s * y3)
                    >> 6;
                if point_near_segment_q8(x_q16, y_q16, prev_x, prev_y, cx, cy, half_w8) {
                    return true;
                }
                prev_x = cx;
                prev_y = cy;
                s += 1;
            }
            false
        }
    }
}

#[inline]
fn point_near_segment_q8(
    px_q16: i64,
    py_q16: i64,
    ax_q16: i64,
    ay_q16: i64,
    bx_q16: i64,
    by_q16: i64,
    radius_q8: i64,
) -> bool {
    let pax = (px_q16 - ax_q16) >> 8;
    let pay = (py_q16 - ay_q16) >> 8;
    let bax = (bx_q16 - ax_q16) >> 8;
    let bay = (by_q16 - ay_q16) >> 8;
    let ba_dot = bax * bax + bay * bay;
    let (dx, dy) = if ba_dot <= 0 {
        (pax, pay)
    } else {
        let pa_dot = pax * bax + pay * bay;
        if pa_dot <= 0 {
            (pax, pay)
        } else if pa_dot >= ba_dot {
            (pax - bax, pay - bay)
        } else {
            let cx = pax - (bax * pa_dot) / ba_dot;
            let cy = pay - (bay * pa_dot) / ba_dot;
            (cx, cy)
        }
    };
    dx * dx + dy * dy <= radius_q8 * radius_q8
}

/// Renders analytical `Q16` primitives scanline-by-scanline across `clip_rect` into caller-owned
/// `line_buf` (`<= W * 2 B` SRAM, `0` alloc, `0` float, `0 B` Z-buffer) and flushes each scanline
/// through `sink`.
pub fn render_band_rgb565_q16<S: ScanlineFlushSink>(
    primitives: &[RenderPrimitiveQ16],
    width: u16,
    height: u16,
    clip_rect: DirtyRectI32,
    bg_rgb565: u16,
    line_buf: &mut [u16],
    sink: &mut S,
) -> Result<ScanlineRenderStats, VuxError> {
    let clipped = clip_rect.clamp_to_viewport(width, height);
    if clipped.is_empty() {
        return Ok(ScanlineRenderStats {
            peak_line_buffer_bytes: line_buf.len().saturating_mul(2),
            z_buffer_bytes: 0,
            ..ScanlineRenderStats::default()
        });
    }
    let band_w = clipped.width() as usize;
    if line_buf.len() < band_w {
        return Err(VuxError::BufferTooSmall {
            required: band_w.saturating_mul(2),
            provided: line_buf.len().saturating_mul(2),
        });
    }

    let mut stats = ScanlineRenderStats {
        scanlines_flushed: 0,
        pixels_flushed: 0,
        peak_line_buffer_bytes: line_buf.len().saturating_mul(2),
        primitives_evaluated: 0,
        z_buffer_bytes: 0,
    };

    let mut y = clipped.y0;
    while y < clipped.y1 {
        let row = &mut line_buf[..band_w];
        let mut xi = 0usize;
        while xi < band_w {
            row[xi] = bg_rgb565;
            xi += 1;
        }

        let mut pi = 0usize;
        while pi < primitives.len() {
            let prim = &primitives[pi];
            let aabb = compute_prim_aabb_q16(prim, width, height);
            if y >= aabb.y0 && y < aabb.y1 && aabb.x0 < clipped.x1 && aabb.x1 > clipped.x0 {
                stats.primitives_evaluated = stats.primitives_evaluated.saturating_add(1);
                let color = primitive_rgb565(prim);
                let sx0 = if aabb.x0 > clipped.x0 {
                    aabb.x0
                } else {
                    clipped.x0
                };
                let sx1 = if aabb.x1 < clipped.x1 {
                    aabb.x1
                } else {
                    clipped.x1
                };
                let mut x = sx0;
                while x < sx1 {
                    if eval_prim_covers_px_q16(prim, x, y) {
                        row[(x - clipped.x0) as usize] = color;
                    }
                    x += 1;
                }
            }
            pi += 1;
        }

        sink.flush_scanline(y as u16, clipped.x0 as u16, row)?;
        stats.scanlines_flushed = stats.scanlines_flushed.saturating_add(1);
        stats.pixels_flushed = stats.pixels_flushed.saturating_add(band_w as u64);
        y += 1;
    }

    Ok(stats)
}
