//! Thin ARMv6-M (`thumbv6m-none-eabi`) linked ELF32 verification harness (`VUX-SPEC-03` §6.1, `DEF-P3-02`).
//!
//! Architectural guarantees:
//! - `#![no_std]`, `#![no_main]`, `#![deny(unsafe_code)]`.
//! - Strictly attribute-only `#[allow(unsafe_code)]` on `#[unsafe(no_mangle)] pub extern "C" fn _start() -> !`
//!   with ZERO `unsafe {}` blocks anywhere in the crate.
//! - Real linked ARMv6-M ELF32 profiles via sysroot `rust-lld` + `link.x` + `--gc-sections`:
//!   1. `q16_class1a_core` (ADR-01 exact): `vux-math::fixed` + `vux-bsp::RenderBspSliceQ30` +
//!      `vux-render::Mono1BitBackend::render_q16` onto a static 128x64 (`1,024 B`) OLED buffer
//!      (excl. `vux-font` ROM) -> proves `.text + .rodata <= 32,768 B`, `.bss + .data <= 16,384 B`,
//!      `0` `__aeabi_d*`, `0` `__aeabi_f*`, `0` `__rust_alloc`.
//!   2. `q16_class1a_with_font` (ADR-01 + ADR-06): adds `vux-font` `font-core-ascii-ui` (`<= 10 KB` ROM)
//!      + `shape_text_run_q16`.
//!   3. `q16_engine`: full dual-backend Class 0 + Class 1A (`vux-math` + `vux-font` + `vux-bsp` +
//!      BOTH `Mono1BitBackend::render_q16` AND `BrailleTtyBackend::render_q16`, `<= 64 KB` MCU Flash).
//!   4. `q16_math_kernel`: pure-integer Q16/Q30 math kernel matching `softfloat_f64_baseline` 1-to-1.
//!   5. `softfloat_f64_baseline`: equivalent `f64` pipeline (`vux-math::{sdf, curve, kinematics}`)
//!      linking real `compiler-builtins` `__aeabi_d*` soft-float routines (negative control + ADR-03).

#![no_std]
#![no_main]
#![deny(unsafe_code)]

use core::hint::black_box;
use core::panic::PanicInfo;
#[cfg(any(
    feature = "q16_engine",
    feature = "q16_class1a_core",
    feature = "q16_class1a_with_font",
    feature = "q16_splat_summary"
))]
use core::sync::atomic::AtomicU8;
use core::sync::atomic::{AtomicU32, Ordering};

#[cfg(all(
    feature = "softfloat_f64_baseline",
    any(
        feature = "q16_engine",
        feature = "q16_class1a_core",
        feature = "q16_class1a_with_font",
        feature = "q16_math_kernel",
        feature = "q16_splat_summary"
    )
))]
compile_error!("Enable `softfloat_f64_baseline` exclusively from Q16 profiles.");

/// Static 128x64 1-bit OLED VRAM framebuffer in `.bss` (`1,024 B` exact, zero `unsafe {}` blocks).
#[cfg(any(
    feature = "q16_engine",
    feature = "q16_class1a_core",
    feature = "q16_class1a_with_font",
    feature = "q16_splat_summary"
))]
static OLED_VRAM_128X64: [AtomicU8; 1_024] = [const { AtomicU8::new(0) }; 1_024];

/// Static digest/metric sink in `.bss` preventing LTO/`--gc-sections` dead-code elimination.
static AUDIT_SINK: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

#[panic_handler]
fn panic(_info: &PanicInfo<'_>) -> ! {
    loop {
        black_box(0u32);
    }
}

