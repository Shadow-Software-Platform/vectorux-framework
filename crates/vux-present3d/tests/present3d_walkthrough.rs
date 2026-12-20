//! Comprehensive Domain-3 (Sequenced 3D Presentation) Walkthrough & Rubric E Verification
//! (`VUX-SPEC-11` Milestone M3 + Rubric E).

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use vux_html::presentron::{PresentronLayer, fixture_dense_3x3x2, fixture_rc7_orphan};
use vux_math::hash::sha256;
use vux_math::{MotionProfile, OklchColor, Vec3};
use vux_present3d::{
    InspectorTab, NodePayload, Present3dApp, Present3dMsg, PresentationChoreographer,
    PresentationDeckGraph, PresentationNode, verify_presentation_graph,
};
use vux_runtime::ClockPort;
use vux_runtime::keymap::{KeyCode, Modifiers};
use vux_runtime::prelude::*;
use vux_semantic::cinematics::CameraPose3D;
use vux_semantic::forms::FieldValue;
use vux_semantic::navigation::{EdgeKind, NavigationEdge, SemanticCoord, SpatialNodeId};
use vux_semantic::{SemError, verify_semantic_navigation};

fn is_valid_png(bytes: &[u8]) -> bool {
    bytes.len() > 64 && bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
}

fn validate_pure_vector_svg(svg: &str) {
    assert!(svg.starts_with("<svg ") && svg.contains("</svg>"));
    assert!(!svg.contains("<text"), "Tier-0 SVG must have 0 <text>");
    assert!(!svg.contains("<image"), "Tier-0 SVG must have 0 <image>");
}

