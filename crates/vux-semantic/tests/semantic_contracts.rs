use std::cell::RefCell;
use std::rc::Rc;

use vux_bsp::RenderBsp3D;
use vux_math::splat::{GaussianSplat3D, SplatRenderMode};
use vux_math::{
    Aabb3, Camera3D, EasingCurve, Line3, MaterialStyle, MotionProfile, OklchColor, PaintStyle,
    PrimitiveGeom, RenderPrimitive, Transform3D, Vec3,
};
use vux_runtime::prelude::*;
use vux_semantic::{
    Analytical3DScene, BreakpointSpec, BreakpointTier, CameraKeyframe, CameraPose3D,
    CameraTrajectory, CameraTrajectoryKind, ChoreographyClock, ColorRamp, CommandItem,
    CommandRegistry, DataSeriesSpec, EdgeKind, FieldSpec, FieldValue, FocusTrapStack, FormModel,
    GridItemSpec, GridSpec, IntervalHierarchySpan, Loadable, LodCulledDataset, NavigationEdge,
    NavigatorState, PatternSpec, PerceptualFocusRig, ResponsiveValue, ScaleMapping, SemanticCoord,
    SemanticFieldKind, SpatialGraph, SpatialNode, SpatialNodeId, StreamingRingBuffer,
    TransitionGuard, TransitionTimeline, UndoStack, ValidationRule, WizardFsm, WizardStepSpec,
    WizardStepStatus, WizardTransition, interpolate_up_shortest_arc, lower_form_to_element,
    lower_grid_to_element, lower_to_splat_viewport, project_scene_to_vector_canvas,
    solve_responsive_grid, verify_semantic_dataviz, verify_semantic_form, verify_semantic_grid,
    verify_semantic_motion, verify_semantic_navigation,
};

struct GridHarnessApp {
    spec: GridSpec,
    items: Vec<GridItemSpec>,
}

impl VuxApp for GridHarnessApp {
    type Message = ();

    fn view(&self, ctx: &ViewContext<'_>) -> Element {
        let children: Vec<Element> = self
            .items
            .iter()
            .map(|it| card().key(&it.key).min_size(40.0, 44.0).child(text(&it.key)))
            .collect();
        lower_grid_to_element(&self.spec, &self.items, children, ctx.viewport_w as f64)
            .expect("valid responsive grid")
    }

    fn update(&mut self, _msg: Self::Message, _cmds: &mut CommandQueue<Self::Message>) {}
}

#[test]
fn layout_responsive_grid_breakpoints_offsets_order_and_taffy_fingerprint() {
    let spec = GridSpec::default();
    let items = vec![
        GridItemSpec {
            key: String::from("a"),
            span: ResponsiveValue::new(8).at(BreakpointTier::Tier2, 4),
            offset: ResponsiveValue::new(0).at(BreakpointTier::Tier2, 1),
            order: ResponsiveValue::new(0).at(BreakpointTier::Tier2, 2),
            min_height: 48.0,
        },
        GridItemSpec {
            key: String::from("b"),
            span: ResponsiveValue::new(8).at(BreakpointTier::Tier2, 3),
            offset: ResponsiveValue::new(0),
            order: ResponsiveValue::new(1).at(BreakpointTier::Tier2, 1),
            min_height: 48.0,
        },
    ];

    // Mobile Tier0 (<576): 2 rows, full 8 cols each, original order (a then b)
    let mob = solve_responsive_grid(&spec, &items, 390.0).expect("mobile solve");
    assert_eq!(mob[0].key, "a");
    assert_eq!(mob[0].row_index, 0);
    assert_eq!(mob[0].col_start, 1);
    assert_eq!(mob[0].col_span, 8);
    assert_eq!(mob[1].key, "b");
    assert_eq!(mob[1].row_index, 1);

    // Tablet/Desktop Tier2 (>=768): b has order=1 so b comes first (col 1..3),
    // then a has order=2, offset=1, span=4 -> col_start=5, col_span=4, same row!
    let desk = solve_responsive_grid(&spec, &items, 900.0).expect("desktop solve");
    assert_eq!(desk[0].key, "b");
    assert_eq!(desk[0].row_index, 0);
    assert_eq!(desk[0].col_start, 1);
    assert_eq!(desk[0].col_span, 3);
    assert_eq!(desk[1].key, "a");
    assert_eq!(desk[1].row_index, 0);
    assert_eq!(desk[1].col_start, 5);
    assert_eq!(desk[1].col_span, 4);

    // Verify retained Taffy fingerprint invalidation & AppTestHarness::set_viewport
    let mut harness = AppTestHarness::new(GridHarnessApp { spec, items }, 1024, 700);
    let ra_desk = harness.rect_of_key("a").expect("a rect desk");
    let rb_desk = harness.rect_of_key("b").expect("b rect desk");
    assert!(rb_desk.x < ra_desk.x, "order=1 'b' must sit left of order=2 'a'");
    assert!((ra_desk.y - rb_desk.y).abs() < 1.0, "a and b share row 0");

    harness.set_viewport(390, 844);
    let ra_mob = harness.rect_of_key("a").expect("a rect mob");
    let rb_mob = harness.rect_of_key("b").expect("b rect mob");
    assert!(ra_mob.y < rb_mob.y, "on mobile order=0 'a' must sit above order=1 'b'");
    assert!((ra_mob.w - rb_mob.w).abs() < 1.0);
    assert!(verify_semantic_grid(&GridSpec::default(), &harness.app().items, 900.0).passed);
}

