//! VectorUX v2.0 Step 5 Verification Suite (`EPIC-V2-05`):
//! - Live reactive `set_state` + `"{$var}"` string interpolation + `SetVar` expression propagation.
//! - Real host FFI `register_action` callbacks invoked by DSL `CallCustom` handlers.
//! - Real `on_scope_event_capture` Capture-phase ordering + `stop_propagation`.
//! - Spring physics (`tick(dt)`) actually moving `entity.node.transform`.
//! - Interactive widget APIs (`toggle_entity`, `set_slider_value`, `type_into_input`).
//! - Real `vux_bsp::RenderBsp3D`-backed `assert_bsp_unoccluded` (positive + negative controls).
//! - Real non-vacuous `internal_blocking_stalls` tracking failing `assert_zero_blocking_stalls()` on timeout!

use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use vux_dsl::{
    DslValue, EventKind, RuntimeWorld, ScopeKey, VectorUxTestVm, compile_dsl,
};

const REACTIVE_APP_DSL: &str = r#"
tokens app {
    count: 0
}

screen Main {
    title: "Reactive V2 Test"
    viewport: (1280, 720)

    panel #root {
        x: 20, y: 20, w: 600, h: 420
        text #counter_lbl "Count: {$count}" {
            x: 40, y: 40, w: 280, h: 32
        }
        button #inc_btn "Increment" {
            x: 40, y: 90, w: 140, h: 40
            on click {
                set count = $count + 1
                deploy_surface("prod", $count)
            }
        }
        checkbox #opt_check "Enable Gate" {
            x: 40, y: 150, w: 180, h: 32
            checked: false
        }
        slider #exp_slider {
            x: 40, y: 200, w: 240, h: 32
            min: 0, max: 100, value: 25
        }
        input #name_input {
            x: 40, y: 250, w: 240, h: 36
            placeholder: "Type here"
        }
        rect #spring_box {
            x: 360, y: 90, w: 80, h: 80
            spring: "snappy"
        }
    }
}
"#;

#[test]
fn v2_reactive_state_interpolation_and_host_ffi_callback() {
    let bundle = compile_dsl(REACTIVE_APP_DSL);
    let mut world = RuntimeWorld::from_bundle(bundle);

    // Verify initial interpolated text resolved from tokens (`count = 0`)
    let lbl_init = world
        .entity_by_dom_id("counter_lbl")
        .and_then(|e| e.node.text.as_ref())
        .map(|t| t.content.clone())
        .expect("counter_lbl must exist");
    assert_eq!(lbl_init, "Count: 0");

    // Register a real Rust host FFI action callback!
    let ffi_calls = Arc::new(AtomicUsize::new(0));
    let ffi_calls_cl = Arc::clone(&ffi_calls);
    world.register_action(
        "deploy_surface",
        Box::new(move |action_name, args, _actions| {
            assert_eq!(action_name, "deploy_surface");
            assert_eq!(args.len(), 2, "deploy_surface expects 2 evaluated args");
            assert_eq!(args[0].as_str(), Some("prod"));
            assert_eq!(
                args[1].as_f64(),
                Some(6.0),
                "Sequential DSL action after `set count = $count + 1` must see updated $count=6"
            );
            ffi_calls_cl.fetch_add(1, Ordering::SeqCst);
        }),
    );

    // Mutate state programmatically -> reactive `{$count}` label MUST update immediately!
    world.set_state("count", DslValue::Number(5.0));
    let lbl_after_set = world
        .entity_by_dom_id("counter_lbl")
        .and_then(|e| e.node.text.as_ref())
        .map(|t| t.content.clone())
        .unwrap();
    assert_eq!(lbl_after_set, "Count: 5");

    // Click `#inc_btn` -> runs `set count = $count + 1` (6) AND calls real FFI `deploy_surface`!
    // Reactive label MUST update automatically without manual recompute!
    let btn_id = world.entity_by_dom_id("inc_btn").expect("inc_btn").id;
    world.dispatch_event(EventKind::Click, Some(btn_id), BTreeMap::new());

    assert_eq!(
        ffi_calls.load(Ordering::SeqCst),
        1,
        "Host FFI callback must execute exactly once on DSL CallCustom"
    );
    let lbl_after_click = world
        .entity_by_dom_id("counter_lbl")
        .and_then(|e| e.node.text.as_ref())
        .map(|t| t.content.clone())
        .unwrap();
    assert_eq!(lbl_after_click, "Count: 6");
}

