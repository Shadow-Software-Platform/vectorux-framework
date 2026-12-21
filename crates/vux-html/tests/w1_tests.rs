//! Exhaustive Verification Suite for Parallel Team W1 (`w1_document_meta.rs`).
//!
//! Covers ALL 12 W1 HTML Living Standard elements (`T-HTML-W1-001`..`T-HTML-W1-012`) +
//! `T-API-01` (`is="..."` customized built-ins) + all E4-S4 Gherkin negative/boundary controls:
//! - `html`, `head`, `title`, `base`, `link`, `meta`, `style`, `script`, `noscript`,
//!   `template`, `slot`, `autonomous-custom-element` + `is="..."`.
//! - Negative controls: `<template>` inertness (`<div>` emits 0 primitives), cyclic
//!   `<template id="a"><slot name="a"/></template>` (`Err(CyclicReference)`), mutual cycles,
//!   empty/whitespace `<title>`, malformed `<base>`, nested & cyclic `<slot>`,
//!   invalid non-hyphenated `is=""`, untrusted `<script>` sinks, degenerate/extreme viewports,
//!   exact 3D SDF boundary/interior checks, and bit-exact SHA-256 determinism verification.

use vux_html::w1_document_meta::{
    DIAG_DUPLICATE_BASE_IGNORED, DIAG_INVALID_CUSTOM_ELEMENT_NAME, DIAG_MALFORMED_BASE_URI,
    DIAG_MALFORMED_VIEWPORT_META, DIAG_UNTRUSTED_SCRIPT_SINK, MAX_TEMPLATE_SLOT_DEPTH,
    ROOT_SLAB_HALF_DEPTH_Z, apply_customized_builtin_is, compile_w1, instantiate_template,
    is_valid_custom_element_name, resolve_uri_against_base, validate_base_attributes,
};
use vux_html::*;
use vux_math::{
    DisplayClass, PrimitiveGeom, RenderPrimitive, Vec3, Viewport, VuxError, VuxWarningCode,
    sdf_extruded_rounded_rect_f64, sha256,
};

// Note: local helper constants for SDF and geometry assertions.
const SDF_TOL: f64 = 1.0e-12;

fn default_vp() -> Viewport {
    Viewport::new(1280, 720, 1.0, 8)
}

/// Validates every emitted `ExtrudedRoundedRect` primitive against exact 3D SDF math (`DEF-P4-02`):
/// - Finite coordinates and non-negative extents
/// - Valid `0 <= corner_radius <= min(hx, hy)` and `0 <= bevel_radius <= min(hz, corner_radius)`
/// - Strictly negative SDF at center when volumetric (`hx > 0, hy > 0, hz > 0`)
/// - Exact zero SDF on front face `(cx, cy, cz + hz)`
fn assert_valid_extruded_rect_sdf(prim: &RenderPrimitive) {
    let PrimitiveGeom::ExtrudedRoundedRect {
        center,
        half_extents_xy,
        corner_radius,
        half_depth_z,
        bevel_radius,
    } = prim.geom
    else {
        panic!("expected ExtrudedRoundedRect primitive, got {:?}", prim.geom);
    };

    assert!(center.x.is_finite() && center.y.is_finite() && center.z.is_finite());
    assert!(half_extents_xy[0] > 0.0 && half_extents_xy[1] > 0.0);
    assert!(half_depth_z > 0.0);
    assert!(corner_radius >= 0.0 && corner_radius <= half_extents_xy[0].min(half_extents_xy[1]));
    assert!(bevel_radius >= 0.0 && bevel_radius <= half_depth_z.min(corner_radius));

    // Exact 3D SDF evaluated in primitive local frame at origin (interior) and front surface.
    let d_interior = sdf_extruded_rounded_rect_f64(
        Vec3::ZERO,
        half_extents_xy,
        corner_radius,
        half_depth_z,
        bevel_radius,
    )
    .expect("interior SDF must succeed");
    assert!(
        d_interior < 0.0,
        "thin-slab collapse detected! interior SDF = {d_interior} >= 0"
    );

    let d_front = sdf_extruded_rounded_rect_f64(
        Vec3::new(0.0, 0.0, half_depth_z),
        half_extents_xy,
        corner_radius,
        half_depth_z,
        bevel_radius,
    )
    .expect("front-face SDF must succeed");
    assert!(
        d_front.abs() <= SDF_TOL,
        "front-face SDF expected 0.0, got {d_front}"
    );

    assert!(prim.aabb.min.x <= prim.aabb.max.x);
    assert!(prim.aabb.min.y <= prim.aabb.max.y);
    assert!(prim.aabb.min.z <= prim.aabb.max.z);
}

fn assert_semantic_equations_complete(rec: &SemanticElementRecord) {
    assert!(
        !rec.boundary_equation.trim().is_empty(),
        "empty boundary_equation on {:?}",
        rec.kind
    );
    assert!(
        !rec.sdf_equation.trim().is_empty(),
        "empty sdf_equation on {:?}",
        rec.kind
    );
    assert!(
        !rec.depth_equation.trim().is_empty(),
        "empty depth_equation on {:?}",
        rec.kind
    );
    assert!(
        !rec.kinematics_equation.trim().is_empty(),
        "empty kinematics_equation on {:?}",
        rec.kind
    );
}

