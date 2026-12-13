//! Unconditional pure-integer `#![no_std]`-compatible verification tests for Class 0
//! (`braille_tty`) and Class 1A (`mono_1bit`) backends.
//!
//! Runs cleanly under BOTH default features AND
//! `cargo test -p vux-render --no-default-features --features font-core-ascii-ui`
//! (ZERO `f64`, ZERO `alloc`).

use vux_bsp::{INVALID_NODE_U16, Plane3DQ30, RenderBspNodeQ30, RenderBspSliceQ30};
use vux_font::{TextDirection, shape_text_run_q16};
use vux_math::{
    CameraQ30, GlyphRunSpanQ16, Mat3Q30, MaterialStyleQ16, PositionedGlyphQ16, PrimitiveGeomQ16,
    Q16, Q16_ONE, Q16_ZERO, Q30_ONE, Q30_ZERO, RenderInputQ16, RenderPrimitiveQ16, Transform3DQ30,
    Vec3Q16, ViewportQ16, VuxDiagnosticQ16, VuxError, VuxWarningCode, bayer_dither_4x4,
};
use vux_render::{
    BRAILLE_MAX_FRAME_BYTES, BrailleAnsiMode, BrailleTtyBackend, Mono1BitBackend, NoStdBackend,
};

fn default_cam_q30() -> CameraQ30 {
    CameraQ30 {
        eye: Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16::from_int(6)),
        view_rot: Mat3Q30::identity(),
        focal_x: Q16::from_int(2),
        focal_y: Q16::from_int(2),
        z_near: Q16(6_554), // ~0.1
        orthographic: false,
    }
}

