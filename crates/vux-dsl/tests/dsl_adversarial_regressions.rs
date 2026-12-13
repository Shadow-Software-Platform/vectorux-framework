//! Red-Team Adversarial Regression & Deep Coverage Suite (`VUX-SPEC-08`, `ADR-18`).
//!
//! Written REGRESSION-FIRST during adversarial review: every test below reproduced a real
//! confirmed defect (`ADV-01`..`ADV-11`) before fixing, proving zero vacuous assertions!

use std::collections::BTreeMap;

use vux_dsl::{
    DslEditorSession, DslValue, EventKind, IDE_HIT_MOBILE_PANE_CODE, IDE_HIT_MOBILE_PANE_PREVIEW,
    IDE_HIT_MOBILE_PANE_SPLIT, IdeLayout, KEY_TAB, NavigationOutcome, RuntimeWorld, ScopeKey,
    ScopeLevel, VectorUxTestVm, apply_all_suggested_fixes, compile_dsl, handle_ide_pointer_down,
    preview_stage_transform, render_dsl_ide_frame,
};
use vux_math::{OklchColor, PrimitiveGeom, Vec3, abs_f64};
use vux_render::{GlyphMeshCache, VECTOR_FONT_COUNT};

#[test]
fn adv_01_vm_negative_controls_fail_for_exact_equation_reasons_and_pass_when_fixed() {
    // 1. Overlap: MUST fail specifically with "Overlap violation" (NOT missing args!)
    let bad_overlap = r##"
screen s title: "Overlap" viewport: 400x300 {
    rect #a x: 10 y: 10 w: 100 h: 60 fill: #2563eb
    rect #b x: 50 y: 30 w: 100 h: 60 fill: #dc2626
}
test t { assert_no_overlap("#a", "#b") }
"##;
    let rep = VectorUxTestVm::run_all_dsl_suites(bad_overlap);
    assert!(!rep.all_passed());
    let st = &rep.cases[0].steps[0];
    assert_eq!(st.verb, "assert_no_overlap");
    assert!(
        !st.passed && st.detail.contains("Overlap violation"),
        "expected exact Overlap violation, got: {:?}",
        st
    );
    // Paired positive control: moving #b away MUST pass the exact same assertion!
    let good_overlap = bad_overlap.replace("x: 50 y: 30", "x: 150 y: 30");
    assert!(VectorUxTestVm::run_all_dsl_suites(&good_overlap).all_passed());

    // 2. Containment: MUST fail with "overflows parent"
    let bad_contain = r##"
screen s title: "Contain" viewport: 400x300 {
    panel #outer x: 20 y: 20 w: 100 h: 80 fill: #1e293b {
        rect #escaped x: 200 y: 10 w: 60 h: 40 fill: #38bdf8
    }
}
test t { assert_contained_in("#escaped", "#outer") }
"##;
    let rep = VectorUxTestVm::run_all_dsl_suites(bad_contain);
    let st = &rep.cases[0].steps[0];
    assert!(
        !st.passed && st.detail.contains("overflows parent"),
        "expected exact overflows parent, got: {:?}",
        st
    );
    let good_contain = bad_contain.replace("x: 200 y: 10", "x: 30 y: 30");
    assert!(VectorUxTestVm::run_all_dsl_suites(&good_contain).all_passed());

    // 3. Occlusion + blocked click: MUST fail with "Occluded by"
    let bad_occ = r##"
