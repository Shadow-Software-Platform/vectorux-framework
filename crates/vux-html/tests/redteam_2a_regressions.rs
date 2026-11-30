//! Exhaustive regression suite for ALL 14 Phase 5 Wave 2A red-team defects
//! (`DEF-RT-2A-01` through `DEF-RT-2A-14`) in `crates/vux-html`.
//!
//! Every test asserts the exact adversarial counterexample(s) reported by the red-team audit
//! end-to-end through `compile_html_to_scene` (zero bypasses) plus boundary edge cases.

use vux_html::w1_document_meta::DIAG_INVALID_CUSTOM_ELEMENT_NAME;
use vux_html::*;
use vux_math::{
    Aabb3D, Mat3, OklchColor, PI, PrimitiveGeom, RenderPrimitive, Transform3D, Vec3, Viewport,
    VuxWarningCode,
};

fn default_vp() -> Viewport {
    Viewport::new(1280, 720, 1.0, 8)
}

fn assert_scene_strictly_finite(scene: &SceneIr) {
    for (i, b) in scene.layout_boxes.iter().enumerate() {
        assert!(
            b.x.is_finite()
                && b.y.is_finite()
                && b.z.is_finite()
                && b.width.is_finite()
                && b.height.is_finite()
                && b.depth.is_finite()
                && b.content_rect.iter().all(|v| v.is_finite()),
            "non-finite LayoutBox3D at node {i}: {b:?}"
        );
    }
    for (i, p) in scene
        .primitives
        .iter()
        .chain(scene.top_layer_primitives.iter())
        .enumerate()
    {
        assert!(
            p.aabb.min.is_finite() && p.aabb.max.is_finite() && p.transform.is_finite(),
            "non-finite RenderPrimitive at index {i}: aabb={:?}",
            p.aabb
        );
    }
    assert!(
        scene.aria_tree.validate().is_ok(),
        "VuxAriaTree validation failed: {:?}",
        scene.aria_tree.validate()
    );
}

fn sem_by_id<'a>(scene: &'a SceneIr, html_id: &str) -> &'a SemanticElementRecord {
    let nid = scene
        .dom
        .get_by_html_id(html_id)
        .unwrap_or_else(|| panic!("missing DOM id #{html_id}"))
        .id;
    scene
        .semantic_nodes
        .iter()
        .find(|r| r.node_id == nid)
        .unwrap_or_else(|| panic!("missing SemanticElementRecord for #{html_id}"))
}

fn aria_by_id<'a>(scene: &'a SceneIr, html_id: &str) -> Option<&'a VuxAriaNode> {
    let nid = scene.dom.get_by_html_id(html_id)?.id;
    scene.aria_tree.nodes.iter().find(|n| n.dom_node_id == nid)
}

// ============================================================================
// DEF-RT-2A-01: Video `.expect()` panic & overflowing grid `row_h` / `font_size * line_height`
// ============================================================================

#[test]
fn def_rt_2a_01_video_bad_hex_and_extreme_grid_font_size_zero_panic() {
    let html = r#"<div style="display:grid; font-size:1e308px; line-height:10;"><video data-vux-vid="bad" style="height:0px;"></video></div>"#;
    let scene = compile_html_to_scene(html, default_vp(), 0.25)
        .expect("extreme grid font-size + corrupt video hex must compile without panic");
    assert_scene_strictly_finite(&scene);
    assert!(
        scene
            .diagnostics
            .iter()
            .any(|d| d.code == VuxWarningCode::IncompressibleEntropyFloor),
        "corrupt data-vux-vid must still record fallback diagnostic"
    );

    // Direct layout3d defense-in-depth with manually crafted extreme ComputedStyle3D
    let dom = parse_html(r#"<div style="display:grid"><div></div></div>"#).unwrap();
    let mut styles = compute_styles(&dom, &mut Vec::new());
    for s in &mut styles {
        s.font_size = 1.0e308;
        s.line_height = 10.0;
    }
    let boxes = compute_layout_3d(&dom, &styles, default_vp());
    for b in &boxes {
        assert!(b.x.is_finite() && b.y.is_finite() && b.width.is_finite() && b.height.is_finite());
    }
}

// ============================================================================
// DEF-RT-2A-02: Integer overflow panics in date/datetime-local/calendar/FenwickTree
// ============================================================================

#[test]
fn def_rt_2a_02_calendar_and_fenwick_integer_overflow_zero_panic() {
    let html = r#"
        <form>
            <input id="d_max" type="date" value="2147483647-12-31">
            <input id="dt_max" type="datetime-local" value="2147483647-12-31T23:59:59">
            <input id="w_max" type="week" value="2147483647-W52">
        </form>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0)
        .expect("max i32 dates must compile without integer overflow panic");
    assert_scene_strictly_finite(&scene);

    // Boundary calendar helper checks
    assert_eq!(date_to_iso_week(i32::MAX, 12, 31), None);
    let _ = date_to_iso_week(i32::MIN, 1, 1);
    let _ = iso_week_to_monday(i32::MIN, 1);
    let _ = iso_week_to_monday(i32::MAX, 52);

    let max_civil = days_to_civil(i64::MAX);
    assert_eq!(
        max_civil,
        IsoDate {
            year: i32::MAX,
            month: 12,
            day: 31
        }
    );
    let min_civil = days_to_civil(i64::MIN);
    assert_eq!(
        min_civil,
        IsoDate {
            year: i32::MIN,
            month: 1,
            day: 1
        }
    );
    assert!(month_calendar_grid(i32::MAX, 12).is_some());
    assert!(month_calendar_grid(i32::MIN, 1).is_some());

    // FenwickTree extreme index & scroll checks
    let ft_empty = FenwickTree::new(4);
    assert_eq!(ft_empty.prefix_sum(usize::MAX), 0.0);
    let ft = FenwickTree::from_heights(&[10.0, 20.0, 30.0, 40.0]).unwrap();
    assert!((ft.prefix_sum(usize::MAX) - 100.0).abs() <= 1e-9);
    let (s, e) = ft.visible_row_range(1.0e308, 1.0e308);
    assert!(s <= e && e <= ft.len());
}