fn build_q16_test_primitives() -> [RenderPrimitiveQ16; 6] {
    let mat_white = MaterialStyleQ16 {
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
    let mat_dark = MaterialStyleQ16 {
        fill_luma_u16: 0,
        stroke_luma_u16: u16::MAX,
        stroke_width_q16: Q16_ONE,
        flags: MaterialStyleQ16::FLAG_OPAQUE,
    };
    [
        // 0: Large white back panel at z = -1
        RenderPrimitiveQ16 {
            id: 1,
            dom_node_id: 1,
            geom: PrimitiveGeomQ16::QuadPanel {
                corners: [
                    Vec3Q16::new(Q16::from_int(-2), Q16::from_int(-2), Q16::from_int(-1)),
                    Vec3Q16::new(Q16::from_int(2), Q16::from_int(-2), Q16::from_int(-1)),
                    Vec3Q16::new(Q16::from_int(2), Q16::from_int(2), Q16::from_int(-1)),
                    Vec3Q16::new(Q16::from_int(-2), Q16::from_int(2), Q16::from_int(-1)),
                ],
                corner_radius: Q16_ZERO,
            },
            transform: Transform3DQ30::identity(),
            material: mat_white,
        },
        // 1: Centered black opaque front panel at z = +1 (occludes center of panel 0)
        RenderPrimitiveQ16 {
            id: 2,
            dom_node_id: 2,
            geom: PrimitiveGeomQ16::QuadPanel {
                corners: [
                    Vec3Q16::new(Q16::from_int(-1), Q16::from_int(-1), Q16::from_int(1)),
                    Vec3Q16::new(Q16::from_int(1), Q16::from_int(-1), Q16::from_int(1)),
                    Vec3Q16::new(Q16::from_int(1), Q16::from_int(1), Q16::from_int(1)),
                    Vec3Q16::new(Q16::from_int(-1), Q16::from_int(1), Q16::from_int(1)),
                ],
                corner_radius: Q16_ZERO,
            },
            transform: Transform3DQ30::identity(),
            material: mat_dark,
        },
        // 2: Mid-gray dithered sphere
        RenderPrimitiveQ16 {
            id: 3,
            dom_node_id: 3,
            geom: PrimitiveGeomQ16::Sphere {
                center: Vec3Q16::new(Q16::from_int(2), Q16_ZERO, Q16_ZERO),
                radius: Q16(49_152), // 0.75
            },
            transform: Transform3DQ30::identity(),
            material: mat_mid,
        },
        // 3: Cubic Bézier curve
        RenderPrimitiveQ16 {
            id: 4,
            dom_node_id: 4,
            geom: PrimitiveGeomQ16::CubicBezier {
                p0: Vec3Q16::new(Q16::from_int(-2), Q16::from_int(-1), Q16::from_int(2)),
                p1: Vec3Q16::new(Q16::from_int(-1), Q16::from_int(2), Q16::from_int(2)),
                p2: Vec3Q16::new(Q16::from_int(1), Q16::from_int(-2), Q16::from_int(2)),
                p3: Vec3Q16::new(Q16::from_int(2), Q16::from_int(1), Q16::from_int(2)),
            },
            transform: Transform3DQ30::identity(),
            material: mat_white,
        },
        // 4: RoundedBox
        RenderPrimitiveQ16 {
            id: 5,
            dom_node_id: 5,
            geom: PrimitiveGeomQ16::RoundedBox {
                center: Vec3Q16::new(Q16::from_int(-2), Q16::from_int(1), Q16_ZERO),
                half_extents: Vec3Q16::new(Q16(32_768), Q16(32_768), Q16(16_384)),
                radius: Q16(8_192),
            },
            transform: Transform3DQ30::identity(),
            material: mat_mid,
        },
        // 5: Torus
        RenderPrimitiveQ16 {
            id: 6,
            dom_node_id: 6,
            geom: PrimitiveGeomQ16::Torus {
                center: Vec3Q16::new(Q16_ZERO, Q16::from_int(-1), Q16::from_int(2)),
                major_r: Q16(49_152),
                minor_r: Q16(8_192),
            },
            transform: Transform3DQ30::identity(),
            material: mat_white,
        },
    ]
}

fn shape_q16_label(
    text: &str,
    origin_x: i32,
    origin_y: i32,
    scale_px: i32,
    out_glyphs: &mut [PositionedGlyphQ16; 32],
) -> usize {
    let mut diags = [VuxDiagnosticQ16 {
        code: VuxWarningCode::DepthCapExceeded,
        node_id: 0,
        metric_a: Q16_ZERO,
        metric_b: Q16_ZERO,
    }; 4];
    let (n, _, _) = shape_text_run_q16(
        text,
        Q16::from_int(scale_px),
        500,
        Q16_ZERO,
        TextDirection::Ltr,
        out_glyphs,
        &mut diags,
    )
    .expect("Q16 text shaping succeeds");
    for g in &mut out_glyphs[..n] {
        g.pen_x = Q16(g.pen_x.0.saturating_add(origin_x << 16));
        g.pen_y = Q16(g.pen_y.0.saturating_add(origin_y << 16));
    }
    n
}

#[test]
fn class0_braille_80x24_exact_5784b_ascii_and_ansi_degradation() {
    let prims = build_q16_test_primitives();
    let mut glyphs = [PositionedGlyphQ16 {
        glyph_idx: 0,
        pen_x: Q16_ZERO,
        pen_y: Q16_ZERO,
        scale_q16: Q16_ONE,
        weight: 400,
        flags: 0,
    }; 32];
    let ng = shape_q16_label("VUX-0!", 8, 24, 14, &mut glyphs);
    let runs = [GlyphRunSpanQ16 {
        start: 0,
        len: ng as u16,
        luma_u16: u16::MAX,
        weight: 500,
        size_q16: Q16::from_int(14),
    }];

    let bsp_nodes = [
        RenderBspNodeQ30::new(
            Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16_ZERO),
            1,
            2,
            0,
            2,
            0,
        ),
        RenderBspNodeQ30::new(
            Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16::from_int(-1)),
            INVALID_NODE_U16,
            INVALID_NODE_U16,
            2,
            1,
            1,
        ),
        RenderBspNodeQ30::new(
            Plane3DQ30::new([Q30_ZERO, Q30_ZERO, Q30_ONE], Q16::from_int(1)),
            INVALID_NODE_U16,
            INVALID_NODE_U16,
            3,
            3,
            2,
        ),
    ];
    let refs = [2u16, 4, 0, 1, 3, 5];
    let bsp = RenderBspSliceQ30::new(&bsp_nodes, &refs, 0, 2);

    let input = RenderInputQ16 {
        primitives: &prims,
        glyphs: &glyphs[..ng],
        glyph_runs: &runs,
        bsp_planes: &[],
        camera: default_cam_q30(),
        viewport: ViewportQ16::new(80, 24, 1),
        bg_luma_u16: 0,
    };

    // 1. Monochrome Unicode Braille: 80x24 = 5,784 B EXACT <= 8,192 B!
    let mut buf1 = [0u8; 8_192];
    let mut buf2 = [0u8; 8_192];
    let backend = BrailleTtyBackend::mono();
    let r1 = backend.render_q16(&input, Some(&bsp), &mut buf1).unwrap();
    let r2 = backend.render_q16(&input, Some(&bsp), &mut buf2).unwrap();
    assert_eq!(r1.bytes_written, 5_784);
    assert!(r1.bytes_written <= BRAILLE_MAX_FRAME_BYTES);
    assert_eq!(r1.sha256, r2.sha256);
    assert_eq!(&buf1[..r1.bytes_written], &buf2[..r2.bytes_written]);
    assert_eq!(r1.z_buffer_bytes, 0);
    assert_eq!(r1.primitives_drawn, 6);
    assert_eq!(r1.glyphs_drawn, ng as u32);
    assert!(!r1.semantic_only);

    let text = core::str::from_utf8(&buf1[..r1.bytes_written]).expect("valid UTF-8");
    let non_empty_braille = text
        .chars()
        .filter(|&c| ('\u{2801}'..='\u{28FF}').contains(&c))
        .count();
    assert!(
        non_empty_braille > 50,
        "Expected rendered Braille dots, got {non_empty_braille}"
    );

    // 2. Pure 7-bit ASCII mode: 80x24 = 1,944 B, strictly ASCII!
    let mut ascii_buf = [0u8; 4_096];
    let ra = BrailleTtyBackend::ascii()
        .render_q16(&input, Some(&bsp), &mut ascii_buf)
        .unwrap();
    assert_eq!(ra.bytes_written, 24 * 81);
    assert!(
        ascii_buf[..ra.bytes_written]
            .iter()
            .all(|&b| b == b'\n' || (0x20..=0x7E).contains(&b))
    );

    // 3. ANSI 24-bit mode auto-degrades strictly <= 8,192 B!
    let mut ansi_buf = [0u8; 8_192];
    let r_ansi = BrailleTtyBackend::ansi(BrailleAnsiMode::Ansi24Bit)
        .render_q16(&input, Some(&bsp), &mut ansi_buf)
        .unwrap();
    assert!(r_ansi.bytes_written <= BRAILLE_MAX_FRAME_BYTES);
    assert!(core::str::from_utf8(&ansi_buf[..r_ansi.bytes_written]).is_ok());

    // 4. BufferTooSmall guard
    let mut tiny = [0u8; 100];
    assert!(matches!(
        backend.render_q16(&input, Some(&bsp), &mut tiny),
        Err(VuxError::BufferTooSmall {
            required: 5_784,
            provided: 100
        })
    ));
}

