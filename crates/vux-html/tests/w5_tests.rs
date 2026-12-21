use std::collections::BTreeSet;

use vux_html::w5_interactive_foreign::{
    CommandForResolution, SvgPathSegment, apply_interactive_apis, compile_w5,
    eval_linear_gradient_color, eval_radial_gradient_color, fold_pattern_uv, parse_svg_path_d,
    rem_euclid_f64, resolve_commandfor,
};
use vux_html::*;
use vux_math::{
    DisplayClass, FRAC_PI_2, GradientStop, OklchColor, PaintStyle, PrimitiveGeom, Vec2, Viewport,
    VuxError, VuxWarningCode, abs_f64,
};

fn default_vp() -> Viewport {
    Viewport::new(1280, 720, 1.0, 8)
}

fn collect_glyph_string(scene: &SceneIr) -> String {
    let mut s = String::new();
    for g in &scene.positioned_glyphs {
        if let Some(ch) = char::from_u32(g.codepoint) {
            s.push(ch);
        }
    }
    s
}

fn find_semantic_by_kind(scene: &SceneIr, kind: VuxElementKind) -> Vec<&SemanticElementRecord> {
    scene
        .semantic_nodes
        .iter()
        .filter(|r| r.kind == kind)
        .collect()
}

// ============================================================================
// 1. <details> & <summary> (T-HTML-W5-001, T-HTML-W5-002)
// ============================================================================

#[test]
fn test_w5_details_summary_closed_hides_body_and_open_rotates_critically_damped() {
    let vp = default_vp();

    // Closed <details>: must show <summary> (disclosure triangle + vux-font text)
    // and strictly hide non-<summary> body children via ChildControl::SkipChildren!
    let closed_html = r##"
        <details id="d-closed" name="acc-group">
            <summary id="s-closed">Inspect Vector Specs</summary>
            <p id="hidden-body">TOP_SECRET_HIDDEN_BODY</p>
            <svg width="40" height="40"><rect width="40" height="40" fill="#ff0000"/></svg>
        </details>
    "##;
    let scene_closed = compile_html_to_scene(closed_html, vp, 0.5).unwrap();

    // Verify direct compile_w5 ChildControl contract on closed <details>
    {
        let mut ctx = CompileCtx::new(
            &scene_closed.dom,
            &scene_closed.styles,
            &scene_closed.layout_boxes,
            vp,
            0.5,
            DisplayClass::Class3GpuSdf,
        );
        let d_node = scene_closed.dom.get_by_html_id("d-closed").unwrap();
        let ctrl = compile_w5(d_node, &mut ctx).unwrap();
        assert_eq!(ctrl, ChildControl::SkipChildren);
    }

    // Body <p> and <svg> must NOT be compiled when <details> is closed!
    assert!(
        find_semantic_by_kind(&scene_closed, VuxElementKind::Html(HtmlTag::P)).is_empty(),
        "Closed <details> leaked <p> body into semantic AST!"
    );
    assert!(
        find_semantic_by_kind(&scene_closed, VuxElementKind::Html(HtmlTag::Svg)).is_empty(),
        "Closed <details> leaked <svg> body into semantic AST!"
    );
    let rendered_closed_text = collect_glyph_string(&scene_closed);
    assert!(
        rendered_closed_text.contains("Inspect Vector Specs"),
        "Closed <details> must still render <summary> label, got: {rendered_closed_text}"
    );
    assert!(
        !rendered_closed_text.contains("TOP_SECRET_HIDDEN_BODY"),
        "Closed <details> leaked hidden body text into glyph runs!"
    );

    // Verify <summary> emitted ClosedContour2D disclosure triangle at angle 0.0 when closed
    let s_closed_id = scene_closed.dom.get_by_html_id("s-closed").unwrap().id;
    let closed_tri = scene_closed
        .primitives
        .iter()
        .find(|p| {
            p.dom_node_id == s_closed_id.0
                && matches!(p.geom, PrimitiveGeom::ClosedContour2D { seg_len: 3, .. })
        })
        .expect("closed <summary> must emit 3-segment ClosedContour2D disclosure triangle");
    assert!((closed_tri.transform.m[0][0] - 1.0).abs() < 1e-12);
    assert!(closed_tri.transform.m[1][0].abs() < 1e-12);

    // Open <details>: critically damped (zeta >= 1.0) monotonic rotation 0 -> -pi/2 + visible body!
    let open_html = r#"
        <details id="d-open" open>
            <summary id="s-open">Inspect Vector Specs</summary>
            <p id="visible-body">VISIBLE_DETAILS_BODY</p>
        </details>
    "#;
    let mut prev_angle = 0.0f64;
    for &t in &[0.0, 0.03, 0.08, 0.20, 1.0] {
        let sc = compile_html_to_scene(open_html, vp, t).unwrap();
        let sum_id = sc.dom.get_by_html_id("s-open").unwrap().id;
        let st = sc
            .interactive_states
            .get(&sum_id.0)
            .expect("<summary> InteractiveState3D present");
        assert!(
            st.spring_params.zeta >= 1.0,
            "Disclosure spring must be critically damped zeta >= 1.0, got {}",
            st.spring_params.zeta
        );
        assert!(st.expanded);

        let tri = sc
            .primitives
            .iter()
            .find(|p| {
                p.dom_node_id == sum_id.0
                    && matches!(p.geom, PrimitiveGeom::ClosedContour2D { seg_len: 3, .. })
            })
            .expect("open <summary> triangle present");
        let angle = vux_math::atan2_f64(tri.transform.m[1][0], tri.transform.m[0][0]);
        assert!(
            angle <= prev_angle + 1e-12,
            "Angle must monotonically decrease 0 -> -pi/2: t={t}, angle={angle}, prev={prev_angle}"
        );
        assert!(
            angle >= -FRAC_PI_2 - 1e-12,
            "Critically damped spring overshot -pi/2 at t={t}: angle={angle}"
        );
        prev_angle = angle;

        if t == 1.0 {
            assert!(
                (angle - (-FRAC_PI_2)).abs() < 1e-6,
                "Settled open triangle must reach exact -pi/2, got {angle}"
            );
            let txt = collect_glyph_string(&sc);
            assert!(txt.contains("VISIBLE_DETAILS_BODY"));
            assert!(txt.contains("Inspect Vector Specs"));
        }
    }

    // Synthetic default disclosure header when <summary> is omitted
    let no_sum = compile_html_to_scene("<details><p>Hidden</p></details>", vp, 0.0).unwrap();
    let no_sum_text = collect_glyph_string(&no_sum);
    assert!(no_sum_text.contains("Details"));
    assert!(!no_sum_text.contains("Hidden"));
}

// ============================================================================
// 2. <dialog> Top-Layer 3D Modal (T-HTML-W5-003)
// ============================================================================

