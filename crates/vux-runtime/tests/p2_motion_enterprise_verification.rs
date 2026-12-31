//! Phase P2 Verification Suite (`VUX-SPEC-13` §4):
//! Tier-1 Spring Motion (`SpringStepperQ30` + `K-P-4` + `VUX-BRIDGE-SPRING`),
//! Animated Vector Icons, `SlideToConfirm`, `PermissionPolicy` (0.0 px RBAC layout invariance),
//! `Optimistic<T>` (`VirtualClock` 5s rollback), and Enterprise `Table` (filter, multi-select,
//! column resize, permission-gated inline edit, keyboard grid nav, keyed reconciliation).

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use accesskit::Role;
use vux_math::{EasingCurve, MotionProfile, SpringParams};
use vux_runtime::prelude::*;
use vux_runtime::{
    ClockPort, LayoutRect, StructuredHit, TaffyLayoutEngine, animated_icon_to_bezpath,
    effective_table_col_widths, reconcile_trees, table_visible_row_indices, trim_bezpath,
};

#[derive(Default)]
struct P2HarnessApp {
    permission: PermissionPolicy,
    events: Vec<UiEvent>,
    table_rows: Vec<Vec<String>>,
    table_editable: bool,
    table_filter: String,
    slide_confirmed_count: usize,
}

impl P2HarnessApp {
    fn new_enterprise() -> Self {
        let mut rows = Vec::with_capacity(100);
        for i in 0..100 {
            rows.push(vec![
                format!("row-{i}"),
                format!("Service-{i:03}"),
                if i % 2 == 0 {
                    String::from("healthy")
                } else {
                    String::from("degraded")
                },
            ]);
        }
        Self {
            permission: PermissionPolicy::Allowed,
            events: Vec::new(),
            table_rows: rows,
            table_editable: true,
            table_filter: String::new(),
            slide_confirmed_count: 0,
        }
    }
}

impl VuxApp for P2HarnessApp {
    type Message = ();

    fn view(&self, _ctx: &ViewContext<'_>) -> Element {
        let mut tbl = table(
            vec![
                TableColumn::new("ID", 110.0),
                TableColumn::new("Service", 190.0),
                TableColumn::new("Status", 140.0),
            ],
            self.table_rows.clone(),
        )
        .key("erp_table")
        .height_px(260.0)
        .permission(self.permission.clone());
        if let UiNodeKind::Table {
            editable,
            filter_query,
            ..
        } = &mut tbl.kind
        {
            *editable = self.table_editable;
            *filter_query = self.table_filter.clone();
        }

        let mut ico = vector_icon(VectorIconName::CheckCircle, 24.0, [92, 224, 168, 255])
            .key("anim_check_icon");
        if let UiNodeKind::VectorIcon { anim, .. } = &mut ico.kind {
            *anim = IconAnimation {
                kind: IconAnimKind::StrokeTrim,
                progress: 0.5,
                loop_mode: false,
            };
        }

        col()
            .gap(12.0)
            .pad(16.0)
            .child(
                row()
                    .gap(12.0)
                    .child(
                        input("alpha", "Enter code")
                            .key("rbac_input")
                            .width_px(200.0)
                            .permission(self.permission.clone()),
                    )
                    .child(
                        button("Deploy", "action.deploy")
                            .key("rbac_button")
                            .permission(self.permission.clone()),
                    )
                    .child(
                        slide_to_confirm("Slide to Deploy", "Deployed", "deploy.prod")
                            .key("deploy_slider")
                            .width_px(280.0)
                            .permission(self.permission.clone()),
                    )
                    .child(ico),
            )
            .child(tbl)
    }

    fn update(&mut self, _msg: Self::Message, _cmds: &mut CommandQueue<Self::Message>) {}

    fn on_ui_event(&mut self, event: UiEvent, _cmds: &mut CommandQueue<Self::Message>) {
        if let UiEvent::SlideConfirmed { .. } = &event {
            self.slide_confirmed_count += 1;
        }
        if let UiEvent::TableCellEdited {
            row,
            col,
            ref new_value,
            ..
        } = event
            && let Some(r) = self.table_rows.get_mut(row)
            && let Some(cell) = r.get_mut(col)
        {
            *cell = new_value.clone();
        }
        self.events.push(event);
    }
}

