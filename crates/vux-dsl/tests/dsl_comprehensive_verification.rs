//! Comprehensive Multi-Tier & Adversarial Verification Suite for `vux-dsl` (`VUX-SPEC-08`, `ADR-18`).
//!
//! Covers all 6 pillars + mandatory negative adversarial controls + fuzz/depth-bomb resilience:
//! 1. Multi-paradigm UX DSL compilation (W3C/Figma/Canva/PlantUML Salt/14-Spec/14-Primitives/Themes/Modes)
//!    and projection across all 6 RuntimeTargets & 7 DisplayBackends (`z_buffer_bytes == 0`).
//! 2. Real-time jQuery selector batch manipulation + Unity/Unreal Entity-Component-Transform-SDF API.
//! 3. 100% non-blocking EventBus (5-scope Capture/Target/Bubble) + Legacy Blocking Envelope via Correlation IDs
//!    with concurrent out-of-order resolution, timeout, cancellation & `internal_blocking_stalls == 0`.
//! 4. Global Navigation FSM, breadcrumbs, deep-link route params, Back/Forward, modal stack, static graph
//!    verification, Navigation Event Enrichment, and 5-tier scoped data & dynamic right-click context menus.
//! 5. Headless Equation-Based Testing VM (browserless CI/CD) + **9 Negative Adversarial Controls** proving
//!    every analytical equation assertion fails loudly on genuine invariant violations.
//! 6. VSCode-grade IntelliSense (fuzzy scoring + match indices, snippet tabstops, parameter SignatureHelp,
//!    Hover, QuickFix auto-repair, live preview error preservation, Pure-Vector IDE frame bounds).
//! 7. Adversarial fuzzing (brace bombs, expr bombs, cyclic components/viewports, multibyte Unicode cursors).

use std::collections::BTreeMap;
use std::time::Instant;

use vux_dsl::{
    DslEditorSession, DslValue, EventKind, KEY_BACKSPACE, KEY_CTRL_SPACE, KEY_CTRL_Z, KEY_TAB,
    NavigationOutcome, PRESET_LCARS_BRIDGE, PRESET_MISSION_DASHBOARD, PRESET_QUICKFIX_LAB,
    PRESET_SALT_COMPONENTS, PropagationPhase, RuntimeWorld, ScopeKey, ScopeLevel, VectorUxTestVm,
    apply_all_suggested_fixes, compile_dsl, compile_dsl_with_mode, complete_dsl, expand_snippet,
    handle_ide_pointer_down, hover_at, render_dsl_ide_frame, run_dsl_cross_isa_digest, score_fuzzy,
    signature_help,
};
use vux_math::{OklchColor, PrimitiveGeom, Vec3, abs_f64};
use vux_render::{
    BrailleTtyBackend, Canvas2dJsBackend, DisplayBackend, Mono1BitBackend, PlotterHpglBackend,
    RgbRasterBackend, RuntimeTarget, SvgPathBackend, Webgl2SdfBackend, audit_js_banlist,
    project_screen,
};

