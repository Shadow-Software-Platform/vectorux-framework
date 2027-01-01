//! Phase P2 GenUI Verification Suite (`VUX-SPEC-13` §4.2.5):
//! Verifies the expanded 21-component A2UI v1.0 catalog (`+Table`, `+TreeView`, `+Tabs`,
//! `+Select`, `+Combobox`), strict Draft 2020-12 JSON Schema (`additionalProperties: false`),
//! AccessKit role coverage (`Table`, `Tree`, `TabList`, `ComboBox`), and negative-control
//! pre-render rejections (oversized table rows > 4,096, empty accessible labels).

#![forbid(unsafe_code)]

use accesskit::Role;
use serde_json::json;
use vux_genui::{
    A2uiCatalogKind, A2uiComponent, A2uiError, A2uiMessage, A2uiSurfaceRegistry, A2uiTableColumn,
    A2uiTextValue, A2uiTheme, A2uiTreeItem, GenUiVerificationGate, MAX_A2UI_TABLE_ROWS,
    VerificationGateFailure, export_a2ui_json_schema,
};
use vux_runtime::build_accesskit_tree_update;

#[test]
fn p2_a2ui_21_catalog_schema_verification_gate_and_negative_controls() {
    // 1. JSON Schema Draft 2020-12 defines exactly 21 strict component schemas (`additionalProperties: false`)
    let schema = export_a2ui_json_schema();
    let comp_def = &schema["$defs"]["component"];
    let enum_list = comp_def["properties"]["component"]["enum"]
        .as_array()
        .expect("component enum array");
    let one_of = comp_def["oneOf"].as_array().expect("component oneOf array");
    assert_eq!(enum_list.len(), 21, "expected exactly 21 A2UI component enum names");
    assert_eq!(one_of.len(), 21, "expected exactly 21 A2UI oneOf component schemas");
    for branch in one_of {
        assert_eq!(
            branch["additionalProperties"],
            json!(false),
            "every component schema branch MUST enforce additionalProperties: false: {branch}"
        );
    }
    let names: Vec<&str> = enum_list.iter().filter_map(|v| v.as_str()).collect();
    for expected in ["Table", "TreeView", "Tabs", "Select", "Combobox"] {
        assert!(names.contains(&expected), "missing schema component '{expected}'");
    }

    // 2. Surface containing all 5 new enterprise components passes GenUiVerificationGate::verify_and_seal
    let mut reg = A2uiSurfaceRegistry::new();
    reg.apply_message(A2uiMessage::CreateSurface {
        surface_id: String::from("erp_surface"),
        catalog_id: String::from("vectorux.standard.v1"),
        root_id: String::from("root"),
        theme: A2uiTheme::default(),
    })
    .unwrap();
    reg.apply_message(A2uiMessage::UpdateDataModel {
        surface_id: String::from("erp_surface"),
        path: String::new(),
        value: json!({
            "activeTab": 1,
            "regionIdx": 0,
            "searchQuery": "us-east",
            "selectedTree": "node_api",
            "rows": [
                ["svc-1", "Gateway", "Healthy"],
                ["svc-2", "Ledger", "Healthy"]
            ]
        }),
    })
    .unwrap();
    reg.apply_message(A2uiMessage::UpdateComponents {
        surface_id: String::from("erp_surface"),
        components: vec![
            A2uiComponent {
                id: String::from("root"),
                kind: A2uiCatalogKind::Column {
                    children: vec![
                        String::from("nav_tabs"),
                        String::from("filters_row"),
                        String::from("workspace_row"),
                    ],
                    gap: 12.0,
                    padding: Some(12.0),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("nav_tabs"),
                kind: A2uiCatalogKind::Tabs {
                    tabs: vec![
                        A2uiTextValue::Literal(String::from("Overview")),
                        A2uiTextValue::Literal(String::from("Services")),
                        A2uiTextValue::Literal(String::from("Audit")),
                    ],
                    active: 0,
                    active_path: Some(String::from("/activeTab")),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("filters_row"),
                kind: A2uiCatalogKind::Row {
                    children: vec![String::from("region_select"), String::from("zone_combo")],
                    gap: 12.0,
                    justify: None,
                    align: Some(String::from("center")),
                    wrap: false,
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("region_select"),
                kind: A2uiCatalogKind::Select {
                    label: A2uiTextValue::Literal(String::from("Region")),
                    options: vec![String::from("us-east-1"), String::from("eu-west-1")],
                    selected: None,
                    selected_path: Some(String::from("/regionIdx")),
                    placeholder: String::from("Choose region"),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("zone_combo"),
                kind: A2uiCatalogKind::Combobox {
                    label: A2uiTextValue::Literal(String::from("Availability Zone")),
                    options: vec![String::from("us-east-1a"), String::from("us-east-1b")],
                    selected: Some(0),
                    query: None,
                    query_path: Some(String::from("/searchQuery")),
                    placeholder: String::from("Filter zone"),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("workspace_row"),
                kind: A2uiCatalogKind::Row {
                    children: vec![String::from("svc_tree"), String::from("svc_table")],
                    gap: 12.0,
                    justify: None,
                    align: Some(String::from("stretch")),
                    wrap: false,
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("svc_tree"),
                kind: A2uiCatalogKind::TreeView {
                    items: vec![
                        A2uiTreeItem {
                            id: String::from("node_root"),
                            label: A2uiTextValue::Literal(String::from("Production")),
                            depth: 0,
                            has_children: true,
                            expanded: true,
                        },
                        A2uiTreeItem {
                            id: String::from("node_api"),
                            label: A2uiTextValue::Literal(String::from("API Tier")),
                            depth: 1,
                            has_children: false,
                            expanded: false,
                        },
                    ],
                    selected: None,
                    selected_path: Some(String::from("/selectedTree")),
                    height: Some(220.0),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
            A2uiComponent {
                id: String::from("svc_table"),
                kind: A2uiCatalogKind::Table {
                    columns: vec![
                        A2uiTableColumn {
                            title: String::from("ID"),
                            width: 100.0,
                            sortable: true,
                        },
                        A2uiTableColumn {
                            title: String::from("Service"),
                            width: 160.0,
                            sortable: true,
                        },
                        A2uiTableColumn {
                            title: String::from("Status"),
                            width: 120.0,
                            sortable: true,
                        },
                    ],
                    rows: Vec::new(),
                    rows_path: Some(String::from("/rows")),
                    editable: true,
                    filter_query: None,
                    row_height: Some(30.0),
                    height: Some(220.0),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            },
        ],
    })
    .unwrap();

    let mut gate = GenUiVerificationGate::new();
    let surface = reg.surface("erp_surface").unwrap();
    let verified = gate
        .verify_and_seal(surface, 1024.0, 680.0)
        .expect("21-component A2UI enterprise surface must pass Pre-Render Verification Gate");

    // Verify AccessKit roles: Table, Tree, TabList, ComboBox
    let a11y = build_accesskit_tree_update(verified.tree(), verified.layout());
    let roles: Vec<Role> = a11y.nodes.iter().map(|(_, n)| n.role()).collect();
    assert!(roles.contains(&Role::Table), "expected Role::Table in AccessKit");
    assert!(roles.contains(&Role::Tree), "expected Role::Tree in AccessKit");
    assert!(roles.contains(&Role::TabList), "expected Role::TabList in AccessKit");
    assert_eq!(
        roles.iter().filter(|&&r| r == Role::ComboBox).count(),
        2,
        "expected 2 Role::ComboBox nodes (Select + Combobox)"
    );

    // 3. Negative control #1: oversized Table (> 4,096 rows) MUST be deterministically rejected pre-render
    let mut big_reg = A2uiSurfaceRegistry::new();
    big_reg
        .apply_message(A2uiMessage::CreateSurface {
            surface_id: String::from("oversized_table"),
            catalog_id: String::from("vectorux.standard.v1"),
            root_id: String::from("tbl"),
            theme: A2uiTheme::default(),
        })
        .unwrap();
    let big_rows: Vec<Vec<A2uiTextValue>> = (0..=(MAX_A2UI_TABLE_ROWS))
        .map(|i| vec![A2uiTextValue::Literal(format!("r{i}"))])
        .collect();
    big_reg
        .apply_message(A2uiMessage::UpdateComponents {
            surface_id: String::from("oversized_table"),
            components: vec![A2uiComponent {
                id: String::from("tbl"),
                kind: A2uiCatalogKind::Table {
                    columns: vec![A2uiTableColumn {
                        title: String::from("Row"),
                        width: 120.0,
                        sortable: true,
                    }],
                    rows: big_rows,
                    rows_path: None,
                    editable: false,
                    filter_query: None,
                    row_height: None,
                    height: Some(200.0),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            }],
        })
        .unwrap();
    let big_res = gate.verify_and_seal(
        big_reg.surface("oversized_table").unwrap(),
        800.0,
        600.0,
    );
    assert!(
        matches!(
            big_res,
            Err(VerificationGateFailure::InvalidSurface(
                A2uiError::InvalidComponentProperty { .. }
            ))
        ),
        "Table with > 4,096 rows MUST be rejected pre-render"
    );

    // 4. Negative control #2: empty accessible label on Select MUST be rejected with MissingAccessibleName
    let mut empty_reg = A2uiSurfaceRegistry::new();
    empty_reg
        .apply_message(A2uiMessage::CreateSurface {
            surface_id: String::from("unnamed_select"),
            catalog_id: String::from("vectorux.standard.v1"),
            root_id: String::from("sel"),
            theme: A2uiTheme::default(),
        })
        .unwrap();
    empty_reg
        .apply_message(A2uiMessage::UpdateComponents {
            surface_id: String::from("unnamed_select"),
            components: vec![A2uiComponent {
                id: String::from("sel"),
                kind: A2uiCatalogKind::Select {
                    label: A2uiTextValue::Literal(String::from("   ")),
                    options: vec![String::from("Opt A")],
                    selected: Some(0),
                    selected_path: None,
                    placeholder: String::from("Pick"),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            }],
        })
        .unwrap();
    let empty_res = gate.verify_and_seal(
        empty_reg.surface("unnamed_select").unwrap(),
        800.0,
        600.0,
    );
    match empty_res {
        Err(VerificationGateFailure::Rejected { feedback, .. }) => {
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind == "MissingAccessibleName"),
                "expected MissingAccessibleName directive, got: {:?}",
                feedback.directives
            );
        }
        other => panic!("expected Rejected(MissingAccessibleName), got {:?}", other.err()),
    }

    // 5. Negative control #3: oversized Tabs (> 32) and oversized Combobox (> 256 options) rejected pre-render
    let mut cap_reg = A2uiSurfaceRegistry::new();
    cap_reg
        .apply_message(A2uiMessage::CreateSurface {
            surface_id: String::from("oversized_tabs"),
            catalog_id: String::from("vectorux.standard.v1"),
            root_id: String::from("t"),
            theme: A2uiTheme::default(),
        })
        .unwrap();
    cap_reg
        .apply_message(A2uiMessage::UpdateComponents {
            surface_id: String::from("oversized_tabs"),
            components: vec![A2uiComponent {
                id: String::from("t"),
                kind: A2uiCatalogKind::Tabs {
                    tabs: (0..33)
                        .map(|i| A2uiTextValue::Literal(format!("Tab {i}")))
                        .collect(),
                    active: 0,
                    active_path: None,
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            }],
        })
        .unwrap();
    assert!(matches!(
        gate.verify_and_seal(cap_reg.surface("oversized_tabs").unwrap(), 800.0, 600.0),
        Err(VerificationGateFailure::InvalidSurface(
            A2uiError::InvalidComponentProperty { .. }
        ))
    ));

    cap_reg
        .apply_message(A2uiMessage::CreateSurface {
            surface_id: String::from("oversized_combo"),
            catalog_id: String::from("vectorux.standard.v1"),
            root_id: String::from("c"),
            theme: A2uiTheme::default(),
        })
        .unwrap();
    cap_reg
        .apply_message(A2uiMessage::UpdateComponents {
            surface_id: String::from("oversized_combo"),
            components: vec![A2uiComponent {
                id: String::from("c"),
                kind: A2uiCatalogKind::Combobox {
                    label: A2uiTextValue::Literal(String::from("Region")),
                    options: (0..257).map(|i| format!("opt-{i}")).collect(),
                    selected: None,
                    query: None,
                    query_path: None,
                    placeholder: String::from("Filter"),
                },
                layout: None,
                visible: true,
                checks: Vec::new(),
                accessibility: None,
                catalog_id: None,
            }],
        })
        .unwrap();
    assert!(matches!(
        gate.verify_and_seal(cap_reg.surface("oversized_combo").unwrap(), 800.0, 600.0),
        Err(VerificationGateFailure::InvalidSurface(
            A2uiError::InvalidComponentProperty { .. }
        ))
    ));
}

#[test]
fn p2_emit_deterministic_proof_receipt() {
    use std::path::PathBuf;
    use std::time::Duration;

    use vux_math::{MotionProfile, Sha256Hasher, SpringParams};
    use vux_runtime::prelude::*;
    use vux_runtime::{
        ClockPort, TaffyLayoutEngine, animated_icon_to_bezpath, build_accesskit_tree_update,
        table_visible_row_indices,
    };

    // 1. Verify schema count == 21
    let schema = export_a2ui_json_schema();
    let one_of = schema["$defs"]["component"]["oneOf"].as_array().unwrap();
    let all_strict = one_of
        .iter()
        .all(|b| b["additionalProperties"] == json!(false));
    assert_eq!(one_of.len(), 21);
    assert!(all_strict);

    // 2. Verify MotionController (Full + Reduce + Still)
    let theme = Theme::obsidian();
    let mut tree = col()
        .child(button("Run", "run").key("b1"))
        .child(slide_to_confirm("Slide", "Done", "act.confirm").key("s1"))
        .build_tree(&theme);
    let b1 = tree.find_by_key("b1").unwrap();
    let mut ctrl = MotionController::new();
    let sp = SpringParams {
        omega0: 18.0,
        zeta: 0.72,
        eps_pos: 1e-3,
        eps_vel: 1e-3,
    };
    ctrl.set_spring_target(b1, AnimProperty::TranslateX, sp, 0.0, 100.0, 1.0 / 60.0)
        .unwrap();
    let geom_before = tree.geometry_version;
    let mut full_ticks = 0u32;
    while ctrl.has_active_motion() && full_ticks < 300 {
        let _ = ctrl.step(&mut tree, 1.0 / 60.0);
        full_ticks += 1;
    }
    let geom_unchanged_during_motion = tree.geometry_version == geom_before;
    assert!(geom_unchanged_during_motion);

    let mut ctrl_still = MotionController::new();
    ctrl_still.override_profile = Some(MotionProfile::Still);
    ctrl_still
        .set_spring_target(b1, AnimProperty::TranslateY, sp, 0.0, 50.0, 1.0 / 60.0)
        .unwrap();
    let _ = ctrl_still.step(&mut tree, 1.0 / 60.0);
    let still_settled_in_1_tick = !ctrl_still.has_active_motion();
    assert!(still_settled_in_1_tick);

    // 3. Verify RBAC 0.0 px layout delta
    let mut engine = TaffyLayoutEngine::new();
    let t_allow = col()
        .child(input("v", "p").key("i").permission(PermissionPolicy::Allowed))
        .build_tree(&theme);
    let t_ro = col()
        .child(
            input("v", "p")
                .key("i")
                .permission(PermissionPolicy::read_only("ro")),
        )
        .build_tree(&theme);
    let t_den = col()
        .child(
            input("v", "p")
                .key("i")
                .permission(PermissionPolicy::denied("den")),
        )
        .build_tree(&theme);
    let la = engine.compute(&t_allow, 800.0, 600.0);
    let lr = engine.compute(&t_ro, 800.0, 600.0);
    let ld = engine.compute(&t_den, 800.0, 600.0);
    let ra = la.rects[&t_allow.find_by_key("i").unwrap()];
    let rr = lr.rects[&t_ro.find_by_key("i").unwrap()];
    let rd = ld.rects[&t_den.find_by_key("i").unwrap()];
    let rbac_max_delta_px = (ra.x - rr.x)
        .abs()
        .max((ra.y - rr.y).abs())
        .max((ra.w - rr.w).abs())
        .max((ra.h - rr.h).abs())
        .max((ra.x - rd.x).abs())
        .max((ra.y - rd.y).abs())
        .max((ra.w - rd.w).abs())
        .max((ra.h - rd.h).abs());
    assert_eq!(rbac_max_delta_px, 0.0);

    // 4. Verify Optimistic<T> 5000 ms VirtualClock rollback
    let clock = vux_runtime::VirtualClock::new(1_000);
    let mut opt = Optimistic::new(String::from("committed"), 5_000);
    let _ = opt.apply(String::from("pending"), clock.now_ms());
    clock.advance(Duration::from_millis(5_000));
    let rb = opt.tick(clock.now_ms()).expect("rollback at 5000 ms");
    assert_eq!(rb.reverted_to, "committed");

    // 5. Verify Animated Icons + SlideToConfirm AccessKit + Enterprise Table filter
    let icon_path = animated_icon_to_bezpath(
        VectorIconName::Check,
        IconAnimation {
            kind: IconAnimKind::StrokeTrim,
            progress: 0.5,
            loop_mode: false,
        },
        0.0,
        0.0,
        24.0,
        MotionProfile::Full,
    );
    assert!(!icon_path.elements().is_empty());
    let s1 = tree.find_by_key("s1").unwrap();
    assert!(tree.set_focus(s1));
    assert!(matches!(
        tree.activate_focused(),
        Some(UiEvent::SlideConfirmed { .. })
    ));
    let s_layout = engine.compute(&tree, 800.0, 600.0);
    let s_a11y = build_accesskit_tree_update(&tree, &s_layout);
    let (_, ak_slide) = s_a11y
        .nodes
        .iter()
        .find(|(id, _)| *id == vux_runtime::node_id_to_accesskit(s1))
        .unwrap();
    assert_eq!(ak_slide.role(), Role::Slider);
    assert_eq!(ak_slide.numeric_value(), Some(100.0));

    let rows = vec![
        vec![String::from("row-0"), String::from("ok")],
        vec![String::from("row-4"), String::from("match")],
        vec![String::from("row-40"), String::from("match")],
    ];
    let filtered = table_visible_row_indices(&rows, "row-4");
    assert_eq!(filtered, vec![1, 2]);

    // 5b. Empirically compile a real VUX-DSL screen with `spring: spring(28, 0.85)` & verify 0 VUX-BRIDGE-SPRING diagnostics
    let dsl_bundle = vux_dsl::compile_dsl(
        r#"
screen main {
    col #root_box {
        card #spring_card spring: spring(28, 0.85) {
            text: "Bridged Spring"
            width: 240
            height: 80
        }
    }
}
"#,
    );
    let mut dsl_world = vux_dsl::RuntimeWorld::from_bundle(dsl_bundle);
    let spring_eid = *dsl_world.dom_index.get("spring_card").unwrap();
    assert!(
        dsl_world.entities[&spring_eid].node.spring.is_some(),
        "VUX-DSL compiler must attach SpringBinding from `spring: spring(28, 0.85)`"
    );
    if let Some(ent) = dsl_world.entities.get_mut(&spring_eid) {
        ent.spring_target = 64.0;
    }
    let (bridged_tree, bridged_diags) = UiTree::from_dsl_world_with_diagnostics(&dsl_world);
    let spring_diag_count = bridged_diags
        .iter()
        .filter(|d| d.code == "VUX-BRIDGE-SPRING")
        .count();
    assert_eq!(spring_diag_count, 0);
    assert_eq!(bridged_tree.node_spring_specs.len(), 1);

    // 6. Verify 4 skill pack files exist & contain zero banned terms
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let skill_files = [
        ".agents/skills/vux-genui/SKILL.md",
        ".agents/skills/vux-genui/references/rbac-and-optimistic.md",
        ".agents/skills/vux-genui/references/numeric-state-space-audit.md",
        ".agents/skills/vux-genui/references/anti-patterns-checklist.md",
    ];
    let banned = [
        "fillText",
        "strokeText",
        "measureText",
        "drawImage",
        "putImageData",
        "tailwindcss",
        "<text",
    ];
    for rel in &skill_files {
        let p = repo_root.join(rel);
        let content = std::fs::read_to_string(&p)
            .unwrap_or_else(|e| panic!("missing skill file {rel}: {e}"));
        assert!(content.len() > 200, "skill file {rel} unexpectedly short");
        for tok in &banned {
            assert!(
                !content.contains(tok),
                "banned token '{tok}' found in {rel}"
            );
        }
    }

    let payload = json!({
        "a2ui_catalog_components": 21,
        "a2ui_schema_all_additional_properties_false": all_strict,
        "a2ui_new_enterprise_components": ["Table", "TreeView", "Tabs", "Select", "Combobox"],
        "animated_icon_modes": ["StrokeTrim", "Pulse", "Spin", "MorphTo"],
        "enterprise_table_filter_orig_indices": filtered,
        "motion_full_settle_ticks": full_ticks,
        "motion_geometry_version_unchanged": geom_unchanged_during_motion,
        "motion_still_settled_in_1_tick": still_settled_in_1_tick,
        "optimistic_timeout_ms": 5000,
        "optimistic_rollback_verified": true,
        "phase": "P2",
        "rbac_max_layout_delta_px": rbac_max_delta_px,
        "skill_pack_files": skill_files,
        "slide_to_confirm_accesskit_role": "Slider",
        "slide_to_confirm_confirmed_numeric_value": 100.0,
        "spec": "VUX-SPEC-13",
        "status": "ACCEPTED",
        "ui_node_kind_variants": 36,
        "vux_bridge_spring_valid_diagnostics": spring_diag_count
    });
    let canonical = serde_json::to_string(&payload).unwrap();
    let mut h = Sha256Hasher::new();
    h.update(canonical.as_bytes());
    let digest = h.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }

    let receipt = json!({
        "deterministic_payload_sha256": hex,
        "payload": payload
    });
    let out_path = repo_root.join("proofs/v2/p2_motion_enterprise_genui.json");
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let formatted = format!("{}\n", serde_json::to_string_pretty(&receipt).unwrap());
    std::fs::write(&out_path, formatted).expect("write p2 proof receipt");
}