#[test]
fn test_w5_dialog_closed_inert_and_open_emits_top_layer_modal_and_backdrop() {
    let vp = default_vp();

    // Closed <dialog>: zero visual primitives, zero top-layer primitives, hides children!
    let closed = compile_html_to_scene("<dialog id=\"d0\"><p>Secret Modal</p></dialog>", vp, 0.5)
        .unwrap();
    assert!(closed.top_layer_primitives.is_empty());
    assert!(closed.dynamic_slabs.is_empty());
    assert!(!collect_glyph_string(&closed).contains("Secret Modal"));

    // Open <dialog open>: emits Top-Layer scrim + modal card + ARIA role="dialog" modal=true
    let open_html = r#"
        <dialog id="dlg-open" open aria-label="Export Vector Scene">
            <p>Confirm 3D Export</p>
        </dialog>
    "#;
    let sc_t0 = compile_html_to_scene(open_html, vp, 0.0).unwrap();
    let sc_t1 = compile_html_to_scene(open_html, vp, 1.0).unwrap();

    assert!(
        sc_t1.top_layer_primitives.len() >= 2,
        "Open <dialog> must emit backdrop scrim + 3D modal card in top_layer_primitives"
    );
    assert!(
        sc_t1.dynamic_slabs.iter().any(|s| s.is_top_layer),
        "Open <dialog> must register Top-Layer DynamicSlab"
    );

    // Backdrop scrim is translucent (opaque == false) behind elevated modal card!
    let scrim = &sc_t1.top_layer_primitives[0];
    let card = &sc_t1.top_layer_primitives[1];
    assert!(!scrim.material.opaque, "Backdrop scrim must be translucent");
    assert!(
        card.aabb.center().z > scrim.aabb.center().z,
        "Modal card Z ({}) must sit strictly in front of scrim Z ({})",
        card.aabb.center().z,
        scrim.aabb.center().z
    );
    assert!(
        card.aabb.center().z >= TOP_LAYER_Z_OFFSET - 1.0,
        "Settled modal card must sit at Top-Layer Z >= 100.0, got {}",
        card.aabb.center().z
    );
    // Top-Layer Modal Rise spring rises smoothly toward settled z_top (no overshoot!)
    assert!(sc_t1.top_layer_primitives[1].aabb.center().z > sc_t0.top_layer_primitives[1].aabb.center().z);

    // ARIA role="dialog" & modal=true verified
    let aria_dlg = sc_t1
        .aria_tree
        .nodes
        .iter()
        .find(|n| n.role == "dialog")
        .expect("ARIA dialog node present");
    assert!(aria_dlg.states.modal);
    assert_eq!(aria_dlg.name, "Export Vector Scene");
    assert!(collect_glyph_string(&sc_t1).contains("Confirm 3D Export"));
}

// ============================================================================
// 3. 3 Interactive HTML APIs: popover, commandfor, draggable (T-API-02/03/06)
// ============================================================================

#[test]
fn test_w5_interactive_apis_popover_commandfor_draggable_and_negative_controls() {
    let vp = default_vp();

    // Combined document testing popover (open/closed), commandfor (valid/missing/disabled), draggable!
    let html = r#"
        <dialog id="target-ok"></dialog>
        <dialog id="target-disabled" disabled></dialog>
        <details id="drag-card" open draggable="true" popover="auto" data-popover-open="true">
            <summary id="cmd-valid" commandfor="target-ok" command="show-modal">Open Modal</summary>
        </details>
        <details id="d-neg" open>
            <summary id="cmd-missing" commandfor="nonexistent" command="show-modal">Broken Target</summary>
        </details>
        <details id="d-dis" open>
            <summary id="cmd-disabled" commandfor="target-disabled" command="show-modal">Disabled Target</summary>
        </details>
        <div id="pop-div" popover="manual" data-popover-open="true" draggable="true">Floating</div>
        <button id="btn-missing" commandfor="does-not-exist" command="toggle-popover">Click</button>
    "#;
    let scene = compile_html_to_scene(html, vp, 0.5).unwrap();

    // 1. Popover open on <details popover data-popover-open="true"> + Draggable lift + Wendland field
    assert!(
        !scene.top_layer_primitives.is_empty(),
        "Open popover & draggable must emit Top-Layer primitives"
    );
    assert!(
        scene.dynamic_slabs.iter().any(|s| s.is_top_layer),
        "Open popover & draggable must emit Top-Layer DynamicSlab"
    );
    assert!(
        scene.primitives.iter().any(|p| p.material.sdf_feather > 0.0 && !p.material.opaque),
        "Draggable element must emit soft analytical shadow halo (sdf_feather > 0)"
    );
    assert!(
        scene
            .vector_fields
            .iter()
            .any(|vf| matches!(vf.kind, VectorFieldKind::WendlandCursor { .. })),
        "Draggable element must attach WendlandCursor vector field"
    );

    // 2. commandfor valid binding recorded in Semantic AST
    let cmd_valid_id = scene.dom.get_by_html_id("cmd-valid").unwrap().id;
    let target_ok_id = scene.dom.get_by_html_id("target-ok").unwrap().id;
    let valid_sem = scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == cmd_valid_id)
        .expect("cmd-valid semantic record");
    assert_eq!(
        valid_sem.attributes.get("vux-commandfor-status").map(String::as_str),
        Some("bound")
    );
    assert_eq!(
        valid_sem.attributes.get("vux-commandfor-target-node").map(String::as_str),
        Some(format!("{}", target_ok_id.0).as_str())
    );
    assert_eq!(
        valid_sem.attributes.get("vux-commandfor-command").map(String::as_str),
        Some("show-modal")
    );

    // 3. Negative control: missing commandfor target safely no-ops without mutating any node
    let cmd_missing_id = scene.dom.get_by_html_id("cmd-missing").unwrap().id;
    let missing_sem = scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == cmd_missing_id)
        .expect("cmd-missing semantic record");
    assert_eq!(
        missing_sem.attributes.get("vux-commandfor-status").map(String::as_str),
        Some("noop-missing-target")
    );
    assert_eq!(
        resolve_commandfor(scene.dom.get_by_html_id("btn-missing").unwrap(), &scene.dom),
        CommandForResolution::TargetMissing {
            target_html_id: String::from("does-not-exist"),
            command: String::from("toggle-popover"),
        }
    );

    // 4. Negative control: disabled commandfor target safely no-ops without opening/mutating target
    let cmd_dis_id = scene.dom.get_by_html_id("cmd-disabled").unwrap().id;
    let dis_sem = scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == cmd_dis_id)
        .expect("cmd-disabled semantic record");
    assert_eq!(
        dis_sem.attributes.get("vux-commandfor-status").map(String::as_str),
        Some("noop-disabled-target")
    );
    let target_dis_id = scene.dom.get_by_html_id("target-disabled").unwrap().id;
    assert_eq!(
        resolve_commandfor(scene.dom.get_by_html_id("cmd-disabled").unwrap(), &scene.dom),
        CommandForResolution::TargetDisabled {
            target_id: target_dis_id,
            target_html_id: String::from("target-disabled"),
            command: String::from("show-modal"),
        }
    );
    // Disabled target dialog must remain strictly closed!
    assert!(!scene.dom.get(target_dis_id).unwrap().has_attr("open"));

    // 5. End-to-end compile_html_to_scene verification on non-W5 `<div popover draggable="true">` and `<button commandfor>`
    let pop_div = scene.dom.get_by_html_id("pop-div").unwrap();
    let pop_div_sem = scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == pop_div.id)
        .expect("pop-div semantic record");
    assert_eq!(pop_div_sem.attributes.get("vux-popover-open").map(String::as_str), Some("true"));
    assert_eq!(pop_div_sem.attributes.get("vux-draggable-active").map(String::as_str), Some("true"));
    assert!(scene.top_layer_primitives.iter().any(|p| p.dom_node_id == pop_div.id.0));
    let btn_missing_id = scene.dom.get_by_html_id("btn-missing").unwrap().id;
    let btn_missing_sem = scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == btn_missing_id)
        .expect("btn-missing semantic record");
    assert_eq!(
        btn_missing_sem.attributes.get("vux-commandfor-status").map(String::as_str),
        Some("noop-missing-target")
    );

    // 5b. Direct public apply_interactive_apis on non-W5 element (<div popover draggable="true">)
    let mut ctx = CompileCtx::new(
        &scene.dom,
        &scene.styles,
        &scene.layout_boxes,
        vp,
        0.5,
        DisplayClass::Class3GpuSdf,
    );
    let outcome = apply_interactive_apis(pop_div, &mut ctx).unwrap();
    assert!(outcome.popover_open);
    assert!(outcome.popover_top_layer_emitted);
    assert!(outcome.draggable_active);
    assert!(ctx.top_layer_primitives.len() >= 2);
}

// ============================================================================
// 4. ALL 26 SVG 2.0 Core Elements (T-SVG-01..T-SVG-26)
// ============================================================================