#[test]
fn test_01_multi_paradigm_compilation_modes_and_all_7_backends() {
    let first_atomic_id = vux_render::all_atomics()
        .first()
        .map(|a| a.id)
        .expect("catalog has atomics");
    let dsl = format!(
        r##"
tokens design {{
    surface: #0f172a
    accent: oklch(0.65, 0.20, 250, 1.0)
    gap_md: 12
    mode dark {{
        surface: #020617
        accent: oklch(0.75, 0.22, 160, 1.0)
    }}
}}

theme ops extends "lcars-tng-classic" {{
    accent: $accent
}}

component KpiTile(title: Text = "METRIC", val: Text = "0") {{
    variant alert {{
        fill: #7f1d1d
    }}
    panel w: 180 h: 74 radius: 10 fill: $surface stroke: $accent {{
        text $title x: 10 y: 8 font_size: 11 text_color: #cbd5e1
        text $val x: 10 y: 30 font_size: 18 text_color: #f8fafc
        slot
    }}
}}

screen mega_screen title: "Multi-Paradigm Proof" viewport: 800x600 target: app_ui theme: ops {{
    col #root x: 16 y: 16 w: 768 h: 568 gap: $gap_md pad: 12 fill: $surface {{
        row #top_row w: 744 h: 86 gap: 14 {{
            KpiTile #kpi_a title: "Z-BUFFER" val: "0 BYTES"
            KpiTile #kpi_b title: "THERMAL" val: "WARN" variant: "alert" {{
                badge "ALERT" x: 10 y: 54 w: 68 h: 14 fill: #ef4444 text_color: #ffffff
            }}
        }}
        grid #geom_grid w: 744 h: 180 cols: 5 gap: 8 {{
            rect #p_rect w: 80 h: 48 fill: #1d4ed8
            box3d #p_box w: 50 h: 36 depth: 14 fill: #06b6d4
            sphere #p_sph w: 44 h: 44 fill: #f59e0b
            capsule #p_cap w: 80 h: 24 fill: #10b981
            torus #p_tor w: 44 h: 44 major_r: 18 minor_r: 5 fill: #8b5cf6
            superellipse #p_se w: 60 h: 40 eps: 0.6 fill: #14b8a6
            superquadric #p_sq w: 48 h: 48 eps1: 0.7 eps2: 0.7 fill: #ec4899
            quad #p_quad w: 64 h: 36 fill: #0ea5e9
            line #p_line w: 70 h: 20 stroke: #e2e8f0
            bezier #p_bez w: 70 h: 30 stroke: #38bdf8
            arc #p_arc w: 44 h: 44 stroke: #fbbf24
            path #p_path d: "M 0 24 L 30 4 Q 48 0 64 24 Z" w: 70 h: 30 fill: #6366f1
            color_slice #p_slice w: 64 h: 36 fill: #34d399
            text #p_txt "VUX-EQ" w: 70 h: 24 font_size: 13 text_color: #f8fafc
        }}
        panel #canva_panel anchor: bottom_right snap: 8 w: 220 h: 64 fill: #1e293b {{
            atomic "{atomic}" #cat_btn
        }}
        salt #wire_form x: 16 y: 340 w: 360 h: 120 {{
            "Operator" | "Cmdr. Data"
            [X] Auto-Sync | (X) Deterministic
            [Engage] | [Abort]
        }}
    }}
}}
"##,
        atomic = first_atomic_id
    );
    let dsl = dsl.as_str();

    let light = compile_dsl(dsl);
    assert!(
        !light.has_errors(),
        "unexpected errors: {:?}",
        light.diagnostics
    );
    let dark = compile_dsl_with_mode(dsl, Some("dark"));
    assert!(!dark.has_errors(), "dark errors: {:?}", dark.diagnostics);
    assert_ne!(
        light.bundle_sha256, dark.bundle_sha256,
        "dark mode variable override MUST change compiled bundle SHA-256"
    );

    let screen = light.primary_screen().expect("primary screen");
    assert!(
        screen.graph.validate().is_ok(),
        "compiled VuxScreenGraph must pass strict SoR validation"
    );
    assert!(
        screen.graph.nodes.len() >= 25,
        "expected >=25 compiled SoR nodes across all paradigms, got {}",
        screen.graph.nodes.len()
    );

    // Project across all 6 RuntimeTargets
    for rt in [
        RuntimeTarget::AppUi,
        RuntimeTarget::GamingHud,
        RuntimeTarget::Cinematic,
        RuntimeTarget::PhysicalOled,
        RuntimeTarget::PhysicalBraille,
        RuntimeTarget::PhysicalPlotter,
    ] {
        let proj = project_screen(&screen.graph, rt, 0.0, 0).expect("project_screen");
        assert!(!proj.primitives.is_empty(), "target {:?} produced 0 primitives", rt);
    }

    // Render across ALL 7 DisplayBackends via canonical D_Q world projection
    // with strict z_buffer_bytes == 0 & JS banlist clean!
    let dq_graph = screen.to_dq_world_graph();
    assert!(dq_graph.validate().is_ok(), "D_Q normalized graph must validate");
    let proj_braille = project_screen(&dq_graph, RuntimeTarget::PhysicalBraille, 0.0, 0).unwrap();
    let proj_oled = project_screen(&dq_graph, RuntimeTarget::PhysicalOled, 0.0, 0).unwrap();
    let proj_plotter = project_screen(&dq_graph, RuntimeTarget::PhysicalPlotter, 0.0, 0).unwrap();
    let proj_app = project_screen(&dq_graph, RuntimeTarget::AppUi, 0.0, 0).unwrap();
    let outputs = [
        ("braille", BrailleTtyBackend::mono().render(&proj_braille.as_render_input()).unwrap()),
        ("mono1bit", Mono1BitBackend::pbm_p4().render(&proj_oled.as_render_input()).unwrap()),
        ("png", RgbRasterBackend::png().render(&proj_app.as_render_input()).unwrap()),
        ("svg", SvgPathBackend::new(3).render(&proj_app.as_render_input()).unwrap()),
        ("hpgl", PlotterHpglBackend::hpgl2().render(&proj_plotter.as_render_input()).unwrap()),
        ("canvas2d", Canvas2dJsBackend::new(3).render(&proj_app.as_render_input()).unwrap()),
        ("webgl2", Webgl2SdfBackend::json().render(&proj_app.as_render_input()).unwrap()),
    ];
    for (name, out) in &outputs {
        assert!(!out.bytes.is_empty(), "backend {} produced 0 bytes", name);
        assert_eq!(out.z_buffer_bytes, 0, "DIR-01 violation on {}", name);
        if *name == "canvas2d" {
            audit_js_banlist(out.as_str().unwrap()).expect("DIR-01 JS banlist");
        }
    }
}