screen s title: "Occluded" viewport: 400x300 {
    button #behind "Hidden" x: 40 y: 40 w: 120 h: 44 z: 0 fill: #2563eb
    panel #blocker x: 20 y: 20 w: 200 h: 120 z: 20 opaque: true fill: #0f172a
}
test t_occ { assert_not_occluded("#behind") }
test t_clk { click("#behind") }
"##;
    let rep = VectorUxTestVm::run_all_dsl_suites(bad_occ);
    assert!(
        !rep.cases[0].steps[0].passed
            && rep.cases[0].steps[0]
                .detail
                .to_ascii_lowercase()
                .contains("occluded"),
        "expected Occluded detail, got: {:?}",
        rep.cases[0].steps[0]
    );
    assert!(
        !rep.cases[1].steps[0].passed
            && rep.cases[1].steps[0]
                .detail
                .to_ascii_lowercase()
                .contains("occluded"),
        "expected click occluded detail, got: {:?}",
        rep.cases[1].steps[0]
    );

    // 4. WCAG low contrast: MUST fail with "WCAG contrast" and pass when high contrast
    let bad_wcag = r##"
screen s title: "LowContrast" viewport: 400x300 {
    button #bad_btn "Dim" x: 20 y: 20 w: 140 h: 44 fill: #555555 text_color: #666666
}
test t { assert_wcag_contrast("#bad_btn", 4.5) }
"##;
    let rep = VectorUxTestVm::run_all_dsl_suites(bad_wcag);
    let st = &rep.cases[0].steps[0];
    assert!(
        !st.passed && st.detail.contains("WCAG contrast"),
        "expected WCAG contrast detail, got: {:?}",
        st
    );
    let good_wcag = bad_wcag.replace("text_color: #666666", "text_color: #ffffff");
    assert!(VectorUxTestVm::run_all_dsl_suites(&good_wcag).all_passed());

    // 5. SDF outside: MUST fail with "SDF distance"
    let bad_sdf = r##"
screen s title: "Sdf" viewport: 400x300 {
    rect #box x: 20 y: 20 w: 80 h: 40 fill: #2563eb
}
test t { assert_sdf_contains("#box", 300, 250) }
"##;
    let rep = VectorUxTestVm::run_all_dsl_suites(bad_sdf);
    let st = &rep.cases[0].steps[0];
    assert!(
        !st.passed && st.detail.contains("SDF distance"),
        "expected SDF distance detail, got: {:?}",
        st
    );
    let good_sdf = bad_sdf.replace("300, 250", "60, 40");
    assert!(VectorUxTestVm::run_all_dsl_suites(&good_sdf).all_passed());

    // 6. Equation false AND missing-arg assert_equation() MUST NOT vacuously pass!
    let bad_eq = r##"
screen s title: "Eq" viewport: 400x300 {
    rect #r x: 10 y: 10 w: 40 h: 40
}
test t_false { assert_equation(1 + 1 == 3) }
test t_empty { assert_equation() }
"##;
    let rep = VectorUxTestVm::run_all_dsl_suites(bad_eq);
    assert!(
        !rep.cases[0].steps[0].passed && rep.cases[0].steps[0].detail.contains("false"),
        "expected false equation detail, got: {:?}",
        rep.cases[0].steps[0]
    );
    assert!(
        !rep.cases[1].passed && !rep.cases[1].steps.is_empty(),
        "empty assert_equation() MUST fail explicitly rather than vacuously passing! got: {:?}",
        rep.cases[1]
    );

    // 7. Bare unparenthesized step syntax in a `test` block MUST emit a clear parser diagnostic!
    let bare_syntax = r##"
screen s title: "Bare" viewport: 400x300 { rect #a x: 10 y: 10 w: 40 h: 40 }
test t_bare { assert_no_overlap #a #b }
"##;
    let compiled_bare = compile_dsl(bare_syntax);
    assert!(
        compiled_bare.has_errors(),
        "unparenthesized journey step args must emit a clear syntax error instead of silently running 0-arg steps!"
    );
}

#[test]
fn adv_02_vm_missing_selector_must_never_vacuously_pass_context_menu_excludes() {
    let dsl = r##"
screen s title: "Ctx" viewport: 400x300 {
    button #real_btn "Go" x: 20 y: 20 w: 120 h: 40 {
        context_menu {
            item "Delete All" action: emit("nuke")
        }
    }
}
test typo_selector {
    assert_context_menu_excludes("#nonexistent_typo", "Delete All")
}
test typo_scope_val {
    assert_scope_value("#nonexistent_typo", "anything", "val")
}
"##;
    let rep = VectorUxTestVm::run_all_dsl_suites(dsl);
    assert!(
        !rep.cases[0].passed,
        "ADV-02 BUG: assert_context_menu_excludes with nonexistent selector vacuously PASSED! {:?}",
        rep.cases[0]
    );
    assert!(
        !rep.cases[1].passed,
        "ADV-02 BUG: assert_scope_value with nonexistent selector degraded silently! {:?}",
        rep.cases[1]
    );
}

