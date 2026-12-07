#![no_std]

use core::panic::PanicInfo;
use vux_bsp::{INVALID_NODE_U16, Plane3DQ30, RenderBspNodeQ30, RenderBspSliceQ30};
use vux_font::{flatten_glyph_mode1_q16, lookup_glyph_mode1};
use vux_math::{
    CameraQ30, Mat3Q30, MaterialStyleQ16, PrimitiveGeomQ16, Q16, Q16_ONE, Q16_ZERO, Q30, Q30_ZERO,
    RenderInputQ16, RenderPrimitiveQ16, Transform3DQ30, Vec2Q16, Vec3Q16, ViewportQ16,
};
use vux_render::{Mono1BitBackend, NoStdBackend};

#[panic_handler]
fn panic(_info: &PanicInfo<'_>) -> ! {
    loop {}
}

/// 32-step unit circle (cos, sin) in Q2.30 (11.25 deg/step, zero floats).
const TRIG32_Q30: [(i32, i32); 32] = [
    (1_073_741_824, 0),
    (1_053_110_680, 209_476_677),
    (992_008_094, 410_903_207),
    (892_784_111, 596_537_184),
    (759_250_125, 759_250_125),
    (596_537_184, 892_784_111),
    (410_903_207, 992_008_094),
    (209_476_677, 1_053_110_680),
    (0, 1_073_741_824),
    (-209_476_677, 1_053_110_680),
    (-410_903_207, 992_008_094),
    (-596_537_184, 892_784_111),
    (-759_250_125, 759_250_125),
    (-892_784_111, 596_537_184),
    (-992_008_094, 410_903_207),
    (-1_053_110_680, 209_476_677),
    (-1_073_741_824, 0),
    (-1_053_110_680, -209_476_677),
    (-992_008_094, -410_903_207),
    (-892_784_111, -596_537_184),
    (-759_250_125, -759_250_125),
    (-596_537_184, -892_784_111),
    (-410_903_207, -992_008_094),
    (-209_476_677, -1_053_110_680),
    (0, -1_073_741_824),
    (209_476_677, -1_053_110_680),
    (410_903_207, -992_008_094),
    (596_537_184, -892_784_111),
    (759_250_125, -759_250_125),
    (892_784_111, -596_537_184),
    (992_008_094, -410_903_207),
    (1_053_110_680, -209_476_677),
];

#[inline]
fn q30_mul(a: i32, b: i32) -> i32 {
    (((a as i64) * (b as i64)) >> 30) as i32
}

fn rot_yx_q30(yaw_step: i32, pitch_step: i32) -> Mat3Q30 {
    let (cy, sy) = TRIG32_Q30[(yaw_step.rem_euclid(32)) as usize];
    let (cx, sx) = TRIG32_Q30[(pitch_step.rem_euclid(32)) as usize];
    Mat3Q30 {
        rows: [
            [Q30(cy), Q30(q30_mul(sy, sx)), Q30(q30_mul(sy, cx))],
            [Q30_ZERO, Q30(cx), Q30(-sx)],
            [Q30(-sy), Q30(q30_mul(cy, sx)), Q30(q30_mul(cy, cx))],
        ],
    }
}

/// Draws a single vector glyph directly from `vux_font`'s Mode 1 vector stroke ROM
/// using `flatten_glyph_mode1_q16` (handles Line, Quad, Arc, and Composite strokes in pure Q16).
fn draw_vux_font_glyph(vram: &mut [u8], x0: i32, y0: i32, ch: char, cell_w: i32, cell_h: i32, on: bool) -> u32 {
    let (idx, _meta, _) = lookup_glyph_mode1(ch as u32);
    let mut segs = 0u32;
    // Cap-height in Mode 1 stroke ROM is ~46/64 em (0.71875 em) and baseline is y = 0.
    // Map cap-height into `eff_h = cell_h - 1` so baseline (`y = 0`) lands on row `y0 + cell_h - 1`
    // (e.g. row 63 for `y0 = 59, cell_h = 5`, avoiding out-of-bounds clipping at row 64).
    let eff_h = cell_h.max(2) - 1;
    let eff_w = cell_w.max(2) - 1;
    let scale_q16 = Q16(((((eff_h as i64) * 64) << 16) / 46) as i32);
    // Normalize horizontal advance against nominal 0.75 em glyph width into `0..=eff_w`.
    let x_denom = ((scale_q16.0 as i64) * 3).max(1);
    let tol_q16 = Q16(8192); // 0.125 px flattening tolerance
    flatten_glyph_mode1_q16(idx, Vec2Q16::new(Q16_ZERO, Q16_ZERO), scale_q16, tol_q16, |p0, p1| {
        let ax = x0 + ((p0.x.0 as i64 * (eff_w as i64) * 4) / x_denom) as i32;
        let ay = y0 + eff_h - ((p0.y.0 + 32768) >> 16);
        let bx = x0 + ((p1.x.0 as i64 * (eff_w as i64) * 4) / x_denom) as i32;
        let by = y0 + eff_h - ((p1.y.0 + 32768) >> 16);
        draw_line(vram, ax, ay, bx, by, on);
        segs += 1;
    });
    segs
}