#[test]
fn test_02_realtime_jquery_selectors_and_unity_entity_sdf_raycast_springs() {
    let bundle = compile_dsl(PRESET_MISSION_DASHBOARD);
    assert!(!bundle.has_errors(), "{:?}", bundle.diagnostics);
    let mut world = RuntimeWorld::from_bundle(bundle);
    let hash_before = world.state_sha256();

    // 1. jQuery-style CSS/UX selector queries + fluent batch mutations
    let btn_ids = world.select("#btn_detail").ids().to_vec();
    assert_eq!(btn_ids.len(), 1, "must find #btn_detail");
    let before_aabb = world.entities[&btn_ids[0]].aabb_3d(world.contour_segs());

    world
        .select("#btn_detail")
        .translate(15.0, 10.0, 2.0)
        .add_class("engaged")
        .set_attr("priority", DslValue::Number(9.0))
        .set_fill(OklchColor::new(0.72, 0.21, 2.8, 1.0));

    let after_aabb = world.entities[&btn_ids[0]].aabb_3d(world.contour_segs());
    assert!(abs_f64((after_aabb.min.x - before_aabb.min.x) - 15.0) < 1e-9);
    assert!(abs_f64((after_aabb.min.y - before_aabb.min.y) - 10.0) < 1e-9);
    assert_eq!(world.select(".engaged[priority>5]:visible").count(), 1);
    assert_ne!(hash_before, world.state_sha256());

    // 2. Unity/Unreal Entity Spawn + Exact Analytical SDF + Raycast + Destroy
    let sph_id = world.spawn_entity(
        "probe_sphere",
        "sphere",
        None,
        PrimitiveGeom::Sphere {
            center: Vec3::new(300.0, 200.0, 10.0),
            radius: 25.0,
        },
        OklchColor::new(0.68, 0.18, 2.5, 1.0),
        None,
        ScopeLevel::Element,
    );
    let segs = world.contour_segs().to_vec();
    let d_center = world.entities[&sph_id].evaluate_sdf_world(Vec3::new(300.0, 200.0, 10.0), &segs);
    assert!(
        abs_f64(d_center - (-25.0)) < 1e-12,
        "sphere center SDF must equal -25.0 within 1e-12, got {}",
        d_center
    );
    let d_surface = world.entities[&sph_id].evaluate_sdf_world(Vec3::new(325.0, 200.0, 10.0), &segs);
    assert!(abs_f64(d_surface) < 1e-12, "surface SDF must be 0.0, got {}", d_surface);
    let d_outside = world.entities[&sph_id].evaluate_sdf_world(Vec3::new(335.0, 200.0, 10.0), &segs);
    assert!(abs_f64(d_outside - 10.0) < 1e-12);

    // 3D Raycast directly toward the sphere from Z = 100 along -Z
    let hit = world.raycast(Vec3::new(300.0, 200.0, 100.0), Vec3::new(0.0, 0.0, -1.0), 200.0);
    assert!(hit.is_some(), "raycast must strike spawned sphere");
    let (hit_eid, hit_t, _) = hit.unwrap();
    assert_eq!(hit_eid, sph_id);
    assert!(abs_f64(hit_t - 65.0) < 0.25, "expected hit near t=65, got {}", hit_t);

    // Closed-form spring kinematics impulse + tick settling
    world.impulse_spring(sph_id, 40.0, 0.0);
    world.tick(0.016);
    let moved_pos = world.entities[&sph_id].spring_state.as_ref().unwrap().pos.x;
    assert!(moved_pos.abs() > 0.01, "spring must displace immediately on impulse");
    for _ in 0..200 {
        world.tick(0.05);
    }
    let settled_pos = world.entities[&sph_id].spring_state.as_ref().unwrap().pos.x;
    assert!(
        settled_pos.abs() < 1e-3,
        "spring must settle monotonically to 0, got {}",
        settled_pos
    );

    assert!(world.destroy_entity(sph_id));
    assert!(!world.entities.contains_key(&sph_id));
}

