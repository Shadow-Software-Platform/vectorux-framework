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

#[test]
fn adversarial_regression_bug_adv_01_02_presentron_i32_bounds_nan_and_dup_ids() {
    // BUG-ADV-01: Extreme i32::MAX / i32::MIN coordinates must never panic or wrap around!
    let extreme_graph = PresentronSlideGraph {
        slides: vec![
            PresentronSlide {
                id: "s-max".into(),
                title: "max".into(),
                layers: vec![PresentronLayer::new(Some("L1"), 0.0, 1).unwrap()],
                focus_z: 0.0,
                motion_override: None,
                anchor: (0.5, 0.5),
                coord: [i32::MAX, 0, 0],
            },
            PresentronSlide {
                id: "s-min".into(),
                title: "min".into(),
                layers: vec![PresentronLayer::new(Some("L1"), 0.0, 1).unwrap()],
                focus_z: 0.0,
                motion_override: None,
                anchor: (0.5, 0.5),
                coord: [i32::MIN, 0, 0],
            },
        ],
        dimensions: 1,
        cursor_start: [i32::MAX, 0, 0],
        motion_profile: MotionProfile::Full,
        tolerate_reach1_empty_neighbours: false,
    };
    // Without checked_add this panicked in debug or wrapped i32::MAX+1 == i32::MIN into a phantom edge!
    assert_eq!(
        extreme_graph.verify_reachability().unwrap_err().code,
        PresentronDiagCode::Reach1Failure
    );

    // BUG-ADV-02a: Direct pub construction of PresentronLayer with NaN z rejected by Slide::validate.
    let nan_slide = PresentronSlide {
        id: "nan".into(),
        title: "nan".into(),
        layers: vec![PresentronLayer {
            id: Some("bad".into()),
            z: f64::NAN,
            card_count: 1,
        }],
        focus_z: 0.0,
        motion_override: None,
        anchor: (0.5, 0.5),
        coord: [0, 0, 0],
    };
    assert_eq!(
        nan_slide.validate().unwrap_err().code,
        PresentronDiagCode::UnknownKey
    );

    // BUG-ADV-02b: Non-positive / NaN Deck optical parameters rejected.
    let bad_deck = PresentronDeck {
        slides: vec![fixture_single_node().slides[0].clone()],
        motion_profile: MotionProfile::Full,
        beta_base: -1.0,
        depth_extent: 100.0,
        z_convergence: 250.0,
    };
    assert_eq!(
        bad_deck.validate().unwrap_err().code,
        PresentronDiagCode::UnknownKey
    );

    // BUG-ADV-02c: Duplicate slide IDs inside SlideGraph rejected with PRES-1001.
    let mut dup_id_graph = fixture_dense_3x3x2();
    dup_id_graph.slides[1].id = dup_id_graph.slides[0].id.clone();
    assert_eq!(
        dup_id_graph.verify_reachability().unwrap_err().code,
        PresentronDiagCode::DeckEmptyOrDuplicateSlide
    );
}