// ============================================================================
// DEF-RT-2A-03: Visibility / inertness / closed-container / disabled / tabindex="-1" focus & ARIA guards
// ============================================================================

#[test]
fn def_rt_2a_03_hidden_inert_closed_details_disabled_fieldset_noscript_tabindex_neg_excluded() {
    let html = r#"
        <main>
            <button id="live_ok">Live</button>

            <details id="det_closed">
                <summary id="sum1">Toggle</summary>
                <input id="hidden_in" type="text">
                <button id="hidden_btn">Hidden</button>
                <a id="hidden_link" href="https://example.com">L</a>
            </details>

            <button id="b_hid" hidden>BH</button>
            <button id="b_dn" style="display:none">BDN</button>
            <input id="i_hid" hidden>
            <input id="i_dn" style="display:none">
            <div style="display:none"><button id="dn_child">Child</button></div>
            <div hidden><input id="hid_child"></div>
            <select id="sel_hid" hidden><option>A</option></select>
            <textarea id="ta_dn" style="display:none">T</textarea>
            <a id="a_dn" href="https://example.com" style="display:none">Link</a>
            <iframe id="if_dn" style="display:none"></iframe>

            <fieldset id="fs_dis" disabled>
                <legend><input id="leg1_in" type="text" value="Exempt"></legend>
                <input id="dis_in" type="text">
                <button id="dis_btn">DisBtn</button>
                <legend><input id="leg2_in" type="text" value="Disabled2"></legend>
            </fieldset>

            <div inert><button id="inert_btn">Inert</button></div>
            <div style="visibility:hidden"><button id="vis_hid_btn">VisHid</button></div>
            <noscript><button id="noscript_btn">NoScript</button></noscript>
            <div popover><button id="closed_pop_btn">ClosedPop</button></div>
            <template><button id="tpl_btn">TplBtn</button></template>
            <div contenteditable="false" id="ce_false">NotEditable</div>

            <a id="a_neg" href="https://example.com" tabindex="-1">NegA</a>
            <button id="b_neg" tabindex="-1">NegB</button>
            <input id="i_neg" tabindex="-1">
            <details open><summary id="s_neg" tabindex="-1">NegS</summary></details>
        </main>
    "#;

    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    assert_scene_strictly_finite(&scene);
    assert_eq!(scene.focus_order, scene.aria_tree.focus_order);

    // Must BE focusable:
    for ok_id in ["live_ok", "sum1", "leg1_in"] {
        let nid = scene.dom.get_by_html_id(ok_id).unwrap().id;
        assert!(
            scene.focus_order.contains(&nid),
            "expected #{ok_id} to be in focus_order"
        );
        let aria = aria_by_id(&scene, ok_id).unwrap_or_else(|| panic!("missing ARIA for #{ok_id}"));
        assert!(aria.states.focusable && !aria.states.disabled);
    }

    // Must NOT be in focus_order AND must NOT be in VuxAriaTree::nodes:
    let excluded_from_both = [
        "hidden_in",
        "hidden_btn",
        "hidden_link",
        "b_hid",
        "b_dn",
        "i_hid",
        "i_dn",
        "dn_child",
        "hid_child",
        "sel_hid",
        "ta_dn",
        "a_dn",
        "if_dn",
        "inert_btn",
        "vis_hid_btn",
        "noscript_btn",
        "closed_pop_btn",
    ];
    for bad_id in excluded_from_both {
        let nid = scene
            .dom
            .get_by_html_id(bad_id)
            .unwrap_or_else(|| panic!("expected DOM node #{bad_id}"))
            .id;
        assert!(
            !scene.focus_order.contains(&nid),
            "#{bad_id} MUST NOT leak into SceneIr::focus_order!"
        );
        assert!(
            !scene.aria_tree.focus_order.contains(&nid),
            "#{bad_id} MUST NOT leak into VuxAriaTree::focus_order!"
        );
        assert!(
            aria_by_id(&scene, bad_id).is_none(),
            "#{bad_id} MUST NOT leak into VuxAriaTree::nodes!"
        );
    }

    // `<template>` child wasn't even registered in id_index (DEF-RT-2A-05); verify zero ARIA/focus leak by DOM scan
    assert!(scene.dom.get_by_html_id("tpl_btn").is_none());
    for node in &scene.dom.nodes {
        if node.attr("id") == Some("tpl_btn") {
            assert!(!scene.focus_order.contains(&node.id));
            assert!(scene.aria_tree.nodes.iter().all(|a| a.dom_node_id != node.id));
        }
    }

    // `<fieldset disabled>` controls: present in ARIA as disabled + non-focusable, excluded from focus_order
    for dis_id in ["dis_in", "dis_btn", "leg2_in"] {
        let nid = scene.dom.get_by_html_id(dis_id).unwrap().id;
        assert!(
            !scene.focus_order.contains(&nid),
            "disabled fieldset control #{dis_id} MUST NOT be in focus_order!"
        );
        let aria = aria_by_id(&scene, dis_id).unwrap_or_else(|| panic!("missing ARIA for #{dis_id}"));
        assert!(aria.states.disabled, "#{dis_id} must have aria_disabled=true");
        assert!(!aria.states.focusable, "#{dis_id} must have aria_focusable=false");
    }

    // `contenteditable="false"`: NOT focusable, role stays generic
    let ce_false_id = scene.dom.get_by_html_id("ce_false").unwrap().id;
    assert!(!scene.focus_order.contains(&ce_false_id));
    let ce_false_aria = aria_by_id(&scene, "ce_false").unwrap();
    assert_eq!(ce_false_aria.role, "generic");
    assert!(!ce_false_aria.states.focusable);

    // `tabindex="-1"` controls: strictly excluded from sequential focus_order
    for neg_id in ["a_neg", "b_neg", "i_neg", "s_neg"] {
        let nid = scene.dom.get_by_html_id(neg_id).unwrap().id;
        assert!(
            !scene.focus_order.contains(&nid),
            "tabindex=-1 element #{neg_id} MUST NOT be in sequential focus_order!"
        );
        assert!(
            !scene.aria_tree.focus_order.contains(&nid),
            "tabindex=-1 element #{neg_id} MUST NOT be in aria_tree.focus_order!"
        );
    }
}