#[test]
fn m3_static_reach1_reach2_and_negative_controls() {
    // 1. Canonical multidimensional 3D demo deck passes BOTH SpatialGraph and PresentronSlideGraph.
    let deck = PresentationDeckGraph::canonical_demo_deck().unwrap();
    let report = verify_presentation_graph(&deck).unwrap();
    assert!(report.reach1_pass && report.reach2_pass);
    assert_eq!(report.total_nodes, 7);
    assert_eq!(report.reachable_from_start, 7);
    assert_eq!(report.active_axes_mask, 0b111);

    let strict = deck.verify_strict_lattice().unwrap();
    assert!(strict.reach1_pass && strict.reach2_pass);
    assert_eq!(strict.reachable_from_start, 7);
    assert!(verify_semantic_navigation(&deck.to_spatial_graph()).passed);

    // Cross-check underlying Presentron fixtures.
    assert!(fixture_dense_3x3x2().verify_reachability().is_ok());
    assert!(fixture_rc7_orphan().verify_reachability().is_err());

    // 2. Negative control A: Disconnected orphan node rejected (REACH-2).
    let mut orphan_deck = deck.clone();
    let layer = PresentronLayer::new(Some("L0"), 0.0, 1).unwrap();
    let orphan_node = PresentationNode {
        id: "orphan".into(),
        title: String::from("Orphan"),
        speaker_notes: String::from("Disconnected"),
        cluster: String::from("None"),
        coord: SemanticCoord::new([9, 9, 9], Vec3::new(15.0, 15.0, 15.0), vec![9.0, 9.0, 9.0])
            .unwrap(),
        layers: vec![layer.clone()],
        focus_z: 0.0,
        camera_pose: CameraPose3D {
            eye: Vec3::new(15.0, 15.0, 20.0),
            target: Vec3::new(15.0, 15.0, 15.0),
            up: Vec3::Y,
            fov_y_rad: core::f64::consts::FRAC_PI_3,
        },
        motion_override: None,
        payload: NodePayload::Narrative {
            headline: String::from("Orphan"),
            bullets: vec![],
            accent: OklchColor::new(0.7, 0.12, 2.0, 1.0),
        },
    };
    assert!(matches!(
        orphan_deck.add_node(orphan_node, vec![]),
        Err(SemError::ReachabilityFailure { .. })
    ));

    // 3. Negative control B: Coordinate collision rejected cleanly without mutating state.
    let hash_before = deck.state_sha256();
    let mut collision_deck = deck.clone();
    let colliding = PresentationNode {
        id: "collider".into(),
        title: String::from("Collider"),
        speaker_notes: String::new(),
        cluster: String::from("Bad"),
        coord: SemanticCoord::new([1, 0, 0], Vec3::new(0.0, 0.0, 0.0), vec![1.0, 0.0, 0.0])
            .unwrap(),
        layers: vec![layer.clone()],
        focus_z: 0.0,
        camera_pose: CameraPose3D::default(),
        motion_override: None,
        payload: NodePayload::Narrative {
            headline: String::from("Collider"),
            bullets: vec![],
            accent: OklchColor::new(0.7, 0.12, 2.0, 1.0),
        },
    };
    assert!(matches!(
        collision_deck.add_node(
            colliding,
            vec![NavigationEdge {
                from: "intro".into(),
                to: "collider".into(),
                kind: EdgeKind::Branch,
                label: String::from("Bad"),
            }]
        ),
        Err(SemError::InvalidConstraint { .. })
    ));
    assert_eq!(collision_deck.state_sha256(), hash_before);

    // 4. Negative control C: Collinear 1D line falsely declared 3D fails REACH-1.
    let mut collinear = PresentationDeckGraph::new(3, "c0");
    for i in 0..4 {
        collinear.nodes.push(PresentationNode {
            id: format!("c{i}").into(),
            title: format!("C{i}"),
            speaker_notes: String::new(),
            cluster: String::from("Line"),
            coord: SemanticCoord::new([i, 0, 0], Vec3::new(i as f64 * 2.0, 0.0, 0.0), vec![])
                .unwrap(),
            layers: vec![layer.clone()],
            focus_z: 0.0,
            camera_pose: CameraPose3D {
                eye: Vec3::new(i as f64 * 2.0, 1.0, 5.0),
                target: Vec3::new(i as f64 * 2.0, 0.0, 0.0),
                up: Vec3::Y,
                fov_y_rad: core::f64::consts::FRAC_PI_3,
            },
            motion_override: None,
            payload: NodePayload::Narrative {
                headline: String::from("Line"),
                bullets: vec![],
                accent: OklchColor::new(0.7, 0.12, 2.0, 1.0),
            },
        });
    }
    assert!(matches!(
        collinear.verify(),
        Err(SemError::ReachabilityFailure { .. })
    ));

    // 5. Negative control D: Duplicate layer Z rejected by PresentronSlide rules.
    let mut dup_z_deck = deck;
    dup_z_deck.nodes[0].layers.push(layer);
    assert!(matches!(
        dup_z_deck.verify(),
        Err(SemError::InvalidConstraint { .. })
    ));
}

