//! Empirical & Adversarial Verification Suite for `VUX-SPEC-12` Phase `P2` (`vux-studio-core`).
//!
//! Verifies:
//! 1. Live `vux-genui` inspector (A2UI v1.0 tree, AG-UI RFC 6902 JSON-Patch timeline, MCP Apps
//!    `ui://` + Draft 2020-12 JSON Schema export, and one-click `GenUiVerificationGate` repair loop).
//! 2. Unified 5-target export (`web`, `viz3d`, `present3d`, `desktop`, `embedded`) with `0 B`
//!    Z-buffer, `0 <text`, `0 <image`, and bit-exact determinism.
//! 3. 13-profile hardware simulation matrix (`simulate_all_13_hardware_profiles`).
//! 4. Mandatory negative control #1: A2UI `SplatView` exceeding `MAX_CLASS3_SPLATS` or `NaN`
//!    camera coordinates rejected with `INV-SPLAT` / invalid diagnostic and `0` rendered triangles.
//! 5. Mandatory negative control #2: `vux-present3d` slide graph with an unreachable isolated
//!    node fails `REACH-1`/`REACH-2` deterministically.
//! 6. Risk `R-09` cross-target injection tests across XML, JS strings, C comments, C strings,
//!    and Flipper `.c` export.

use serde_json::json;
use vux_genui::a2ui::A2uiLayoutOverride;
use vux_genui::{
    A2uiCatalogKind, A2uiComponent, A2uiMessage, A2uiSplatCamera,
    A2uiTextValue, A2uiTheme, AguiEvent, JsonPatchOp, MAX_CLASS3_SPLATS,
};
use vux_html::presentron::PresentronLayer;
use vux_math::{OklchColor, Vec3};
use vux_present3d::{NodePayload, PresentationDeckGraph, PresentationNode};
use vux_render::{SimInputState, preset_app_inspector, preset_physical_gauge};
use vux_semantic::{CameraPose3D, SemanticCoord, SpatialNodeId};
use vux_studio_core::{
    DomainTarget, GenUiGateInspection, GenUiInspectorSession, GenUiRepairOutcome,
    escape_c_comment, escape_c_string_literal, escape_js_string, escape_xml_attr, escape_xml_text,
    export_all_5_targets, export_embedded_targets, export_present3d_target, sanitize_c_identifier,
    simulate_all_13_hardware_profiles, validate_identifier, verify_present3d_graph,
};