#[test]
fn forms_validation_wizard_fsm_and_password_masking() {
    let specs = vec![
        FieldSpec::new(
            "email",
            "Email Address",
            SemanticFieldKind::Text,
            FieldValue::Text(String::new()),
        )
        .placeholder("user@example.com")
        .rule(ValidationRule::Required)
        .rule(ValidationRule::Pattern(PatternSpec::EmailShape))
        .step("account"),
        FieldSpec::new(
            "secret",
            "Passphrase",
            SemanticFieldKind::MaskedSecret,
            FieldValue::Text(String::from("TopSecret9")),
        )
        .rule(ValidationRule::Required)
        .rule(ValidationRule::MinLen(8))
        .rule(ValidationRule::Pattern(PatternSpec::MinComplexity {
            min_upper: 1,
            min_lower: 1,
            min_digit: 1,
        }))
        .step("account"),
        FieldSpec::new(
            "count",
            "Batch Size",
            SemanticFieldKind::Numeric {
                min: 2.0,
                max: 20.0,
                step: 2.0,
            },
            FieldValue::Number(4.0),
        )
        .rule(ValidationRule::Range {
            min: 2.0,
            max: 20.0,
        })
        .rule(ValidationRule::Step {
            base: 0.0,
            step: 2.0,
        })
        .step("config"),
        FieldSpec::new(
            "mode",
            "Mode",
            SemanticFieldKind::DropdownChoice {
                options: vec![String::from("Fast"), String::from("Exact")],
            },
            FieldValue::OptionIndex(Some(0)),
        )
        .step("config"),
    ];

    let mut form = FormModel::new(specs).expect("valid form");
    assert!(!form.validate_all());
    assert!(form.get("email").unwrap().validity.value_missing);

    form.set_value("email", FieldValue::Text(String::from("bad-email"))).unwrap();
    assert!(form.get("email").unwrap().validity.type_mismatch);

    form.set_value("email", FieldValue::Text(String::from("ada@lovelace.dev"))).unwrap();
    assert!(form.is_valid());

    // Step mismatch test
    form.set_value("count", FieldValue::Number(3.0)).unwrap();
    assert!(form.get("count").unwrap().validity.step_mismatch);
    form.set_value("count", FieldValue::Number(6.0)).unwrap();
    assert!(form.is_valid());

    // Wizard FSM branching, checkpoint, jump-back & NeedsReview
    let steps = vec![
        WizardStepSpec {
            id: String::from("account"),
            title: String::from("Account"),
            field_ids: vec![String::from("email"), String::from("secret")],
            dependent_steps: vec![String::from("config")],
        },
        WizardStepSpec {
            id: String::from("config"),
            title: String::from("Configuration"),
            field_ids: vec![String::from("count"), String::from("mode")],
            dependent_steps: vec![String::from("confirm")],
        },
        WizardStepSpec {
            id: String::from("confirm"),
            title: String::from("Confirm"),
            field_ids: vec![],
            dependent_steps: vec![],
        },
    ];
    let transitions = vec![
        WizardTransition {
            from: String::from("account"),
            to: String::from("config"),
            guard: TransitionGuard::CurrentStepValid,
        },
        WizardTransition {
            from: String::from("config"),
            to: String::from("confirm"),
            guard: TransitionGuard::CurrentStepValid,
        },
    ];

    let mut wizard = WizardFsm::new(steps, transitions, "account").expect("wizard");
    assert_eq!(wizard.advance(&mut form).unwrap(), "config");
    let cp = wizard.checkpoint(&form);
    assert_eq!(wizard.advance(&mut form).unwrap(), "confirm");

    // Jump back & edit upstream -> downstream becomes NeedsReview without data loss
    wizard.jump_to("account").unwrap();
    wizard.on_step_edited("account");
    assert_eq!(wizard.status("config"), Some(WizardStepStatus::NeedsReview));
    assert_eq!(
        form.get("count").unwrap().value,
        FieldValue::Number(6.0),
        "jump-back & invalidation must preserve entered data"
    );

    wizard.restore(&mut form, &cp).unwrap();
    assert_eq!(wizard.current_step(), "config");

    // Gate verifies U+2022 AccessKit masking & WCAG contrast
    let report = verify_semantic_form(
        &form,
        Some((
            OklchColor::new(0.95, 0.01, 0.0, 1.0),
            OklchColor::new(0.16, 0.02, 4.4, 1.0),
        )),
    );
    assert!(report.passed, "form gate violations: {:?}", report.violations);

    // Lower form directly into Element & verify U+2022 AccessKit masking in UiTree
    let form_tree = lower_form_to_element(&form, Some("account"), "next", "Continue")
        .build_tree(&Theme::obsidian());
    let mut engine = vux_runtime::TaffyLayoutEngine::new();
    let computed = engine.compute(&form_tree, 800.0, 600.0);
    let ak = vux_runtime::build_accesskit_tree_update(&form_tree, &computed);
    let secret_nid = form_tree.find_by_key("field_secret").expect("secret field");
    let (_, secret_ak) = ak.nodes.iter().find(|(id, _)| id.0 == secret_nid).unwrap();
    let exposed = secret_ak.value().unwrap_or("");
    assert!(!exposed.contains("TopSecret9"));
    assert!(exposed.chars().all(|c| c == '\u{2022}') && exposed.chars().count() == 10);
}