#[test]
fn class1a_mono_1bit_128x64_zero_64bit_inner_ops_cycle_budget_and_bsp_occlusion() {
    let prims = build_q16_test_primitives();
    let mut glyphs = [PositionedGlyphQ16 {
        glyph_idx: 0,
        pen_x: Q16_ZERO,
        pen_y: Q16_ZERO,
        scale_q16: Q16_ONE,
        weight: 400,
        flags: 0,
    }; 32];
    let ng = shape_q16_label("VUX1A", 6, 18, 10, &mut glyphs);
    let runs = [GlyphRunSpanQ16 {
        start: 0,
        len: ng as u16,
        luma_u16: u16::MAX,
        weight: 700,
        size_q16: Q16::from_int(10),
    }];

    // BSP with back white panel (0) at z=-1, front dark panel (1) at z=+1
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
            1,
            2,
        ),
    ];
    let refs = [0u16, 1u16];
    let bsp = RenderBspSliceQ30::new(&bsp_nodes, &refs, 0, 2);

    let input = RenderInputQ16 {
        primitives: &prims[..2],
        glyphs: &glyphs[..ng],
        glyph_runs: &runs,
        bsp_planes: &[],
        camera: default_cam_q30(),
        viewport: ViewportQ16::new(128, 64, 1),
        bg_luma_u16: 0,
    };

    let backend = Mono1BitBackend::packed_vram();
    let mut vram1 = [0u8; 1_024];
    let mut vram2 = [0u8; 1_024];
    let r1 = backend.render_q16(&input, Some(&bsp), &mut vram1).unwrap();
    let r2 = backend.render_q16(&input, Some(&bsp), &mut vram2).unwrap();

    assert_eq!(r1.bytes_written, 1_024);
    assert_eq!(r1.sha256, r2.sha256);
    assert_eq!(vram1, vram2);
    assert_eq!(r1.z_buffer_bytes, 0);
    assert_eq!(r1.inner_loop_64bit_ops, 0, "64-bit op leaked into DDA inner loop!");
    assert!(
        r1.alu_cycles <= 2_000_000,
        "ARMv6-M cycles {} exceeded 2.0e6 budget!",
        r1.alu_cycles
    );

    // Verify BSP Back-to-Front Painter's occlusion directly in packed 1-bit VRAM!
    let get_bit = |buf: &[u8], x: usize, y: usize| -> bool {
        let byte = buf[y * 16 + (x >> 3)];
        (byte & (0x80u8 >> (x & 7))) != 0
    };
    // Center pixel (64, 32) lies inside front dark opaque panel -> MUST be 0 (occluded white back panel)!
    assert!(!get_bit(&vram1, 64, 32), "Front dark panel failed to occlude back white panel at center!");
    // Pixel (32, 32) lies outside front dark panel but inside larger back white panel -> MUST be 1!
    assert!(get_bit(&vram1, 32, 32), "Unoccluded outer region of back white panel missing!");

    // Verify SSD1306 page-major format (exact 1,024 B) & PBM P4 format
    let mut ssd = [0u8; 1_024];
    let r_ssd = Mono1BitBackend::ssd1306()
        .render_q16(&input, Some(&bsp), &mut ssd)
        .unwrap();
    assert_eq!(r_ssd.bytes_written, 1_024);
    assert_eq!(r_ssd.inner_loop_64bit_ops, 0);

    let mut pbm = [0u8; 1_050];
    let r_pbm = Mono1BitBackend::pbm_p4()
        .render_q16(&input, Some(&bsp), &mut pbm)
        .unwrap();
    assert!(pbm.starts_with(b"P4\n128 64\n"));
    assert_eq!(r_pbm.bytes_written, 10 + 1_024);
    // DEF-RT-10: Netpbm PBM P4 polarity MUST be 0 = white (lit), 1 = black (ink) — exact bitwise inverse of OLED VRAM!
    for i in 0..1_024 {
        assert_eq!(
            pbm[10 + i],
            !vram1[i],
            "PBM P4 polarity mismatch at byte {i} (expected standard 0=white, 1=black)"
        );
    }

    // Verify 64-primitive stress workload stays strictly <= 2.0e6 weighted ARMv6-M cycles!
    let mut stress_prims = [prims[2]; 64];
    for (i, slot) in stress_prims.iter_mut().enumerate() {
        slot.id = i as u16;
        let x_off = ((i % 8) as i32) - 4;
        let y_off = ((i / 8) as i32) - 4;
        slot.geom = PrimitiveGeomQ16::Sphere {
            center: Vec3Q16::new(Q16(x_off << 15), Q16(y_off << 14), Q16_ZERO),
            radius: Q16(12_000),
        };
    }
    let stress_in = RenderInputQ16 {
        primitives: &stress_prims,
        glyphs: &glyphs[..ng],
        glyph_runs: &runs,
        bsp_planes: &[],
        camera: default_cam_q30(),
        viewport: ViewportQ16::new(128, 64, 1),
        bg_luma_u16: 0,
    };
    let mut stress_buf = [0u8; 1_024];
    let r_stress = backend
        .render_q16(&stress_in, None, &mut stress_buf)
        .unwrap();
    assert_eq!(r_stress.inner_loop_64bit_ops, 0);
    assert!(
        r_stress.alu_cycles <= 2_000_000,
        "64-prim 128x64 stress cycles {} > 2.0e6!",
        r_stress.alu_cycles
    );
}