#[test]
fn adv_03_selector_engine_rejects_malformed_supports_gte_lte_and_guards_nan() {
    let dsl = r##"
screen s title: "Sel" viewport: 400x300 {
    button #b1 "One" x: 20 y: 20 w: 100 h: 40
    button #b2 "Two" x: 140 y: 20 w: 100 h: 40
}
"##;
    let bundle = compile_dsl(dsl);
    let mut world = RuntimeWorld::from_bundle(bundle);
    world.select("#b1").set_attr("priority", DslValue::Number(5.0));
    world.select("#b2").set_attr("priority", DslValue::Number(3.0));

    // 1. Garbage/unknown selectors MUST return 0 matches (NEVER universal match!)
    assert_eq!(
        world.select("???").count(),
        0,
        "garbage selector '???' must NOT match all entities"
    );
    assert_eq!(
        world.select("button:nonexistent_pseudo").count(),
        0,
        "unknown pseudo selector must NOT match all buttons"
    );
    assert_eq!(
        world.select("[priority=5").count(),
        0,
        "unclosed attribute bracket must NOT match"
    );

    // 2. `>=` and `<=` attribute selectors MUST work!
    assert_eq!(
        world.select("[priority>=5]").count(),
        1,
        "[priority>=5] must match #b1 (priority=5)"
    );
    assert_eq!(
        world.select("[priority<=3]").count(),
        1,
        "[priority<=3] must match #b2 (priority=3)"
    );
    assert_eq!(
        world.select("[priority>=3]").count(),
        2,
        "[priority>=3] must match both #b1 and #b2"
    );

    // 3. UTF-8 multibyte character in selector must NEVER panic!
    assert_eq!(world.select("button#שלום🚀").count(), 0);

    // 4. NaN / Inf guard in scale/translate/move_to/set_opacity!
    let before_aabb = world.entity_by_dom_id("b1").unwrap().aabb_3d(world.contour_segs());
    world
        .select("#b1")
        .scale(f64::NAN, f64::NAN, f64::NAN)
        .translate(f64::NAN, f64::INFINITY, 0.0)
        .move_to(f64::NAN, 50.0, 0.0)
        .set_opacity(f64::NAN);
    let after_aabb = world.entity_by_dom_id("b1").unwrap().aabb_3d(world.contour_segs());
    assert!(
        after_aabb.min.x.is_finite()
            && after_aabb.max.x.is_finite()
            && abs_f64(after_aabb.min.x - before_aabb.min.x) < 1e-9,
        "NaN/Inf mutations must be rejected without corrupting AABB! before={:?}, after={:?}",
        before_aabb,
        after_aabb
    );
}