#[test]
fn v2_capture_phase_ordering_and_stop_propagation() {
    let bundle = compile_dsl(REACTIVE_APP_DSL);
    let mut world = RuntimeWorld::from_bundle(bundle);
    let btn_id = world.entity_by_dom_id("inc_btn").expect("inc_btn").id;

    let order = Arc::new(std::sync::Mutex::new(Vec::<&'static str>::new()));
    let o_cap = Arc::clone(&order);
    let o_bub = Arc::clone(&order);

    // Attach Capture-phase listener at Application scope AND Bubble-phase listener at Application scope
    world.on_scope_event_capture(
        ScopeKey::application(),
        "click",
        Box::new(move |ev, actions| {
            o_cap.lock().unwrap().push("capture_app");
            if ev.payload.get("block_in_capture").is_some_and(DslValue::as_bool) {
                actions.stop_propagation = true;
            }
        }),
    );
    world.on_scope_event(
        ScopeKey::application(),
        "click",
        Box::new(move |_ev, _actions| {
            o_bub.lock().unwrap().push("bubble_app");
        }),
    );

    // 1. Unblocked dispatch: Capture MUST run strictly before Bubble!
    world.dispatch_event(EventKind::Click, Some(btn_id), BTreeMap::new());
    assert_eq!(*order.lock().unwrap(), vec!["capture_app", "bubble_app"]);

    // 2. Capture calls `stop_propagation()`: Bubble MUST NOT execute!
    order.lock().unwrap().clear();
    let mut payload = BTreeMap::new();
    payload.insert(String::from("block_in_capture"), DslValue::Bool(true));
    world.dispatch_event(EventKind::Click, Some(btn_id), payload);
    assert_eq!(
        *order.lock().unwrap(),
        vec!["capture_app"],
        "Capture stop_propagation must prevent AtTarget and Bubble delivery"
    );
}

#[test]
fn v2_spring_physics_moves_transform_and_interactive_widgets_mutate_state() {
    let bundle = compile_dsl(REACTIVE_APP_DSL);
    let mut world = RuntimeWorld::from_bundle(bundle);

    // Interactive widgets
    let chk_id = world.entity_by_dom_id("opt_check").expect("opt_check").id;
    assert_eq!(world.toggle_entity(chk_id), Some(true));
    assert_eq!(world.toggle_entity(chk_id), Some(false));

    let sld_id = world.entity_by_dom_id("exp_slider").expect("exp_slider").id;
    assert_eq!(world.set_slider_value(sld_id, 145.0), Some(100.0)); // clamped to max=100
    assert_eq!(world.set_slider_value(sld_id, -12.0), Some(0.0)); // clamped to min=0

    let inp_id = world.entity_by_dom_id("name_input").expect("name_input").id;
    assert!(world.type_into_input(inp_id, "VectorUX v2"));
    assert_eq!(
        world
            .entity_by_id(inp_id)
            .and_then(|e| e.node.text.as_ref())
            .map(|t| t.content.as_str()),
        Some("VectorUX v2")
    );

    // Spring drives actual transform translation on tick(dt)!
    let box_id = world.entity_by_dom_id("spring_box").expect("spring_box").id;
    let tx_before = world.entity_by_id(box_id).unwrap().node.transform.m[0][3];
    world.impulse_spring(box_id, 120.0, 0.0);
    world.tick(1.0 / 60.0);
    let tx_mid = world.entity_by_id(box_id).unwrap().node.transform.m[0][3];
    for _ in 0..30 {
        world.tick(1.0 / 60.0);
    }
    let tx_after = world.entity_by_id(box_id).unwrap().node.transform.m[0][3];
    assert!(
        (tx_mid - tx_before).abs() > 20.0 && (tx_after - tx_mid).abs() > 20.0,
        "Spring tick must physically move entity transform.m[0][3] along ODE trajectory (before={tx_before}, mid={tx_mid}, after={tx_after})"
    );
}

#[test]
fn v2_real_bsp_occlusion_and_honest_blocking_stall_negative_control() {
    let dsl = r#"
screen OcclusionTest {
    viewport: (800, 600)
    button #visible_btn "Visible" { x: 40, y: 40, w: 120, h: 40, z: 2 }
    button #buried_btn "Buried" { x: 260, y: 40, w: 120, h: 40, z: 1 }
    panel #opaque_cover {
        x: 240, y: 20, w: 180, h: 90, z: 12
        opaque: true
    }
}
"#;
    let mut vm = VectorUxTestVm::from_dsl(dsl);

    // Positive control: `#visible_btn` has nothing in front of it -> real RenderBsp3D passes!
    assert!(
        vm.assert_bsp_unoccluded("#visible_btn"),
        "Unoccluded button must pass real RenderBsp3D occlusion test"
    );

    // Negative control: `#buried_btn` (z=1) is covered by `#opaque_cover` (z=12) -> MUST FAIL!
    assert!(
        !vm.assert_bsp_unoccluded("#buried_btn"),
        "Occluded button buried behind opaque panel at z=12 MUST fail assert_bsp_unoccluded"
    );

    // Honest non-vacuous blocking stall tracking:
    // Initially zero stalls -> passes.
    assert!(vm.assert_zero_blocking_stalls());

    // Submit an unanswered legacy blocking request with 3-tick timeout and await it -> MUST record stall!
    let ticket = vm
        .world
        .submit_legacy_blocking_request("unanswered_rpc", None, BTreeMap::new(), 3);
    let status = vm.world.await_legacy_blocking(&ticket, 1.0 / 60.0);
    assert!(
        matches!(status, vux_dsl::CorrelationStatus::TimedOut { .. }),
        "Expected TimedOut, got {status:?}"
    );
    assert_eq!(
        vm.world.events.internal_blocking_stalls, 1,
        "Timed-out legacy blocking request MUST increment internal_blocking_stalls"
    );
    assert!(
        !vm.assert_zero_blocking_stalls(),
        "assert_zero_blocking_stalls MUST FAIL when a blocking stall actually occurred!"
    );
}

#[test]
fn adv_round1_entity_prop_xywh_preserves_top_left_and_shifts_descendants() {
    let dsl = r#"
screen GeomTest {
    viewport: (1280, 720)
    panel #outer {
        x: 40, y: 50, w: 300, h: 200, radius: 24
        panel #mid {
            x: 60, y: 70, w: 200, h: 120
            button #leaf "Deep" { x: 80, y: 90, w: 100, h: 36 }
        }
    }
}
"#;
    let mut world = RuntimeWorld::from_dsl(dsl);
    let outer = world.entity_by_dom_id("outer").unwrap().id;
    let mid = world.entity_by_dom_id("mid").unwrap().id;
    let leaf = world.entity_by_dom_id("leaf").unwrap().id;

    // Setting x = 240 (+200 delta from 40) must place outer at EXACT x=240 and shift BOTH mid & grandchild leaf!
    world.apply_entity_prop(outer, "x", &DslValue::Number(240.0));
    world.apply_entity_prop(outer, "y", &DslValue::Number(150.0));
    let segs = world.contour_segs();
    let r_outer = world.entities[&outer].rect_2d(segs);
    let r_mid = world.entities[&mid].rect_2d(segs);
    let r_leaf = world.entities[&leaf].rect_2d(segs);
    assert!((r_outer.0 - 240.0).abs() < 1e-6 && (r_outer.1 - 150.0).abs() < 1e-6, "outer={r_outer:?}");
    assert!((r_mid.0 - 260.0).abs() < 1e-6 && (r_mid.1 - 170.0).abs() < 1e-6, "mid={r_mid:?}");
    assert!((r_leaf.0 - 280.0).abs() < 1e-6 && (r_leaf.1 - 190.0).abs() < 1e-6, "leaf={r_leaf:?}");

    // Resizing w/h preserves top-left (240, 150) AND re-clamps corner_radius to min(w,h)/2!
    world.apply_entity_prop(outer, "w", &DslValue::Number(20.0));
    world.apply_entity_prop(outer, "h", &DslValue::Number(16.0));
    let r_resized = world.entities[&outer].rect_2d(world.contour_segs());
    assert!((r_resized.0 - 240.0).abs() < 1e-6, "resize w must preserve left x=240, got {}", r_resized.0);
    assert!((r_resized.1 - 150.0).abs() < 1e-6, "resize h must preserve top y=150, got {}", r_resized.1);
    assert!((r_resized.2 - 20.0).abs() < 1e-6 && (r_resized.3 - 16.0).abs() < 1e-6);
    if let Some(vux_math::PrimitiveGeom::ExtrudedRoundedRect { corner_radius, .. }) =
        world.entities[&outer].node.geom
    {
        assert!(corner_radius <= 8.0 + 1e-6, "corner_radius must re-clamp <= 8, got {corner_radius}");
    }

    // `disabled: true` toggles `enabled = false`
    world.apply_entity_prop(leaf, "disabled", &DslValue::Bool(true));
    assert!(!world.entities[&leaf].enabled);
}

#[test]
fn adv_round1_studio_ide_apply_fix_hit_zone_actually_applies() {
    use vux_dsl::{DslEditorSession, IDE_HIT_QUICKFIX_BASE, handle_ide_pointer_down, render_dsl_ide_frame};

    // Preset 3 is PRESET_QUICKFIX_LAB (intentionally has diagnostics with SuggestedFix)
    let mut sess = DslEditorSession::new_preset(3);
    let initial_diags = sess.diagnostics().len();
    assert!(initial_diags > 0, "PRESET_QUICKFIX_LAB must start with fixable diagnostics");

    let frame = render_dsl_ide_frame(&sess, 1280.0, 800.0, 0, 0.0);
    let qf_zone = frame
        .hit_zones
        .iter()
        .find(|(z, _)| z.id == IDE_HIT_QUICKFIX_BASE)
        .map(|(z, _)| *z)
        .expect("[APPLY FIX] hit zone must exist");

    let mut mode = 0u32;
    let src_before = sess.source.clone();
    let changed = handle_ide_pointer_down(
        &mut sess,
        1280.0,
        800.0,
        qf_zone.x + qf_zone.w * 0.5,
        qf_zone.y + qf_zone.h * 0.5,
        false,
        &mut mode,
    );
    assert!(changed, "Clicking [APPLY FIX] must mutate source instead of being swallowed by AC range!");
    assert_ne!(sess.source, src_before);
}

#[test]
fn adv_round1_reactive_component_params_template_unclosed_and_malformed_set() {
    let dsl = r#"
tokens app { count: 1 }

component StatCard(title: "Default") {
    panel #card {
        text #card_lbl "{$title}: {$count}" { x: 10, y: 10, w: 200, h: 24 }
    }
}

screen Main {
    viewport: (800, 500)
    StatCard(title: "Nodes") { x: 20, y: 20, w: 260, h: 80 }
}
"#;
    let mut world = RuntimeWorld::from_dsl(dsl);
    world.set_state("count", DslValue::Number(9.0));
    let lbl = world
        .entity_by_dom_id("card_lbl")
        .and_then(|e| e.node.text.as_ref())
        .map(|t| t.content.as_str())
        .expect("card_lbl text");
    assert_eq!(lbl, "Nodes: 9", "Component param $title must survive reactive recompute!");

    // Unclosed `{$` must NOT swallow subsequent valid `{$count}`!
    let mut env = vux_dsl::DslEvalEnv::default();
    env.vars.insert("count".into(), DslValue::Number(42.0));
    assert_eq!(
        vux_dsl::interpolate_dsl_template("bad {$open then {$count}!", &env),
        "bad {$open then 42!"
    );

    // Malformed `set foo` without `=` must emit VUX-SYN-033 and NOT swallow next line's `navigate(next)`!
    let bad_set_dsl = r#"