#[test]
fn class1a_bayer_4x4_dither_luminance_gradation_and_exact_endpoints() {
    // Verify mid-gray (32768) dithers to exact 50% density across 128x64, 0 -> 0%, 65535 -> 100%!
    let backend = Mono1BitBackend::packed_vram();
    for (luma, min_pct, max_pct) in [
        (0u16, 0usize, 0usize),
        (16_384u16, 20, 30),
        (32_768u16, 45, 55),
        (49_152u16, 70, 80),
        (u16::MAX, 100, 100),
    ] {
        let input = RenderInputQ16 {
            primitives: &[],
            glyphs: &[],
            glyph_runs: &[],
            bsp_planes: &[],
            camera: default_cam_q30(),
            viewport: ViewportQ16::new(128, 64, 1),
            bg_luma_u16: luma,
        };
        let mut buf = [0u8; 1_024];
        let rep = backend.render_q16(&input, None, &mut buf).unwrap();
        assert_eq!(rep.inner_loop_64bit_ops, 0);
        let ones: usize = buf.iter().map(|b| b.count_ones() as usize).sum();
        let pct = (ones * 100) / (128 * 64);
        assert!(
            pct >= min_pct && pct <= max_pct,
            "Bayer dither luma={luma} gave {pct}% (expected {min_pct}..={max_pct}%)"
        );
        // Bit-exact match against `vux_math::bayer_dither_4x4(luma, x, y, 1)` on every pixel!
        for y in 0..16usize {
            for x in 0..16usize {
                let got = (buf[y * 16 + (x >> 3)] & (0x80u8 >> (x & 7))) != 0;
                let exp = bayer_dither_4x4(luma, x as u32, y as u32, 1) == 1;
                assert_eq!(got, exp, "Bayer mismatch at ({x},{y}) luma={luma}");
            }
        }
    }

    // Verify multi-level 2-bit (2,048 B) and 4-bit (4,096 B) E-Ink Bayer gradation with 0 64-bit inner ops
    let mut buf2 = [0u8; 2_048];
    let in2 = RenderInputQ16 {
        primitives: &[],
        glyphs: &[],
        glyph_runs: &[],
        bsp_planes: &[],
        camera: default_cam_q30(),
        viewport: ViewportQ16::new(128, 64, 2),
        bg_luma_u16: 32_768,
    };
    let r2 = backend.render_q16(&in2, None, &mut buf2).unwrap();
    assert_eq!(r2.bytes_written, 2_048);
    assert_eq!(r2.inner_loop_64bit_ops, 0);
    assert!(buf2.iter().any(|&b| b != 0 && b != 0xFF));

    let mut buf4 = [0u8; 4_096];
    let in4 = RenderInputQ16 {
        viewport: ViewportQ16::new(128, 64, 4),
        ..in2
    };
    let r4 = backend.render_q16(&in4, None, &mut buf4).unwrap();
    assert_eq!(r4.bytes_written, 4_096);
    assert_eq!(r4.inner_loop_64bit_ops, 0);
    assert!(buf4.iter().any(|&b| b != 0 && b != 0xFF));
}