#[test]
fn adv_04_sdf_and_aabb_remain_mathematically_consistent_under_scale() {
    let bundle = compile_dsl("screen s title: \"Scale\" viewport: 800x600 { }");
    let mut world = RuntimeWorld::from_bundle(bundle);
    let sph_id = world.spawn_entity(
        "scaled_orb",
        "sphere",
        None,
        PrimitiveGeom::Sphere {
            center: Vec3::new(300.0, 200.0, 10.0),
            radius: 20.0,
        },
        OklchColor::new(0.7, 0.18, 2.5, 1.0),
        None,
        ScopeLevel::Element,
    );

    // Scale 2.0x in-place: center stays (300, 200, 10), radius doubles to 40.0!
    world.select("#scaled_orb").scale(2.0, 2.0, 2.0);
    let segs = world.contour_segs().to_vec();
    let ent = &world.entities[&sph_id];
    let aabb = ent.aabb_3d(&segs);
    assert!(abs_f64((aabb.max.x - aabb.min.x) - 80.0) < 1e-6);

    // Center SDF must be -40.0 (inside!), NOT shifted to (600, 400, 20)!
    let d_center = ent.evaluate_sdf_world(Vec3::new(300.0, 200.0, 10.0), &segs);
    assert!(
        abs_f64(d_center - (-40.0)) < 1e-6,
        "ADV-04 BUG: scaled sphere center SDF drifted to {} instead of -40.0!",
        d_center
    );
    assert_eq!(
        world.hit_test_2d(330.0, 200.0),
        Some(sph_id),
        "hit_test_2d must hit scaled sphere at r=30 from center"
    );
}