screen S {
    button #b "Go" {
        on click {
            set broken_var
            navigate("next")
        }
    }
}
"#;
    let parsed = vux_dsl::parse_dsl(bad_set_dsl);
    assert!(
        parsed.diagnostics.iter().any(|d| d.code == "VUX-SYN-033"),
        "Malformed `set` must emit VUX-SYN-033, got {:?}",
        parsed.diagnostics
    );
    let actions = &parsed.doc.screens[0].children[0].events[0].actions;
    assert!(
        actions.iter().any(|a| matches!(a, vux_dsl::ActionStmt::Navigate { target, .. } if target == "next")),
        "Next line's `navigate(\"next\")` must NOT be swallowed by malformed `set`! actions={actions:?}"
    );
}

#[test]
fn adv_round1_widget_events_at_target_capture_and_declarative_bsp_vm() {
    let dsl = r##"
screen InteractiveAndBsp {
    viewport: (1800, 900)
    panel #parent_panel {
        x: 1500, y: 100, w: 240, h: 160, z: 1200
        button #child_btn "Click" {
            x: 1520, y: 120, w: 120, h: 40, z: 1205
            on click {
                set clicked = 1
            }
        }
    }
    checkbox #chk "Opt" { x: 40, y: 40, w: 120, h: 28, checked: false }
    slider #sld { x: 40, y: 90, w: 160, h: 28, min: 0, max: 10, value: 2 }
    input #inp { x: 40, y: 140, w: 160, h: 32, placeholder: "Hi" }
    button #hidden_btn "Ghost" { x: 40, y: 200, w: 100, h: 36, visible: false }
}

test "Declarative BSP check at high coords" {
    assert_bsp_unoccluded("#parent_panel")
    assert_bsp_unoccluded("#child_btn")
}
"##;
    // 1. Declarative `assert_bsp_unoccluded` works in `test` blocks at x=1500, z=1200 AND skips own children!
    let report = VectorUxTestVm::run_all_dsl_suites(dsl);
    assert!(
        report.all_passed(),
        "Declarative assert_bsp_unoccluded must pass at high coords & skip descendants: {}",
        report.to_json()
    );

    // 2. Hidden target MUST fail `assert_bsp_unoccluded`!
    let mut vm = VectorUxTestVm::from_dsl(dsl);
    assert!(
        !vm.assert_bsp_unoccluded("#hidden_btn"),
        "Hidden entity MUST fail assert_bsp_unoccluded"
    );

    // 3. AtTarget Capture listener runs BEFORE declarative `on click` and can stop it!
    let mut world = RuntimeWorld::from_dsl(dsl);
    let btn_id = world.entity_by_dom_id("child_btn").unwrap().id;
    world.on_scope_event_capture(
        ScopeKey::element("child_btn"),
        "click",
        Box::new(|_ev, actions| {
            actions.stop_propagation = true;
        }),
    );
    world.dispatch_event(EventKind::Click, Some(btn_id), BTreeMap::new());
    assert!(
        world.resolve_scope_value(Some(btn_id), "clicked").is_none(),
        "AtTarget capture stop_propagation MUST block declarative `on click` handler!"
    );

    // 4. Widget mutation APIs emit ValueChanged and TextInput events!
    let chk_id = world.entity_by_dom_id("chk").unwrap().id;
    let sld_id = world.entity_by_dom_id("sld").unwrap().id;
    let inp_id = world.entity_by_dom_id("inp").unwrap().id;
    assert_eq!(world.toggle_entity(chk_id), Some(true));
    assert_eq!(world.set_slider_value(sld_id, 7.0), Some(7.0));
    assert!(world.type_into_input(inp_id, "abc"));
    assert!(
        world.events.history.iter().any(|e| e.kind == EventKind::ValueChanged),
        "toggle_entity/set_slider_value must emit ValueChanged"
    );
    assert!(
        world.events.history.iter().any(|e| e.kind == EventKind::TextInput),
        "type_into_input must emit TextInput"
    );
}

#[test]
fn adv_round2_batch_d_binary_chain_nav_modal_reactive_component_scope_and_widgets() {
    // 1. R2-CRIT-02: 12,000-term left-associative binary chain must NOT stack-overflow parser or compiler!
    let chain = format!(
        "screen S {{\n  panel #p {{ x: {}1, y: 10, w: 100, h: 40 }}\n}}\n",
        "1+".repeat(12_000)
    );
    let parsed = vux_dsl::parse_dsl(&chain);
    assert!(
        parsed.diagnostics.iter().any(|d| d.code == "VUX-SYN-099"),
        "Over-deep binary chain must emit VUX-SYN-099"
    );
    let _compiled = vux_dsl::compile_dsl(&chain);

    // 2. R2-HIGH-02: push_modal inside on_leave preserves modal AND completes transition to target viewport!
    //    Also R2-HIGH-04: reactive component parameter propagates live when parent state changes!
    //    Also R2-MED-04: component shorthand default `count: 0` parses without error!
    let dsl = r##"
context application {
    provide total: 10
}
context group {
    provide wild_flag: 1
}
component CounterBadge(count: 0) {
    text #badge_txt "Count: {$count}" { x: 20, y: 20, w: 160, h: 28 }
}
navigation AppNav {
    initial: home
    viewport home {
        screen: Home
        on_leave {
            push_modal(confirm_exit)
        }
        on go_settings -> settings
    }
    viewport settings {
        screen: Settings
    }
}
screen Home {
    viewport: (640, 480)
    CounterBadge #cb(count: $total) { x: 10, y: 10, w: 200, h: 60 }
    button #mut_btn "Mut" {
        x: 20, y: 100, w: 120, h: 36
        on click {
            set wild_flag = 42
        }
    }
    panel #plain_panel { x: 20, y: 160, w: 120, h: 40 }
    input #disabled_inp { x: 20, y: 220, w: 160, h: 32, enabled: false }
}
screen Settings {
    viewport: (640, 480)
    text #set_lbl "Settings" { x: 20, y: 20, w: 160, h: 32 }
}
"##;
    let mut world = RuntimeWorld::from_dsl(dsl);
    assert_eq!(
        world.entity_by_dom_id("badge_txt").unwrap().node.text.as_ref().unwrap().content,
        "Count: 10"
    );
    // Mutating app state `$total` must propagate live through reactive component param `count: $total`!
    world.set_state("total", DslValue::Number(99.0));
    assert_eq!(
        world.entity_by_dom_id("badge_txt").unwrap().node.text.as_ref().unwrap().content,
        "Count: 99",
        "Reactive component param MUST update child text when parent state changes!"
    );

    // 3. R2-HIGH-03: SetVar updates wildcard group scope instead of shadowing it in Application scope!
    let mut_btn = world.entity_by_dom_id("mut_btn").unwrap().id;
    world.dispatch_event(EventKind::Click, Some(mut_btn), BTreeMap::new());
    let path = world.scope_path_for_entity(mut_btn);
    assert_eq!(
        world.scopes.resolve_value(&path, "wild_flag"),
        Some(&DslValue::Number(42.0)),
        "Wildcard group binding must be updated in place (not shadowed behind stale wildcard)"
    );
    assert!(
        !world.scopes.inspect_provenance(&path, "wild_flag").is_empty(),
        "inspect_provenance must include wildcard scope bindings"
    );

    // 4. R2-MED-03: toggle_entity & set_slider_value reject non-checkbox / non-slider entities!
    let panel_id = world.entity_by_dom_id("plain_panel").unwrap().id;
    assert_eq!(world.toggle_entity(panel_id), None);
    assert_eq!(world.set_slider_value(panel_id, 0.5), None);

    // 5. R2-MED-03: vm::type_text rejects disabled input!
    let mut vm = VectorUxTestVm::from_dsl(dsl);
    assert!(!vm.type_text("#disabled_inp", "blocked"));

    // 6. R2-HIGH-02: Transitioning home -> settings while home.on_leave pushes modal preserves modal AND reaches settings!
    let out = world.navigate("go_settings");
    assert!(matches!(out, vux_dsl::NavigationOutcome::Transitioned { ref to, .. } if to == "settings"));
    assert_eq!(world.nav.pointer.viewport_id, "settings");
    assert_eq!(world.nav.pointer.modal_stack, vec![String::from("confirm_exit")]);

    // 7. R2-HIGH-06: Multiple native listeners do NOT overwrite each other's CallbackActions!
    let mut world2 = RuntimeWorld::from_dsl(dsl);
    let log_hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let h1 = std::sync::Arc::clone(&log_hits);
    let h2 = std::sync::Arc::clone(&log_hits);
    world2.on_scope_event(
        ScopeKey::application(),
        "click",
        Box::new(move |_ev, acts| {
            h1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            acts.navigate = Some(String::from("go_settings"));
        }),
    );
    world2.on_scope_event(
        ScopeKey::application(),
        "click",
        Box::new(move |_ev, acts| {
            h2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            acts.log.push(String::from("listener_2"));
        }),
    );
    let b2 = world2.entity_by_dom_id("mut_btn").unwrap().id;
    world2.dispatch_event(EventKind::Click, Some(b2), BTreeMap::new());
    assert_eq!(log_hits.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(world2.nav.pointer.viewport_id, "settings");
    assert!(world2.custom_logs.iter().any(|l| l == "listener_2"));

    // 8. R2-MED-01: O(N) interpolate_dsl_template handles 20,000 malformed `{$` prefixes instantly & rounds 2.9999999999 -> 3!
    let mut env = vux_dsl::DslEvalEnv::default();
    env.vars.insert(String::from("v"), DslValue::Number(2.999_999_999_9));
    let evil = format!("{}{{$v}}", "{$a".repeat(20_000));
    let rendered = vux_dsl::interpolate_dsl_template(&evil, &env);
    assert!(rendered.ends_with("3"), "Expected rounded 3, got suffix: {}", &rendered[rendered.len().saturating_sub(16)..]);
}