// ============================================================================
// DEF-RT-2A-04: Central wiring of `is=""`, `popover`, `commandfor`, `draggable` in `compile_html_to_scene`
// ============================================================================

#[test]
fn def_rt_2a_04_all_interactive_apis_wired_end_to_end_in_compile_html_to_scene() {
    let html = r#"
        <dialog id="my_dlg"></dialog>
        <button id="cmd_btn" commandfor="my_dlg" command="show-modal">Open</button>
        <div id="pop_div" popover="auto" data-popover-open="true">PopoverContent</div>
        <div id="pop_closed" popover>SecretClosed<button id="pop_closed_btn">ClosedBtn</button></div>
        <div id="drag_div" draggable="true">DragCard</div>
        <button id="is_btn" is="vux-toggle">CustomBtn</button>
        <button id="is_bad" is="badname">FallbackBtn</button>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.1).unwrap();
    assert_scene_strictly_finite(&scene);

    // 1. `commandfor` on standard `<button>`
    let cmd_sem = sem_by_id(&scene, "cmd_btn");
    assert_eq!(
        cmd_sem.attributes.get("vux-commandfor-status").map(String::as_str),
        Some("bound")
    );
    assert_eq!(
        cmd_sem.attributes.get("vux-commandfor-target-id").map(String::as_str),
        Some("my_dlg")
    );
    assert_eq!(
        cmd_sem.attributes.get("vux-commandfor-command").map(String::as_str),
        Some("show-modal")
    );

    // 2. Open `popover` on standard `<div>` emits Top-Layer slab + DynamicSlab
    let pop_id = scene.dom.get_by_html_id("pop_div").unwrap().id;
    let pop_sem = sem_by_id(&scene, "pop_div");
    assert_eq!(
        pop_sem.attributes.get("vux-popover-open").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        pop_sem.attributes.get("vux-popover-mode").map(String::as_str),
        Some("auto")
    );
    assert!(
        scene.top_layer_primitives.iter().any(|p| p.dom_node_id == pop_id.0),
        "open <div popover> must emit top-layer primitive through compile_html_to_scene"
    );
    assert!(scene.dynamic_slabs.iter().any(|s| s.is_top_layer));

    // 3. Closed `popover` without `data-popover-open="true"` is hidden (`SkipChildren`, 0 visible primitives)
    let pop_closed_id = scene.dom.get_by_html_id("pop_closed").unwrap().id;
    let pop_closed_btn_id = scene.dom.get_by_html_id("pop_closed_btn").unwrap().id;
    let pop_closed_sem = sem_by_id(&scene, "pop_closed");
    assert_eq!(
        pop_closed_sem.attributes.get("vux-popover-open").map(String::as_str),
        Some("false")
    );
    assert_eq!(pop_closed_sem.primitive_range.1, 0);
    assert!(
        scene
            .primitives
            .iter()
            .chain(scene.top_layer_primitives.iter())
            .all(|p| p.dom_node_id != pop_closed_id.0 && p.dom_node_id != pop_closed_btn_id.0),
        "closed <div popover> and its children must emit 0 visible primitives"
    );
    assert!(!scene.focus_order.contains(&pop_closed_btn_id));
    assert!(aria_by_id(&scene, "pop_closed").is_none());
    assert!(aria_by_id(&scene, "pop_closed_btn").is_none());

    // 4. `draggable="true"` on standard `<div>` emits Top-Layer lifted slab + WendlandCursor vector field
    let drag_id = scene.dom.get_by_html_id("drag_div").unwrap().id;
    let drag_sem = sem_by_id(&scene, "drag_div");
    assert_eq!(
        drag_sem.attributes.get("vux-draggable-active").map(String::as_str),
        Some("true")
    );
    assert!(
        scene.top_layer_primitives.iter().any(|p| p.dom_node_id == drag_id.0),
        "draggable <div> must emit top-layer lifted slab"
    );
    assert!(
        scene
            .vector_fields
            .iter()
            .any(|vf| vf.node_id == drag_id && matches!(vf.kind, VectorFieldKind::WendlandCursor { .. })),
        "draggable <div> must emit WendlandCursor vector field"
    );

    // 5. `is="vux-toggle"` on standard `<button>` + negative control `is="badname"`
    let is_id = scene.dom.get_by_html_id("is_btn").unwrap().id;
    let is_sem = sem_by_id(&scene, "is_btn");
    assert_eq!(is_sem.attributes.get("vux:is_valid").map(String::as_str), Some("true"));
    assert_eq!(
        is_sem.attributes.get("vux:is_target").map(String::as_str),
        Some("vux-toggle")
    );
    assert_eq!(
        is_sem.attributes.get("vux:is_spring_attached").map(String::as_str),
        Some("true")
    );
    assert!(
        scene.interactive_states[&is_id.0]
            .flags
            .contains(InteractiveApiFlag::IS_CUSTOMIZED_BUILTIN)
    );

    let bad_id = scene.dom.get_by_html_id("is_bad").unwrap().id;
    let bad_sem = sem_by_id(&scene, "is_bad");
    assert_eq!(bad_sem.attributes.get("vux:is_valid").map(String::as_str), Some("false"));
    assert_eq!(
        bad_sem.attributes.get("vux:is_fallback").map(String::as_str),
        Some("standard-element")
    );
    assert!(scene.diagnostics.iter().any(|d| {
        d.node_id == bad_id.0
            && d.code == VuxWarningCode::UnsupportedCssProperty
            && (d.metric_a - DIAG_INVALID_CUSTOM_ELEMENT_NAME).abs() < 1e-9
    }));
}