#[test]
fn adv_05_navigation_graph_detects_dangling_targets_and_runs_on_enter_on_leave_on_back() {
    // 1. Dangling target viewport MUST fail verify_navigation_graph!
    let bad_nav = r##"
navigation {
    initial: home
    viewport home title: "Home" route: "/" screen: s {
        on "broken" -> nonexistent_viewport
    }
}
screen s title: "Home" viewport: 400x300 { rect #r x: 10 y: 10 w: 40 h: 40 }
"##;
    let w_bad = RuntimeWorld::from_bundle(compile_dsl(bad_nav));
    let audit = w_bad.nav.verify_navigation_graph();
    assert!(
        !audit.valid && audit.dangling_targets == vec![String::from("home->nonexistent_viewport")],
        "ADV-05 BUG: verify_navigation_graph ignored dangling target 'nonexistent_viewport'! {:?}",
        audit
    );

    // 1b. History serialization round-trip (used by WASM32 IDE cross-frame persistence!)
    let nav_hist_dsl = r##"
navigation {
    initial: home
    viewport home title: "Home" route: "/" screen: s {
        on_leave { emit("left.home") }
        on_enter { emit("entered.home") }
        on "next" -> detail
    }
    viewport detail title: "Detail" route: "/detail" screen: s parent: home {
        on_enter { emit("entered.detail") }
        on_leave { emit("left.detail") }
        on "back" -> back()
    }
}
screen s title: "Home" viewport: 400x300 { rect #r x: 10 y: 10 w: 40 h: 40 }
"##;
    let mut w_hist = RuntimeWorld::from_bundle(compile_dsl(nav_hist_dsl));
    assert!(matches!(w_hist.navigate("next"), NavigationOutcome::Transitioned { .. }));
    let compact = w_hist.nav.serialize_history_compact();
    let mut w_restored = RuntimeWorld::from_bundle(compile_dsl(nav_hist_dsl));
    assert!(w_restored.nav.restore_history_compact(&compact));
    assert_eq!(w_restored.nav.pointer.viewport_id, "detail");
    assert!(matches!(w_restored.navigate_back(), NavigationOutcome::Transitioned { .. }));
    assert_eq!(w_restored.nav.pointer.viewport_id, "home");
    assert!(
        w_restored
            .events
            .history
            .iter()
            .any(|e| e.kind.as_event_name() == "left.detail")
            && w_restored
                .events
                .history
                .iter()
                .any(|e| e.kind.as_event_name() == "entered.home"),
        "on_leave and on_enter lifecycle actions must run on back()"
    );

    // 2. Context menu item execution preserves clicked target entity's scope!
    let ctx_dsl = r##"
screen s title: "CtxTarget" viewport: 400x300 {
    button #my_btn "Before" x: 20 y: 20 w: 120 h: 40 {
        context_menu {
            item "Rename Self" action: set_prop(text, "Renamed!")
        }
    }
}
"##;
    let mut w_ctx = RuntimeWorld::from_bundle(compile_dsl(ctx_dsl));
    let bid = w_ctx.select("#my_btn").ids()[0];
    let items = w_ctx.resolve_context_menu(Some(bid));
    assert!(items.iter().any(|i| i.label == "Rename Self"));
    assert!(w_ctx.execute_context_menu_item("Rename Self"));
    let txt = w_ctx.entities[&bid]
        .node
        .text
        .as_ref()
        .map(|t| t.content.as_str());
    assert_eq!(
        txt,
        Some("Renamed!"),
        "ADV-05 BUG: execute_context_menu_item lost target entity when invoking element-scoped action!"
    );
}

#[test]
fn adv_06_vector_foundry_renders_all_printable_ascii_code_glyphs_including_braces_and_dollar() {
    // Every single printable ASCII glyph 0x21..=0x7E (94 chars) MUST produce > 0 triangles
    // across all 4 typographic masters — especially `{`, `}`, `$`, `@`, `;`, `\`, `~`, `` ` ``!
    for style_id in 0..VECTOR_FONT_COUNT {
        let mut cache = GlyphMeshCache::new(style_id);
        for code in 33u8..=126u8 {
            let ch = code as char;
            let mesh = cache.get_ascii(ch);
            assert!(
                !mesh.tris.is_empty(),
                "ADV-06 BUG: master {} rendered 0 triangles for ASCII code char '{}' (0x{:02X})!",
                style_id,
                ch,
                code
            );
            assert!(mesh.advance > 0.15);
            for t in &mesh.tris {
                for p in [t.p0, t.p1, t.p2] {
                    assert!(p[0].is_finite() && p[1].is_finite());
                }
            }
        }
    }
}

#[test]
fn adv_09_event_bus_backpressure_cap_and_infinite_loop_bomb_protection() {
    let mut world = RuntimeWorld::from_bundle(compile_dsl(
        "screen s title: \"Bus\" viewport: 400x300 { button #b \"X\" x: 10 y: 10 w: 80 h: 30 { on ping { emit(\"ping\") } } }",
    ));

    // 1. schedule_after_ticks(0, ...) MUST honor MAX_EVENT_QUEUE backpressure cap!
    let path = world.scope_path_for_viewport();
    let enr = world.current_nav_enrichment(&path);
    for _ in 0..(vux_dsl::MAX_EVENT_QUEUE + 50) {
        world.events.schedule_after_ticks(
            0,
            EventKind::Custom(String::from("flood")),
            None,
            None,
            path.clone(),
            BTreeMap::new(),
            enr.clone(),
            None,
            None,
        );
    }
    assert!(
        world.events.pending_count() <= vux_dsl::MAX_EVENT_QUEUE,
        "ADV-09 BUG: schedule_after_ticks(0) exceeded MAX_EVENT_QUEUE ({} > {})",
        world.events.pending_count(),
        vux_dsl::MAX_EVENT_QUEUE
    );
    assert!(world.events.dropped_backpressure >= 50);

    // Clear flood, then test infinite self-emitting event loop bomb terminates cleanly at MAX_PUMP_ITERATIONS!
    world.events = vux_dsl::EventBus::new();
    let bid = world.select("#b").ids()[0];
    world.dispatch_event(EventKind::Custom(String::from("ping")), Some(bid), BTreeMap::new());
    assert!(
        world.events.total_dispatched <= vux_dsl::MAX_PUMP_ITERATIONS as u64,
        "infinite event bomb must terminate deterministically at MAX_PUMP_ITERATIONS"
    );
}

#[test]
fn adv_10_editor_tabstop_offset_shifting_and_viewport_preservation_on_live_edit() {
    // 1. Typing at tabstop 0 must shift subsequent tabstops so pressing Tab lands on exact tabstop 1!
    let mut ed = DslEditorSession::from_source(String::from(
        "screen s title: \"T\" viewport: 640x480 {\n    bu\n}\n",
    ));
    ed.cursor = ed.source.find("bu").unwrap() + 2;
    ed.refresh_intellisense(true);
    assert!(ed.accept_completion(), "must accept button snippet");
    // Initial snippet: `button #btn "Submit" w: 140 h: 38 ...` -> tabstop 0 is `btn`, tabstop 1 is `Submit`
    let before_type = ed.source.clone();
    assert!(before_type.contains("#btn \"Submit\""), "unexpected snippet: {}", before_type);
    ed.insert_str("_primary_cta"); // +12 bytes at tabstop 0!
    assert!(ed.source.contains("#btn_primary_cta \"Submit\""));
    ed.handle_key(KEY_TAB); // Jump to tabstop 1 (end of "Submit")!
    let expected_end = ed.source.find("Submit").unwrap() + "Submit".len();
    assert_eq!(
        ed.cursor, expected_end,
        "ADV-10 BUG: Tab after typing at tabstop 0 jumped to byte {} instead of {} (`{}`)",
        ed.cursor, expected_end, ed.source
    );

    // 2. Live editing while on `detail` viewport must preserve `detail` even if trigger name != viewport id!
    let mut nav_ed = DslEditorSession::from_source(String::from(
        r##"
navigation {
    initial: home
    viewport home title: "Home" route: "/" screen: s1 { on "go_sub" -> sub_view }
    viewport sub_view title: "Sub" route: "/sub" screen: s2 parent: home { on "back" -> home }
}
screen s1 title: "S1" viewport: 400x300 { rect #r1 x: 10 y: 10 w: 40 h: 40 }
screen s2 title: "S2" viewport: 400x300 { rect #r2 x: 10 y: 10 w: 40 h: 40 }
"##,
    ));
    assert!(matches!(
        nav_ed.world.navigate("go_sub"),
        NavigationOutcome::Transitioned { .. }
    ));
    assert_eq!(nav_ed.world.nav.pointer.viewport_id, "sub_view");
    nav_ed.recompile_live();
    assert_eq!(
        nav_ed.world.nav.pointer.viewport_id, "sub_view",
        "ADV-10 BUG: recompile_live lost active viewport when viewport_id != trigger name!"
    );
}

#[test]
fn adv_11_deep_coverage_combinators_stop_propagation_modals_forward_keyframes_and_catalog() {
    // Covers previously untested features: >, +, ~ combinators, :first-child/:last-child/:disabled,
    // stop_propagation, push_modal/pop_modal, forward(), animate KeyframeTracks, artifact/template catalog!
    let first_art = vux_render::all_artifacts().first().map(|a| a.id).unwrap();
    let first_tpl = vux_render::all_templates().first().map(|t| t.id).unwrap();
    let dsl = format!(
        r##"
navigation {{
    initial: v1
    viewport v1 title: "V1" route: "/v1" screen: s1 {{ on "next" -> v2 }}
    viewport v2 title: "V2" route: "/v2" screen: s1 parent: v1 {{ on "back" -> back() }}
}}
screen s1 title: "Deep" viewport: 640x480 {{
    panel #grp x: 20 y: 20 w: 400 h: 200 {{
        button #first "First" w: 90 h: 36 {{
            animate opacity {{ 0s: 0.2 linear, 1.0s: 1.0 linear }}
        }}
        button #second "Second" w: 90 h: 36 disabled: true
        button #third "Third" w: 90 h: 36
    }}
    artifact "{art}" #art1 x: 20 y: 240
    template "{tpl}" #tpl1 x: 260 y: 240
}}
"##,
        art = first_art,
        tpl = first_tpl
    );
    let bundle = compile_dsl(&dsl);
    assert!(!bundle.has_errors(), "{:?}", bundle.diagnostics);
    let mut world = RuntimeWorld::from_bundle(bundle);

    // Combinators: `>`, `+`, `~`, `:first-child`, `:last-child`, `:disabled`
    let id_first = world.select("#first").ids().to_vec();
    let id_second = world.select("#second").ids().to_vec();
    let id_third = world.select("#third").ids().to_vec();
    assert_eq!(world.select("#grp > button").count(), 3);
    assert_eq!(world.select("#first + button").ids().to_vec(), id_second);
    assert_eq!(world.select("#first ~ button").count(), 2);
    assert_eq!(world.select("#grp > button:first-child").ids().to_vec(), id_first);
    assert_eq!(world.select("#grp > button:last-child").ids().to_vec(), id_third);
    assert_eq!(world.select("button:disabled").ids().to_vec(), id_second);

    // Stop propagation via native callback at Element scope prevents Bubble delivery at Runtime!
    let first_id = world.select("#first").ids()[0];
    world.on_scope_event(ScopeKey::element("first"), "click", Box::new(|_env, act| {
        act.stop_propagation = true;
    }));
    let before_deliv = world.events.deliveries.len();
    world.dispatch_event(EventKind::Click, Some(first_id), BTreeMap::new());
    let new_click_delivs: Vec<_> = world.events.deliveries[before_deliv..]
        .iter()
        .filter(|d| d.event_name == "click")
        .collect();
    assert!(
        !new_click_delivs
            .iter()
            .any(|d| d.phase == vux_dsl::PropagationPhase::Bubble),
        "stop_propagation MUST halt all Bubble deliveries!"
    );

    // Modal stack + Back + Forward
    world.push_modal("confirm_dialog");
    assert_eq!(world.nav.pointer.modal_stack, vec![String::from("confirm_dialog")]);
    assert_eq!(world.pop_modal().as_deref(), Some("confirm_dialog"));
    assert!(world.nav.pointer.modal_stack.is_empty());

    assert!(matches!(world.navigate("next"), NavigationOutcome::Transitioned { .. }));
    assert_eq!(world.nav.pointer.viewport_id, "v2");
    assert!(matches!(world.navigate_back(), NavigationOutcome::Transitioned { .. }));
    assert_eq!(world.nav.pointer.viewport_id, "v1");
    assert!(matches!(world.navigate_forward(), NavigationOutcome::Transitioned { .. }));
    assert_eq!(world.nav.pointer.viewport_id, "v2");

    // Animate KeyframeTrack evaluates smoothly across ticks!
    world.tick(0.5);
    let mid_alpha = match world.entities[&first_id].node.material.fill {
        vux_math::PaintStyle::Solid(c) => c.a,
        _ => 0.0,
    };
    assert!(
        abs_f64(mid_alpha - 0.6) < 0.05,
        "expected linear opacity ~0.6 at t=0.5s, got {}",
        mid_alpha
    );

    // Apply all suggested fixes deduplication safety
    let (res, n) = apply_all_suggested_fixes("abc", &[]);
    assert_eq!(res, "abc");
    assert_eq!(n, 0);
}