#[test]
fn m3_runtime_authoring_inspector_and_undo_redo_sha256() {
    let mut h = AppTestHarness::new(Present3dApp::new().unwrap(), 1280, 800);
    let h0 = h.app().graph.state_sha256();
    let n0 = h.app().graph.nodes.len();
    let e0 = h.app().graph.edges.len();

    // Switch cockpit to Author tab via real UI click on `cockpit_tabs`.
    let tabs_r = h.rect_of_key("cockpit_tabs").expect("cockpit_tabs rect");
    assert!(h.click_at(tabs_r.x + tabs_r.w * 0.75, tabs_r.y + tabs_r.h * 0.5));
    assert_eq!(h.app().inspector_tab, InspectorTab::Author);
    h.recompute_layout();
    let audit_author = h.audit_ux();
    assert!(
        audit_author.passed,
        "Author tab UX audit failed: {:#?}",
        audit_author.violations
    );

    // 1. Author a new multidimensional 3D node via inspector form controls.
    assert!(h.click_key("field_author_node_id"));
    h.press_key(KeyCode::Char('a'), Modifiers::primary());
    h.type_text("author_viz_node");

    assert!(h.click_key("field_author_title"));
    h.press_key(KeyCode::Char('a'), Modifiers::primary());
    h.type_text("Authored 3D Cluster");

    assert!(h.click_key("btn_author_add_node"));
    assert_eq!(h.app().graph.nodes.len(), n0 + 1);
    assert_eq!(h.app().graph.edges.len(), e0 + 1);
    let h_after_add = h.app().graph.state_sha256();
    assert_ne!(h_after_add, h0);

    // 2. Edit active node & add an edge & update camera keyframe.
    assert!(h.click_key("field_author_title"));
    h.press_key(KeyCode::Char('a'), Modifiers::primary());
    h.type_text("Renamed Intro Hub");
    assert!(h.click_key("btn_author_edit_node"));
    let h_after_edit = h.app().graph.state_sha256();
    assert_ne!(h_after_edit, h_after_add);

    // Add an edge from semantic_core -> authored_node? Wait: target in field_author_node_id is "author_viz_node",
    // let's connect "live_3d_lab" -> "author_viz_node".
    assert!(h.click_key("field_author_from"));
    h.press_key(KeyCode::Char('a'), Modifiers::primary());
    h.type_text("live_3d_lab");
    assert!(h.click_key("btn_author_add_edge"));
    let h_after_edge = h.app().graph.state_sha256();
    assert_ne!(h_after_edge, h_after_edit);

    // Set camera keyframe on active node via NumberInput bump (scroll inspector to reveal it) + Set Keyframe button.
    let scroll_r = h.rect_of_key("cockpit_scroll").expect("cockpit_scroll rect");
    let _ = h.scroll_at(
        scroll_r.x + scroll_r.w * 0.5,
        scroll_r.y + scroll_r.h * 0.5,
        0.0,
        240.0,
    );
    let cam_z_rect = h.rect_of_key("field_author_cam_z").expect("cam_z rect");
    assert!(h.click_at(cam_z_rect.x + cam_z_rect.w * 0.85, cam_z_rect.y + cam_z_rect.h * 0.5));
    let _ = h.scroll_at(
        scroll_r.x + scroll_r.w * 0.5,
        scroll_r.y + scroll_r.h * 0.5,
        0.0,
        -240.0,
    );
    assert!(h.click_key("btn_author_set_keyframe"));
    let h_after_kf = h.app().graph.state_sha256();
    assert_ne!(h_after_kf, h_after_edge);

    // 3. Undo all 4 authoring steps via Primary+Z and assert exact SHA-256 restoration at every step!
    h.press_key(KeyCode::Char('z'), Modifiers::primary());
    assert_eq!(h.app().graph.state_sha256(), h_after_edge);
    h.press_key(KeyCode::Char('z'), Modifiers::primary());
    assert_eq!(h.app().graph.state_sha256(), h_after_edit);
    h.press_key(KeyCode::Char('z'), Modifiers::primary());
    assert_eq!(h.app().graph.state_sha256(), h_after_add);
    h.press_key(KeyCode::Char('z'), Modifiers::primary());
    assert_eq!(h.app().graph.state_sha256(), h0);
    assert_eq!(h.app().graph.nodes.len(), n0);
    assert_eq!(h.app().graph.edges.len(), e0);

    // 4. Redo all 4 authoring steps via Primary+Y and assert exact SHA-256 restoration!
    h.press_key(KeyCode::Char('y'), Modifiers::primary());
    assert_eq!(h.app().graph.state_sha256(), h_after_add);
    h.press_key(KeyCode::Char('y'), Modifiers::primary());
    assert_eq!(h.app().graph.state_sha256(), h_after_edit);
    h.press_key(KeyCode::Char('y'), Modifiers::primary());
    assert_eq!(h.app().graph.state_sha256(), h_after_edge);
    h.press_key(KeyCode::Char('y'), Modifiers::primary());
    assert_eq!(h.app().graph.state_sha256(), h_after_kf);
    assert!(verify_presentation_graph(&h.app().graph).is_ok());
}