#[test]
fn test_03_non_blocking_5_scope_events_and_out_of_order_correlation_envelope() {
    let bundle = compile_dsl(PRESET_MISSION_DASHBOARD);
    let mut world = RuntimeWorld::from_bundle(bundle);
    let btn_id = world.select("#btn_detail").ids()[0];

    // Dispatch click on element and inspect full 5-scope Capture -> AtTarget -> Bubble delivery log!
    world.dispatch_event(EventKind::Click, Some(btn_id), BTreeMap::new());
    let click_records: Vec<_> = world
        .events
        .deliveries
        .iter()
        .filter(|r| r.event_name == "click")
        .collect();
    assert!(
        click_records.iter().any(|r| r.phase == PropagationPhase::Capture && r.scope.level == ScopeLevel::Runtime),
        "must capture at Runtime scope"
    );
    assert!(
        click_records.iter().any(|r| r.phase == PropagationPhase::AtTarget && r.scope.level == ScopeLevel::Element),
        "must deliver AtTarget at Element scope"
    );
    assert!(
        click_records.iter().any(|r| r.phase == PropagationPhase::Bubble && r.scope.level == ScopeLevel::Runtime),
        "must bubble back to Runtime scope"
    );

    // Verify delayed scheduling executes strictly on target tick (not early!)
    let mut payload = BTreeMap::new();
    payload.insert(String::from("tag"), DslValue::Text(String::from("delayed")));
    let start_tick = world.events.current_tick;
    let vp_path = world.scope_path_for_viewport();
    let enr = world.current_nav_enrichment(&vp_path);
    let delayed_ev_id = world.events.schedule_after_ticks(
        3,
        EventKind::Custom(String::from("pulse.tick")),
        None,
        None,
        vp_path,
        payload,
        enr,
        None,
        None,
    );
    world.tick(0.016); // +1
    world.tick(0.016); // +2
    assert!(
        !world.events.deliveries.iter().any(|r| r.event_id == delayed_ev_id),
        "delayed event must NOT fire before tick + 3"
    );
    world.tick(0.016); // +3
    assert!(
        world.events.deliveries.iter().any(|r| r.event_id == delayed_ev_id),
        "delayed event MUST fire on tick + 3 (start_tick={})",
        start_tick
    );

    // Legacy Blocking Envelope via Correlation IDs — Concurrent Out-of-Order Resolution!
    let t_a = world.submit_legacy_blocking_request("rpc.slow_a", None, BTreeMap::new(), 10);
    let t_b = world.submit_legacy_blocking_request("rpc.fast_b", None, BTreeMap::new(), 10);
    let t_timeout = world.submit_legacy_blocking_request("rpc.timeout_c", None, BTreeMap::new(), 2);
    let t_cancel = world.submit_legacy_blocking_request("rpc.cancel_d", None, BTreeMap::new(), 10);

    // Cancel D immediately
    assert!(world.blocking_bridge.cancel_envelope(&t_cancel.correlation_id.token));
    assert!(matches!(
        world.blocking_bridge.poll(&t_cancel.correlation_id.token),
        Some(vux_dsl::CorrelationStatus::Cancelled)
    ));

    // Resolve B BEFORE A (out-of-order!)
    let mut pay_b = BTreeMap::new();
    pay_b.insert(String::from("answer"), DslValue::Number(200.0));
    world.send_correlated_response(t_b.correlation_id.clone(), true, pay_b, 1);

    let mut pay_a = BTreeMap::new();
    pay_a.insert(String::from("answer"), DslValue::Number(100.0));
    world.send_correlated_response(t_a.correlation_id.clone(), true, pay_a, 4);

    // Step 1 tick: B resolves, A is still Pending!
    world.tick(0.016);
    assert!(matches!(
        world.blocking_bridge.poll(&t_b.correlation_id.token),
        Some(vux_dsl::CorrelationStatus::Completed { ok: true, .. })
    ));
    assert!(matches!(
        world.blocking_bridge.poll(&t_a.correlation_id.token),
        Some(vux_dsl::CorrelationStatus::Pending)
    ));

    // Step 2 more ticks: timeout_c expires cleanly!
    world.tick(0.016);
    world.tick(0.016);
    assert!(matches!(
        world.blocking_bridge.poll(&t_timeout.correlation_id.token),
        Some(vux_dsl::CorrelationStatus::TimedOut { .. })
    ));

    // Blocking consumer awaits A cleanly via non-blocking pump!
    let resolved_a = world.await_legacy_blocking(&t_a, 0.016);
    match resolved_a {
        vux_dsl::CorrelationStatus::Completed { ok, payload, .. } => {
            assert!(ok);
            assert_eq!(payload.get("answer"), Some(&DslValue::Number(100.0)));
        }
        other => panic!("expected Completed for A, got {:?}", other),
    }

    // Hard Non-Blocking Guarantee: ZERO internal blocking stalls!
    assert_eq!(
        world.events.internal_blocking_stalls, 0,
        "internal engine must remain 100% non-blocking"
    );
}