#[test]
fn class0_and_class1a_degenerate_and_extreme_aspect_viewports() {
    let prims = build_q16_test_primitives();
    let braille = BrailleTtyBackend::mono();
    let mono = Mono1BitBackend::packed_vram();

    // Degenerate / semantic-only viewports: 0x0, 1x1, 10000x1, 1x10000 -> Ok, 0 bytes, semantic_only=true!
    for (w, h) in [(0u16, 0u16), (0, 10), (10, 0), (1, 1), (10_000, 1), (1, 10_000)] {
        let input = RenderInputQ16 {
            primitives: &prims,
            glyphs: &[],
            glyph_runs: &[],
            bsp_planes: &[],
            camera: default_cam_q30(),
            viewport: ViewportQ16::new(w, h, 1),
            bg_luma_u16: 0,
        };
        let mut empty = [];
        let rb = braille.render_q16(&input, None, &mut empty).unwrap();
        assert!(rb.semantic_only);
        assert_eq!(rb.bytes_written, 0);
        let rm = mono.render_q16(&input, None, &mut empty).unwrap();
        assert!(rm.semantic_only);
        assert_eq!(rm.bytes_written, 0);
    }

    // Admissible extreme aspect viewports: 10000x2 and 2x10000!
    let mut big_mono = [0u8; 10_000];
    let in_wide = RenderInputQ16 {
        primitives: &prims,
        glyphs: &[],
        glyph_runs: &[],
        bsp_planes: &[],
        camera: default_cam_q30(),
        viewport: ViewportQ16::new(10_000, 2, 1),
        bg_luma_u16: 0,
    };
    let rw = mono.render_q16(&in_wide, None, &mut big_mono).unwrap();
    assert!(!rw.semantic_only);
    assert_eq!(rw.bytes_written, 2_500);
    assert_eq!(rw.inner_loop_64bit_ops, 0);

    let in_tall = RenderInputQ16 {
        primitives: &prims,
        glyphs: &[],
        glyph_runs: &[],
        bsp_planes: &[],
        camera: default_cam_q30(),
        viewport: ViewportQ16::new(2, 10_000, 1),
        bg_luma_u16: 0,
    };
    let rt = mono.render_q16(&in_tall, None, &mut big_mono).unwrap();
    assert!(!rt.semantic_only);
    assert_eq!(rt.bytes_written, 10_000);
    assert_eq!(rt.inner_loop_64bit_ops, 0);
}

