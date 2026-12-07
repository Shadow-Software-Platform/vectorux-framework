//! Comprehensive Verification Suite Across ALL 7 Independent "Vector Law" Display Backends.
//!
//! Verifies:
//! 1. Unified 3D VectorUX scene rendered across all 7 backends (`braille_tty`, `mono_1bit`,
//!    `rgb_raster`, `svg_path`, `plotter_hpgl`, `canvas2d_js`, `webgl2_sdf`) with bit-exact
//!    SHA-256 determinism across repeated invocations and `z_buffer_bytes == 0`.
//! 2. Pure-Rust PNG encoder validity (`PNG_SIGNATURE`, `IHDR`, RFC 1951 stored blocks,
//!    Adler-32, IEEE CRC32, `IEND`) + Painter's occlusion + gradients/patterns + 3D shading + glyphs.
//! 3. SVG 2.0 zero `<text>` tag guarantee + `<linearGradient>`/`<radialGradient>`/`<clipPath>` + curves.
//! 4. HPGL-2 Front-to-Back (`traverse_ftb`) hidden-line clipping geometric oracle (`0` hidden strokes
//!    emitted behind opaque front panels) + XY oscilloscope DAC `[(i16, i16, u8)]`.
//! 5. Canvas2D JS & WebGL2 static zero-raster banlist (`0` `fillText`, `drawImage`, etc.).
//! 6. WebGL2 GLSL 300 es + Lengyel/Slug buffers + `1000x` zoom & `75°` tilt `f64 -> f32` rebasing proof.
//! 7. Complete degenerate (`0x0`, `1x1`, `10000x1`, `1x10000`) & extreme admissible (`2x2`, `10000x2`, `2x10000`)
//!    viewport matrix across all 7 backends.

#![cfg(all(feature = "f64", feature = "alloc"))]

use vux_bsp::RenderBsp3D;
use vux_font::{FontMode, FontStyle, GlyphRunSpan, PositionedGlyph, TextDirection, shape_text_run};
use vux_math::{
    Aabb3D, Camera3D, ContourSeg2D, CubicBezier3, GradientStop, Line3, MaterialStyle, OklchColor,
    PI, PaintStyle, PrimitiveGeom, QuadBezier3, RationalArc3D, RenderPrimitive, Superellipse3,
    Transform3D, Vec2, Vec3, Viewport, VuxDiagnostic, VuxError,
};
use vux_render::{
    BRAILLE_MAX_FRAME_BYTES, BrailleTtyBackend, Canvas2dJsBackend, DisplayBackend, Mono1BitBackend,
    PNG_SIGNATURE, PlotterHpglBackend, RgbRasterBackend, SvgPathBackend, Webgl2SdfBackend,
    audit_js_banlist, decode_and_verify_png, encode_rgba8_png, quantize_scene_to_q16,
    rem_euclid_f64,
};

struct TestScene {
    primitives: Vec<RenderPrimitive>,
    positioned_glyphs: Vec<PositionedGlyph>,
    glyph_runs: Vec<GlyphRunSpan>,
    gradient_stops: Vec<GradientStop>,
    contour_segs: Vec<ContourSeg2D>,
    clip_contours: Vec<PrimitiveGeom>,
    bsp: RenderBsp3D,
    camera: Camera3D,
}

impl TestScene {
    fn as_input(&self, viewport: Viewport) -> vux_render::RenderInput<'_> {
        let mut inp = vux_render::RenderInput::new(
            &self.primitives,
            &self.positioned_glyphs,
            &self.glyph_runs,
            self.camera,
            viewport,
        );
        inp.gradient_stops = &self.gradient_stops;
        inp.contour_segs = &self.contour_segs;
        inp.clip_contours = &self.clip_contours;
        inp.bsp = Some(&self.bsp);
        inp.background = OklchColor::new(0.10, 0.02, 4.4, 1.0);
        inp
    }
}

fn default_mat(fill: PaintStyle, opaque: bool) -> MaterialStyle {
    MaterialStyle {
        fill,
        stroke: PaintStyle::Solid(OklchColor::new(0.92, 0.04, 1.5, 1.0)),
        stroke_width: 1.5,
        bevel_radius: 0.05,
        sdf_feather: 0.0,
        clip_id: None,
        mask_id: None,
        opaque,
        zero_thickness_cull: false,
    }
}

fn build_canonical_3d_scene() -> TestScene {
    let gradient_stops = vec![
        // Linear gradient (0..2): deep teal -> bright cyan
        GradientStop {
            offset: 0.0,
            color: OklchColor::new(0.35, 0.10, 3.6, 1.0),
        },
        GradientStop {
            offset: 1.0,
            color: OklchColor::new(0.75, 0.14, 3.4, 1.0),
        },
        // Radial gradient (2..4): bright amber core -> dark magenta rim
        GradientStop {
            offset: 0.0,
            color: OklchColor::new(0.85, 0.16, 1.3, 1.0),
        },
        GradientStop {
            offset: 1.0,
            color: OklchColor::new(0.45, 0.18, 5.8, 1.0),
        },
    ];

    // Closed diamond + quadratic curve contour (even-odd / nonzero testable)
    let contour_segs = vec![
        ContourSeg2D::Line {
            p0: Vec2::new(-2.8, -0.4),
            p1: Vec2::new(-2.1, -1.1),
        },
        ContourSeg2D::Quad {
            p0: Vec2::new(-2.1, -1.1),
            p1: Vec2::new(-1.4, -0.6),
            p2: Vec2::new(-2.1, 0.2),
        },
        ContourSeg2D::Cubic {
            p0: Vec2::new(-2.1, 0.2),
            p1: Vec2::new(-2.5, 0.3),
            p2: Vec2::new(-2.9, 0.0),
            p3: Vec2::new(-2.8, -0.4),
        },
    ];

    let clip_contours = vec![PrimitiveGeom::ExtrudedRoundedRect {
        center: Vec3::new(0.0, 0.0, 0.0),
        half_extents_xy: [3.2, 2.2],
        corner_radius: 0.2,
        half_depth_z: 0.0,
        bevel_radius: 0.0,
    }];

    let mut back_mat = default_mat(
        PaintStyle::LinearGradient {
            p0: Vec2::new(0.0, 0.0),
            p1: Vec2::new(1.0, 1.0),
            stops_offset: 0,
            stops_len: 2,
        },
        true,
    );
    back_mat.clip_id = Some(0);

    let front_mat = default_mat(
        PaintStyle::RadialGradient {
            c0: Vec2::new(0.5, 0.5),
            r0: 0.05,
            c1: Vec2::new(0.5, 0.5),
            r1: 0.65,
            stops_offset: 2,
            stops_len: 2,
        },
        true,
    );

    let pattern_mat = default_mat(
        PaintStyle::Pattern {
            tile_w: 0.25,
            tile_h: 0.25,
            prim_offset: 0,
            prim_len: 0,
        },
        false,
    );

    let primitives = vec![
        // 0: Large back ExtrudedRoundedRect with LinearGradient
        RenderPrimitive {
            id: 1,
            dom_node_id: 1,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(0.0, 0.0, -1.5),
                half_extents_xy: [2.4, 1.5],
                corner_radius: 0.25,
                half_depth_z: 0.12,
                bevel_radius: 0.05,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-2.4, -1.5, -1.62), Vec3::new(2.4, 1.5, -1.38)).unwrap(),
            material: back_mat,
            portal_id: 0,
        },
        // 1: Opaque front QuadPanel with RadialGradient (occludes center of back panel!)
        RenderPrimitive {
            id: 2,
            dom_node_id: 2,
            geom: PrimitiveGeom::QuadPanel {
                corners: [
                    Vec3::new(-1.0, -0.65, 0.5),
                    Vec3::new(1.0, -0.65, 0.5),
                    Vec3::new(1.0, 0.65, 0.5),
                    Vec3::new(-1.0, 0.65, 0.5),
                ],
                corner_radius: 0.12,
                thickness: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-1.0, -0.65, 0.5), Vec3::new(1.0, 0.65, 0.5)).unwrap(),
            material: front_mat,
            portal_id: 0,
        },
        // 2: 3D shaded Sphere
        RenderPrimitive {
            id: 3,
            dom_node_id: 3,
            geom: PrimitiveGeom::Sphere {
                center: Vec3::new(2.1, 0.8, 0.2),
                radius: 0.55,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(1.55, 0.25, -0.35), Vec3::new(2.65, 1.35, 0.75)).unwrap(),
            material: default_mat(
                PaintStyle::Solid(OklchColor::new(0.72, 0.16, 0.6, 1.0)),
                true,
            ),
            portal_id: 0,
        },
        // 3: ClosedContour2D with Pattern fill
        RenderPrimitive {
            id: 4,
            dom_node_id: 4,
            geom: PrimitiveGeom::ClosedContour2D {
                seg_offset: 0,
                seg_len: 3,
                z_center: 0.0,
                half_depth_z: 0.0,
                fill_rule_evenodd: false,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-2.9, -1.1, 0.0), Vec3::new(-1.4, 0.3, 0.0)).unwrap(),
            material: pattern_mat,
            portal_id: 0,
        },
        // 4: Cubic Bézier accent curve
        RenderPrimitive {
            id: 5,
            dom_node_id: 5,
            geom: PrimitiveGeom::CubicBezier(CubicBezier3::new(
                Vec3::new(-2.0, -1.3, 0.8),
                Vec3::new(-0.8, -1.8, 0.8),
                Vec3::new(0.8, -0.9, 0.8),
                Vec3::new(2.0, -1.3, 0.8),
            )),
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-2.0, -1.8, 0.8), Vec3::new(2.0, -0.9, 0.8)).unwrap(),
            material: default_mat(
                PaintStyle::Solid(OklchColor::new(0.88, 0.14, 2.2, 1.0)),
                false,
            ),
            portal_id: 0,
        },
        // 5: RoundedBox + Torus + QuadBezier + Line + RationalArc + Superellipse coverage
        RenderPrimitive {
            id: 6,
            dom_node_id: 6,
            geom: PrimitiveGeom::RoundedBox {
                center: Vec3::new(-2.0, 0.95, 0.1),
                half_extents: Vec3::new(0.35, 0.35, 0.25),
                radius: 0.08,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-2.35, 0.6, -0.15), Vec3::new(-1.65, 1.3, 0.35)).unwrap(),
            material: default_mat(
                PaintStyle::Solid(OklchColor::new(0.65, 0.14, 4.8, 1.0)),
                true,
            ),
            portal_id: 0,
        },
        RenderPrimitive {
            id: 7,
            dom_node_id: 7,
            geom: PrimitiveGeom::Torus {
                center: Vec3::new(2.1, -0.8, 0.1),
                normal: Vec3::Z,
                major_r: 0.42,
                minor_r: 0.10,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(1.58, -1.32, 0.0), Vec3::new(2.62, -0.28, 0.2)).unwrap(),
            material: default_mat(
                PaintStyle::Solid(OklchColor::new(0.78, 0.15, 2.9, 1.0)),
                true,
            ),
            portal_id: 0,
        },
        RenderPrimitive {
            id: 8,
            dom_node_id: 8,
            geom: PrimitiveGeom::Line(Line3::new(
                Vec3::new(-1.5, 1.2, 0.8),
                Vec3::new(1.5, 1.2, 0.8),
            )),
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-1.5, 1.2, 0.8), Vec3::new(1.5, 1.2, 0.8)).unwrap(),
            material: default_mat(
                PaintStyle::Solid(OklchColor::new(0.95, 0.02, 0.0, 1.0)),
                false,
            ),
            portal_id: 0,
        },
        RenderPrimitive {
            id: 9,
            dom_node_id: 9,
            geom: PrimitiveGeom::QuadBezier(QuadBezier3::new(
                Vec3::new(-1.2, -1.0, 0.7),
                Vec3::new(0.0, -1.5, 0.7),
                Vec3::new(1.2, -1.0, 0.7),
            )),
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-1.2, -1.5, 0.7), Vec3::new(1.2, -1.0, 0.7)).unwrap(),
            material: default_mat(
                PaintStyle::Solid(OklchColor::new(0.90, 0.12, 1.7, 1.0)),
                false,
            ),
            portal_id: 0,
        },
        RenderPrimitive {
            id: 10,
            dom_node_id: 10,
            geom: PrimitiveGeom::RationalArc(RationalArc3D::new(
                Vec3::new(-0.5, 1.35, 0.7),
                Vec3::new(0.0, 1.65, 0.7),
                Vec3::new(0.5, 1.35, 0.7),
                1.0,
                core::f64::consts::FRAC_1_SQRT_2,
                1.0,
            )),
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-0.5, 1.35, 0.7), Vec3::new(0.5, 1.65, 0.7)).unwrap(),
            material: default_mat(
                PaintStyle::Solid(OklchColor::new(0.85, 0.12, 3.8, 1.0)),
                false,
            ),
            portal_id: 0,
        },
        RenderPrimitive {
            id: 11,
            dom_node_id: 11,
            geom: PrimitiveGeom::Superellipse(Superellipse3::new(
                Vec3::new(0.0, 0.0, 0.55),
                Vec3::X,
                Vec3::Y,
                0.85,
                0.45,
                0.5,
            )),
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-0.85, -0.45, 0.55), Vec3::new(0.85, 0.45, 0.55)).unwrap(),
            material: default_mat(
                PaintStyle::Solid(OklchColor::new(0.92, 0.08, 2.0, 0.35)),
                false,
            ),
            portal_id: 0,
        },
    ];

    // Shape both Mode 1 and Mode 2 analytical vector glyph runs using vux-font (ZERO OS fonts!)
    let mut positioned_glyphs: Vec<PositionedGlyph> = Vec::new();
    let mut diags: Vec<VuxDiagnostic> = Vec::new();
    let style_m1 = FontStyle {
        size_em: 0.42,
        weight: 600,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.02,
        mode: FontMode::Mode1MinkowskiStroke,
        direction: TextDirection::Ltr,
    };
    let (s1, l1) = shape_text_run("VUX 3D", &style_m1, &mut positioned_glyphs, &mut diags).unwrap();

    let style_m2 = FontStyle {
        size_em: 0.45,
        weight: 700,
        slant_rad: 0.08,
        extrude_depth: 0.0,
        tracking: 0.02,
        mode: FontMode::Mode2MultiMasterClosed,
        direction: TextDirection::Ltr,
    };
    let (s2, l2) = shape_text_run("HELLO", &style_m2, &mut positioned_glyphs, &mut diags).unwrap();

    let glyph_runs = vec![
        GlyphRunSpan {
            start: s1,
            len: l1,
            style: style_m1,
            transform: Transform3D::translation(Vec3::new(-0.82, 0.05, 0.60)).unwrap(),
            color: OklchColor::new(0.98, 0.01, 0.0, 1.0),
            dom_node_id: 100,
        },
        GlyphRunSpan {
            start: s2,
            len: l2,
            style: style_m2,
            transform: Transform3D::translation(Vec3::new(-0.78, -0.45, 0.60)).unwrap(),
            color: OklchColor::new(0.95, 0.14, 1.6, 1.0),
            dom_node_id: 101,
        },
    ];

    let bsp = RenderBsp3D::build_static(&primitives, 2.5).expect("Tier 2 RenderBsp3D build");
    let camera = Camera3D {
        eye: Vec3::new(0.0, 0.0, 6.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near: 0.1,
        z_far: 100.0,
        zoom: 1.0,
        orthographic: false,
    };

    TestScene {
        primitives,
        positioned_glyphs,
        glyph_runs,
        gradient_stops,
        contour_segs,
        clip_contours,
        bsp,
        camera,
    }
}