#[cfg(any(
    feature = "q16_engine",
    feature = "q16_class1a_core",
    feature = "q16_class1a_with_font",
    feature = "q16_splat_summary"
))]
fn fold_oled_vram_bss(oled_buf: &[u8; 1_024]) -> u32 {
    for (slot, &byte) in OLED_VRAM_128X64.iter().zip(oled_buf.iter()) {
        slot.store(byte, Ordering::Relaxed);
    }
    let mut fold = 0u32;
    let mut i = 0usize;
    while i < OLED_VRAM_128X64.len() {
        let b = OLED_VRAM_128X64[i].load(Ordering::Relaxed) as u32;
        fold = fold.rotate_left(3) ^ b;
        i += 1;
    }
    black_box(fold)
}

#[cfg(any(
    feature = "q16_engine",
    feature = "q16_class1a_core",
    feature = "q16_class1a_with_font"
))]
fn run_q16_math_core() -> (u32, u32) {
    use vux_math::{
        AluCycleCounter, Q16, Q16_ONE, Q16_ZERO, Q30, SpringStepperQ30, Vec2Q16, Vec3Q16,
        flatten_cubic_q16, q16_sdf_box, q16_sdf_capsule, q16_sdf_sphere, q16_sdf_torus,
        smin_quad_q16,
    };

    let probe = black_box(Vec3Q16::new(Q16::from_int(2), Q16(32_768), Q16(-16_384)));
    let d_sph = q16_sdf_sphere(probe, Q16::from_int(1));
    let d_cap = q16_sdf_capsule(
        probe,
        Vec3Q16::new(Q16::from_int(-1), Q16_ZERO, Q16_ZERO),
        Vec3Q16::new(Q16::from_int(1), Q16_ONE, Q16_ZERO),
        Q16(16_384),
    );
    let d_box = q16_sdf_box(
        probe,
        Vec3Q16::new(Q16_ONE, Q16(49_152), Q16(32_768)),
        Q16(8_192),
    );
    let d_tor = q16_sdf_torus(probe, Q16(49_152), Q16(12_288));
    let d_blend = smin_quad_q16(
        smin_quad_q16(d_sph, d_cap, Q16(16_384)),
        smin_quad_q16(d_box, d_tor, Q16(16_384)),
        Q16(8_192),
    );

    let mut curve_counter = AluCycleCounter::new();
    let mut curve_acc: i32 = 0;
    let (seg_count, _) = flatten_cubic_q16(
        black_box([
            Vec2Q16::new(Q16::from_int(-2), Q16::from_int(-1)),
            Vec2Q16::new(Q16::from_int(-1), Q16::from_int(2)),
            Vec2Q16::new(Q16::from_int(1), Q16::from_int(-2)),
            Vec2Q16::new(Q16::from_int(2), Q16::from_int(1)),
        ]),
        Q16(16_384),
        true,
        Some(&mut curve_counter),
        |a, b| {
            curve_acc = curve_acc.wrapping_add(a.x.0 ^ b.y.0);
        },
    );

    let mut spring = SpringStepperQ30::new_precomputed(
        [
            [Q30(1_056_964_608), Q30(16_777_216)],
            [Q30(-16_777_216), Q30(1_040_187_392)],
        ],
        120,
    );
    let (mut su, mut sy) = (Q16::from_int(4), Q16_ZERO);
    let mut i = 0u32;
    while i < 8 {
        let next = spring.step(su, sy);
        su = next.0;
        sy = next.1;
        i += 1;
    }

    (
        (d_blend.0 as u32) ^ (su.0 as u32) ^ (sy.0 as u32),
        (curve_acc as u32)
            ^ (seg_count as u32)
            ^ (curve_counter.weighted_armv6m_cycles() as u32),
    )
}