#[inline]
fn set_px(vram: &mut [u8], x: i32, y: i32, on: bool) {
    if (0..128).contains(&x) && (0..64).contains(&y) {
        let ux = x as usize;
        let uy = y as usize;
        let idx = uy * 16 + (ux >> 3);
        let mask = 0x80u8 >> (ux & 7);
        if on {
            vram[idx] |= mask;
        } else {
            vram[idx] &= !mask;
        }
    }
}

fn fill_rect(vram: &mut [u8], x0: i32, y0: i32, w: i32, h: i32, on: bool) {
    for y in y0..(y0 + h) {
        for x in x0..(x0 + w) {
            set_px(vram, x, y, on);
        }
    }
}

fn draw_line(vram: &mut [u8], mut x0: i32, mut y0: i32, x1: i32, y1: i32, on: bool) {
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        set_px(vram, x0, y0, on);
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
    }
}

fn draw_str(vram: &mut [u8], x0: i32, y0: i32, text: &[u8], on: bool) -> u32 {
    let mut segs = 0u32;
    for (i, &ch) in text.iter().enumerate() {
        let gx = x0 + (i as i32) * 5;
        segs += draw_vux_font_glyph(vram, gx, y0, ch as char, 4, 5, on);
    }
    segs
}

/// 3x scaled vector display typography rendered from `vux-font` Mode 1 strokes.
fn draw_str_3x(vram: &mut [u8], x0: i32, y0: i32, text: &[u8], on: bool) -> u32 {
    let mut segs = 0u32;
    for (i, &ch) in text.iter().enumerate() {
        let gx = x0 + (i as i32) * 11;
        segs += draw_vux_font_glyph(vram, gx, y0, ch as char, 9, 14, on);
    }
    segs
}

fn draw_u32(vram: &mut [u8], x0: i32, y0: i32, mut val: u32, on: bool) {
    let mut digits = [b'0'; 6];
    let mut len = 0usize;
    if val == 0 {
        len = 1;
    } else {
        while val > 0 && len < 6 {
            digits[len] = b'0' + (val % 10) as u8;
            val /= 10;
            len += 1;
        }
        digits[..len].reverse();
    }
    draw_str(vram, x0, y0, &digits[..len], on);
}