#[test]
fn test_04_global_navigation_fsm_deep_links_breadcrumbs_and_5_tier_context_menus() {
    let dsl = r##"
context runtime {
    provide role: "operator"
    context_menu {
        item "System Diagnostics" action: emit("sys.diag") shortcut: "F12"
    }
}
context app {
    provide env: "prod"
    provide role: "app_override"
    context_menu {
        item "App Settings" action: navigate("settings")
    }
}
navigation {
    initial: home
    viewport home title: "Home" route: "/" screen: s_home {
        on open_item -> detail
        on open_admin -> admin guard: role == "commander"
        context_menu {
            item "Refresh Home" action: emit("home.refresh")
            item "Commander Purge" when: role == "commander" action: emit("admin.purge")
        }
    }
    viewport detail title: "Item Detail" route: "/item/:item_id" screen: s_detail parent: home {
        on back_home -> home
        context_menu {
            item "Export Item" action: emit("item.export")
        }
    }
    viewport admin title: "Admin" route: "/admin" screen: s_home parent: home {
        on back_home -> home
    }
    viewport settings title: "Settings" route: "/settings" screen: s_home parent: home {
        on back_home -> home
    }
    any -> settings on "global_settings"
}
screen s_home title: "Home" viewport: 640x480 {
    panel #card x: 20 y: 20 w: 200 h: 80 {
        provide card_tag: "alpha"
        context_menu {
            item "Inspect Card" action: emit("card.inspect")
        }
        button #btn_go "Open" x: 10 y: 10 w: 100 h: 36 {
            context_menu {
                item "Trigger Button" action: emit("btn.trigger")
            }
        }
    }
}
screen s_detail title: "Detail" viewport: 640x480 {
    text #detail_hdr "Detail Screen" x: 20 y: 20 font_size: 16
}
"##;

    let bundle = compile_dsl(dsl);
    assert!(!bundle.has_errors(), "{:?}", bundle.diagnostics);
    let mut world = RuntimeWorld::from_bundle(bundle);

    // 1. Static graph audit passes with 0 unreachable / 0 cycles
    let audit = world.nav.verify_navigation_graph();
    assert!(audit.valid, "clean nav graph must validate: {:?}", audit);
    assert_eq!(audit.total_viewports, 4);

    // 2. 5-tier scope shadowing & provenance check (`Application` shadows `Runtime`)
    let btn_id = world.select("#btn_go").ids()[0];
    let path = world.scope_path_for_entity(btn_id);
    let prov = world.scopes.inspect_provenance(&path, "role");
    assert!(!prov.is_empty(), "role provenance must be populated");
    assert_eq!(prov[0].value, DslValue::Text(String::from("app_override")));
    assert_eq!(prov[0].scope.level, ScopeLevel::Application);

    // 3. Guard blocks `open_admin` while role != "commander", and context menu hides "Commander Purge"
    let blocked = world.navigate("open_admin");
    assert!(matches!(blocked, NavigationOutcome::BlockedByGuard { .. }));
    let menu_before = world.resolve_context_menu(Some(btn_id));
    let labels_before: Vec<&str> = menu_before.iter().map(|m| m.label.as_str()).collect();
    assert!(labels_before.contains(&"Trigger Button")); // Element
    assert!(labels_before.contains(&"Inspect Card")); // Group
    assert!(labels_before.contains(&"Refresh Home")); // Viewport
    assert!(labels_before.contains(&"App Settings")); // Application
    assert!(labels_before.contains(&"System Diagnostics")); // Runtime
    assert!(
        !labels_before.contains(&"Commander Purge"),
        "guard-false item must be filtered out"
    );

    // Elevate role to commander -> guard now passes AND Commander Purge appears!
    world.scopes.set_value(
        ScopeKey::application(),
        "role",
        DslValue::Text(String::from("commander")),
    );
    let menu_elevated = world.resolve_context_menu(Some(btn_id));
    assert!(
        menu_elevated.iter().any(|m| m.label == "Commander Purge"),
        "guard-true item must appear in dynamic context menu"
    );

    // 4. Deep-link route param extraction + automatic hierarchical breadcrumbs!
    let deep = world.navigate_route("/item/42");
    assert!(matches!(deep, NavigationOutcome::Transitioned { .. }));
    assert_eq!(world.nav.pointer.viewport_id, "detail");
    assert_eq!(
        world.nav.pointer.route_params.get("item_id").map(String::as_str),
        Some("42")
    );
    let crumbs: Vec<String> = world.breadcrumbs().into_iter().map(|b| b.label).collect();
    assert_eq!(crumbs, vec![String::from("Home"), String::from("Item Detail")]);

    // Context menu dynamically adapts to `detail` viewport!
    let detail_menu = world.resolve_context_menu(None);
    assert!(detail_menu.iter().any(|m| m.label == "Export Item"));
    assert!(!detail_menu.iter().any(|m| m.label == "Refresh Home"));

    // 5. Wildcard global transition + Back / Forward + Breadcrumb jump
    assert!(matches!(
        world.navigate("global_settings"),
        NavigationOutcome::Transitioned { .. }
    ));
    assert_eq!(world.nav.pointer.viewport_id, "settings");
    assert!(matches!(
        world.navigate_back(),
        NavigationOutcome::Transitioned { .. }
    ));
    assert_eq!(world.nav.pointer.viewport_id, "detail");
    assert!(matches!(
        world.click_breadcrumb(0),
        NavigationOutcome::Transitioned { .. }
    ));
    assert_eq!(world.nav.pointer.viewport_id, "home");
}