#[test]
fn test_w5_svg_all_26_core_elements_complete_coverage() {
    let vp = default_vp();
    let svg_html = r##"
        <svg id="root-svg" width="400" height="300" viewBox="0 0 400 300">
            <title>VectorUX SVG Core Matrix</title>
            <desc>Exhaustive 26-element analytical SVG 2.0 scene</desc>
            <style>.accent { stroke-width: 2px; }</style>
            <view id="v-zoom" viewBox="0 0 200 150"/>
            <defs>
                <linearGradient id="lg1" x1="0%" y1="0%" x2="100%" y2="0%">
                    <stop offset="0%" stop-color="#ff3366"/>
                    <stop offset="100%" stop-color="#3366ff"/>
                </linearGradient>
                <radialGradient id="rg1" cx="50%" cy="50%" r="50%" fx="30%" fy="30%">
                    <stop offset="0%" stop-color="#ffffff"/>
                    <stop offset="100%" stop-color="#0088ff"/>
                </radialGradient>
                <clipPath id="cp1">
                    <rect x="0" y="0" width="200" height="200"/>
                </clipPath>
                <mask id="m1">
                    <circle cx="100" cy="100" r="80"/>
                </mask>
                <pattern id="pat1" width="20" height="20">
                    <rect x="0" y="0" width="10" height="10" fill="#44cc88"/>
                    <circle cx="15" cy="15" r="4" fill="#ffaa00"/>
                </pattern>
                <symbol id="sym1" viewBox="0 0 40 40">
                    <circle cx="20" cy="20" r="15" fill="#22ddaa"/>
                </symbol>
                <path id="curve1" d="M 10 250 Q 150 200 350 250"/>
                <marker id="arrow"><path d="M0 0 L10 5 L0 10 Z"/></marker>
            </defs>
            <svg x="5" y="5" width="80" height="80" viewBox="0 0 80 80">
                <rect x="2" y="2" width="30" height="20" rx="4" ry="4" fill="url(#lg1)" clip-path="url(#cp1)"/>
            </svg>
            <g transform="translate(10, 10) rotate(5)" mask="url(#m1)">
                <circle cx="60" cy="60" r="24" fill="url(#rg1)" stroke="#ffffff" stroke-width="2"/>
                <ellipse id="ell1" cx="150" cy="60" rx="35" ry="18" fill="url(#pat1)"/>
                <line x1="20" y1="120" x2="180" y2="120" stroke="#00ffcc" stroke-width="3"/>
                <polyline points="20,140 50,160 80,140 110,160" fill="none" stroke="#ffdd00" stroke-width="2"/>
                <polygon points="220,20 260,80 180,80" fill="#cc44ff" stroke="#ffffff" stroke-width="1"/>
                <path class="accent" d="M 200 120 L 240 120 H 260 V 150 Q 280 130 300 150 T 340 150 C 350 180 320 200 300 190 S 260 210 240 190 A 25 15 20 0 1 200 160 Z" fill="#44aaff" stroke="#ffffff"/>
            </g>
            <use href="#sym1" x="280" y="20" width="40" height="40"/>
            <use href="#sym1" x="330" y="20" width="40" height="40"/>
            <a href="#v-zoom">
                <text x="20" y="220" font-size="18" fill="#ffffff">Vector<tspan dx="6" dy="-2" fill="#00ffcc">UX</tspan></text>
            </a>
            <text font-size="14" fill="#ffeeaa"><textPath href="#curve1" startOffset="10%">CURVE</textPath></text>
            <switch>
                <rect x="350" y="240" width="20" height="20" fill="#ffffff"/>
                <circle cx="360" cy="250" r="10" fill="#ff0000"/>
            </switch>
        </svg>
    "##;

    let scene = compile_html_to_scene(svg_html, vp, 0.0).unwrap();

    // Verify ALL 26 SvgCoreTag variants were compiled into SemanticElementRecords!
    let mut seen_svg_tags: BTreeSet<SvgCoreTag> = BTreeSet::new();
    for rec in &scene.semantic_nodes {
        if let VuxElementKind::Svg(st) = rec.kind {
            seen_svg_tags.insert(st);
        }
    }
    for &tag in &SvgCoreTag::ALL {
        assert!(
            seen_svg_tags.contains(&tag),
            "Missing SvgCoreTag::{tag:?} in compiled semantic AST!"
        );
    }
    assert_eq!(seen_svg_tags.len(), SVG_CORE_TAG_COUNT);

    // Verify exact analytical primitive types (NO unimplemented sdf_ellipse, ZERO bitmaps!)
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::Superellipse(se) if (se.eps - 1.0).abs() < 1e-12 && se.a > 0.0 && se.b > 0.0 && se.e1.dot(se.e2).abs() < 1e-12)),
        "<ellipse> must compile to exact orthonormal Superellipse3(eps=1.0)"
    );
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::ExtrudedRoundedRect { .. })),
        "<rect> must compile to ExtrudedRoundedRect"
    );
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::Sphere { .. })),
        "<circle> must compile to Sphere"
    );
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::ClosedContour2D { .. })),
        "<path>/<polygon> must compile to ClosedContour2D"
    );
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::QuadBezier(_))),
        "<path> Q/T must compile to QuadBezier3"
    );
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::CubicBezier(_))),
        "<path> C/S must compile to CubicBezier3"
    );
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::RationalArc(_))),
        "<path> A must compile to exact RationalConicArc3"
    );
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::Line(_))),
        "<line>/<polyline> must compile to Line3"
    );

    // Verify gradient_stops, clip_contours, pattern_prims & PaintStyle bindings populated!
    assert!(scene.gradient_stops.len() >= 4, "linearGradient + radialGradient stops must populate SceneIr");
    assert!(scene.clip_contours.len() >= 2, "clipPath + mask contours must populate SceneIr");
    assert!(scene.pattern_prims.len() >= 2, "pattern tile shapes must populate SceneIr.pattern_prims");
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.material.fill, PaintStyle::LinearGradient { stops_len: 2, .. }) && p.material.clip_id.is_some()),
        "Rect must bind LinearGradient + clip_id"
    );
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.material.fill, PaintStyle::RadialGradient { stops_len: 2, .. }) && p.material.mask_id.is_some()),
        "Circle must bind RadialGradient + mask_id"
    );
    assert!(
        scene
            .primitives
            .iter()
            .any(|p| matches!(p.material.fill, PaintStyle::Pattern { prim_len: 2, .. })),
        "Ellipse must bind Pattern PaintStyle"
    );

    // Verify <text>, <tspan>, and <textPath> rendered strictly via vux-font (ZERO OS fonts!)
    let txt = collect_glyph_string(&scene);
    assert!(txt.contains("Vector"), "SVG <text> missing in vux-font glyphs: {txt}");
    assert!(txt.contains("UX"), "SVG <tspan> missing in vux-font glyphs: {txt}");
    assert!(txt.contains("CURVE"), "SVG <textPath> missing in vux-font glyphs: {txt}");

    // Verify root <svg> captured <title> and <desc> metadata
    let root_svg_sem = find_semantic_by_kind(&scene, VuxElementKind::Html(HtmlTag::Svg));
    assert_eq!(root_svg_sem.len(), 1);
    assert_eq!(
        root_svg_sem[0].attributes.get("vux-svg-title").map(String::as_str),
        Some("VectorUX SVG Core Matrix")
    );
    assert_eq!(
        root_svg_sem[0].attributes.get("vux-svg-desc").map(String::as_str),
        Some("Exhaustive 26-element analytical SVG 2.0 scene")
    );
}

// ============================================================================
// 5. Full SVG Path `d="..."` Parser & Packed Grammar Edge Cases
// ============================================================================