/// Cinematic brand splash ("VECTOR UX FRAMEWORK") — pure 128x64 vector animation.
#[unsafe(no_mangle)]
pub extern "C" fn vux_flipper_render_splash(
    tick: u32,
    out_buf: *mut u8,
    out_len: usize,
) -> u32 {
    if out_buf.is_null() || out_len < 1024 {
        return 0;
    }
    let vram = unsafe { core::slice::from_raw_parts_mut(out_buf, 1024) };
    for b in vram.iter_mut() {
        *b = 0;
    }

    let t = tick.min(40) as i32;

    // Animated corner targeting brackets locking in from edges
    let inset = (16 - (t * 14 / 12).min(14)).max(2);
    let blen = 7;
    // Top-left
    draw_line(vram, inset, inset, inset + blen, inset, true);
    draw_line(vram, inset, inset, inset, inset + blen, true);
    // Top-right
    draw_line(vram, 127 - inset, inset, 127 - inset - blen, inset, true);
    draw_line(vram, 127 - inset, inset, 127 - inset, inset + blen, true);
    // Bottom-left
    draw_line(vram, inset, 63 - inset, inset + blen, 63 - inset, true);
    draw_line(vram, inset, 63 - inset, inset, 63 - inset - blen, true);
    // Bottom-right
    draw_line(vram, 127 - inset, 63 - inset, 127 - inset - blen, 63 - inset, true);
    draw_line(vram, 127 - inset, 63 - inset, 127 - inset, 63 - inset - blen, true);

    // Phase 1: Rotating vector diamond emblem expanding from center
    if t < 16 {
        let r = 4 + t * 2;
        let (c, s) = TRIG32_Q30[(t as usize * 2) & 31];
        let dx = (((r as i64) * (c as i64)) >> 30) as i32;
        let dy = (((r as i64) * (s as i64)) >> 30) as i32;
        let p0 = (64 + dx, 32 + dy);
        let p1 = (64 - dy, 32 + dx);
        let p2 = (64 - dx, 32 - dy);
        let p3 = (64 + dy, 32 - dx);
        draw_line(vram, p0.0, p0.1, p1.0, p1.1, true);
        draw_line(vram, p1.0, p1.1, p2.0, p2.1, true);
        draw_line(vram, p2.0, p2.1, p3.0, p3.1, true);
        draw_line(vram, p3.0, p3.1, p0.0, p0.1, true);
    }

    // Phase 2: "VECTORUX" bold 3x brand reveal + horizontal rule
    if t >= 8 {
        let half_w = ((t - 8) * 6).min(56);
        draw_line(vram, 64 - half_w, 29, 64 + half_w, 29, true);
        draw_str_3x(vram, 20, 11, b"VECTORUX", true);
    }

    // Phase 3: "FRAMEWORK" tracked subtitle + Class 1A badge
    if t >= 15 {
        draw_str(vram, 30, 34, b"F R A M E W O R K", true);
    }
    if t >= 22 {
        draw_str(vram, 26, 46, b"CLASS 1A - 0B ZBUF", true);
        let bar_w = ((t - 22) * 6).min(88);
        fill_rect(vram, 20, 56, bar_w, 2, true);
    }

    1
}

/// Pure-vector 6-item Visualization Menu rendered directly into 128x64 VRAM.
#[unsafe(no_mangle)]
pub extern "C" fn vux_flipper_render_menu(
    selected: u8,
    out_buf: *mut u8,
    out_len: usize,
) -> u32 {
    if out_buf.is_null() || out_len < 1024 {
        return 0;
    }
    let vram = unsafe { core::slice::from_raw_parts_mut(out_buf, 1024) };
    for b in vram.iter_mut() {
        *b = 0;
    }

    // Top inverted header bar
    fill_rect(vram, 0, 0, 128, 8, true);
    draw_str(vram, 3, 1, b"VECTOR UX MENU", false);
    draw_u32(vram, 112, 1, (selected % 7) as u32 + 1, false);
    draw_str(vram, 116, 1, b"/7", false);

    const ITEMS: [&[u8]; 7] = [
        b"1. 3D MAZE (WOLF)",
        b"2. BSP 3D OCCLUSION",
        b"3. TORUS ORBITAL",
        b"4. CAPSULE 3D",
        b"5. BEZIER RIBBONS",
        b"6. FULL 3D SCENE",
        b"7. SYS TELEMETRY",
    ];

    // Show 5 visible rows with scrolling window
    let sel = (selected % 7) as usize;
    let scroll = if sel >= 5 { sel - 4 } else { 0 };

    for row in 0..5 {
        let idx = scroll + row;
        if idx >= ITEMS.len() {
            break;
        }
        let y = 10 + (row as i32) * 9;
        let is_sel = idx == sel;
        if is_sel {
            fill_rect(vram, 2, y - 1, 124, 8, true);
            draw_str(vram, 5, y + 1, b">", false);
            draw_str(vram, 11, y + 1, ITEMS[idx], false);
        } else {
            draw_str(vram, 11, y + 1, ITEMS[idx], true);
        }
    }

    // Bottom hint bar
    draw_line(vram, 0, 56, 127, 56, true);
    draw_str(vram, 3, 58, b"OK:OPEN   BACK:EXIT", true);

    1
}