#[test]
fn round3_adversarial_dsl_regressions() {
    // 1. R3-HIGH-01: Nested parenthesized multiplicative/unary expression depth bomb stays bounded & emits VUX-SYN-099
    let mut expr = String::from("1");
    for _ in 0..25 {
        expr = format!("(!!({expr}) * 1 * 1 * 1 + 1 + 1 + 1)");
    }
    let bomb_src = format!("tokens {{ x: {expr} }} screen S {{ text #t \"ok\" {{ x: 0, y: 0, w: 40, h: 20 }} }}");
    let parsed = vux_dsl::parse_dsl(&bomb_src);
    assert!(
        parsed.diagnostics.iter().any(|d| d.code == "VUX-SYN-099"),
        "Multiplicative paren+op chain bomb must trigger VUX-SYN-099"
    );

    // 2. R3-MED-01 + R3-HIGH-02 + R3-MED-04 + R3-MED-05:
    // - Component shorthand defaults (`checked: true`, `fill: oklch(...)`)
    // - Component body reactive `provide` referencing component param & shadowing outer var idempotently
    // - Nested Group wildcard (`Group("*")`) must NOT override explicit outer Group binding
    // - `vm.type_text` rejects non-input AND includes `"text"` in payload
    let dsl = r##"
context application {
    provide total: 10
    provide last_typed: ""
}
context group {
    provide mode: "default"
}
component Swatch(checked: true, fill: oklch(0.62, 0.19, 250, 1.0), count: 0) {
    provide doubled: $count * 2
    provide total: $total + 1
    text #sw_chk "C={$checked} D={$doubled} T={$total}" { x: 0, y: 0, w: 200, h: 24 }
}
screen Main {
    viewport: (800, 600)
    Swatch #sw1 (count: $total) { x: 10, y: 10, w: 220, h: 40 }
    panel #outer {
        x: 10, y: 60, w: 300, h: 120
        provide mode: "special"
        row #inner {
            x: 10, y: 10, w: 280, h: 60
            button #nested_btn "M={$mode}" {
                x: 0, y: 0, w: 120, h: 32
                on click { set mode = "updated" }
            }
        }
    }
    slider #cap_slider { x: 100, y: 50, w: 200, h: 40 }
    quad #scaled_quad { x: 100, y: 50, w: 100, h: 40, scale: 2.0 }
    input #search_inp {
        x: 10, y: 220, w: 200, h: 32
        on input { set last_typed = $text }
    }
}
"##;
    let mut world = RuntimeWorld::from_dsl(dsl);
    assert_eq!(
        world.entity_by_dom_id("sw_chk").unwrap().node.text.as_ref().unwrap().content,
        "C=true D=20 T=11",
        "Component shorthand `checked: true`, reactive param->provide `doubled`, and shadowing `total: $total+1` must all resolve!"
    );
    world.set_state("total", DslValue::Number(25.0));
    world.recompute_reactive_bindings(); // idempotency check!
    assert_eq!(
        world.entity_by_dom_id("sw_chk").unwrap().node.text.as_ref().unwrap().content,
        "C=true D=50 T=26",
        "Live state update must update param->derived provide AND stay idempotent on shadowed provide"
    );

    // Nested Group wildcard precedence & provenance dedup & SetVar targeting
    let btn_id = world.entity_by_dom_id("nested_btn").unwrap().id;
    let btn_path = world.scope_path_for_entity(btn_id);
    assert_eq!(
        world.scopes.resolve_value(&btn_path, "mode"),
        Some(&DslValue::Text(String::from("special"))),
        "Outer explicit Group(#outer) must beat Group(*) wildcard across nested Group(#inner)"
    );
    let prov = world.scopes.inspect_provenance(&btn_path, "mode");
    let wild_count = prov
        .iter()
        .filter(|p| p.scope == ScopeKey::new(vux_dsl::ScopeLevel::Group, "*"))
        .count();
    assert_eq!(wild_count, 1, "inspect_provenance must emit Group('*') at most once per tier");
    world.dispatch_event(EventKind::Click, Some(btn_id), BTreeMap::new());
    assert_eq!(
        world.scopes.resolve_value(&btn_path, "mode"),
        Some(&DslValue::Text(String::from("updated")))
    );
    assert_eq!(
        world.scopes.get_binding(&ScopeKey::new(vux_dsl::ScopeLevel::Group, "*")).and_then(|b| b.values.get("mode")),
        Some(&DslValue::Text(String::from("default"))),
        "SetVar must update #outer, NOT global Group('*')"
    );

    // 3. R3-MED-03: Horizontal Capsule height resize keeps a.y == b.y (no diagonal tilt), scaled Quad keeps top-left!
    let cap_id = world.entity_by_dom_id("cap_slider").unwrap().id;
    world.apply_entity_prop(cap_id, "h", &DslValue::Number(100.0));
    if let Some(vux_math::PrimitiveGeom::Capsule { a, b, radius }) = world.entities[&cap_id].node.geom {
        assert!((a.y - b.y).abs() < 1e-6, "Horizontal capsule height resize must stay horizontal: a={a:?}, b={b:?}");
        assert!((radius - 50.0).abs() < 1e-6);
    } else {
        panic!("cap_slider must have Capsule geometry");
    }
    let quad_id = world.entity_by_dom_id("scaled_quad").unwrap().id;
    let q_before = world.entities[&quad_id].rect_2d(world.contour_segs());
    world.apply_entity_prop(quad_id, "w", &DslValue::Number(400.0));
    let q_after = world.entities[&quad_id].rect_2d(world.contour_segs());
    assert!((q_after.0 - q_before.0).abs() < 1e-6, "Scaled quad left edge must not drift: before={} after={}", q_before.0, q_after.0);
    assert!((q_after.2 - 400.0).abs() < 1e-6, "Scaled quad width must be 400.0, got {}", q_after.2);

    // 4. R3-MED-05: vm.type_text rejects button and delivers `$text` payload on input
    let mut vm = VectorUxTestVm::from_dsl(dsl);
    assert!(!vm.type_text("#nested_btn", "nope"), "vm.type_text must reject non-input button");
    assert!(vm.type_text("#search_inp", "vectorux"));
    assert_eq!(
        vm.world.scopes.resolve_value(&vm.world.scope_path_for_viewport(), "last_typed"),
        Some(&DslValue::Text(String::from("vectorux"))),
        "vm.type_text must populate `$text` event payload"
    );

    // 5. R3-HIGH-03 + R3-HIGH-04 + R3-MED-02: Navigation departing route_params, NavLeft recursion guard,
    //    same-screen viewport binding sync, and on_enter redirect short-circuit
    let nav_dsl = r##"
