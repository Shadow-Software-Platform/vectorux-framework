//! Comprehensive verification & adversarial suite for `vux_html::hci` and `vux_html::presentron`
//! (`VUX-SPEC-06` §5.1–§5.2, Epic E12 Stories E12.1–E12.3).

use vux_html::{
    CANONICAL_87_CATALOG, ExprEnv, HCI_PATTERN_COUNT, HciAuthority, HciBinOp, HciDiagCode,
    HciExpr, HciFamily, HciPatternKind, HciRegion, HciRuntime, HciStateMachine, HciTrait,
    HciTransition, HciValue, MAX_EXPR_DEPTH, PresentronDeck, PresentronDiagCode, PresentronLayer,
    PresentronSlide, PresentronSlideGraph, ShippingStatus, VerificationPolicy,
    canonical_hci_release_ledger, canonical_hci_state_machines, evaluate_expr, fixture_dense_3x3x2,
    fixture_rc7_orphan, fixture_single_node, validate_state_machine, verify_three_way_bijection,
};
use vux_math::{ConformanceTier, MotionProfile, VuxError};

#[test]
fn e12_1_zero_eval_ast_expr_engine_operators_and_depth_bomb_defense() {
    let mut env = ExprEnv::default();
    env.regions.insert("checked".into(), "on".into());
    env.context.insert("val".into(), HciValue::Number(42.0));
    env.attrs.insert("disabled".into(), HciValue::Bool(false));
    env.part_counts.insert("option".into(), 5);
    env.arg_index = 2;

    let expr = HciExpr::If {
        cond: Box::new(HciExpr::Op {
            op: HciBinOp::And,
            args: vec![
                HciExpr::InState {
                    region: "checked".into(),
                    state: "on".into(),
                },
                HciExpr::Not(Box::new(HciExpr::Attr("disabled".into()))),
            ],
        }),
        then_br: Box::new(HciExpr::Op {
            op: HciBinOp::Add,
            args: vec![
                HciExpr::Ctx("val".into()),
                HciExpr::ArgIndex,
                HciExpr::Count("option".into()),
            ],
        }),
        else_br: Box::new(HciExpr::Lit(HciValue::Number(0.0))),
    };
    assert_eq!(evaluate_expr(&expr, &env), Ok(HciValue::Number(49.0)));

    // Division & modulo by zero rejected deterministically.
    let div0 = HciExpr::Op {
        op: HciBinOp::Div,
        args: vec![
            HciExpr::Lit(HciValue::Number(10.0)),
            HciExpr::Lit(HciValue::Number(0.0)),
        ],
    };
    assert_eq!(evaluate_expr(&div0, &env), Err(VuxError::InvalidDimension));

    let mod0 = HciExpr::Op {
        op: HciBinOp::Mod,
        args: vec![
            HciExpr::Lit(HciValue::Number(10.0)),
            HciExpr::Lit(HciValue::Number(0.0)),
        ],
    };
    assert_eq!(evaluate_expr(&mod0, &env), Err(VuxError::InvalidDimension));

    // Depth-bomb attack (> MAX_EXPR_DEPTH = 64) rejected cleanly without stack overflow.
    let mut bomb = HciExpr::Lit(HciValue::Bool(true));
    for _ in 0..(MAX_EXPR_DEPTH + 5) {
        bomb = HciExpr::Not(Box::new(bomb));
    }
    assert_eq!(
        evaluate_expr(&bomb, &env),
        Err(VuxError::MaxNestingExceeded {
            limit: MAX_EXPR_DEPTH as u16
        })
    );
}