/// Renders one of 6 visualizations into 128x64 1-bit MSB-first packed VRAM (1,024 B).
#[unsafe(no_mangle)]
pub extern "C" fn vux_flipper_render_frame(
    scene: u8,
    rot_step: i32,
    wireframe: u8,
    show_hud: u8,
    out_buf: *mut u8,
    out_len: usize,
) -> u32 {
    if out_buf.is_null() || out_len < 1024 {
        return 0;
    }
    let vram = unsafe { core::slice::from_raw_parts_mut(out_buf, 1024) };

    let scene_idx = scene % 6;

    // Scene 5: Pure-Vector System Telemetry Screen
    if scene_idx == 5 {
        for b in vram.iter_mut() {
            *b = 0;
        }
        let mut segs = 0u32;
        fill_rect(vram, 0, 0, 128, 8, true);
        segs += draw_str(vram, 3, 1, b"6/6 SYS TELEMETRY", false);
        segs += draw_str(vram, 4, 12, b"ENGINE: VECTORUX 1A", true);
        segs += draw_str(vram, 4, 20, b"MATH:   Q16.16 / Q30", true);
        segs += draw_str(vram, 4, 28, b"Z-BUF:  0 BYTES", true);
        segs += draw_str(vram, 4, 36, b"VRAM:   1024 B 1-BIT", true);
        segs += draw_str(vram, 4, 44, b"FONT:   VUX-FONT ROM", true);
        draw_line(vram, 0, 56, 127, 56, true);
        segs += draw_str(vram, 3, 58, b"BACK:MENU", true);
        return segs;
    }

    let mat_mid = MaterialStyleQ16 {
        fill_luma_u16: if wireframe != 0 { 0 } else { 28_000 },
        stroke_luma_u16: u16::MAX,
        stroke_width_q16: Q16_ONE,
        flags: MaterialStyleQ16::FLAG_OPAQUE,
    };
    let mat_hi = MaterialStyleQ16 {
        fill_luma_u16: if wireframe != 0 { 0 } else { 54_000 },
        stroke_luma_u16: u16::MAX,
        stroke_width_q16: Q16_ONE,
        flags: MaterialStyleQ16::FLAG_OPAQUE,
    };

    let pitch_step = match scene_idx {
        1 => 4,
        3 => (rot_step >> 1) & 3,
        _ => 2,
    };
    let xform = Transform3DQ30 {
        linear: rot_yx_q30(rot_step, pitch_step),
        translation: Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16_ZERO),
    };
    let xform_counter = Transform3DQ30 {
        linear: rot_yx_q30(-rot_step, 3),
        translation: Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16_ZERO),
    };

    let cam = CameraQ30 {
        eye: Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16::from_int(6)),
        view_rot: Mat3Q30::identity(),
        focal_x: Q16::from_int(2),
        focal_y: Q16::from_int(2),
        z_near: Q16(6_554),
        orthographic: false,
    };

    let mut prims = [
        RenderPrimitiveQ16 {
            id: 1,
            dom_node_id: 1,
            geom: PrimitiveGeomQ16::QuadPanel {
                corners: [
                    Vec3Q16::new(Q16::from_int(-2), Q16::from_int(-1), Q16::from_int(-1)),
                    Vec3Q16::new(Q16::from_int(2), Q16::from_int(-1), Q16::from_int(-1)),
                    Vec3Q16::new(Q16::from_int(2), Q16::from_int(1), Q16::from_int(-1)),
                    Vec3Q16::new(Q16::from_int(-2), Q16::from_int(1), Q16::from_int(-1)),
                ],
                corner_radius: Q16_ZERO,
            },
            transform: xform,
            material: mat_mid,
        },
        RenderPrimitiveQ16 {
            id: 2,
            dom_node_id: 2,
            geom: PrimitiveGeomQ16::Sphere {
                center: Vec3Q16::new(Q16::from_int(1), Q16_ZERO, Q16_ONE),
                radius: Q16(52_428),
            },
            transform: xform,
            material: mat_hi,
        },
        RenderPrimitiveQ16 {
            id: 3,
            dom_node_id: 3,
            geom: PrimitiveGeomQ16::CubicBezier {
                p0: Vec3Q16::new(Q16::from_int(-2), Q16::from_int(-1), Q16::from_int(1)),
                p1: Vec3Q16::new(Q16::from_int(-1), Q16::from_int(2), Q16::from_int(2)),
                p2: Vec3Q16::new(Q16::from_int(1), Q16::from_int(-2), Q16::from_int(2)),
                p3: Vec3Q16::new(Q16::from_int(2), Q16::from_int(1), Q16::from_int(1)),
            },
            transform: xform,
            material: mat_hi,
        },
    ];

    let count: usize = match scene_idx {
        0 => 3,
        1 => {
            prims[0] = RenderPrimitiveQ16 {
                id: 10,
                dom_node_id: 10,
                geom: PrimitiveGeomQ16::Torus {
                    center: Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16_ZERO),
                    major_r: Q16(98_304),
                    minor_r: Q16(26_214),
                },
                transform: xform,
                material: mat_mid,
            };
            prims[1] = RenderPrimitiveQ16 {
                id: 11,
                dom_node_id: 11,
                geom: PrimitiveGeomQ16::Sphere {
                    center: Vec3Q16::new(Q16::from_int(2), Q16_ZERO, Q16_ZERO),
                    radius: Q16(29_491),
                },
                transform: xform_counter,
                material: mat_hi,
            };
            2
        }
        2 => {
            prims[0] = RenderPrimitiveQ16 {
                id: 20,
                dom_node_id: 20,
                geom: PrimitiveGeomQ16::Capsule {
                    a: Vec3Q16::new(Q16::from_int(-2), Q16(-32_768), Q16_ZERO),
                    b: Vec3Q16::new(Q16::from_int(2), Q16(32_768), Q16_ZERO),
                    radius: Q16(32_768),
                },
                transform: xform,
                material: mat_hi,
            };
            1
        }
        3 => {
            prims[0] = prims[2];
            prims[1] = RenderPrimitiveQ16 {
                id: 31,
                dom_node_id: 31,
                geom: PrimitiveGeomQ16::CubicBezier {
                    p0: Vec3Q16::new(Q16::from_int(-2), Q16::from_int(1), Q16::from_int(-1)),
                    p1: Vec3Q16::new(Q16::from_int(-1), Q16::from_int(-2), Q16::from_int(-2)),
                    p2: Vec3Q16::new(Q16::from_int(1), Q16::from_int(2), Q16::from_int(-2)),
                    p3: Vec3Q16::new(Q16::from_int(2), Q16::from_int(-1), Q16::from_int(-1)),
                },
                transform: xform_counter,
                material: mat_hi,
            };
            2
        }
        _ => {
            prims[0] = RenderPrimitiveQ16 {
                id: 40,
                dom_node_id: 40,
                geom: PrimitiveGeomQ16::Torus {
                    center: Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16(-32_768)),
                    major_r: Q16(98_304),
                    minor_r: Q16(22_937),
                },
                transform: xform,
                material: mat_mid,
            };
            3
        }
    };

    // Rotate separating plane normal with `xform.rot` so Scene 0 BSP occlusion remains exact
    // throughout the full 360-degree orbit (including back half `rot_step in 9..24`).
    let rot_z_normal = [xform.linear.rows[0][2], xform.linear.rows[1][2], xform.linear.rows[2][2]];
    let bsp_nodes = [
        RenderBspNodeQ30::new(
            Plane3DQ30::new(rot_z_normal, Q16_ZERO),
            1,
            2,
            0,
            0,
            0,
        ),
        RenderBspNodeQ30::new(
            Plane3DQ30::new(rot_z_normal, Q16::from_int(-1)),
            INVALID_NODE_U16,
            INVALID_NODE_U16,
            0,
            1,
            1,
        ),
        RenderBspNodeQ30::new(
            Plane3DQ30::new(rot_z_normal, Q16::from_int(1)),
            INVALID_NODE_U16,
            INVALID_NODE_U16,
            1,
            2,
            2,
        ),
    ];
    let bsp_refs = [0u16, 1, 2];
    let bsp = RenderBspSliceQ30::new(&bsp_nodes, &bsp_refs, 0, 2);

    let input = RenderInputQ16 {
        primitives: &prims[..count],
        glyphs: &[],
        glyph_runs: &[],
        bsp_planes: &[],
        camera: cam,
        viewport: ViewportQ16::new(128, 64, 1),
        bg_luma_u16: 0,
    };

    let bsp_opt = if scene_idx == 0 { Some(&bsp) } else { None };
    let cycles = match Mono1BitBackend::packed_vram().render_q16(&input, bsp_opt, vram) {
        Ok(report) => report.alu_cycles as u32,
        Err(_) => 0,
    };

    if show_hud != 0 {
        fill_rect(vram, 0, 0, 128, 7, true);
        let label: &[u8] = match scene_idx {
            0 => b"1/6 BSP 3D",
            1 => b"2/6 TORUS",
            2 => b"3/6 CAPSULE",
            3 => b"4/6 BEZIER",
            _ => b"5/6 FULL 3D",
        };
        draw_str(vram, 2, 1, label, false);
        draw_str(vram, 96, 1, if wireframe != 0 { b"WIRE" } else { b"DITH" }, false);

        fill_rect(vram, 0, 57, 128, 7, false);
        draw_line(vram, 0, 57, 127, 57, true);
        draw_str(vram, 2, 59, b"ZBUF:0B", true);
        draw_str(vram, 52, 59, b"CYC:", true);
        draw_u32(vram, 73, 59, cycles / 1000, true);
        draw_str(vram, 96, 59, b"K", true);
    }

    cycles
}