#[test]
fn regression_def_rt_10_pbm_p4_polarity_and_zero_trailing_row_pad_bits() {
    // 1. 8x2 all-white background (65535) -> Netpbm P4 MUST emit 0x00 bytes (0 = white)
    let in_white = RenderInputQ16 {
        primitives: &[],
        glyphs: &[],
        glyph_runs: &[],
        bsp_planes: &[],
        camera: default_cam_q30(),
        viewport: ViewportQ16::new(8, 2, 1),
        bg_luma_u16: u16::MAX,
    };
    let mut out = [0xAAu8; 32];
    let rw = Mono1BitBackend::pbm_p4()
        .render_q16(&in_white, None, &mut out)
        .unwrap();
    assert_eq!(&out[..rw.bytes_written], b"P4\n8 2\n\x00\x00");

    // 2. 8x2 all-black background (0) -> Netpbm P4 MUST emit 0xFF bytes (1 = black)
    let in_black = RenderInputQ16 {
        bg_luma_u16: 0,
        ..in_white
    };
    let rb = Mono1BitBackend::pbm_p4()
        .render_q16(&in_black, None, &mut out)
        .unwrap();
    assert_eq!(&out[..rb.bytes_written], b"P4\n8 2\n\xff\xff");

    // 3. Non-byte-aligned 10x2 all-black -> active 10 bits = 1, trailing 6 pad bits MUST be 0 (0xFF, 0xC0)!
    let in_10x2 = RenderInputQ16 {
        viewport: ViewportQ16::new(10, 2, 1),
        bg_luma_u16: 0,
        ..in_white
    };
    let mut out10 = [0xAAu8; 32];
    let r10 = Mono1BitBackend::pbm_p4()
        .render_q16(&in_10x2, None, &mut out10)
        .unwrap();
    assert_eq!(&out10[..r10.bytes_written], b"P4\n10 2\n\xff\xc0\xff\xc0");

    // 4. Non-byte-aligned 10x2 dithered gray -> trailing 6 pad bits in byte 1 of each row remain strictly 0!
    let in_10x2_mid = RenderInputQ16 {
        viewport: ViewportQ16::new(10, 2, 1),
        bg_luma_u16: 32_768,
        ..in_white
    };
    let r10m = Mono1BitBackend::pbm_p4()
        .render_q16(&in_10x2_mid, None, &mut out10)
        .unwrap();
    let hdr_len = b"P4\n10 2\n".len();
    assert_eq!(r10m.bytes_written, hdr_len + 4);
    assert_eq!(out10[hdr_len + 1] & 0x3F, 0, "Row 0 trailing pad bits non-zero");
    assert_eq!(out10[hdr_len + 3] & 0x3F, 0, "Row 1 trailing pad bits non-zero");
}

#[test]
fn regression_def_rt_11_high_zoom_clip_line_preserves_exact_slope() {
    // Exact DEF-RT-11 counterexample:
    // High-zoom line (-5, -0.2, 0) -> (+5, +0.2, 0) with focal = 128 on 128x64 viewport
    // projects to (-20416, 442) -> (20544, -378). True intersections: y(0) = 33, y(127) = 31!
    // Old pre-clamping distorted endpoints to y(0) = 39, y(127) = 27 (6 px / 4 px slope error!).
    let cam = CameraQ30 {
        eye: Vec3Q16::new(Q16_ZERO, Q16_ZERO, Q16::from_int(2)),
        view_rot: Mat3Q30::identity(),
        focal_x: Q16::from_int(128),
        focal_y: Q16::from_int(128),
        z_near: Q16(6_554),
        orthographic: false,
    };
    let line_prim = [RenderPrimitiveQ16 {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeomQ16::Line {
            p0: Vec3Q16::new(Q16::from_int(-5), Q16(-13_107), Q16_ZERO), // (-5.0, -0.2, 0)
            p1: Vec3Q16::new(Q16::from_int(5), Q16(13_107), Q16_ZERO),   // (+5.0, +0.2, 0)
        },
        transform: Transform3DQ30::identity(),
        material: MaterialStyleQ16 {
            fill_luma_u16: u16::MAX,
            stroke_luma_u16: u16::MAX,
            stroke_width_q16: Q16_ONE,
            flags: MaterialStyleQ16::FLAG_STROKE_ONLY,
        },
    }];
    let input = RenderInputQ16 {
        primitives: &line_prim,
        glyphs: &[],
        glyph_runs: &[],
        bsp_planes: &[],
        camera: cam,
        viewport: ViewportQ16::new(128, 64, 1),
        bg_luma_u16: 0,
    };

    let mut vram = [0u8; 1_024];
    let rep = Mono1BitBackend::packed_vram()
        .render_q16(&input, None, &mut vram)
        .unwrap();
    assert_eq!(rep.inner_loop_64bit_ops, 0);

    let find_lit_y = |x: usize| -> Option<usize> {
        (0..64usize).find(|&y| (vram[y * 16 + (x >> 3)] & (0x80u8 >> (x & 7))) != 0)
    };
    let y_left = find_lit_y(0).expect("line must intersect left edge x=0");
    let y_right = find_lit_y(127).expect("line must intersect right edge x=127");
    assert!(
        (y_left as isize - 33).abs() <= 1,
        "DEF-RT-11 slope distortion at x=0: got y={y_left}, expected 33 (±1)"
    );
    assert!(
        (y_right as isize - 31).abs() <= 1,
        "DEF-RT-11 slope distortion at x=127: got y={y_right}, expected 31 (±1)"
    );
}