#[test]
fn dataviz_scales_ring_buffer_lttb_bsp_wireframe_and_splat_lowering() {
    let lin = ScaleMapping::new_linear(0.0, 100.0, 10.0, 210.0).unwrap();
    assert!((lin.map(50.0).unwrap() - 110.0).abs() < 1e-12);
    let log = ScaleMapping::new_log10(1.0, 1000.0, 0.0, 300.0).unwrap();
    assert!((log.map(100.0).unwrap() - 200.0).abs() < 1e-9);

    let ramp = ColorRamp::default();
    let c0 = ramp.sample_srgb8(0.0).unwrap();
    let c1 = ramp.sample_srgb8(1.0).unwrap();
    assert_ne!(c0, c1);

    let mut ring = StreamingRingBuffer::new(3).unwrap();
    ring.push(10);
    ring.push(20);
    ring.push(30);
    ring.push(40);
    assert_eq!(ring.len(), 3);
    assert_eq!(ring.total_pushed(), 4);
    assert_eq!(ring.iter().copied().collect::<Vec<_>>(), vec![20, 30, 40]);

    let raw: Vec<[f64; 2]> = (0..200).map(|i| [i as f64, (i as f64 * 0.1).sin()]).collect();
    let decimated = LodCulledDataset::decimate_lttb(&raw, 24).unwrap();
    assert_eq!(decimated.len(), 24);
    assert_eq!(decimated[0], raw[0]);
    assert_eq!(decimated[23], raw[199]);

    let prims = vec![
        RenderPrimitive {
            id: 1,
            dom_node_id: 1,
            geom: PrimitiveGeom::Line(Line3::new(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0))),
            transform: Transform3D::IDENTITY,
            aabb: Aabb3::new(Vec3::new(-1.0, -0.1, -0.1), Vec3::new(1.0, 0.1, 0.1)).unwrap(),
            material: MaterialStyle {
                fill: PaintStyle::Solid(OklchColor::new(0.7, 0.15, 2.0, 1.0)),
                stroke: PaintStyle::Solid(OklchColor::new(0.8, 0.15, 2.0, 1.0)),
                stroke_width: 1.5,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: true,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        },
        RenderPrimitive {
            id: 2,
            dom_node_id: 2,
            geom: PrimitiveGeom::Sphere {
                center: Vec3::new(0.0, 0.5, 0.0),
                radius: 0.4,
            },
            transform: Transform3D::IDENTITY,
            aabb: Aabb3::new(Vec3::new(-0.4, 0.1, -0.4), Vec3::new(0.4, 0.9, 0.4)).unwrap(),
            material: MaterialStyle {
                fill: PaintStyle::Solid(OklchColor::new(0.75, 0.14, 1.2, 1.0)),
                stroke: PaintStyle::Solid(OklchColor::new(0.85, 0.14, 1.2, 1.0)),
                stroke_width: 1.5,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: true,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        },
    ];
    let bsp = RenderBsp3D::build_static(&prims, 2.5).unwrap();
    let scene = Analytical3DScene {
        camera: Camera3D {
            eye: Vec3::new(0.0, 1.5, 5.0),
            target: Vec3::ZERO,
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
            z_near: 0.1,
            z_far: 100.0,
            zoom: 1.0,
            orthographic: false,
        },
        primitives: prims,
        series: vec![DataSeriesSpec::IntervalHierarchySpan(vec![
            IntervalHierarchySpan {
                id: String::from("root"),
                label: String::from("root"),
                depth: 0,
                start: 0.0,
                duration: 10.0,
                value: 10.0,
                status_norm: 0.8,
            },
        ])],
        bsp: Some(bsp),
        splats: vec![GaussianSplat3D {
            center: Vec3::new(0.0, 0.0, 0.0),
            scale: Vec3::new(0.2, 0.2, 0.2),
            rot_quat: [0.0, 0.0, 0.0, 1.0],
            opacity: 0.9,
            color: OklchColor::new(0.72, 0.15, 2.4, 1.0),
            sh_offset: 0,
            sh_degree: 0,
            cluster_id: 1,
        }],
        cluster_landmarks: vec![],
        background: OklchColor::new(0.14, 0.02, 4.4, 1.0),
    };

    let solid_cmds = project_scene_to_vector_canvas(&scene, 640.0, 480.0, false).unwrap();
    let wire_cmds = project_scene_to_vector_canvas(&scene, 640.0, 480.0, true).unwrap();
    assert!(!solid_cmds.is_empty());
    assert_ne!(solid_cmds, wire_cmds);

    let sv_el = lower_to_splat_viewport(&scene, SplatRenderMode::DataFieldAdditive, false, "3D Cluster").unwrap();
    assert!(matches!(sv_el.kind, UiNodeKind::SplatViewport { .. }));
    assert!(verify_semantic_dataviz(&scene, 640.0, 480.0).passed);
}

#[test]
fn navigation_and_cinematics_kp4_contracts() {
    let mut graph = SpatialGraph::new(3, "n_0_0_0");
    for z in 0..2 {
        for y in 0..3 {
            for x in 0..3 {
                let id = format!("n_{x}_{y}_{z}");
                graph.nodes.push(SpatialNode {
                    id: SpatialNodeId::from(id.clone()),
                    title: id,
                    coord: SemanticCoord::new(
                        [x, y, z],
                        Vec3::new(x as f64 * 4.0, y as f64 * 3.0, z as f64 * 5.0),
                        vec![x as f64, y as f64, z as f64],
                    )
                    .unwrap(),
                    motion_override: None,
                });
            }
        }
    }
    graph.edges.push(NavigationEdge {
        from: SpatialNodeId::from("n_0_0_0"),
        to: SpatialNodeId::from("n_1_1_1"),
        kind: EdgeKind::Branch,
        label: String::from("Jump Diagonal"),
    });
    let rep = graph.verify().expect("3x3x2 spatial graph passes REACH-1 & REACH-2");
    assert_eq!(rep.total_nodes, 18);
    assert_eq!(rep.reachable_from_start, 18);
    assert!(rep.reach1_pass && rep.reach2_pass);
    assert!(verify_semantic_navigation(&graph).passed);

    let mut nav = NavigatorState::new("n_0_0_0", 1.0).unwrap();
    nav.navigate_to(&graph, &SpatialNodeId::from("n_1_1_1"), EdgeKind::DrillDown).unwrap();
    assert_eq!(nav.breadcrumbs.len(), 2);
    assert!(nav.can_go_back());
    nav.go_back();
    assert_eq!(nav.current, SpatialNodeId::from("n_0_0_0"));
    nav.go_forward();
    assert_eq!(nav.current, SpatialNodeId::from("n_1_1_1"));

    let mut reg = CommandRegistry::new();
    reg.register(CommandItem {
        id: String::from("view.wireframe"),
        label: String::from("Toggle Wireframe X-Ray"),
        category: String::from("Render"),
        shortcut: Some(String::from("Ctrl+W")),
    });
    let hits = reg.search("wire", 5);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].0.id, "view.wireframe");

    let mut undo = UndoStack::new(64);
    assert!(undo.capacity() >= 128);
    undo.push("edit_1");
    undo.push("edit_2");
    assert_eq!(undo.undo(), Some(&"edit_2"));
    assert_eq!(undo.redo(), Some(&"edit_2"));

    let mut traps = FocusTrapStack::new();
    traps.push_trap("modal_1", 42);
    assert_eq!(traps.pop_trap().unwrap().return_focus_id, 42);
    assert!(matches!(Loadable::<i32>::Empty, Loadable::Empty));

    // Cinematics + K-P-4
    let up_mid = interpolate_up_shortest_arc(Vec3::Y, -Vec3::Y, 0.5).unwrap();
    assert!((up_mid.length() - 1.0).abs() < 1e-6);

    let k0 = CameraKeyframe::new(0.0, CameraPose3D::default()).unwrap();
    let k1 = CameraKeyframe::new(
        1.0,
        CameraPose3D {
            eye: Vec3::new(5.0, 3.0, 4.0),
            target: Vec3::new(1.0, 0.5, 0.0),
            up: Vec3::Y,
            fov_y_rad: 0.9,
        },
    )
    .unwrap();
    let traj = CameraTrajectory::new(CameraTrajectoryKind::CatmullRom, vec![k0, k1]).unwrap();
    let mid_pose = traj.sample(0.5).unwrap();
    assert!(mid_pose.eye.x > 0.0 && mid_pose.eye.x < 5.0);

    let rig = PerceptualFocusRig::default();
    let mut clock = ChoreographyClock::new(MotionProfile::Full, false);
    clock.start_transition(TransitionTimeline::new(1.0, EasingCurve::CubicInOut, Some(traj.clone())).unwrap());
    let p_half = clock.step(0.5).unwrap();
    assert!((p_half - 0.5).abs() < 1e-6);
    assert_eq!(clock.parallax_scale(), 1.0);

    // K-P-4 UA reduced-motion caps Full -> Reduce
    let clock_red = ChoreographyClock::new(MotionProfile::Full, true);
    assert_eq!(clock_red.effective_profile(), MotionProfile::Reduce);
    assert!((clock_red.parallax_scale() - 0.3).abs() < 1e-12);

    // K-P-4 Still forces parallax = 0.0 & instant snap
    let mut clock_still = ChoreographyClock::new(MotionProfile::Still, false);
    clock_still.start_transition(TransitionTimeline::new(2.0, EasingCurve::Linear, Some(traj.clone())).unwrap());
    assert_eq!(clock_still.step(0.01).unwrap(), 1.0);
    assert_eq!(clock_still.parallax_scale(), 0.0);
    let sample_still = rig.sample_parallax(20.0, 100.0, 50.0, MotionProfile::Still).unwrap();
    assert_eq!(sample_still.dx, 0.0);
    assert_eq!(sample_still.dy, 0.0);
    assert!(verify_semantic_motion(&rig, Some(&traj), 0.0, false).passed);
}