#[test]
fn adv_12_mobile_ide_layout_zero_squish_zero_oob_and_pane_switching() {
    for (vw, vh) in [(390.0f64, 844.0f64), (360.0f64, 800.0f64), (400.0f64, 300.0f64)] {
        let mut sess = DslEditorSession::new_preset(3); // QuickFix lab (has diagnostic + APPLY FIX!)
        let mut render_mode = 0u32;

        for pane in [0u8, 1, 2] {
            sess.mobile_pane = pane;
            let lay = IdeLayout::compute_for_pane(vw, vh, pane);
            assert_eq!(lay.w, vw);
            assert_eq!(lay.h, vh);
            assert!(lay.mobile);

            let frame = render_dsl_ide_frame(&sess, vw, vh, render_mode, 0.0);
            assert!(frame.ui.data.iter().all(|v| v.is_finite()));
            for (z, lbl) in &frame.hit_zones {
                assert!(
                    z.x >= -0.01
                        && z.y >= -0.01
                        && (z.x + z.w) <= (vw as f32) + 0.5
                        && (z.y + z.h) <= (vh as f32) + 0.5
                        && z.w > 0.0
                        && z.h > 0.0,
                    "IDE OOB hitZone '{}' rect=({},{},{},{}) at {}x{} pane={}",
                    lbl,
                    z.x,
                    z.y,
                    z.w,
                    z.h,
                    vw,
                    vh,
                    pane
                );
            }
        }

        // Open autocomplete & verify popup backdrop stays inside 390x844
        sess.mobile_pane = 1;
        sess.refresh_intellisense(true);
        sess.preview_right_click(20.0, 20.0, (vw as f32) - 5.0, (vh as f32) - 5.0);
        let f_pop = render_dsl_ide_frame(&sess, vw, vh, render_mode, 0.0);
        for (z, lbl) in &f_pop.hit_zones {
            assert!(
                z.x >= -0.01 && (z.x + z.w) <= (vw as f32) + 0.5,
                "Mobile popup hitZone '{}' overflowed right edge at {}x{}: {:?}",
                lbl,
                vw,
                vh,
                z
            );
        }

        // Click CODE -> VIEW -> SPLIT toolbar pills via handle_ide_pointer_down
        for (btn_id, expected_pane) in [
            (IDE_HIT_MOBILE_PANE_CODE, 1u8),
            (IDE_HIT_MOBILE_PANE_PREVIEW, 2u8),
            (IDE_HIT_MOBILE_PANE_SPLIT, 0u8),
        ] {
            let f_cur = render_dsl_ide_frame(&sess, vw, vh, render_mode, 0.0);
            let z = &f_cur
                .hit_zones
                .iter()
                .find(|(hz, _)| hz.id == btn_id)
                .unwrap_or_else(|| panic!("missing pane button {}", btn_id))
                .0;
            assert!(handle_ide_pointer_down(
                &mut sess,
                vw,
                vh,
                z.x + z.w * 0.5,
                z.y + z.h * 0.5,
                false,
                &mut render_mode,
            ));
            assert_eq!(sess.mobile_pane, expected_pane);
        }
    }

    // 390x844 SPLIT mode on DASH: mobile content-fit scaling + hit-test coordinate parity
    let mut dash = DslEditorSession::new_preset(0);
    dash.mobile_pane = 0;
    let mut mode = 0u32;
    let lay = IdeLayout::compute_for_pane(390.0, 844.0, 0);
    let (origin_x, stage_y, _, _, scale) = preview_stage_transform(&dash, &lay);
    assert!(
        scale > 0.50,
        "expected mobile SPLIT content-fit scale > 0.50, got {}",
        scale
    );
    let segs = dash.world.contour_segs();
    let (rx, ry, rw, rh) = dash
        .world
        .entity_order
        .iter()
        .filter_map(|eid| dash.world.entities.get(eid))
        .find(|e| e.node.text.as_ref().is_some_and(|t| t.content == "Inspect Detail"))
        .expect("missing Inspect Detail button in DASH preset")
        .rect_2d(segs);
    let mx = origin_x + (rx + rw * 0.5) * scale;
    let my = stage_y + (ry + rh * 0.5) * scale;
    assert!(
        mx >= lay.preview_x && mx <= lay.preview_x + lay.preview_w && my >= lay.preview_y && my <= lay.preview_y + lay.preview_h,
        "Inspect Detail screen target ({}, {}) outside preview bounds",
        mx,
        my
    );
    assert!(handle_ide_pointer_down(&mut dash, 390.0, 844.0, mx as f32, my as f32, false, &mut mode));
    assert_eq!(dash.world.nav.pointer.viewport_id, "detail");
}