#[test]
fn test_w5_svg_path_d_parser_all_10_commands_and_adversarial_packing() {
    // Tightly packed commands: negative sign separators, consecutive decimals, compact arc flags `01`
    let d = "M10-20l5 10H30h-5V40v-10Q35.5.5 40 20t10 0C55 5 65 5 70 20s15 15 20 0A25 15 30 01120 20a10 10 0 1020 0Z";
    let (segs, closed) = parse_svg_path_d(d);
    assert!(closed);
    assert!(segs.iter().any(|s| matches!(s, SvgPathSegment::Line { .. })));
    assert!(segs.iter().any(|s| matches!(s, SvgPathSegment::Quad { .. })));
    assert!(segs.iter().any(|s| matches!(s, SvgPathSegment::Cubic { .. })));
    assert!(segs.iter().any(|s| matches!(s, SvgPathSegment::RationalArc { w1, .. } if *w1 > 0.0 && *w1 <= 1.0)));

    // Verify smooth cubic S reflection accuracy: C(0,0 -> 10,0, 10,10, 20,10) then S(30,20, 40,10)
    // Reflected first control point of S must be (2*20 - 10, 2*10 - 10) = (30, 10)!
    let (s_segs, _) = parse_svg_path_d("M0 0 C10 0 10 10 20 10 S30 20 40 10");
    assert_eq!(s_segs.len(), 2);
    match s_segs[1] {
        SvgPathSegment::Cubic { p0, p1, p2, p3 } => {
            assert_eq!(p0, Vec2::new(20.0, 10.0));
            assert_eq!(p1, Vec2::new(30.0, 10.0));
            assert_eq!(p2, Vec2::new(30.0, 20.0));
            assert_eq!(p3, Vec2::new(40.0, 10.0));
        }
        other => panic!("Expected Cubic for S command, got {other:?}"),
    }

    // Verify smooth quad T reflection: Q(0,0 -> 10,20, 20,0) then T(40,0) -> p1 = (30, -20)
    let (q_segs, _) = parse_svg_path_d("M0 0 Q10 20 20 0 T40 0");
    assert_eq!(q_segs.len(), 2);
    match q_segs[1] {
        SvgPathSegment::Quad { p0, p1, p2 } => {
            assert_eq!(p0, Vec2::new(20.0, 0.0));
            assert_eq!(p1, Vec2::new(30.0, -20.0));
            assert_eq!(p2, Vec2::new(40.0, 0.0));
        }
        other => panic!("Expected Quad for T command, got {other:?}"),
    }

    // Malformed / degenerate adversarial paths must NEVER panic or emit NaN!
    for bad in [
        "",
        "   ,,,   ",
        "M NaN Inf L 1e309 -1e309 Z",
        "A 0 0 0 0 1 10 10",
        "M 5 5 A 10 10 0 0 1 5 5",
        "X 10 20 ??? M10",
    ] {
        let (parsed, _) = parse_svg_path_d(bad);
        for seg in parsed {
            match seg {
                SvgPathSegment::Line { p0, p1 } => {
                    assert!(p0.is_finite() && p1.is_finite());
                }
                SvgPathSegment::Quad { p0, p1, p2 } => {
                    assert!(p0.is_finite() && p1.is_finite() && p2.is_finite());
                }
                SvgPathSegment::Cubic { p0, p1, p2, p3 } => {
                    assert!(p0.is_finite() && p1.is_finite() && p2.is_finite() && p3.is_finite());
                }
                SvgPathSegment::RationalArc { p0, p1, p2, w1, .. } => {
                    assert!(p0.is_finite() && p1.is_finite() && p2.is_finite() && w1.is_finite() && w1 > 0.0);
                }
            }
        }
    }
}

// ============================================================================
// 6. SVG Negative Controls: Cyclic <use>, Depth Cap, Filters, Degenerate Paints
// ============================================================================

#[test]
fn test_w5_svg_negative_controls_cyclic_use_depth_cap_filters_degenerate_gradients_and_patterns() {
    let vp = default_vp();

    // 1. Direct self-cycle <use id="a" href="#a"/> -> Err(CyclicReference)
    assert_eq!(
        compile_html_to_scene(r##"<svg><use id="a" href="#a"/></svg>"##, vp, 0.0).unwrap_err(),
        VuxError::CyclicReference
    );

    // 2. Enclosing group cycle <g id="a"><use href="#a"/></g> -> Err(CyclicReference)
    assert_eq!(
        compile_html_to_scene(r##"<svg><g id="a"><use href="#a"/></g></svg>"##, vp, 0.0).unwrap_err(),
        VuxError::CyclicReference
    );

    // 3. Mutual A <-> B cycle via <defs> -> Err(CyclicReference)
    let mutual_cycle = r##"
        <svg>
            <defs>
                <g id="a"><use href="#b"/></g>
                <g id="b"><use href="#a"/></g>
            </defs>
            <use href="#a"/>
        </svg>
    "##;
    assert_eq!(
        compile_html_to_scene(mutual_cycle, vp, 0.0).unwrap_err(),
        VuxError::CyclicReference
    );

    // 4. Deep non-cyclic <use> chain exceeding MAX_SVG_USE_DEPTH (16) -> Err(MaxNestingExceeded { limit: 16 })
    let mut deep_svg = String::from("<svg><defs><rect id=\"u0\" width=\"10\" height=\"10\"/>");
    for i in 1..=18 {
        deep_svg.push_str(&format!("<g id=\"u{i}\"><use href=\"#u{}\"/></g>", i - 1));
    }
    deep_svg.push_str("</defs><use href=\"#u18\"/></svg>");
    assert_eq!(
        compile_html_to_scene(&deep_svg, vp, 0.0).unwrap_err(),
        VuxError::MaxNestingExceeded {
            limit: MAX_SVG_USE_DEPTH as u16,
        }
    );

    // 5. Degenerate <linearGradient p0==p1>, <radialGradient A==0 / disc<0>, <pattern width="0">
    let degen_paint_svg = r##"
        <svg width="200" height="200" viewBox="0 0 200 200">
            <defs>
                <linearGradient id="deg-lg" x1="0" y1="0" x2="0" y2="0">
                    <stop offset="0" stop-color="#ff0000"/>
                    <stop offset="1" stop-color="#0000ff"/>
                </linearGradient>
                <radialGradient id="deg-rg" cx="0.5" cy="0.5" r="0" fx="0.5" fy="0.5" fr="0">
                    <stop offset="0" stop-color="#00ff00"/>
                    <stop offset="1" stop-color="#ffff00"/>
                </radialGradient>
                <pattern id="deg-pat" width="0" height="0">
                    <rect width="5" height="5" fill="#ffffff"/>
                </pattern>
            </defs>
            <rect id="r1" x="0" y="0" width="50" height="50" fill="url(#deg-lg)"/>
            <rect id="r2" x="60" y="0" width="50" height="50" fill="url(#deg-rg)"/>
            <rect id="r3" x="120" y="0" width="50" height="50" fill="url(#deg-pat)"/>
        </svg>
    "##;
    let sc_deg = compile_html_to_scene(degen_paint_svg, vp, 0.0).unwrap();
    for p in &sc_deg.primitives {
        assert!(p.aabb.min.is_finite() && p.aabb.max.is_finite());
        if let PaintStyle::Solid(c) = p.material.fill {
            assert!(c.l.is_finite() && c.c.is_finite() && c.h.is_finite() && c.a.is_finite());
        }
    }

    // Direct mathematical unit verification of guarded gradient & pattern evaluators!
    let stops = [
        GradientStop {
            offset: 0.0,
            color: OklchColor::new(0.4, 0.1, 1.0, 1.0),
        },
        GradientStop {
            offset: 1.0,
            color: OklchColor::new(0.8, 0.1, 3.0, 1.0),
        },
    ];
    let deg_lg_col = eval_linear_gradient_color(
        Vec2::new(10.0, 20.0),
        Vec2::new(5.0, 5.0),
        Vec2::new(5.0, 5.0),
        &stops,
    );
    assert_eq!(deg_lg_col, stops[0].color);

    // Radial gradient A == 0 case: ||c1 - c0|| == |r1 - r0| (tangent circles -> linear root!)
    let rad_a0 = eval_radial_gradient_color(
        Vec2::new(5.0, 0.0),
        Vec2::new(0.0, 0.0),
        0.0,
        Vec2::new(10.0, 0.0),
        10.0,
        &stops,
    );
    assert!(rad_a0.l.is_finite() && rad_a0.a.is_finite());

    // Radial gradient negative discriminant case (point outside cone of non-nested circles -> transparent!)
    let rad_neg_disc = eval_radial_gradient_color(
        Vec2::new(0.0, 100.0),
        Vec2::new(0.0, 0.0),
        1.0,
        Vec2::new(10.0, 0.0),
        2.0,
        &stops,
    );
    assert_eq!(rad_neg_disc.a, 0.0);

    // Euclidean modulo pattern folding with negative coordinates & zero-size tile guard!
    assert_eq!(fold_pattern_uv(Vec2::new(10.0, 10.0), 0.0, 10.0), None);
    assert_eq!(fold_pattern_uv(Vec2::new(10.0, 10.0), 10.0, -5.0), None);
    let folded = fold_pattern_uv(Vec2::new(-3.0, -17.5), 10.0, 5.0).unwrap();
    assert!((folded.x - 7.0).abs() < 1e-12);
    assert!((folded.y - 2.5).abs() < 1e-12);
    assert!(rem_euclid_f64(-1.0e-18, 10.0) >= 0.0 && rem_euclid_f64(-1.0e-18, 10.0) < 10.0);

    // 6. Unsupported pixel convolution filter (<filter>/<feGaussianBlur>) emits diagnostic,
    // NEVER rasterizes, and under Certified StrictReject leaves sdf_feather == 0.0!
    let filter_svg = r##"
        <svg width="100" height="100">
            <defs>
                <filter id="blur1"><feGaussianBlur stdDeviation="4"/></filter>
            </defs>
            <rect id="blurred" x="10" y="10" width="40" height="40" fill="#ff8800" filter="url(#blur1)"/>
        </svg>
    "##;
    let sc_filt = compile_html_to_scene(filter_svg, vp, 0.0).unwrap();
    assert_eq!(sc_filt.svg_filter_policy, SvgFilterPolicy::StrictReject);
    assert!(sc_filt.conformance_certified);
    assert!(
        sc_filt
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::UnsupportedPixelFilter),
        "<feGaussianBlur> must emit VuxWarningCode::UnsupportedPixelFilter"
    );
    assert!(
        !sc_filt
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::AnalyticalFilterApproximation),
        "StrictReject must not silently emit AnalyticalFilterApproximation"
    );
    let blur_rect_id = sc_filt.dom.get_by_html_id("blurred").unwrap().id;
    let blur_prim = sc_filt
        .primitives
        .iter()
        .find(|p| p.dom_node_id == blur_rect_id.0)
        .expect("filtered rect still compiles analytically");
    assert!(
        blur_prim.material.sdf_feather.abs() < 1e-12,
        "StrictReject default must keep sdf_feather == 0.0 (got {})",
        blur_prim.material.sdf_feather
    );

    // Opt-in non-certified AnalyticalSdfFallback carries bounded stdDeviation=4.0!
    let sc_fallback = compile_html_to_scene_with_options(
        filter_svg,
        vp,
        0.0,
        CompileOptions {
            svg_filter_policy: SvgFilterPolicy::AnalyticalSdfFallback,
            ..CompileOptions::default()
        },
    )
    .unwrap();
    assert!(!sc_fallback.conformance_certified);
    assert!(
        sc_fallback
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::AnalyticalFilterApproximation)
    );
    assert!(
        sc_fallback
            .host_capabilities
            .iter()
            .any(|c| c.kind == HostCapabilityKind::PixelFilterFallback)
    );
    let fb_prim = sc_fallback
        .primitives
        .iter()
        .find(|p| p.dom_node_id == blur_rect_id.0)
        .unwrap();
    assert!(
        (fb_prim.material.sdf_feather - 4.0).abs() < 1e-12,
        "AnalyticalSdfFallback should carry bounded stdDeviation=4.0"
    );

    // Standalone direct <svg><feGaussianBlur/></svg> also emits UnsupportedPixelFilter!
    let standalone_fe = compile_html_to_scene("<svg><feGaussianBlur/></svg>", vp, 0.0).unwrap();
    assert!(
        standalone_fe
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::UnsupportedPixelFilter)
    );
}