#[cfg(any(
    feature = "q16_engine",
    feature = "q16_class1a_core",
    feature = "q16_class1a_with_font"
))]
fn build_q16_scene() -> (
    [vux_math::RenderPrimitiveQ16; 3],
    [vux_bsp::RenderBspNodeQ30; 3],
    [u16; 3],
    vux_math::CameraQ30,
) {
    use vux_bsp::{INVALID_NODE_U16, Plane3DQ30, RenderBspNodeQ30};
    use vux_math::{
        CameraQ30, Mat3Q30, MaterialStyleQ16, PrimitiveGeomQ16, Q16, Q16_ONE, Q16_ZERO, Q30_ONE,
        Q30_ZERO, RenderPrimitiveQ16, Transform3DQ30, Vec3Q16,
    };

    let mat_hi = MaterialStyleQ16 {
        fill_luma_u16: u16::MAX,
        stroke_luma_u16: u16::MAX,
        stroke_width_q16: Q16_ONE,
        flags: MaterialStyleQ16::FLAG_OPAQUE,
    };
    let mat_mid = MaterialStyleQ16 {
        fill_luma_u16: 32_768,
        stroke_luma_u16: u16::MAX,
        stroke_width_q16: Q16_ONE,
        flags: MaterialStyleQ16::FLAG_OPAQUE,
    };
    let prims = [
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
            transform: Transform3DQ30::identity(),
            material: mat_mid,
        },
        RenderPrimitiveQ16 {
            id: 2,
            dom_node_id: 2,
            geom: PrimitiveGeomQ16::Sphere {
                center: Vec3Q16::new(Q16::from_int(1), Q16_ZERO, Q16_ONE),
                radius: Q16(49_152),
            },
            transform: Transform3DQ30::identity(),
            material: mat_hi,
        },
        RenderPrimitiveQ16 {
            id: 3,
            dom_node_id: 3,
            geom: PrimitiveGeomQ16::CubicBezier {
                p0: Vec3Q16::new(Q16::from_int(-2), Q16::from_int(-1), Q16::from_int(2)),
                p1: Vec3Q16::new(Q16::from_int(-1), Q16::from_int(2), Q16::from_int(2)),
                p2: Vec3Q16::new(Q16::from_int(1), Q16::from_int(-2), Q16::from_int(2)),
                p3: Vec3Q16::new(Q16::from_int(2), Q16::from_int(1), Q16::from_int(2)),
            },
            transform: Transform3DQ30::identity(),
            material: mat_hi,
        },
    ];
    let bsp_nodes = [
        RenderBspNodeQ30::new(
            Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16_ZERO),
            1,
            2,
            0,
            0,
            0,
        ),
        RenderBspNodeQ30::new(
            Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16::from_int(-1)),
            INVALID_NODE_U16,
            INVALID_NODE_U16,
            0,
            1,
            1,
        ),
        RenderBspNodeQ30::new(
            Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16::from_int(1)),
            INVALID_NODE_U16,
            INVALID_NODE_U16,
            1,
            2,
            2,
        ),
    ];
    let bsp_refs = [0u16, 1, 2];
    let cam = CameraQ30 {
        eye: Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16::from_int(6)),
        view_rot: Mat3Q30::identity(),
        focal_x: Q16::from_int(2),
        focal_y: Q16::from_int(2),
        z_near: Q16(6_554),
        orthographic: false,
    };
    (prims, bsp_nodes, bsp_refs, cam)
}

#[cfg(feature = "q16_class1a_core")]
fn run_q16_class1a_core() -> [u32; 4] {
    use vux_bsp::{BspTraverseOrder, RenderBspSliceQ30};
    use vux_math::{RenderInputQ16, ViewportQ16};
    use vux_render::{Mono1BitBackend, NoStdBackend};

    let (m0, m1) = run_q16_math_core();
    let (prims, bsp_nodes, bsp_refs, cam) = build_q16_scene();
    let bsp = RenderBspSliceQ30::new(&bsp_nodes, &bsp_refs, 0, 2);

    let mut bsp_order_hash = 0u32;
    bsp.traverse_q16(cam.eye, BspTraverseOrder::BackToFront, |idx| {
        bsp_order_hash = bsp_order_hash.rotate_left(5) ^ (idx as u32);
    });

    let mono_input = RenderInputQ16 {
        primitives: &prims,
        glyphs: &[],
        glyph_runs: &[],
        bsp_planes: &[],
        camera: cam,
        viewport: ViewportQ16::new(128, 64, 1),
        bg_luma_u16: 0,
    };
    let mut oled_buf = [0u8; 1_024];
    let mono_report = Mono1BitBackend::packed_vram()
        .render_q16(&mono_input, Some(&bsp), &mut oled_buf)
        .ok();
    let vram_fold = fold_oled_vram_bss(&oled_buf);
    let h_mono = match mono_report {
        Some(r) => {
            u32::from_le_bytes([r.sha256[0], r.sha256[1], r.sha256[2], r.sha256[3]])
                ^ (r.alu_cycles as u32)
        }
        None => 0,
    };

    [m0, m1, h_mono ^ bsp_order_hash, vram_fold]
}