context application {
    provide left_id: ""
    provide leaked_secret: ""
    provide vp_b_hit: false
    provide screen_hit: false
}
context viewport vp_b {
    on custom_ping { set vp_b_hit = true }
}
navigation AppNav {
    initial: item_view
    viewport item_view {
        screen: Shared
        route: "/item/:id"
        on_leave { set left_id = $route.id }
    }
    viewport vp_b {
        screen: Shared
        route: "/other"
    }
    viewport admin {
        screen: AdminScreen
        route: "/admin"
        on go_vp_b -> vp_b
        on_enter {
            navigate(go_vp_b)
            set leaked_secret = "BAD"
        }
    }
}
screen Shared {
    viewport: (640, 480)
    on screen_ping { set screen_hit = true }
    text #sh "Shared" { x: 0, y: 0, w: 120, h: 24 }
}
screen AdminScreen {
    viewport: (640, 480)
    text #ad "Admin" { x: 0, y: 0, w: 120, h: 24 }
}
"##;
    let mut nw = RuntimeWorld::from_dsl(nav_dsl);
    assert!(
        !nw.bundle.has_errors(),
        "nav_dsl must compile with zero errors: {:?}",
        nw.bundle.diagnostics
    );
    let _ = nw.navigate_route("/item/42");
    // Transition from /item/42 -> /other (same screen `Shared`!)
    let _ = nw.navigate_route("/other");
    let app_path = nw.scope_path_for_viewport();
    assert_eq!(
        nw.scopes.resolve_value(&app_path, "left_id"),
        Some(&DslValue::Text(String::from("42"))),
        "Departing on_leave must observe departing route_params (`42`), not destination's params!"
    );
    // Same-screen viewport switch must have registered BOTH `context viewport vp_b` AND `screen Shared` handlers!
    nw.dispatch_event(EventKind::from_name("custom_ping"), None, BTreeMap::new());
    nw.dispatch_event(EventKind::from_name("screen_ping"), None, BTreeMap::new());
    assert_eq!(
        nw.scopes.resolve_value(&app_path, "vp_b_hit"),
        Some(&DslValue::Bool(true)),
        "Same-screen viewport switch must sync `context viewport vp_b` handlers"
    );
    assert_eq!(
        nw.scopes.resolve_value(&app_path, "screen_hit"),
        Some(&DslValue::Bool(true)),
        "Same-screen viewport switch must sync `screen Shared` handlers onto new viewport"
    );
    // Entering `admin` redirects immediately to `vp_b` and MUST abort `set leaked_secret = "BAD"`!
    let _ = nw.navigate_route("/admin");
    assert_eq!(nw.nav.pointer.viewport_id, "vp_b");
    assert_eq!(
        nw.scopes.resolve_value(&nw.scope_path_for_viewport(), "leaked_secret"),
        Some(&DslValue::Text(String::new())),
        "Redirect inside on_enter must abort subsequent stale enter_actions"
    );
}

#[test]
fn round4_adversarial_dsl_regressions() {
    // 1. Targeted `context group #id` / `context element #id` survive boot & screen switches,
    //    AND `context element target: #btn` + `context viewport target` parse cleanly!
    let ctx_dsl = r##"
context application { provide hit: false }
context group #outer { provide g_secret: "ok_g" }
context element target: #btn {
    provide e_secret: "ok_e"
    on click { set hit = true }
}
context viewport target { provide vp_target_val: "named_target" }
navigation N {
    initial: target
    viewport target { screen: Main, route: "/" }
    viewport other { screen: Other, route: "/other" }
}
screen Main {
    viewport: (400, 200)
    panel #outer {
        x: 0, y: 0, w: 200, h: 100
        button #btn "Go" { x: 10, y: 10, w: 100, h: 36 }
    }
}
screen Other {
    viewport: (400, 200)
    text #o "Other" { x: 0, y: 0, w: 100, h: 24 }
}
"##;
    let mut cw = RuntimeWorld::from_dsl(ctx_dsl);
    assert!(!cw.bundle.has_errors(), "context DSL errors: {:?}", cw.bundle.diagnostics);
    let btn_id = cw.entity_by_dom_id("btn").unwrap().id;
    assert_eq!(cw.resolve_scope_value(Some(btn_id), "g_secret"), Some(DslValue::Text("ok_g".into())));
    assert_eq!(cw.resolve_scope_value(Some(btn_id), "e_secret"), Some(DslValue::Text("ok_e".into())));
    assert_eq!(cw.resolve_scope_value(None, "vp_target_val"), Some(DslValue::Text("named_target".into())));
    cw.dispatch_event(EventKind::Click, Some(btn_id), BTreeMap::new());
    assert_eq!(cw.resolve_scope_value(None, "hit"), Some(DslValue::Bool(true)));
    // Switch screen and return: targeted contexts must STILL work without duplication!
    let _ = cw.navigate_route("/other");
    let _ = cw.navigate_route("/");
    let btn_id2 = cw.entity_by_dom_id("btn").unwrap().id;
    assert_eq!(cw.resolve_scope_value(Some(btn_id2), "g_secret"), Some(DslValue::Text("ok_g".into())));
    assert_eq!(cw.resolve_scope_value(Some(btn_id2), "e_secret"), Some(DslValue::Text("ok_e".into())));

    // 2. Reactive `provide` idempotence (no stale previous-pass leak), override ordering & param shadowing!
    let react_dsl = r##"