// ============================================================================
// 7. ALL 28 MathML Core Elements + Quadratic Formula (+Y UP) (T-MATH-01..28)
// ============================================================================

#[test]
fn test_w5_mathml_all_28_core_elements_and_quadratic_formula_y_up() {
    let vp = default_vp();

    // Part A: Full Quadratic Formula proving exact +Y UP fraction bar, radical sign, & superscripts!
    let quad_html = r#"
        <math id="quad" display="block">
            <mi>x</mi>
            <mo>=</mo>
            <mfrac id="q-frac">
                <mrow id="q-num">
                    <mo>-</mo>
                    <mi id="q-b1">b</mi>
                    <mo>±</mo>
                    <msqrt id="q-sqrt">
                        <mrow>
                            <msup id="q-b2"><mi id="q-base">b</mi><mn id="q-exp">2</mn></msup>
                            <mo>-</mo>
                            <mn>4</mn><mi>a</mi><mi>c</mi>
                        </mrow>
                    </msqrt>
                </mrow>
                <mrow id="q-den"><mn id="q-2">2</mn><mi>a</mi></mrow>
            </mfrac>
        </math>
    "#;
    let q_scene = compile_html_to_scene(quad_html, vp, 0.0).unwrap();

    // 1. Fraction bar capsule emitted for <mfrac>
    let frac_id = q_scene.dom.get_by_html_id("q-frac").unwrap().id;
    let bar_prim = q_scene
        .primitives
        .iter()
        .find(|p| p.dom_node_id == frac_id.0 && matches!(p.geom, PrimitiveGeom::Capsule { .. }))
        .expect("<mfrac> must emit analytical horizontal fraction bar Capsule");
    let y_bar = match bar_prim.geom {
        PrimitiveGeom::Capsule { a, b, .. } => {
            assert!(b.x > a.x, "Fraction bar must span horizontally");
            assert!(abs_f64(a.y - b.y) < 1e-12, "Fraction bar must be horizontal");
            a.y
        }
        _ => unreachable!(),
    };

    // 2. Exact +Y UP check: Numerator strictly ABOVE y_bar, Denominator strictly BELOW y_bar!
    let b1_id = q_scene.dom.get_by_html_id("q-b1").unwrap().id;
    let den2_id = q_scene.dom.get_by_html_id("q-2").unwrap().id;
    let num_run = q_scene
        .glyph_runs
        .iter()
        .find(|r| r.dom_node_id == b1_id.0)
        .expect("numerator glyph run");
    let den_run = q_scene
        .glyph_runs
        .iter()
        .find(|r| r.dom_node_id == den2_id.0)
        .expect("denominator glyph run");
    let y_num = num_run.transform.m[1][3];
    let y_den = den_run.transform.m[1][3];
    assert!(
        y_num > y_bar && y_bar > y_den,
        "Right-handed +Y UP violated on <mfrac>: y_num={y_num}, y_bar={y_bar}, y_den={y_den}"
    );

    // 3. Radical sign: 4 analytical Capsule segments (hook + valley + upstroke + horizontal overbar)
    let sqrt_id = q_scene.dom.get_by_html_id("q-sqrt").unwrap().id;
    let sqrt_prims: Vec<_> = q_scene
        .primitives
        .iter()
        .filter(|p| p.dom_node_id == sqrt_id.0 && matches!(p.geom, PrimitiveGeom::Capsule { .. }))
        .collect();
    assert_eq!(
        sqrt_prims.len(),
        4,
        "<msqrt> must emit 4 analytical radical sign + vinculum segments"
    );

    // 4. Superscript: `2` placed strictly ABOVE base `b` (+Y UP) with smaller font scale!
    // And single-char <mi> uses italic slant (> 0.2) while <mn> is upright (slant == 0.0)!
    let base_id = q_scene.dom.get_by_html_id("q-base").unwrap().id;
    let exp_id = q_scene.dom.get_by_html_id("q-exp").unwrap().id;
    let base_run = q_scene
        .glyph_runs
        .iter()
        .find(|r| r.dom_node_id == base_id.0)
        .expect("base b run");
    let exp_run = q_scene
        .glyph_runs
        .iter()
        .find(|r| r.dom_node_id == exp_id.0)
        .expect("exponent 2 run");
    assert!(
        exp_run.transform.m[1][3] > base_run.transform.m[1][3],
        "Superscript Y ({}) must be strictly above base Y ({}) in +Y UP",
        exp_run.transform.m[1][3],
        base_run.transform.m[1][3]
    );
    assert!(exp_run.style.size_em < base_run.style.size_em);
    assert!(base_run.style.slant_rad > 0.2, "Single-char <mi> must be italic");
    assert_eq!(exp_run.style.slant_rad, 0.0, "<mn> must be upright");

    // Part B: Exhaustive coverage of ALL 28 MathCoreTag variants + <maction> + stretchy <mo> + <mphantom>!
    let all_28_math_html = r##"
        <math display="block">
            <mrow>
                <mo stretchy="true">(</mo>
                <mfrac><mi>a</mi><mn>2</mn></mfrac>
                <mo stretchy="true">)</mo>
            </mrow>
            <mtext>and</mtext>
            <mspace width="12px" height="8px"/>
            <ms>lit</ms>
            <msqrt><mi>x</mi></msqrt>
            <mroot><mi>y</mi><mn>3</mn></mroot>
            <mstyle mathcolor="#00ffcc" displaystyle="true" scriptlevel="+1">
                <msub><mi>x</mi><mn>0</mn></msub>
                <msup><mi>y</mi><mn>2</mn></msup>
                <msubsup><mi>z</mi><mi>i</mi><mi>k</mi></msubsup>
            </mstyle>
            <munder><mo>lim</mo><mrow><mi>n</mi><mo>→</mo><mo>∞</mo></mrow></munder>
            <mover><mi>v</mi><mo>→</mo></mover>
            <munderover><mo>∑</mo><mrow><mi>i</mi><mo>=</mo><mn>0</mn></mrow><mi>N</mi></munderover>
            <mmultiscripts>
                <mi>F</mi>
                <mn>1</mn><mn>2</mn>
                <mprescripts/>
                <mn>3</mn><mn>4</mn>
            </mmultiscripts>
            <merror id="m-err"><mi>err</mi></merror>
            <mpadded width="+10px" lspace="4px" voffset="2px"><mi>p</mi></mpadded>
            <mtable frame="solid">
                <mtr><mtd><mn>1</mn></mtd><mtd><mn>0</mn></mtd></mtr>
                <mtr><mtd><mn>0</mn></mtd><mtd><mn>1</mn></mtd></mtr>
            </mtable>
            <semantics id="m-sem">
                <mi>α</mi>
                <annotation encoding="application/x-tex">\alpha</annotation>
            </semantics>
            <maction><mi>act</mi></maction>
            <mphantom><mi>INVISIBLE_PHANTOM</mi></mphantom>
            <math><mi>nested</mi></math>
        </math>
    "##;
    let sc28 = compile_html_to_scene(all_28_math_html, vp, 0.0).unwrap();

    let mut seen_math_tags: BTreeSet<MathCoreTag> = BTreeSet::new();
    for rec in &sc28.semantic_nodes {
        if let VuxElementKind::Math(mt) = rec.kind {
            seen_math_tags.insert(mt);
        }
    }
    for &tag in &MathCoreTag::ALL {
        assert!(
            seen_math_tags.contains(&tag),
            "Missing MathCoreTag::{tag:?} in compiled semantic AST!"
        );
    }
    assert_eq!(seen_math_tags.len(), MATH_CORE_TAG_COUNT);

    // Stretchy parentheses emitted analytical CubicBezier splines
    assert!(
        sc28.primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::CubicBezier(_))),
        "Stretchy <mo>(</mo> must emit analytical CubicBezier3 splines"
    );

    // <merror> emitted red-accented ExtrudedRoundedRect error frame
    let err_id = sc28.dom.get_by_html_id("m-err").unwrap().id;
    assert!(
        sc28.primitives
            .iter()
            .any(|p| p.dom_node_id == err_id.0 && matches!(p.geom, PrimitiveGeom::ExtrudedRoundedRect { .. })),
        "<merror> must emit analytical error frame slab"
    );

    // <mphantom> suppresses glyph emission while advancing layout width!
    let all_text = collect_glyph_string(&sc28);
    assert!(
        !all_text.contains("INVISIBLE_PHANTOM"),
        "<mphantom> leaked glyphs into positioned_glyphs!"
    );
    assert!(
        !all_text.contains("\\alpha"),
        "<annotation> TeX string must remain non-visual metadata, not rendered glyphs!"
    );

    // Verify <mphantom> advances horizontal layout box compared to absent phantom!
    let with_ph = compile_html_to_scene(
        "<math><mi>a</mi><mphantom><mi>WWWW</mi></mphantom><mi id=\"after\">c</mi></math>",
        vp,
        0.0,
    )
    .unwrap();
    let without_ph =
        compile_html_to_scene("<math><mi>a</mi><mi id=\"after\">c</mi></math>", vp, 0.0).unwrap();
    let x_with = with_ph
        .glyph_runs
        .iter()
        .find(|r| r.dom_node_id == with_ph.dom.get_by_html_id("after").unwrap().id.0)
        .unwrap()
        .transform
        .m[0][3];
    let x_without = without_ph
        .glyph_runs
        .iter()
        .find(|r| r.dom_node_id == without_ph.dom.get_by_html_id("after").unwrap().id.0)
        .unwrap()
        .transform
        .m[0][3];
    assert!(
        x_with > x_without + 10.0,
        "<mphantom> must advance layout X ({x_with} vs {x_without}) while emitting 0 primitives"
    );
    assert_eq!(with_ph.glyph_runs.len(), 2); // Only `a` and `c`!
}