// ============================================================================
// DEF-RT-2A-05: Strict `<template>` inertness in `parser.rs` & `aria.rs`
// ============================================================================

#[test]
fn def_rt_2a_05_template_inertness_across_style_id_title_and_label_for() {
    let html = r#"
        <template id="tpl_outer">
            <style>p { display: none; }</style>
            <div id="dup">Inert</div>
            <title>FakeTitle</title>
            <label for="real_in">EvilLabel</label>
        </template>
        <p id="live_p">Hello</p>
        <div id="dup">Real</div>
        <input id="real_in" type="text" placeholder="SafePlaceholder">
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    assert_scene_strictly_finite(&scene);

    // 1. `<template>` itself remains addressable by id, while stylesheet rules inside it are NOT harvested
    assert!(scene.dom.get_by_html_id("tpl_outer").is_some());
    assert!(
        scene.dom.stylesheet_rules.is_empty(),
        "<style> inside <template> MUST NOT populate stylesheet_rules!"
    );

    // 2. Live `<p id="live_p">` stays visible (`display != None`)
    let live_p_id = scene.dom.get_by_html_id("live_p").unwrap().id;
    assert_ne!(scene.styles[live_p_id.as_usize()].display, CssDisplay::None);
    assert!(scene.layout_boxes[live_p_id.as_usize()].visible);

    // 3. `dom.get_by_html_id("dup")` resolves to the LIVE "Real" div, NOT the inert template div!
    let dup_node = scene.dom.get_by_html_id("dup").unwrap();
    assert_eq!(scene.dom.collect_text_content(dup_node.id).trim(), "Real");

    // 4. Document ARIA `name` is NOT "FakeTitle"
    let doc_aria = scene
        .aria_tree
        .nodes
        .iter()
        .find(|n| n.role == "document")
        .unwrap();
    assert_ne!(doc_aria.name, "FakeTitle");
    assert_eq!(doc_aria.name, "");

    // 5. Live `<input id="real_in">` ARIA `name` is NOT "EvilLabel"
    let input_aria = aria_by_id(&scene, "real_in").unwrap();
    assert_ne!(input_aria.name, "EvilLabel");
    assert_eq!(input_aria.name, "SafePlaceholder");
}