#[test]
fn p2_tier1_spring_motion_kp4_and_vux_bridge_spring_resolution() {
    // 1. VUX-DSL valid SpringBinding bridges cleanly into UiTree.node_spring_specs with 0 VUX-BRIDGE-SPRING diagnostics
    let src = r#"
screen main {
    col #root_box {
        card #card_spring {
            text: "Spring Panel"
            width: 240
            height: 80
        }
    }
}
"#;
    let bundle = vux_dsl::compile_dsl(src);
    let mut world = vux_dsl::RuntimeWorld::from_bundle(bundle);
    let eid = *world
        .dom_index
        .get("card_spring")
        .expect("card_spring entity");
    let spring_params = SpringParams {
        omega0: 18.0,
        zeta: 0.72,
        eps_pos: 1.0e-3,
        eps_vel: 1.0e-3,
    };
    {
        let ent = world.entities.get_mut(&eid).unwrap();
        ent.node.spring = Some(vux_render::screen_sor::SpringBinding {
            preset: vux_render::screen_sor::SpringPreset::Snappy,
            params: spring_params,
            initial: vux_math::SpringState::default(),
        });
        ent.spring_target = 120.0;
    }

    let (mut tree, diags) = UiTree::from_dsl_world_with_diagnostics(&world);
    let spring_diags: Vec<_> = diags
        .iter()
        .filter(|d| d.code == "VUX-BRIDGE-SPRING")
        .collect();
    assert!(
        spring_diags.is_empty(),
        "valid SpringBinding must emit 0 VUX-BRIDGE-SPRING diagnostics, got: {spring_diags:?}"
    );
    let nid = tree.find_by_key("card_spring").expect("card_spring node");
    let spec = tree
        .node_spring_specs
        .get(&nid)
        .copied()
        .expect("persisted RuntimeSpringSpec");
    assert_eq!(spec.property, AnimProperty::TranslateX);
    assert!((spec.target - 120.0).abs() < 1e-9);

    // Negative control: invalid/non-finite SpringBinding MUST emit VUX-BRIDGE-SPRING
    {
        let ent = world.entities.get_mut(&eid).unwrap();
        ent.spring_target = f64::NAN;
    }
    let (_bad_tree, bad_diags) = UiTree::from_dsl_world_with_diagnostics(&world);
    assert!(
        bad_diags.iter().any(|d| d.code == "VUX-BRIDGE-SPRING"),
        "invalid NaN spring target must emit VUX-BRIDGE-SPRING diagnostic"
    );

    // 2. MotionController under MotionProfile::Full converges deterministically within Lyapunov settle time
    // and bumps ONLY affine_version (NEVER geometry_version!)
    let mut ctrl = MotionController::new();
    let attached = ctrl.attach_from_tree(&tree, 1.0 / 60.0);
    assert_eq!(attached, 1);
    assert!(ctrl.has_active_motion());
    let geom_v_before = tree.geometry_version;
    let aff_v_before = tree.affine_version;
    let mut ticks = 0usize;
    while ctrl.has_active_motion() && ticks < 300 {
        let _ = ctrl.step(&mut tree, 1.0 / 60.0);
        ticks += 1;
    }
    assert!(
        !ctrl.has_active_motion(),
        "SpringStepperQ30 driver must settle within 300 ticks"
    );
    assert!(ticks > 5 && ticks < 240, "unexpected settle tick count: {ticks}");
    assert_eq!(
        tree.geometry_version, geom_v_before,
        "MotionController::step must NOT bump geometry_version"
    );
    assert!(
        tree.affine_version > aff_v_before,
        "MotionController::step must bump affine_version"
    );
    let tx = tree.node_transforms.get(&nid).expect("node transform").tx;
    assert!((tx - 120.0).abs() < 0.05, "expected tx~120.0, got {tx}");

    // 3. MotionProfile::Reduce clamps zeta >= 1.0 -> strictly 0 overshoot even for underdamped zeta=0.35
    let mut tree_reduce = tree.clone();
    tree_reduce.node_transforms.clear();
    let mut ctrl_reduce = MotionController::new();
    ctrl_reduce.ua_prefers_reduced = true;
    assert_eq!(ctrl_reduce.effective_profile(), MotionProfile::Reduce);
    let underdamped = SpringParams {
        omega0: 20.0,
        zeta: 0.35,
        eps_pos: 1.0e-3,
        eps_vel: 1.0e-3,
    };
    ctrl_reduce
        .set_spring_target(nid, AnimProperty::TranslateX, underdamped, 0.0, 100.0, 1.0 / 60.0)
        .unwrap();
    let mut max_tx = 0.0f32;
    for _ in 0..240 {
        let _ = ctrl_reduce.step(&mut tree_reduce, 1.0 / 60.0);
        if let Some(xf) = tree_reduce.node_transforms.get(&nid) {
            max_tx = max_tx.max(xf.tx);
        }
    }
    assert!(
        max_tx <= 100.05,
        "MotionProfile::Reduce must eliminate overshoot (max_tx={max_tx})"
    );
    assert!(!ctrl_reduce.has_active_motion());

    // 4. MotionProfile::Still snaps immediately in 1 tick with 0 overshoot (springs + easing transitions)
    let mut tree_still = tree.clone();
    tree_still.node_transforms.clear();
    let mut ctrl_still = MotionController::new();
    ctrl_still.override_profile = Some(MotionProfile::Still);
    assert_eq!(ctrl_still.effective_profile(), MotionProfile::Still);
    ctrl_still
        .set_spring_target(nid, AnimProperty::TranslateY, underdamped, 0.0, 80.0, 1.0 / 60.0)
        .unwrap();
    ctrl_still.start_transition(NodeEasingTransition::new(
        nid,
        AnimProperty::Opacity,
        0.2,
        1.0,
        0.5,
        EasingCurve::SmootherStep,
    ));
    let mutated = ctrl_still.step(&mut tree_still, 1.0 / 60.0);
    assert_eq!(mutated, 2);
    assert!(!ctrl_still.has_active_motion());
    let xf_still = tree_still.node_transforms.get(&nid).unwrap();
    assert!((xf_still.ty - 80.0).abs() < 1e-4);
    assert!((xf_still.opacity - 1.0).abs() < 1e-4);
}