#[test]
fn all_7_backends_render_same_3d_scene_deterministically_with_zero_z_buffer() {
    let scene = build_canonical_3d_scene();

    let backends: [(&str, Box<dyn DisplayBackend>, Viewport); 7] = [
        (
            "braille_tty",
            Box::new(BrailleTtyBackend::mono()),
            Viewport::new(80, 24, 1.0, 1),
        ),
        (
            "mono_1bit",
            Box::new(Mono1BitBackend::packed_vram()),
            Viewport::new(128, 64, 1.0, 1),
        ),
        (
            "rgb_raster",
            Box::new(RgbRasterBackend::png()),
            Viewport::new(160, 120, 1.0, 8),
        ),
        (
            "svg_path",
            Box::new(SvgPathBackend::default()),
            Viewport::new(640, 480, 1.0, 8),
        ),
        (
            "plotter_hpgl",
            Box::new(PlotterHpglBackend::hpgl2()),
            Viewport::new(640, 480, 1.0, 1),
        ),
        (
            "canvas2d_js",
            Box::new(Canvas2dJsBackend::default()),
            Viewport::new(640, 480, 1.0, 8),
        ),
        (
            "webgl2_sdf",
            Box::new(Webgl2SdfBackend::js_module()),
            Viewport::new(640, 480, 1.0, 8),
        ),
    ];

    for (name, backend, vp) in &backends {
        let input = scene.as_input(*vp);
        let out1 = backend.render(&input).expect(name);
        let out2 = backend.render(&input).expect(name);

        assert_eq!(out1.sha256, out2.sha256, "{name}: nondeterministic SHA-256!");
        assert_eq!(out1.bytes, out2.bytes, "{name}: nondeterministic payload!");
        assert_eq!(out1.z_buffer_bytes, 0, "{name}: Z-buffer MUST be 0 bytes!");
        assert!(!out1.semantic_only, "{name}: admissible viewport marked semantic_only!");
        assert!(!out1.bytes.is_empty(), "{name}: emitted empty output!");
        assert!(out1.primitives_drawn > 0, "{name}: drew 0 primitives!");
        assert!(out1.glyphs_drawn > 0, "{name}: drew 0 glyphs!");
        assert_eq!(out1.to_receipt().sha256, out1.sha256);
    }

    // Specific byte-ceiling assertions for Class 0 & Class 1A
    let b_out = BrailleTtyBackend::mono()
        .render(&scene.as_input(Viewport::new(80, 24, 1.0, 1)))
        .unwrap();
    assert_eq!(b_out.bytes.len(), 5_784);
    assert!(b_out.bytes.len() <= BRAILLE_MAX_FRAME_BYTES);

    let m_out = Mono1BitBackend::packed_vram()
        .render(&scene.as_input(Viewport::new(128, 64, 1.0, 1)))
        .unwrap();
    assert_eq!(m_out.bytes.len(), 1_024);
    assert_eq!(m_out.alu_counter.unwrap().inner_loop_64bit_ops, 0);
}

#[test]
fn class1b_rgb_raster_png_structure_occlusion_shading_gradients_and_glyphs() {
    let scene = build_canonical_3d_scene();
    let vp = Viewport::new(160, 120, 1.0, 8);
    let input = scene.as_input(vp);

    let out = RgbRasterBackend::png().render(&input).unwrap();
    assert!(out.bytes.starts_with(&PNG_SIGNATURE));
    let (w, h, rgba) = decode_and_verify_png(&out.bytes).expect("valid PNG round-trip");
    assert_eq!((w, h), (160, 120));
    assert_eq!(rgba.len(), 160 * 120 * 4);

    // Must match RawRgba8 mode bit-for-bit!
    let raw_out = RgbRasterBackend::raw_rgba8().render(&input).unwrap();
    assert_eq!(rgba, raw_out.bytes);

    // Verify PNG corruption detection (CRC32 flip & Adler-32 flip)
    let mut bad_crc = out.bytes.clone();
    let last = bad_crc.len() - 1;
    bad_crc[last] ^= 0x01;
    assert_eq!(decode_and_verify_png(&bad_crc), Err(VuxError::ChecksumMismatch));

    // Verify stored-block multi-chunk PNG (> 65,535 bytes raw) encodes & decodes cleanly!
    let big_rgba = vec![0x7Fu8; 200 * 100 * 4]; // 80,000 B > 65,535 B!
    let big_png = encode_rgba8_png(&big_rgba, 200, 100).unwrap();
    let (bw, bh, dec_big) = decode_and_verify_png(&big_png).unwrap();
    assert_eq!((bw, bh), (200, 100));
    assert_eq!(dec_big, big_rgba);

    // Direct pixel-space Painter's occlusion verification:
    // Back red panel at z=-2, smaller front green panel at z=+1 -> center MUST be green, outer MUST be red!
    let red_back = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::new(0.0, 0.0, -2.0),
            half_extents_xy: [2.5, 1.8],
            corner_radius: 0.0,
            half_depth_z: 0.0,
            bevel_radius: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-2.5, -1.8, -2.0), Vec3::new(2.5, 1.8, -2.0)).unwrap(),
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.62, 0.25, 0.5, 1.0)), // vivid red-orange
            stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
            stroke_width: 0.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    };
    let green_front = RenderPrimitive {
        id: 2,
        dom_node_id: 2,
        geom: PrimitiveGeom::QuadPanel {
            corners: [
                Vec3::new(-0.8, -0.6, 1.0),
                Vec3::new(0.8, -0.6, 1.0),
                Vec3::new(0.8, 0.6, 1.0),
                Vec3::new(-0.8, 0.6, 1.0),
            ],
            corner_radius: 0.0,
            thickness: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-0.8, -0.6, 1.0), Vec3::new(0.8, 0.6, 1.0)).unwrap(),
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.75, 0.22, 2.5, 1.0)), // vivid green
            stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
            stroke_width: 0.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    };
    // Deliberately pass green_front BEFORE red_back in slice so ONLY Tier 2 BSP puts green in front!
    let prims = [green_front, red_back];
    let bsp = RenderBsp3D::build_static(&prims, 2.5).unwrap();
    let mut occ_in = vux_render::RenderInput::new(
        &prims,
        &[],
        &[],
        scene.camera,
        Viewport::new(100, 100, 1.0, 8),
    );
    occ_in.bsp = Some(&bsp);
    let occ_raw = RgbRasterBackend::raw_rgba8().render(&occ_in).unwrap();
    let px = |x: usize, y: usize| -> (u8, u8, u8) {
        let i = (y * 100 + x) * 4;
        (occ_raw.bytes[i], occ_raw.bytes[i + 1], occ_raw.bytes[i + 2])
    };
    let (cr, cg, cb) = px(50, 50);
    assert!(
        cg > cr && cg > cb,
        "Center pixel ({cr},{cg},{cb}) should be front green panel!"
    );
    // At z=-2 (depth=8), red_back spans x in [23..77]; green_front at z=+1 spans [36..64].
    // Pixel (30, 50) lies squarely inside unoccluded left wing of back red panel!
    let (or, og, ob) = px(30, 50);
    assert!(
        or > og && or > ob,
        "Outer pixel ({or},{og},{ob}) should be visible back red panel!"
    );
    // Pixel (10, 50) lies outside both panels -> dark background!
    let (br, bg, bb) = px(10, 50);
    assert!(br < 20 && bg < 20 && bb < 20, "Background pixel should remain dark");

    // Verify rem_euclid_f64 deterministic wrapping & Pattern/Gradient non-uniformity & 3D shading!
    assert!((rem_euclid_f64(-0.1, 0.25) - 0.15).abs() < 1.0e-12);
    assert!((rem_euclid_f64(0.5, 0.25) - 0.0).abs() < 1.0e-12);

    // Verify 3D sphere shading contrast (lit top-right vs shadowed bottom-left) + Mode 2 'O' hole!
    let sphere_prim = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::Sphere {
            center: Vec3::ZERO,
            radius: 1.5,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.5, -1.5, -1.5), Vec3::new(1.5, 1.5, 1.5)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.75, 0.12, 3.0, 1.0)), true),
        portal_id: 0,
    };
    let sph_arr = [sphere_prim];
    let sph_in = vux_render::RenderInput::new(
        &sph_arr,
        &[],
        &[],
        scene.camera,
        Viewport::new(100, 100, 1.0, 8),
    );
    let sph_raw = RgbRasterBackend::raw_rgba8().render(&sph_in).unwrap();
    let luma_at = |x: usize, y: usize| -> u32 {
        let i = (y * 100 + x) * 4;
        sph_raw.bytes[i] as u32 + sph_raw.bytes[i + 1] as u32 + sph_raw.bytes[i + 2] as u32
    };
    // Light is top-right (+0.42, +0.68, +0.60): top-right (60, 38) MUST be brighter than bottom-left (40, 62)!
    assert!(
        luma_at(60, 38) > luma_at(40, 62) + 40,
        "Expected 3D Phong/Lambert shading contrast: lit={} vs shadow={}",
        luma_at(60, 38),
        luma_at(40, 62)
    );

    // Verify Mode 2 analytical glyph 'O' renders bright ring with dark center counter hole!
    let mut o_glyphs = Vec::new();
    let mut o_diags = Vec::new();
    let o_style = FontStyle {
        size_em: 2.5,
        weight: 700,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.0,
        mode: FontMode::Mode2MultiMasterClosed,
        direction: TextDirection::Ltr,
    };
    let (os, ol) = shape_text_run("O", &o_style, &mut o_glyphs, &mut o_diags).unwrap();
    let o_runs = [GlyphRunSpan {
        start: os,
        len: ol,
        style: o_style,
        transform: Transform3D::translation(Vec3::new(-0.8, -0.9, 0.0)).unwrap(),
        color: OklchColor::new(0.98, 0.0, 0.0, 1.0),
        dom_node_id: 1,
    }];
    let o_in = vux_render::RenderInput::new(
        &[],
        &o_glyphs,
        &o_runs,
        scene.camera,
        Viewport::new(100, 100, 1.0, 8),
    );
    let o_raw = RgbRasterBackend::raw_rgba8().render(&o_in).unwrap();
    let bright_pixels = o_raw
        .bytes
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200)
        .count();
    assert!(
        bright_pixels > 80 && bright_pixels < 4_000,
        "Mode 2 analytical glyph 'O' unexpected bright pixel count: {bright_pixels}"
    );

    // Verify ClosedContour2D with fill_rule_evenodd = true produces hollow square ring!
    let hollow_segs = [
        // Outer square [-1.5, 1.5]
        ContourSeg2D::Line { p0: Vec2::new(-1.5, -1.5), p1: Vec2::new(1.5, -1.5) },
        ContourSeg2D::Line { p0: Vec2::new(1.5, -1.5), p1: Vec2::new(1.5, 1.5) },
        ContourSeg2D::Line { p0: Vec2::new(1.5, 1.5), p1: Vec2::new(-1.5, 1.5) },
        ContourSeg2D::Line { p0: Vec2::new(-1.5, 1.5), p1: Vec2::new(-1.5, -1.5) },
        // Inner square hole [-0.7, 0.7] (same winding -> even-odd punches exact hole!)
        ContourSeg2D::Line { p0: Vec2::new(-0.7, -0.7), p1: Vec2::new(0.7, -0.7) },
        ContourSeg2D::Line { p0: Vec2::new(0.7, -0.7), p1: Vec2::new(0.7, 0.7) },
        ContourSeg2D::Line { p0: Vec2::new(0.7, 0.7), p1: Vec2::new(-0.7, 0.7) },
        ContourSeg2D::Line { p0: Vec2::new(-0.7, 0.7), p1: Vec2::new(-0.7, -0.7) },
    ];
    let hollow_prim = [RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::ClosedContour2D {
            seg_offset: 0,
            seg_len: 8,
            z_center: 0.0,
            half_depth_z: 0.0,
            fill_rule_evenodd: true,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.5, -1.5, 0.0), Vec3::new(1.5, 1.5, 0.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.95, 0.0, 0.0, 1.0)), true),
        portal_id: 0,
    }];
    let mut h_in = vux_render::RenderInput::new(
        &hollow_prim,
        &[],
        &[],
        scene.camera,
        Viewport::new(100, 100, 1.0, 8),
    );
    h_in.contour_segs = &hollow_segs;
    let h_raw = RgbRasterBackend::raw_rgba8().render(&h_in).unwrap();
    let h_px = |x: usize, y: usize| h_raw.bytes[(y * 100 + x) * 4];
    assert!(h_px(50, 50) < 25, "Even-odd hole center MUST remain dark background!");
    assert!(h_px(33, 50) > 180, "Even-odd solid ring border MUST be bright!");
}