// ============================================================================
// DEF-RT-2A-06: Iterative `parse_grid_tracks` defeating nested `repeat()` OOM & stack bombs
// ============================================================================

#[test]
fn def_rt_2a_06_iterative_grid_tracks_defeats_nested_repeat_oom_and_stack_bomb() {
    // 1. 73-byte 32 GB OOM bomb (`256^4 = 4.29e9` tracks if recursive)
    let oom_html = r#"<div id="g" style="display:grid; grid-template-columns: repeat(256, repeat(256, repeat(256, repeat(256, 1fr))));"><div>A</div></div>"#;
    let scene = compile_html_to_scene(oom_html, default_vp(), 0.0).unwrap();
    assert_scene_strictly_finite(&scene);
    let g_id = scene.dom.get_by_html_id("g").unwrap().id;
    assert!(scene.styles[g_id.as_usize()].grid_template_cols.len() <= 256);

    // 2. 50,000-deep nested `repeat(1, ...)` stack-overflow bomb (zero recursion!)
    let depth = 50_000usize;
    let mut deep_css = String::with_capacity(depth * 11 + 16);
    for _ in 0..depth {
        deep_css.push_str("repeat(1, ");
    }
    deep_css.push_str("1fr");
    for _ in 0..depth {
        deep_css.push(')');
    }
    let deep_html = format!(r#"<div id="g2" style="display:grid; grid-template-columns: {deep_css};"></div>"#);
    let deep_scene = compile_html_to_scene(&deep_html, default_vp(), 0.0).unwrap();
    let g2_id = deep_scene.dom.get_by_html_id("g2").unwrap().id;
    assert!(deep_scene.styles[g2_id.as_usize()].grid_template_cols.len() <= 256);

    // 3. Valid flat `repeat()` capped cleanly at MAX_GRID_TRACKS = 256 + mixed track list + UTF-8 safety
    let valid_html = r#"<div id="g3" style="display:grid; grid-template-columns: 100px repeat(3, 1fr) 50px; grid-template-rows: repeat(999, 20px 10px);"></div>"#;
    let valid_scene = compile_html_to_scene(valid_html, default_vp(), 0.0).unwrap();
    let g3_id = valid_scene.dom.get_by_html_id("g3").unwrap().id;
    assert_eq!(
        valid_scene.styles[g3_id.as_usize()].grid_template_cols,
        vec![100.0, -1.0, -1.0, -1.0, 50.0]
    );
    assert_eq!(valid_scene.styles[g3_id.as_usize()].grid_template_rows.len(), 256);
}

// ============================================================================
// DEF-RT-2A-07: `<input type="password">` cleartext redacted in `SceneIr::dom`
// ============================================================================

#[test]
fn def_rt_2a_07_password_zero_cleartext_anywhere_in_scene_ir_including_dom() {
    let secret = "s3cr3t!";
    let html = format!(
        r#"<form><label for="pw">Pass</label><input id="pw" type="password" value="{secret}" placeholder="pw"></form>"#
    );
    let scene = compile_html_to_scene(&html, default_vp(), 0.0).unwrap();
    assert_scene_strictly_finite(&scene);

    // Zero cleartext in SceneIr::dom and across the ENTIRE SceneIr debug dump + ARIA JSON
    let dom_debug = format!("{:?}", scene.dom);
    assert!(
        !dom_debug.contains(secret),
        "cleartext password leaked into SceneIr::dom!"
    );
    let full_scene_debug = format!("{scene:?}");
    assert!(
        !full_scene_debug.contains(secret),
        "cleartext password leaked somewhere in SceneIr!"
    );
    let aria_json = scene.aria_tree.to_json();
    assert!(!aria_json.contains(secret));

    // Equal char count bullet mask preserved in DOM & rebuilt ARIA tree
    let pw_node = scene.dom.get_by_html_id("pw").unwrap();
    let masked_dom_val = pw_node.attr("value").expect("masked value attribute");
    assert_eq!(masked_dom_val.chars().count(), secret.chars().count());
    assert!(masked_dom_val.chars().all(|c| c == PASSWORD_MASK_CHAR));

    let rebuilt = build_aria_tree(&scene);
    let pw_aria = rebuilt
        .nodes
        .iter()
        .find(|n| n.dom_node_id == pw_node.id)
        .unwrap();
    assert!(pw_aria.is_password_masked);
    assert_eq!(pw_aria.value.chars().count(), secret.chars().count());
    assert!(pw_aria.value.chars().all(|c| c == PASSWORD_MASK_CHAR));
}

// ============================================================================
// DEF-RT-2A-08: `ctx.aria_nodes` overrides merged into `SceneIr::aria_tree`
// ============================================================================

#[test]
fn def_rt_2a_08_ctx_aria_nodes_overrides_merged_into_scene_aria_tree() {
    let html = r#"
        <head><title>Doc</title><script>var x = 1;</script></head>
        <body>
            <div id="ed1" contenteditable="true">Hello</div>
            <table>
                <tr><th id="rh" scope="row">Row1</th><td id="c1">Val1</td></tr>
            </table>
        </body>
    "#;
    let scene = compile_html_to_scene(html, default_vp(), 0.0).unwrap();
    assert_scene_strictly_finite(&scene);

    let ed1 = aria_by_id(&scene, "ed1").expect("contenteditable ARIA node");
    assert_eq!(ed1.role, "textbox", "contenteditable must preserve role=\"textbox\"");
    assert_eq!(ed1.value, "Hello");
    assert!(ed1.states.focusable);

    let rh = aria_by_id(&scene, "rh").expect("<th scope=row> ARIA node");
    assert_eq!(rh.role, "rowheader", "<th scope=row> must preserve role=\"rowheader\"");
    assert_eq!(rh.name, "Row1");

    // Non-visual metadata nodes from w1 must NOT leak into aria_tree.nodes during merge
    assert!(
        scene.aria_tree.nodes.iter().all(|n| {
            !matches!(
                scene.dom.get(n.dom_node_id).and_then(DomNode::html_tag),
                Some(HtmlTag::Head | HtmlTag::Title | HtmlTag::Script)
            )
        })
    );
}

// ============================================================================
// DEF-RT-2A-09: Valid extreme finite inputs (`-1e308..+1e308`) compile without `NonFiniteInput`
// ============================================================================

#[test]
fn def_rt_2a_09_extreme_valid_finite_inputs_compile_without_non_finite_error() {
    let cases = [
        r#"<input type="range" min="-1e308" max="1e308" value="1e308">"#,
        r#"<meter min="-1e308" max="1e308" value="1e308" low="-1e308" high="1e308" optimum="1e308"></meter>"#,
        r#"<svg><path d="m 1e308 0 m 1e308 0 L 10 10" stroke="blue"/></svg>"#,
        r#"<svg width="200" height="200" viewBox="0 0 100 100"><path d="M 0 0 A 0 0 0 0 1 1e308 1e308 Z" fill="red" stroke="blue"/></svg>"#,
        r#"<svg width="200" height="200"><path d="M -1e308 -1e308 A 0 0 0 0 1 1e308 1e308 Z" fill="red"/></svg>"#,
        r#"<svg width="200" height="200"><path d="M 0 0 A 1e300 1e300 0 0 1 1e300 1e300 Z" fill="red"/></svg>"#,
        r#"<div style="width: 1e308px; padding: 1e308px; font-size: 1e308px;">Overflow</div>"#,
    ];

    for (idx, html) in cases.iter().enumerate() {
        let scene = compile_html_to_scene(html, default_vp(), 0.0)
            .unwrap_or_else(|e| panic!("extreme finite case #{idx} failed with {e:?}: {html}"));
        assert_scene_strictly_finite(&scene);
    }
}

// ============================================================================
// DEF-RT-2A-10: `<iframe>` `srcdoc` skips `<script>` and `<style>` subtrees
// ============================================================================

#[test]
fn def_rt_2a_10_iframe_srcdoc_never_renders_script_or_style_as_glyphs() {
    let clean = compile_html_to_scene(
        r#"<iframe width="300" height="160" srcdoc="<p>visible</p>"></iframe>"#,
        default_vp(),
        0.0,
    )
    .unwrap();
    let noisy = compile_html_to_scene(
        r#"<iframe width="300" height="160" srcdoc="<head><title>HIDDEN_TITLE</title></head><script>LEAKED_SCRIPT</script><style>LEAKED_STYLE</style><template>LEAKED_TPL</template><p style='display:none'>LEAKED_NONE</p><p>visible</p>"></iframe>"#,
        default_vp(),
        0.0,
    )
    .unwrap();

    assert_scene_strictly_finite(&noisy);
    assert_eq!(
        noisy.glyph_runs.len(),
        clean.glyph_runs.len(),
        "script/style/template/hidden subtrees inside srcdoc must emit ZERO glyph runs!"
    );
    assert_eq!(
        noisy.positioned_glyphs.len(),
        clean.positioned_glyphs.len(),
        "script/style/template/hidden subtrees inside srcdoc must emit ZERO glyphs!"
    );
    // "visible" (7 glyphs) must still be emitted
    assert!(noisy.positioned_glyphs.len() >= "visible".len());
}

// ============================================================================
// DEF-RT-2A-11: `0x0` viewport emits ZERO SVG shape primitives
// ============================================================================

#[test]
fn def_rt_2a_11_zero_viewport_emits_zero_svg_primitives() {
    let html = r#"
        <svg width="200" height="200">
            <rect width="10" height="10" fill="red"/>
            <circle cx="20" cy="20" r="10" fill="green"/>
            <ellipse cx="50" cy="50" rx="12" ry="6" fill="blue"/>
            <line x1="0" y1="0" x2="20" y2="20" stroke="white" stroke-width="2"/>
            <polyline points="0,0 10,10 20,0" fill="yellow" stroke="red"/>
            <polygon points="0,0 20,0 10,20" fill="cyan" stroke="magenta"/>
            <path d="M 0 0 L 20 0 Q 30 10 20 20 C 15 25 5 25 0 20 A 10 10 0 0 1 0 0 Z" fill="orange" stroke="white"/>
            <text x="5" y="15">ZeroVP</text>
        </svg>
    "#;
    let scene = compile_html_to_scene(html, Viewport::new(0, 0, 1.0, 8), 0.0).unwrap();
    assert_scene_strictly_finite(&scene);
    assert_eq!(
        scene.primitives.len(),
        0,
        "0x0 viewport must emit 0 SVG shape primitives, got {}",
        scene.primitives.len()
    );
    assert_eq!(scene.top_layer_primitives.len(), 0);
    assert_eq!(scene.glyph_runs.len(), 0);
}

// ============================================================================
// DEF-RT-2A-12: `VuxEquationCanvas` rotated occluder guard + `u32`/`usize` overflow safety
// ============================================================================

#[test]
fn def_rt_2a_12_canvas_ring_rotated_occluder_and_integer_overflow_safety() {
    let mut diag = Vec::new();
    let corner_prim = RenderPrimitive {
        id: 1,
        dom_node_id: 1,
        geom: PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::new(5.0, 5.0, 0.0),
            half_extents_xy: [3.0, 3.0],
            corner_radius: 0.0,
            half_depth_z: 0.0,
            bevel_radius: 0.0,
        },
        transform: Transform3D::IDENTITY,
        aabb: Aabb3D {
            min: Vec3::new(2.0, 2.0, 0.0),
            max: Vec3::new(8.0, 8.0, 0.0),
        },
        material: CompileCtx::solid_material(
            OklchColor::new(0.7, 0.15, 1.0, 1.0),
            OklchColor::new(0.0, 0.0, 0.0, 0.0),
            0.0,
            0.0,
        ),
        portal_id: 0,
    };

    // 45-degree rotated opaque rectangle whose AABB covers [0, 100]^2 but whose geometry misses corner [2, 8]^2
    let rot45 = Mat3::from_axis_angle(Vec3::Z, PI / 4.0).unwrap();
    let tf_rot45 = Transform3D::from_mat3_translation(&rot45, Vec3::ZERO).unwrap();
    let rotated_rect = RenderPrimitive {
        id: 2,
        dom_node_id: 1,
        geom: PrimitiveGeom::ExtrudedRoundedRect {
            center: Vec3::new(50.0, 50.0, 0.0),
            half_extents_xy: [35.0, 35.0],
            corner_radius: 0.0,
            half_depth_z: 0.0,
            bevel_radius: 0.0,
        },
        transform: tf_rot45,
        aabb: Aabb3D {
            min: Vec3::new(0.0, 0.0, 0.0),
            max: Vec3::new(100.0, 100.0, 0.0),
        },
        material: CompileCtx::solid_material(
            OklchColor::new(0.5, 0.1, 3.0, 1.0),
            OklchColor::new(0.0, 0.0, 0.0, 0.0),
            0.0,
            0.0,
        ),
        portal_id: 0,
    };

    let mut c_rot = VuxEquationCanvas::with_capacity(100.0, 100.0, 16, 1).unwrap();
    c_rot.push_primitive(corner_prim, &mut diag);
    c_rot.push_primitive(rotated_rect, &mut diag);
    c_rot.compact(&mut diag);
    assert_eq!(
        c_rot.len(),
        2,
        "rotated opaque rectangle MUST NOT falsely occlusion-cull corner primitives!"
    );

    // Axis-aligned opaque rectangle DOES occlusion-cull strictly enclosed primitive
    let mut axis_rect = rotated_rect;
    axis_rect.transform = Transform3D::IDENTITY;
    let mut c_axis = VuxEquationCanvas::with_capacity(100.0, 100.0, 16, 1).unwrap();
    c_axis.push_primitive(corner_prim, &mut diag);
    c_axis.push_primitive(axis_rect, &mut diag);
    c_axis.compact(&mut diag);
    assert_eq!(c_axis.len(), 1);

    // `u32` addition overflow check in `get_image_data_analytical`
    let pixels = c_axis
        .get_image_data_analytical(u32::MAX, u32::MAX, 2, 2)
        .expect("u32::MAX origin must not overflow");
    assert_eq!(pixels.len(), 16);

    // `usize` multiplication overflow check in `watermark_target`
    let huge_cap_canvas = VuxEquationCanvas {
        cap: usize::MAX,
        viewport: [10.0, 10.0],
        commands: Vec::new(),
        eviction_count: 0,
        compaction_count: 0,
        node_id: 0,
    };
    let expected = (usize::MAX / 4) * 3 + ((usize::MAX % 4) * 3) / 4;
    assert_eq!(huge_cap_canvas.watermark_target(), expected);
}

