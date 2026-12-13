//! Backend 1 (Class 0): `#![no_std]` Pure-Integer Unicode Braille (`U+2800..U+28FF`) &
//! 7-bit ASCII Terminal Renderer (`VUX-SPEC-03` §3.5.2).
//!
//! Architectural guarantees:
//! - `#![no_std]` and `#![forbid(unsafe_code)]` unconditionally.
//! - ZERO floating-point instructions and ZERO heap allocations in `render_q16`.
//! - ZERO Z-buffer bytes (Tier 2 `RenderBspSliceQ30` Back-to-Front Painter's order).
//! - Exact `80x24` monochrome UTF-8 frame = `5,784 B <= 8,192 B` (`24 * (80 * 3 + 1)`).
//! - Optional 7-bit pure ASCII mode (`ascii_only = true`, `80x24 = 1,944 B`).
//! - Optional run-length delta ANSI SGR with automatic degradation (`24bit -> 8bit -> 4bit -> mono`)
//!   strictly enforcing `<= max_frame_bytes` (`8,192 B` default).

#[cfg(all(feature = "f64", feature = "alloc"))]
use alloc::vec;

use vux_bsp::{BspTraverseOrder, RenderBspSliceQ30};
use vux_font::flatten_glyph_mode1_q16;
use vux_math::{
    AluCycleCounter, DisplayClass, PrimitiveGeomQ16, Q16, Q16_ONE, Q16_ZERO, Q30, RenderInputQ16,
    RenderPrimitiveQ16, Vec2Q16, Vec3Q16, VuxError, flatten_cubic_q16, flatten_quad_q16, q16_add,
    q16_mul, q16_sub, sha256,
};

#[cfg(feature = "splat_q16")]
use crate::mono_1bit::{MAX_Q16_SUMMARY_SPLATS, q16_splat_2sigma_ring, q16_splat_3sigma_radii};
#[cfg(feature = "splat_q16")]
use vux_math::ViewportQ16;
#[cfg(feature = "splat_q16")]
use vux_math::splat::GaussianSplat2DQ16;

use crate::backend::{
    BackendId, NoStdBackend, RenderReportQ16, clamp_screen_coord_i32, clip_segment_near_q16,
    project_cam_point_q16, project_world_point_q16, q16_to_px_i32, transform_point_q16,
    world_to_camera_q16,
};
use crate::mono_1bit::{BAYER_1BIT_THRESH, TRIG16_Q30, clip_line_i32, convex_hull_8_i32};

#[cfg(all(feature = "f64", feature = "alloc"))]
use crate::backend::{
    DisplayBackend, RenderInput, RenderOutput, quantize_scene_to_q16_with_glyph_grid,
    validate_render_input_finite,
};

/// Default hard byte ceiling for a Class 0 `80x24` terminal frame (`<= 8,192 B`).
pub const BRAILLE_MAX_FRAME_BYTES: usize = 8_192;

/// Stack tile cell capacity (`80 * 24 = 1,920` cells -> 3.8 KB stack total, fits comfortably in 16 KB SRAM).
const TILE_MAX_CELLS: usize = 80 * 24;

/// Unicode Braille dot bit mask indexed by `[dy in 0..4][dx in 0..2]`.
const BRAILLE_DOT_BIT: [[u8; 2]; 4] = [
    [0x01, 0x08],
    [0x02, 0x10],
    [0x04, 0x20],
    [0x40, 0x80],
];

/// Pure 7-bit ASCII 9-level luminance density ramp indexed by cell dot count `0..=8`.
const ASCII_RAMP: [u8; 9] = *b" .:-=+*#@";

/// ANSI SGR color emission tier for Class 0 terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrailleAnsiMode {
    /// Strict monochrome UTF-8 Braille (no ANSI escapes; `80x24 = 5,784 B`).
    Mono,
    /// 4-bit ANSI SGR foreground (`\x1b[30m`..`\x1b[97m`).
    Ansi4Bit,
    /// 8-bit 256-color grayscale ANSI SGR (`\x1b[38;5;Nm`).
    Ansi8Bit,
    /// 24-bit TrueColor grayscale ANSI SGR (`\x1b[38;2;R;G;Bm`).
    Ansi24Bit,
}

impl BrailleAnsiMode {
    #[inline]
    const fn degrade(self) -> Option<Self> {
        match self {
            Self::Ansi24Bit => Some(Self::Ansi8Bit),
            Self::Ansi8Bit => Some(Self::Ansi4Bit),
            Self::Ansi4Bit => Some(Self::Mono),
            Self::Mono => None,
        }
    }
}

/// Class 0 Braille/ASCII Terminal Display Backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrailleTtyBackend {
    /// When `true`, emits strictly 7-bit ASCII (`0x20..=0x7E` + `\n`) instead of UTF-8 Braille.
    pub ascii_only: bool,
    /// ANSI escape degradation starting tier (automatically degrades down to `Mono` to fit `max_frame_bytes`).
    pub ansi_mode: BrailleAnsiMode,
    /// Maximum target byte budget for ANSI escape auto-degradation (default `8,192 B`).
    pub max_frame_bytes: usize,
}

impl Default for BrailleTtyBackend {
    #[inline]
    fn default() -> Self {
        Self::mono()
    }
}

impl BrailleTtyBackend {
    /// Standard monochrome Unicode Braille backend (`80x24 = 5,784 B <= 8,192 B`).
    #[inline]
    pub const fn mono() -> Self {
        Self {
            ascii_only: false,
            ansi_mode: BrailleAnsiMode::Mono,
            max_frame_bytes: BRAILLE_MAX_FRAME_BYTES,
        }
    }

    /// Strict 7-bit ASCII terminal backend (`80x24 = 1,944 B`).
    #[inline]
    pub const fn ascii() -> Self {
        Self {
            ascii_only: true,
            ansi_mode: BrailleAnsiMode::Mono,
            max_frame_bytes: BRAILLE_MAX_FRAME_BYTES,
        }
    }