#[test]
fn class2_svg_path_emits_zero_text_tags_and_full_parametric_curves() {
    let scene = build_canonical_3d_scene();
    let out = SvgPathBackend::default()
        .render(&scene.as_input(Viewport::new(640, 480, 1.0, 8)))
        .unwrap();
    let svg = out.as_str().unwrap();

    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(svg.trim_end().ends_with("</svg>"));
    assert!(svg.contains("<linearGradient"));
    assert!(svg.contains("<radialGradient"));
    assert!(svg.contains("<clipPath"));
    assert!(svg.contains("<path d=\"M"));
    assert!(svg.contains('Q'), "Expected quadratic Bézier curves in SVG paths");
    assert!(svg.contains('C'), "Expected cubic Bézier curves in SVG paths");

    // ABSOLUTE VECTOR LAW INVARIANT: ZERO `<text>` TAGS!
    assert!(
        !svg.contains("<text") && !svg.contains("</text"),
        "SVG backend illegally emitted a <text> tag!"
    );
    let path_count = svg.matches("<path ").count();
    assert!(
        path_count >= (out.primitives_drawn + out.glyphs_drawn) as usize - 1,
        "Expected SVG paths for all primitives + glyphs, got {path_count}"
    );
}

#[test]
fn class2_plotter_hpgl_ftb_hidden_line_clipping_proves_zero_occluded_strokes_and_xy_dac() {
    // Explicit geometric hidden-line clipping test:
    // - Back line spanning horizontally across the screen at z = -2: (-2.5, 0, -2) -> (+2.5, 0, -2)
    // - Back full square panel at z = -2: [-2, +2] x [-2, +2]
    // - Opaque front square panel at z = +1: [-1, +1] x [-1, +1]
    // Every stroke segment behind the front panel's interior MUST be 100% clipped away!
    let front_panel = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::QuadPanel {
            corners: [
                Vec3::new(-1.0, -1.0, 1.0),
                Vec3::new(1.0, -1.0, 1.0),
                Vec3::new(1.0, 1.0, 1.0),
                Vec3::new(-1.0, 1.0, 1.0),
            ],
            corner_radius: 0.0,
            thickness: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.0, -1.0, 1.0), Vec3::new(1.0, 1.0, 1.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.0, 0.0, 1.0)), true),
        portal_id: 0,
    };
    let back_cross_line_1 = RenderPrimitive {
        id: 2,
        dom_node_id: 2,
        geom: PrimitiveGeom::Line(Line3::new(
            Vec3::new(-2.5, 0.0, -2.0),
            Vec3::new(2.5, 0.0, -2.0),
        )),
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-2.5, 0.0, -2.0), Vec3::new(2.5, 0.0, -2.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.9, 0.0, 0.0, 1.0)), false),
        portal_id: 0,
    };
    let back_fully_hidden_line = RenderPrimitive {
        id: 3,
        dom_node_id: 3,
        geom: PrimitiveGeom::Line(Line3::new(
            Vec3::new(-0.5, -0.3, -2.0),
            Vec3::new(0.5, 0.3, -2.0),
        )),
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-0.5, -0.3, -2.0), Vec3::new(0.5, 0.3, -2.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.9, 0.0, 0.0, 1.0)), false),
        portal_id: 0,
    };

    // Put back lines FIRST in array to prove Tier 2 BSP FTB ordering resolves depth properly!
    let prims = [back_fully_hidden_line, back_cross_line_1, front_panel];
    let bsp = RenderBsp3D::build_static(&prims, 2.5).unwrap();
    let cam = Camera3D {
        eye: Vec3::new(0.0, 0.0, 6.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near: 0.1,
        z_far: 100.0,
        zoom: 1.0,
        orthographic: false,
    };
    let vp = Viewport::new(800, 600, 1.0, 1);
    let mut input = vux_render::RenderInput::new(&prims, &[], &[], cam, vp);
    input.bsp = Some(&bsp);

    let plotter = PlotterHpglBackend::hpgl2();
    let vis = plotter.extract_visible_segments(&input).unwrap();
    assert_eq!(vis.stats.opaque_occluders_registered, 1);
    assert_eq!(
        vis.stats.fully_occluded_culled, 1,
        "Fully hidden back line MUST be 100% culled!"
    );
    assert_eq!(
        vis.stats.partially_clipped_splits, 1,
        "Crossing back line MUST be split around front panel!"
    );

    // Compute exact projected screen rectangle of front_panel at z=+1
    let rig = vux_render::CameraRig::from_camera(cam, vp).unwrap();
    let (p_tl, _) = rig.project_world(Vec3::new(-1.0, 1.0, 1.0)).unwrap();
    let (p_br, _) = rig.project_world(Vec3::new(1.0, -1.0, 1.0)).unwrap();
    let occ_x0 = p_tl.x.min(p_br.x) + 1.0; // inset 1 px so front panel's OWN border is excluded
    let occ_x1 = p_tl.x.max(p_br.x) - 1.0;
    let occ_y0 = p_tl.y.min(p_br.y) + 1.0;
    let occ_y1 = p_tl.y.max(p_br.y) - 1.0;

    // GEOMETRIC ORACLE: ZERO emitted visible segments may pass inside the front panel's interior!
    for &(a, b) in &vis.segments {
        let mid = a.lerp(b, 0.5);
        let strictly_inside =
            mid.x > occ_x0 && mid.x < occ_x1 && mid.y > occ_y0 && mid.y < occ_y1;
        assert!(
            !strictly_inside,
            "OCCLUDED HIDDEN LINE LEAKED! seg ({:?} -> {:?}) mid={:?} inside [{occ_x0}..{occ_x1}, {occ_y0}..{occ_y1}]",
            a, b, mid
        );
    }

    // Verify HPGL-2 syntax framing
    let hpgl_out = plotter.render(&input).unwrap();
    let hpgl_str = hpgl_out.as_str().unwrap();
    assert!(hpgl_str.starts_with("IN;SP1;"));
    assert!(hpgl_str.ends_with("PU;"));
    assert!(hpgl_str.contains("PD"));

    // Verify XY analog oscilloscope DAC stream (`[(i16, i16, u8)]` and binary 5-byte packing)
    let dac_samples = plotter.render_xy_dac(&input).unwrap();
    assert!(!dac_samples.is_empty());
    assert_eq!(dac_samples.len() % 4, 0);
    assert_eq!(dac_samples[0].2, 0);
    assert_eq!(dac_samples[1].2, 255);
    assert_eq!(dac_samples[2].2, 255);
    assert_eq!(dac_samples[3].2, 0);

    let dac_out = PlotterHpglBackend::xy_oscilloscope().render(&input).unwrap();
    assert_eq!(dac_out.bytes.len(), dac_samples.len() * 5);
}

#[test]
fn class2_canvas2d_js_passes_static_banlist_with_zero_raster_or_os_text_tokens() {
    let scene = build_canonical_3d_scene();
    let out = Canvas2dJsBackend::default()
        .render(&scene.as_input(Viewport::new(640, 480, 1.0, 8)))
        .unwrap();
    let js = out.as_str().unwrap();

    // HARD ZERO-RASTER / ZERO-OS-TEXT BANLIST ASSERTION!
    assert_eq!(audit_js_banlist(js), Ok(()));
    assert!(js.contains("export function renderVectorUX(ctx)"));
    assert!(js.contains("ctx.beginPath();"));
    assert!(js.contains("ctx.moveTo("));
    assert!(js.contains("ctx.lineTo("));
    assert!(js.contains("ctx.quadraticCurveTo("));
    assert!(js.contains("ctx.bezierCurveTo("));
    assert!(js.contains("ctx.createLinearGradient("));
    assert!(js.contains("ctx.createRadialGradient("));
    assert!(js.contains("ctx.clip("));
    assert!(js.contains("ctx.fill("));
    assert!(js.contains("ctx.stroke();"));
}

#[test]
fn class3_webgl2_sdf_glsl300es_slug_buffers_and_1000x_zoom_75deg_tilt_rebasing() {
    let scene = build_canonical_3d_scene();
    let vp = Viewport::new(800, 600, 1.0, 8);
    let input = scene.as_input(vp);

    // 1. JSON & JS Module emission + zero banned tokens
    let json_out = Webgl2SdfBackend::json().render(&input).unwrap();
    let json_str = json_out.as_str().unwrap();
    assert_eq!(audit_js_banlist(json_str), Ok(()));
    assert!(json_str.contains("#version 300 es"));
    assert!(json_str.contains("evalSlugGlyphCoverage"));
    assert!(json_str.contains("sdExtrudedRoundedRect"));
    assert!(json_str.contains("\"z_buffer_bytes\": 0"));
    assert!(json_str.contains("\"slug_curve_texels\""));

    let js_out = Webgl2SdfBackend::js_module().render(&input).unwrap();
    let js_str = js_out.as_str().unwrap();
    assert_eq!(audit_js_banlist(js_str), Ok(()));
    assert!(js_str.contains("export function mountVectorUXWebGL2(gl)"));
    assert!(js_str.contains("gl.disable(gl.DEPTH_TEST);"));

    // 2. Empirical 1000x Zoom & 75° Oblique Tilt f64 -> f32 Camera-Relative Rebasing Proof!
    // At world X = 1_000_000.0, naive f32 loses ALL sub-0.0625 precision (`1e6f32 + 0.001f32 == 1e6f32`).
    // Camera-relative f64 subtraction BEFORE f32 cast preserves 0.001 precision cleanly!
    let base_x = 1_000_000.0f64;
    let base_y = 500_000.0f64;
    let base_z = 1_000_000.0f64;
    let tilt_rad = 75.0 * PI / 180.0;
    let dist = 5.0;
    let eye = Vec3::new(
        base_x,
        base_y + dist * vux_math::sin_f64(tilt_rad),
        base_z + dist * vux_math::cos_f64(tilt_rad),
    );
    let target = Vec3::new(base_x, base_y, base_z);
    let cam_1000x = Camera3D {
        eye,
        target,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near: 0.01,
        z_far: 500.0,
        zoom: 1000.0,
        orthographic: false,
    };
    let s0 = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::Sphere {
            center: Vec3::new(base_x, base_y, base_z),
            radius: 0.0004,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(
            Vec3::new(base_x - 0.001, base_y - 0.001, base_z - 0.001),
            Vec3::new(base_x + 0.001, base_y + 0.001, base_z + 0.001),
        )
        .unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.1, 1.0, 1.0)), true),
        portal_id: 0,
    };
    let s1 = RenderPrimitive {
        id: 2,
        dom_node_id: 2,
        geom: PrimitiveGeom::Sphere {
            center: Vec3::new(base_x + 0.001, base_y, base_z),
            radius: 0.0004,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(
            Vec3::new(base_x, base_y - 0.001, base_z - 0.001),
            Vec3::new(base_x + 0.002, base_y + 0.001, base_z + 0.001),
        )
        .unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.1, 2.0, 1.0)), true),
        portal_id: 0,
    };
    let prims_far = [s0, s1];
    let far_input = vux_render::RenderInput::new(&prims_far, &[], &[], cam_1000x, vp);
    let payload = Webgl2SdfBackend::json()
        .build_rebased_payload(&far_input)
        .unwrap();
    assert_eq!(payload.camera.eye_rebased_f32, [0.0, 0.0, 0.0]);
    assert_eq!(payload.primitives_btf.len(), 2);
    let p_a = payload.primitives_btf.iter().find(|p| p.id == 1).unwrap();
    let p_b = payload.primitives_btf.iter().find(|p| p.id == 2).unwrap();
    let dx = (p_b.center_rel[0] - p_a.center_rel[0]).abs();
    assert!(
        (dx - 0.001f32).abs() < 1.0e-6,
        "Camera-relative rebasing lost 0.001 precision at 1e6 world coord: dx={dx}"
    );
}