// ============================================================================
// 8. MathML Negative Controls: Arity Guards & Massive columnspan Bomb
// ============================================================================

#[test]
fn test_w5_mathml_negative_controls_arity_guards_and_columnspan_bomb() {
    let vp = default_vp();

    // <mfrac> with 0, 1, and 3 children must NEVER panic, emit diagnostics, and emit 0 bogus bars!
    for (arity, markup) in [
        (0, "<math><mfrac id=\"f\"></mfrac></math>"),
        (1, "<math><mfrac id=\"f\"><mi>a</mi></mfrac></math>"),
        (
            3,
            "<math><mfrac id=\"f\"><mi>a</mi><mi>b</mi><mi>c</mi></mfrac></math>",
        ),
    ] {
        let sc = compile_html_to_scene(markup, vp, 0.0).unwrap();
        let fid = sc.dom.get_by_html_id("f").unwrap().id;
        assert!(
            sc.diagnostics
                .iter()
                .any(|d| d.node_id == fid.0 && (d.metric_a - arity as f64).abs() < 1e-9),
            "<mfrac> arity {arity} must emit diagnostic"
        );
        let f_sem = sc
            .semantic_nodes
            .iter()
            .find(|r| r.node_id == fid)
            .expect("<mfrac> semantic record");
        assert!(f_sem.attributes.contains_key("vux-math-arity-warning"));
        // Zero bogus fraction bar emitted when arity != 2
        assert!(
            !sc.primitives
                .iter()
                .any(|p| p.dom_node_id == fid.0 && matches!(p.geom, PrimitiveGeom::Capsule { .. }))
        );
    }

    // <mroot> missing index degrades safely to <msqrt> radical sign with diagnostic & 0 panics
    let bad_mroot =
        compile_html_to_scene("<math><mroot id=\"mr\"><mi>x</mi></mroot></math>", vp, 0.0)
            .unwrap();
    let mr_id = bad_mroot.dom.get_by_html_id("mr").unwrap().id;
    assert!(bad_mroot.diagnostics.iter().any(|d| d.node_id == mr_id.0));
    assert_eq!(
        bad_mroot
            .primitives
            .iter()
            .filter(|p| p.dom_node_id == mr_id.0)
            .count(),
        4
    );

    // Massive columnspan / rowspan bomb (999999) clamped cleanly to MAX_TABLE_SPAN (1000), 0 OOM!
    let span_bomb = r#"
        <math>
            <mtable>
                <mtr>
                    <mtd id="bomb-cell" columnspan="999999" rowspan="999999"><mn>42</mn></mtd>
                </mtr>
            </mtable>
        </math>
    "#;
    let sc_bomb = compile_html_to_scene(span_bomb, vp, 0.0).unwrap();
    let cell_id = sc_bomb.dom.get_by_html_id("bomb-cell").unwrap().id;
    assert!(
        sc_bomb
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::DepthCapExceeded && d.node_id == cell_id.0)
    );
    let cell_sem = sc_bomb
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == cell_id)
        .expect("bomb cell semantic record");
    assert_eq!(
        cell_sem.attributes.get("vux-math-columnspan").map(String::as_str),
        Some(format!("{MAX_TABLE_SPAN}").as_str())
    );
    assert_eq!(
        cell_sem.attributes.get("vux-math-rowspan").map(String::as_str),
        Some(format!("{MAX_TABLE_SPAN}").as_str())
    );
}