    /// ANSI SGR colored Braille backend with automatic degradation (`24bit -> 8bit -> 4bit -> mono`).
    #[inline]
    pub const fn ansi(mode: BrailleAnsiMode) -> Self {
        Self {
            ascii_only: false,
            ansi_mode: mode,
            max_frame_bytes: BRAILLE_MAX_FRAME_BYTES,
        }
    }

    /// Computes exact minimum monochrome output byte count for `(cols, rows)`.
    pub fn min_bytes(&self, cols: u32, rows: u32) -> Result<usize, VuxError> {
        if cols < 2 || rows < 2 {
            return Ok(0);
        }
        let c = cols as usize;
        let r = rows as usize;
        let cell_bytes: usize = if self.ascii_only { 1 } else { 3 };
        let row_bytes = c
            .checked_mul(cell_bytes)
            .and_then(|v| v.checked_add(1))
            .ok_or(VuxError::DomainOverflow)?;
        r.checked_mul(row_bytes).ok_or(VuxError::DomainOverflow)
    }
}

/// Fixed-stack zero-alloc Braille subpixel tile covering cell rectangle `[c0..c0+tw) x [r0..r0+th)`.
struct BrailleTile<'a> {
    masks: &'a mut [u8],
    lumas: &'a mut [u8],
    col0: i32,
    row0: i32,
    tile_w: i32,
    tile_h: i32,
    full_dot_w: i32,
    full_dot_h: i32,
}

impl<'a> BrailleTile<'a> {
    fn clear(&mut self, bg_luma: u16, counter: &mut AluCycleCounter) {
        let bg_u8 = (bg_luma >> 8) as u8;
        let cell_count = (self.tile_w as usize) * (self.tile_h as usize);
        let mut i = 0usize;
        while i < cell_count {
            self.masks[i] = 0;
            self.lumas[i] = bg_u8;
            i += 1;
        }
        counter.mem_op += (cell_count * 2) as u64;
        if bg_luma > 0 {
            let y0 = self.row0 * 4;
            let y1 = y0 + self.tile_h * 4;
            let x0 = self.col0 * 2;
            let x1 = x0 + self.tile_w * 2;
            let mut dy = y0;
            while dy < y1 {
                let mut dx = x0;
                while dx < x1 {
                    self.set_dot(dx, dy, bg_luma, counter);
                    dx += 1;
                }
                dy += 1;
            }
        }
    }

    #[inline]
    fn set_dot(&mut self, dx: i32, dy: i32, luma_u16: u16, counter: &mut AluCycleCounter) {
        let min_dx = self.col0 * 2;
        let max_dx = min_dx + self.tile_w * 2;
        let min_dy = self.row0 * 4;
        let max_dy = min_dy + self.tile_h * 4;
        if dx < min_dx || dx >= max_dx || dy < min_dy || dy >= max_dy {
            return;
        }
        let lx = dx - min_dx;
        let ly = dy - min_dy;
        let cx = (lx >> 1) as usize;
        let cy = (ly >> 2) as usize;
        let cell_idx = cy * (self.tile_w as usize) + cx;
        let bit = BRAILLE_DOT_BIT[(ly & 3) as usize][(lx & 1) as usize];
        let on = luma_u16 > BAYER_1BIT_THRESH[(dy & 3) as usize][(dx & 3) as usize];
        if on {
            self.masks[cell_idx] |= bit;
            let l8 = (luma_u16 >> 8) as u8;
            if l8 > self.lumas[cell_idx] {
                self.lumas[cell_idx] = l8;
            }
        } else {
            // Painter's occlusion: dark foreground clears background dots!
            self.masks[cell_idx] &= !bit;
        }
        counter.alu_32 += 5;
        counter.mem_op += 2;
        counter.branch += 2;
    }

    #[inline]
    fn fill_hline(
        &mut self,
        y: i32,
        x_start: i32,
        x_end: i32,
        luma_u16: u16,
        counter: &mut AluCycleCounter,
    ) {
        let min_dy = self.row0 * 4;
        let max_dy = min_dy + self.tile_h * 4;
        if y < min_dy || y >= max_dy {
            return;
        }
        let mut x0 = x_start;
        let mut x1 = x_end;
        if x0 > x1 {
            core::mem::swap(&mut x0, &mut x1);
        }
        let min_dx = self.col0 * 2;
        let max_dx = min_dx + self.tile_w * 2 - 1;
        if x1 < min_dx || x0 > max_dx {
            return;
        }
        if x0 < min_dx {
            x0 = min_dx;
        }
        if x1 > max_dx {
            x1 = max_dx;
        }
        let mut x = x0;
        while x <= x1 {
            self.set_dot(x, y, luma_u16, counter);
            x += 1;
        }
    }