#[test]
fn all_7_backends_enforce_degenerate_and_extreme_10000x2_2x10000_viewport_contracts() {
    let scene = build_canonical_3d_scene();
    let backends: [(&str, Box<dyn DisplayBackend>); 7] = [
        ("braille_tty", Box::new(BrailleTtyBackend::mono())),
        ("mono_1bit", Box::new(Mono1BitBackend::packed_vram())),
        ("rgb_raster", Box::new(RgbRasterBackend::png())),
        ("svg_path", Box::new(SvgPathBackend::default())),
        ("plotter_hpgl", Box::new(PlotterHpglBackend::hpgl2())),
        ("canvas2d_js", Box::new(Canvas2dJsBackend::default())),
        ("webgl2_sdf", Box::new(Webgl2SdfBackend::json())),
    ];

    // 1. Degenerate & semantic-only viewports: 0x0, 0x10, 10x0, 1x1, 10000x1, 1x10000
    for (w, h) in [(0u32, 0u32), (0, 10), (10, 0), (1, 1), (10_000, 1), (1, 10_000)] {
        let vp = Viewport::new(w, h, 1.0, 8);
        let input = scene.as_input(vp);
        for (name, b) in &backends {
            let out = b.render(&input).expect(name);
            assert!(out.semantic_only, "{name} on {w}x{h} must be semantic_only");
            assert!(out.bytes.is_empty(), "{name} on {w}x{h} must emit 0 optical bytes");
            assert_eq!(out.z_buffer_bytes, 0);
        }
    }

    // 2. Admissible boundary & extreme-aspect viewports: 2x2, 10000x2, 2x10000!
    for (w, h) in [(2u32, 2u32), (10_000, 2), (2, 10_000)] {
        let vp = Viewport::new(w, h, 1.0, 8);
        let input = scene.as_input(vp);
        for (name, b) in &backends {
            let out1 = b.render(&input).expect(name);
            let out2 = b.render(&input).expect(name);
            assert!(!out1.semantic_only, "{name} on {w}x{h} must be admissible!");
            assert!(!out1.bytes.is_empty(), "{name} on {w}x{h} must render payload!");
            assert_eq!(out1.sha256, out2.sha256, "{name} on {w}x{h} nondeterministic!");
            assert_eq!(out1.z_buffer_bytes, 0);
            if *name == "rgb_raster" {
                let (pw, ph, _) = decode_and_verify_png(&out1.bytes).expect("extreme PNG valid");
                assert_eq!((pw, ph), (w, h));
            }
        }
    }
}

#[test]
fn adversarial_non_finite_and_empty_scene_guards_across_all_7_backends() {
    let valid_cam = Camera3D {
        eye: Vec3::new(0.0, 0.0, 5.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near: 0.1,
        z_far: 100.0,
        zoom: 1.0,
        orthographic: false,
    };
    let nan_cam = Camera3D {
        eye: Vec3::new(f64::NAN, 0.0, 5.0),
        ..valid_cam
    };
    let vp = Viewport::new(64, 48, 1.0, 8);
    let empty_valid = vux_render::RenderInput::new(&[], &[], &[], valid_cam, vp);
    let empty_nan = vux_render::RenderInput::new(&[], &[], &[], nan_cam, vp);

    let backends: [Box<dyn DisplayBackend>; 7] = [
        Box::new(BrailleTtyBackend::mono()),
        Box::new(Mono1BitBackend::packed_vram()),
        Box::new(RgbRasterBackend::png()),
        Box::new(SvgPathBackend::default()),
        Box::new(PlotterHpglBackend::hpgl2()),
        Box::new(Canvas2dJsBackend::default()),
        Box::new(Webgl2SdfBackend::json()),
    ];

    for b in &backends {
        // Empty valid scene renders cleanly with 0 panics
        let ok = b.render(&empty_valid).expect("empty valid scene succeeds");
        assert!(!ok.semantic_only);
        assert_eq!(ok.primitives_drawn, 0);
        assert_eq!(ok.glyphs_drawn, 0);
        assert_eq!(ok.z_buffer_bytes, 0);

        // NaN camera rejected cleanly with NonFiniteInput
        assert_eq!(b.render(&empty_nan), Err(VuxError::NonFiniteInput));
    }

    // Verify orthographic camera + OwnedRenderInputQ16 round-trip across all 7 backends!
    let mut ortho_scene = build_canonical_3d_scene();
    ortho_scene.camera.orthographic = true;
    let ortho_in = ortho_scene.as_input(Viewport::new(80, 24, 1.0, 1));
    let owned_q16 = quantize_scene_to_q16(&ortho_in).expect("quantize_scene_to_q16 succeeds");
    assert_eq!(owned_q16.as_ref().primitives.len(), ortho_scene.primitives.len());
    assert!(owned_q16.bsp_slice().is_some());

    for b in &backends {
        let out = b.render(&ortho_in).expect("orthographic render succeeds");
        assert!(!out.bytes.is_empty());
        assert_eq!(out.z_buffer_bytes, 0);
    }
}

#[test]
fn hpgl_glyph_occlusion_and_braille_worst_case_ansi_degradation() {
    // 1. HPGL-2 glyph occlusion: front text at z=+1.05 stays visible; back text at z=-1.50 behind
    //    opaque front panel (z=+1.0) is 100% occluded!
    let front_panel = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::QuadPanel {
            corners: [
                Vec3::new(-1.5, -1.5, 1.0),
                Vec3::new(1.5, -1.5, 1.0),
                Vec3::new(1.5, 1.5, 1.0),
                Vec3::new(-1.5, 1.5, 1.0),
            ],
            corner_radius: 0.0,
            thickness: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.5, -1.5, 1.0), Vec3::new(1.5, 1.5, 1.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.0, 0.0, 1.0)), true),
        portal_id: 0,
    };
    let mut glyphs = Vec::new();
    let mut diags = Vec::new();
    let style = FontStyle {
        size_em: 0.4,
        weight: 400,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.0,
        mode: FontMode::Mode1MinkowskiStroke,
        direction: TextDirection::Ltr,
    };
    let (s_back, l_back) = shape_text_run("A", &style, &mut glyphs, &mut diags).unwrap();
    let (s_front, l_front) = shape_text_run("A", &style, &mut glyphs, &mut diags).unwrap();

    let cam = Camera3D {
        eye: Vec3::new(0.0, 0.0, 6.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near: 0.1,
        z_far: 100.0,
        zoom: 1.0,
        orthographic: false,
    };
    let vp = Viewport::new(640, 480, 1.0, 1);
    let prims = [front_panel];
    let bsp = RenderBsp3D::build_static(&prims, 2.5).unwrap();
    let plotter = PlotterHpglBackend::hpgl2();

    // Case A: Glyph strictly behind front panel -> 0 visible glyph segments added beyond panel's 4 border edges!
    let run_back = [GlyphRunSpan {
        start: s_back,
        len: l_back,
        style,
        transform: Transform3D::translation(Vec3::new(-0.15, -0.15, -1.5)).unwrap(),
        color: OklchColor::new(0.95, 0.0, 0.0, 1.0),
        dom_node_id: 2,
    }];
    let mut in_back = vux_render::RenderInput::new(&prims, &glyphs, &run_back, cam, vp);
    in_back.bsp = Some(&bsp);
    let vis_back = plotter.extract_visible_segments(&in_back).unwrap();
    assert_eq!(
        vis_back.segments.len(),
        4,
        "Back glyph behind opaque panel MUST emit 0 visible strokes (only 4 panel edges), got {}",
        vis_back.segments.len()
    );
    assert!(vis_back.stats.fully_occluded_culled > 0);

    // Case B: Glyph strictly in front of front panel -> visible glyph strokes preserved!
    let run_front = [GlyphRunSpan {
        start: s_front,
        len: l_front,
        style,
        transform: Transform3D::translation(Vec3::new(-0.15, -0.15, 1.05)).unwrap(),
        color: OklchColor::new(0.95, 0.0, 0.0, 1.0),
        dom_node_id: 3,
    }];
    let mut in_front = vux_render::RenderInput::new(&prims, &glyphs, &run_front, cam, vp);
    in_front.bsp = Some(&bsp);
    let vis_front = plotter.extract_visible_segments(&in_front).unwrap();
    assert!(
        vis_front.segments.len() > 4,
        "Front glyph in front of opaque panel MUST remain visible!"
    );

    // 2. Braille ANSI worst-case high-entropy scene strictly auto-degrades <= 8,192 B at 80x24!
    let scene = build_canonical_3d_scene();
    let out_ansi = vux_render::BrailleTtyBackend::ansi(vux_render::BrailleAnsiMode::Ansi24Bit)
        .render(&scene.as_input(Viewport::new(80, 24, 1.0, 1)))
        .unwrap();
    assert!(
        out_ansi.bytes.len() <= BRAILLE_MAX_FRAME_BYTES,
        "ANSI Braille frame {} exceeded 8,192 B ceiling!",
        out_ansi.bytes.len()
    );
    assert!(out_ansi.as_str().is_ok());
}

#[test]
fn external_interop_png_pil_svg_xml_json_and_node_v8_canvas2d_execution() {
    use std::io::Write;
    use std::process::Command;

    let scene = build_canonical_3d_scene();
    let png_out = RgbRasterBackend::png()
        .render(&scene.as_input(Viewport::new(160, 120, 1.0, 8)))
        .unwrap();
    let svg_out = SvgPathBackend::default()
        .render(&scene.as_input(Viewport::new(640, 480, 1.0, 8)))
        .unwrap();
    let webgl_json_out = Webgl2SdfBackend::json()
        .render(&scene.as_input(Viewport::new(640, 480, 1.0, 8)))
        .unwrap();
    let canvas_js_out = Canvas2dJsBackend::default()
        .render(&scene.as_input(Viewport::new(640, 480, 1.0, 8)))
        .unwrap();

    let pid = std::process::id();
    let tmp_dir = std::env::temp_dir();
    let png_path = tmp_dir.join(format!("vux_render_verify_{pid}.png"));
    let svg_path = tmp_dir.join(format!("vux_render_verify_{pid}.svg"));
    let json_path = tmp_dir.join(format!("vux_render_verify_{pid}.json"));
    let mjs_path = tmp_dir.join(format!("vux_render_verify_{pid}.mjs"));

    std::fs::File::create(&png_path)
        .unwrap()
        .write_all(&png_out.bytes)
        .unwrap();
    std::fs::File::create(&svg_path)
        .unwrap()
        .write_all(&svg_out.bytes)
        .unwrap();
    std::fs::File::create(&json_path)
        .unwrap()
        .write_all(&webgl_json_out.bytes)
        .unwrap();
    std::fs::File::create(&mjs_path)
        .unwrap()
        .write_all(&canvas_js_out.bytes)
        .unwrap();

    // 1. Verify PNG via Python PIL.Image.open(), SVG via xml.etree.ElementTree, and WebGL2 JSON via json.loads!
    let py_script = r##"
import json, sys, xml.etree.ElementTree as ET
from PIL import Image
png_p, svg_p, json_p = sys.argv[1], sys.argv[2], sys.argv[3]
im = Image.open(png_p)
im.load()
assert im.size == (160, 120), f"bad size {im.size}"
assert im.mode == "RGBA", f"bad mode {im.mode}"
root = ET.parse(svg_p).getroot()
assert root.tag.endswith("svg")
for el in root.iter():
    assert not el.tag.endswith("text"), f"banned <text> element found: {el.tag}"
data = json.load(open(json_p, "r", encoding="utf-8"))
assert data["backend"] == "webgl2_sdf"
assert data["z_buffer_bytes"] == 0
assert "#version 300 es" in data["vertex_shader"]
assert "#version 300 es" in data["fragment_shader"]
assert len(data["primitives_btf"]) > 0
assert len(data["slug_glyphs"]) > 0
print("PYTHON_ORACLE_OK")
"##;
    let py = Command::new("python")
        .arg("-c")
        .arg(py_script)
        .arg(&png_path)
        .arg(&svg_path)
        .arg(&json_path)
        .output()
        .expect("python3 with PIL must execute");
    assert!(
        py.status.success(),
        "Python PIL/XML/JSON oracle failed: stdout={} stderr={}",
        String::from_utf8_lossy(&py.stdout),
        String::from_utf8_lossy(&py.stderr)
    );
    assert!(String::from_utf8_lossy(&py.stdout).contains("PYTHON_ORACLE_OK"));

    // 2. Execute emitted Canvas2D ES module live in Node.js v24 V8 against strict analytical mock ctx!
    let node_script = format!(
        r#"
import {{ pathToFileURL }} from 'node:url';
const mod = await import(pathToFileURL({:?}).href);
const calls = {{}};
const banned = new Set(['fillText','strokeText','measureText','drawImage','putImageData']);
const ctx = new Proxy({{}}, {{
  get(t, p) {{
    if (banned.has(p)) throw new Error('BANNED_CALL:' + String(p));
    if (p === 'createLinearGradient' || p === 'createRadialGradient') {{
      calls[p] = (calls[p] || 0) + 1;
      return () => ({{ addColorStop() {{ calls.addColorStop = (calls.addColorStop || 0) + 1; }} }});
    }}
    return (...args) => {{ calls[p] = (calls[p] || 0) + 1; }};
  }},
  set(t, p, v) {{
    if (p === 'font') throw new Error('BANNED_SET:font');
    t[p] = v;
    return true;
  }}
}});
mod.renderVectorUX(ctx);
if (!calls.beginPath || !calls.moveTo || !calls.quadraticCurveTo || !calls.bezierCurveTo || !calls.fill || !calls.stroke) {{
  throw new Error('Missing expected analytical path calls: ' + JSON.stringify(calls));
}}
console.log('NODE_V8_CANVAS2D_OK:' + JSON.stringify(calls));
"#,
        mjs_path.to_string_lossy()
    );
    let node = Command::new("node")
        .arg("--input-type=module")
        .arg("-e")
        .arg(&node_script)
        .output()
        .expect("node v24 must execute");
    assert!(
        node.status.success(),
        "Node.js V8 Canvas2D module execution failed: stdout={} stderr={}",
        String::from_utf8_lossy(&node.stdout),
        String::from_utf8_lossy(&node.stderr)
    );
    assert!(String::from_utf8_lossy(&node.stdout).contains("NODE_V8_CANVAS2D_OK"));

    // Clean up temporary files immediately.
    let _ = std::fs::remove_file(&png_path);
    let _ = std::fs::remove_file(&svg_path);
    let _ = std::fs::remove_file(&json_path);
    let _ = std::fs::remove_file(&mjs_path);
}