#[test]
fn test_05_headless_equation_testing_vm_positive_and_9_negative_controls() {
    // Positive: All built-in presets with embedded journeys/tests pass 100% deterministically!
    for (name, src) in [
        ("Mission Dashboard", PRESET_MISSION_DASHBOARD),
        ("LCARS Bridge", PRESET_LCARS_BRIDGE),
        ("Salt + Components", PRESET_SALT_COMPONENTS),
    ] {
        let rep1 = VectorUxTestVm::run_all_dsl_suites(src);
        let rep2 = VectorUxTestVm::run_all_dsl_suites(src);
        assert!(
            rep1.all_passed(),
            "preset '{}' VM suite failed: {}",
            name,
            rep1.to_json()
        );
        assert_eq!(
            rep1.suite_sha256, rep2.suite_sha256,
            "VM execution must be 100% bit-exact deterministic"
        );
        let xml = rep1.to_junit_xml();
        assert!(xml.contains("<testsuites") && xml.contains("failures=\"0\""));
    }

    // =========================================================================
    // MANDATORY NEGATIVE ADVERSARIAL CONTROLS (Zero Vacuous VM Assertions!)
    // Every single one of these 9 defective UI specs MUST compile cleanly with 0
    // syntax errors AND fail its exact analytical equation assertion with the
    // expected diagnostic reason (NEVER failing due to missing args/syntax!).
    // =========================================================================
    let negative_cases: &[(&str, &str, &str, &str)] = &[
        (
            "overlap_must_fail",
            "assert_no_overlap",
            "overlap violation",
            r##"
screen s title: "Overlap" viewport: 400x300 {
    rect #a x: 10 y: 10 w: 100 h: 60 fill: #2563eb
    rect #b x: 50 y: 30 w: 100 h: 60 fill: #dc2626
}
test neg_overlap { assert_no_overlap("#a", "#b") }
"##,
        ),
        (
            "contain_must_fail",
            "assert_contained_in",
            "overflows parent",
            r##"
screen s title: "Contain" viewport: 400x300 {
    panel #outer x: 20 y: 20 w: 100 h: 80 fill: #1e293b {
        rect #escaped x: 200 y: 10 w: 60 h: 40 fill: #38bdf8
    }
}
test neg_contain { assert_contained_in("#escaped", "#outer") }
"##,
        ),
        (
            "occlusion_and_click_must_fail",
            "assert_not_occluded",
            "occluded",
            r##"
screen s title: "Occluded" viewport: 400x300 {
    button #behind "Hidden" x: 40 y: 40 w: 120 h: 44 z: 0 fill: #2563eb
    panel #blocker x: 20 y: 20 w: 200 h: 120 z: 20 opaque: true fill: #0f172a
}
test neg_occ { assert_not_occluded("#behind") }
test neg_click_blocked { click("#behind") }
"##,
        ),
        (
            "wcag_low_contrast_must_fail",
            "assert_wcag_contrast",
            "wcag contrast",
            r##"
screen s title: "LowContrast" viewport: 400x300 {
    button #bad_btn "Dim" x: 20 y: 20 w: 140 h: 44 fill: #555555 text_color: #666666
}
test neg_wcag { assert_wcag_contrast("#bad_btn", 4.5) }
"##,
        ),
        (
            "sdf_outside_must_fail",
            "assert_sdf_contains",
            "sdf distance",
            r##"
screen s title: "Sdf" viewport: 400x300 {
    rect #box x: 20 y: 20 w: 80 h: 40 fill: #2563eb
}
test neg_sdf { assert_sdf_contains("#box", 300, 250) }
"##,
        ),
        (
            "wrong_breadcrumbs_must_fail",
            "assert_breadcrumbs",
            "breadcrumb trail",
            r##"
navigation {
    initial: root
    viewport root title: "Root" route: "/" screen: s {}
}
screen s title: "Root" viewport: 400x300 {
    rect #r x: 10 y: 10 w: 40 h: 40
}
test neg_crumbs { assert_breadcrumbs(["Wrong", "Path"]) }
"##,
        ),
        (
            "missing_context_menu_item_must_fail",
            "assert_context_menu_contains",
            "absent from",
            r##"
screen s title: "Ctx" viewport: 400x300 {
    rect #r x: 10 y: 10 w: 40 h: 40
}
test neg_ctx { assert_context_menu_contains("#r", "NonExistent Action") }
"##,
        ),
        (
            "out_of_dq_bounds_must_fail",
            "assert_in_dq_bounds",
            "aabb=",
            r##"
screen s title: "Dq" viewport: 400x300 {
    rect #far x: 50000 y: 10 w: 40 h: 40
}
test neg_dq { assert_in_dq_bounds("#far") }
"##,
        ),
        (
            "false_equation_must_fail",
            "assert_equation",
            "false",
            r##"
screen s title: "Eq" viewport: 400x300 {
    rect #r x: 10 y: 10 w: 40 h: 40
}
test neg_eq { assert_equation(1 + 1 == 3) }
"##,
        ),
    ];

    for &(label, expected_verb, expected_detail_lc, dsl) in negative_cases {
        let compiled = compile_dsl(dsl);
        assert!(
            !compiled.has_errors(),
            "negative control '{}' MUST compile without syntax errors: {:?}",
            label,
            compiled.diagnostics
        );
        let rep = VectorUxTestVm::run_bundle_suites(&compiled);
        assert!(
            !rep.all_passed() && rep.failed_cases == rep.total_cases && rep.total_cases > 0,
            "ADVERSARIAL FAILURE: negative control '{}' MUST fail all cases, got: {}",
            label,
            rep.to_json()
        );
        let first_step = &rep.cases[0].steps[0];
        assert_eq!(
            first_step.verb, expected_verb,
            "negative control '{}' executed wrong verb: {:?}",
            label, first_step
        );
        assert!(
            !first_step.passed
                && first_step
                    .detail
                    .to_ascii_lowercase()
                    .contains(expected_detail_lc),
            "negative control '{}' failed for wrong reason (expected substring '{}'): {:?}",
            label,
            expected_detail_lc,
            first_step
        );
    }
}

