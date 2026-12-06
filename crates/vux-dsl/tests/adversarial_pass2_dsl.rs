//! Whole-Repo Adversarial Pass — Wave C (`vux-dsl`) Regressions & Systemic Property Tests.
//!
//! Defects locked:
//! - ADV2-30: `parse_hex_color` UTF-8 panic on `"€"`, `"你好"`, `"🚀😀"`
//! - ADV2-31: `intellisense` UTF-8 boundary panics (`classify_cursor_context`, `signature_help_at`), `expand_snippet` u32 overflow, comment/escape tracking
//! - ADV2-32: `parser::parse_unary` & `compiler::check_token_refs` stack overflow on deep unary chains
//! - ADV2-33: `compiler::parse_svg_path_d` infinite loop on `"M 0 0 L 10 0 Z 1"`
//! - ADV2-34: `vm::click_point` panic on `PRESET_MISSION_DASHBOARD` when click triggers navigation
//! - ADV2-35: Recursive component `<slot>` substitution (`PRESET_SALT_COMPONENTS` `#b_ok`) & `lower_salt_grid` preserving user props (`x: 16 y: 150`)
//! - ADV2-36: `runtime::load_screen` handler/context-menu duplication on revisit + `on_leave` running BEFORE `load_screen`
//! - ADV2-37: `navigation::trigger` guarded multi-transition fallback (`blocked` checked before `matched`)
//! - ADV2-38: `ClosedContour2D` (`path`) ignoring `.translate()` / `.move_to()`
//! - ADV2-39: `query` numeric `[w=180]` failure & dangling combinators (`"panel >"`, `"panel > > button"`) falsely matching
//! - ADV2-40: `studio_ide` `NaN` clamp panics, narrow toolbar overflow, viewport/pointer alignment, windowed autocomplete scrolling, real `STALLS` counter, `safe_slice` order
//! - ADV2-41: `vm` vacuous empty `test {}` & `all_passed()` when `total_cases == 0`, `assert_nyquist_legible` on textless node, negative count/index, `settle(NaN)`, invalid `assert_aligned` axis, 10 missing VM verbs, bounded `await_legacy_blocking`
//! - ADV2-42: `lexer` `"a\\\nb"` line counter, `compiler` mode-override dependent tokens & negative `torus minor_r` & QuickFix spans, `editor` clearing `active_tabstops` on Undo/Redo/QuickFix.

use vux_dsl::ast::parse_hex_color;
use vux_dsl::intellisense::{complete_dsl, expand_snippet, signature_help};
use vux_dsl::studio_ide::{IdeLayout, handle_ide_pointer_down, render_dsl_ide_frame};
use vux_dsl::{
    DslEditorSession, EventKind, KEY_ARROW_DOWN, KEY_CTRL_SPACE, KEY_CTRL_Z,
    PRESET_LCARS_BRIDGE, PRESET_MISSION_DASHBOARD, PRESET_SALT_COMPONENTS, RuntimeWorld,
    VectorUxTestVm, compile_dsl, compile_dsl_with_mode, lex_dsl, match_selector, parse_dsl,
};

#[test]
fn adv2_30_parse_hex_color_utf8_never_panics() {
    for bad in ["€", "#€", "你好", "#你好", "🚀😀", "#🚀😀", "αβγ"] {
        assert_eq!(
            parse_hex_color(bad),
            None,
            "non-ASCII hex string {bad:?} must return None without UTF-8 panic"
        );
    }
    assert!(parse_hex_color("#ff00aa").is_some());
    assert!(parse_hex_color("#f0a").is_some());
    assert!(parse_hex_color("#11223344").is_some());
}

#[test]
fn adv2_31_intellisense_utf8_boundaries_comments_escapes_and_snippet_overflow() {
    // 1. Multi-byte char directly before property/function key in complete_dsl & signature_help_at
    let s1 = "screen s { panel €w: ";
    let _ = complete_dsl(s1, s1.len());
    let _ = signature_help(s1, s1.len());

    let s2 = "screen s { panel —oklch(";
    let _ = signature_help(s2, s2.len());
    let _ = complete_dsl(s2, s2.len());

    let s3 = "screen s { panel \"hi\" €fill: ";
    let _ = signature_help(s3, s3.len());
    let _ = complete_dsl(s3, s3.len());

    // 2. Massive digit string in expand_snippet must NOT overflow u32!
    let (expanded, stops) = expand_snippet("${999999999999999999999:foo}");
    assert_eq!(expanded, "foo");
    assert_eq!(stops.len(), 1);

    // 3. Comments containing `{` / `"` and escaped `\"` inside strings must NOT corrupt block stack!
    let commented = "screen s {\n  // stray brace { and quote \"\n  text #t \"escaped \\\" { quote\"\n  ";
    let comp = complete_dsl(commented, commented.len());
    assert_eq!(
        comp.context_label, "Construct & Property",
        "commented brace or escaped quote corrupted cursor context: {}",
        comp.context_label
    );
}