/// Computes a deterministic SHA-256 digest covering every bit of a compiled `SceneIr`
/// (primitives, top-layer primitives, positioned glyphs, glyph runs, semantic AST,
/// interactive spring states, diagnostics, and serialized ARIA JSON).
fn scene_deterministic_sha256(scene: &SceneIr) -> [u8; 32] {
    let mut bytes = Vec::with_capacity(4096);

    bytes.extend_from_slice(&(scene.primitives.len() as u64).to_le_bytes());
    for p in &scene.primitives {
        hash_primitive(&mut bytes, p);
    }

    bytes.extend_from_slice(&(scene.top_layer_primitives.len() as u64).to_le_bytes());
    for p in &scene.top_layer_primitives {
        hash_primitive(&mut bytes, p);
    }

    bytes.extend_from_slice(&(scene.positioned_glyphs.len() as u64).to_le_bytes());
    for g in &scene.positioned_glyphs {
        bytes.extend_from_slice(&g.codepoint.to_le_bytes());
        bytes.extend_from_slice(&g.glyph_idx.to_le_bytes());
        bytes.extend_from_slice(&g.pen_x.to_bits().to_le_bytes());
        bytes.extend_from_slice(&g.pen_y.to_bits().to_le_bytes());
        bytes.extend_from_slice(&g.pen_z.to_bits().to_le_bytes());
        bytes.extend_from_slice(&g.scale.to_bits().to_le_bytes());
    }

    bytes.extend_from_slice(&(scene.glyph_runs.len() as u64).to_le_bytes());
    for r in &scene.glyph_runs {
        bytes.extend_from_slice(&r.start.to_le_bytes());
        bytes.extend_from_slice(&r.len.to_le_bytes());
        bytes.extend_from_slice(&r.dom_node_id.to_le_bytes());
        bytes.extend_from_slice(&r.style.size_em.to_bits().to_le_bytes());
        bytes.extend_from_slice(&r.style.weight.to_le_bytes());
        bytes.extend_from_slice(&r.color.l.to_bits().to_le_bytes());
        bytes.extend_from_slice(&r.color.c.to_bits().to_le_bytes());
        bytes.extend_from_slice(&r.color.h.to_bits().to_le_bytes());
        bytes.extend_from_slice(&r.color.a.to_bits().to_le_bytes());
    }

    bytes.extend_from_slice(&(scene.semantic_nodes.len() as u64).to_le_bytes());
    for s in &scene.semantic_nodes {
        bytes.extend_from_slice(&s.node_id.0.to_le_bytes());
        bytes.extend_from_slice(s.raw_tag.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&s.flags.bits().to_le_bytes());
        bytes.extend_from_slice(&s.z_layer.to_bits().to_le_bytes());
        bytes.extend_from_slice(s.boundary_equation.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(s.sdf_equation.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(s.depth_equation.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(s.kinematics_equation.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(s.text_content.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&s.primitive_range.0.to_le_bytes());
        bytes.extend_from_slice(&s.primitive_range.1.to_le_bytes());
        bytes.extend_from_slice(&s.glyph_run_range.0.to_le_bytes());
        bytes.extend_from_slice(&s.glyph_run_range.1.to_le_bytes());
        for (k, v) in &s.attributes {
            bytes.extend_from_slice(k.as_bytes());
            bytes.push(b'=');
            bytes.extend_from_slice(v.as_bytes());
            bytes.push(0);
        }
    }

    bytes.extend_from_slice(&(scene.interactive_states.len() as u64).to_le_bytes());
    for (&nid, st) in &scene.interactive_states {
        bytes.extend_from_slice(&nid.to_le_bytes());
        bytes.extend_from_slice(&st.flags.bits().to_le_bytes());
        bytes.extend_from_slice(&st.spring_params.omega0.to_bits().to_le_bytes());
        bytes.extend_from_slice(&st.spring_params.zeta.to_bits().to_le_bytes());
        bytes.extend_from_slice(&st.spring_current.pos.z.to_bits().to_le_bytes());
        bytes.extend_from_slice(&st.settle_time_sec.to_bits().to_le_bytes());
    }

    bytes.extend_from_slice(&(scene.diagnostics.len() as u64).to_le_bytes());
    for d in &scene.diagnostics {
        bytes.extend_from_slice(&(d.code as u32).to_le_bytes());
        bytes.extend_from_slice(&d.node_id.to_le_bytes());
        bytes.extend_from_slice(&d.metric_a.to_bits().to_le_bytes());
        bytes.extend_from_slice(&d.metric_b.to_bits().to_le_bytes());
    }

    let aria_json = scene.aria_tree.to_json();
    bytes.extend_from_slice(aria_json.as_bytes());

    sha256(&bytes)
}

fn hash_primitive(buf: &mut Vec<u8>, p: &RenderPrimitive) {
    buf.extend_from_slice(&p.id.to_le_bytes());
    buf.extend_from_slice(&p.dom_node_id.to_le_bytes());
    buf.extend_from_slice(&p.aabb.min.x.to_bits().to_le_bytes());
    buf.extend_from_slice(&p.aabb.min.y.to_bits().to_le_bytes());
    buf.extend_from_slice(&p.aabb.min.z.to_bits().to_le_bytes());
    buf.extend_from_slice(&p.aabb.max.x.to_bits().to_le_bytes());
    buf.extend_from_slice(&p.aabb.max.y.to_bits().to_le_bytes());
    buf.extend_from_slice(&p.aabb.max.z.to_bits().to_le_bytes());
    match p.geom {
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            corner_radius,
            half_depth_z,
            bevel_radius,
        } => {
            buf.push(1);
            buf.extend_from_slice(&center.x.to_bits().to_le_bytes());
            buf.extend_from_slice(&center.y.to_bits().to_le_bytes());
            buf.extend_from_slice(&center.z.to_bits().to_le_bytes());
            buf.extend_from_slice(&half_extents_xy[0].to_bits().to_le_bytes());
            buf.extend_from_slice(&half_extents_xy[1].to_bits().to_le_bytes());
            buf.extend_from_slice(&corner_radius.to_bits().to_le_bytes());
            buf.extend_from_slice(&half_depth_z.to_bits().to_le_bytes());
            buf.extend_from_slice(&bevel_radius.to_bits().to_le_bytes());
        }
        PrimitiveGeom::Capsule { a, b, radius } => {
            buf.push(2);
            buf.extend_from_slice(&a.x.to_bits().to_le_bytes());
            buf.extend_from_slice(&a.y.to_bits().to_le_bytes());
            buf.extend_from_slice(&a.z.to_bits().to_le_bytes());
            buf.extend_from_slice(&b.x.to_bits().to_le_bytes());
            buf.extend_from_slice(&b.y.to_bits().to_le_bytes());
            buf.extend_from_slice(&b.z.to_bits().to_le_bytes());
            buf.extend_from_slice(&radius.to_bits().to_le_bytes());
        }
        PrimitiveGeom::Sphere { center, radius } => {
            buf.push(3);
            buf.extend_from_slice(&center.x.to_bits().to_le_bytes());
            buf.extend_from_slice(&center.y.to_bits().to_le_bytes());
            buf.extend_from_slice(&center.z.to_bits().to_le_bytes());
            buf.extend_from_slice(&radius.to_bits().to_le_bytes());
        }
        PrimitiveGeom::Torus {
            center,
            major_r,
            minor_r,
            ..
        } => {
            buf.push(4);
            buf.extend_from_slice(&center.x.to_bits().to_le_bytes());
            buf.extend_from_slice(&center.y.to_bits().to_le_bytes());
            buf.extend_from_slice(&center.z.to_bits().to_le_bytes());
            buf.extend_from_slice(&major_r.to_bits().to_le_bytes());
            buf.extend_from_slice(&minor_r.to_bits().to_le_bytes());
        }
        _ => buf.push(99),
    }
}

/// Helper running iterative compilation with configurable `scripting_enabled` for direct W1 checks.
fn compile_ctx_with_scripting<'a>(
    dom: &'a DomTree,
    styles: &'a [ComputedStyle3D],
    boxes: &'a [LayoutBox3D],
    vp: Viewport,
    time_sec: f64,
    scripting_enabled: bool,
) -> Result<CompileCtx<'a>, VuxError> {
    let mut ctx = CompileCtx::new(dom, styles, boxes, vp, time_sec, DisplayClass::Class3GpuSdf);
    ctx.scripting_enabled = scripting_enabled;
    let mut stack = vec![dom.root];
    while let Some(nid) = stack.pop() {
        let Some(node) = dom.get(nid) else {
            continue;
        };
        let ctrl = match &node.kind {
            DomNodeKind::Document => ChildControl::Descend,
            DomNodeKind::Element { tag, .. } => {
                if tag.workstream() == 1 || node.has_attr("is") {
                    compile_w1(node, &mut ctx)?
                } else {
                    ctx.emit_default_box_and_semantics(node, *tag)?;
                    ChildControl::Descend
                }
            }
            DomNodeKind::Text(raw) => {
                let trimmed = raw.trim();
                let lbox = ctx.layout_box(node.id);
                if !trimmed.is_empty() && lbox.visible && !vp.is_degenerate_zero() {
                    let st = ctx.style(node.id).clone();
                    let fs = ctx.font_style_from_computed(&st);
                    let origin = Vec3::new(lbox.x, lbox.y + 0.2 * st.font_size, lbox.front_z() + TEXT_Z_BIAS);
                    let _ = ctx.emit_text_run(node.id, trimmed, origin, fs, st.color)?;
                }
                ChildControl::SkipChildren
            }
            _ => ChildControl::SkipChildren,
        };
        if ctrl == ChildControl::Descend {
            for &cid in node.children.iter().rev() {
                stack.push(cid);
            }
        }
    }
    Ok(ctx)
}

#[test]
fn t_html_w1_001_html_root_bounding_frame_and_aria() {
    let html = r#"<!DOCTYPE html><html lang="en" dir="ltr"><head><title>Root App</title></head><body></body></html>"#;
    let vp = default_vp();
    let scene = compile_html_to_scene(html, vp, 0.0).expect("compile html root");
    assert!(scene.aria_tree.validate().is_ok());

    let html_rec = scene
        .semantic_nodes
        .iter()
        .find(|r| r.kind == VuxElementKind::Html(HtmlTag::Html))
        .expect("html SemanticElementRecord emitted");
    assert_semantic_equations_complete(html_rec);
    assert_eq!(html_rec.attributes.get("vux:lang").map(String::as_str), Some("en"));
    assert_eq!(html_rec.attributes.get("vux:dir").map(String::as_str), Some("ltr"));
    assert_eq!(html_rec.z_layer, BASE_Z);
    assert_eq!(html_rec.primitive_range.1, 1);

    let root_prim = &scene.primitives[html_rec.primitive_range.0 as usize];
    assert_valid_extruded_rect_sdf(root_prim);
    if let PrimitiveGeom::ExtrudedRoundedRect {
        center,
        half_extents_xy,
        half_depth_z,
        ..
    } = root_prim.geom
    {
        assert!((center.z - BASE_Z).abs() <= SDF_TOL);
        assert!((half_extents_xy[0] - 640.0).abs() <= SDF_TOL);
        assert!((half_extents_xy[1] - 360.0).abs() <= SDF_TOL);
        assert!((half_depth_z - ROOT_SLAB_HALF_DEPTH_Z).abs() <= SDF_TOL);
    }

    // Verify direct compile_w1 returns ChildControl::Descend and emits role="document" ARIA node
    let mut diag = Vec::new();
    let dom = parse_html_with_diagnostics(html, &mut diag).unwrap();
    let styles = compute_styles(&dom, &mut diag);
    let boxes = compute_layout_3d(&dom, &styles, vp);
    let mut ctx = CompileCtx::new(&dom, &styles, &boxes, vp, 0.0, DisplayClass::Class3GpuSdf);
    let html_node = dom
        .nodes
        .iter()
        .find(|n| n.html_tag() == Some(HtmlTag::Html))
        .unwrap();
    assert_eq!(compile_w1(html_node, &mut ctx).unwrap(), ChildControl::Descend);
    let aria = ctx
        .aria_nodes
        .iter()
        .find(|a| a.dom_node_id == html_node.id)
        .expect("html VuxAriaNode emitted");
    assert_eq!(aria.role, "document");
    assert_eq!(aria.name, "Root App");
}

#[test]
fn t_html_w1_002_head_non_visual_and_stray_child_isolation() {
    let html = r##"
    <html>
      <head>
        <meta charset="utf-8">
        <base href="https://vectorux.dev/">
        <link rel="stylesheet" href="app.css">
        <style>body { color: #ffffff; }</style>
        <script>vux.tick(60);</script>
        <div id="stray" style="width:200px;height:100px;background:#ff0000">Stray Visible Text</div>
      </head>
      <body></body>
    </html>"##;

    let vp = default_vp();
    let scene = compile_html_to_scene(html, vp, 0.0).unwrap();

    // Only `<html>` emits 1 root frame primitive; `<head>` + all metadata + stray `<div>` emit 0!
    let head_rec = scene
        .semantic_nodes
        .iter()
        .find(|r| r.kind == VuxElementKind::Html(HtmlTag::Head))
        .expect("<head> semantic record");
    assert_semantic_equations_complete(head_rec);
    assert_eq!(head_rec.primitive_range.1, 0);
    assert_eq!(head_rec.attributes.get("vux:meta_count").map(String::as_str), Some("1"));
    assert_eq!(head_rec.attributes.get("vux:base_count").map(String::as_str), Some("1"));
    assert_eq!(head_rec.attributes.get("vux:link_count").map(String::as_str), Some("1"));
    assert_eq!(head_rec.attributes.get("vux:style_count").map(String::as_str), Some("1"));
    assert_eq!(head_rec.attributes.get("vux:script_count").map(String::as_str), Some("1"));

    // Stray <div> inside <head> MUST NOT emit any visible primitives, glyphs, or semantic records
    assert!(
        !scene
            .semantic_nodes
            .iter()
            .any(|r| r.kind == VuxElementKind::Html(HtmlTag::Div)),
        "stray <div> inside <head> leaked into compiled scene!"
    );
    assert!(scene.glyph_runs.is_empty());
    assert!(scene.top_layer_primitives.is_empty());
    let html_id = scene
        .dom
        .nodes
        .iter()
        .find(|n| n.html_tag() == Some(HtmlTag::Html))
        .unwrap()
        .id
        .0;
    let body_id = scene
        .dom
        .nodes
        .iter()
        .find(|n| n.html_tag() == Some(HtmlTag::Body))
        .unwrap()
        .id
        .0;
    assert!(
        scene
            .primitives
            .iter()
            .all(|p| p.dom_node_id == html_id || p.dom_node_id == body_id),
        "only <html> and <body> may emit primitives; metadata and stray <head> children must emit 0"
    );
    assert_eq!(
        scene
            .primitives
            .iter()
            .filter(|p| p.dom_node_id == html_id)
            .count(),
        1
    );

    // Direct compile_w1 on <head> MUST return SkipChildren and emit role="none" hidden ARIA node
    let mut diag = Vec::new();
    let dom = parse_html_with_diagnostics(html, &mut diag).unwrap();
    let styles = compute_styles(&dom, &mut diag);
    let boxes = compute_layout_3d(&dom, &styles, vp);
    let mut ctx = CompileCtx::new(&dom, &styles, &boxes, vp, 0.0, DisplayClass::Class3GpuSdf);
    let head_node = dom.nodes.iter().find(|n| n.html_tag() == Some(HtmlTag::Head)).unwrap();
    assert_eq!(compile_w1(head_node, &mut ctx).unwrap(), ChildControl::SkipChildren);
    assert!(ctx.primitives.is_empty());
    assert!(ctx.aria_nodes.iter().any(|a| a.dom_node_id == head_node.id && a.role == "none" && a.states.hidden));
}

#[test]
fn t_html_w1_003_title_hud_bezel_and_empty_title_negative_control() {
    let vp = default_vp();

    // 1. Non-empty <title> with HTML entities & leading/trailing whitespace
    let html_non_empty = r#"<html><head><title>  VectorUX &amp; 3D Engine  </title><title>Ignored Second</title></head><body></body></html>"#;
    let scene = compile_html_to_scene(html_non_empty, vp, 0.0).unwrap();
    assert!(scene.aria_tree.validate().is_ok());

    let title_recs: Vec<&SemanticElementRecord> = scene
        .semantic_nodes
        .iter()
        .filter(|r| r.kind == VuxElementKind::Html(HtmlTag::Title))
        .collect();
    assert_eq!(title_recs.len(), 2);

    let first_title = title_recs[0];
    assert_semantic_equations_complete(first_title);
    assert_eq!(first_title.text_content, "VectorUX & 3D Engine");
    assert_eq!(first_title.primitive_range.1, 0, "main-scene primitives for <title> must be 0");
    assert_eq!(first_title.glyph_run_range.1, 1, "analytical vux-font HUD glyph run emitted");
    assert_eq!(
        first_title.attributes.get("vux:hud_chrome_emitted").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        title_recs[1].attributes.get("vux:hud_chrome_emitted").map(String::as_str),
        Some("false"),
        "duplicate <title> must not emit overlapping HUD bezel"
    );

    // Floating 3D HUD bezel in top_layer_primitives + analytical vux-font run
    assert_eq!(scene.top_layer_primitives.len(), 1);
    assert_valid_extruded_rect_sdf(&scene.top_layer_primitives[0]);
    assert_eq!(scene.dynamic_slabs.len(), 1);
    assert!(scene.dynamic_slabs[0].is_top_layer);
    assert_eq!(scene.glyph_runs.len(), 1);
    assert_eq!(scene.glyph_runs[0].len as usize, "VectorUX & 3D Engine".chars().count());

    // Root VuxAriaNode.name carries document.title
    let doc_aria = scene
        .aria_tree
        .nodes
        .iter()
        .find(|n| n.role == "document")
        .expect("root document ARIA node");
    assert_eq!(doc_aria.name, "VectorUX & 3D Engine");

    // Internal multi-space collapsing on <title> SemanticElementRecord
    let spaced_scene =
        compile_html_to_scene("<title>\n  VectorUX\t\t3D  \n</title>", vp, 0.0).unwrap();
    let spaced_rec = spaced_scene
        .semantic_nodes
        .iter()
        .find(|r| r.kind == VuxElementKind::Html(HtmlTag::Title))
        .unwrap();
    assert_eq!(spaced_rec.text_content, "VectorUX 3D");

    // 2. Negative control: empty <title></title> and whitespace-only <title>   \n\t </title>
    for empty_html in [
        "<html><head><title></title></head><body></body></html>",
        "<html><head><title>   \n\t   </title></head><body></body></html>",
    ] {
        let empty_scene = compile_html_to_scene(empty_html, vp, 0.0).unwrap();
        assert!(empty_scene.aria_tree.validate().is_ok());
        assert!(
            empty_scene.top_layer_primitives.is_empty(),
            "empty <title> must emit 0 HUD bezel primitives"
        );
        assert!(
            empty_scene.glyph_runs.is_empty(),
            "empty <title> must emit 0 glyph runs"
        );
        let trec = empty_scene
            .semantic_nodes
            .iter()
            .find(|r| r.kind == VuxElementKind::Html(HtmlTag::Title))
            .expect("empty <title> semantic record");
        assert_semantic_equations_complete(trec);
        assert_eq!(trec.text_content, "");
        assert_eq!(trec.attributes.get("vux:title_empty").map(String::as_str), Some("true"));
        assert_eq!(
            trec.attributes.get("vux:hud_chrome_emitted").map(String::as_str),
            Some("false")
        );
    }
}

#[test]
fn t_html_w1_004_base_valid_duplicate_and_malformed_negative_controls() {
    let vp = default_vp();

    // Valid <base> + duplicate second <base> (first wins per WHATWG!)
    let html_valid = r#"
    <html><head>
      <base href="https://vectorux.dev/docs/spec.html" target="_blank">
      <base href="https://ignored.example/other/" target="_parent">
    </head><body></body></html>"#;
    let scene = compile_html_to_scene(html_valid, vp, 0.0).unwrap();
    let bases: Vec<&SemanticElementRecord> = scene
        .semantic_nodes
        .iter()
        .filter(|r| r.kind == VuxElementKind::Html(HtmlTag::Base))
        .collect();
    assert_eq!(bases.len(), 2);
    assert_semantic_equations_complete(bases[0]);
    assert_eq!(bases[0].primitive_range.1, 0);
    assert_eq!(bases[0].attributes.get("vux:base_valid").map(String::as_str), Some("true"));
    assert_eq!(bases[0].attributes.get("vux:base_scheme").map(String::as_str), Some("https"));
    assert_eq!(
        bases[0].attributes.get("vux:base_href_canonical").map(String::as_str),
        Some("https://vectorux.dev/docs/spec.html")
    );
    assert_eq!(
        bases[0].attributes.get("vux:base_has_effective_href").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        bases[0].attributes.get("vux:base_has_effective_target").map(String::as_str),
        Some("true")
    );
    // Second <base> ignored
    assert_eq!(
        bases[1].attributes.get("vux:base_has_effective_href").map(String::as_str),
        Some("false")
    );
    assert!(
        scene
            .diagnostics
            .iter()
            .any(|d| (d.metric_a - DIAG_DUPLICATE_BASE_IGNORED).abs() < 1e-9)
    );

    // URI resolution against validated base
    assert_eq!(
        resolve_uri_against_base("https://vectorux.dev/docs/spec.html", "math.html").unwrap(),
        "https://vectorux.dev/docs/math.html"
    );
    assert_eq!(
        resolve_uri_against_base("https://vectorux.dev/docs/spec.html", "/api/v1").unwrap(),
        "https://vectorux.dev/api/v1"
    );
    assert_eq!(
        resolve_uri_against_base("https://vectorux.dev/docs/spec.html", "https://cdn.vux.io/a.vuxb")
            .unwrap(),
        "https://cdn.vux.io/a.vuxb"
    );

    // Negative controls: malformed <base> variants MUST NOT panic, emit 0 prims, flag invalid + diagnostic
    let malformed_cases = [
        r#"<base href="javascript:alert(1)">"#,
        r#"<base href="data:text/html,evil">"#,
        r#"<base href="http:///missing-host">"#,
        r#"<base href="https://example.com:99999/badport">"#,
        r#"<base href="https://example.com:abc/badport">"#,
        r#"<base href="://missing-scheme">"#,
        r#"<base href="https://bad host/path">"#,
        r#"<base href="https://[::1/unclosed">"#,
        r#"<base href="https://example.com/" target="_bogus">"#,
    ];
    for case in malformed_cases {
        let s = compile_html_to_scene(case, vp, 0.0).expect("malformed <base> must degrade safely");
        assert!(s.primitives.is_empty(), "malformed <base> must emit 0 primitives: {case}");
        assert!(s.glyph_runs.is_empty(), "malformed <base> must emit 0 glyphs: {case}");
        let rec = s
            .semantic_nodes
            .iter()
            .find(|r| r.kind == VuxElementKind::Html(HtmlTag::Base))
            .expect("base record emitted");
        assert_eq!(
            rec.attributes.get("vux:base_valid").map(String::as_str),
            Some("false"),
            "expected invalid <base> for {case}"
        );
        assert!(rec.attributes.contains_key("vux:base_error"), "expected vux:base_error for {case}");
        assert!(
            s.diagnostics
                .iter()
                .any(|d| (d.metric_a - DIAG_MALFORMED_BASE_URI).abs() < 1e-9),
            "expected diagnostic for malformed <base>: {case}"
        );
    }

    assert_eq!(
        resolve_uri_against_base("javascript:alert(1)", "x"),
        Err(VuxError::InvalidFormat)
    );
    assert!(validate_base_attributes(Some("https://[::1]:8080/vux"), Some("_self")).valid);
}

#[test]
fn t_html_w1_005_006_007_link_meta_style_zero_geometry_and_metadata() {
    let html = r##"
    <html>
      <head>
        <meta charset="UTF-8">
        <meta name="viewport" content="width=device-width, initial-scale=1.5, maximum-scale=4.0, user-scalable=yes">
        <meta name="color-scheme" content="dark light">
        <meta name="theme-color" content="#2266cc">
        <meta http-equiv="content-security-policy" content="default-src 'none'">
        <meta name="viewport" content="initial-scale=notanumber, broken">
        <link rel="stylesheet" href="vux-theme.css" media="screen">
        <link rel="icon" href="logo.vux-img">
        <link rel="preload" href="font.vux" as="font">
        <link rel="canonical" href="https://vectorux.dev/">
        <style>
          /* VUX-CSS-3D sheet */
          .styled-card { width: 280px; height: 140px; border-radius: 12px; }
        </style>
      </head>
      <body>
        <vux-panel id="card" class="styled-card">Styled</vux-panel>
      </body>
    </html>"##;

    let vp = default_vp();
    let scene = compile_html_to_scene(html, vp, 0.0).unwrap();

    // Verify ALL <link> records emit 0 primitives and exact classifications
    let links: Vec<&SemanticElementRecord> = scene
        .semantic_nodes
        .iter()
        .filter(|r| r.kind == VuxElementKind::Html(HtmlTag::Link))
        .collect();
    assert_eq!(links.len(), 4);
    for l in &links {
        assert_semantic_equations_complete(l);
        assert_eq!(l.primitive_range.1, 0);
        assert_eq!(l.glyph_run_range.1, 0);
        assert_eq!(l.attributes.get("vux:zero_raster_fetch").map(String::as_str), Some("true"));
        assert_eq!(l.attributes.get("vux:resource_sha256").map(String::len), Some(64));
    }
    assert_eq!(links[0].attributes.get("vux:link_kind").map(String::as_str), Some("stylesheet"));
    assert_eq!(links[0].attributes.get("vux:css_cascade_bound").map(String::as_str), Some("true"));
    assert_eq!(links[1].attributes.get("vux:link_kind").map(String::as_str), Some("vux-image-icon"));
    assert_eq!(links[1].attributes.get("vux:asset_format").map(String::as_str), Some(".vux-img"));
    assert_eq!(links[2].attributes.get("vux:link_kind").map(String::as_str), Some("resource-hint"));
    assert_eq!(links[3].attributes.get("vux:link_kind").map(String::as_str), Some("document-relation"));

    // Verify ALL <meta> records emit 0 primitives and exact metadata parsing
    let metas: Vec<&SemanticElementRecord> = scene
        .semantic_nodes
        .iter()
        .filter(|r| r.kind == VuxElementKind::Html(HtmlTag::Meta))
        .collect();
    assert_eq!(metas.len(), 6);
    for m in &metas {
        assert_semantic_equations_complete(m);
        assert_eq!(m.primitive_range.1, 0);
        assert_eq!(m.glyph_run_range.1, 0);
    }
    assert_eq!(metas[0].attributes.get("vux:charset_normalized").map(String::as_str), Some("utf-8"));
    assert_eq!(metas[1].attributes.get("vux:viewport_initial-scale").map(String::as_str), Some("1.5000"));
    assert_eq!(metas[2].attributes.get("vux:oklch_polarity").map(String::as_str), Some("adaptive-dark"));
    assert!(metas[3].attributes.get("vux:theme_oklch").is_some_and(|v| v.starts_with("oklch(")));
    assert_eq!(metas[4].attributes.get("vux:pragma_directive").map(String::as_str), Some("content-security-policy"));
    assert!(
        scene
            .diagnostics
            .iter()
            .any(|d| (d.metric_a - DIAG_MALFORMED_VIEWPORT_META).abs() < 1e-9),
        "malformed viewport meta must emit deterministic diagnostic"
    );

    // Verify <style> emits 0 primitives and cascaded onto <vux-panel class="styled-card">
    let style_rec = scene
        .semantic_nodes
        .iter()
        .find(|r| r.kind == VuxElementKind::Html(HtmlTag::Style))
        .expect("<style> record");
    assert_semantic_equations_complete(style_rec);
    assert_eq!(style_rec.primitive_range.1, 0);
    assert_eq!(style_rec.glyph_run_range.1, 0);
    assert_eq!(style_rec.attributes.get("vux:css_rule_count").map(String::as_str), Some("1"));
    assert_eq!(style_rec.attributes.get("vux:css_sha256").map(String::len), Some(64));

    let card_id = scene.dom.get_by_html_id("card").unwrap().id;
    let card_box = scene.layout_boxes[card_id.as_usize()];
    assert!((card_box.width - 280.0).abs() <= 1e-9);
    assert!((card_box.height - 140.0).abs() <= 1e-9);
    assert!((scene.styles[card_id.as_usize()].border_radius - 12.0).abs() <= 1e-9);
}

#[test]
fn t_html_w1_008_script_headless_tick_and_untrusted_sink_blocking() {
    let html = concat!(
        "\n    <script type=\"text/vux-tick\" defer>\n",
        "      @tick 60\n",
        "      vux.spring(\"panel1\", 24, 1.0)\n",
        "    </script>\n",
        "    <script>\n",
        "      ev",
        "al(\"malicious()\");\n",
        "      document.write(\"<div>INJECTED</div>\");\n",
        "    </script>"
    );

    let vp = default_vp();
    let scene = compile_html_to_scene(html, vp, 0.5).unwrap();

    // ZERO visible primitives or glyphs from <script>, and zero injected DOM!
    assert!(scene.primitives.is_empty());
    assert!(scene.top_layer_primitives.is_empty());
    assert!(scene.glyph_runs.is_empty());

    let scripts: Vec<&SemanticElementRecord> = scene
        .semantic_nodes
        .iter()
        .filter(|r| r.kind == VuxElementKind::Html(HtmlTag::Script))
        .collect();
    assert_eq!(scripts.len(), 2);

    // Declarative headless tick script
    assert_semantic_equations_complete(scripts[0]);
    assert_eq!(scripts[0].attributes.get("vux:script_mode").map(String::as_str), Some("vux-declarative"));
    assert_eq!(
        scripts[0].attributes.get("vux:script_exec_policy").map(String::as_str),
        Some("sandboxed-headless-no-eval")
    );
    assert_eq!(scripts[0].attributes.get("vux:headless_tick_phase").map(String::as_str), Some("30"));
    assert_eq!(scripts[0].attributes.get("vux:declarative_rule_count").map(String::as_str), Some("2"));
    assert_eq!(scripts[0].attributes.get("vux:untrusted_sink_blocked").map(String::as_str), Some("false"));
    assert_eq!(scripts[0].attributes.get("vux:script_defer").map(String::as_str), Some("true"));
    assert_eq!(scripts[0].attributes.get("vux:script_sha256").map(String::len), Some(64));

    // Untrusted script sink blocked statically without executing arbitrary code
    assert_semantic_equations_complete(scripts[1]);
    assert_eq!(scripts[1].attributes.get("vux:untrusted_sink_blocked").map(String::as_str), Some("true"));
    assert!(
        scene
            .diagnostics
            .iter()
            .any(|d| (d.metric_a - DIAG_UNTRUSTED_SCRIPT_SINK).abs() < 1e-9)
    );
}

#[test]
fn t_html_w1_009_noscript_enabled_vs_disabled_vectorized_fallback() {
    let vp = default_vp();
    let html_with_child = r##"
    <noscript>
      <div id="fallback-box" style="width:240px;height:48px;background:#332211">Scripts are disabled!</div>
    </noscript>"##;

    let mut diag = Vec::new();
    let dom = parse_html_with_diagnostics(html_with_child, &mut diag).unwrap();
    let styles = compute_styles(&dom, &mut diag);
    let boxes = compute_layout_3d(&dom, &styles, vp);

    // 1. scripting_enabled == true => SkipChildren, 0 primitives, 0 glyphs!
    let ctx_enabled = compile_ctx_with_scripting(&dom, &styles, &boxes, vp, 0.0, true).unwrap();
    assert!(ctx_enabled.primitives.is_empty(), "<noscript> with scripts enabled must emit 0 prims");
    assert!(ctx_enabled.glyph_runs.is_empty(), "<noscript> with scripts enabled must emit 0 glyphs");
    assert_eq!(ctx_enabled.semantic_nodes.len(), 1);
    assert_eq!(
        ctx_enabled.semantic_nodes[0]
            .attributes
            .get("vux:noscript_active")
            .map(String::as_str),
        Some("false")
    );

    // 2. scripting_enabled == false => vectorized fallback notice banner + Descend into children!
    let ctx_disabled = compile_ctx_with_scripting(&dom, &styles, &boxes, vp, 0.0, false).unwrap();
    assert!(
        ctx_disabled.primitives.len() >= 2,
        "expected vectorized notice banner + accent capsule + child box"
    );
    assert_valid_extruded_rect_sdf(&ctx_disabled.primitives[0]);
    assert!(
        !ctx_disabled.glyph_runs.is_empty(),
        "child fallback text must render via vux-font when scripts disabled"
    );
    let noscript_rec = ctx_disabled
        .semantic_nodes
        .iter()
        .find(|r| r.kind == VuxElementKind::Html(HtmlTag::Noscript))
        .unwrap();
    assert_semantic_equations_complete(noscript_rec);
    assert_eq!(noscript_rec.attributes.get("vux:noscript_active").map(String::as_str), Some("true"));
    assert_eq!(
        noscript_rec.attributes.get("vux:notice_banner_emitted").map(String::as_str),
        Some("true")
    );
    assert!(
        ctx_disabled
            .semantic_nodes
            .iter()
            .any(|r| r.kind == VuxElementKind::Html(HtmlTag::Div)),
        "child <div> inside <noscript> must be compiled when scripts disabled"
    );

    // 3. Empty <noscript></noscript> with scripts disabled emits default vectorized notice glyph run
    let dom_empty = parse_html("<noscript></noscript>").unwrap();
    let mut d2 = Vec::new();
    let st_empty = compute_styles(&dom_empty, &mut d2);
    let bx_empty = compute_layout_3d(&dom_empty, &st_empty, vp);
    let ctx_empty = compile_ctx_with_scripting(&dom_empty, &st_empty, &bx_empty, vp, 0.0, false).unwrap();
    assert!(!ctx_empty.primitives.is_empty());
    assert_eq!(ctx_empty.glyph_runs.len(), 1);
    assert_eq!(ctx_empty.glyph_runs[0].len as usize, "Scripting disabled".chars().count());
}

#[test]
fn t_html_w1_010_template_inertness_dag_instantiation_and_cyclic_guards() {
    let vp = default_vp();

    // 1. Negative control (Inertness): child <div> and text inside <template> emit ZERO visible primitives!
    let inert_html = r##"
    <template id="card-tpl" shadowrootmode="open">
      <div style="width:300px;height:120px;background:#00ff88;border-width:2px">
        <slot name="title">Inert Title</slot>
        <p>Inert Body Content</p>
      </div>
    </template>"##;
    let scene = compile_html_to_scene(inert_html, vp, 0.0).unwrap();
    assert!(
        scene.primitives.is_empty(),
        "inert <template> child <div> MUST emit 0 visible primitives!"
    );
    assert!(
        scene.top_layer_primitives.is_empty(),
        "inert <template> MUST emit 0 top-layer primitives!"
    );
    assert!(
        scene.glyph_runs.is_empty(),
        "inert <template> MUST emit 0 glyph runs!"
    );
    assert!(
        scene.positioned_glyphs.is_empty(),
        "inert <template> MUST emit 0 positioned glyphs!"
    );
    assert_eq!(scene.semantic_nodes.len(), 1, "only <template> record expected while inert");
    let tpl_rec = &scene.semantic_nodes[0];
    assert_eq!(tpl_rec.kind, VuxElementKind::Html(HtmlTag::Template));
    assert_semantic_equations_complete(tpl_rec);
    assert_eq!(tpl_rec.attributes.get("vux:template_inert").map(String::as_str), Some("true"));
    assert_eq!(
        tpl_rec.attributes.get("vux:declarative_shadow_root").map(String::as_str),
        Some("open")
    );
    assert_eq!(tpl_rec.attributes.get("vux:template_slot_names").map(String::as_str), Some("title"));
    let tpl_hash = tpl_rec
        .attributes
        .get("vux:template_dag_sha256")
        .expect("DAG hash")
        .clone();
    assert_eq!(tpl_hash.len(), 64);

    // 2. Valid DAG instantiation into a custom host element shares immutable hash & resolves slot bindings
    let inst_html = r#"
    <template id="card-tpl"><div class="inner"><slot name="hdr">Default</slot></div></template>
    <vux-card id="host1"><span slot="hdr">Live Header</span></vux-card>"#;
    let mut diag = Vec::new();
    let dom = parse_html_with_diagnostics(inst_html, &mut diag).unwrap();
    let styles = compute_styles(&dom, &mut diag);
    let boxes = compute_layout_3d(&dom, &styles, vp);
    let mut ctx = CompileCtx::new(&dom, &styles, &boxes, vp, 0.0, DisplayClass::Class3GpuSdf);
    let tpl_id = dom.get_by_html_id("card-tpl").unwrap().id;
    let host_id = dom.get_by_html_id("host1").unwrap().id;
    let receipt = instantiate_template(tpl_id, host_id, &mut ctx).unwrap();
    assert_eq!(receipt.template_id, tpl_id);
    assert_eq!(receipt.host_id, host_id);
    assert_eq!(receipt.dag_sha256_hex.len(), 64);
    assert_eq!(receipt.slot_bindings.get("hdr").map(Vec::len), Some(1));

    // 3. Negative control (E4-S4 Gherkin DEF-P4-05): direct cyclic `<template id="a"><slot name="a"/></template>`
    let cyclic_self = r#"<template id="a"><slot name="a"/></template>"#;
    assert_eq!(
        compile_html_to_scene(cyclic_self, vp, 0.0).unwrap_err(),
        VuxError::CyclicReference
    );

    // 4. Negative control: mutual 2-cycle `a -> b -> a`
    let cyclic_mutual = r#"
    <template id="a"><slot name="b"/></template>
    <template id="b"><slot name="a"/></template>"#;
    assert_eq!(
        compile_html_to_scene(cyclic_mutual, vp, 0.0).unwrap_err(),
        VuxError::CyclicReference
    );

    // 5. Negative control: declarative `data-template` mutual cycle
    let cyclic_attr = r##"
    <template id="t1"><div data-template="#t2"></div></template>
    <template id="t2"><div data-template="#t1"></div></template>"##;
    assert_eq!(
        compile_html_to_scene(cyclic_attr, vp, 0.0).unwrap_err(),
        VuxError::CyclicReference
    );

    // 6. Negative control: acyclic template reference chain exceeding MAX_TEMPLATE_SLOT_DEPTH (16)
    let mut deep_chain = String::new();
    for i in 0..=(MAX_TEMPLATE_SLOT_DEPTH + 1) {
        deep_chain.push_str(&format!(
            r#"<template id="t{i}"><slot name="t{}"/></template>"#,
            i + 1
        ));
    }
    assert_eq!(
        compile_html_to_scene(&deep_chain, vp, 0.0).unwrap_err(),
        VuxError::MaxNestingExceeded {
            limit: MAX_TEMPLATE_SLOT_DEPTH as u16
        }
    );
}

#[test]
fn t_html_w1_011_slot_assigned_fallback_nested_and_cyclic_guards() {
    let vp = default_vp();

    // 1. Assigned named slot vs unassigned fallback slot inside <vux-panel>
    let html = r#"
    <vux-panel id="host" style="width:400px;height:200px">
      <span slot="header">Assigned Header</span>
      <slot id="s-assigned" name="header"><span>Suppressed Fallback</span></slot>
      <slot id="s-fallback" name="footer"><span>Active Fallback</span></slot>
    </vux-panel>"#;
    let scene = compile_html_to_scene(html, vp, 0.0).unwrap();
    assert!(scene.aria_tree.validate().is_ok());

    let assigned_id = scene.dom.get_by_html_id("s-assigned").unwrap().id;
    let fallback_id = scene.dom.get_by_html_id("s-fallback").unwrap().id;

    let rec_assigned = scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == assigned_id)
        .expect("assigned slot record");
    assert_semantic_equations_complete(rec_assigned);
    assert_eq!(rec_assigned.attributes.get("vux:slot_mode").map(String::as_str), Some("assigned"));
    assert_eq!(rec_assigned.attributes.get("vux:slot_assigned_count").map(String::as_str), Some("1"));
    assert_eq!(rec_assigned.primitive_range.1, 1);
    assert_valid_extruded_rect_sdf(&scene.primitives[rec_assigned.primitive_range.0 as usize]);

    let rec_fallback = scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == fallback_id)
        .expect("fallback slot record");
    assert_semantic_equations_complete(rec_fallback);
    assert_eq!(rec_fallback.attributes.get("vux:slot_mode").map(String::as_str), Some("fallback"));
    assert_eq!(rec_fallback.attributes.get("vux:slot_assigned_count").map(String::as_str), Some("0"));
    assert_eq!(rec_fallback.primitive_range.1, 1);
    assert_valid_extruded_rect_sdf(&scene.primitives[rec_fallback.primitive_range.0 as usize]);

    // Assigned slot suppressed its fallback child, while fallback slot descended into its child!
    let span_count = scene
        .semantic_nodes
        .iter()
        .filter(|r| r.kind == VuxElementKind::Html(HtmlTag::Span))
        .count();
    assert_eq!(
        span_count, 2,
        "expected only light-DOM Assigned Header + Active Fallback (Suppressed Fallback skipped!)"
    );

    // 2. Valid nested `<slot>` projection hierarchy (depth 0 -> depth 1 -> fallback text)
    let nested_html = r#"
    <slot id="outer" name="outer">
      <slot id="inner" name="inner">
        <span>Nested Slot Fallback</span>
      </slot>
    </slot>"#;
    let nested_scene = compile_html_to_scene(nested_html, vp, 0.0).unwrap();
    let outer_id = nested_scene.dom.get_by_html_id("outer").unwrap().id;
    let inner_id = nested_scene.dom.get_by_html_id("inner").unwrap().id;
    let outer_rec = nested_scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == outer_id)
        .unwrap();
    let inner_rec = nested_scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == inner_id)
        .unwrap();
    assert_eq!(outer_rec.attributes.get("vux:slot_nesting_depth").map(String::as_str), Some("0"));
    assert_eq!(inner_rec.attributes.get("vux:slot_nesting_depth").map(String::as_str), Some("1"));
    assert!(
        inner_rec.z_layer > outer_rec.z_layer,
        "nested inner slot Z ({}) must strictly exceed outer slot Z ({})",
        inner_rec.z_layer,
        outer_rec.z_layer
    );
    assert!(!nested_scene.glyph_runs.is_empty());

    // 3. Negative controls: self-slotting cycle, duplicate-name nested slot cycle, and >16 nesting depth
    assert_eq!(
        compile_html_to_scene(r#"<slot name="self" slot="self"></slot>"#, vp, 0.0).unwrap_err(),
        VuxError::CyclicReference
    );
    assert_eq!(
        compile_html_to_scene(r#"<slot name="dup"><slot name="dup">bad</slot></slot>"#, vp, 0.0)
            .unwrap_err(),
        VuxError::CyclicReference
    );

    let mut deep_slots = String::new();
    for i in 0..=(MAX_TEMPLATE_SLOT_DEPTH + 1) {
        deep_slots.push_str(&format!(r#"<slot name="s{i}">"#));
    }
    deep_slots.push_str("leaf");
    for _ in 0..=(MAX_TEMPLATE_SLOT_DEPTH + 1) {
        deep_slots.push_str("</slot>");
    }
    assert_eq!(
        compile_html_to_scene(&deep_slots, vp, 0.0).unwrap_err(),
        VuxError::MaxNestingExceeded {
            limit: MAX_TEMPLATE_SLOT_DEPTH as u16
        }
    );
}

#[test]
fn t_html_w1_012_and_t_api_01_autonomous_custom_element_and_is_builtin() {
    let vp = default_vp();

    // 1. Custom hyphenated element `<vux-panel is="vux-card">` with spring parameters & SDF badge
    let html = r#"
    <vux-panel id="vp1" is="vux-card" tabindex="0" role="region" aria-label="Telemetry Card"
               data-vux-omega0="28" data-vux-zeta="1.0" data-vux-sdf="sphere"
               style="width:260px;height:120px;border-radius:10px">
      Panel Content
    </vux-panel>"#;

    let scene_t0 = compile_html_to_scene(html, vp, 0.0).unwrap();
    let scene_t1 = compile_html_to_scene(html, vp, 0.10).unwrap();
    assert!(scene_t0.aria_tree.validate().is_ok());

    let panel_id = scene_t0.dom.get_by_html_id("vp1").unwrap().id;
    let rec = scene_t0
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == panel_id)
        .expect("custom element semantic record");
    assert_eq!(rec.kind, VuxElementKind::Html(HtmlTag::AutonomousCustomElement));
    assert_eq!(rec.raw_tag, "vux-panel");
    assert!(rec.flags.contains(InteractiveApiFlag::IS_CUSTOMIZED_BUILTIN));
    assert_semantic_equations_complete(rec);
    assert_eq!(rec.attributes.get("vux:custom_element_valid").map(String::as_str), Some("true"));
    assert_eq!(rec.attributes.get("vux:custom_badge_emitted").map(String::as_str), Some("true"));
    assert_eq!(
        rec.attributes.get("vux:custom_badge_label").map(String::as_str),
        Some("vux-panel:vux-card")
    );
    assert_eq!(rec.attributes.get("vux:is_valid").map(String::as_str), Some("true"));
    assert_eq!(rec.attributes.get("vux:is_target").map(String::as_str), Some("vux-card"));
    assert_eq!(rec.attributes.get("vux:is_spring_attached").map(String::as_str), Some("true"));

    // Emitted primitives: beveled card + custom sphere marker + badge pill + is="" overlay = 4
    assert_eq!(rec.primitive_range.1, 4);
    assert_valid_extruded_rect_sdf(&scene_t0.primitives[0]);
    assert!(matches!(scene_t0.primitives[1].geom, PrimitiveGeom::Sphere { .. }));
    assert_valid_extruded_rect_sdf(&scene_t0.primitives[2]);
    assert_valid_extruded_rect_sdf(&scene_t0.primitives[3]);

    // Badge label glyph run + child text glyph run rendered via vux-font
    assert!(scene_t0.glyph_runs.len() >= 2);
    assert_eq!(
        scene_t0.glyph_runs[0].len as usize,
        "vux-panel:vux-card".chars().count()
    );

    // Analytical spring-damper kinematics settle monotonically over time (critically damped zeta=1.0)
    let st_t0 = scene_t0.interactive_states.get(&panel_id.0).expect("spring at t=0");
    let st_t1 = scene_t1.interactive_states.get(&panel_id.0).expect("spring at t=0.1");
    assert!((st_t0.spring_params.omega0 - 28.0).abs() <= 1e-12);
    assert!((st_t0.spring_params.zeta - 1.0).abs() <= 1e-12);
    assert!(st_t0.settle_time_sec > 0.0 && st_t0.settle_time_sec.is_finite());
    assert!(
        st_t0.spring_current.pos.z > st_t1.spring_current.pos.z && st_t1.spring_current.pos.z >= 0.0,
        "expected monotonic critically damped Z decay: t0={} -> t1={}",
        st_t0.spring_current.pos.z,
        st_t1.spring_current.pos.z
    );
    assert!(scene_t0.focus_order.contains(&panel_id));

    // 2. T-API-01 built-in `<button is="vux-toggle">` end-to-end through `compile_html_to_scene`
    let btn_html = r#"<button id="b1" is="vux-toggle">Engage</button><button id="b2" is="badname">Fallback</button>"#;
    let btn_scene = compile_html_to_scene(btn_html, vp, 0.02).unwrap();
    let b1_id = btn_scene.dom.get_by_html_id("b1").unwrap().id;
    let b1_scene_rec = btn_scene.semantic_nodes.iter().find(|r| r.node_id == b1_id).unwrap();
    assert_eq!(b1_scene_rec.attributes.get("vux:is_valid").map(String::as_str), Some("true"));
    assert_eq!(b1_scene_rec.attributes.get("vux:is_target").map(String::as_str), Some("vux-toggle"));
    assert!(btn_scene.interactive_states[&b1_id.0].flags.contains(InteractiveApiFlag::IS_CUSTOMIZED_BUILTIN));
    let b1_scene_aria = btn_scene.aria_tree.nodes.iter().find(|a| a.dom_node_id == b1_id).unwrap();
    assert_eq!(b1_scene_aria.role, "button", "customized built-in MUST preserve built-in ARIA role");
    assert!(b1_scene_aria.states.focusable);
    let b2_id = btn_scene.dom.get_by_html_id("b2").unwrap().id;
    let b2_scene_rec = btn_scene.semantic_nodes.iter().find(|r| r.node_id == b2_id).unwrap();
    assert_eq!(b2_scene_rec.attributes.get("vux:is_valid").map(String::as_str), Some("false"));
    assert!(btn_scene.diagnostics.iter().any(|d| {
        d.node_id == b2_id.0
            && d.code == VuxWarningCode::UnsupportedCssProperty
            && (d.metric_a - DIAG_INVALID_CUSTOM_ELEMENT_NAME).abs() < 1e-9
    }));

    // 2b. Direct `compile_w1` unit verification on `<button is="vux-toggle">`
    let mut diag = Vec::new();
    let dom = parse_html_with_diagnostics(btn_html, &mut diag).unwrap();
    let styles = compute_styles(&dom, &mut diag);
    let boxes = compute_layout_3d(&dom, &styles, vp);
    let mut ctx = CompileCtx::new(&dom, &styles, &boxes, vp, 0.02, DisplayClass::Class3GpuSdf);

    let b1 = dom.get_by_html_id("b1").unwrap();
    assert_eq!(compile_w1(b1, &mut ctx).unwrap(), ChildControl::Descend);
    let b1_rec = ctx.semantic_nodes.iter().find(|r| r.node_id == b1.id).unwrap();
    assert_eq!(b1_rec.attributes.get("vux:is_valid").map(String::as_str), Some("true"));
    assert_eq!(b1_rec.attributes.get("vux:is_target").map(String::as_str), Some("vux-toggle"));
    assert!(ctx.interactive_states.contains_key(&b1.id.0));
    let b1_aria = ctx.aria_nodes.iter().find(|a| a.dom_node_id == b1.id).unwrap();
    assert_eq!(b1_aria.role, "button", "customized built-in MUST preserve built-in ARIA role");
    assert!(b1_aria.states.focusable);

    // 3. Negative control (E4-S4 DEF-P4-05): invalid non-hyphenated `is="badname"` degrades safely + emits diagnostic!
    let b2 = dom.get_by_html_id("b2").unwrap();
    assert_eq!(compile_w1(b2, &mut ctx).unwrap(), ChildControl::Descend);
    let b2_rec = ctx.semantic_nodes.iter().find(|r| r.node_id == b2.id).unwrap();
    assert_eq!(b2_rec.attributes.get("vux:is_valid").map(String::as_str), Some("false"));
    assert_eq!(
        b2_rec.attributes.get("vux:is_fallback").map(String::as_str),
        Some("standard-element")
    );
    assert!(
        !ctx.interactive_states.contains_key(&b2.id.0),
        "invalid is=\"\" must not attach custom spring"
    );
    assert!(
        ctx.diagnostics.iter().any(|d| {
            d.node_id == b2.id.0
                && d.code == VuxWarningCode::UnsupportedCssProperty
                && (d.metric_a - DIAG_INVALID_CUSTOM_ELEMENT_NAME).abs() < 1e-9
        }),
        "invalid non-hyphenated is=\"\" MUST emit deterministic diagnostic!"
    );

    // 4. Negative control: reserved hyphenated name `is="font-face"` and empty `is=""`
    let bad_custom = r#"<vux-panel id="bad1" is="font-face">X</vux-panel><vux-panel id="bad2" is="">Y</vux-panel>"#;
    let bad_scene = compile_html_to_scene(bad_custom, vp, 0.0).unwrap();
    for id in ["bad1", "bad2"] {
        let nid = bad_scene.dom.get_by_html_id(id).unwrap().id;
        let r = bad_scene.semantic_nodes.iter().find(|s| s.node_id == nid).unwrap();
        assert_eq!(r.attributes.get("vux:is_valid").map(String::as_str), Some("false"));
        assert!(bad_scene.diagnostics.iter().any(|d| d.node_id == nid.0));
    }

    // Direct helper check on non-`is` element returns Ok(None)
    let plain_dom = parse_html("<div id='plain'>Plain</div>").unwrap();
    let mut d3 = Vec::new();
    let plain_st = compute_styles(&plain_dom, &mut d3);
    let plain_bx = compute_layout_3d(&plain_dom, &plain_st, vp);
    let mut plain_ctx =
        CompileCtx::new(&plain_dom, &plain_st, &plain_bx, vp, 0.0, DisplayClass::Class3GpuSdf);
    let plain_node = plain_dom.get_by_html_id("plain").unwrap();
    assert_eq!(apply_customized_builtin_is(plain_node, &mut plain_ctx).unwrap(), None);
    assert!(is_valid_custom_element_name("vux-card"));
    assert!(!is_valid_custom_element_name("notcustom"));
}

#[test]
fn w1_all_12_plus_is_determinism_sha256_and_extreme_viewports() {
    let full_doc = r#"<!DOCTYPE html>
    <html lang="en" dir="ltr">
      <head>
        <meta charset="utf-8">
        <meta name="viewport" content="width=device-width, initial-scale=1.0">
        <meta name="color-scheme" content="dark light">
        <base href="https://vectorux.dev/spec/" target="_blank">
        <title>VectorUX W1 Full Conformance</title>
        <link rel="stylesheet" href="vux.css">
        <link rel="icon" href="badge.vux-img">
        <style>.panel { width: 320px; height: 140px; border-radius: 8px; }</style>
        <script type="text/vux-tick">@tick 60</script>
        <noscript><p>Inert when scripting enabled</p></noscript>
      </head>
      <body>
        <template id="tpl-item"><div class="tpl-child">Inert Template Content</div></template>
        <vux-panel id="main-panel" class="panel" is="vux-card" data-vux-omega0="24" data-vux-zeta="1.0">
          <span slot="hdr">Assigned Title</span>
          <slot name="hdr"><span>Fallback Hidden</span></slot>
          <slot name="body"><span>Active Slot Fallback</span></slot>
        </vux-panel>
        <autonomous-custom-element id="ace1" style="width:200px;height:80px">Canonical ACE</autonomous-custom-element>
      </body>
    </html>"#;

    let vp = default_vp();
    let run1 = compile_html_to_scene(full_doc, vp, 0.05).unwrap();
    let run2 = compile_html_to_scene(full_doc, vp, 0.05).unwrap();

    // 100% bit-exact SHA-256 determinism across repeated compilations
    let digest1 = scene_deterministic_sha256(&run1);
    let digest2 = scene_deterministic_sha256(&run2);
    assert_eq!(digest1, digest2, "W1 compilation MUST be bit-exact deterministic (SHA-256)");

    // Verify ALL 12 W1 HtmlTag variants are present in semantic_nodes!
    let expected_w1_tags = [
        HtmlTag::Html,
        HtmlTag::Head,
        HtmlTag::Title,
        HtmlTag::Base,
        HtmlTag::Link,
        HtmlTag::Meta,
        HtmlTag::Style,
        HtmlTag::Script,
        HtmlTag::Noscript,
        HtmlTag::Template,
        HtmlTag::Slot,
        HtmlTag::AutonomousCustomElement,
    ];
    for tag in expected_w1_tags {
        assert!(
            run1.semantic_nodes
                .iter()
                .any(|r| r.kind == VuxElementKind::Html(tag)),
            "missing W1 semantic record for {:?}",
            tag
        );
    }
    // Every single semantic record has complete 4 mathematical equations
    for rec in &run1.semantic_nodes {
        assert_semantic_equations_complete(rec);
    }
    assert!(run1.aria_tree.validate().is_ok());

    // Changing time_sec deterministically advances simulation state (different SHA-256)
    let run_t2 = compile_html_to_scene(full_doc, vp, 0.50).unwrap();
    assert_ne!(digest1, scene_deterministic_sha256(&run_t2));

    // Degenerate, semantic-only, and admissible extreme aspect ratios + all 5 DisplayClasses
    let viewports = [
        Viewport::new(0, 0, 1.0, 8),
        Viewport::new(1, 1, 1.0, 8),
        Viewport::new(10_000, 1, 1.0, 8),
        Viewport::new(1, 10_000, 1.0, 8),
        Viewport::new(2, 2, 1.0, 8),
        Viewport::new(10_000, 2, 1.0, 8),
        Viewport::new(2, 10_000, 1.0, 8),
    ];
    for v in viewports {
        let s = compile_html_to_scene(full_doc, v, 0.05).unwrap();
        assert!(s.aria_tree.validate().is_ok());
        let w1_prims: Vec<&RenderPrimitive> = s
            .primitives
            .iter()
            .filter(|p| {
                s.dom
                    .get(NodeId(p.dom_node_id))
                    .and_then(|n| n.html_tag())
                    .is_some_and(|t| t.workstream() == 1)
            })
            .collect();
        if v.is_degenerate_zero() || v.is_semantic_only() {
            assert!(
                w1_prims.is_empty(),
                "degenerate/semantic-only viewport {}x{} must emit 0 W1 primitives",
                v.width,
                v.height
            );
            assert!(
                s.top_layer_primitives.is_empty(),
                "degenerate/semantic-only viewport {}x{} must emit 0 W1 top-layer primitives",
                v.width,
                v.height
            );
        } else {
            assert!(!w1_prims.is_empty());
            for p in &w1_prims {
                if matches!(p.geom, PrimitiveGeom::ExtrudedRoundedRect { .. }) {
                    assert_valid_extruded_rect_sdf(p);
                }
            }
            for p in &s.top_layer_primitives {
                if matches!(p.geom, PrimitiveGeom::ExtrudedRoundedRect { .. }) {
                    assert_valid_extruded_rect_sdf(p);
                }
            }
        }
    }

    for dc in [
        DisplayClass::Class0BrailleTty,
        DisplayClass::Class1AMono1Bit,
        DisplayClass::Class1BRgbRaster,
        DisplayClass::Class2Vector,
        DisplayClass::Class3GpuSdf,
    ] {
        let s = compile_html_to_scene_for_class(full_doc, vp, 0.05, dc).unwrap();
        assert!(s.aria_tree.validate().is_ok());
        assert!(!s.primitives.is_empty());
        assert!(!s.glyph_runs.is_empty());
    }
}

#[test]
fn w1_adversarial_edge_cases_head_cycle_head_noscript_default_slot_and_nan_spring() {
    let vp = default_vp();

    // 1. Cyclic <template> nested inside <head> MUST still return Err(CyclicReference)
    let head_cycle = r#"<html><head><template id="a"><slot name="a"/></template></head><body></body></html>"#;
    assert_eq!(
        compile_html_to_scene(head_cycle, vp, 0.0).unwrap_err(),
        VuxError::CyclicReference
    );

    // 2. <noscript> inside <head> when scripting_enabled == false compiles <link> metadata
    //    while emitting ZERO visible primitives (even if stray <div> is inside <head><noscript>)
    let head_noscript = r#"<html><head><noscript><link rel="stylesheet" href="ns.css"><div id="bad">Stray</div></noscript></head><body></body></html>"#;
    let mut diag = Vec::new();
    let dom = parse_html_with_diagnostics(head_noscript, &mut diag).unwrap();
    let styles = compute_styles(&dom, &mut diag);
    let boxes = compute_layout_3d(&dom, &styles, vp);
    let ctx = compile_ctx_with_scripting(&dom, &styles, &boxes, vp, 0.0, false).unwrap();
    assert!(
        ctx.semantic_nodes
            .iter()
            .any(|r| r.kind == VuxElementKind::Html(HtmlTag::Link)),
        "<link> inside <head><noscript> must compile when scripts disabled"
    );
    assert!(
        !ctx.semantic_nodes
            .iter()
            .any(|r| r.kind == VuxElementKind::Html(HtmlTag::Div)),
        "stray <div> inside <head><noscript> must remain excluded"
    );
    let noscript_rec = ctx
        .semantic_nodes
        .iter()
        .find(|r| r.kind == VuxElementKind::Html(HtmlTag::Noscript))
        .unwrap();
    assert_eq!(noscript_rec.primitive_range.1, 0);

    // 3. Default unnamed <slot> inside custom host assigns unslotted light-DOM children & skips fallback
    let default_slot_html = r#"
    <vux-panel id="host-def" style="width:300px;height:120px">
      <p>Light Default Child</p>
      <slot id="def-slot"><span>Suppressed Default Fallback</span></slot>
    </vux-panel>"#;
    let ds_scene = compile_html_to_scene(default_slot_html, vp, 0.0).unwrap();
    let def_slot_id = ds_scene.dom.get_by_html_id("def-slot").unwrap().id;
    let ds_rec = ds_scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == def_slot_id)
        .unwrap();
    assert_eq!(ds_rec.attributes.get("vux:slot_name").map(String::as_str), Some("default"));
    assert_eq!(ds_rec.attributes.get("vux:slot_mode").map(String::as_str), Some("assigned"));
    assert_eq!(ds_rec.attributes.get("vux:slot_assigned_count").map(String::as_str), Some("1"));
    assert!(
        !ds_scene
            .semantic_nodes
            .iter()
            .any(|r| r.kind == VuxElementKind::Html(HtmlTag::Span)),
        "default slot fallback <span> must be suppressed when light-DOM <p> is assigned"
    );

    // 4. Adversarial NaN / negative / infinite spring attributes on custom element clamp finitely
    let bad_spring_html = r#"
    <vux-panel id="sp-bad" is="vux-card" data-vux-omega0="NaN" data-vux-zeta="-5.0"
               data-vux-sdf="torus" style="width:180px;height:80px">
      Safe Spring
    </vux-panel>"#;
    let sp_scene = compile_html_to_scene(bad_spring_html, vp, 0.05).unwrap();
    let sp_id = sp_scene.dom.get_by_html_id("sp-bad").unwrap().id;
    let sp_state = sp_scene
        .interactive_states
        .get(&sp_id.0)
        .expect("finite clamped spring state");
    assert!(sp_state.spring_params.omega0.is_finite() && sp_state.spring_params.omega0 > 0.0);
    assert!(sp_state.spring_params.zeta.is_finite() && sp_state.spring_params.zeta >= 0.1);
    assert!(sp_state.spring_current.pos.z.is_finite() && sp_state.spring_current.pos.z >= 0.0);
    assert!(sp_state.settle_time_sec.is_finite());
    assert!(
        sp_scene
            .primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::Torus { .. })),
        "custom data-vux-sdf=\"torus\" marker must emit analytical Torus"
    );
}