// =========================================================================
// WOLFENSTEIN-STYLE 3D MAZE (Pure Integer Q16.16 DDA Raycaster, 0 Floats)
// =========================================================================

const MAZE_W: usize = 8;
const MAZE_H: usize = 8;
const MAZE_MAP: [[u8; MAZE_W]; MAZE_H] = [
    [1, 1, 1, 1, 1, 1, 1, 1],
    [1, 0, 0, 0, 0, 1, 0, 1],
    [1, 0, 1, 1, 0, 1, 0, 1],
    [1, 0, 1, 0, 0, 0, 0, 1],
    [1, 0, 0, 0, 1, 1, 0, 1],
    [1, 1, 1, 0, 1, 0, 0, 1],
    [1, 0, 0, 0, 0, 0, 0, 1],
    [1, 1, 1, 1, 1, 1, 1, 1],
];

const BAYER4: [[u8; 4]; 4] = [
    [0, 8, 2, 10],
    [12, 4, 14, 6],
    [3, 11, 1, 9],
    [15, 7, 13, 5],
];

#[inline]
fn maze_is_wall(mx: i32, my: i32) -> bool {
    if mx < 0 || my < 0 || mx >= MAZE_W as i32 || my >= MAZE_H as i32 {
        return true;
    }
    MAZE_MAP[my as usize][mx as usize] != 0
}