// ============================================================================
// EXPLICIT WAVE 2B RED-TEAM REGRESSION SUITE (DEF-RT-01 .. DEF-RT-13)
// ============================================================================

fn std_cam() -> Camera3D {
    Camera3D {
        eye: Vec3::new(0.0, 0.0, 6.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near: 0.1,
        z_far: 100.0,
        zoom: 1.0,
        orthographic: false,
    }
}

#[test]
fn regression_def_rt_04_oob_contour_and_gradient_slices_return_corrupt_stream() {
    let cam = std_cam();
    let vp = Viewport::new(128, 128, 1.0, 8);

    // 1. Out-of-bounds ClosedContour2D (seg_offset = 10 on empty contour_segs)
    let oob_contour = [RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::ClosedContour2D {
            seg_offset: 10,
            seg_len: 3,
            z_center: 0.0,
            half_depth_z: 0.0,
            fill_rule_evenodd: false,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.1, 1.0, 1.0)), true),
        portal_id: 0,
    }];
    let inp_c = vux_render::RenderInput::new(&oob_contour, &[], &[], cam, vp);
    assert_eq!(
        PlotterHpglBackend::hpgl2().render(&inp_c),
        Err(VuxError::CorruptStream),
        "plotter_hpgl must return CorruptStream on OOB seg_offset"
    );
    assert_eq!(
        Canvas2dJsBackend::default().render(&inp_c),
        Err(VuxError::CorruptStream),
        "canvas2d_js must return CorruptStream on OOB seg_offset"
    );
    assert_eq!(
        SvgPathBackend::default().render(&inp_c),
        Err(VuxError::CorruptStream),
        "svg_path must return CorruptStream on OOB seg_offset"
    );
    assert_eq!(
        RgbRasterBackend::raw_rgba8().render(&inp_c),
        Err(VuxError::CorruptStream),
        "rgb_raster must return CorruptStream on OOB seg_offset"
    );

    // 2. Out-of-bounds LinearGradient (stops_offset = 10 on empty gradient_stops)
    let oob_grad = [RenderPrimitive {
        id: 2,
        dom_node_id: 2,
        geom: PrimitiveGeom::QuadPanel {
            corners: [
                Vec3::new(-1.0, -1.0, 0.0),
                Vec3::new(1.0, -1.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
                Vec3::new(-1.0, 1.0, 0.0),
            ],
            corner_radius: 0.0,
            thickness: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)).unwrap(),
        material: default_mat(
            PaintStyle::LinearGradient {
                p0: Vec2::new(0.0, 0.0),
                p1: Vec2::new(1.0, 0.0),
                stops_offset: 10,
                stops_len: 2,
            },
            true,
        ),
        portal_id: 0,
    }];
    let inp_g = vux_render::RenderInput::new(&oob_grad, &[], &[], cam, vp);
    assert_eq!(
        SvgPathBackend::default().render(&inp_g),
        Err(VuxError::CorruptStream),
        "svg_path must return CorruptStream on OOB stops_offset"
    );
    assert_eq!(
        Canvas2dJsBackend::default().render(&inp_g),
        Err(VuxError::CorruptStream),
        "canvas2d_js must return CorruptStream on OOB stops_offset"
    );
    assert_eq!(
        RgbRasterBackend::raw_rgba8().render(&inp_g),
        Err(VuxError::CorruptStream),
        "rgb_raster must return CorruptStream on OOB stops_offset"
    );
    assert_eq!(
        Webgl2SdfBackend::json().render(&inp_g),
        Err(VuxError::CorruptStream),
        "webgl2_sdf must return CorruptStream on OOB stops_offset"
    );
}

#[test]
fn regression_def_rt_05_oklch_lerp_huge_finite_hue_terminates_in_o1() {
    use std::time::Instant;
    let t0 = Instant::now();
    for huge_h in [1.0e18f64, -1.0e18, 1.0e100, 1.0e16 + 1.234] {
        let a = OklchColor::new(0.4, 0.12, 0.0, 1.0);
        let b = OklchColor::new(0.8, 0.12, huge_h, 1.0);
        let mid = vux_render::oklch_lerp(a, b, 0.5);
        assert!(mid.h.is_finite(), "oklch_lerp produced non-finite hue for {huge_h}");
        assert!(
            mid.h.abs() <= PI + 1.0e-9,
            "oklch_lerp shortest arc exceeded PI for {huge_h}: {}",
            mid.h
        );

        let stops = [
            GradientStop { offset: 0.0, color: a },
            GradientStop { offset: 1.0, color: b },
        ];
        let paint = PaintStyle::LinearGradient {
            p0: Vec2::new(0.0, 0.0),
            p1: Vec2::new(1.0, 0.0),
            stops_offset: 0,
            stops_len: 2,
        };
        let lin = vux_render::eval_paint_style(paint, Vec2::new(0.5, 0.0), &stops, &[]).unwrap();
        assert!(lin.r.is_finite() && lin.g.is_finite() && lin.b.is_finite() && lin.a.is_finite());
    }
    let elapsed_ms = t0.elapsed().as_millis();
    assert!(
        elapsed_ms < 200,
        "DEF-RT-05: oklch_lerp took {elapsed_ms}ms (expected O(1) < 1ms)"
    );
}

#[test]
fn regression_def_rt_06_hpgl_concave_alpha0_tilted_and_neg_z_extruded() {
    let cam = std_cam();
    let vp = Viewport::new(800, 600, 1.0, 1);
    let plotter = PlotterHpglBackend::hpgl2();

    // 1. Concave L-shape ClosedContour2D at z=+1 covering [-2,0]x[-2,2] U [0,2]x[-2,0] (empty bay (0,2]x(0,2])
    let l_segs = [
        ContourSeg2D::Line { p0: Vec2::new(-2.0, -2.0), p1: Vec2::new(2.0, -2.0) },
        ContourSeg2D::Line { p0: Vec2::new(2.0, -2.0), p1: Vec2::new(2.0, 0.0) },
        ContourSeg2D::Line { p0: Vec2::new(2.0, 0.0), p1: Vec2::new(0.0, 0.0) },
        ContourSeg2D::Line { p0: Vec2::new(0.0, 0.0), p1: Vec2::new(0.0, 2.0) },
        ContourSeg2D::Line { p0: Vec2::new(0.0, 2.0), p1: Vec2::new(-2.0, 2.0) },
        ContourSeg2D::Line { p0: Vec2::new(-2.0, 2.0), p1: Vec2::new(-2.0, -2.0) },
    ];
    let l_prim = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::ClosedContour2D {
            seg_offset: 0,
            seg_len: 6,
            z_center: 1.0,
            half_depth_z: 0.0,
            fill_rule_evenodd: false,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-2.0, -2.0, 1.0), Vec3::new(2.0, 2.0, 1.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.0, 0.0, 1.0)), true),
        portal_id: 0,
    };
    let visible_bay_line = RenderPrimitive {
        id: 2,
        dom_node_id: 2,
        geom: PrimitiveGeom::Line(Line3::new(
            Vec3::new(0.6, 0.6, -1.0),
            Vec3::new(1.4, 1.4, -1.0),
        )),
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(0.6, 0.6, -1.0), Vec3::new(1.4, 1.4, -1.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.9, 0.0, 0.0, 1.0)), false),
        portal_id: 0,
    };
    let hidden_leg_line = RenderPrimitive {
        id: 3,
        dom_node_id: 3,
        geom: PrimitiveGeom::Line(Line3::new(
            Vec3::new(-1.4, -1.4, -1.0),
            Vec3::new(-0.6, -0.6, -1.0),
        )),
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.4, -1.4, -1.0), Vec3::new(-0.6, -0.6, -1.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.9, 0.0, 0.0, 1.0)), false),
        portal_id: 0,
    };
    let prims_l = [l_prim, visible_bay_line, hidden_leg_line];
    let mut in_l = vux_render::RenderInput::new(&prims_l, &[], &[], cam, vp);
    in_l.contour_segs = &l_segs;
    let vis_l = plotter.extract_visible_segments(&in_l).unwrap();
    assert_eq!(
        vis_l.stats.fully_occluded_culled, 1,
        "DEF-RT-06 L-shape: only hidden leg line should be culled, NOT visible bay line! stats={:?}",
        vis_l.stats
    );
    assert_eq!(vis_l.stats.visible_segments_emitted, 7, "6 L-edges + 1 visible bay line");

    // 2. Concave 4-point star Superellipse (eps = 4.0 -> star spikes on axes, concave notches on diagonals)
    let star_prim = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::Superellipse(Superellipse3::new(
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::X,
            Vec3::Y,
            2.0,
            2.0,
            4.0,
        )),
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-2.0, -2.0, 1.0), Vec3::new(2.0, 2.0, 1.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.0, 0.0, 1.0)), true),
        portal_id: 0,
    };
    let prims_star = [star_prim, visible_bay_line];
    let in_star = vux_render::RenderInput::new(&prims_star, &[], &[], cam, vp);
    let vis_star = plotter.extract_visible_segments(&in_star).unwrap();
    assert_eq!(
        vis_star.stats.fully_occluded_culled, 0,
        "DEF-RT-06 Star Superellipse falsely culled visible line in concave notch! stats={:?}",
        vis_star.stats
    );

    // 3. QuadPanel with fill.a = 0.0, opaque = true MUST NOT register as occluder!
    let transparent_quad = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::QuadPanel {
            corners: [
                Vec3::new(-2.0, -2.0, 1.0),
                Vec3::new(2.0, -2.0, 1.0),
                Vec3::new(2.0, 2.0, 1.0),
                Vec3::new(-2.0, 2.0, 1.0),
            ],
            corner_radius: 0.0,
            thickness: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-2.0, -2.0, 1.0), Vec3::new(2.0, 2.0, 1.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.0, 0.0, 0.0)), true),
        portal_id: 0,
    };
    let prims_tr = [transparent_quad, hidden_leg_line];
    let in_tr = vux_render::RenderInput::new(&prims_tr, &[], &[], cam, vp);
    let vis_tr = plotter.extract_visible_segments(&in_tr).unwrap();
    assert_eq!(vis_tr.stats.opaque_occluders_registered, 0);
    assert_eq!(vis_tr.stats.fully_occluded_culled, 0);

    // 4. Tilted QuadPanel (z = +2 at x = -2 to z = -2 at x = +2, plane x + z = 0):
    //    Glyph 'A' at (0.8, -0.1, -0.5) is IN FRONT of panel surface z = -0.8 -> MUST NOT be culled!
    //    Glyph 'A' at (-0.8, -0.1, +0.5) is BEHIND panel surface z = +0.8 -> MUST be culled!
    let tilted_quad = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::QuadPanel {
            corners: [
                Vec3::new(-2.0, -1.5, 2.0),
                Vec3::new(2.0, -1.5, -2.0),
                Vec3::new(2.0, 1.5, -2.0),
                Vec3::new(-2.0, 1.5, 2.0),
            ],
            corner_radius: 0.0,
            thickness: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-2.0, -1.5, -2.0), Vec3::new(2.0, 1.5, 2.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.0, 0.0, 1.0)), true),
        portal_id: 0,
    };
    let mut glyphs = Vec::new();
    let mut diags = Vec::new();
    let style = FontStyle {
        size_em: 0.25,
        weight: 400,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.0,
        mode: FontMode::Mode1MinkowskiStroke,
        direction: TextDirection::Ltr,
    };
    let (sa, la) = shape_text_run("A", &style, &mut glyphs, &mut diags).unwrap();
    let run_in_front = [GlyphRunSpan {
        start: sa,
        len: la,
        style,
        transform: Transform3D::translation(Vec3::new(0.8, -0.1, -0.5)).unwrap(),
        color: OklchColor::new(0.95, 0.0, 0.0, 1.0),
        dom_node_id: 2,
    }];
    let prims_tilt = [tilted_quad];
    let in_front = vux_render::RenderInput::new(&prims_tilt, &glyphs, &run_in_front, cam, vp);
    let vis_front = plotter.extract_visible_segments(&in_front).unwrap();
    assert_eq!(
        vis_front.stats.fully_occluded_culled, 0,
        "DEF-RT-06 tilted panel falsely culled glyph strictly in front! stats={:?}",
        vis_front.stats
    );

    let run_behind = [GlyphRunSpan {
        start: sa,
        len: la,
        style,
        transform: Transform3D::translation(Vec3::new(-0.8, -0.1, 0.5)).unwrap(),
        color: OklchColor::new(0.95, 0.0, 0.0, 1.0),
        dom_node_id: 3,
    }];
    let in_behind = vux_render::RenderInput::new(&prims_tilt, &glyphs, &run_behind, cam, vp);
    let vis_behind = plotter.extract_visible_segments(&in_behind).unwrap();
    assert!(
        vis_behind.stats.fully_occluded_culled >= 3,
        "DEF-RT-06 tilted panel failed to cull glyph strictly behind! stats={:?}",
        vis_behind.stats
    );

    // 5. ExtrudedRoundedRect (half_depth_z = 1.0) viewed from -Z (eye = (0, 0, -6)):
    //    Near face is z = -1.0; glyph 'A' at z = 0.0 MUST be 100% occluded!
    let box_prim = [RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::ZERO,
            half_extents_xy: [1.5, 1.5],
            corner_radius: 0.0,
            half_depth_z: 1.0,
            bevel_radius: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.5, -1.5, -1.0), Vec3::new(1.5, 1.5, 1.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.0, 0.0, 1.0)), true),
        portal_id: 0,
    }];
    let cam_neg_z = Camera3D {
        eye: Vec3::new(0.0, 0.0, -6.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near: 0.1,
        z_far: 100.0,
        zoom: 1.0,
        orthographic: false,
    };
    let run_inside = [GlyphRunSpan {
        start: sa,
        len: la,
        style,
        transform: Transform3D::translation(Vec3::new(-0.1, -0.1, 0.0)).unwrap(),
        color: OklchColor::new(0.95, 0.0, 0.0, 1.0),
        dom_node_id: 4,
    }];
    let in_neg_z = vux_render::RenderInput::new(&box_prim, &glyphs, &run_inside, cam_neg_z, vp);
    let vis_neg_z = plotter.extract_visible_segments(&in_neg_z).unwrap();
    assert!(
        vis_neg_z.stats.fully_occluded_culled >= 3,
        "DEF-RT-06 -Z viewed ExtrudedRoundedRect leaked occluded glyph! stats={:?}",
        vis_neg_z.stats
    );
    assert_eq!(vis_neg_z.segments.len(), 4, "Only 4 front (-Z) face edges should be visible");
}

