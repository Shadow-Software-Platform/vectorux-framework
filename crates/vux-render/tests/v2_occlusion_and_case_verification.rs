//! Empirical verification of v2 Tier-0 rendering fixes (`VUX-SPEC-09` EPIC-V2-03):
//! 1. Z-interleaved occlusion in `RgbRasterBackend` — foreground opaque panel/modal MUST occlude
//!    background text (eliminating the universal text-bleed-through defect).
//! 2. Visual case distinction in `GlyphMeshCache` — lowercase `'a'..='z'` MUST NOT render identical
//!    to uppercase `'A'..='Z'` (`vector_foundry.rs`).

use vux_font::{FontMode, FontStyle, GlyphRunSpan, TextDirection, shape_text_run};
use vux_math::{
    Aabb3D, Camera3D, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, RenderPrimitive,
    Transform3D, Vec3, Viewport,
};
use vux_render::vector_foundry::GlyphMeshCache;
use vux_render::{RenderInput, RgbRasterBackend};

#[test]
fn v2_rgb_raster_foreground_modal_occludes_background_text() {
    let cam = Camera3D {
        eye: Vec3::new(0.0, 0.0, 5.0),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: core::f64::consts::FRAC_PI_3,
        z_near: 0.1,
        z_far: 100.0,
        zoom: 1.0,
        orthographic: true,
    };
    let vp = Viewport::new(96, 64, 1.0, 8);

    // Background bright white glyph run at z = -1.0
    let mut glyphs = Vec::new();
    let mut diags = Vec::new();
    let style = FontStyle {
        size_em: 1.8,
        weight: 700,
        slant_rad: 0.0,
        extrude_depth: 0.0,
        tracking: 0.0,
        mode: FontMode::Mode1MinkowskiStroke,
        direction: TextDirection::Ltr,
    };
    let (s, l) = shape_text_run("HI", &style, &mut glyphs, &mut diags).unwrap();
    let run = [GlyphRunSpan {
        start: s,
        len: l,
        style,
        transform: Transform3D::translation(Vec3::new(-0.8, -0.5, -1.0)).unwrap(),
        color: OklchColor::new(0.99, 0.0, 0.0, 1.0), // bright white text
        dom_node_id: 1,
    }];

    // Foreground opaque dark-red modal slab at z = +1.0 covering the entire text
    let modal = [RenderPrimitive {
        id: 2,
        dom_node_id: 2,
        geom: PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::new(0.0, 0.0, 1.0),
            half_extents_xy: [2.5, 2.0],
            corner_radius: 0.05,
            half_depth_z: 0.1,
            bevel_radius: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D::new(Vec3::new(-2.5, -2.0, 0.9), Vec3::new(2.5, 2.0, 1.1)).unwrap(),
        material: MaterialStyle {
            fill: PaintStyle::Solid(OklchColor::new(0.35, 0.12, 0.4, 1.0)),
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
    }];

    let mut input_occluded = RenderInput::new(&modal, &glyphs, &run, cam, vp);
    input_occluded.background = OklchColor::new(0.05, 0.0, 0.0, 1.0);
    let (rgba_occ, _, _, _) = RgbRasterBackend::raw_rgba8()
        .render_rgba8(&input_occluded)
        .unwrap();

    // Render identical modal WITHOUT the background text: pixels MUST match 100% (zero text bleed-through!)
    let mut input_modal_only = RenderInput::new(&modal, &[], &[], cam, vp);
    input_modal_only.background = OklchColor::new(0.05, 0.0, 0.0, 1.0);
    let (rgba_only, _, _, _) = RgbRasterBackend::raw_rgba8()
        .render_rgba8(&input_modal_only)
        .unwrap();

    assert_eq!(
        rgba_occ, rgba_only,
        "TEXT BLEED-THROUGH BUG: background text at z=-1.0 bled through opaque foreground modal at z=+1.0!"
    );
}

#[test]
fn v2_vector_foundry_preserves_distinct_lowercase_vs_uppercase_geometry() {
    let mut cache = GlyphMeshCache::new(0);
    let adv_upper = cache.get_ascii('A').advance;
    let max_y_upper = cache
        .get_ascii('A')
        .tris
        .iter()
        .flat_map(|t| [t.p0[1], t.p1[1], t.p2[1]])
        .fold(f32::NEG_INFINITY, f32::max);

    let adv_lower = cache.get_ascii('a').advance;
    let max_y_lower = cache
        .get_ascii('a')
        .tris
        .iter()
        .flat_map(|t| [t.p0[1], t.p1[1], t.p2[1]])
        .fold(f32::NEG_INFINITY, f32::max);

    let min_y_desc = cache
        .get_ascii('g')
        .tris
        .iter()
        .flat_map(|t| [t.p0[1], t.p1[1], t.p2[1]])
        .fold(f32::INFINITY, f32::min);

    assert!(
        max_y_lower < max_y_upper * 0.85,
        "lowercase 'a' ({max_y_lower}) must have smaller x-height than uppercase 'A' ({max_y_upper})"
    );
    assert!(
        adv_lower < adv_upper,
        "lowercase 'a' advance ({adv_lower}) must differ from uppercase 'A' ({adv_upper})"
    );
    assert!(
        min_y_desc < -0.1,
        "descender 'g' ({min_y_desc}) must extend below baseline"
    );
}