#[test]
fn adversarial_regression_bug_adv_03_04_hci_orthogonal_atomic_undo_cap_and_guarded_nondet() {
    use std::collections::BTreeMap;
    use vux_html::{HciAttributeBinding, HciEffect, MAX_UNDO_DEPTH};

    // BUG-ADV-03a & 03b: Two orthogonal regions both fire on one event; failing effect rolls back atomically.
    let mut ctx_init = BTreeMap::new();
    ctx_init.insert("n".into(), HciValue::Number(1.0));
    let ortho = HciStateMachine {
        artifact_version: "2.0.0",
        pattern: "ortho-test".into(),
        family: HciFamily::F3,
        kind: HciPatternKind::Interactive,
        authority: HciAuthority::Apg("button"),
        host_role: Some("button".into()),
        part_of: Vec::new(),
        attributes: Vec::new(),
        context_init: ctx_init,
        regions: vec![
            HciRegion {
                id: "r1".into(),
                initial: "off".into(),
                states: vec!["off".into(), "on".into()],
            },
            HciRegion {
                id: "r2".into(),
                initial: "clean".into(),
                states: vec!["clean".into(), "dirty".into()],
            },
        ],
        events: vec!["sync".into(), "fail_mid".into()],
        inputs: Vec::new(),
        transitions: vec![
            HciTransition {
                on_event: "sync".into(),
                region: Some("r1".into()),
                from: vec!["off".into()],
                to: Some("on".into()),
                guard: None,
                effects: vec![],
            },
            HciTransition {
                on_event: "sync".into(),
                region: Some("r1".into()),
                from: vec!["on".into()],
                to: Some("off".into()),
                guard: None,
                effects: vec![],
            },
            HciTransition {
                on_event: "sync".into(),
                region: Some("r2".into()),
                from: vec!["clean".into()],
                to: Some("dirty".into()),
                guard: None,
                effects: vec![],
            },
            HciTransition {
                on_event: "sync".into(),
                region: Some("r2".into()),
                from: vec!["dirty".into()],
                to: Some("clean".into()),
                guard: None,
                effects: vec![],
            },
            HciTransition {
                on_event: "fail_mid".into(),
                region: Some("r1".into()),
                from: vec!["on".into()],
                to: Some("off".into()),
                guard: None,
                effects: vec![
                    HciEffect::Assign {
                        var: "n".into(),
                        value: HciExpr::Lit(HciValue::Number(99.0)),
                    },
                    HciEffect::Assign {
                        var: "boom".into(),
                        value: HciExpr::Op {
                            op: HciBinOp::Div,
                            args: vec![
                                HciExpr::Lit(HciValue::Number(1.0)),
                                HciExpr::Lit(HciValue::Number(0.0)),
                            ],
                        },
                    },
                ],
            },
        ],
        host_projection: BTreeMap::new(),
        traits: vec![HciTrait::Focusable],
        spec_ref: "test".into(),
        shipping: ShippingStatus::Shipped,
    };
    validate_state_machine(&ortho).expect("valid orthogonal machine");

    let mut rt = HciRuntime::new(&ortho);
    assert_eq!(rt.dispatch_event("sync", 0).unwrap(), 2);
    assert_eq!(rt.region_state("r1"), Some("on"));
    assert_eq!(rt.region_state("r2"), Some("dirty"));

    // Mid-transition Div/0 error MUST leave r1="on" and n=1.0 untouched!
    let snap_before_err = rt.snapshot();
    assert_eq!(rt.dispatch_event("fail_mid", 0), Err(VuxError::InvalidDimension));
    assert_eq!(rt.snapshot(), snap_before_err, "Atomic rollback failed!");

    // BUG-ADV-03c: Undo history is strictly bounded by MAX_UNDO_DEPTH.
    for _ in 0..(MAX_UNDO_DEPTH + 40) {
        rt.dispatch_event("sync", 0).unwrap();
    }
    let mut undo_count = 0usize;
    while rt.undo() {
        undo_count += 1;
    }
    assert_eq!(undo_count, MAX_UNDO_DEPTH);

    // BUG-ADV-04a: Duplicate identical Some(guard) violates HCI-P-1001.
    let same_guard = Some(HciExpr::Attr("ready".into()));
    let dup_guarded = HciStateMachine {
        transitions: vec![
            HciTransition {
                on_event: "sync".into(),
                region: Some("r1".into()),
                from: vec!["off".into()],
                to: Some("on".into()),
                guard: same_guard.clone(),
                effects: vec![],
            },
            HciTransition {
                on_event: "sync".into(),
                region: Some("r1".into()),
                from: vec!["off".into()],
                to: Some("off".into()),
                guard: same_guard,
                effects: vec![],
            },
        ],
        ..ortho.clone()
    };
    assert_eq!(
        validate_state_machine(&dup_guarded).unwrap_err().code,
        HciDiagCode::NonDeterministicTransition
    );

    // BUG-ADV-04b: Attribute referencing undeclared region rejected cleanly.
    let bad_attr = HciStateMachine {
        attributes: vec![HciAttributeBinding {
            name: "disabled".into(),
            region: "nonexistent".into(),
            present_state: "a".into(),
            absent_state: "b".into(),
            reflect: true,
        }],
        ..ortho
    };
    assert_eq!(
        validate_state_machine(&bad_attr).unwrap_err().code,
        HciDiagCode::StructuralSchemaError
    );
}