    fn draw_line(
        &mut self,
        x0_in: i32,
        y0_in: i32,
        x1_in: i32,
        y1_in: i32,
        luma_u16: u16,
        counter: &mut AluCycleCounter,
    ) {
        let min_dx = self.col0 * 2;
        let min_dy = self.row0 * 4;
        let tw_d = self.tile_w * 2 - 1;
        let th_d = self.tile_h * 4 - 1;
        let Some((mut lx0, mut ly0, lx1, ly1)) = clip_line_i32(
            x0_in.saturating_sub(min_dx),
            y0_in.saturating_sub(min_dy),
            x1_in.saturating_sub(min_dx),
            y1_in.saturating_sub(min_dy),
            tw_d,
            th_d,
        ) else {
            return;
        };
        let dx = (lx1 - lx0).abs();
        let dy = -(ly1 - ly0).abs();
        let sx: i32 = if lx0 < lx1 { 1 } else { -1 };
        let sy: i32 = if ly0 < ly1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.set_dot(lx0 + min_dx, ly0 + min_dy, luma_u16, counter);
            if lx0 == lx1 && ly0 == ly1 {
                break;
            }
            let e2 = err << 1;
            if e2 >= dy {
                err += dy;
                lx0 += sx;
            }
            if e2 <= dx {
                err += dx;
                ly0 += sy;
            }
            counter.alu_32 += 5;
            counter.branch += 3;
        }
    }

    fn fill_circle(
        &mut self,
        cx: i32,
        cy: i32,
        radius: i32,
        luma_u16: u16,
        counter: &mut AluCycleCounter,
    ) {
        if radius <= 0 {
            self.set_dot(cx, cy, luma_u16, counter);
            return;
        }
        let r = radius.min(4096);
        let mut x = r;
        let mut y = 0;
        let mut d = 1 - r;
        while x >= y {
            self.fill_hline(cy + y, cx - x, cx + x, luma_u16, counter);
            if y != 0 {
                self.fill_hline(cy - y, cx - x, cx + x, luma_u16, counter);
            }
            if x != y {
                self.fill_hline(cy + x, cx - y, cx + y, luma_u16, counter);
                self.fill_hline(cy - x, cx - y, cx + y, luma_u16, counter);
            }
            y += 1;
            if d < 0 {
                d += (y << 1) + 1;
            } else {
                x -= 1;
                d += ((y - x) << 1) + 1;
            }
        }
    }

    fn fill_convex_poly(
        &mut self,
        verts: &[(i32, i32)],
        luma_u16: u16,
        counter: &mut AluCycleCounter,
    ) {
        let n = verts.len();
        if !(3..=16).contains(&n) {
            return;
        }
        let min_dy = self.row0 * 4;
        let max_dy = min_dy + self.tile_h * 4 - 1;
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
        if y_max < min_dy || y_min > max_dy {
            return;
        }
        let y_start = if y_min < min_dy { min_dy } else { y_min };
        let y_end = if y_max > max_dy { max_dy } else { y_max };

        #[derive(Clone, Copy)]
        struct Edge {
            y0: i32,
            y1: i32,
            x_cur: i32,
            dx_step: i32,
        }
        let mut edges = [Edge {
            y0: 0,
            y1: 0,
            x_cur: 0,
            dx_step: 0,
        }; 16];
        let mut ec = 0usize;

        let mut e = 0usize;
        while e < n {
            let a = verts[e];
            let b = verts[(e + 1) % n];
            if a.1 != b.1 {
                let (top, bot) = if a.1 < b.1 { (a, b) } else { (b, a) };
                if bot.1 >= y_start && top.1 <= y_end {
                    let dy = bot.1 - top.1;
                    let dx = (bot.0 - top.0).clamp(-200_000, 200_000);
                    let step = (dx << 12) / dy;
                    let mut x_cur = top.0.clamp(-200_000, 200_000) << 12;
                    let mut ey0 = top.1;
                    if ey0 < y_start {
                        x_cur = x_cur.saturating_add(step.saturating_mul(y_start - ey0));
                        ey0 = y_start;
                    }
                    edges[ec] = Edge {
                        y0: ey0,
                        y1: bot.1,
                        x_cur,
                        dx_step: step,
                    };
                    ec += 1;
                }
            }
            e += 1;
        }
        if ec < 2 {
            return;
        }

        let mut y = y_start;
        while y <= y_end {
            let mut x_lo = i32::MAX;
            let mut x_hi = i32::MIN;
            let mut k = 0usize;
            while k < ec {
                let ed = &mut edges[k];
                if y >= ed.y0 && y < ed.y1 {
                    let xi = ed.x_cur >> 12;
                    if xi < x_lo {
                        x_lo = xi;
                    }
                    if xi > x_hi {
                        x_hi = xi;
                    }
                    ed.x_cur = ed.x_cur.saturating_add(ed.dx_step);
                }
                k += 1;
            }
            if x_lo <= x_hi {
                self.fill_hline(y, x_lo, x_hi, luma_u16, counter);
            }
            y += 1;
        }
    }
}