context application {
    provide a: 10
    provide total: 10
    provide x: 10
}
component Calc(n: 0) {
    provide step1: $n * 2
    provide step2: $step1 + 1
    text #calc_out "{$step2}" { x: 0, y: 0, w: 120, h: 24 }
}
component ShadowBox(x: 0) {
    provide y: $x * 2
    provide x: $x + 1
    text #sh_out "x={$x} y={$y}" { x: 0, y: 0, w: 200, h: 24 }
}
screen Main {
    viewport: (600, 300)
    panel #p {
        x: 0, y: 0, w: 200, h: 100
        provide b: $a * 2
        provide a: $a + 1
        text #t "a={$a} b={$b}" { x: 0, y: 0, w: 160, h: 24 }
    }
    Calc #c (n: $total) { x: 0, y: 100, w: 200, h: 60 provide step1: $n * 3 }
    ShadowBox #sb (x: $x + 5) { y: 170, w: 200, h: 60 }
}
"##;
    let mut rw = RuntimeWorld::from_dsl(react_dsl);
    assert!(!rw.bundle.has_errors(), "react DSL errors: {:?}", rw.bundle.diagnostics);
    let get_txt = |w: &RuntimeWorld, dom: &str| {
        w.entity_by_dom_id(dom)
            .unwrap()
            .node
            .text
            .as_ref()
            .unwrap()
            .content
            .clone()
    };
    assert_eq!(get_txt(&rw, "t"), "a=11 b=20");
    assert_eq!(get_txt(&rw, "calc_out"), "31");
    assert_eq!(get_txt(&rw, "sh_out"), "x=16 y=30");
    // Recomputing with no state change MUST be 100% idempotent!
    rw.recompute_reactive_bindings();
    assert_eq!(get_txt(&rw, "t"), "a=11 b=20");
    assert_eq!(get_txt(&rw, "calc_out"), "31");
    assert_eq!(get_txt(&rw, "sh_out"), "x=16 y=30");
    // Updating application state propagates freshly without stale previous-pass values!
    rw.set_state("a", DslValue::Number(100.0));
    rw.set_state("total", DslValue::Number(20.0));
    rw.set_state("x", DslValue::Number(20.0));
    assert_eq!(get_txt(&rw, "t"), "a=101 b=200");
    assert_eq!(get_txt(&rw, "calc_out"), "61");
    assert_eq!(get_txt(&rw, "sh_out"), "x=26 y=50");

    // 3. `sync_viewport_scope()` clears stale route/query params and restores declared viewport defaults!
    let route_dsl = r##"
navigation AppNav {
    initial: home
    viewport home { screen: Home, route: "/" }
    viewport item { screen: Item, route: "/item/:id", provide tab: "overview" }
}
screen Home { text #h "H" { x: 0, y: 0, w: 80, h: 24 } }
screen Item { text #lbl "ID={$route.id} TAB={$tab}" { x: 0, y: 0, w: 200, h: 24 } }
"##;
    let mut rtw = RuntimeWorld::from_dsl(route_dsl);
    let _ = rtw.navigate_route("/item/42?tab=specs");
    assert_eq!(rtw.resolve_scope_value(None, "tab"), Some(DslValue::Text("specs".into())));
    let _ = rtw.navigate_route("/item/99");
    assert_eq!(rtw.resolve_scope_value(None, "route.tab"), None);
    assert_eq!(rtw.resolve_scope_value(None, "tab"), Some(DslValue::Text("overview".into())));
    let _ = rtw.go_to_viewport("home");
    let _ = rtw.go_to_viewport("item");
    assert_eq!(rtw.resolve_scope_value(None, "route.id"), None);

    // 4. `Capsule` orientation flip preserves perpendicular dimension (both w and h, at scale 1.0 and 2.0)!
    let cap_dsl = r##"
screen S {
    viewport: (600, 400)
    slider #cap { x: 100, y: 50, w: 200, h: 40 }
}
"##;
    let mut capw = RuntimeWorld::from_dsl(cap_dsl);
    let cap_id = capw.entity_by_dom_id("cap").unwrap().id;
    capw.apply_entity_prop(cap_id, "w", &DslValue::Number(20.0));
    let (cx, cy, cw_v, ch_v) = capw.entity_by_id(cap_id).unwrap().rect_2d(capw.contour_segs());
    assert!((cx - 100.0).abs() < 1e-6 && (cy - 50.0).abs() < 1e-6 && (cw_v - 20.0).abs() < 1e-6 && (ch_v - 40.0).abs() < 1e-6,
        "Capsule horizontal->vertical flip must preserve height 40: ({cx},{cy},{cw_v},{ch_v})");
    // Now flip back vertical -> horizontal by shrinking height to 10!
    capw.apply_entity_prop(cap_id, "h", &DslValue::Number(10.0));
    let (cx2, cy2, cw2, ch2) = capw.entity_by_id(cap_id).unwrap().rect_2d(capw.contour_segs());
    assert!((cx2 - 100.0).abs() < 1e-6 && (cy2 - 50.0).abs() < 1e-6 && (cw2 - 20.0).abs() < 1e-6 && (ch2 - 10.0).abs() < 1e-6,
        "Capsule vertical->horizontal flip must preserve width 20: ({cx2},{cy2},{cw2},{ch2})");

    // 5. Flat list of 64 negative numbers parses cleanly with 0 errors and preserves -64;
    //    mixed nested lists + binary ops exceeding MAX_PARSE_DEPTH emits VUX-SYN-099!
    let neg_items = (1..=64).map(|i| format!("-{i}")).collect::<Vec<_>>().join(", ");
    let list_dsl = format!("tokens data {{ s: [{neg_items}] }}\nscreen S {{ text #a \"A\" {{ x: 0, y: 0, w: 40, h: 20 }} }}");
    let lb = compile_dsl(&list_dsl);
    assert!(!lb.has_errors(), "Flat list of 64 negative numbers must parse with 0 errors: {:?}", lb.diagnostics);
    match lb.tokens.get("data.s") {
        Some(DslValue::List(items)) => {
            assert_eq!(items.len(), 64);
            assert_eq!(items[63], DslValue::Number(-64.0));
        }
        other => panic!("Expected List of 64 negative numbers, got {other:?}"),
    }

    let mixed_bomb = format!(
        "tokens data {{ x: {}1{}{} }}\nscreen S {{ text #a \"A\" {{ x: 0, y: 0, w: 40, h: 20 }} }}",
        "[".repeat(35),
        "+1".repeat(50),
        "]".repeat(35)
    );
    let mb = compile_dsl(&mixed_bomb);
    assert!(
        mb.diagnostics.iter().any(|d| d.code == "VUX-SYN-099"),
        "Mixed nested list + binary ops > MAX_PARSE_DEPTH must emit VUX-SYN-099"
    );
}

#[test]
fn round5_adversarial_dsl_regressions() {
    let get_txt = |w: &RuntimeWorld, dom: &str| {
        w.entity_by_dom_id(dom)
            .unwrap()
            .node
            .text
            .as_ref()
            .unwrap()
            .content
            .clone()
    };

    // 1. Static mutable `provide count: 0` inside reactive panel/component MUST persist across `set` + recompute!
    let mut_dsl = r##"
component CounterBox(step: 1) {
    provide count: 0
    provide doubled: $count * 2 + $step
    button #c_btn "Inc {$count}/{$doubled}" {
        x: 0, y: 0, w: 160, h: 32
        on click { set count = $count + 1 }
    }
}
screen Main {
    viewport: (600, 300)
    panel #p {
        x: 0, y: 0, w: 240, h: 120
        provide local_n: 0
        provide local_x2: $local_n * 2
        button #p_btn "P {$local_n}/{$local_x2}" {
            x: 0, y: 0, w: 160, h: 32
            on click { set local_n = $local_n + 1 }
        }
    }
    CounterBox #cb (step: 1) { x: 0, y: 140, w: 240, h: 100 }
}
"##;
    let mut mw = RuntimeWorld::from_dsl(mut_dsl);
    assert!(!mw.bundle.has_errors(), "mut_dsl errors: {:?}", mw.bundle.diagnostics);
    assert_eq!(get_txt(&mw, "p_btn"), "P 0/0");
    assert_eq!(get_txt(&mw, "c_btn"), "Inc 0/1");
    let p_btn_id = mw.entity_by_dom_id("p_btn").unwrap().id;
    let c_btn_id = mw.entity_by_dom_id("c_btn").unwrap().id;
    mw.dispatch_event(EventKind::Click, Some(p_btn_id), BTreeMap::new());
    mw.dispatch_event(EventKind::Click, Some(c_btn_id), BTreeMap::new());
    assert_eq!(get_txt(&mw, "p_btn"), "P 1/2", "Static panel state must NOT be clobbered by recompute");
    assert_eq!(get_txt(&mw, "c_btn"), "Inc 1/3", "Static component state must NOT be clobbered by recompute");
    mw.dispatch_event(EventKind::Click, Some(p_btn_id), BTreeMap::new());
    mw.dispatch_event(EventKind::Click, Some(c_btn_id), BTreeMap::new());
    assert_eq!(get_txt(&mw, "p_btn"), "P 2/4");
    assert_eq!(get_txt(&mw, "c_btn"), "Inc 2/5");

    // 2. `merged_prov` order inversion, self-referential override, & duplicate body provide override!
    let merge_dsl = r##"