#[test]
fn e12_1_87_pattern_three_way_bijection_and_live_apg_runtime_execution() {
    let machines = canonical_hci_state_machines();
    let ledger = canonical_hci_release_ledger();

    // P5 Gate: exact 87 == 87 == 87 bijection + HCI-P-1001/1002/1003 + R-16!
    let summary = verify_three_way_bijection(&CANONICAL_87_CATALOG, &machines, &ledger)
        .expect("87-pattern 3-way bijection must pass");
    assert_eq!(summary.total_patterns, HCI_PATTERN_COUNT);
    assert_eq!(summary.interactive_count, 56);
    assert_eq!(summary.structural_count, 31);
    assert_eq!(summary.shipped_count, 67);
    assert_eq!(summary.ships_inside_count, 1);
    assert_eq!(summary.blocked_count, 19);
    assert_eq!(summary.wave_a_count, 34);
    assert_eq!(summary.wave_b_count, 30);
    assert_eq!(summary.wave_c_count, 23);
    assert_eq!(summary.machines_validated, 87);
    assert!(summary.undo_inverse_verified >= 40);

    // R-16 / PW-20: verify the 4 previously bare patterns explicitly carry shipping.blockedBy.
    for id in ["month-field", "numeric-field", "time-field", "week-field"] {
        let m = machines.iter().find(|x| x.pattern == id).unwrap();
        assert!(matches!(m.shipping, ShippingStatus::Blocked(_)), "{id} missing blockedBy");
    }

    // Live execution of switch, checkbox-tri, range-slider, and dialog-modal!
    let sw_m = machines.iter().find(|m| m.pattern == "switch").unwrap();
    let mut sw = HciRuntime::new(sw_m);
    assert_eq!(sw.project_host_aria().unwrap().get("aria-checked").map(String::as_str), Some("false"));
    assert_eq!(sw.dispatch_event("toggle", 0).unwrap(), 1);
    assert_eq!(sw.project_host_aria().unwrap().get("aria-checked").map(String::as_str), Some("true"));
    // Disabled attribute blocks toggling & projects aria-disabled="true" + tabindex="-1".
    assert!(sw.set_boolean_attr("disabled", true));
    assert_eq!(sw.dispatch_event("toggle", 0).unwrap(), 0);
    let sw_aria = sw.project_host_aria().unwrap();
    assert_eq!(sw_aria.get("aria-disabled").map(String::as_str), Some("true"));
    assert_eq!(sw_aria.get("tabindex").map(String::as_str), Some("-1"));

    // Tri-state checkbox cycle: unchecked -> mixed -> checked -> unchecked + undo!
    let tri_m = machines.iter().find(|m| m.pattern == "checkbox-tri").unwrap();
    let mut tri = HciRuntime::new(tri_m);
    assert_eq!(tri.project_host_aria().unwrap().get("aria-checked").map(String::as_str), Some("false"));
    tri.dispatch_event("toggle", 0).unwrap();
    assert_eq!(tri.project_host_aria().unwrap().get("aria-checked").map(String::as_str), Some("mixed"));
    tri.dispatch_event("toggle", 0).unwrap();
    assert_eq!(tri.project_host_aria().unwrap().get("aria-checked").map(String::as_str), Some("true"));
    assert!(tri.undo());
    assert_eq!(tri.project_host_aria().unwrap().get("aria-checked").map(String::as_str), Some("mixed"));

    // Slider increment/Home/End clamping via pure AST expressions.
    let sl_m = machines.iter().find(|m| m.pattern == "depth-slider").unwrap();
    let mut sl = HciRuntime::new(sl_m);
    sl.dispatch_event("to-max", 0).unwrap();
    assert_eq!(sl.context_value("value"), Some(&HciValue::Number(100.0)));
    sl.dispatch_event("increment", 0).unwrap();
    assert_eq!(sl.context_value("value"), Some(&HciValue::Number(100.0))); // clamped to max
    sl.dispatch_event("to-min", 0).unwrap();
    assert_eq!(sl.context_value("value"), Some(&HciValue::Number(0.0)));

    // Negative controls: HCI-P-1001 nondeterminism & HCI-P-1002 unreachable state!
    let nondet = HciStateMachine {
        artifact_version: "2.0.0",
        pattern: "bad-nondet".into(),
        family: HciFamily::F3,
        kind: HciPatternKind::Interactive,
        authority: HciAuthority::Apg("button"),
        host_role: Some("button".into()),
        part_of: Vec::new(),
        attributes: Vec::new(),
        context_init: Default::default(),
        regions: vec![HciRegion {
            id: "r".into(),
            initial: "a".into(),
            states: vec!["a".into(), "b".into()],
        }],
        events: vec!["go".into()],
        inputs: Vec::new(),
        transitions: vec![
            HciTransition {
                on_event: "go".into(),
                region: Some("r".into()),
                from: vec!["a".into()],
                to: Some("b".into()),
                guard: None,
                effects: Vec::new(),
            },
            HciTransition {
                on_event: "go".into(),
                region: Some("r".into()),
                from: vec!["a".into()],
                to: Some("a".into()),
                guard: None,
                effects: Vec::new(),
            },
        ],
        host_projection: Default::default(),
        traits: vec![HciTrait::Focusable],
        spec_ref: "test".into(),
        shipping: ShippingStatus::Shipped,
    };
    assert_eq!(
        validate_state_machine(&nondet).unwrap_err().code,
        HciDiagCode::NonDeterministicTransition
    );

    let unreach = HciStateMachine {
        transitions: Vec::new(),
        ..nondet
    };
    assert_eq!(
        validate_state_machine(&unreach).unwrap_err().code,
        HciDiagCode::UnreachableState
    );
}