#[cfg(any(feature = "q16_engine", feature = "q16_class1a_with_font"))]
fn run_q16_with_font_and_backends() -> [u32; 4] {
    use vux_bsp::{BspTraverseOrder, RenderBspSliceQ30};
    use vux_font::{TextDirection, shape_text_run_q16};
    use vux_math::{
        GlyphRunSpanQ16, PositionedGlyphQ16, Q16, Q16_ONE, Q16_ZERO, RenderInputQ16, ViewportQ16,
        VuxDiagnosticQ16, VuxWarningCode,
    };
    #[cfg(feature = "q16_engine")]
    use vux_render::BrailleTtyBackend;
    use vux_render::{Mono1BitBackend, NoStdBackend};

    let (m0, m1) = run_q16_math_core();
    let (prims, bsp_nodes, bsp_refs, cam) = build_q16_scene();
    let bsp = RenderBspSliceQ30::new(&bsp_nodes, &bsp_refs, 0, 2);

    let mut glyphs = [PositionedGlyphQ16 {
        glyph_idx: 0,
        pen_x: Q16_ZERO,
        pen_y: Q16_ZERO,
        scale_q16: Q16_ONE,
        weight: 400,
        flags: 0,
    }; 16];
    let mut diags = [VuxDiagnosticQ16 {
        code: VuxWarningCode::DepthCapExceeded,
        node_id: 0,
        metric_a: Q16_ZERO,
        metric_b: Q16_ZERO,
    }; 4];
    let (ng, _, text_adv) = match shape_text_run_q16(
        black_box("VUX-1A 2026!"),
        Q16::from_int(10),
        600,
        Q16_ZERO,
        TextDirection::Ltr,
        &mut glyphs,
        &mut diags,
    ) {
        Ok(res) => res,
        Err(_) => (0, 0, Q16_ZERO),
    };
    for g in &mut glyphs[..ng] {
        g.pen_x = Q16(g.pen_x.0.saturating_add(4 << 16));
        g.pen_y = Q16(g.pen_y.0.saturating_add(16 << 16));
    }
    let runs = [GlyphRunSpanQ16 {
        start: 0,
        len: ng as u16,
        luma_u16: u16::MAX,
        weight: 600,
        size_q16: Q16::from_int(10),
    }];

    let mut bsp_order_hash = 0u32;
    bsp.traverse_q16(cam.eye, BspTraverseOrder::BackToFront, |idx| {
        bsp_order_hash = bsp_order_hash.rotate_left(5) ^ (idx as u32);
    });

    let mono_input = RenderInputQ16 {
        primitives: &prims,
        glyphs: &glyphs[..ng],
        glyph_runs: &runs,
        bsp_planes: &[],
        camera: cam,
        viewport: ViewportQ16::new(128, 64, 1),
        bg_luma_u16: 0,
    };
    let mut oled_buf = [0u8; 1_024];
    let mono_report = Mono1BitBackend::packed_vram()
        .render_q16(&mono_input, Some(&bsp), &mut oled_buf)
        .ok();
    let vram_fold = fold_oled_vram_bss(&oled_buf);

    let h_mono = match mono_report {
        Some(r) => {
            u32::from_le_bytes([r.sha256[0], r.sha256[1], r.sha256[2], r.sha256[3]])
                ^ (r.alu_cycles as u32)
        }
        None => 0,
    };

    #[cfg(feature = "q16_engine")]
    let h_tty = {
        let tty_input = RenderInputQ16 {
            viewport: ViewportQ16::new(32, 12, 1),
            ..mono_input
        };
        let mut tty_buf = [0u8; 1_536];
        match BrailleTtyBackend::mono().render_q16(&tty_input, Some(&bsp), &mut tty_buf) {
            Ok(r) => {
                u32::from_le_bytes([r.sha256[0], r.sha256[1], r.sha256[2], r.sha256[3]])
                    ^ (r.bytes_written as u32)
            }
            Err(_) => 0,
        }
    };

    #[cfg(not(feature = "q16_engine"))]
    let h_tty = 0u32;

    [
        m0,
        m1 ^ (text_adv.0 as u32),
        h_mono ^ bsp_order_hash,
        h_tty ^ vram_fold,
    ]
}