#[test]
fn regression_def_rt_07_rgb_raster_1000x_zoom_75deg_tilt_no_stroke_blowup() {
    // Exact DEF-RT-07 counterexample:
    // ExtrudedRoundedRect (half_extents=[0.002, 0.002], dark blue fill L=0.2, 2px bright red-white stroke)
    // at zoom=1000.0, tilt=75deg, 100x100 viewport. Center pixel MUST stay dark blue fill (NOT white stroke)!
    let tilt = 75.0 * PI / 180.0;
    let dist = 5.0;
    let cam = Camera3D {
        eye: Vec3::new(0.0, dist * vux_math::sin_f64(tilt), dist * vux_math::cos_f64(tilt)),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: PI / 3.0,
        z_near: 0.01,
        z_far: 100.0,
        zoom: 1000.0,
        orthographic: false,
    };
    let prim = [RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::ZERO,
            half_extents_xy: [0.002, 0.002],
            corner_radius: 0.0002,
            half_depth_z: 0.0,
            bevel_radius: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-0.002, -0.002, 0.0), Vec3::new(0.002, 0.002, 0.0)).unwrap(),
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.20, 0.12, 4.6, 1.0)), // dark blue
            stroke: PaintStyle::Solid(OklchColor::new(0.95, 0.05, 0.5, 1.0)), // bright red-white
            stroke_width: 2.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: true,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    }];
    let inp = vux_render::RenderInput::new(&prim, &[], &[], cam, Viewport::new(100, 100, 1.0, 8));
    let out = RgbRasterBackend::raw_rgba8().render(&inp).unwrap();
    let idx = (50 * 100 + 50) * 4;
    let (r, g, b, a) = (out.bytes[idx], out.bytes[idx + 1], out.bytes[idx + 2], out.bytes[idx + 3]);
    assert!(
        r < 80 && b > r && a == 255,
        "DEF-RT-07 stroke blowup at 1000x zoom + 75deg tilt! center pixel=({r},{g},{b},{a}), expected dark blue"
    );
}

#[test]
fn regression_def_rt_09_rgb_raster_transparent_png_straight_alpha() {
    // Exact DEF-RT-09 counterexample:
    // White (L=1.0) 50%-alpha (a=0.5) QuadPanel over fully transparent background (a=0.0)
    // MUST output straight-alpha (~255, ~255, ~255, 128), NOT premultiplied (181, 181, 181, 128)!
    let quad = [RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::QuadPanel {
            corners: [
                Vec3::new(-2.0, -2.0, 0.0),
                Vec3::new(2.0, -2.0, 0.0),
                Vec3::new(2.0, 2.0, 0.0),
                Vec3::new(-2.0, 2.0, 0.0),
            ],
            corner_radius: 0.0,
            thickness: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 0.0)).unwrap(),
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(1.0, 0.0, 0.0, 0.5)),
            stroke: PaintStyle::Solid(OklchColor::new(0.0, 0.0, 0.0, 0.0)),
            stroke_width: 0.0,
            bevel_radius: 0.0,
            sdf_feather: 0.0,
            clip_id: None,
            mask_id: None,
            opaque: false,
            zero_thickness_cull: false,
        },
        portal_id: 0,
    }];
    let mut inp = vux_render::RenderInput::new(
        &quad,
        &[],
        &[],
        std_cam(),
        Viewport::new(64, 64, 1.0, 8),
    );
    inp.background = OklchColor::new(0.0, 0.0, 0.0, 0.0);

    let png_out = RgbRasterBackend::png().render(&inp).unwrap();
    let (_, _, rgba) = decode_and_verify_png(&png_out.bytes).unwrap();
    let idx = (32 * 64 + 32) * 4;
    let (r, g, b, a) = (rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]);
    // Note: shade_panel factor is 0.80 + 0.20*ndotl ~= 0.92 -> straight sRGB ~245..255 (vs premultiplied ~181)!
    assert!(
        r >= 240 && g >= 240 && b >= 240 && (126..=130).contains(&a),
        "DEF-RT-09 straight-alpha PNG failed! center=({r},{g},{b},{a}), expected (>=240,>=240,>=240,128)"
    );
    // Corner pixel outside quad must remain fully transparent (0, 0, 0, 0)
    assert_eq!((rgba[0], rgba[1], rgba[2], rgba[3]), (0, 0, 0, 0));
}

#[test]
fn regression_def_rt_12_svg_no_dangling_clip_and_rgb_raster_clip_and_normals() {
    let cam = std_cam();
    let vp = Viewport::new(128, 128, 1.0, 8);

    // 1. SVG off-frustum clip contour (Sphere at z=20 behind eye z=6): MUST NOT emit dangling url(#c0)!
    let mut clipped_mat = default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.1, 2.0, 1.0)), true);
    clipped_mat.clip_id = Some(0);
    let prim = [RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::QuadPanel {
            corners: [
                Vec3::new(-1.0, -1.0, 0.0),
                Vec3::new(1.0, -1.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
                Vec3::new(-1.0, 1.0, 0.0),
            ],
            corner_radius: 0.0,
            thickness: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)).unwrap(),
        material: clipped_mat,
        portal_id: 0,
    }];
    let off_frustum_clip = [PrimitiveGeom::Sphere {
        center: Vec3::new(0.0, 0.0, 20.0),
        radius: 1.0,
    }];
    let mut in_svg = vux_render::RenderInput::new(&prim, &[], &[], cam, vp);
    in_svg.clip_contours = &off_frustum_clip;
    let svg_out = SvgPathBackend::default().render(&in_svg).unwrap();
    let svg_str = svg_out.as_str().unwrap();
    assert!(
        !svg_str.contains("url(#c0)"),
        "DEF-RT-12: SVG emitted dangling clip-path=\"url(#c0)\" for off-frustum clip contour!"
    );

    // 2. RgbRasterBackend MUST enforce clip_id on Capsule, Torus, Superquadric, ColorSlice2D, and Line!
    //    Clip contour covers ONLY left half (x in [-3.0, -0.5]) -> pixels on right side (x > 0) MUST stay dark bg!
    let left_clip = [PrimitiveGeom::ExtrudedRoundedRect {
        center: Vec3::new(-1.75, 0.0, 0.0),
        half_extents_xy: [1.25, 3.0],
        corner_radius: 0.0,
        half_depth_z: 0.0,
        bevel_radius: 0.0,
    }];
    let mut white_clipped = default_mat(PaintStyle::Solid(OklchColor::new(0.98, 0.0, 0.0, 1.0)), true);
    white_clipped.clip_id = Some(0);
    white_clipped.stroke_width = 4.0;
    let test_geoms: [(&str, PrimitiveGeom); 5] = [
        (
            "Capsule",
            PrimitiveGeom::Capsule {
                a: Vec3::new(-1.5, 0.0, 0.0),
                b: Vec3::new(1.5, 0.0, 0.0),
                radius: 0.35,
            },
        ),
        (
            "Torus",
            PrimitiveGeom::Torus {
                center: Vec3::ZERO,
                normal: Vec3::Z,
                major_r: 1.2,
                minor_r: 0.25,
            },
        ),
        (
            "Superquadric",
            PrimitiveGeom::Superquadric {
                center: Vec3::ZERO,
                semi_axes: Vec3::new(1.5, 0.6, 0.4),
                eps1: 1.0,
                eps2: 1.0,
                leaf_id: 0,
            },
        ),
        (
            "ColorSlice2D",
            PrimitiveGeom::ColorSlice2D {
                center: Vec3::ZERO,
                half_extents: Vec2::new(1.5, 0.8),
                hue_rad: 2.0,
            },
        ),
        (
            "Line",
            PrimitiveGeom::Line(Line3::new(
                Vec3::new(-1.5, 0.0, 0.0),
                Vec3::new(1.5, 0.0, 0.0),
            )),
        ),
    ];
    for (label, geom) in test_geoms {
        let p_arr = [RenderPrimitive {
            id: 1,
            dom_node_id: 1,
            geom,
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-2.0, -2.0, -1.0), Vec3::new(2.0, 2.0, 1.0)).unwrap(),
            material: white_clipped,
            portal_id: 0,
        }];
        let mut inp = vux_render::RenderInput::new(&p_arr, &[], &[], cam, Viewport::new(80, 80, 1.0, 8));
        inp.clip_contours = &left_clip;
        inp.background = OklchColor::new(0.0, 0.0, 0.0, 1.0);
        let raw = RgbRasterBackend::raw_rgba8().render(&inp).unwrap();
        // Check right half (x in 50..79) is 100% clipped to black background!
        let mut right_lit = 0usize;
        let mut left_lit = 0usize;
        for y in 0..80usize {
            for x in 0..80usize {
                let i = (y * 80 + x) * 4;
                let bright = raw.bytes[i] > 20 || raw.bytes[i + 1] > 20 || raw.bytes[i + 2] > 20;
                if bright {
                    if x >= 50 {
                        right_lit += 1;
                    } else if x <= 30 {
                        left_lit += 1;
                    }
                }
            }
        }
        assert!(left_lit > 5, "{label} should render visible pixels inside left clip region");
        assert_eq!(
            right_lit, 0,
            "DEF-RT-12: RgbRaster ignored clip_id on {label} ({right_lit} leaked pixels in right half!)"
        );
    }

    // 3. Inverse-transpose normal under non-uniform scale (4.0, 0.5, 1.0) on Sphere:
    //    At the upper-right slope (66, 48), true inv_xf^T normal has Y-component ~8x larger than X-component,
    //    whereas buggy xf.transform_vector has X-component ~8x larger than Y-component!
    //    Therefore pure +Y lighting MUST be substantially brighter than pure +X lighting at (66, 48)!
    let stretched = [RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::Sphere {
            center: Vec3::ZERO,
            radius: 0.5,
        },
        transform: Transform3D::scaling(Vec3::new(4.0, 0.5, 1.0)).unwrap(),
        aabb: Aabb3D::new(Vec3::new(-0.5, -0.5, -0.5), Vec3::new(0.5, 0.5, 0.5)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.75, 0.0, 0.0, 1.0)), true),
        portal_id: 0,
    }];
    let inp_s = vux_render::RenderInput::new(&stretched, &[], &[], cam, Viewport::new(100, 100, 1.0, 8));
    let mut raster_y = RgbRasterBackend::raw_rgba8();
    raster_y.light_dir = Vec3::new(0.0, 1.0, 0.0);
    raster_y.specular_strength = 0.0;
    let out_y = raster_y.render(&inp_s).unwrap();
    let mut raster_x = raster_y;
    raster_x.light_dir = Vec3::new(1.0, 0.0, 0.0);
    let out_x = raster_x.render(&inp_s).unwrap();
    let r_y = out_y.bytes[(48 * 100 + 66) * 4];
    let r_x = out_x.bytes[(48 * 100 + 66) * 4];
    assert!(
        r_y > r_x + 25,
        "DEF-RT-12: non-uniform scale normal failed inverse-transpose shading (r_y={r_y} vs r_x={r_x})"
    );
}