/// Moves the maze player forward (`dir > 0`) or backward (`dir < 0`) with wall sliding.
#[unsafe(no_mangle)]
pub extern "C" fn vux_flipper_maze_move(
    px_q16: *mut i32,
    py_q16: *mut i32,
    angle_step: i32,
    dir: i32,
) {
    if px_q16.is_null() || py_q16.is_null() {
        return;
    }
    let (cos_q30, sin_q30) = TRIG32_Q30[(angle_step.rem_euclid(32)) as usize];
    // Step size = 0.22 cells in Q16.16 (~14418)
    let step_q16: i64 = 14_418 * (if dir >= 0 { 1 } else { -1 });
    let dx = ((step_q16 * (cos_q30 as i64)) >> 30) as i32;
    let dy = ((step_q16 * (sin_q30 as i64)) >> 30) as i32;

    let (cur_x, cur_y) = unsafe { (*px_q16, *py_q16) };
    let margin = 12_000; // ~0.18 cell wall clearance

    let nx = cur_x + dx;
    let check_x = if dx >= 0 { nx + margin } else { nx - margin };
    if !maze_is_wall(check_x >> 16, cur_y >> 16) {
        unsafe { *px_q16 = nx };
    }

    let cur_x2 = unsafe { *px_q16 };
    let ny = cur_y + dy;
    let check_y = if dy >= 0 { ny + margin } else { ny - margin };
    if !maze_is_wall(cur_x2 >> 16, check_y >> 16) {
        unsafe { *py_q16 = ny };
    }
}