#[test]
fn p2_animated_icons_and_slide_to_confirm_drag_keyboard_accesskit() {
    // 1. Animated vector icons: StrokeTrim, Pulse, Spin, MorphTo + Still profile determinism
    let full = vux_runtime::icon_to_bezpath(VectorIconName::Check, 0.0, 0.0, 24.0);
    let trimmed = trim_bezpath(&full, 0.0, 0.4);
    assert!(!trimmed.elements().is_empty());
    for kind in [
        IconAnimKind::StrokeTrim,
        IconAnimKind::Pulse,
        IconAnimKind::Spin,
        IconAnimKind::MorphTo(VectorIconName::Close),
    ] {
        let p_full = animated_icon_to_bezpath(
            VectorIconName::Plus,
            IconAnimation {
                kind,
                progress: 0.5,
                loop_mode: false,
            },
            4.0,
            4.0,
            24.0,
            MotionProfile::Full,
        );
        let p_still = animated_icon_to_bezpath(
            VectorIconName::Plus,
            IconAnimation {
                kind,
                progress: 0.25,
                loop_mode: false,
            },
            4.0,
            4.0,
            24.0,
            MotionProfile::Still,
        );
        assert!(!p_full.elements().is_empty());
        assert!(!p_still.elements().is_empty());
    }

    // 2. SlideToConfirm drag below threshold (0.50 < 0.85) -> NOT confirmed, snaps back to 0.0
    let mut h = AppTestHarness::new(P2HarnessApp::new_enterprise(), 1024, 680);
    let audit = h.audit_ux();
    assert!(audit.passed, "UX audit failed: {:?}", audit.violations);

    let slider_rect = h.rect_of_key("deploy_slider").expect("deploy_slider rect");
    assert!(slider_rect.w >= 220.0 && slider_rect.h >= 44.0);
    let thumb_d = (slider_rect.h - 8.0).clamp(36.0, slider_rect.h.max(36.0));
    let tx0 = slider_rect.x + 4.0 + thumb_d * 0.5;
    let tx1 = slider_rect.x + slider_rect.w - 4.0 - thumb_d * 0.5;
    let cy = slider_rect.y + slider_rect.h * 0.5;

    assert!(h.drag(tx0, cy, tx0 + (tx1 - tx0) * 0.50, cy));
    assert_eq!(h.app().slide_confirmed_count, 0);
    // Step snap-back spring to completion
    for _ in 0..120 {
        if !h.motion.has_active_motion() {
            break;
        }
        let _ = h.step_motion(1.0 / 60.0);
    }
    let sid = h.tree().find_by_key("deploy_slider").unwrap();
    if let UiNodeKind::SlideToConfirm {
        progress,
        confirmed,
        ..
    } = h.tree().get(sid).unwrap().kind
    {
        assert!(!confirmed);
        assert!(progress.abs() < 0.01, "expected snap-back to 0.0, got {progress}");
    } else {
        panic!("expected SlideToConfirm");
    }

    // 3. Drag to 0.90 >= 0.85 -> latches confirmed == true and emits SlideConfirmed once
    assert!(h.drag(tx0, cy, tx0 + (tx1 - tx0) * 0.90, cy));
    assert_eq!(h.app().slide_confirmed_count, 1);
    let a11y = h.build_a11y();
    let ak_id = vux_runtime::node_id_to_accesskit(sid);
    let (_, ak_node) = a11y
        .nodes
        .iter()
        .find(|(id, _)| *id == ak_id)
        .expect("SlideToConfirm AccessKit node");
    assert_eq!(ak_node.role(), Role::Slider);
    assert_eq!(ak_node.numeric_value(), Some(100.0));
    assert_eq!(ak_node.min_numeric_value(), Some(0.0));
    assert_eq!(ak_node.max_numeric_value(), Some(100.0));
    assert!(
        ak_node
            .description()
            .is_some_and(|d| d.contains("Slide right or press Enter to confirm"))
    );

    // 4. Keyboard fallback (ArrowRight +0.2, Escape reset, Enter confirm) + Wireframe & Tier-0 SVG
    let mut h_kb = AppTestHarness::new(P2HarnessApp::new_enterprise(), 1024, 680);
    let kb_sid = h_kb.tree().find_by_key("deploy_slider").unwrap();
    assert!(h_kb.mounted.tree.set_focus(kb_sid));
    h_kb.press_key(KeyCode::ArrowRight, Modifiers::NONE);
    if let UiNodeKind::SlideToConfirm { progress, .. } = h_kb.tree().get(kb_sid).unwrap().kind {
        assert!((progress - 0.2).abs() < 1e-4);
    }
    h_kb.press_key(KeyCode::Escape, Modifiers::NONE);
    if let UiNodeKind::SlideToConfirm { progress, .. } = h_kb.tree().get(kb_sid).unwrap().kind {
        assert!(progress.abs() < 1e-4);
    }
    h_kb.press_key(KeyCode::Enter, Modifiers::NONE);
    assert_eq!(h_kb.app().slide_confirmed_count, 1);
    let solid = h_kb.render_solid();
    let wf = h_kb.render_wireframe();
    assert!(solid.nodes_drawn > 0 && wf.nodes_drawn > 0);
    let svg = h_kb.export_tier0_svg(false);
    assert!(!svg.contains("<text") && !svg.contains("<image"));
}