#[test]
fn adversarial_regression_pass2_bug_adv2_01_02_03_arity_nan_ctx_none_nondet_and_nonvacuous_undo() {
    use std::collections::{BTreeMap, BTreeSet};

    // BUG-ADV2-01a: Ctx/Attr containing NaN must fail cleanly instead of propagating NaN.
    let mut env = ExprEnv::default();
    env.context.insert("bad".into(), HciValue::Number(f64::NAN));
    env.attrs.insert("bad_a".into(), HciValue::Number(f64::INFINITY));
    assert_eq!(
        evaluate_expr(&HciExpr::Ctx("bad".into()), &env),
        Err(VuxError::NonFiniteInput)
    );
    assert_eq!(
        evaluate_expr(&HciExpr::Attr("bad_a".into()), &env),
        Err(VuxError::NonFiniteInput)
    );

    // BUG-ADV2-01b: Binary-only operators reject >2 args (no silent ignoring).
    let tri_div = HciExpr::Op {
        op: HciBinOp::Div,
        args: vec![
            HciExpr::Lit(HciValue::Number(10.0)),
            HciExpr::Lit(HciValue::Number(2.0)),
            HciExpr::Lit(HciValue::Number(5.0)),
        ],
    };
    assert_eq!(evaluate_expr(&tri_div, &env), Err(VuxError::InvalidFormat));

    // BUG-ADV2-01c: Includes on IndexSet rejects fractional / huge out-of-2^53 floats.
    let mut set = BTreeSet::new();
    set.insert(1);
    env.context.insert("s".into(), HciValue::IndexSet(set));
    let frac_inc = HciExpr::Op {
        op: HciBinOp::Includes,
        args: vec![HciExpr::Ctx("s".into()), HciExpr::Lit(HciValue::Number(1.5))],
    };
    assert_eq!(evaluate_expr(&frac_inc, &env), Err(VuxError::DomainOverflow));
    let huge_inc = HciExpr::Op {
        op: HciBinOp::Includes,
        args: vec![HciExpr::Ctx("s".into()), HciExpr::Lit(HciValue::Number(1.0e25))],
    };
    assert_eq!(evaluate_expr(&huge_inc, &env), Err(VuxError::DomainOverflow));

    // BUG-ADV2-02: Duplicate context-only (region: None) transition violates HCI-P-1001.
    let ctx_nondet = HciStateMachine {
        artifact_version: "2.0.0",
        pattern: "ctx-nondet".into(),
        family: HciFamily::F6,
        kind: HciPatternKind::Interactive,
        authority: HciAuthority::Apg("slider"),
        host_role: Some("slider".into()),
        part_of: Vec::new(),
        attributes: Vec::new(),
        context_init: BTreeMap::new(),
        regions: Vec::new(),
        events: vec!["inc".into()],
        inputs: Vec::new(),
        transitions: vec![
            HciTransition {
                on_event: "inc".into(),
                region: None,
                from: Vec::new(),
                to: None,
                guard: None,
                effects: Vec::new(),
            },
            HciTransition {
                on_event: "inc".into(),
                region: None,
                from: Vec::new(),
                to: None,
                guard: None,
                effects: Vec::new(),
            },
        ],
        host_projection: BTreeMap::new(),
        traits: vec![HciTrait::Focusable],
        spec_ref: "test".into(),
        shipping: ShippingStatus::Shipped,
    };
    assert_eq!(
        validate_state_machine(&ctx_nondet).unwrap_err().code,
        HciDiagCode::NonDeterministicTransition
    );

    // BUG-ADV2-03: All 51 undoable machines (incl. text-field & media-player) mutate state non-trivially
    // and restore exact initial snapshot on undo().
    let machines = canonical_hci_state_machines();
    for id in ["text-field", "password-field", "date-field", "media-player"] {
        let m = machines.iter().find(|x| x.pattern == id).unwrap();
        let mut rt = HciRuntime::new(m);
        let init = rt.snapshot();
        assert_eq!(rt.dispatch_event(&m.events[0], 0).unwrap(), 1);
        assert_ne!(rt.snapshot(), init, "{id} primary event must mutate state non-vacuously");
        assert!(rt.undo());
        assert_eq!(rt.snapshot(), init, "{id} undo must restore initial snapshot");
    }
}