/// Rasterizes one `RenderPrimitiveQ16` into `BrailleTile` in pure Q16/i32 math.
fn draw_prim_to_tile(
    tile: &mut BrailleTile<'_>,
    prim: &RenderPrimitiveQ16,
    input: &RenderInputQ16<'_>,
    counter: &mut AluCycleCounter,
) {
    let dw = tile.full_dot_w;
    let dh = tile.full_dot_h;
    let cam = &input.camera;
    let xf = &prim.transform;
    let fill_luma = prim.material.fill_luma_u16;
    let stroke_luma = prim.material.stroke_luma_u16;
    let stroke_only = prim.material.is_stroke_only();
    let has_stroke = prim.material.stroke_width_q16.0 > 0 || stroke_only;
    let tol_q16 = Q16(1 << 15);

    match prim.geom {
        PrimitiveGeomQ16::Line { p0, p1 } => {
            let ca = world_to_camera_q16(cam, transform_point_q16(xf, p0), Some(counter));
            let cb = world_to_camera_q16(cam, transform_point_q16(xf, p1), Some(counter));
            if let Some((a, b)) = clip_segment_near_q16(ca, cb, cam.z_near, Some(counter))
                && let (Some(sa), Some(sb)) = (
                    project_cam_point_q16(cam, a, dw, dh, Some(counter)),
                    project_cam_point_q16(cam, b, dw, dh, Some(counter)),
                )
            {
                let luma = if stroke_luma > 0 { stroke_luma } else { fill_luma };
                tile.draw_line(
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
                project_world_point_q16(cam, transform_point_q16(xf, p0), dw, dh, Some(counter)),
                project_world_point_q16(cam, transform_point_q16(xf, p1), dw, dh, Some(counter)),
                project_world_point_q16(cam, transform_point_q16(xf, p2), dw, dh, Some(counter)),
            ) {
                let luma = if stroke_luma > 0 { stroke_luma } else { fill_luma };
                let _ = flatten_quad_q16([s0, s1, s2], tol_q16, true, None, |a, b| {
                    tile.draw_line(
                        q16_to_px_i32(a.x),
                        q16_to_px_i32(a.y),
                        q16_to_px_i32(b.x),
                        q16_to_px_i32(b.y),
                        luma,
                        counter,
                    );
                });
            }
        }
        PrimitiveGeomQ16::CubicBezier { p0, p1, p2, p3 } => {
            if let (Some(s0), Some(s1), Some(s2), Some(s3)) = (
                project_world_point_q16(cam, transform_point_q16(xf, p0), dw, dh, Some(counter)),
                project_world_point_q16(cam, transform_point_q16(xf, p1), dw, dh, Some(counter)),
                project_world_point_q16(cam, transform_point_q16(xf, p2), dw, dh, Some(counter)),
                project_world_point_q16(cam, transform_point_q16(xf, p3), dw, dh, Some(counter)),
            ) {
                let luma = if stroke_luma > 0 { stroke_luma } else { fill_luma };
                let _ = flatten_cubic_q16([s0, s1, s2, s3], tol_q16, true, None, |a, b| {
                    tile.draw_line(
                        q16_to_px_i32(a.x),
                        q16_to_px_i32(a.y),
                        q16_to_px_i32(b.x),
                        q16_to_px_i32(b.y),
                        luma,
                        counter,
                    );
                });
            }
        }
        PrimitiveGeomQ16::Sphere { center, radius } => {
            let wc = transform_point_q16(xf, center);
            let we = transform_point_q16(
                xf,
                Vec3Q16::new(q16_add(center.x, radius), center.y, center.z),
            );
            if let (Some(sc), Some(se)) = (
                project_world_point_q16(cam, wc, dw, dh, Some(counter)),
                project_world_point_q16(cam, we, dw, dh, Some(counter)),
            ) {
                let cx = q16_to_px_i32(sc.x);
                let cy = q16_to_px_i32(sc.y);
                let r = (q16_to_px_i32(se.x) - cx)
                    .abs()
                    .max((q16_to_px_i32(se.y) - cy).abs())
                    .max(1);
                if !stroke_only {
                    tile.fill_circle(cx, cy, r, fill_luma, counter);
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
                if let Some(sp) =
                    project_world_point_q16(cam, transform_point_q16(xf, corner), dw, dh, Some(counter))
                {
                    proj[p_len] = (
                        clamp_screen_coord_i32(q16_to_px_i32(sp.x), dw),
                        clamp_screen_coord_i32(q16_to_px_i32(sp.y), dh),
                    );
                    p_len += 1;
                }
                i += 1;
            }
            if p_len >= 3 {
                let mut hull = [(0i32, 0i32); 16];
                let h_len = convex_hull_8_i32(&proj[..p_len], &mut hull);
                if !stroke_only && h_len >= 3 {
                    tile.fill_convex_poly(&hull[..h_len], fill_luma, counter);
                }
                if has_stroke && h_len >= 2 {
                    let mut e = 0usize;
                    while e < h_len {
                        let a = hull[e];
                        let b = hull[(e + 1) % h_len];
                        tile.draw_line(a.0, a.1, b.0, b.1, stroke_luma, counter);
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
                if let Some(sp) = project_world_point_q16(
                    cam,
                    transform_point_q16(xf, corners[i]),
                    dw,
                    dh,
                    Some(counter),
                ) {
                    poly[p_len] = (
                        clamp_screen_coord_i32(q16_to_px_i32(sp.x), dw),
                        clamp_screen_coord_i32(q16_to_px_i32(sp.y), dh),
                    );
                    p_len += 1;
                }
                i += 1;
            }
            if p_len >= 3 {
                if !stroke_only {
                    tile.fill_convex_poly(&poly[..p_len], fill_luma, counter);
                }
                if has_stroke {
                    let mut e = 0usize;
                    while e < p_len {
                        let a = poly[e];
                        let b = poly[(e + 1) % p_len];
                        tile.draw_line(a.0, a.1, b.0, b.1, stroke_luma, counter);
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
                project_world_point_q16(cam, wa, dw, dh, Some(counter)),
                project_world_point_q16(cam, wb, dw, dh, Some(counter)),
            ) {
                let ax = q16_to_px_i32(sa.x);
                let ay = q16_to_px_i32(sa.y);
                let bx = q16_to_px_i32(sb.x);
                let by = q16_to_px_i32(sb.y);
                let r = if let Some(sr) = project_world_point_q16(cam, wr, dw, dh, Some(counter)) {
                    (q16_to_px_i32(sr.x) - ax)
                        .abs()
                        .max((q16_to_px_i32(sr.y) - ay).abs())
                        .clamp(1, 256)
                } else {
                    1
                };
                tile.fill_circle(ax, ay, r, fill_luma, counter);
                tile.fill_circle(bx, by, r, fill_luma, counter);
                tile.draw_line(ax, ay, bx, by, fill_luma, counter);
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
                if let Some(sp) =
                    project_world_point_q16(cam, transform_point_q16(xf, pt), dw, dh, Some(counter))
                {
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
                    tile.draw_line(a.0, a.1, b.0, b.1, luma, counter);
                    e += 1;
                }
            }
        }
    }
}

/// Rasterizes Mode 1 Q16 glyphs into `BrailleTile` (zero floats, zero alloc).
fn draw_glyphs_to_tile(
    tile: &mut BrailleTile<'_>,
    input: &RenderInputQ16<'_>,
    counter: &mut AluCycleCounter,
) -> u32 {
    let tol_q16 = Q16(1 << 15);
    let mut drawn = 0u32;

    let mut draw_one = |glyph_idx: u16, pen_x: Q16, pen_y: Q16, scale_q16: Q16, luma: u16| {
        if scale_q16.0 <= 0 {
            return;
        }
        flatten_glyph_mode1_q16(
            glyph_idx,
            Vec2Q16::new(Q16_ZERO, Q16_ZERO),
            scale_q16,
            tol_q16,
            |a, b| {
                let x0 = q16_to_px_i32(q16_add(pen_x, a.x));
                let y0 = q16_to_px_i32(q16_sub(pen_y, a.y));
                let x1 = q16_to_px_i32(q16_add(pen_x, b.x));
                let y1 = q16_to_px_i32(q16_sub(pen_y, b.y));
                tile.draw_line(x0, y0, x1, y1, luma, counter);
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
                draw_one(g.glyph_idx, g.pen_x, g.pen_y, sc, run.luma_u16);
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
            draw_one(g.glyph_idx, g.pen_x, g.pen_y, sc, default_luma);
            gi += 1;
        }
    }

    drawn
}

/// Appends decimal `u8` (`0..=255`) into `buf` safely, returning `None` if capacity exceeded.
fn push_u8_dec(buf: &mut [u8], mut pos: usize, val: u8, limit: usize) -> Option<usize> {
    let mut digits = [0u8; 3];
    let mut len = 0usize;
    let mut v = val;
    if v == 0 {
        digits[0] = b'0';
        len = 1;
    } else {
        while v > 0 {
            digits[len] = b'0' + (v % 10);
            v /= 10;
            len += 1;
        }
    }
    if pos + len > limit {
        return None;
    }
    let mut i = len;
    while i > 0 {
        i -= 1;
        buf[pos] = digits[i];
        pos += 1;
    }
    Some(pos)
}

#[inline]
fn push_bytes(buf: &mut [u8], pos: usize, src: &[u8], limit: usize) -> Option<usize> {
    let end = pos.checked_add(src.len())?;
    if end > limit {
        return None;
    }
    buf[pos..end].copy_from_slice(src);
    Some(end)
}

/// Emits one ANSI SGR foreground escape sequence for quantized luminance bucket `luma8`.
fn push_ansi_sgr(
    buf: &mut [u8],
    pos: usize,
    mode: BrailleAnsiMode,
    luma8: u8,
    limit: usize,
) -> Option<usize> {
    match mode {
        BrailleAnsiMode::Mono => Some(pos),
        BrailleAnsiMode::Ansi4Bit => {
            let code: &[u8] = if luma8 < 64 {
                b"\x1b[90m"
            } else if luma8 < 160 {
                b"\x1b[37m"
            } else {
                b"\x1b[97m"
            };
            push_bytes(buf, pos, code, limit)
        }
        BrailleAnsiMode::Ansi8Bit => {
            // 24-step xterm grayscale ramp 232..=255
            let g = 232u8 + ((luma8 as u16 * 23) / 255) as u8;
            let p = push_bytes(buf, pos, b"\x1b[38;5;", limit)?;
            let p = push_u8_dec(buf, p, g, limit)?;
            push_bytes(buf, p, b"m", limit)
        }
        BrailleAnsiMode::Ansi24Bit => {
            let p = push_bytes(buf, pos, b"\x1b[38;2;", limit)?;
            let p = push_u8_dec(buf, p, luma8, limit)?;
            let p = push_bytes(buf, p, b";", limit)?;
            let p = push_u8_dec(buf, p, luma8, limit)?;
            let p = push_bytes(buf, p, b";", limit)?;
            let p = push_u8_dec(buf, p, luma8, limit)?;
            push_bytes(buf, p, b"m", limit)
        }
    }
}

/// Quantizes `luma8` to the equivalence bucket of `mode` for run-length delta SGR emission.
#[inline]
const fn ansi_bucket(mode: BrailleAnsiMode, luma8: u8) -> u8 {
    match mode {
        BrailleAnsiMode::Mono => 0,
        BrailleAnsiMode::Ansi4Bit => {
            if luma8 < 64 {
                0
            } else if luma8 < 160 {
                1
            } else {
                2
            }
        }
        BrailleAnsiMode::Ansi8Bit => ((luma8 as u16 * 23) / 255) as u8,
        BrailleAnsiMode::Ansi24Bit => luma8 & 0xF0, // 16-level perceptual quant for compact RLE
    }
}

/// Emits a rendered tile into `out_buf`, returning `Some(new_pos)` or `None` if `limit` exceeded.
#[allow(clippy::too_many_arguments)]
fn emit_tile_rows(
    masks: &[u8],
    lumas: &[u8],
    tile_w: usize,
    tile_h: usize,
    is_row_end: bool,
    ascii_only: bool,
    ansi_mode: BrailleAnsiMode,
    out_buf: &mut [u8],
    mut pos: usize,
    limit: usize,
) -> Option<usize> {
    let mut r = 0usize;
    while r < tile_h {
        let mut active_bucket: Option<u8> = None;
        let mut c = 0usize;
        while c < tile_w {
            let idx = r * tile_w + c;
            let mask = masks[idx];
            if ascii_only {
                let dots = mask.count_ones() as usize;
                if pos >= limit {
                    return None;
                }
                out_buf[pos] = ASCII_RAMP[dots.min(8)];
                pos += 1;
            } else {
                if ansi_mode != BrailleAnsiMode::Mono {
                    let b = ansi_bucket(ansi_mode, lumas[idx]);
                    if active_bucket != Some(b) {
                        pos = push_ansi_sgr(out_buf, pos, ansi_mode, lumas[idx], limit)?;
                        active_bucket = Some(b);
                    }
                }
                // Exact UTF-8 encoding of U+2800 | mask: [0xE2, 0xA0 | (m>>6), 0x80 | (m&0x3F)]
                if pos + 3 > limit {
                    return None;
                }
                out_buf[pos] = 0xE2;
                out_buf[pos + 1] = 0xA0 | (mask >> 6);
                out_buf[pos + 2] = 0x80 | (mask & 0x3F);
                pos += 3;
            }
            c += 1;
        }
        if is_row_end {
            if !ascii_only && active_bucket.is_some() {
                pos = push_bytes(out_buf, pos, b"\x1b[0m", limit)?;
            }
            if pos >= limit {
                return None;
            }
            out_buf[pos] = b'\n';
            pos += 1;
        }
        r += 1;
    }
    Some(pos)
}

impl NoStdBackend for BrailleTtyBackend {
    #[inline]
    fn backend_id(&self) -> BackendId {
        BackendId::BrailleTty
    }

    #[inline]
    fn display_class(&self) -> DisplayClass {
        DisplayClass::Class0BrailleTty
    }

    fn render_q16(
        &self,
        input: &RenderInputQ16<'_>,
        bsp: Option<&RenderBspSliceQ30<'_>>,
        out_buf: &mut [u8],
    ) -> Result<RenderReportQ16, VuxError> {
        let cols = input.viewport.width as usize;
        let rows = input.viewport.height as usize;
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderReportQ16::empty_semantic(
                BackendId::BrailleTty,
                cols as u32,
                rows as u32,
            ));
        }

        let min_req = self.min_bytes(cols as u32, rows as u32)?;
        if out_buf.len() < min_req {
            return Err(VuxError::BufferTooSmall {
                required: min_req,
                provided: out_buf.len(),
            });
        }

        // Fixed stack tile buffers (3.8 KB total, ZERO heap allocations!)
        let mut tile_masks = [0u8; TILE_MAX_CELLS];
        let mut tile_lumas = [0u8; TILE_MAX_CELLS];

        let full_dot_w = (cols as i32).saturating_mul(2);
        let full_dot_h = (rows as i32).saturating_mul(4);

        let mut counter = AluCycleCounter::new();
        let mut primitives_drawn = 0u32;
        let mut glyphs_drawn = 0u32;
        let mut max_depth = 0u8;

        // Fast single-tile path for standard <= 80x24 terminals (supports ANSI auto-degradation!)
        if cols * rows <= TILE_MAX_CELLS {
            {
                let mut tile = BrailleTile {
                    masks: &mut tile_masks[..cols * rows],
                    lumas: &mut tile_lumas[..cols * rows],
                    col0: 0,
                    row0: 0,
                    tile_w: cols as i32,
                    tile_h: rows as i32,
                    full_dot_w,
                    full_dot_h,
                };
                tile.clear(input.bg_luma_u16, &mut counter);

                if let Some(tree) = bsp {
                    max_depth = tree.traverse_q16_with_stats(
                        input.camera.eye,
                        BspTraverseOrder::BackToFront,
                        |prim_idx| {
                            let idx = prim_idx as usize;
                            if idx < input.primitives.len() {
                                draw_prim_to_tile(
                                    &mut tile,
                                    &input.primitives[idx],
                                    input,
                                    &mut counter,
                                );
                                primitives_drawn = primitives_drawn.saturating_add(1);
                            }
                        },
                    );
                } else {
                    let mut i = 0usize;
                    while i < input.primitives.len() {
                        draw_prim_to_tile(&mut tile, &input.primitives[i], input, &mut counter);
                        primitives_drawn = primitives_drawn.saturating_add(1);
                        i += 1;
                    }
                }
                glyphs_drawn = draw_glyphs_to_tile(&mut tile, input, &mut counter);
            }

            // Emit UTF-8 / ASCII with automatic ANSI degradation strictly <= max_frame_bytes!
            let mut mode = if self.ascii_only {
                BrailleAnsiMode::Mono
            } else {
                self.ansi_mode
            };
            let bytes_written = loop {
                let limit = if mode == BrailleAnsiMode::Mono {
                    out_buf.len()
                } else {
                    self.max_frame_bytes.min(out_buf.len())
                };
                if let Some(written) = emit_tile_rows(
                    &tile_masks[..cols * rows],
                    &tile_lumas[..cols * rows],
                    cols,
                    rows,
                    true,
                    self.ascii_only,
                    mode,
                    out_buf,
                    0,
                    limit,
                ) {
                    break written;
                }
                match mode.degrade() {
                    Some(next) => mode = next,
                    None => {
                        return Err(VuxError::BufferTooSmall {
                            required: min_req,
                            provided: out_buf.len(),
                        });
                    }
                }
            };

            let digest = sha256(&out_buf[..bytes_written]);
            return Ok(RenderReportQ16 {
                backend: BackendId::BrailleTty,
                display_class: DisplayClass::Class0BrailleTty,
                viewport_w: cols as u32,
                viewport_h: rows as u32,
                bytes_written,
                sha256: digest,
                z_buffer_bytes: 0,
                max_bsp_depth_visited: max_depth,
                inner_loop_64bit_ops: counter.inner_loop_64bit_ops,
                alu_cycles: counter.weighted_armv6m_cycles(),
                alu_counter: counter,
                primitives_drawn,
                glyphs_drawn,
                semantic_only: false,
            });
        }

        // Large / extreme-aspect streaming tile path (e.g. 10000x2 or 2x10000):
        // Streams strictly in row-major order using O(1) stack with ZERO heap allocation!
        let tile_w_step = cols.min(TILE_MAX_CELLS);
        let tile_h_step = if cols > TILE_MAX_CELLS {
            1usize
        } else {
            (TILE_MAX_CELLS / cols).max(1)
        };
        let mut pos = 0usize;
        let mut first_tile = true;

        let mut r0 = 0usize;
        while r0 < rows {
            let th = (rows - r0).min(tile_h_step);
            let mut c0 = 0usize;
            while c0 < cols {
                let tw = (cols - c0).min(tile_w_step);
                let count = tw * th;
                {
                    let mut tile = BrailleTile {
                        masks: &mut tile_masks[..count],
                        lumas: &mut tile_lumas[..count],
                        col0: c0 as i32,
                        row0: r0 as i32,
                        tile_w: tw as i32,
                        tile_h: th as i32,
                        full_dot_w,
                        full_dot_h,
                    };
                    tile.clear(input.bg_luma_u16, &mut counter);

                    let mut p_cnt = 0u32;
                    if let Some(tree) = bsp {
                        let d = tree.traverse_q16_with_stats(
                            input.camera.eye,
                            BspTraverseOrder::BackToFront,
                            |prim_idx| {
                                let idx = prim_idx as usize;
                                if idx < input.primitives.len() {
                                    draw_prim_to_tile(
                                        &mut tile,
                                        &input.primitives[idx],
                                        input,
                                        &mut counter,
                                    );
                                    p_cnt = p_cnt.saturating_add(1);
                                }
                            },
                        );
                        if d > max_depth {
                            max_depth = d;
                        }
                    } else {
                        let mut i = 0usize;
                        while i < input.primitives.len() {
                            draw_prim_to_tile(&mut tile, &input.primitives[i], input, &mut counter);
                            p_cnt = p_cnt.saturating_add(1);
                            i += 1;
                        }
                    }
                    let g_cnt = draw_glyphs_to_tile(&mut tile, input, &mut counter);
                    if first_tile {
                        primitives_drawn = p_cnt;
                        glyphs_drawn = g_cnt;
                        first_tile = false;
                    }
                }

                let is_row_end = c0 + tw >= cols;
                pos = emit_tile_rows(
                    &tile_masks[..count],
                    &tile_lumas[..count],
                    tw,
                    th,
                    is_row_end,
                    self.ascii_only,
                    BrailleAnsiMode::Mono,
                    out_buf,
                    pos,
                    out_buf.len(),
                )
                .ok_or(VuxError::BufferTooSmall {
                    required: min_req,
                    provided: out_buf.len(),
                })?;
                c0 += tw;
            }
            r0 += th;
        }

        let digest = sha256(&out_buf[..pos]);
        Ok(RenderReportQ16 {
            backend: BackendId::BrailleTty,
            display_class: DisplayClass::Class0BrailleTty,
            viewport_w: cols as u32,
            viewport_h: rows as u32,
            bytes_written: pos,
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

#[cfg(all(feature = "f64", feature = "alloc"))]
impl DisplayBackend for BrailleTtyBackend {
    #[inline]
    fn backend_id(&self) -> BackendId {
        BackendId::BrailleTty
    }

    #[inline]
    fn display_class(&self) -> DisplayClass {
        DisplayClass::Class0BrailleTty
    }

    fn render(&self, input: &RenderInput<'_>) -> Result<RenderOutput, VuxError> {
        validate_render_input_finite(input)?;
        let mime = "text/plain; charset=utf-8";
        if input.viewport.is_degenerate_zero() || input.viewport.is_semantic_only() {
            return Ok(RenderOutput::empty_semantic(
                BackendId::BrailleTty,
                mime,
                input.viewport,
            ));
        }

        let cols = input.viewport.width;
        let rows = input.viewport.height;
        // Project 3D glyphs onto the 2*cols x 4*rows Braille subpixel dot lattice!
        let owned = quantize_scene_to_q16_with_glyph_grid(
            input,
            (cols as f64) * 2.0,
            (rows as f64) * 4.0,
        )?;
        let min_req = self.min_bytes(cols, rows)?;
        let alloc_len = if self.ansi_mode != BrailleAnsiMode::Mono && !self.ascii_only {
            min_req.max(self.max_frame_bytes)
        } else {
            min_req
        };
        let mut buf = vec![0u8; alloc_len];
        let report = self.render_q16(&owned.as_ref(), owned.bsp_slice().as_ref(), &mut buf)?;
        buf.truncate(report.bytes_written);

        Ok(RenderOutput::from_bytes(
            BackendId::BrailleTty,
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

#[cfg(feature = "splat_q16")]
fn draw_splats_to_braille_tile(
    tile: &mut BrailleTile<'_>,
    splats: &[GaussianSplat2DQ16],
    wireframe: bool,
    counter: &mut AluCycleCounter,
) -> Result<u32, VuxError> {
    let min_dx = tile.col0 * 2;
    let max_dx = min_dx + tile.tile_w * 2 - 1;
    let min_dy = tile.row0 * 4;
    let max_dy = min_dy + tile.tile_h * 4 - 1;

    let mut drawn = 0u32;
    let mut si = 0usize;
    while si < splats.len() {
        let s = &splats[si];
        let (rx, ry) = q16_splat_3sigma_radii(s)?;
        let cx = q16_to_px_i32(s.center.x);
        let cy = q16_to_px_i32(s.center.y);
        let x0 = cx.saturating_sub(rx).max(min_dx);
        let y0 = cy.saturating_sub(ry).max(min_dy);
        let x1 = cx.saturating_add(rx).min(max_dx);
        let y1 = cy.saturating_add(ry).min(max_dy);

        let mut dy = y0;
        while dy <= y1 {
            let mut dx = x0;
            while dx <= x1 {
                let a_q16 = s.eval_alpha_q16(Vec2Q16::new(
                    Q16::from_int(dx),
                    Q16::from_int(dy),
                ))?;
                if a_q16.0 > 0 {
                    let eff_u16 = ((((a_q16.0 as u64) * (s.luma_u16 as u64)) + 32_768) >> 16)
                        .min(65_535) as u16;
                    if eff_u16 > BAYER_1BIT_THRESH[(dy as usize) & 3][(dx as usize) & 3] {
                        tile.set_dot(dx, dy, eff_u16, counter);
                    }
                }
                dx += 1;
            }
            dy += 1;
        }

        if wireframe {
            let ring = q16_splat_2sigma_ring(s)?;
            let wire_luma = s.luma_u16.max(49_152);
            let mut e = 0usize;
            while e < 16 {
                let a = ring[e];
                let b = ring[(e + 1) & 15];
                tile.draw_line(a.0, a.1, b.0, b.1, wire_luma, counter);
                e += 1;
            }
        }
        drawn = drawn.saturating_add(1);
        si += 1;
    }
    Ok(drawn)
}

#[cfg(feature = "splat_q16")]
impl BrailleTtyBackend {
    /// Renders up to `MAX_Q16_SUMMARY_SPLATS = 32` pure-integer `GaussianSplat2DQ16` splats
    /// onto a Class 0 Braille/ASCII terminal grid (`2*cols x 4*rows` dots, zero floats, zero alloc).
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
        let cols = viewport.width as usize;
        let rows = viewport.height as usize;
        if viewport.is_degenerate_zero() || viewport.is_semantic_only() {
            return Ok(RenderReportQ16::empty_semantic(
                BackendId::BrailleTty,
                cols as u32,
                rows as u32,
            ));
        }
        let min_req = self.min_bytes(cols as u32, rows as u32)?;
        if out_buf.len() < min_req {
            return Err(VuxError::BufferTooSmall {
                required: min_req,
                provided: out_buf.len(),
            });
        }

        let mut tile_masks = [0u8; TILE_MAX_CELLS];
        let mut tile_lumas = [0u8; TILE_MAX_CELLS];
        let full_dot_w = (cols as i32).saturating_mul(2);
        let full_dot_h = (rows as i32).saturating_mul(4);
        let mut counter = AluCycleCounter::new();

        if cols * rows <= TILE_MAX_CELLS {
            let mut tile = BrailleTile {
                masks: &mut tile_masks[..cols * rows],
                lumas: &mut tile_lumas[..cols * rows],
                col0: 0,
                row0: 0,
                tile_w: cols as i32,
                tile_h: rows as i32,
                full_dot_w,
                full_dot_h,
            };
            tile.clear(bg_luma_u16, &mut counter);
            let drawn = draw_splats_to_braille_tile(&mut tile, splats, wireframe, &mut counter)?;

            let mut mode = if self.ascii_only {
                BrailleAnsiMode::Mono
            } else {
                self.ansi_mode
            };
            let bytes_written = loop {
                let limit = if mode == BrailleAnsiMode::Mono {
                    out_buf.len()
                } else {
                    self.max_frame_bytes.min(out_buf.len())
                };
                if let Some(written) = emit_tile_rows(
                    &tile_masks[..cols * rows],
                    &tile_lumas[..cols * rows],
                    cols,
                    rows,
                    true,
                    self.ascii_only,
                    mode,
                    out_buf,
                    0,
                    limit,
                ) {
                    break written;
                }
                match mode.degrade() {
                    Some(next) => mode = next,
                    None => {
                        return Err(VuxError::BufferTooSmall {
                            required: min_req,
                            provided: out_buf.len(),
                        });
                    }
                }
            };
            let digest = sha256(&out_buf[..bytes_written]);
            return Ok(RenderReportQ16 {
                backend: BackendId::BrailleTty,
                display_class: DisplayClass::Class0BrailleTty,
                viewport_w: cols as u32,
                viewport_h: rows as u32,
                bytes_written,
                sha256: digest,
                z_buffer_bytes: 0,
                max_bsp_depth_visited: 0,
                inner_loop_64bit_ops: counter.inner_loop_64bit_ops,
                alu_cycles: counter.weighted_armv6m_cycles(),
                alu_counter: counter,
                primitives_drawn: drawn,
                glyphs_drawn: 0,
                semantic_only: false,
            });
        }

        let tile_w_step = cols.min(TILE_MAX_CELLS);
        let tile_h_step = if cols > TILE_MAX_CELLS {
            1usize
        } else {
            (TILE_MAX_CELLS / cols).max(1)
        };
        let mut pos = 0usize;
        let mut drawn = 0u32;
        let mut first_tile = true;

        let mut r0 = 0usize;
        while r0 < rows {
            let th = (rows - r0).min(tile_h_step);
            let mut c0 = 0usize;
            while c0 < cols {
                let tw = (cols - c0).min(tile_w_step);
                let count = tw * th;
                {
                    let mut tile = BrailleTile {
                        masks: &mut tile_masks[..count],
                        lumas: &mut tile_lumas[..count],
                        col0: c0 as i32,
                        row0: r0 as i32,
                        tile_w: tw as i32,
                        tile_h: th as i32,
                        full_dot_w,
                        full_dot_h,
                    };
                    tile.clear(bg_luma_u16, &mut counter);
                    let cnt = draw_splats_to_braille_tile(&mut tile, splats, wireframe, &mut counter)?;
                    if first_tile {
                        drawn = cnt;
                        first_tile = false;
                    }
                }
                let is_row_end = c0 + tw >= cols;
                pos = emit_tile_rows(
                    &tile_masks[..count],
                    &tile_lumas[..count],
                    tw,
                    th,
                    is_row_end,
                    self.ascii_only,
                    BrailleAnsiMode::Mono,
                    out_buf,
                    pos,
                    out_buf.len(),
                )
                .ok_or(VuxError::BufferTooSmall {
                    required: min_req,
                    provided: out_buf.len(),
                })?;
                c0 += tw;
            }
            r0 += th;
        }

        let digest = sha256(&out_buf[..pos]);
        Ok(RenderReportQ16 {
            backend: BackendId::BrailleTty,
            display_class: DisplayClass::Class0BrailleTty,
            viewport_w: cols as u32,
            viewport_h: rows as u32,
            bytes_written: pos,
            sha256: digest,
            z_buffer_bytes: 0,
            max_bsp_depth_visited: 0,
            inner_loop_64bit_ops: counter.inner_loop_64bit_ops,
            alu_cycles: counter.weighted_armv6m_cycles(),
            alu_counter: counter,
            primitives_drawn: drawn,
            glyphs_drawn: 0,
            semantic_only: false,
        })
    }
}