// ============================================================================
// DEF-RT-2A-13: CSS `oklch()` unitless hue as degrees + `deg`/`rad`/`turn`/`grad`
// ============================================================================

#[test]
fn def_rt_2a_13_oklch_unitless_hue_degrees_and_all_css_angle_units() {
    let bare = parse_css_color("oklch(0.65 0.15 180)").expect("bare degree hue");
    let deg = parse_css_color("oklch(0.65 0.15 180deg)").expect("explicit deg hue");
    let grad = parse_css_color("oklch(0.65 0.15 200grad)").expect("explicit grad hue");
    let turn = parse_css_color("oklch(0.65 0.15 0.5turn)").expect("explicit turn hue");
    let rad = parse_css_color("oklch(0.65 0.15 3.141592653589793rad)").expect("explicit rad hue");

    assert!(
        (bare.h - PI).abs() < 1e-12,
        "unitless oklch() hue 180 must convert to PI rad, got {}",
        bare.h
    );
    assert!((deg.h - PI).abs() < 1e-12);
    assert!((grad.h - PI).abs() < 1e-12);
    assert!((turn.h - PI).abs() < 1e-12);
    assert!((rad.h - PI).abs() < 1e-12);

    assert!((parse_css_angle_rad("200grad").unwrap() - PI).abs() < 1e-12);
    assert!((parse_css_angle_rad("90deg").unwrap() - 0.5 * PI).abs() < 1e-12);
    assert!((parse_css_angle_rad("0.25turn").unwrap() - 0.5 * PI).abs() < 1e-12);
}