// ============================================================================
// 9. Bit-Exact Determinism & Degenerate Viewport Boundaries (0x0, 1x1)
// ============================================================================

#[test]
fn test_w5_determinism_and_degenerate_viewport_boundaries() {
    let mega_html = r##"
        <details open draggable="true">
            <summary commandfor="m-dlg" command="show-modal">Toggle Formula</summary>
            <svg width="240" height="120" viewBox="0 0 240 120">
                <defs>
                    <linearGradient id="g"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient>
                </defs>
                <ellipse cx="60" cy="60" rx="40" ry="20" fill="url(#g)"/>
                <path d="M120 20 Q160 100 220 20 Z" fill="#0f8"/>
                <text x="10" y="110">Det3D</text>
            </svg>
            <math display="block">
                <mfrac><msqrt><msup><mi>x</mi><mn>2</mn></msup></msqrt><mn>2</mn></mfrac>
            </math>
        </details>
        <dialog id="m-dlg" open><p>Deterministic Modal</p></dialog>
    "##;

    let vp = default_vp();
    let s1 = compile_html_to_scene(mega_html, vp, 0.125).unwrap();
    let s2 = compile_html_to_scene(mega_html, vp, 0.125).unwrap();

    assert_eq!(s1.primitives, s2.primitives);
    assert_eq!(s1.top_layer_primitives, s2.top_layer_primitives);
    assert_eq!(s1.gradient_stops, s2.gradient_stops);
    assert_eq!(s1.contour_segs, s2.contour_segs);
    assert_eq!(s1.pattern_prims, s2.pattern_prims);
    assert_eq!(s1.clip_contours, s2.clip_contours);
    assert_eq!(s1.positioned_glyphs, s2.positioned_glyphs);
    assert_eq!(s1.glyph_runs, s2.glyph_runs);
    assert_eq!(s1.dynamic_slabs, s2.dynamic_slabs);
    assert_eq!(s1.semantic_nodes, s2.semantic_nodes);
    assert_eq!(s1.aria_tree.to_json(), s2.aria_tree.to_json());

    // Degenerate viewports 0x0 and 1x1 must complete cleanly with zero panics and zero NaNs!
    for deg_vp in [Viewport::new(0, 0, 1.0, 8), Viewport::new(1, 1, 1.0, 8)] {
        let sc = compile_html_to_scene(mega_html, deg_vp, 0.25).unwrap();
        assert!(sc.aria_tree.validate().is_ok());
        for p in sc.primitives.iter().chain(sc.top_layer_primitives.iter()) {
            assert!(p.aabb.min.is_finite() && p.aabb.max.is_finite());
        }
    }
}


// ============================================================================
// 10. Adversarial SVG Polarity, Exact Rational Arc & Sibling <use>/<symbol>
// ============================================================================

#[test]
fn test_w5_svg_y_up_polarity_exact_rational_arc_and_sibling_symbol_instances() {
    let vp = default_vp();

    // 1. SVG (+Y DOWN) -> VectorUX world (+Y UP) flip & sibling <use>/<symbol> sizing
    let html = r##"
        <svg width="400" height="200" viewBox="0 0 400 200">
            <defs>
                <symbol id="badge" viewBox="0 0 40 40">
                    <circle id="sym-dot" cx="20" cy="20" r="15" fill="#00ff88"/>
                </symbol>
            </defs>
            <circle id="c-top" cx="50" cy="20" r="10" fill="#ff0000"/>
            <circle id="c-bot" cx="50" cy="180" r="10" fill="#0000ff"/>
            <use href="#badge" x="200" y="50" width="40" height="40"/>
            <use href="#badge" x="250" y="50" width="40" height="40"/>
        </svg>
    "##;
    let sc = compile_html_to_scene(html, vp, 0.0).unwrap();
    let top_id = sc.dom.get_by_html_id("c-top").unwrap().id;
    let bot_id = sc.dom.get_by_html_id("c-bot").unwrap().id;
    let sym_dot_id = sc.dom.get_by_html_id("sym-dot").unwrap().id;

    let top_c = sc
        .primitives
        .iter()
        .find_map(|p| match p.geom {
            PrimitiveGeom::Sphere { center, .. } if p.dom_node_id == top_id.0 => Some(center),
            _ => None,
        })
        .expect("top circle sphere");
    let bot_c = sc
        .primitives
        .iter()
        .find_map(|p| match p.geom {
            PrimitiveGeom::Sphere { center, .. } if p.dom_node_id == bot_id.0 => Some(center),
            _ => None,
        })
        .expect("bot circle sphere");
    assert!(
        top_c.y > bot_c.y + 100.0,
        "SVG top (y=20) must map strictly ABOVE SVG bottom (y=180) in +Y UP: top={}, bot={}",
        top_c.y,
        bot_c.y
    );

    // Two sibling <use> instances of #badge must emit TWO circles at exact +50 X offset & r=15!
    let sym_circles: Vec<(vux_math::Vec3, f64)> = sc
        .primitives
        .iter()
        .filter_map(|p| match p.geom {
            PrimitiveGeom::Sphere { center, radius } if p.dom_node_id == sym_dot_id.0 => {
                Some((center, radius))
            }
            _ => None,
        })
        .collect();
    assert_eq!(sym_circles.len(), 2, "Sibling <use> must emit 2 symbol instances");
    assert!((sym_circles[0].1 - 15.0).abs() < 1e-9, "Symbol radius scaled by <use width=40> must be 15.0, got {}", sym_circles[0].1);
    assert!((sym_circles[1].1 - 15.0).abs() < 1e-9);
    assert!(
        ((sym_circles[1].0.x - sym_circles[0].0.x) - 50.0).abs() < 1e-9,
        "Second <use> must sit exactly +50.0 right of first"
    );

    // 2. Exact W3C F.6.5 rational conic arc precision check: 90 deg arc on circle centered at (50,50), R=50!
    let (segs, _) = parse_svg_path_d("M 100 50 A 50 50 0 0 1 50 100");
    assert_eq!(segs.len(), 1);
    match segs[0] {
        SvgPathSegment::RationalArc { p0, p1, p2, w1, .. } => {
            let arc = vux_math::RationalConicArc3::new(
                vux_math::Vec3::new(p0.x, p0.y, 0.0),
                vux_math::Vec3::new(p1.x, p1.y, 0.0),
                vux_math::Vec3::new(p2.x, p2.y, 0.0),
                1.0,
                w1,
                1.0,
            );
            for &t in &[0.0, 0.25, 0.5, 0.75, 1.0] {
                let pt = arc.evaluate(t).unwrap();
                let dist = vux_math::hypot_f64(pt.x - 50.0, pt.y - 50.0);
                assert!(
                    (dist - 50.0).abs() < 1e-12,
                    "Exact RationalArc drifted from circle radius 50.0 at t={t}: dist={dist}"
                );
            }
        }
        other => panic!("Expected exact RationalArc, got {other:?}"),
    }
}