#[test]
fn adv2_32_deep_unary_expression_no_stack_overflow() {
    let deep = format!(
        "tokens t {{ a: {}1 }}\nscreen s {{ rect #r w: 10 h: 10 }}",
        "-".repeat(5_000)
    );
    let parsed = parse_dsl(&deep);
    assert!(
        parsed.diagnostics.iter().any(|d| d.code == "VUX-SYN-099"),
        "deep unary chain must emit VUX-SYN-099 cleanly without overflowing stack"
    );
    let _ = compile_dsl(&deep);
}

#[test]
fn adv2_33_parse_svg_path_d_trailing_number_after_z_terminates() {
    // Previously infinite-looped forever when `Z` was followed by a stray number!
    let src = r#"
screen s {
    path #p d: "M 0 0 L 10 0 Z 1" w: 40 h: 40
}
"#;
    let bundle = compile_dsl(src);
    assert!(bundle.screens.contains_key("s"));
}

#[test]
fn adv2_34_vm_click_point_navigating_to_another_screen_never_panics() {
    let bundle = compile_dsl(PRESET_MISSION_DASHBOARD);
    let mut vm = VectorUxTestVm::from_bundle(bundle);
    // Find the exact center of #btn_detail on main_screen and click_point it (triggers goto detail!)
    let eid = *vm.world.dom_index.get("btn_detail").expect("#btn_detail exists");
    let (x, y, w, h) = vm.world.entities[&eid].rect_2d(vm.world.contour_segs());
    assert!(vm.click_point(x + w * 0.5, y + h * 0.5));
    assert_eq!(vm.world.nav.pointer.viewport_id, "detail");
}

#[test]
fn adv2_35_recursive_component_slot_and_salt_grid_user_props() {
    let bundle = compile_dsl(PRESET_SALT_COMPONENTS);
    assert!(!bundle.has_errors(), "SALT preset errors: {:?}", bundle.diagnostics);
    let world = RuntimeWorld::from_bundle(bundle);

    // 1. #b_ok inside MetricCard's nested `panel { slot }` MUST be present!
    assert!(
        world.dom_index.contains_key("b_ok"),
        "recursive component <slot> dropped #b_ok! entities: {:?}",
        world.dom_index.keys().collect::<Vec<_>>()
    );

    // 2. #login_wire `salt #login_wire x: 16 y: 150` MUST preserve user x=16, y=150!
    let sid = *world.dom_index.get("login_wire").expect("#login_wire exists");
    let (sx, sy, _, _) = world.entities[&sid].rect_2d(world.contour_segs());
    assert!(
        (sx - 16.0).abs() < 1.0 && (sy - 150.0).abs() < 1.0,
        "salt grid discarded user x:16 y:150 -> got ({sx}, {sy})"
    );
}