/// Renders a 128x64 Wolfenstein-style 3D DDA Maze into 1,024 B 1-bit VRAM (0 floats, 0 B Z-buf).
#[unsafe(no_mangle)]
pub extern "C" fn vux_flipper_render_maze(
    px_q16: i32,
    py_q16: i32,
    angle_step: i32,
    show_map: u8,
    out_buf: *mut u8,
    out_len: usize,
) -> u32 {
    if out_buf.is_null() || out_len < 1024 {
        return 0;
    }
    let vram = unsafe { core::slice::from_raw_parts_mut(out_buf, 1024) };
    for b in vram.iter_mut() {
        *b = 0;
    }

    let (dir_x_q30, dir_y_q30) = TRIG32_Q30[(angle_step.rem_euclid(32)) as usize];
    let dir_x = dir_x_q30 >> 14; // Q16.16
    let dir_y = dir_y_q30 >> 14; // Q16.16
    // Camera plane perpendicular to dir (FOV ~66 deg -> 0.66 scale)
    let plane_x = ((-dir_y as i64) * 43_254 >> 16) as i32;
    let plane_y = ((dir_x as i64) * 43_254 >> 16) as i32;

    for col in 0..128i32 {
        // cam_x in Q16.16: [-65536, +65536]
        let cam_x = ((col * 2 - 127) << 16) / 128;
        let ray_dx = dir_x + (((plane_x as i64) * (cam_x as i64)) >> 16) as i32;
        let ray_dy = dir_y + (((plane_y as i64) * (cam_x as i64)) >> 16) as i32;

        let mut map_x = px_q16 >> 16;
        let mut map_y = py_q16 >> 16;

        let delta_x: i64 = if ray_dx == 0 {
            1 << 30
        } else {
            ((1i64 << 32) / (ray_dx.abs() as i64)).min(1 << 30)
        };
        let delta_y: i64 = if ray_dy == 0 {
            1 << 30
        } else {
            ((1i64 << 32) / (ray_dy.abs() as i64)).min(1 << 30)
        };

        let (step_x, mut side_x): (i32, i64) = if ray_dx < 0 {
            (-1, (((px_q16 - (map_x << 16)) as i64) * delta_x) >> 16)
        } else {
            (1, ((((map_x + 1) << 16) - px_q16) as i64 * delta_x) >> 16)
        };
        let (step_y, mut side_y): (i32, i64) = if ray_dy < 0 {
            (-1, (((py_q16 - (map_y << 16)) as i64) * delta_y) >> 16)
        } else {
            (1, ((((map_y + 1) << 16) - py_q16) as i64 * delta_y) >> 16)
        };

        let mut side: u8 = 0;
        for _ in 0..20 {
            if side_x < side_y {
                side_x += delta_x;
                map_x += step_x;
                side = 0;
            } else {
                side_y += delta_y;
                map_y += step_y;
                side = 1;
            }
            if maze_is_wall(map_x, map_y) {
                break;
            }
        }

        let perp_q16 = (if side == 0 { side_x - delta_x } else { side_y - delta_y }).max(4_096);
        let line_h = ((64i64 << 16) / perp_q16).min(128) as i32;
        let y0 = (32 - line_h / 2).max(0);
        let y1 = (32 + line_h / 2).min(63);

        // Depth + side shading level (0..16) for 4x4 Bayer dithering
        let dist_shade = (15 - ((perp_q16 >> 15) as i32)).clamp(2, 15);
        let shade = if side == 1 { (dist_shade * 5) / 8 } else { dist_shade } as u8;

        // Crisp top & bottom wall borders
        set_px(vram, col, y0, true);
        set_px(vram, col, y1, true);

        let ux = (col & 3) as usize;
        for y in (y0 + 1)..y1 {
            if shade > BAYER4[(y & 3) as usize][ux] {
                set_px(vram, col, y, true);
            }
        }
    }

    // Optional live 16x16 minimap in top-right corner
    if show_map != 0 {
        fill_rect(vram, 109, 1, 18, 18, false);
        for my in 0..MAZE_H {
            for mx in 0..MAZE_W {
                if MAZE_MAP[my][mx] != 0 {
                    fill_rect(vram, 110 + (mx as i32) * 2, 2 + (my as i32) * 2, 2, 2, true);
                }
            }
        }
        // Player dot
        let pmx = 110 + (px_q16 >> 15).clamp(0, 15);
        let pmy = 2 + (py_q16 >> 15).clamp(0, 15);
        set_px(vram, pmx, pmy, true);
    }

    1
}