// ============================================================================
// 11. Adversarial MathML +Y UP Geometric Positioning & Clearance Audit
// ============================================================================

#[test]
fn test_w5_mathml_geometric_y_up_layout_for_scripts_limits_mroot_multiscripts_and_mtable() {
    let vp = default_vp();
    let html = r#"
        <math display="block">
            <msub><mi id="sb-base">x</mi><mn id="sb-sub">0</mn></msub>
            <msubsup><mi id="ss-base">z</mi><mi id="ss-sub">i</mi><mi id="ss-sup">k</mi></msubsup>
            <munderover><mo id="uo-base">∑</mo><mn id="uo-under">0</mn><mi id="uo-over">N</mi></munderover>
            <mroot><mi id="mr-base">y</mi><mn id="mr-idx">3</mn></mroot>
            <mmultiscripts>
                <mi id="mm-base">F</mi>
                <mn id="mm-post-sub">1</mn><mn id="mm-post-sup">2</mn>
                <mprescripts/>
                <mn id="mm-pre-sub">3</mn><mn id="mm-pre-sup">4</mn>
            </mmultiscripts>
            <mtable>
                <mtr><mtd><mn id="m00">1</mn></mtd><mtd><mn id="m01">2</mn></mtd></mtr>
                <mtr><mtd><mn id="m10">3</mn></mtd><mtd><mn id="m11">4</mn></mtd></mtr>
            </mtable>
        </math>
    "#;
    let sc = compile_html_to_scene(html, vp, 0.0).unwrap();

    let run_xy = |html_id: &str| -> (f64, f64) {
        let nid = sc.dom.get_by_html_id(html_id).unwrap().id;
        let run = sc
            .glyph_runs
            .iter()
            .find(|r| r.dom_node_id == nid.0)
            .unwrap_or_else(|| panic!("Missing glyph run for #{html_id}"));
        (run.transform.m[0][3], run.transform.m[1][3])
    };

    // 1. <msub>: subscript strictly below baseline & to the right of base
    let (sb_bx, sb_by) = run_xy("sb-base");
    let (sb_sx, sb_sy) = run_xy("sb-sub");
    assert!(sb_sy < sb_by && sb_sx >= sb_bx, "<msub> placement failed");

    // 2. <msubsup>: sup strictly above base, sub strictly below base, non-overlapping!
    let (_, ss_by) = run_xy("ss-base");
    let (_, ss_sub_y) = run_xy("ss-sub");
    let (_, ss_sup_y) = run_xy("ss-sup");
    assert!(
        ss_sup_y > ss_by && ss_by > ss_sub_y,
        "<msubsup> +Y UP ordering failed: sup={ss_sup_y}, base={ss_by}, sub={ss_sub_y}"
    );
    assert!(
        ss_sup_y - ss_sub_y > 8.0,
        "<msubsup> sub/sup clearance too tight: delta={}",
        ss_sup_y - ss_sub_y
    );

    // 3. <munderover>: overscript above base, underscript below base
    let (_, uo_by) = run_xy("uo-base");
    let (_, uo_uy) = run_xy("uo-under");
    let (_, uo_oy) = run_xy("uo-over");
    assert!(
        uo_oy > uo_by && uo_by > uo_uy,
        "<munderover> +Y UP failed: over={uo_oy}, base={uo_by}, under={uo_uy}"
    );

    // 4. <mroot>: index '3' strictly upper-left of radicand 'y' in +Y UP!
    let (mr_bx, mr_by) = run_xy("mr-base");
    let (mr_ix, mr_iy) = run_xy("mr-idx");
    assert!(
        mr_ix < mr_bx && mr_iy > mr_by,
        "<mroot> index must sit upper-left of radicand: idx=({mr_ix},{mr_iy}), base=({mr_bx},{mr_by})"
    );

    // 5. <mmultiscripts>: pre-scripts strictly LEFT of base, post-scripts strictly RIGHT of base!
    let (mm_bx, _) = run_xy("mm-base");
    let (pre_sub_x, pre_sub_y) = run_xy("mm-pre-sub");
    let (pre_sup_x, pre_sup_y) = run_xy("mm-pre-sup");
    let (post_sub_x, post_sub_y) = run_xy("mm-post-sub");
    let (post_sup_x, post_sup_y) = run_xy("mm-post-sup");
    assert!(pre_sub_x < mm_bx && pre_sup_x < mm_bx, "Pre-scripts must sit LEFT of base");
    assert!(post_sub_x > mm_bx && post_sup_x > mm_bx, "Post-scripts must sit RIGHT of base");
    assert!(pre_sup_y > pre_sub_y && post_sup_y > post_sub_y);

    // 6. <mtable>: 2x2 matrix aligned in rows (+Y UP: row 0 above row 1) and columns (col 0 left of col 1)!
    let (x00, y00) = run_xy("m00");
    let (x01, y01) = run_xy("m01");
    let (x10, y10) = run_xy("m10");
    let (x11, y11) = run_xy("m11");
    assert!((y00 - y01).abs() < 1e-6, "Row 0 cells must share baseline");
    assert!((y10 - y11).abs() < 1e-6, "Row 1 cells must share baseline");
    assert!(y00 > y10, "Row 0 must sit strictly ABOVE Row 1 in +Y UP: {y00} vs {y10}");
    assert!(x00 < x01 && x10 < x11, "Column 0 must sit strictly LEFT of Column 1");
    assert!((x00 - x10).abs() < 2.0, "Column 0 cells must align vertically");
    assert!((x01 - x11).abs() < 2.0, "Column 1 cells must align vertically");
}

// ============================================================================
// 12. Strictly Iterative Depth-1000 SVG & MathML Stack-Overflow Immunity
// ============================================================================

#[test]
fn test_w5_deep_iterative_nesting_svg_and_mathml_zero_stack_overflow() {
    let vp = default_vp();
    let depth = 1_000usize;

    let mut deep_svg = String::from("<svg width=\"200\" height=\"200\" viewBox=\"0 0 200 200\">");
    for _ in 0..depth {
        deep_svg.push_str("<g>");
    }
    deep_svg.push_str("<circle cx=\"50\" cy=\"50\" r=\"10\" fill=\"#00ffaa\"/>");
    for _ in 0..depth {
        deep_svg.push_str("</g>");
    }
    deep_svg.push_str("</svg>");
    let sc_svg = compile_html_to_scene(&deep_svg, vp, 0.0).unwrap();
    assert!(
        sc_svg
            .primitives
            .iter()
            .any(|p| matches!(p.geom, PrimitiveGeom::Sphere { .. })),
        "Deeply nested SVG leaf circle must compile iteratively without stack overflow"
    );

    let mut deep_math = String::from("<math display=\"block\">");
    for _ in 0..depth {
        deep_math.push_str("<mrow>");
    }
    deep_math.push_str("<mi>x</mi>");
    for _ in 0..depth {
        deep_math.push_str("</mrow>");
    }
    deep_math.push_str("</math>");
    let sc_math = compile_html_to_scene(&deep_math, vp, 0.0).unwrap();
    assert!(
        collect_glyph_string(&sc_math).contains('x'),
        "Deeply nested MathML leaf <mi>x</mi> must compile iteratively without stack overflow"
    );
}