#[cfg(all(
    feature = "q16_math_kernel",
    not(any(
        feature = "q16_engine",
        feature = "q16_class1a_core",
        feature = "q16_class1a_with_font"
    ))
))]
fn run_q16_math_kernel() -> [u32; 4] {
    use vux_math::{
        AluCycleCounter, Plane3DQ30, Q16, Q16_ONE, Q16_ZERO, Q30, Q30_ONE, Q30_ZERO,
        SpringStepperQ30, Vec2Q16, Vec3Q16, flatten_cubic_q16, norm_q16, q16_div, q16_sdf_box,
        q16_sdf_capsule, q16_sdf_sphere, q16_sdf_torus, smin_quad_q16,
    };

    let p = black_box(Vec3Q16::new(Q16::from_int(2), Q16(32_768), Q16(-16_384)));
    let d_sph = q16_sdf_sphere(p, Q16::from_int(1));
    let d_cap = q16_sdf_capsule(
        p,
        Vec3Q16::new(Q16::from_int(-1), Q16_ZERO, Q16_ZERO),
        Vec3Q16::new(Q16::from_int(1), Q16_ONE, Q16_ZERO),
        Q16(16_384),
    );
    let d_box = q16_sdf_box(
        p,
        Vec3Q16::new(Q16_ONE, Q16(49_152), Q16(32_768)),
        Q16(8_192),
    );
    let d_tor = q16_sdf_torus(p, Q16(49_152), Q16(12_288));
    let d_blend = smin_quad_q16(
        smin_quad_q16(d_sph, d_cap, Q16(16_384)),
        smin_quad_q16(d_box, d_tor, Q16(16_384)),
        Q16(8_192),
    );

    let mut counter = AluCycleCounter::new();
    let mut acc: i32 = 0;
    let (segs, _) = flatten_cubic_q16(
        black_box([
            Vec2Q16::new(Q16::from_int(-2), Q16::from_int(-1)),
            Vec2Q16::new(Q16::from_int(-1), Q16::from_int(2)),
            Vec2Q16::new(Q16::from_int(1), Q16::from_int(-2)),
            Vec2Q16::new(Q16::from_int(2), Q16::from_int(1)),
        ]),
        Q16(16_384),
        true,
        Some(&mut counter),
        |a, b| acc = acc.wrapping_add(a.x.0 ^ b.y.0),
    );

    let mut spring = SpringStepperQ30::new_precomputed(
        [
            [Q30(1_056_964_608), Q30(16_777_216)],
            [Q30(-16_777_216), Q30(1_040_187_392)],
        ],
        120,
    );
    let (su, sy) = spring.step(Q16::from_int(4), Q16_ONE);
    let plane = Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16_ONE);
    let side = plane.eval_q46(p);
    let ratio = q16_div(norm_q16(p), Q16(98_304));

    [
        d_blend.0 as u32,
        (acc as u32) ^ (segs as u32),
        (su.0 as u32) ^ (sy.0 as u32),
        (side as u32) ^ (ratio.0 as u32) ^ (counter.weighted_armv6m_cycles() as u32),
    ]
}