#[test]
fn p2_genui_inspector_tree_patch_timeline_mcp_and_one_click_repair_loop() {
    let mut insp = GenUiInspectorSession::new();
    insp.apply_a2ui_message(A2uiMessage::CreateSurface {
        surface_id: String::from("studio_panel"),
        catalog_id: String::from("vectorux.standard.v1"),
        root_id: String::from("root_col"),
        theme: A2uiTheme::default(),
    })
    .expect("create surface");

    // Deliberately inject 3 fixable UX defects:
    // 1) tiny button (10x10px -> TouchTargetBelow24px)
    // 2) empty label button (MissingAccessibleName)
    // 3) low-contrast text ([30,34,44] on [22,28,42] -> ContrastBelowWcagAa)
    // 4) SplatView missing a11ySummary (INV-SPLAT-04)
    insp.apply_a2ui_message(A2uiMessage::UpdateComponents {
        surface_id: String::from("studio_panel"),
        components: vec![
            A2uiComponent {
                id: String::from("root_col"),
                kind: A2uiCatalogKind::Column {
                    children: vec![
                        String::from("title_txt"),
                        String::from("tiny_btn"),
                        String::from("splat_preview"),
                    ],
                    gap: 12.0,
                    padding: Some(16.0),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("title_txt"),
                kind: A2uiCatalogKind::Text {
                    text: A2uiTextValue::Literal(String::from("Status: {/metrics/status}")),
                    variant: Some(String::from("heading")),
                    color: Some([30, 34, 44, 255]),
                },
                layout: Some(A2uiLayoutOverride {
                    background: Some([22, 28, 42, 255]),
                    ..A2uiLayoutOverride::default()
                }),
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("tiny_btn"),
                kind: A2uiCatalogKind::Button {
                    label: A2uiTextValue::Literal(String::new()),
                    action: String::from("deploy"),
                    background: Some([28, 32, 46, 255]),
                    color: Some([34, 38, 50, 255]),
                    width: Some(10.0),
                    height: Some(10.0),
                },
                layout: Some(A2uiLayoutOverride {
                    width: Some(10.0),
                    height: Some(10.0),
                    ..A2uiLayoutOverride::default()
                }),
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("splat_preview"),
                kind: A2uiCatalogKind::SplatView {
                    source_uri: Some(String::from("asset://splats/demo.vuxs")),
                    inline_splats_3d: None,
                    inline_splats_2d: None,
                    mode: Some(String::from("splat_3d")),
                    wireframe: false,
                    wireframe_budget: Some(128),
                    max_splats: Some(1024),
                    slice_plane: None,
                    camera: Some(Box::new(A2uiSplatCamera::default())),
                    a11y_summary: String::new(),
                    overlay_children: Vec::new(),
                    overlay_scrim_color: None,
                    peak_luma_estimate: None,
                },
                layout: Some(A2uiLayoutOverride {
                    width: Some(320.0),
                    height: Some(180.0),
                    ..A2uiLayoutOverride::default()
                }),
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
        ],
    })
    .expect("update components");

    // Ingest AG-UI StateSnapshot + RFC 6902 STATE_DELTA
    insp.ingest_agui_event(AguiEvent::StateSnapshot {
        surface_id: Some(String::from("studio_panel")),
        snapshot: json!({ "metrics": { "status": "BOOTING" } }),
    })
    .expect("snapshot");
    let delta_entry = insp
        .ingest_agui_event(AguiEvent::StateDelta {
            surface_id: Some(String::from("studio_panel")),
            delta: vec![JsonPatchOp::Replace {
                path: String::from("/metrics/status"),
                value: json!("NOMINAL"),
            }],
        })
        .expect("state delta");
    assert_eq!(delta_entry.patch_ops, 1);
    assert!(insp.timeline().len() >= 4);

    // Inspect tree summary & MCP Apps export
    let tree = insp.inspect_surface("studio_panel").expect("inspect tree");
    assert_eq!(tree.component_count, 4);
    assert!(
        tree.nodes
            .iter()
            .any(|n| n.id == "title_txt" && n.data_pointers.contains(&String::from("/metrics/status")))
    );
    let mcp = insp
        .export_mcp_bundle("studio", "studio_panel")
        .expect("export mcp");
    assert_eq!(mcp.resource.uri, "ui://studio/studio_panel");
    assert_eq!(
        mcp.json_schema_draft_2020_12["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );

    // Initial verification must REJECT with 0 rendered triangles
    let initial = insp.verify_surface("studio_panel", 960.0, 640.0);
    assert!(!initial.is_approved());
    assert_eq!(initial.rendered_triangles(), 0);

    // One-click repair loop must fix all defects and produce a sealed receipt!
    let outcome = insp
        .repair_surface_one_click("studio_panel", 960.0, 640.0, 4)
        .expect("repair loop");
    match outcome {
        GenUiRepairOutcome::RepairedAndVerified {
            rounds,
            applied_fixes,
            receipt,
        } => {
            assert!(rounds >= 1);
            assert!(applied_fixes.len() >= 3);
            assert_eq!(receipt.surface_id, "studio_panel");
            assert_eq!(receipt.layout_sha256.len(), 64);
        }
        other => panic!("expected RepairedAndVerified, got {other:?}"),
    }

    // Re-verifying the repaired surface must now pass with z_buffer_bytes == 0
    match insp.verify_surface("studio_panel", 960.0, 640.0) {
        GenUiGateInspection::Approved {
            z_buffer_bytes,
            rendered_triangles,
            ..
        } => {
            assert_eq!(z_buffer_bytes, 0);
            assert!(rendered_triangles > 0);
        }
        other => panic!("expected Approved after repair, got {other:?}"),
    }
}

#[test]
fn p2_negative_control_splat_exceeding_max_class3_splats_rejected_zero_triangles() {
    let mut insp = GenUiInspectorSession::new();
    insp.apply_a2ui_message(A2uiMessage::CreateSurface {
        surface_id: String::from("splat_overload"),
        catalog_id: String::from("vectorux.standard.v1"),
        root_id: String::from("root"),
        theme: A2uiTheme::default(),
    })
    .expect("create surface");
    insp.apply_a2ui_message(A2uiMessage::UpdateComponents {
        surface_id: String::from("splat_overload"),
        components: vec![
            A2uiComponent {
                id: String::from("root"),
                kind: A2uiCatalogKind::Column {
                    children: vec![String::from("huge_splat")],
                    gap: 8.0,
                    padding: Some(8.0),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("huge_splat"),
                kind: A2uiCatalogKind::SplatView {
                    source_uri: Some(String::from("asset://splats/huge.vuxs")),
                    inline_splats_3d: None,
                    inline_splats_2d: None,
                    mode: Some(String::from("splat_3d")),
                    wireframe: false,
                    wireframe_budget: Some(128),
                    max_splats: Some((MAX_CLASS3_SPLATS as u32) + 1),
                    slice_plane: None,
                    camera: Some(Box::new(A2uiSplatCamera::default())),
                    a11y_summary: String::from("Oversized splat test"),
                    overlay_children: Vec::new(),
                    overlay_scrim_color: None,
                    peak_luma_estimate: None,
                },
                layout: Some(A2uiLayoutOverride {
                    width: Some(320.0),
                    height: Some(200.0),
                    ..A2uiLayoutOverride::default()
                }),
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
        ],
    })
    .expect("update components");

    match insp.verify_surface("splat_overload", 800.0, 600.0) {
        GenUiGateInspection::Rejected {
            feedback,
            rendered_triangles,
            z_buffer_bytes,
        } => {
            assert_eq!(rendered_triangles, 0);
            assert_eq!(z_buffer_bytes, 0);
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind.starts_with("INV-SPLAT")),
                "expected INV-SPLAT violation, got {:?}",
                feedback.directives
            );
        }
        other => panic!("expected Rejected with INV-SPLAT, got {other:?}"),
    }

    // One-click repair MUST NOT bypass INV-SPLAT-02!
    match insp
        .repair_surface_one_click("splat_overload", 800.0, 600.0, 3)
        .expect("repair call")
    {
        GenUiRepairOutcome::Unfixable {
            rendered_triangles,
            reason,
            ..
        } => {
            assert_eq!(rendered_triangles, 0);
            assert!(reason.contains("INV-SPLAT"), "unexpected reason: {reason}");
        }
        other => panic!("expected Unfixable for INV-SPLAT-02, got {other:?}"),
    }
}

#[test]
fn p2_negative_control_splat_nan_camera_rejected_zero_triangles() {
    let mut insp = GenUiInspectorSession::new();
    insp.apply_a2ui_message(A2uiMessage::CreateSurface {
        surface_id: String::from("splat_nan_cam"),
        catalog_id: String::from("vectorux.standard.v1"),
        root_id: String::from("root"),
        theme: A2uiTheme::default(),
    })
    .expect("create surface");
    let bad_cam = A2uiSplatCamera {
        eye: [f64::NAN, 0.0, 5.0],
        ..Default::default()
    };
    insp.apply_a2ui_message(A2uiMessage::UpdateComponents {
        surface_id: String::from("splat_nan_cam"),
        components: vec![
            A2uiComponent {
                id: String::from("root"),
                kind: A2uiCatalogKind::Column {
                    children: vec![String::from("nan_splat")],
                    gap: 8.0,
                    padding: Some(8.0),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("nan_splat"),
                kind: A2uiCatalogKind::SplatView {
                    source_uri: Some(String::from("asset://splats/demo.vuxs")),
                    inline_splats_3d: None,
                    inline_splats_2d: None,
                    mode: Some(String::from("splat_3d")),
                    wireframe: false,
                    wireframe_budget: Some(128),
                    max_splats: Some(512),
                    slice_plane: None,
                    camera: Some(Box::new(bad_cam)),
                    a11y_summary: String::from("NaN camera negative control"),
                    overlay_children: Vec::new(),
                    overlay_scrim_color: None,
                    peak_luma_estimate: None,
                },
                layout: Some(A2uiLayoutOverride {
                    width: Some(320.0),
                    height: Some(200.0),
                    ..A2uiLayoutOverride::default()
                }),
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
        ],
    })
    .expect("update components");

    let inspection = insp.verify_surface("splat_nan_cam", 800.0, 600.0);
    assert!(!inspection.is_approved(), "NaN camera must never be approved");
    assert_eq!(inspection.rendered_triangles(), 0);
}

#[test]
fn p2_negative_control_present3d_isolated_unreachable_node_fails_reach1() {
    let mut deck = PresentationDeckGraph::canonical_demo_deck().expect("canonical deck");
    // Sanity check: canonical deck passes REACH-1/REACH-2
    let ok = verify_present3d_graph(&deck).expect("canonical deck verifies");
    assert!(ok.reach1_passed && ok.reach2_passed);

    // Inject an isolated unreachable slide node (zero edges connecting to it!)
    let isolated = PresentationNode {
        id: SpatialNodeId::new("orphan_island"),
        title: String::from("Unreachable Island"),
        speaker_notes: String::from("Isolated node for REACH-1 negative control"),
        cluster: String::from("orphan"),
        coord: SemanticCoord::new([9, 9, 9], Vec3::new(90.0, 90.0, 90.0), vec![9.0, 9.0, 9.0])
            .expect("coord"),
        layers: vec![PresentronLayer {
            id: Some(String::from("orphan_layer")),
            z: 0.0,
            card_count: 1,
        }],
        focus_z: 0.0,
        camera_pose: CameraPose3D::default(),
        motion_override: None,
        payload: NodePayload::Narrative {
            headline: String::from("Orphan"),
            bullets: vec![String::from("Disconnected")],
            accent: OklchColor::new(0.75, 0.14, 2.0, 1.0),
        },
    };
    deck.nodes.push(isolated);

    let err = verify_present3d_graph(&deck)
        .expect_err("isolated unreachable Present3D node MUST fail REACH-1/REACH-2");
    assert!(
        err.contains("REACH") || err.contains("reach") || err.contains("orphan_island"),
        "unexpected error message: {err}"
    );

    let export_err = export_present3d_target(Some(deck), 800, 600, false)
        .expect_err("export_present3d_target MUST reject unreachable graph");
    assert!(export_err.contains("REACH") || export_err.contains("reach"));
}

#[test]
fn p2_unified_5_target_export_and_13_hardware_matrix_deterministic_zero_zbuf() {
    let graph = preset_app_inspector();
    let b1 = export_all_5_targets(&graph, "studio_demo", 640, 400, true).expect("export all 5");
    let b2 = export_all_5_targets(&graph, "studio_demo", 640, 400, true).expect("export all 5 repeat");

    assert!(b1.all_z_buffer_zero);
    assert_eq!(b1.bundle_sha256, b2.bundle_sha256);
    for target in [
        DomainTarget::Web,
        DomainTarget::Viz3d,
        DomainTarget::Present3d,
        DomainTarget::Desktop,
        DomainTarget::Embedded,
    ] {
        assert!(
            b1.artifacts.iter().any(|a| a.target == target),
            "missing exported artifacts for target {target:?}"
        );
    }
    for a in &b1.artifacts {
        assert_eq!(a.z_buffer_bytes, 0);
        assert_eq!(a.text_tags, 0);
        assert_eq!(a.image_tags, 0);
        assert!(a.byte_len > 0);
    }

    let matrix = simulate_all_13_hardware_profiles(
        &preset_physical_gauge(),
        SimInputState {
            state_id: 0,
            focus_index: 0,
            time_s: 0.0,
            wireframe: false,
        },
    )
    .expect("13 hardware matrix");
    assert_eq!(matrix.profile_count, 13);
    assert!(matrix.all_z_buffer_zero);
    assert!(matrix.all_dq_bounds_ok);
}

#[test]
fn p2_r09_cross_target_sanitization_neutralizes_injection_payloads() {
    assert!(validate_identifier("hero_btn-01").is_ok());
    assert!(validate_identifier("").is_err());
    assert!(validate_identifier("9bad").is_err());
    assert!(validate_identifier("btn<script>").is_err());
    assert!(validate_identifier("a*/b").is_err());

    let xml = escape_xml_attr("<script>\"alert('x')\"&</script>");
    assert!(!xml.contains('<') && !xml.contains('>') && !xml.contains('"'));
    let xml_t = escape_xml_text("<text>bad\0</text>");
    assert!(!xml_t.contains('<') && !xml_t.contains('\0'));

    let js = escape_js_string("x\";</script><img src=x>\u{2028}");
    assert!(!js.contains("</script>") && !js.contains('<') && js.contains("\\u003c"));

    let cc = escape_c_comment("foo */ int pwn = 1; /* bar\n#include <evil.h>");
    assert!(!cc.contains("*/") && !cc.contains("/*") && !cc.contains('\n'));

    let cs = escape_c_string_literal("a\"b\\c??/d\n");
    assert!(cs.contains("\\\"") && cs.contains("\\\\") && !cs.contains("??/"));

    assert_eq!(sanitize_c_identifier("123 bad-app!"), "vux_123_bad_app");

    // End-to-end Flipper C export with malicious graph title/id + app ident
    let mut hostile = preset_physical_gauge();
    hostile.id = String::from("evil */ int injected = 1; /*");
    hostile.title = String::from("title\n#error pwned");
    let arts = export_embedded_targets(&hostile, "99;drop_table").expect("embedded export");
    let c_art = arts
        .iter()
        .find(|a| a.format == "flipper_c")
        .expect("flipper_c artifact");
    let c_src = std::str::from_utf8(&c_art.bytes).expect("utf8 C");
    assert!(c_src.contains("int32_t vux_99_drop_table_app("));
    assert!(!c_src.contains("*/ int injected"), "C block comment breakout detected");
    assert!(!c_src.contains("\n#error"), "C newline preprocessor injection detected");
    assert!(!c_src.contains("FuriWaitForever"));
}