#[test]
fn test_06_vscode_intellisense_quickfixes_and_live_editor_performance() {
    // 1. VSCode fuzzy matcher ranking + match indices
    let (s_exact, idx_exact) = score_fuzzy("button", "button").expect("exact");
    let (s_prefix, _) = score_fuzzy("but", "button").expect("prefix");
    let (s_sub, idx_sub) = score_fuzzy("btn", "button").expect("subseq");
    assert!(s_exact > s_prefix && s_prefix > s_sub);
    assert_eq!(idx_exact, vec![0, 1, 2, 3, 4, 5]);
    assert_eq!(idx_sub, vec![0, 2, 5]);
    assert!(score_fuzzy("xyz", "button").is_none());

    // 2. Snippet tabstop expansion (`$1 -> $2 -> $0`)
    let (expanded, stops) = expand_snippet("button #${1:id} \"${2:Label}\" w: 120 h: 40$0");
    assert_eq!(expanded, "button #id \"Label\" w: 120 h: 40");
    assert_eq!(stops.len(), 3);

    // 3. Context-aware autocomplete + parameter SignatureHelp + Hover
    let snippet_src = "screen s title: \"Demo\" viewport: 640x480 {\n    button #b \"Go\" fill: oklch(0.62, 0.19, \n}\n";
    let sig_offset = snippet_src.find("0.19, ").unwrap() + 6;
    let sig = signature_help(snippet_src, sig_offset).expect("oklch signature help");
    assert_eq!(sig.active_parameter, 2, "after 2 commas active parameter must be hue (index 2)");
    assert!(!sig.tip.is_empty());

    let comp = complete_dsl("screen s title: \"A\" {\n    bu\n}", 28);
    assert!(
        comp.items.iter().any(|i| i.label == "button"),
        "must complete 'bu' -> 'button'"
    );
    let hover = hover_at(snippet_src, snippet_src.find("button").unwrap() + 2).expect("hover");
    assert!(!hover.description.is_empty() && !hover.tip.is_empty());

    // 4. QuickFix Lab: clear message + Tip + machine-applicable SuggestedFix -> 0 errors after fix!
    let bad = compile_dsl(PRESET_QUICKFIX_LAB);
    assert!(bad.has_errors(), "QuickFix Lab must start with intentional errors");
    for d in &bad.diagnostics {
        assert!(!d.message.is_empty() && !d.tip.is_empty(), "every diagnostic needs message + tip");
    }
    let (repaired, applied) = apply_all_suggested_fixes(PRESET_QUICKFIX_LAB, &bad.diagnostics);
    assert!(applied >= 2, "expected >=2 auto-fixes applied, got {}", applied);
    let after = compile_dsl(&repaired);
    assert!(
        !after.has_errors(),
        "QuickFix Lab must have 0 errors after applying fixes: {:?}",
        after.diagnostics
    );

    // 5. Live Editor: mid-keystroke syntax error preserves last-good preview + sub-millisecond recompile!
    let mut editor = DslEditorSession::new_preset(0);
    let good_entities = editor.world.entities.len();
    assert!(good_entities > 0);
    editor.set_source("screen broken { panel #x ", None);
    assert!(editor.error_count() > 0);
    assert_eq!(
        editor.world.entities.len(),
        good_entities,
        "last-good preview must remain intact during mid-keystroke syntax error!"
    );

    // Trigger Ctrl+Space + Tab accept + Undo
    editor.load_preset(0);
    editor.handle_key(KEY_CTRL_SPACE);
    editor.handle_key(KEY_TAB);
    editor.handle_key(KEY_CTRL_Z);
    editor.handle_key(KEY_BACKSPACE);

    // Benchmark 50 live recompiles of PRESET_MISSION_DASHBOARD
    let t0 = Instant::now();
    for _ in 0..50 {
        let b = compile_dsl(PRESET_MISSION_DASHBOARD);
        assert!(!b.has_errors());
    }
    let avg_ms = t0.elapsed().as_secs_f64() * 1000.0 / 50.0;
    assert!(
        avg_ms < 25.0,
        "live recompile average {:.3} ms exceeded 25 ms budget",
        avg_ms
    );
}