#[cfg(feature = "softfloat_f64_baseline")]
fn run_softfloat_f64_baseline() -> [u32; 4] {
    use vux_math::curve::{CubicBezier3, flatten_cubic_f64, wang_segments_cubic};
    use vux_math::kinematics::{SpringParams, SpringState, spring_eval_f64, spring_settle_time};
    use vux_math::sdf::{
        sdf_capsule_f64, sdf_rounded_box_f64, sdf_sphere_f64, sdf_torus_f64, smin_quad_f64,
    };
    use vux_math::vec::{Plane3D, Vec3};

    let p = black_box(Vec3::new(2.0, 0.5, -0.25));
    let d_sph = sdf_sphere_f64(p, 1.0).unwrap_or(0.0);
    let d_cap = sdf_capsule_f64(p, Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0), 0.25)
        .unwrap_or(0.0);
    let d_box = sdf_rounded_box_f64(p, Vec3::new(1.0, 0.75, 0.5), 0.125).unwrap_or(0.0);
    let d_tor = sdf_torus_f64(p, 0.75, 0.1875).unwrap_or(0.0);
    let d_blend = smin_quad_f64(
        smin_quad_f64(d_sph, d_cap, 0.25).unwrap_or(0.0),
        smin_quad_f64(d_box, d_tor, 0.25).unwrap_or(0.0),
        0.125,
    )
    .unwrap_or(0.0);

    let cubic = black_box(CubicBezier3::new(
        Vec3::new(-2.0, -1.0, 0.0),
        Vec3::new(-1.0, 2.0, 0.0),
        Vec3::new(1.0, -2.0, 0.0),
        Vec3::new(2.0, 1.0, 0.0),
    ));
    let w_segs = wang_segments_cubic(&cubic, 0.25).unwrap_or(0);
    let mut acc_f64 = 0.0f64;
    let _ = flatten_cubic_f64(&cubic, 0.25, |a, b| {
        acc_f64 += (a.x - b.x) * (a.y + b.y);
    });

    let params = SpringParams {
        omega0: 12.0,
        zeta: 0.7,
        eps_pos: 1.0e-3,
        eps_vel: 1.0e-3,
    };
    let init = SpringState {
        pos: Vec3::new(4.0, 1.0, 0.0),
        vel: Vec3::new(0.0, -0.5, 0.25),
    };
    let t_settle = spring_settle_time(&params, &init).unwrap_or(0.0);
    let st = spring_eval_f64(&params, &init, 0.125).unwrap_or(init);

    let plane = Plane3D {
        normal: Vec3::new(0.0, 0.0, 1.0),
        dist: 1.0,
    };
    let side = plane.signed_distance(p);

    let b0 = d_blend.to_bits();
    let b1 = acc_f64.to_bits();
    let b2 = (t_settle + st.pos.x + st.vel.y).to_bits();
    let b3 = side.to_bits();
    [
        (b0 as u32) ^ ((b0 >> 32) as u32),
        (b1 as u32) ^ ((b1 >> 32) as u32) ^ w_segs,
        (b2 as u32) ^ ((b2 >> 32) as u32),
        (b3 as u32) ^ ((b3 >> 32) as u32),
    ]
}