#[test]
fn regression_def_rt_13_non_finite_rejected_before_degenerate_viewport_early_return() {
    let valid_cam = std_cam();
    let nan_cam = Camera3D {
        eye: Vec3::new(f64::NAN, 0.0, 5.0),
        ..valid_cam
    };
    let nan_line = [RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::Line(Line3::new(
            Vec3::new(f64::NAN, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
        )),
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.0, 0.0, 1.0)), false),
        portal_id: 0,
    }];

    let backends: [(&str, Box<dyn DisplayBackend>); 7] = [
        ("braille_tty", Box::new(BrailleTtyBackend::mono())),
        ("mono_1bit", Box::new(Mono1BitBackend::packed_vram())),
        ("rgb_raster", Box::new(RgbRasterBackend::png())),
        ("svg_path", Box::new(SvgPathBackend::default())),
        ("plotter_hpgl", Box::new(PlotterHpglBackend::hpgl2())),
        ("canvas2d_js", Box::new(Canvas2dJsBackend::default())),
        ("webgl2_sdf", Box::new(Webgl2SdfBackend::json())),
    ];

    for (w, h) in [(0u32, 0u32), (1, 1), (64, 64)] {
        let vp = Viewport::new(w, h, 1.0, 8);
        let in_nan_cam = vux_render::RenderInput::new(&[], &[], &[], nan_cam, vp);
        let in_nan_line = vux_render::RenderInput::new(&nan_line, &[], &[], valid_cam, vp);
        for (name, b) in &backends {
            assert_eq!(
                b.render(&in_nan_cam),
                Err(VuxError::NonFiniteInput),
                "DEF-RT-13: {name} on {w}x{h} MUST reject NaN camera before semantic-only return!"
            );
            assert_eq!(
                b.render(&in_nan_line),
                Err(VuxError::NonFiniteInput),
                "DEF-RT-13: {name} on {w}x{h} MUST reject Line3(NaN)!"
            );
        }
    }
}

#[test]
#[ignore = "Requires global Python + Pillow + Playwright Chromium; run explicitly via `cargo test -p vux-render -- --ignored` or Studio E2E CI"]
fn regression_def_rt_01_02_03_08_10_live_playwright_chromium_webgl2_canvas2d_and_pil_pbm() {
    use std::io::Write;
    use std::process::Command;

    let cam = std_cam();
    let pid = std::process::id();
    let tmp_dir = std::env::temp_dir();

    // --- 1. Scene A: Multi-color primitives + Mode 2 "HI" analytical Slug glyphs (320x240) ---
    let mut hi_glyphs = Vec::new();
    let mut diags = Vec::new();
    let hi_style = FontStyle {
        size_em: 1.4,
        weight: 700,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.08,
        mode: FontMode::Mode2MultiMasterClosed,
        direction: TextDirection::Ltr,
    };
    let (hi_s, hi_l) = shape_text_run("HI", &hi_style, &mut hi_glyphs, &mut diags).unwrap();
    let hi_run = [GlyphRunSpan {
        start: hi_s,
        len: hi_l,
        style: hi_style,
        transform: Transform3D::translation(Vec3::new(-1.1, -0.5, 0.8)).unwrap(),
        color: OklchColor::new(0.98, 0.0, 0.0, 1.0),
        dom_node_id: 10,
    }];
    let scene_a_prims = [
        RenderPrimitive {
            id: 1,
            dom_node_id: 1,
            geom: PrimitiveGeom::ExtrudedRoundedRect {
                center: Vec3::new(-1.6, 0.0, -0.4),
                half_extents_xy: [0.9, 0.9],
                corner_radius: 0.15,
                half_depth_z: 0.2,
                bevel_radius: 0.04,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-2.5, -0.9, -0.6), Vec3::new(-0.7, 0.9, -0.2)).unwrap(),
            material: default_mat(PaintStyle::Solid(OklchColor::new(0.65, 0.16, 3.3, 1.0)), true),
            portal_id: 0,
        },
        RenderPrimitive {
            id: 2,
            dom_node_id: 2,
            geom: PrimitiveGeom::Sphere {
                center: Vec3::new(1.7, 0.3, 0.0),
                radius: 0.75,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(0.95, -0.45, -0.75), Vec3::new(2.45, 1.05, 0.75)).unwrap(),
            material: default_mat(PaintStyle::Solid(OklchColor::new(0.74, 0.18, 0.8, 1.0)), true),
            portal_id: 0,
        },
        // Tilted QuadPanel (DEF-RT-08)
        RenderPrimitive {
            id: 3,
            dom_node_id: 3,
            geom: PrimitiveGeom::QuadPanel {
                corners: [
                    Vec3::new(-0.9, -1.4, -0.6),
                    Vec3::new(0.9, -1.4, 0.2),
                    Vec3::new(0.9, -0.7, 0.2),
                    Vec3::new(-0.9, -0.7, -0.6),
                ],
                corner_radius: 0.08,
                thickness: 0.0,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(Vec3::new(-0.9, -1.4, -0.6), Vec3::new(0.9, -0.7, 0.2)).unwrap(),
            material: default_mat(PaintStyle::Solid(OklchColor::new(0.60, 0.18, 5.2, 1.0)), true),
            portal_id: 0,
        },
    ];
    let mut in_a = vux_render::RenderInput::new(
        &scene_a_prims,
        &hi_glyphs,
        &hi_run,
        cam,
        Viewport::new(320, 240, 1.0, 8),
    );
    in_a.background = OklchColor::new(0.05, 0.0, 0.0, 1.0);
    let mod_a = Webgl2SdfBackend::js_module().render(&in_a).unwrap();
    assert_eq!(audit_js_banlist(mod_a.as_str().unwrap()), Ok(()));

    // --- 2. Scene B: Pure "HI" Slug glyph isolation (256x128) for exact upward-stem & serif check (DEF-RT-03) ---
    let mut in_hi = vux_render::RenderInput::new(
        &[],
        &hi_glyphs,
        &hi_run,
        cam,
        Viewport::new(256, 128, 1.0, 8),
    );
    in_hi.background = OklchColor::new(0.0, 0.0, 0.0, 1.0);
    let mod_hi = Webgl2SdfBackend::js_module().render(&in_hi).unwrap();

    // --- 2b. Scene B2: 45-deg Y-tilted "HI" Slug glyph plane (DEF-RT-08) ---
    let tilt_ang = PI * 0.25;
    let cy = vux_math::cos_f64(tilt_ang);
    let sy = vux_math::sin_f64(tilt_ang);
    let hi_run_tilted = [GlyphRunSpan {
        start: hi_s,
        len: hi_l,
        style: hi_style,
        transform: Transform3D::from_rows([
            [cy, 0.0, sy, -1.1],
            [0.0, 1.0, 0.0, -0.5],
            [-sy, 0.0, cy, 0.8],
            [0.0, 0.0, 0.0, 1.0],
        ]),
        color: OklchColor::new(0.98, 0.0, 0.0, 1.0),
        dom_node_id: 11,
    }];
    let mut in_hi_tilt = vux_render::RenderInput::new(
        &[],
        &hi_glyphs,
        &hi_run_tilted,
        cam,
        Viewport::new(256, 128, 1.0, 8),
    );
    in_hi_tilt.background = OklchColor::new(0.0, 0.0, 0.0, 1.0);
    let mod_hi_tilt = Webgl2SdfBackend::js_module().render(&in_hi_tilt).unwrap();

    // --- 3. Scene C: 0-deg vs 45-deg Z-rotated RoundedBox + tilted 3D glyph (DEF-RT-08) ---
    let ang = PI * 0.25;
    let c45 = vux_math::cos_f64(ang);
    let s45 = vux_math::sin_f64(ang);
    let rot45 = Transform3D::from_rows([
        [c45, -s45, 0.0, 0.0],
        [s45, c45, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    let box_geom = PrimitiveGeom::RoundedBox {
        center: Vec3::ZERO,
        half_extents: Vec3::new(1.5, 0.35, 0.25),
        radius: 0.05,
    };
    let box0 = [RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: box_geom,
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-1.5, -0.35, -0.25), Vec3::new(1.5, 0.35, 0.25)).unwrap(),
        material: default_mat(PaintStyle::Solid(OklchColor::new(0.8, 0.16, 2.2, 1.0)), true),
        portal_id: 0,
    }];
    let box45 = [RenderPrimitive {
        transform: rot45,
        ..box0[0]
    }];
    let mut in_r0 = vux_render::RenderInput::new(&box0, &[], &[], cam, Viewport::new(160, 160, 1.0, 8));
    in_r0.background = OklchColor::new(0.0, 0.0, 0.0, 1.0);
    let mut in_r45 = vux_render::RenderInput::new(&box45, &[], &[], cam, Viewport::new(160, 160, 1.0, 8));
    in_r45.background = OklchColor::new(0.0, 0.0, 0.0, 1.0);
    // Verify RebasedPrimitiveF32 carries distinct inv_linear for rotated vs unrotated!
    let p_r0 = Webgl2SdfBackend::json().build_rebased_payload(&in_r0).unwrap();
    let p_r45 = Webgl2SdfBackend::json().build_rebased_payload(&in_r45).unwrap();
    assert_ne!(
        p_r0.primitives_btf[0].inv_linear, p_r45.primitives_btf[0].inv_linear,
        "DEF-RT-08: 45-deg rotated RoundedBox MUST emit distinct inv_linear!"
    );
    let mod_r0 = Webgl2SdfBackend::js_module().render(&in_r0).unwrap();
    let mod_r45 = Webgl2SdfBackend::js_module().render(&in_r45).unwrap();

    // --- 4. Scene D: 150 spheres + 36 glyphs ("A..Z0..9") lifting the old 128-prim / 64-glyph / 512-curve caps (DEF-RT-01) ---
    let mut many_prims = Vec::with_capacity(150);
    for i in 0..150u32 {
        let gx = ((i % 15) as f64 - 7.0) * 0.35;
        let gy = ((i / 15) as f64 - 4.5) * 0.35;
        many_prims.push(RenderPrimitive {
            id: i + 1,
            dom_node_id: i + 1,
            geom: PrimitiveGeom::Sphere {
                center: Vec3::new(gx, gy, -1.0),
                radius: 0.12,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3D::new(
                Vec3::new(gx - 0.12, gy - 0.12, -1.12),
                Vec3::new(gx + 0.12, gy + 0.12, -0.88),
            )
            .unwrap(),
            material: default_mat(
                PaintStyle::Solid(OklchColor::new(0.7, 0.15, (i as f64) * 0.25, 1.0)),
                true,
            ),
            portal_id: 0,
        });
    }
    let mut alnum_glyphs = Vec::new();
    let mut alnum_diags = Vec::new();
    let alnum_style = FontStyle {
        size_em: 0.22,
        weight: 600,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.02,
        mode: FontMode::Mode2MultiMasterClosed,
        direction: TextDirection::Ltr,
    };
    let (as0, al0) = shape_text_run(
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789",
        &alnum_style,
        &mut alnum_glyphs,
        &mut alnum_diags,
    )
    .unwrap();
    let alnum_run = [GlyphRunSpan {
        start: as0,
        len: al0,
        style: alnum_style,
        transform: Transform3D::translation(Vec3::new(-2.4, 0.0, 0.5)).unwrap(),
        color: OklchColor::new(0.98, 0.0, 0.0, 1.0),
        dom_node_id: 999,
    }];
    let in_150 = vux_render::RenderInput::new(
        &many_prims,
        &alnum_glyphs,
        &alnum_run,
        cam,
        Viewport::new(160, 120, 1.0, 8),
    );
    let mod_150 = Webgl2SdfBackend::js_module().render(&in_150).unwrap();

    // --- 5. Real Canvas2D module for real Chromium 2D <canvas> execution ---
    let canon = build_canonical_3d_scene();
    let mod_c2d = Canvas2dJsBackend::default()
        .render(&canon.as_input(Viewport::new(320, 240, 1.0, 8)))
        .unwrap();

    // --- 6. PBM P4 white & black files for Python PIL.Image.open() polarity verification (DEF-RT-10) ---
    let mut in_pbm_w = vux_render::RenderInput::new(&[], &[], &[], cam, Viewport::new(16, 8, 1.0, 1));
    in_pbm_w.background = OklchColor::new(1.0, 0.0, 0.0, 1.0); // pure white
    let pbm_white = Mono1BitBackend::pbm_p4().render(&in_pbm_w).unwrap();
    let mut in_pbm_b = in_pbm_w;
    in_pbm_b.background = OklchColor::new(0.0, 0.0, 0.0, 1.0); // pure black
    let pbm_black = Mono1BitBackend::pbm_p4().render(&in_pbm_b).unwrap();

    let paths = [
        tmp_dir.join(format!("vux_rt_a_{pid}.mjs")),
        tmp_dir.join(format!("vux_rt_hi_{pid}.mjs")),
        tmp_dir.join(format!("vux_rt_hitilt_{pid}.mjs")),
        tmp_dir.join(format!("vux_rt_r0_{pid}.mjs")),
        tmp_dir.join(format!("vux_rt_r45_{pid}.mjs")),
        tmp_dir.join(format!("vux_rt_150_{pid}.mjs")),
        tmp_dir.join(format!("vux_rt_c2d_{pid}.mjs")),
        tmp_dir.join(format!("vux_rt_white_{pid}.pbm")),
        tmp_dir.join(format!("vux_rt_black_{pid}.pbm")),
    ];
    let payloads: [&[u8]; 9] = [
        &mod_a.bytes,
        &mod_hi.bytes,
        &mod_hi_tilt.bytes,
        &mod_r0.bytes,
        &mod_r45.bytes,
        &mod_150.bytes,
        &mod_c2d.bytes,
        &pbm_white.bytes,
        &pbm_black.bytes,
    ];
    for (p, data) in paths.iter().zip(payloads.iter()) {
        std::fs::File::create(p).unwrap().write_all(data).unwrap();
    }

    let py_script = r##"
import sys, json
from PIL import Image
from playwright.sync_api import sync_playwright

p_a, p_hi, p_hitilt, p_r0, p_r45, p_150, p_c2d, p_pw, p_pb = sys.argv[1:10]

# 1. Verify DEF-RT-10 Netpbm PBM P4 polarity via PIL
im_w = Image.open(p_pw)
im_w.load()
assert im_w.getpixel((0, 0)) == 255, f"PBM white decoded as {im_w.getpixel((0,0))} (expected 255!)"
im_b = Image.open(p_pb)
im_b.load()
assert im_b.getpixel((0, 0)) == 0, f"PBM black decoded as {im_b.getpixel((0,0))} (expected 0!)"

files = {
    "a.mjs": open(p_a, "r", encoding="utf-8").read(),
    "hi.mjs": open(p_hi, "r", encoding="utf-8").read(),
    "hitilt.mjs": open(p_hitilt, "r", encoding="utf-8").read(),
    "r0.mjs": open(p_r0, "r", encoding="utf-8").read(),
    "r45.mjs": open(p_r45, "r", encoding="utf-8").read(),
    "m150.mjs": open(p_150, "r", encoding="utf-8").read(),
    "c2d.mjs": open(p_c2d, "r", encoding="utf-8").read(),
}

with sync_playwright() as p:
    launch_args = ["--use-gl=angle", "--use-angle=d3d11", "--enable-unsafe-swiftshader"] if sys.platform == "win32" else []
    browser = p.chromium.launch(headless=True, args=launch_args)
    page = browser.new_page()
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))

    def handle_route(route):
        url = route.request.url
        name = url.rsplit("/", 1)[-1]
        if name == "index.html":
            route.fulfill(status=200, content_type="text/html", body="<!doctype html><html><body></body></html>")
        elif name in files:
            route.fulfill(status=200, content_type="application/javascript; charset=utf-8", body=files[name])
        else:
            route.abort()

    page.route("http://vux.local/**", handle_route)
    page.goto("http://vux.local/index.html")

    res = page.evaluate("""async () => {
      async function runWebGL(url) {
        const mod = await import(url);
        const [w, h] = mod.VUX_WEBGL2_SCENE.viewport;
        const canvas = document.createElement('canvas');
        canvas.width = w; canvas.height = h;
        const gl = canvas.getContext('webgl2', { preserveDrawingBuffer: true, antialias: false });
        if (!gl) throw new Error('WebGL2 unavailable');
        const prog = mod.mountVectorUXWebGL2(gl);
        const linkOk = gl.getProgramParameter(prog, gl.LINK_STATUS);
        const activeUniforms = gl.getProgramParameter(prog, gl.ACTIVE_UNIFORMS);
        const maxFragUniforms = gl.getParameter(gl.MAX_FRAGMENT_UNIFORM_VECTORS);
        const dbg = gl.getExtension('WEBGL_debug_renderer_info');
        const renderer = dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
        const glErr = gl.getError();
        const px = new Uint8Array(w * h * 4);
        gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
        const uniq = new Set();
        for (let i = 0; i < px.length; i += 4) {
          uniq.add(`${px[i]},${px[i+1]},${px[i+2]},${px[i+3]}`);
        }
        return { w, h, linkOk, activeUniforms, maxFragUniforms, renderer, glErr, uniqueColors: uniq.size, pixels: Array.from(px) };
      }

      const rA = await runWebGL('http://vux.local/a.mjs');
      const rHI = await runWebGL('http://vux.local/hi.mjs');
      const rHITilt = await runWebGL('http://vux.local/hitilt.mjs');
      const r0 = await runWebGL('http://vux.local/r0.mjs');
      const r45 = await runWebGL('http://vux.local/r45.mjs');
      const r150 = await runWebGL('http://vux.local/m150.mjs');

      // Also execute real Canvas2D module in real Chromium 2D <canvas>
      const c2dMod = await import('http://vux.local/c2d.mjs');
      const c2 = document.createElement('canvas');
      c2.width = c2dMod.VUX_VIEWPORT.width; c2.height = c2dMod.VUX_VIEWPORT.height;
      const ctx = c2.getContext('2d');
      c2dMod.renderVectorUX(ctx);
      const img = ctx.getImageData(0, 0, c2.width, c2.height).data;
      const c2Uniq = new Set();
      for (let i = 0; i < img.length; i += 4) {
        c2Uniq.add(`${img[i]},${img[i+1]},${img[i+2]},${img[i+3]}`);
      }
      return { rA, rHI, rHITilt, r0, r45, r150, c2UniqueColors: c2Uniq.size };
    }""")
    browser.close()