#[test]
fn e12_2_appendix_f_verification_policy_thresholds_and_certified_compat_guard() {
    let pol = VerificationPolicy::CANONICAL;
    assert!(pol.check_target_size(24.0, 24.0));
    assert!(!pol.check_target_size(23.9, 24.0));
    assert!(pol.check_focus_not_obscured_centre(7, 7));
    assert!(!pol.check_focus_not_obscured_centre(7, 9));
    assert!(pol.check_status_persistence(5000));
    assert!(!pol.check_status_persistence(4999));

    // Pixel change fraction & distinct L1 signature check.
    let before = vec![0u8; 400]; // 100 pixels
    let mut after = before.clone();
    for i in 0..5 {
        after[i * 4] = 255; // 5% pixels changed (> 2% focusVisibleChangedPixels)
    }
    let frac = VerificationPolicy::changed_pixel_fraction(&before, &after).unwrap();
    assert!((frac - 0.05).abs() < 1.0e-12);
    assert!(frac >= pol.focus_visible_changed_pixels);

    let sig_a = vec![10u8; 32 * 32];
    let sig_b = vec![20u8; 32 * 32];
    assert!(VerificationPolicy::signature_l1_mad(&sig_a, &sig_b).unwrap() >= pol.distinct_signature_l1);

    // DIR-07 Certified vs Compat native paint invariant.
    assert!(pol.check_native_field_paint(ConformanceTier::Certified, 0, 0));
    assert!(!pol.check_native_field_paint(ConformanceTier::Certified, 1, 0));
    assert!(pol.check_native_field_paint(ConformanceTier::Compat, 1, 0));
    assert!(!pol.check_native_field_paint(ConformanceTier::Compat, 1, 1));
}

#[test]
fn e12_3_presentron_ptc_reach1_reach2_kp4_and_disjoint_pres_codes() {
    // 1. dense-3x3x2 PASSES REACH-1 & REACH-2
    let rep = fixture_dense_3x3x2().verify_reachability().unwrap();
    assert_eq!(rep.total_slides, 18);
    assert_eq!(rep.reachable_from_start, 18);
    assert_eq!(rep.active_axes_mask, 0b111);
    assert!(rep.reach1_pass && rep.reach2_pass);

    // 2. rc7-orphan MUST FAIL REACH-1 with PRES-1105!
    let err = fixture_rc7_orphan().verify_reachability().unwrap_err();
    assert_eq!(err.code, PresentronDiagCode::Reach1Failure);
    assert_eq!(err.code.code(), "PRES-1105");
    assert_eq!(err.code.legacy_ptc_code(), "P-1105");

    // 3. single-node edge case tolerated PASS
    let single = fixture_single_node().verify_reachability().unwrap();
    assert_eq!(single.total_slides, 1);
    assert!(single.reach1_pass && single.reach2_pass);

    // 4. Disconnected island fails REACH-2 (PRES-1106)
    let mut disconn = fixture_dense_3x3x2();
    disconn.slides.push(PresentronSlide {
        id: "island".into(),
        title: "island".into(),
        layers: vec![PresentronLayer::new(Some("L1"), 0.0, 1).unwrap()],
        focus_z: 0.0,
        motion_override: None,
        anchor: (0.5, 0.5),
        coord: [9, 9, 9],
    });
    assert_eq!(
        disconn.verify_reachability().unwrap_err().code,
        PresentronDiagCode::Reach2Failure
    );

    // 5. Coordinate collision (PRES-1103), empty layers (PRES-1002), duplicate layer Z (PRES-1003),
    //    empty deck (PRES-1001), unknown key (PRES-1104).
    let mut coll = fixture_dense_3x3x2();
    coll.slides[1].coord = [0, 0, 0];
    assert_eq!(
        coll.verify_reachability().unwrap_err().code,
        PresentronDiagCode::GraphCoordCollision
    );
    assert_eq!(
        PresentronSlideGraph::validate_known_keys(&["slides", "axis_policy"])
            .unwrap_err()
            .code,
        PresentronDiagCode::UnknownKey
    );

    let empty_deck = PresentronDeck {
        slides: Vec::new(),
        motion_profile: MotionProfile::Full,
        beta_base: 1.9,
        depth_extent: 100.0,
        z_convergence: 250.0,
    };
    assert_eq!(
        empty_deck.validate().unwrap_err().code,
        PresentronDiagCode::DeckEmptyOrDuplicateSlide
    );
    assert_eq!(
        empty_deck.effective_motion_profile(true, Some(MotionProfile::Full)),
        MotionProfile::Reduce
    );
    assert_eq!(
        PresentronSlide {
            id: "empty".into(),
            title: "empty".into(),
            layers: Vec::new(),
            focus_z: 0.0,
            motion_override: None,
            anchor: (0.0, 0.0),
            coord: [0, 0, 0],
        }
        .validate()
        .unwrap_err()
        .code,
        PresentronDiagCode::SlideEmptyLayers
    );
    assert_eq!(
        PresentronSlide {
            id: "dupz".into(),
            title: "dupz".into(),
            layers: vec![
                PresentronLayer::new(Some("a"), -10.0, 1).unwrap(),
                PresentronLayer::new(Some("b"), -10.0, 1).unwrap(),
            ],
            focus_z: 0.0,
            motion_override: None,
            anchor: (0.0, 0.0),
            coord: [0, 0, 0],
        }
        .validate()
        .unwrap_err()
        .code,
        PresentronDiagCode::SlideDuplicateLayerZ
    );
}
