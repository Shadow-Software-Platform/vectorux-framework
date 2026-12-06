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