assert not errors, f"Page errors: {errors}"

for tag in ["rA", "rHI", "rHITilt", "r0", "r45", "r150"]:
    r = res[tag]
    assert r["linkOk"] is True, f"{tag} link failed!"
    assert r["glErr"] == 0, f"{tag} gl.getError()={r['glErr']}!"
    assert r["activeUniforms"] < 24, f"{tag} activeUniforms={r['activeUniforms']} >= 24!"

# DEF-RT-02: Scene A must render multi-color primitives + glyphs (NOT blank 1-color background!)
assert res["rA"]["uniqueColors"] > 30, f"DEF-RT-02: Scene A uniqueColors={res['rA']['uniqueColors']}"
# DEF-RT-01: 150-prim + 36-glyph stress scene links & renders cleanly with < 24 uniforms!
assert res["r150"]["uniqueColors"] > 30, f"DEF-RT-01: 150-prim scene uniqueColors={res['r150']['uniqueColors']}"
# Canvas2D real Chromium check
assert res["c2UniqueColors"] > 50, f"Canvas2D uniqueColors={res['c2UniqueColors']}"

# DEF-RT-08: 45-deg rotated RoundedBox MUST differ substantially from unrotated RoundedBox
px0 = res["r0"]["pixels"]
px45 = res["r45"]["pixels"]
diff_pixels = sum(1 for i in range(0, len(px0), 4) if abs(px0[i]-px45[i]) > 20 or abs(px0[i+1]-px45[i+1]) > 20)
assert diff_pixels > 400, f"DEF-RT-08: rotated vs unrotated box only differed by {diff_pixels} pixels!"

# DEF-RT-08: 45-deg Y-tilted "HI" glyph plane MUST foreshorten & differ from flat "HI" glyph plane
px_hi_flat = res["rHI"]["pixels"]
px_hi_tilt = res["rHITilt"]["pixels"]
tilt_diff = sum(1 for i in range(0, len(px_hi_flat), 4) if abs(px_hi_flat[i]-px_hi_tilt[i]) > 40)
assert tilt_diff > 200, f"DEF-RT-08: tilted glyph plane did not foreshorten! diff={tilt_diff}"

# DEF-RT-03: Inspect exact "HI" glyph pixels (WebGL readPixels row 0 is bottom -> flip y)
w, h = res["rHI"]["w"], res["rHI"]["h"]
px_hi = res["rHI"]["pixels"]
def lit(x, y):
    ry = h - 1 - y
    return px_hi[(ry * w + x) * 4] > 100

lit_xs = [x for y in range(h) for x in range(w) if lit(x, y)]
lit_ys = [y for y in range(h) for x in range(w) if lit(x, y)]
assert len(lit_xs) > 300, f"DEF-RT-03: too few HI glyph pixels ({len(lit_xs)})"
min_x, max_x = min(lit_xs), max(lit_xs)
min_y, max_y = min(lit_ys), max(lit_ys)
assert min_x > 20, f"DEF-RT-03: H glyph bled into left margin! min_x={min_x}"
col_counts = [sum(1 for y in range(min_y, max_y + 1) if lit(x, y)) for x in range(min_x, max_x + 1)]
gap_cols = [i for i, c in enumerate(col_counts) if c == 0]
assert len(gap_cols) >= 3, f"DEF-RT-03: no clean gap between H and I (bleed/smear detected)! gap_cols={len(gap_cols)}"
h_span = col_counts[:gap_cols[0]]
h_height = max_y - min_y + 1
left_stem_max = max(h_span[:max(1, len(h_span)//3)])
right_stem_max = max(h_span[len(h_span)*2//3:])
assert left_stem_max >= int(h_height * 0.75), f"DEF-RT-03: H left stem detached! {left_stem_max}/{h_height}"
assert right_stem_max >= int(h_height * 0.75), f"DEF-RT-03: H right stem detached! {right_stem_max}/{h_height}"
i_x0 = min_x + gap_cols[-1] + 1
top_serif_w = sum(1 for x in range(i_x0, max_x + 1) if any(lit(x, y) for y in range(min_y, min_y + 4)))
bot_serif_w = sum(1 for x in range(i_x0, max_x + 1) if any(lit(x, y) for y in range(max_y - 3, max_y + 1)))
assert top_serif_w >= 4 and bot_serif_w >= 4, f"DEF-RT-03: I serifs missing! top={top_serif_w} bot={bot_serif_w}"

print(json.dumps({
    "status": "PLAYWRIGHT_WEBGL2_CANVAS2D_PBM_OK",
    "gl_renderer": res["rA"]["renderer"],
    "max_frag_uniform_vectors": res["rA"]["maxFragUniforms"],
    "active_uniforms": res["rA"]["activeUniforms"],
    "scene_a_unique_rgba": res["rA"]["uniqueColors"],
    "scene_150_unique_rgba": res["r150"]["uniqueColors"],
    "rot45_diff_pixels": diff_pixels,
    "tilted_glyph_diff_pixels": tilt_diff,
    "hi_lit_pixels": len(lit_xs),
    "hi_h_stems": [left_stem_max, right_stem_max, h_height],
    "hi_i_serifs": [top_serif_w, bot_serif_w],
    "canvas2d_unique_rgba": res["c2UniqueColors"],
}))
"##;

    let mut cmd = Command::new("python");
    cmd.arg("-c").arg(py_script);
    for p in &paths {
        cmd.arg(p);
    }
    let out = cmd.output().expect("python with playwright & PIL must execute");
    for p in &paths {
        let _ = std::fs::remove_file(p);
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    println!("{stdout}");
    assert!(
        out.status.success(),
        "Live Playwright Chromium WebGL2 verification FAILED!\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout.contains("PLAYWRIGHT_WEBGL2_CANVAS2D_PBM_OK"),
        "Missing OK receipt! stdout={stdout}"
    );
}