#[cfg(feature = "q16_splat_summary")]
fn run_q16_splat_summary() -> [u32; 4] {
    use vux_math::splat::GaussianSplat2DQ16;
    use vux_math::{Q16, Q16_ZERO, Vec2Q16, ViewportQ16};
    use vux_render::{BrailleTtyBackend, Mono1BitBackend};

    let splats = [
        GaussianSplat2DQ16 {
            center: Vec2Q16::new(Q16::from_int(32), Q16::from_int(24)),
            inv_cov_q16: [Q16(1_024), Q16(256), Q16(2_048)],
            luma_u16: u16::MAX,
            alpha_u16: 58_982,
        },
        GaussianSplat2DQ16 {
            center: Vec2Q16::new(Q16::from_int(84), Q16::from_int(36)),
            inv_cov_q16: [Q16(1_536), Q16(-384), Q16(1_536)],
            luma_u16: 49_152,
            alpha_u16: 52_428,
        },
        GaussianSplat2DQ16 {
            center: Vec2Q16::new(Q16::from_int(60), Q16::from_int(44)),
            inv_cov_q16: [Q16(2_048), Q16_ZERO, Q16(1_024)],
            luma_u16: 40_000,
            alpha_u16: 45_000,
        },
    ];

    let mut oled_buf = [0u8; 1_024];
    let mono_res = Mono1BitBackend::packed_vram()
        .render_splats_q16(&splats, ViewportQ16::new(128, 64, 1), 0, true, &mut oled_buf)
        .ok();
    let vram_fold = fold_oled_vram_bss(&oled_buf);
    let h_mono = match mono_res {
        Some(r) => {
            u32::from_le_bytes([r.sha256[0], r.sha256[1], r.sha256[2], r.sha256[3]])
                ^ r.primitives_drawn
        }
        None => 0,
    };

    let mut tty_buf = [0u8; 1_536];
    let tty_res = BrailleTtyBackend::mono()
        .render_splats_q16(&splats, ViewportQ16::new(32, 12, 1), 0, true, &mut tty_buf)
        .ok();
    let h_tty = match tty_res {
        Some(r) => {
            u32::from_le_bytes([r.sha256[0], r.sha256[1], r.sha256[2], r.sha256[3]])
                ^ (r.bytes_written as u32)
        }
        None => 0,
    };

    [h_mono, h_tty, vram_fold, splats.len() as u32]
}

#[cfg(not(any(
    feature = "q16_engine",
    feature = "q16_class1a_core",
    feature = "q16_class1a_with_font",
    feature = "q16_math_kernel",
    feature = "softfloat_f64_baseline",
    feature = "q16_splat_summary"
)))]
fn run_minimal_default() -> [u32; 4] {
    use vux_math::{Q16, q16_add};
    let v = q16_add(black_box(Q16::from_int(3)), black_box(Q16::from_int(4)));
    [v.0 as u32, 0, 0, 0]
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn _start() -> ! {
    #[cfg(feature = "q16_class1a_core")]
    let out = run_q16_class1a_core();

    #[cfg(all(
        any(feature = "q16_engine", feature = "q16_class1a_with_font"),
        not(feature = "q16_class1a_core")
    ))]
    let out = run_q16_with_font_and_backends();

    #[cfg(all(
        feature = "q16_math_kernel",
        not(any(
            feature = "q16_engine",
            feature = "q16_class1a_core",
            feature = "q16_class1a_with_font"
        ))
    ))]
    let out = run_q16_math_kernel();

    #[cfg(feature = "softfloat_f64_baseline")]
    let out = run_softfloat_f64_baseline();

    #[cfg(all(
        feature = "q16_splat_summary",
        not(any(
            feature = "q16_engine",
            feature = "q16_class1a_core",
            feature = "q16_class1a_with_font",
            feature = "q16_math_kernel",
            feature = "softfloat_f64_baseline"
        ))
    ))]
    let out = run_q16_splat_summary();

    #[cfg(not(any(
        feature = "q16_engine",
        feature = "q16_class1a_core",
        feature = "q16_class1a_with_font",
        feature = "q16_math_kernel",
        feature = "softfloat_f64_baseline",
        feature = "q16_splat_summary"
    )))]
    let out = run_minimal_default();

    for (slot, val) in AUDIT_SINK.iter().zip(out.iter()) {
        slot.store(*val, Ordering::Relaxed);
    }

    loop {
        black_box(AUDIT_SINK[0].load(Ordering::Relaxed));
    }
}