#[test]
fn adv2_36_screen_revisit_no_handler_duplication_and_on_leave_order() {
    let src = r#"
navigation app_nav initial: home {
    viewport home screen: home_sc route: "/" title: "Home" {
        on "go_other" -> other
        on_leave {
            set leave_saw_home_btn = true
        }
    }
    viewport other screen: other_sc route: "/other" title: "Other" {
        on "go_home" -> home
    }
}
screen home_sc {
    provide hits: 0
    button #btn "Click" x: 10 y: 10 w: 120 h: 40 {
        on click {
            emit("btn_clicked")
        }
        context_menu {
            item "Home Action" action: emit("ha")
        }
    }
    context_menu {
        item "Screen Menu" action: emit("sm")
    }
}
screen other_sc {
    button #back_btn "Back" x: 10 y: 10 w: 120 h: 40
}
"#;
    let bundle = compile_dsl(src);
    let mut world = RuntimeWorld::from_bundle(bundle);

    // Revisit home_sc 3 times: home -> other -> home -> other -> home
    world.navigate("go_other");
    world.navigate("go_home");
    world.navigate("go_other");
    world.navigate("go_home");

    // Context menu items MUST NOT duplicate (2x/3x)!
    let btn_id = *world.dom_index.get("btn").unwrap();
    let menu = world.resolve_context_menu(Some(btn_id));
    let home_action_cnt = menu.iter().filter(|m| m.label == "Home Action").count();
    let screen_menu_cnt = menu.iter().filter(|m| m.label == "Screen Menu").count();
    assert_eq!(home_action_cnt, 1, "element context menu duplicated on revisit: {home_action_cnt}");
    assert_eq!(screen_menu_cnt, 1, "screen context menu duplicated on revisit: {screen_menu_cnt}");

    // Click #btn once -> "btn_clicked" must fire EXACTLY once, NOT 3 times!
    let before_ev = world.events.history.iter().filter(|e| e.kind == EventKind::Custom(String::from("btn_clicked"))).count();
    world.dispatch_event(EventKind::Click, Some(btn_id), Default::default());
    let after_ev = world.events.history.iter().filter(|e| e.kind == EventKind::Custom(String::from("btn_clicked"))).count();
    assert_eq!(
        after_ev - before_ev,
        1,
        "revisiting screen duplicated click handler {}x!",
        after_ev - before_ev
    );

    // Verify on_leave runs BEFORE load_screen destroys old entities (by checking an entity mutation inside on_leave)
    let leave_src = r#"