context application {
    provide base: 10
}
component OrderComp() {
    provide a: $base
    provide b: $a * 2
    text "a={$a} b={$b}" { x: 0, y: 0, w: 200, h: 24 }
}
component DupComp() {
    provide a: 1
    provide a: $base + 2
    provide b: $a * 10
    text "a={$a} b={$b}" { x: 0, y: 0, w: 200, h: 24 }
}
screen Main {
    viewport: (600, 300)
    OrderComp #oc {
        x: 0, y: 0, w: 200, h: 60
        provide c: $base + 40
        provide a: $c + 1
    }
    OrderComp #self_oc {
        x: 0, y: 70, w: 200, h: 60
        provide a: $base
        provide a: $a + 5
    }
    DupComp #dc {
        x: 0, y: 140, w: 200, h: 60
        provide a: 99
    }
}
"##;
    let mut mgw = RuntimeWorld::from_dsl(merge_dsl);
    assert!(!mgw.bundle.has_errors(), "merge_dsl errors: {:?}", mgw.bundle.diagnostics);
    // Find texts by scanning entities inside each component instance
    let all_texts: Vec<String> = mgw
        .entities
        .values()
        .filter_map(|e| e.node.text.as_ref().map(|t| t.content.clone()))
        .collect();
    assert!(
        all_texts.contains(&"a=51 b=102".to_string()),
        "Caller order `provide c; provide a: $c + 1` must evaluate c before a before b: {all_texts:?}"
    );
    assert!(
        all_texts.contains(&"a=15 b=30".to_string()),
        "Self-referential caller `provide a: $base; provide a: $a + 5` must evaluate sequentially: {all_texts:?}"
    );
    assert!(
        all_texts.contains(&"a=99 b=990".to_string()),
        "Caller override `provide a: 99` must replace ALL duplicate body `provide a` entries: {all_texts:?}"
    );
    mgw.set_state("base", DslValue::Number(20.0));
    let all_texts2: Vec<String> = mgw
        .entities
        .values()
        .filter_map(|e| e.node.text.as_ref().map(|t| t.content.clone()))
        .collect();
    assert!(all_texts2.contains(&"a=61 b=122".to_string()), "got {all_texts2:?}");
    assert!(all_texts2.contains(&"a=25 b=50".to_string()), "got {all_texts2:?}");
    assert!(all_texts2.contains(&"a=99 b=990".to_string()), "got {all_texts2:?}");

    // 3. Wildcard `context group "*"` visible inside top-level panel reactive `provide`!
    let wild_dsl = r##"
context application {
    provide x: 3
}
context group "*" {
    provide mult: 10
}
screen Main {
    viewport: (400, 200)
    panel #wp {
        x: 0, y: 0, w: 200, h: 80
        provide scaled: $mult * $x
        text #w_out "{$scaled}" { x: 0, y: 0, w: 120, h: 24 }
    }
}
"##;
    let mut ww = RuntimeWorld::from_dsl(wild_dsl);
    assert!(!ww.bundle.has_errors(), "wild_dsl errors: {:?}", ww.bundle.diagnostics);
    assert_eq!(get_txt(&ww, "w_out"), "30");
    ww.set_state("x", DslValue::Number(7.0));
    assert_eq!(get_txt(&ww, "w_out"), "70", "Wildcard group scope must stay visible during reactive recompute");

    // 4. Parser `expr_ops` propagation prevents paren/list depth bypass AND emits exactly 1 VUX-SYN-099!
    let paren_bypass = format!(
        "tokens data {{ x: (1{}){} }}\nscreen S {{ text #a \"A\" {{ x: 0, y: 0, w: 40, h: 20 }} }}",
        "+1".repeat(35),
        "+1".repeat(35)
    );
    let pb = compile_dsl(&paren_bypass);
    assert!(
        pb.diagnostics.iter().any(|d| d.code == "VUX-SYN-099"),
        "Paren-wrapped chain exceeding MAX_PARSE_DEPTH must emit VUX-SYN-099"
    );

    let single_diag_src = format!(
        "tokens data {{ x: 1{} + [0, 0, 0, 0] }}\nscreen S {{ text #a \"A\" {{ x: 0, y: 0, w: 40, h: 20 }} }}",
        "+1".repeat(63)
    );
    let sd = compile_dsl(&single_diag_src);
    let syn099_cnt = sd.diagnostics.iter().filter(|d| d.code == "VUX-SYN-099").count();
    assert_eq!(
        syn099_cnt, 1,
        "Sibling list elements after depth overflow must NOT spam duplicate VUX-SYN-099 (got {syn099_cnt})"
    );

    // 5. Round 6: Multi-slot `merged_prov` partitioning preserves intermediate `comp.provides` (`b`)
    //    between overridden `a` and `c`/trailing `x`, AND static body `provide` shadowed by later
    //    reactive body `provide` is retained in `reactive_provides`!
    let r6_dsl = r##"
context application {
    provide base: 10
    provide bonus: 3
    provide x: 100
}
component Card() {
    provide a: $base
    provide b: $a * 2
    provide c: 0
    text #card_out "a={$a} b={$b} c={$c} t={$t}" { x: 0, y: 0, w: 240, h: 24 }
}
component BoxSeed(x: 1) {
    provide x: 100
    provide x: $x + $bonus
    text #box_out "{$x}" { x: 0, y: 0, w: 120, h: 24 }
}
screen Main {
    viewport: (600, 300)
    Card #card1 {
        x: 0, y: 0, w: 240, h: 80
        provide a: $base + 5
        provide c: $b * 3
        provide t: $b + 1
    }
    panel #seed_p {
        x: 0, y: 90, w: 200, h: 60
        provide x: 5
        provide x: $x + $bonus
        text #seed_out "{$x}" { x: 0, y: 0, w: 120, h: 24 }
    }
    BoxSeed #bs(x: 1) { x: 0, y: 160, w: 200, h: 60 }
}
"##;
    let mut r6w = RuntimeWorld::from_dsl(r6_dsl);
    assert!(!r6w.bundle.has_errors(), "r6_dsl errors: {:?}", r6w.bundle.diagnostics);
    assert_eq!(get_txt(&r6w, "card_out"), "a=15 b=30 c=90 t=31");
    assert_eq!(get_txt(&r6w, "seed_out"), "8");
    assert_eq!(get_txt(&r6w, "box_out"), "103");
    r6w.set_state("base", DslValue::Number(20.0));
    r6w.set_state("bonus", DslValue::Number(7.0));
    assert_eq!(get_txt(&r6w, "card_out"), "a=25 b=50 c=150 t=51");
    assert_eq!(get_txt(&r6w, "seed_out"), "12");
    assert_eq!(get_txt(&r6w, "box_out"), "107");

    // 6. Round 7: Out-of-order independent caller overrides (`provide c: $b * 4; provide a: $base + 5`)
    //    stay in their own slots (without hoisting `c` before `b`), AND static shadowing `provide`s
    //    after/bracketing reactive `provide`s preserve exact sequential visibility + live `set` mutations!
    let r7_dsl = r##"