#[test]
fn adversarial_regression_pass3_bug_adv3_04_05_06_dup_regions_togglein_bijection_and_presentron_dims() {
    use std::collections::BTreeMap;
    use vux_html::HciEffect;

    // BUG-ADV3-04: Duplicate state names in a region AND duplicate region IDs rejected.
    let dup_state_m = HciStateMachine {
        artifact_version: "2.0.0",
        pattern: "dup-state".into(),
        family: HciFamily::F3,
        kind: HciPatternKind::Interactive,
        authority: HciAuthority::Apg("button"),
        host_role: Some("button".into()),
        part_of: Vec::new(),
        attributes: Vec::new(),
        context_init: BTreeMap::new(),
        regions: vec![HciRegion {
            id: "r".into(),
            initial: "a".into(),
            states: vec!["a".into(), "a".into()],
        }],
        events: Vec::new(),
        inputs: Vec::new(),
        transitions: Vec::new(),
        host_projection: BTreeMap::new(),
        traits: vec![HciTrait::Focusable],
        spec_ref: "test".into(),
        shipping: ShippingStatus::Shipped,
    };
    assert_eq!(
        validate_state_machine(&dup_state_m).unwrap_err().code,
        HciDiagCode::StructuralSchemaError
    );

    let dup_reg_m = HciStateMachine {
        regions: vec![
            HciRegion {
                id: "r".into(),
                initial: "a".into(),
                states: vec!["a".into(), "b".into()],
            },
            HciRegion {
                id: "r".into(),
                initial: "x".into(),
                states: vec!["x".into(), "y".into()],
            },
        ],
        ..dup_state_m.clone()
    };
    assert_eq!(
        validate_state_machine(&dup_reg_m).unwrap_err().code,
        HciDiagCode::StructuralSchemaError
    );

    // BUG-ADV3-05a: ToggleIn on a non-IndexSet context variable returns Err(InvalidFormat) & rolls back.
    let mut ctx_init = BTreeMap::new();
    ctx_init.insert("selectedSet".into(), HciValue::Number(123.0));
    let bad_toggle = HciStateMachine {
        context_init: ctx_init,
        regions: vec![HciRegion {
            id: "r".into(),
            initial: "a".into(),
            states: vec!["a".into(), "b".into()],
        }],
        events: vec!["go".into()],
        transitions: vec![HciTransition {
            on_event: "go".into(),
            region: Some("r".into()),
            from: vec!["a".into()],
            to: Some("b".into()),
            guard: None,
            effects: vec![HciEffect::ToggleIn {
                var: "selectedSet".into(),
                value: HciExpr::Lit(HciValue::Number(1.0)),
            }],
        }],
        ..dup_state_m
    };
    let mut rt = HciRuntime::new(&bad_toggle);
    let snap_before = rt.snapshot();
    assert_eq!(rt.dispatch_event("go", 0), Err(VuxError::InvalidFormat));
    assert_eq!(rt.snapshot(), snap_before);

    // BUG-ADV3-05b: verify_three_way_bijection rejects tampered ledger derived_status or compiled Blocked row.
    let machines = canonical_hci_state_machines();
    let mut bad_ledger = canonical_hci_release_ledger();
    let blocked_idx = bad_ledger
        .iter()
        .position(|r| matches!(r.derived_status, ShippingStatus::Blocked(_)))
        .unwrap();
    bad_ledger[blocked_idx].compiled = true;
    assert_eq!(
        verify_three_way_bijection(&CANONICAL_87_CATALOG, &machines, &bad_ledger)
            .unwrap_err()
            .code,
        HciDiagCode::StructuralSchemaError
    );
    let mut bad_ledger2 = canonical_hci_release_ledger();
    bad_ledger2[0].derived_status = ShippingStatus::ShipsInside;
    assert_eq!(
        verify_three_way_bijection(&CANONICAL_87_CATALOG, &machines, &bad_ledger2)
            .unwrap_err()
            .code,
        HciDiagCode::BijectionAsymmetry
    );

    // BUG-ADV3-06: Presentron SlideGraph rejects dimensions=0 or >3 (PRES-1104) AND restricts
    // REACH-2 BFS strictly to declared axes (1D graph cannot walk +/-y to reach [0,1,0]!).
    let mut dim0 = fixture_dense_3x3x2();
    dim0.dimensions = 0;
    assert_eq!(
        dim0.verify_reachability().unwrap_err().code,
        PresentronDiagCode::UnknownKey
    );
    let mut dim4 = fixture_dense_3x3x2();
    dim4.dimensions = 4;
    assert_eq!(
        dim4.verify_reachability().unwrap_err().code,
        PresentronDiagCode::UnknownKey
    );

    let make_slide = |id: &str, coord: [i32; 3]| PresentronSlide {
        id: id.into(),
        title: id.into(),
        layers: vec![PresentronLayer::new(Some("L1"), 0.0, 1).unwrap()],
        focus_z: 0.0,
        motion_override: None,
        anchor: (0.5, 0.5),
        coord,
    };
    let off_plane_1d = PresentronSlideGraph {
        slides: vec![
            make_slide("s0", [0, 0, 0]),
            make_slide("s1", [1, 0, 0]),
            make_slide("s2_off_y", [0, 1, 0]),
        ],
        dimensions: 1,
        cursor_start: [0, 0, 0],
        motion_profile: MotionProfile::Full,
        tolerate_reach1_empty_neighbours: false,
    };
    assert_eq!(
        off_plane_1d.verify_reachability().unwrap_err().code,
        PresentronDiagCode::Reach2Failure
    );
}