struct CanvasEventsApp {
    log: Rc<RefCell<Vec<String>>>,
}

impl VuxApp for CanvasEventsApp {
    type Message = ();

    fn view(&self, _ctx: &ViewContext<'_>) -> Element {
        scroll_view().width_px(500.0).height_px(400.0).child(
            vector_canvas(vec![VectorDrawCmd::Line {
                x0: 0.0,
                y0: 0.0,
                x1: 200.0,
                y1: 200.0,
                color: [100, 200, 255, 255],
                width: 2.0,
            }])
            .key("viz_canvas")
            .width_px(300.0)
            .height_px(240.0),
        )
    }

    fn update(&mut self, _msg: Self::Message, _cmds: &mut CommandQueue<Self::Message>) {}

    fn on_ui_event(&mut self, event: UiEvent, _cmds: &mut CommandQueue<Self::Message>) {
        match event {
            UiEvent::CanvasPointerDown { rel_x, rel_y, .. } => {
                self.log.borrow_mut().push(format!("down:{rel_x:.2},{rel_y:.2}"));
            }
            UiEvent::CanvasPointerDrag { rel_x, rel_y, .. } => {
                self.log.borrow_mut().push(format!("drag:{rel_x:.2},{rel_y:.2}"));
            }
            UiEvent::CanvasWheel { delta_y, .. } => {
                self.log.borrow_mut().push(format!("wheel:{delta_y:.1}"));
            }
            UiEvent::Scroll { .. } | UiEvent::Scroll2D { .. } => {
                self.log.borrow_mut().push(String::from("scroll_fallback"));
            }
            _ => {}
        }
    }
}