// ============================================================================
// DEF-RT-2A-14: `VuxAriaTree::to_json()` non-finite guard on `bounds_3d`
// ============================================================================

#[test]
fn def_rt_2a_14_aria_tree_to_json_guards_non_finite_bounds_3d() {
    let mut tree = VuxAriaTree::default();
    tree.root_indices.push(0);
    tree.nodes.push(VuxAriaNode {
        dom_node_id: NodeId(1),
        role: "generic",
        name: String::from("NonFiniteTest"),
        value: String::new(),
        states: AriaStates::default(),
        bounds_3d: Aabb3D {
            min: Vec3::new(f64::NAN, f64::NEG_INFINITY, f64::INFINITY),
            max: Vec3::new(f64::INFINITY, f64::NAN, f64::NEG_INFINITY),
        },
        tab_index: None,
        live_region: None,
        is_password_masked: false,
        wcag_contrast: Some(f64::NAN),
        children: Vec::new(),
    });

    let json = tree.to_json();
    assert!(!json.contains("NaN"), "invalid RFC 8259 JSON emitted NaN: {json}");
    assert!(!json.contains("inf"), "invalid RFC 8259 JSON emitted inf: {json}");
    assert!(!json.contains("Inf"), "invalid RFC 8259 JSON emitted Inf: {json}");
    assert!(json.contains("\"min\":[0.0000,0.0000,0.0000]"));
    assert!(json.contains("\"max\":[0.0000,0.0000,0.0000]"));
    assert!(json.contains("\"wcag_contrast\":null"));
}