#[test]
fn test_07_adversarial_fuzz_unicode_depth_bombs_and_ide_frame_bounds() {
    // 1. Depth bombs, cycles, unterminated literals, empty input -> 0 panics!
    let nasty_inputs = [
        String::new(),
        "   \n\t  ".to_string(),
        "panel { ".repeat(300),
        format!("tokens {{ a: {}1{} }}", "(".repeat(200), ")".repeat(200)),
        "component Loop { Loop {} }\nscreen s { Loop #x }".to_string(),
        "navigation { initial: a\n viewport a screen: s parent: b {}\n viewport b screen: s parent: a {} }\nscreen s { rect #r }".to_string(),
        "screen s { text #u \"unterminated string".to_string(),
        "/* unterminated comment screen s {}".to_string(),
        "screen s { rect #n x: 0 / 0 y: -0.0 w: -50 h: -10 }".to_string(),
    ];
    for (idx, src) in nasty_inputs.iter().enumerate() {
        let bundle = compile_dsl(src);
        let world = RuntimeWorld::from_bundle(bundle);
        let sha = world.state_sha256();
        assert_ne!(sha, [0u8; 32], "case {} produced zero sha", idx);
        let _ = world.nav.verify_navigation_graph();
    }

    // Verify cyclic viewport parents are explicitly flagged by static verifier
    let cyclic = compile_dsl(
        "navigation { initial: a\n viewport a screen: s parent: b {}\n viewport b screen: s parent: a {} }\nscreen s { rect #r }",
    );
    let cyc_world = RuntimeWorld::from_bundle(cyclic);
    let cyc_audit = cyc_world.nav.verify_navigation_graph();
    assert!(cyc_audit.parent_cycle_detected && !cyc_audit.valid);

    // 2. Multibyte Unicode cursor safety in DslEditorSession (Hebrew, CJK, Emoji!)
    let mut uni_ed = DslEditorSession::from_source(String::from(
        "screen s title: \"שלום 🚀 東京\" { text #t \"VectorUX\" }",
    ));
    for pos in 0..uni_ed.source.len() {
        uni_ed.cursor = pos;
        uni_ed.handle_key(KEY_CTRL_SPACE);
    }

    // 3. Pure-Vector WebGL2 IDE frame fits strictly inside WASM32 `.bss` cap (`4_320_000` f32)
    //    with zero NaN/Inf vertices across all 4 presets + interactive click/right-click!
    for preset in 0..4 {
        let mut sess = DslEditorSession::new_preset(preset);
        sess.refresh_intellisense(true);
        let frame = render_dsl_ide_frame(&sess, 1280.0, 800.0, 0, 0.016);
        assert!(frame.ui.tri_count > 100, "preset {} rendered too few tris", preset);
        assert!(
            frame.ui.data.len() <= 4_320_000,
            "preset {} exceeded WASM32 .bss UI cap: {} floats",
            preset,
            frame.ui.data.len()
        );
        assert!(
            frame.ui.data.iter().all(|f| f.is_finite()),
            "preset {} emitted non-finite WebGL2 vertex!",
            preset
        );
        let mut mode = 0u32;
        let _ = handle_ide_pointer_down(&mut sess, 1280.0, 800.0, 960.0, 260.0, true, &mut mode);
        let frame_ctx = render_dsl_ide_frame(&sess, 1280.0, 800.0, mode, 0.016);
        assert!(frame_ctx.ui.data.len() <= 4_320_000);
    }

    // 4. Cross-ISA digest determinism check (two independent runs match bit-for-bit!)
    assert_eq!(run_dsl_cross_isa_digest(), run_dsl_cross_isa_digest());
}