#[test]
fn runtime_vector_canvas_pointer_wheel_and_a11y_focus() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut harness = AppTestHarness::new(
        CanvasEventsApp {
            log: Rc::clone(&log),
        },
        640,
        480,
    );
    let r = harness.rect_of_key("viz_canvas").expect("canvas rect");
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.5;

    assert!(harness.click_at(cx, cy));
    assert!(harness.drag(cx, cy, cx + 30.0, cy - 20.0));
    assert!(harness.scroll_at(cx, cy, 0.0, -36.0));

    let events = log.borrow().clone();
    assert!(events.iter().any(|e| e.starts_with("down:")));
    assert!(events.iter().any(|e| e.starts_with("drag:")));
    assert!(
        events.iter().any(|e| e == "wheel:-36.0"),
        "CanvasWheel must intercept before ScrollView: {events:?}"
    );
    assert!(
        !events.iter().any(|e| e == "scroll_fallback"),
        "ScrollView must NOT steal wheel over VectorCanvas"
    );

    let a11y = harness.build_a11y();
    let nid = harness.tree().find_by_key("viz_canvas").unwrap();
    let (_, node) = a11y.nodes.iter().find(|(id, _)| id.0 == nid).unwrap();
    let dbg = format!("{node:?}");
    assert!(dbg.contains("Canvas"), "expected Role::Canvas in {dbg}");
    assert!(dbg.contains("Focus"), "expected Action::Focus in {dbg}");

    let bp = BreakpointSpec::default();
    assert_eq!(bp.resolve(575.0).unwrap(), BreakpointTier::Tier0);
    assert_eq!(bp.resolve(576.0).unwrap(), BreakpointTier::Tier1);
    assert_eq!(bp.resolve(768.0).unwrap(), BreakpointTier::Tier2);
    assert_eq!(bp.resolve(992.0).unwrap(), BreakpointTier::Tier3);
    assert_eq!(bp.resolve(1200.0).unwrap(), BreakpointTier::Tier4);
}