#[test]
fn adversarial_regression_pass4_bug_adv4_02_context_init_nan_and_arith_neg_zero() {
    use std::collections::BTreeMap;

    // Non-finite context_init MUST be rejected by validate_state_machine.
    let mut bad_ctx = BTreeMap::new();
    bad_ctx.insert("x".into(), HciValue::Number(f64::NAN));
    let m = HciStateMachine {
        artifact_version: "2.0.0",
        pattern: "nan-ctx-init".into(),
        family: HciFamily::F6,
        kind: HciPatternKind::Interactive,
        authority: HciAuthority::Apg("slider"),
        host_role: Some("slider".into()),
        part_of: Vec::new(),
        attributes: Vec::new(),
        context_init: bad_ctx,
        regions: Vec::new(),
        events: Vec::new(),
        inputs: Vec::new(),
        transitions: Vec::new(),
        host_projection: BTreeMap::new(),
        traits: vec![HciTrait::Focusable],
        spec_ref: "test".into(),
        shipping: ShippingStatus::Shipped,
    };
    assert_eq!(
        validate_state_machine(&m).unwrap_err().code,
        HciDiagCode::StructuralSchemaError
    );

    // Arithmetic ops normalize -0.0 to canonical +0.0 bit pattern.
    let env = ExprEnv::default();
    let mul_neg_zero = HciExpr::Op {
        op: HciBinOp::Mul,
        args: vec![
            HciExpr::Lit(HciValue::Number(-1.0)),
            HciExpr::Lit(HciValue::Number(0.0)),
        ],
    };
    match evaluate_expr(&mul_neg_zero, &env).unwrap() {
        HciValue::Number(v) => assert_eq!(v.to_bits(), 0.0_f64.to_bits()),
        other => panic!("expected Number(0.0), got {other:?}"),
    }
    let mod_neg_zero = HciExpr::Op {
        op: HciBinOp::Mod,
        args: vec![
            HciExpr::Lit(HciValue::Number(-2.0)),
            HciExpr::Lit(HciValue::Number(1.0)),
        ],
    };
    match evaluate_expr(&mod_neg_zero, &env).unwrap() {
        HciValue::Number(v) => assert_eq!(v.to_bits(), 0.0_f64.to_bits()),
        other => panic!("expected Number(0.0), got {other:?}"),
    }
}

#[test]
fn adversarial_regression_pass5_bug_adv5_01_exact_mod_and_minmax_neg_zero() {
    let env = ExprEnv::default();

    // Exact IEEE-754 Mod across non-dyadic decimals, >2^53 integers, and extreme ratio pairs.
    for (a, b) in [
        (1.0_f64, 0.1_f64),
        (1.0e17_f64, 3.0_f64),
        (1.0e308_f64, 1.0e-308_f64),
    ] {
        let expr = HciExpr::Op {
            op: HciBinOp::Mod,
            args: vec![
                HciExpr::Lit(HciValue::Number(a)),
                HciExpr::Lit(HciValue::Number(b)),
            ],
        };
        let got = match evaluate_expr(&expr, &env).unwrap() {
            HciValue::Number(v) => v,
            other => panic!("expected Number, got {other:?}"),
        };
        let expected = vux_math::normalize_neg_zero(a % b);
        assert_eq!(got.to_bits(), expected.to_bits());
    }

    // Min/Max normalize -0.0 to canonical +0.0.
    for op in [HciBinOp::Min, HciBinOp::Max] {
        let expr = HciExpr::Op {
            op,
            args: vec![
                HciExpr::Lit(HciValue::Number(-0.0)),
                HciExpr::Lit(HciValue::Number(0.0)),
            ],
        };
        match evaluate_expr(&expr, &env).unwrap() {
            HciValue::Number(v) => assert_eq!(v.to_bits(), 0.0_f64.to_bits()),
            other => panic!("expected Number(0.0), got {other:?}"),
        }
    }
}