context application {
    provide base: 10
    provide x: 10
    provide bonus: 3
}
component CardR7() {
    provide a: $base
    provide b: $a * 2
    provide c: $b * 3
    text #r7_card "a={$a} b={$b} c={$c}" { x: 0, y: 0, w: 240, h: 24 }
}
screen Main {
    viewport: (600, 300)
    CardR7 #c7 {
        x: 0, y: 0, w: 240, h: 60
        provide c: $b * 4
        provide a: $base + 5
    }
    panel #p_seq {
        x: 0, y: 70, w: 240, h: 80
        provide captured: $x * 2
        provide x: 5
        provide derived: $x + $bonus
        button #p_seq_out "c={$captured} x={$x} d={$derived}" {
            x: 0, y: 0, w: 220, h: 28
            on click { set x = $x + 1 }
        }
    }
    panel #p_bracket {
        x: 0, y: 160, w: 240, h: 80
        provide x: 50
        provide y: $x * 2
        provide x: 100
        text #p_br_out "y={$y} x={$x}" { x: 0, y: 0, w: 200, h: 24 }
    }
}
"##;
    let mut r7w = RuntimeWorld::from_dsl(r7_dsl);
    assert!(!r7w.bundle.has_errors(), "r7_dsl errors: {:?}", r7w.bundle.diagnostics);
    assert_eq!(get_txt(&r7w, "r7_card"), "a=15 b=30 c=120");
    assert_eq!(get_txt(&r7w, "p_seq_out"), "c=20 x=5 d=8");
    assert_eq!(get_txt(&r7w, "p_br_out"), "y=100 x=100");
    r7w.set_state("base", DslValue::Number(20.0));
    r7w.set_state("x", DslValue::Number(100.0));
    assert_eq!(get_txt(&r7w, "r7_card"), "a=25 b=50 c=200");
    assert_eq!(get_txt(&r7w, "p_seq_out"), "c=200 x=5 d=8");
    assert_eq!(get_txt(&r7w, "p_br_out"), "y=100 x=100");
    let seq_btn_id = r7w.entity_by_dom_id("p_seq_out").unwrap().id;
    r7w.dispatch_event(EventKind::Click, Some(seq_btn_id), BTreeMap::new());
    assert_eq!(get_txt(&r7w, "p_seq_out"), "c=200 x=6 d=9");

    // 7. Round 8: Final static `provide` shadowing an earlier reactive param preserves `set` mutations,
    //    WAR dependence keeps caller capture/bracketed reads before later caller overrides, and
    //    unclosed `{$` in template does NOT swallow subsequent `{$c}` dependency!
    let r8_dsl = r##"
context application {
    provide default_count: 10
    provide x: 10
}
component CounterR8(count: 0) {
    provide count: 0
    provide doubled: $count * 2
    button #r8_cbtn "c={$count} d={$doubled}" {
        x: 0, y: 0, w: 200, h: 32
        on click { set count = $count + 1 }
    }
}
component WarComp() {
    provide x: 0
    provide derived: $x * 10
    text #r8_war "y={$y} x={$x} d={$derived}" { x: 0, y: 0, w: 240, h: 24 }
}
component UnclosedComp() {
    provide a: ""
    provide b: "out={$a}"
    text #r8_unc "{$b}" { x: 0, y: 0, w: 240, h: 24 }
}
screen Main {
    viewport: (600, 320)
    CounterR8 #r8_c (count: $default_count) { x: 0, y: 0, w: 220, h: 60 }
    WarComp #r8_w {
        x: 0, y: 70, w: 240, h: 60
        provide x: 50
        provide y: $x * 2
        provide x: 100
    }
    UnclosedComp #r8_u {
        x: 0, y: 140, w: 240, h: 60
        provide c: "42"
        provide a: "bad {$open then {$c}"
    }
}
"##;
    let mut r8w = RuntimeWorld::from_dsl(r8_dsl);
    assert!(!r8w.bundle.has_errors(), "r8_dsl errors: {:?}", r8w.bundle.diagnostics);
    assert_eq!(get_txt(&r8w, "r8_cbtn"), "c=0 d=0");
    let r8_btn_id = r8w.entity_by_dom_id("r8_cbtn").unwrap().id;
    r8w.dispatch_event(EventKind::Click, Some(r8_btn_id), BTreeMap::new());
    assert_eq!(
        get_txt(&r8w, "r8_cbtn"),
        "c=1 d=2",
        "Final static local state shadowing reactive param must preserve `set` mutations"
    );
    assert_eq!(get_txt(&r8w, "r8_war"), "y=100 x=100 d=1000");
    assert_eq!(get_txt(&r8w, "r8_unc"), "out=bad {$open then 42");

    // 8. Round 9: Out-of-order downstream component overrides reading upstream component slots
    //    (direct & transitive `c -> d -> a`) must NOT be WAR-hoisted ahead of upstream slots!
    let r9_dsl = r##"
context application { provide base: 10 }
component CardR9() {
    provide a: $base
    provide b: $a * 2
    provide c: $b * 3
    text #r9_c3 "a={$a} b={$b} c={$c} d={$d}" { x: 0, y: 0, w: 260, h: 24 }
}
component Card2R9() {
    provide a: $base
    provide c: $a * 3
    text #r9_c2 "a={$a} c={$c} d={$d}" { x: 0, y: 0, w: 240, h: 24 }
}
screen Main {
    viewport: (600, 300)
    CardR9 #inst3 {
        x: 0, y: 0, w: 260, h: 60
        provide c: $b * 4 + $a
        provide d: $c + $a
        provide a: $base + 5
    }
    Card2R9 #inst2 {
        x: 0, y: 70, w: 240, h: 60
        provide c: $a * 4
        provide d: $c + $a
        provide a: $base + 5
    }
}
"##;
    let mut r9w = RuntimeWorld::from_dsl(r9_dsl);
    assert!(!r9w.bundle.has_errors(), "r9_dsl errors: {:?}", r9w.bundle.diagnostics);
    assert_eq!(get_txt(&r9w, "r9_c3"), "a=15 b=30 c=135 d=150");
    assert_eq!(get_txt(&r9w, "r9_c2"), "a=15 c=60 d=75");
    r9w.set_state("base", DslValue::Number(20.0));
    assert_eq!(get_txt(&r9w, "r9_c3"), "a=25 b=50 c=225 d=250");
    assert_eq!(get_txt(&r9w, "r9_c2"), "a=25 c=100 d=125");

    // 9. Round 9B: WAW/RAW forward `min_slot` + `emit_slots` floor preserves caller order when
    //    earlier caller override reads a later non-overridden component provide (`b`)!
    let r9b_dsl = r##"
context application { provide base: 10 }
component CompR9B() {
    provide a: 1
    provide b: $base * 2
    text "a={$a} b={$b} x={$x}" { x: 0, y: 0, w: 240, h: 24 }
}
screen Main {
    viewport: (600, 300)
    CompR9B #waw_inst {
        x: 0, y: 0, w: 240, h: 60
        provide a: $b + 1
        provide a: 999
    }
    CompR9B #raw_inst {
        x: 0, y: 70, w: 240, h: 60
        provide x: $b + 1
        provide a: $x * 10
    }
}
"##;
    let r9bw = RuntimeWorld::from_dsl(r9b_dsl);
    assert!(!r9bw.bundle.has_errors(), "r9b_dsl errors: {:?}", r9bw.bundle.diagnostics);
    let r9b_texts: Vec<String> = r9bw
        .entities
        .values()
        .filter_map(|e| e.node.text.as_ref().map(|t| t.content.clone()))
        .collect();
    assert!(
        r9b_texts.contains(&"a=999 b=20 x={$x}".to_string()),
        "Final WAW `provide a: 999` must win after `provide a: $b + 1`: {r9b_texts:?}"
    );
    assert!(
        r9b_texts.contains(&"a=210 b=20 x=21".to_string()),
        "Acyclic RAW `b -> x -> a` must preserve order without inverting `a` before `x`: {r9b_texts:?}"
    );
}