#[test]
fn regression_mono_1bit_inner_loops_zero_64bit_and_2bit_4bit_bayer_bit_exact() {
    // 1. Verify division-free 2-bit and 4-bit Bayer in Mono1BitBackend matches `vux_math::bayer_dither_4x4`
    //    bit-for-bit across a dense sweep of luminance levels (0..=65535 step 257 + edge values)!
    let backend = Mono1BitBackend::packed_vram();
    for bpp in [2u8, 4u8] {
        let mut luma = 0u32;
        while luma <= 65_535 {
            let l = luma as u16;
            let input = RenderInputQ16 {
                primitives: &[],
                glyphs: &[],
                glyph_runs: &[],
                bsp_planes: &[],
                camera: default_cam_q30(),
                viewport: ViewportQ16::new(8, 4, bpp),
                bg_luma_u16: l,
            };
            let mut buf = [0u8; 64];
            let _ = backend.render_q16(&input, None, &mut buf).unwrap();
            let stride = if bpp == 2 { 2usize } else { 4usize };
            for y in 0..4usize {
                for x in 0..4usize {
                    let got = if bpp == 2 {
                        (buf[y * stride + (x >> 2)] >> (6 - ((x & 3) << 1))) & 0x03
                    } else {
                        let shift = if (x & 1) == 0 { 4 } else { 0 };
                        (buf[y * stride + (x >> 1)] >> shift) & 0x0F
                    };
                    let exp = bayer_dither_4x4(l, x as u32, y as u32, bpp);
                    assert_eq!(got, exp, "Bayer mismatch bpp={bpp} luma={l} at ({x},{y})");
                }
            }
            if luma == 65_535 {
                break;
            }
            luma = (luma + 257).min(65_535);
        }
    }

    // 2. Non-tautological static source audit of Mono1BitBackend per-pixel / DDA inner loops:
    //    verify zero `i64`/`q16_mul`/`q16_div`/`bayer_dither_4x4` tokens exist in executable code
    //    inside `impl<'a> PackedCanvas<'a>`.
    let src = include_str!("../src/mono_1bit.rs");
    let start = src
        .find("impl<'a> PackedCanvas<'a>")
        .expect("PackedCanvas impl must exist");
    let end = src[start..]
        .find("\n}\n")
        .map(|off| start + off + 2)
        .expect("PackedCanvas impl closing brace must exist");
    let inner_body: String = src[start..end]
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    for forbidden in ["i64", "q16_mul", "q16_div", "bayer_dither_4x4"] {
        assert!(
            !inner_body.contains(forbidden),
            "Forbidden token `{forbidden}` leaked into PackedCanvas inner loop!"
        );
    }
    let set_pix_start = inner_body
        .find("fn set_pixel_i32")
        .expect("set_pixel_i32 must exist");
    let set_pix_end = inner_body
        .find("fn fill_hline_i32")
        .expect("fill_hline_i32 must exist");
    let set_pix_body = &inner_body[set_pix_start..set_pix_end];
    for forbidden in ["i64", "u64", " / ", " % "] {
        assert!(
            !set_pix_body.contains(forbidden),
            "Forbidden 64-bit or division token `{forbidden}` inside set_pixel_i32!"
        );
    }
}