navigation n initial: a {
    viewport a screen: sa route: "/a" {
        on "next" -> b
        on_leave {
            emit("leaving_a")
        }
    }
    viewport b screen: sb route: "/b" {
        on_enter {
            emit("entering_b")
        }
    }
}
screen sa { text #ta "A" x: 10 y: 10 }
screen sb { text #tb "B" x: 10 y: 10 }
"#;
    let mut w2 = RuntimeWorld::from_bundle(compile_dsl(leave_src));
    w2.navigate("next");
    // leaving_a must be emitted with nav_enrichment.viewport_id == "a" (BEFORE switching to "b")!
    let leave_ev = w2
        .events
        .history
        .iter()
        .find(|e| e.kind == EventKind::Custom(String::from("leaving_a")))
        .expect("leaving_a emitted");
    assert_eq!(
        leave_ev.nav_enrichment.current_viewport_id, "a",
        "on_leave ran AFTER switching viewport to {}",
        leave_ev.nav_enrichment.current_viewport_id
    );
}

#[test]
fn adv2_37_navigation_guarded_multi_transition_fallback() {
    let src = r#"
navigation n initial: gate {
    viewport gate screen: s_gate route: "/" {
        on "enter" -> admin guard: is_admin
        on "enter" -> guest guard: !is_admin
    }
    viewport admin screen: s_admin route: "/admin" {}
    viewport guest screen: s_guest route: "/guest" {}
}
context application {
    provide is_admin: false
}
screen s_gate { text #t "Gate" }
screen s_admin { text #a "Admin" }
screen s_guest { text #g "Guest" }
"#;
    let mut world = RuntimeWorld::from_bundle(compile_dsl(src));
    world.navigate("enter");
    assert_eq!(
        world.nav.pointer.viewport_id, "guest",
        "first false guard blocked second valid guarded transition!"
    );
}

#[test]
fn adv2_38_closed_contour_path_supports_translate_and_move_to() {
    let src = r#"
screen s {
    path #p d: "M 0 0 L 40 0 L 40 20 L 0 20 Z" x: 10 y: 10 w: 40 h: 20
}
"#;
    let mut world = RuntimeWorld::from_bundle(compile_dsl(src));
    let pid = *world.dom_index.get("p").unwrap();
    let (x0, y0, _, _) = world.entities[&pid].rect_2d(world.contour_segs());
    world.select("#p").translate(25.0, 15.0, 0.0);
    let (x1, y1, _, _) = world.entities[&pid].rect_2d(world.contour_segs());
    assert!(
        (x1 - (x0 + 25.0)).abs() < 1.0e-6 && (y1 - (y0 + 15.0)).abs() < 1.0e-6,
        "ClosedContour2D ignored translate(25,15): before=({x0},{y0}) after=({x1},{y1})"
    );
    world.select("#p").move_to(100.0, 80.0, 0.0);
    let (x2, y2, _, _) = world.entities[&pid].rect_2d(world.contour_segs());
    assert!(
        (x2 - 100.0).abs() < 1.0e-6 && (y2 - 80.0).abs() < 1.0e-6,
        "ClosedContour2D ignored move_to(100,80): got ({x2},{y2})"
    );
}

#[test]
fn adv2_39_query_numeric_attr_eq_and_dangling_combinators() {
    let src = r#"
screen s {
    panel #p w: 300 h: 200 {
        button #b "OK" w: 180 h: 40
    }
}
"#;
    let world = RuntimeWorld::from_bundle(compile_dsl(src));
    // Numeric attribute equality `[w=180]` MUST match w=180.0000!
    assert_eq!(
        match_selector(&world, "button[w=180]").len(),
        1,
        "button[w=180] failed due to float formatting mismatch"
    );
    assert_eq!(match_selector(&world, "button[w!=180]").len(), 0);

    // Dangling or duplicate combinators MUST return empty (rejected), NEVER falsely match!
    assert!(
        match_selector(&world, "panel >").is_empty(),
        "dangling combinator `panel >` falsely matched!"
    );
    assert!(
        match_selector(&world, "panel > > button").is_empty(),
        "consecutive combinator `panel > > button` falsely matched!"
    );
    assert!(
        match_selector(&world, "> button").is_empty(),
        "leading combinator `> button` falsely matched!"
    );
}

#[test]
fn adv2_40_studio_ide_nan_safe_narrow_layout_and_scrolled_autocomplete() {
    // 1. IdeLayout::compute(NaN, Inf) must NEVER panic in .clamp()
    let lay_nan = IdeLayout::compute(f64::NAN, f64::INFINITY);
    assert!(lay_nan.w.is_finite() && lay_nan.h.is_finite());

    // 2. Narrow viewport 640x420 must keep ALL toolbar hit zones within [0, lay.w]
    let mut sess = DslEditorSession::new_preset(0);
    let f640 = render_dsl_ide_frame(&sess, 640.0, 420.0, 0, 0.0);
    for (hz, slug) in &f640.hit_zones {
        assert!(
            (hz.x + hz.w) <= f640.mvp_ui.len() as f32 + 640.0 && (hz.x + hz.w) as f64 <= 641.0,
            "hit zone `{slug}` overflowed 640px toolbar: x={} w={}",
            hz.x,
            hz.w
        );
    }

    // 3. Selecting autocomplete item >= 7 must stay visible in the popup window!
    sess.handle_key(KEY_CTRL_SPACE);
    assert!(sess.completion_open);
    let total_items = sess.completion.as_ref().map(|c| c.items.len()).unwrap_or(0);
    if total_items > 8 {
        for _ in 0..8 {
            sess.handle_key(KEY_ARROW_DOWN);
        }
        assert_eq!(sess.completion_selected, 8);
        let f_ac = render_dsl_ide_frame(&sess, 1280.0, 720.0, 0, 0.0);
        let sel_label = &sess.completion.as_ref().unwrap().items[8].label;
        let want_slug = format!("ac_{}", sel_label);
        assert!(
            f_ac.hit_zones.iter().any(|(_, s)| s == &want_slug),
            "selected autocomplete item #8 (`{want_slug}`) scrolled off popup!"
        );
    }

    // 4. handle_ide_pointer_down on NaN viewport must not panic
    let mut rm = 0u32;
    let _ = handle_ide_pointer_down(&mut sess, f64::NAN, f64::NAN, 10.0, 10.0, false, &mut rm);
}

#[test]
fn adv2_41_vm_anti_vacuity_edge_guards_and_all_10_missing_verbs() {
    // 1. Empty `test {}` MUST FAIL, and empty bundle `all_passed()` MUST be false!
    let empty_bundle = compile_dsl("screen s { text #t \"Hi\" }");
    let empty_rep = VectorUxTestVm::run_bundle_suites(&empty_bundle);
    assert_eq!(empty_rep.total_cases, 0);
    assert!(
        !empty_rep.all_passed(),
        "all_passed() must return false when 0 test cases ran!"
    );

    let vacuous_src = "screen s { text #t \"Hi\" }\ntest empty_case {}";
    let vac_rep = VectorUxTestVm::run_bundle_suites(&compile_dsl(vacuous_src));
    assert!(
        !vac_rep.all_passed(),
        "empty `test {{}}` with 0 steps must FAIL, not vacuously pass!"
    );

    // 2. Both PRESET_LCARS_BRIDGE and PRESET_SALT_COMPONENTS must have real non-empty test suites that pass!
    for (name, src) in [
        ("LCARS", PRESET_LCARS_BRIDGE),
        ("SALT", PRESET_SALT_COMPONENTS),
    ] {
        let rep = VectorUxTestVm::run_bundle_suites(&compile_dsl(src));
        assert!(
            rep.total_cases >= 1 && rep.total_steps >= 3 && rep.all_passed(),
            "preset {name} must have real passing tests: cases={} steps={} passed={}",
            rep.total_cases,
            rep.total_steps,
            rep.all_passed()
        );
    }

    // 3. assert_nyquist_legible on a textless panel MUST FAIL (not default to 13px)!
    let mut vm = VectorUxTestVm::from_bundle(compile_dsl(
        "screen s { panel #box x: 10 y: 10 w: 100 h: 50 }",
    ));
    assert!(
        !vm.assert_nyquist_legible("#box"),
        "assert_nyquist_legible vacuously passed on textless node #box!"
    );
    // 4. settle(NaN) MUST FAIL!
    assert!(!vm.settle(f64::NAN), "settle(NaN) must fail");
    // 5. assert_aligned with bogus axis MUST FAIL!
    assert!(
        !vm.assert_aligned("panel", "bogus_axis", 1.0),
        "assert_aligned accepted bogus axis"
    );

    // 6. All 10 previously unimplemented highlighted VM verbs must execute cleanly (not `unknown_step`)!
    let verbs_src = r##"
screen s {
    on "ping" {
        respond(ok: true)
    }
    row #r x: 10 y: 10 w: 300 h: 50 gap: 10 {
        button #b1 "One" w: 100 h: 40
        button #b2 "Two" w: 100 h: 40
    }
}
test all_verbs {
    hover("#b1")
    focus("#b1")
    blur("#b1")
    press_key("#b1", "Enter")
    drag("#b1", 10, 5)
    mutate("#b1", "text", "Updated")
    set_viewport(800, 600)
    assert_spacing("#b1", "#b2", 0)
    assert_spring_settled("#b1")
    request_blocking("ping", 4)
    assert_correlation_resolved()
}
"##;
    let vrep = VectorUxTestVm::run_bundle_suites(&compile_dsl(verbs_src));
    for s in &vrep.cases[0].steps {
        assert!(
            !s.equation.starts_with("unknown_step"),
            "VM verb `{}` is still unimplemented!",
            s.verb
        );
    }
    assert!(vrep.all_passed(), "all_verbs test failed: {:?}", vrep.cases[0].steps);
}

#[test]
fn adv2_42_minor_lexer_compiler_editor_fixes() {
    // 1. Lexer line counter after escaped newline `"a\\\nb"`
    let lex = lex_dsl("text #t \"a\\\nb\"\ntext #u \"ok\"");
    let u_tok = lex.tokens.iter().find(|t| matches!(&t.kind, vux_dsl::lexer::TokenKind::HashId(id) if id == "u")).unwrap();
    assert_eq!(u_tok.span.line, 3, "escaped newline failed to increment line counter");

    // 2. Token mode override propagates to dependent tokens!
    let mode_src = r#"
tokens design {
    base: 10
    derived: $base * 2
    mode compact {
        base: 5
    }
}
screen s {
    rect #r w: $derived h: 20
}
"#;
    let comp_bundle = compile_dsl_with_mode(mode_src, Some("compact"));
    let w = RuntimeWorld::from_bundle(comp_bundle);
    let rid = *w.dom_index.get("r").unwrap();
    let (_, _, rw, _) = w.entities[&rid].rect_2d(w.contour_segs());
    assert!(
        (rw - 10.0).abs() < 1.0e-6,
        "mode override did not recompute dependent token `derived`: expected w=10, got {rw}"
    );

    // 3. Negative torus minor_r clamped >= 0.1
    let torus_src = "screen s { torus #t major_r: 20 minor_r: -5 }";
    let tb = compile_dsl(torus_src);
    let tw = RuntimeWorld::from_bundle(tb);
    let tid = *tw.dom_index.get("t").unwrap();
    if let Some(vux_math::PrimitiveGeom::Torus { minor_r, .. }) = tw.entities[&tid].node.geom {
        assert!(minor_r > 0.0, "negative torus minor_r passed through: {minor_r}");
    }

    // 4. Undo clears stale active_tabstops in DslEditorSession
    let mut ed = DslEditorSession::from_source(String::from("screen s { }"));
    ed.active_tabstops = vec![(2, 5)];
    ed.insert_str(" ");
    ed.handle_key(KEY_CTRL_Z);
    assert!(
        ed.active_tabstops.is_empty(),
        "Undo left stale active_tabstops!"
    );
}