#[test]
fn p2_rbac_layout_invariance_zero_px_and_optimistic_virtual_clock_rollback() {
    // 1. Measure LayoutRects under Allowed, ReadOnly, and Denied -> strictly 0.0 px delta!
    let mut engine = TaffyLayoutEngine::new();
    let theme = Theme::obsidian();
    let mut build_for = |policy: PermissionPolicy| -> BTreeMap<String, LayoutRect> {
        let mut app = P2HarnessApp::new_enterprise();
        app.permission = policy;
        let ctx = ViewContext {
            theme: &theme,
            viewport_w: 1024.0,
            viewport_h: 680.0,
            wireframe: false,
            now_ms: 0,
        };
        let tree = app.view(&ctx).build_tree(&theme);
        let layout = engine.compute(&tree, 1024.0, 680.0);
        let mut by_key = BTreeMap::new();
        for (&id, &rect) in &layout.rects {
            if let Some(n) = tree.get(id) {
                by_key.insert(n.key.clone(), rect);
            }
        }
        by_key
    };

    let rects_allowed = build_for(PermissionPolicy::Allowed);
    let rects_readonly = build_for(PermissionPolicy::read_only("Auditor role is read-only"));
    let rects_denied = build_for(PermissionPolicy::denied("Requires release-approver role"));

    assert_eq!(rects_allowed.len(), rects_readonly.len());
    assert_eq!(rects_allowed.len(), rects_denied.len());
    let mut max_delta = 0.0f32;
    for (k, ra) in &rects_allowed {
        let rr = rects_readonly.get(k).expect("key in readonly");
        let rd = rects_denied.get(k).expect("key in denied");
        for other in [rr, rd] {
            max_delta = max_delta
                .max((ra.x - other.x).abs())
                .max((ra.y - other.y).abs())
                .max((ra.w - other.w).abs())
                .max((ra.h - other.h).abs());
        }
    }
    assert_eq!(
        max_delta, 0.0,
        "RBAC PermissionPolicy MUST guarantee 0.0 px layout delta, got {max_delta}"
    );

    // 2. Interactive denial + AccessKit ReadOnly/Denied mapping
    let mut h_ro = AppTestHarness::new(P2HarnessApp::new_enterprise(), 1024, 680);
    h_ro.app_mut().permission = PermissionPolicy::read_only("Read-only auditor");
    h_ro.mounted.refresh_view();
    h_ro.recompute_layout();
    assert!(h_ro.click_key("rbac_button"));
    assert!(
        h_ro.dispatched_events
            .iter()
            .any(|e| matches!(e, UiEvent::PermissionDenied { reason, .. } if reason.contains("Read-only auditor"))),
        "ReadOnly button click must emit PermissionDenied"
    );
    let a11y_ro = h_ro.build_a11y();
    let btn_id = h_ro.tree().find_by_key("rbac_button").unwrap();
    let (_, ak_ro) = a11y_ro
        .nodes
        .iter()
        .find(|(id, _)| *id == vux_runtime::node_id_to_accesskit(btn_id))
        .unwrap();
    assert!(ak_ro.is_read_only());
    assert!(ak_ro.description().is_some_and(|d| d.contains("Read-only auditor")));

    // Denied input blocks typing without mutating value and exposes disabled + description in AccessKit
    h_ro.app_mut().permission = PermissionPolicy::denied("Denied by policy");
    h_ro.mounted.refresh_view();
    h_ro.recompute_layout();
    let inp_id = h_ro.tree().find_by_key("rbac_input").unwrap();
    assert!(h_ro.mounted.tree.set_focus(inp_id));
    h_ro.type_text("MUTATE");
    assert!(
        h_ro.dispatched_events
            .iter()
            .any(|e| matches!(e, UiEvent::PermissionDenied { reason, .. } if reason.contains("Denied by policy")))
    );
    if let UiNodeKind::Input { value, .. } = &h_ro.tree().get(inp_id).unwrap().kind {
        assert_eq!(value, "alpha", "Denied input must NOT mutate text value");
    }
    let a11y_den = h_ro.build_a11y();
    let (_, ak_den) = a11y_den
        .nodes
        .iter()
        .find(|(id, _)| *id == vux_runtime::node_id_to_accesskit(inp_id))
        .unwrap();
    assert!(ak_den.is_disabled());
    assert!(ak_den.description().is_some_and(|d| d.contains("Denied by policy")));

    // Denied editable Table blocks F2 inline edit with PermissionDenied and 0 cell mutation
    let tid = h_ro.tree().find_by_key("erp_table").unwrap();
    assert!(h_ro.mounted.tree.set_focus(tid));
    let before_cell = h_ro.app().table_rows[0][0].clone();
    let denied_before = h_ro.dispatched_events.len();
    h_ro.press_key(KeyCode::F(2), Modifiers::NONE);
    assert!(
        h_ro.dispatched_events[denied_before..]
            .iter()
            .any(|e| matches!(e, UiEvent::PermissionDenied { node_id, .. } if *node_id == tid)),
        "Denied editable Table F2 edit must emit PermissionDenied"
    );
    assert_eq!(h_ro.app().table_rows[0][0], before_cell);

    // 3. Optimistic<String> bounded 5000 ms VirtualClock rollback
    let clock = vux_runtime::VirtualClock::new(1_000);
    let mut opt = Optimistic::new(String::from("committed"), 5_000);
    let tx = opt.apply(String::from("pending"), clock.now_ms());
    assert_eq!(opt.display_value(), "pending");
    assert!(opt.is_pending());
    clock.advance(Duration::from_millis(4_999));
    assert!(opt.tick(clock.now_ms()).is_none());
    clock.advance(Duration::from_millis(1));
    let rb = opt.tick(clock.now_ms()).expect("must roll back at t=6000 ms");
    assert_eq!(rb.tx_id, tx);
    assert_eq!(rb.reverted_to, "committed");
    assert_eq!(opt.display_value(), "committed");
    assert!(!opt.is_pending());
}