#[cfg(all(feature = "f64", feature = "alloc"))]
#[test]
fn ws2a_quantize_scene_to_q16_rebased_deep_world_1e6_and_zoom_005() {
    use vux_bsp::RenderBsp3D;
    use vux_math::{
        Aabb3D, Camera3D, MaterialStyle, OklchColor, PI, PaintStyle, PrimitiveGeom,
        RenderPrimitive, Transform3D, Vec3, Viewport,
    };
    use vux_render::{RenderInput, quantize_scene_to_q16, quantize_scene_to_q16_rebased};

    let mat = MaterialStyle {
        fill: PaintStyle::Solid(OklchColor::new(0.82, 0.08, 2.2, 1.0)),
        stroke: PaintStyle::Solid(OklchColor::new(0.95, 0.02, 2.2, 1.0)),
        stroke_width: 0.05,
        bevel_radius: 0.0,
        sdf_feather: 0.0,
        clip_id: None,
        mask_id: None,
        opaque: true,
        zero_thickness_cull: false,
    };
    let vp = Viewport {
        width: 128,
        height: 64,
        dpi_scale: 1.0,
        bit_depth: 1,
    };

    // 1. Deep-world 1e6 offset scene + Tier-2 BSP
    let center = Vec3::new(1_000_000.0, 250_000.0, -500_000.0);
    let box_c = center + Vec3::new(2.0, 0.0, -4.0);
    let prims = vec![
        RenderPrimitive {
            id: 0,
            dom_node_id: 0,
            geom: PrimitiveGeom::Sphere { center, radius: 6.0 },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D {
                min: center - Vec3::new(6.0, 6.0, 6.0),
                max: center + Vec3::new(6.0, 6.0, 6.0),
            },
            material: mat,
            portal_id: 0,
        },
        RenderPrimitive {
            id: 1,
            dom_node_id: 1,
            geom: PrimitiveGeom::RoundedBox {
                center: box_c,
                half_extents: Vec3::new(4.0, 3.0, 1.5),
                radius: 0.5,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D {
                min: box_c - Vec3::new(4.0, 3.0, 1.5),
                max: box_c + Vec3::new(4.0, 3.0, 1.5),
            },
            material: mat,
            portal_id: 0,
        },
    ];
    let bsp = RenderBsp3D::build_static(&prims, 2.5).unwrap();
    let cam = Camera3D {
        eye: center + Vec3::new(0.0, 0.0, 18.0),
        target: center,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near: 0.5,
        z_far: 200.0,
        zoom: 1.0,
        orthographic: false,
    };
    let mut input = RenderInput::new(&prims, &[], &[], cam, vp);
    input.bsp = Some(&bsp);
    assert_eq!(quantize_scene_to_q16(&input).unwrap_err(), VuxError::OutOfDomainQ16);

    let (q_owned, xf) = quantize_scene_to_q16_rebased(&input).unwrap();
    assert!((xf.origin - center).length() < 6.0);
    let q_view = q_owned.as_ref();
    let q_bsp = q_owned.bsp_slice();
    let mut vram = [0u8; 1024];
    let rep = Mono1BitBackend::packed_vram()
        .render_q16(&q_view, q_bsp.as_ref(), &mut vram)
        .unwrap();
    assert_eq!(rep.primitives_drawn, 2);
    assert!(vram.iter().any(|&b| b != 0), "deep-world rebased scene rendered visible pixels");

    // 2. Ultra-deep-zoom 0.005 span scene
    let zc = Vec3::ZERO;
    let z_prims = vec![RenderPrimitive {
        id: 0,
        dom_node_id: 0,
        geom: PrimitiveGeom::Sphere {
            center: zc,
            radius: 0.0025,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D {
            min: zc - Vec3::new(0.0025, 0.0025, 0.0025),
            max: zc + Vec3::new(0.0025, 0.0025, 0.0025),
        },
        material: mat,
        portal_id: 0,
    }];
    let z_cam = Camera3D {
        eye: Vec3::new(0.0, 0.0, 0.007),
        target: zc,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near: 0.0005,
        z_far: 1.0,
        zoom: 1.0,
        orthographic: false,
    };
    let z_input = RenderInput::new(&z_prims, &[], &[], z_cam, vp);
    let (zq_owned, zxf) = quantize_scene_to_q16_rebased(&z_input).unwrap();
    assert!(zxf.inv_scale > 1000.0);
    let mut zvram = [0u8; 1024];
    let zrep = Mono1BitBackend::packed_vram()
        .render_q16(&zq_owned.as_ref(), None, &mut zvram)
        .unwrap();
    assert_eq!(zrep.primitives_drawn, 1);
    assert!(zvram.iter().any(|&b| b != 0));
}