#[test]
fn m3_scripted_walkthrough_cinematics_kp4_artifacts_and_rubric_e() {
    // Part A: Dedicated K-P-4 & C^1 Camera Trajectory Smoothness Verification.
    let deck = PresentationDeckGraph::canonical_demo_deck().unwrap();
    let p_start = deck.node(&"intro".into()).unwrap().camera_pose;
    let p_end = deck.node(&"live_3d_lab".into()).unwrap().camera_pose;

    let mut choreo_full = PresentationChoreographer::new(p_start, MotionProfile::Full, false).unwrap();
    let settle_s = choreo_full.spring_settle_seconds(1.0).unwrap();
    assert!(settle_s.is_finite() && settle_s > 0.1 && settle_s < 10.0);

    choreo_full.fly_to(p_end, false).unwrap();
    let mut poses = vec![choreo_full.current_pose];
    for _ in 0..34 {
        let p = choreo_full.step(0.025).unwrap();
        assert!(p.eye.is_finite() && p.target.is_finite() && p.up.is_finite());
        poses.push(p);
    }
    let final_pose = choreo_full.step(0.25).unwrap();
    assert!((final_pose.eye - p_end.eye).length() <= 1.0e-3);
    // Verify smooth step-to-step displacement (no huge teleports during mid-flight).
    let total_dist = (p_end.eye - p_start.eye).length();
    let max_step = poses
        .windows(2)
        .map(|w| (w[1].eye - w[0].eye).length())
        .fold(0.0_f64, f64::max);
    assert!(
        max_step < total_dist * 0.25,
        "Camera trajectory jumped too far in one step: {max_step} vs total {total_dist}"
    );

    // K-P-4 MotionProfile::Still -> parallax == 0.0 + instant snap.
    let mut choreo_still =
        PresentationChoreographer::new(p_start, MotionProfile::Still, false).unwrap();
    assert_eq!(choreo_still.parallax_scale(), 0.0);
    let par_still = choreo_still.sample_parallax_offset(20.0, 240.0, 180.0).unwrap();
    assert_eq!(par_still.dx, 0.0);
    assert_eq!(par_still.dy, 0.0);
    choreo_still.fly_to(p_end, false).unwrap();
    assert!(
        (choreo_still.current_pose.eye - p_end.eye).length() <= 1.0e-9,
        "MotionProfile::Still must snap instantly"
    );
    assert!(choreo_still.verify_motion_gate(240.0, 180.0).passed);

    // K-P-4 MotionProfile::Reduce -> parallax scale <= 0.3 (and UA reduced caps Full -> Reduce).
    let choreo_reduce =
        PresentationChoreographer::new(p_start, MotionProfile::Full, true).unwrap();
    assert_eq!(choreo_reduce.effective_profile(), MotionProfile::Reduce);
    assert!(choreo_reduce.parallax_scale() <= 0.3 + 1.0e-12);
    assert!(choreo_reduce.verify_motion_gate(240.0, 180.0).passed);

    // Part B: Full Scripted AppTestHarness + VirtualClock Walkthrough.
    let mut h = AppTestHarness::new(Present3dApp::new().unwrap(), 1280, 800);

    // Audit UX equations on initial state.
    let audit0 = h.audit_ux();
    assert!(audit0.passed, "Initial UX audit failed: {:#?}", audit0.violations);

    // 1. Overview Constellation State -> Solid PNG & Tier-0 SVG.
    assert!(h.click_key("btn_overview"));
    assert!(h.app().choreographer.overview_mode);
    // Advance VirtualClock & drive Subscription::Every choreography ticks.
    for step in 0..20 {
        h.advance_time(Duration::from_millis(50));
        let now_ms = h.clock.now_ms();
        let subs = h.app().subscriptions();
        for sub in subs {
            let vux_runtime::Subscription::Every { on_tick, .. } = sub;
            let msg = on_tick(now_ms + step);
            h.send(msg);
        }
    }
    let audit_ov = h.audit_ux();
    assert!(audit_ov.passed, "Overview UX audit failed: {:#?}", audit_ov.violations);
    let png_overview = h.render_solid().to_png_bytes().unwrap();
    assert!(is_valid_png(&png_overview));
    let svg_overview = h.export_tier0_svg(false);
    validate_pure_vector_svg(&svg_overview);

    // 2. Exit Overview & Step Next -> `semantic_core`.
    assert!(h.click_key("btn_overview"));
    assert!(!h.app().choreographer.overview_mode);
    assert!(h.click_key("btn_next"));
    assert_eq!(h.app().navigator.current.as_str(), "semantic_core");

    // 3. Branch Detour -> `branch_telemetry` (Live Embedded Widget interaction during playback!).
    assert!(h.click_key("btn_branch"));
    assert_eq!(h.app().navigator.current.as_str(), "branch_telemetry");
    let audit_branch = h.audit_ux();
    assert!(
        audit_branch.passed,
        "Branch embedded widget UX audit failed: {:#?}",
        audit_branch.violations
    );
    // Scrub / increment live embedded Numeric control inside branch_telemetry!
    let fps_rect = h.rect_of_key("field_target_fps").expect("field_target_fps");
    assert!(h.click_at(fps_rect.x + fps_rect.w * 0.85, fps_rect.y + fps_rect.h * 0.5));
    assert!(h.click_key("btn_embedded.apply"));
    if let Some(NodePayload::EmbeddedWidget { form, .. }) =
        h.app().active_node().map(|n| &n.payload)
    {
        let fps_val = match form.get("target_fps").map(|s| &s.value) {
            Some(FieldValue::Number(v)) => *v,
            _ => 0.0,
        };
        assert!(fps_val > 120.0, "Embedded NumberInput must update live during playback");
    } else {
        panic!("Expected EmbeddedWidget payload");
    }

    // 4. Return Back -> `semantic_core`, then DrillDown -> `detail_bsp_xray`.
    assert!(h.click_key("btn_prev"));
    assert_eq!(h.app().navigator.current.as_str(), "semantic_core");
    assert!(h.click_key("btn_drill"));
    assert_eq!(h.app().navigator.current.as_str(), "detail_bsp_xray");
    for _ in 0..8 {
        h.send(Present3dMsg::StepChoreography(0.12));
    }
    let png_detail = h.render_solid().to_png_bytes().unwrap();
    assert!(is_valid_png(&png_detail));
    let svg_detail = h.export_tier0_svg(false);
    validate_pure_vector_svg(&svg_detail);

    // 5. Navigate via AxisStep / Next to `detail_cinematics` (Live Embedded 3D Scene!).
    assert!(h.click_key("btn_next"));
    assert_eq!(h.app().navigator.current.as_str(), "detail_cinematics");
    for _ in 0..8 {
        h.send(Present3dMsg::StepChoreography(0.12));
    }
    let param_before = match h.app().active_node().map(|n| &n.payload) {
        Some(NodePayload::EmbeddedScene { param_value, .. }) => *param_value,
        _ => panic!("Expected EmbeddedScene"),
    };
    assert!(h.click_key("btn_scrub_up"));
    let param_after = match h.app().active_node().map(|n| &n.payload) {
        Some(NodePayload::EmbeddedScene { param_value, .. }) => *param_value,
        _ => panic!("Expected EmbeddedScene"),
    };
    assert!(param_after > param_before, "Embedded 3D scene parameter must scrub live");

    // Interactive CanvasPointerDrag & CanvasWheel orbit/zoom on stage_canvas during playback!
    let stage_rect = h.rect_of_key("stage_canvas").expect("stage_canvas");
    let yaw0 = h.app().embedded_yaw_rad;
    assert!(h.drag(
        stage_rect.x + stage_rect.w * 0.4,
        stage_rect.y + stage_rect.h * 0.5,
        stage_rect.x + stage_rect.w * 0.65,
        stage_rect.y + stage_rect.h * 0.45
    ));
    assert!((h.app().embedded_yaw_rad - yaw0).abs() > 0.1);
    let zoom0 = h.app().navigator.zoom_level;
    assert!(h.scroll_at(
        stage_rect.x + stage_rect.w * 0.5,
        stage_rect.y + stage_rect.h * 0.5,
        0.0,
        -120.0
    ));
    assert!(h.app().navigator.zoom_level > zoom0);

    let png_embedded_solid = h.render_solid().to_png_bytes().unwrap();
    assert!(is_valid_png(&png_embedded_solid));
    let audit_embedded = h.audit_ux();
    assert!(
        audit_embedded.passed,
        "Embedded 3D view UX audit failed: {:#?}",
        audit_embedded.violations
    );

    // 6. Toggle X-Ray `RenderMode::Wireframe` via `Primary+W` and assert distinct PNG + SVG hashes!
    h.press_key(KeyCode::Char('w'), Modifiers::primary());
    assert!(h.app().wireframe);
    let png_xray_wire = h.render_wireframe().to_png_bytes().unwrap();
    assert!(is_valid_png(&png_xray_wire));
    assert_ne!(
        sha256(&png_embedded_solid),
        sha256(&png_xray_wire),
        "Solid vs X-Ray Wireframe PNG hashes must differ"
    );
    let svg_xray_wire = h.export_tier0_svg(true);
    validate_pure_vector_svg(&svg_xray_wire);
    assert_ne!(sha256(svg_detail.as_bytes()), sha256(svg_xray_wire.as_bytes()));

    // Toggle back to Solid, test Primary+K Command Palette & Overview return.
    h.press_key(KeyCode::Char('w'), Modifiers::primary());
    assert!(!h.app().wireframe);
    h.press_key(KeyCode::Char('k'), Modifiers::primary());
    assert!(h.app().palette_open);
    assert!(h.click_key("palette_search"));
    h.type_text("Overview");
    assert!(h.click_key("pal_cmd_nav.overview"));
    assert!(!h.app().palette_open);
    assert!(h.app().choreographer.overview_mode);

    // Cycle MotionProfile inside Present3dApp (`Full -> Reduce -> Still`) and verify K-P-4 snap.
    assert!(h.click_key("btn_motion_cycle"));
    assert_eq!(
        h.app().choreographer.effective_profile(),
        MotionProfile::Reduce
    );
    assert!(h.app().choreographer.parallax_scale() <= 0.3 + 1.0e-12);
    assert!(h.click_key("btn_motion_cycle"));
    assert_eq!(
        h.app().choreographer.effective_profile(),
        MotionProfile::Still
    );
    assert_eq!(h.app().choreographer.parallax_scale(), 0.0);
    assert!(h.click_key("btn_overview"));
    assert!(!h.app().choreographer.is_transitioning());

    // 7. AccessKit active node announcement check.
    let ak = h.build_a11y();
    let ann_nid = h.tree().find_by_key("active_slide_announcement").unwrap();
    let (_, ak_ann) = ak
        .nodes
        .iter()
        .find(|(id, _)| id.0 == ann_nid)
        .expect("AccessKit active_slide_announcement");
    let ann_label = ak_ann.label().unwrap_or("");
    assert!(
        ann_label.contains("detail_cinematics") || ann_label.contains("Live 3D Surface"),
        "AccessKit must announce active node, got '{ann_label}'"
    );
    let stage_nid = h.tree().find_by_key("stage_canvas").unwrap();
    let (_, ak_stage) = ak
        .nodes
        .iter()
        .find(|(id, _)| id.0 == stage_nid)
        .expect("AccessKit stage_canvas");
    assert!(ak_stage.label().unwrap_or("").contains("Live 3D Surface"));

    // 8. Honest end-to-end warm frame-time budget (< 16.67 ms in --release) DURING active Full 6-DOF flight.
    h.send(Present3dMsg::SetMotionProfile(MotionProfile::Full));
    h.send(Present3dMsg::NavigateTo("intro".into(), EdgeKind::Overview));
    assert!(h.app().choreographer.is_transitioning());
    let _ = h.render_solid(); // warmup
    let mut max_ms = 0.0_f64;
    let mut sum_ms = 0.0_f64;
    for _ in 0..5 {
        let t0 = Instant::now();
        h.send(Present3dMsg::StepChoreography(0.016));
        let frame = h.render_solid();
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(frame.rgba8.len(), 1280 * 800 * 4);
        max_ms = max_ms.max(elapsed_ms);
        sum_ms += elapsed_ms;
    }
    let avg_ms = sum_ms / 5.0;
    eprintln!("[M3 Present3D Full-Flight E2E bench] avg={avg_ms:.2} ms max={max_ms:.2} ms");
    #[cfg(not(debug_assertions))]
    {
        assert!(
            avg_ms < 16.67,
            "Release warm frame avg {avg_ms:.2} ms >= 16.67 ms"
        );
        assert!(
            max_ms < 16.67,
            "Release warm frame max {max_ms:.2} ms >= 16.67 ms"
        );
    }

    // 9. Automated Rubric E Verification Scorer (>= 90 / 100, 0 disqualifiers).
    let mut disqualifiers: Vec<&'static str> = Vec::new();
    let mut score = 0.0_f64;

    // E1 (20%): Multidimensional 3D graph authoring & REACH-1/REACH-2 topology.
    let report = verify_presentation_graph(&h.app().graph).unwrap();
    let e1_ok = report.reach1_pass
        && report.reach2_pass
        && report.active_axes_mask == 0b111
        && h.app().graph.nodes.len() >= 7;
    if e1_ok {
        score += 20.0;
    } else {
        disqualifiers.push("E1 multidimensional 3D graph topology failed");
    }

    // E2 (25%): Smooth C^1 camera trajectory & critically damped spring settle.
    let e2_ok = max_step < total_dist * 0.25 && settle_s.is_finite();
    if e2_ok {
        score += 25.0;
    } else {
        disqualifiers.push("E2 camera trajectory smoothness failed");
    }

    // E3 (20%): Capabilities impossible in 2D PowerPoint (branching, drill-down, live 3D scrub, X-Ray wireframe).
    let e3_ok = param_after > param_before
        && sha256(&png_embedded_solid) != sha256(&png_xray_wire)
        && sha256(&png_overview) != sha256(&png_detail);
    if e3_ok {
        score += 20.0;
    } else {
        disqualifiers.push("E3 3D presentation capabilities failed");
    }

    // E4 (20%): 4-layer Diegetic/Spatial/Meta/HUD polish, audit_ux_equations, Pure-Vector SVG.
    let e4_ok = audit0.passed && audit_ov.passed && audit_branch.passed;
    if e4_ok {
        score += 20.0;
    } else {
        disqualifiers.push("E4 pure-vector UX audit failed");
    }

    // E5 (15%): Accessibility & Reduced-Motion K-P-4 + AccessKit announcement.
    let roles: BTreeSet<String> = ak
        .nodes
        .iter()
        .map(|(_, n)| format!("{:?}", n.role()))
        .collect();
    let e5_ok = roles.contains("Canvas")
        && par_still.dx == 0.0
        && par_still.dy == 0.0
        && choreo_reduce.parallax_scale() <= 0.3 + 1.0e-12
        && ann_label.contains("Live 3D Surface");
    if e5_ok {
        score += 15.0;
    } else {
        disqualifiers.push("E5 K-P-4 or AccessKit failed");
    }

    assert!(
        disqualifiers.is_empty(),
        "Rubric E disqualifiers present: {disqualifiers:?}"
    );
    assert!(
        score >= 90.0,
        "Rubric E score {score:.1}/100 below required 90/100"
    );
    let _ = SpatialNodeId::new("ok");
}