#[test]
fn p2_enterprise_table_filter_multiselect_resize_inline_edit_keys_and_reconcile() {
    let mut h = AppTestHarness::new(P2HarnessApp::new_enterprise(), 1024, 680);
    let tid = h.tree().find_by_key("erp_table").unwrap();

    // 1. Filter to rows matching "row-4" -> orig indices [4, 40, 41, ..., 49]
    assert!(h.mounted.tree.set_table_filter(tid, "row-4"));
    h.recompute_layout();
    let visible = match &h.tree().get(tid).unwrap().kind {
        UiNodeKind::Table {
            rows, filter_query, ..
        } => table_visible_row_indices(rows, filter_query),
        _ => panic!("expected table"),
    };
    assert_eq!(visible, vec![4, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49]);

    // 2. Column divider drag resize (StructuredHit::TableColumnResize)
    let tr = h.rect_of_key("erp_table").unwrap();
    let col0_w = match &h.tree().get(tid).unwrap().kind {
        UiNodeKind::Table {
            columns,
            col_width_overrides,
            ..
        } => effective_table_col_widths(columns, col_width_overrides, tr.w)[0],
        _ => unreachable!(),
    };
    let div_x = tr.x + col0_w;
    let hdr_y = tr.y + 16.0;
    assert_eq!(
        h.last_layout
            .hit_test_structured_widget(h.tree(), tid, div_x, hdr_y),
        Some(StructuredHit::TableColumnResize { col: 0 })
    );
    assert!(h.drag(div_x, hdr_y, div_x + 45.0, hdr_y));
    assert!(h.dispatched_events.iter().any(|e| matches!(
        e,
        UiEvent::TableColumnResized { col: 0, width, .. } if (*width - (col0_w + 45.0)).abs() < 1.0
    )));

    // 3. Multi-row selection: click visual row 0 (orig 4), Shift+click visual row 2 (orig 41) -> {4, 40, 41}
    let row0_y = tr.y + 32.0 + 15.0;
    let row2_y = tr.y + 32.0 + 2.0 * 30.0 + 15.0;
    assert!(h.click_at(tr.x + 20.0, row0_y));
    assert!(h.click_at_with_mods(
        tr.x + 20.0,
        row2_y,
        Modifiers {
            shift: true,
            ..Modifiers::NONE
        }
    ));
    assert!(h.dispatched_events.iter().any(|e| matches!(
        e,
        UiEvent::TableSelectionChanged { rows, .. } if rows == &[4, 40, 41]
    )));

    // 4. Keyboard grid navigation + inline edit on filtered row -> commits to EXACT original row index 40!
    // Focus is on (41, 0); ArrowUp moves to (40, 0), ArrowRight moves to (40, 1)
    h.press_key(KeyCode::ArrowUp, Modifiers::NONE);
    h.press_key(KeyCode::ArrowRight, Modifiers::NONE);
    h.press_key(KeyCode::F(2), Modifiers::NONE);
    h.press_key(KeyCode::Char('a'), Modifiers::CTRL);
    h.type_text("PaymentCore-40");
    h.press_key(KeyCode::Enter, Modifiers::NONE);
    assert!(h.dispatched_events.iter().any(|e| matches!(
        e,
        UiEvent::TableCellEdited {
            row: 40,
            col: 1,
            old_value,
            new_value,
            ..
        } if old_value == "Service-040" && new_value == "PaymentCore-40"
    )));
    assert_eq!(h.app().table_rows[40][1], "PaymentCore-40");

    // 5. Keyed reconciliation preserves selected_rows, focused_cell, col_width_overrides, filter_query
    let old_tree = h.tree().clone();
    let theme = Theme::obsidian();
    let ctx = ViewContext {
        theme: &theme,
        viewport_w: 1024.0,
        viewport_h: 680.0,
        wireframe: false,
        now_ms: 0,
    };
    let mut rebuilt = h.app().view(&ctx).build_tree(&theme);
    reconcile_trees(&old_tree, &mut rebuilt);
    let new_tid = rebuilt.find_by_key("erp_table").unwrap();
    if let UiNodeKind::Table {
        selected_rows,
        focused_cell,
        col_width_overrides,
        filter_query,
        ..
    } = &rebuilt.get(new_tid).unwrap().kind
    {
        assert_eq!(*selected_rows, BTreeSet::from([4usize, 40, 41]));
        assert_eq!(*focused_cell, Some((40, 1)));
        assert!(col_width_overrides.contains_key(&0));
        assert_eq!(filter_query, "row-4");
    } else {
        panic!("expected Table after reconcile");
    }

    // Solid + Wireframe render cleanly with active focus/selection/column widths
    let solid = h.render_solid();
    let wf = h.render_wireframe();
    assert!(solid.nodes_drawn > 0 && wf.nodes_drawn > 0);
}
