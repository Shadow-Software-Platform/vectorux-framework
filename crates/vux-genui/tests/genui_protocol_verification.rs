//! VectorUX v2.0 Step 6 Verification Suite (`EPIC-V2-06`):
//! - Google A2UI v1.0 declarative surface + JSON-Pointer data model bindings
//! - CopilotKit AG-UI streaming + real RFC 6902 JSON-Patch + partial-stream chunk tolerance
//! - MCP Apps (`ext-apps`) `ui://` resource descriptor + Draft 2020-12 JSON Schema
//! - Pre-Render Equation Verification Gate (positive approval + PNG visual proof + 3 negative
//!   controls proving bad LLM UIs are blocked with actionable self-healing repair feedback!)

use std::path::PathBuf;

use serde_json::json;
use vux_genui::{
    A2uiError, A2uiMessage, A2uiSurfaceRegistry, AguiEvent, AguiStreamSession,
    GenUiVerificationGate, JsonPatchOp, VerificationGateResult, apply_json_patch,
    export_a2ui_json_schema, mcp_resource_for_surface,
};
use vux_runtime::{UxViolationKind, VelloVectorRenderer};

fn sample_a2ui_create_and_components() -> (serde_json::Value, serde_json::Value) {
    let create = json!({
        "type": "createSurface",
        "surfaceId": "agent-ops-1",
        "catalogId": "vectorux.standard.v1",
        "rootId": "root_col"
    });
    let components = json!({
        "type": "updateComponents",
        "surfaceId": "agent-ops-1",
        "components": [
            {
                "id": "root_col",
                "component": "Column",
                "gap": 14.0,
                "children": ["header_row", "metrics_grid", "controls_card"]
            },
            {
                "id": "header_row",
                "component": "Row",
                "justify": "spaceBetween",
                "align": "center",
                "children": ["title_txt", "status_badge"]
            },
            {
                "id": "title_txt",
                "component": "Text",
                "variant": "h1",
                "text": "VectorUX GenUI — {/cluster/name}"
            },
            {
                "id": "status_badge",
                "component": "Badge",
                "label": { "path": "/cluster/status" },
                "background": [14, 102, 72, 255],
                "color": [240, 253, 244, 255]
            },
            {
                "id": "metrics_grid",
                "component": "Grid",
                "columns": 2,
                "gap": 12.0,
                "children": ["card_cpu", "card_latency"]
            },
            {
                "id": "card_cpu",
                "component": "Card",
                "children": ["cpu_label", "cpu_bar"]
            },
            {
                "id": "cpu_label",
                "component": "Text",
                "variant": "h2",
                "text": "GPU Load: {/metrics/gpuPct}% ({/metrics/region})"
            },
            {
                "id": "cpu_bar",
                "component": "Progress",
                "valuePath": "/metrics/gpuPct",
                "max": 100.0
            },
            {
                "id": "card_latency",
                "component": "Card",
                "children": ["lat_label", "lat_desc"]
            },
            {
                "id": "lat_label",
                "component": "Text",
                "variant": "h2",
                "text": "P99 Frame: {/metrics/frameMs} ms"
            },
            {
                "id": "lat_desc",
                "component": "Text",
                "variant": "caption",
                "text": "Pre-Render Equation Gate: ACTIVE (WCAG 2.2 AA + Zero Overlap)"
            },
            {
                "id": "controls_card",
                "component": "Card",
                "children": ["ctrl_row"]
            },
            {
                "id": "ctrl_row",
                "component": "Row",
                "gap": 14.0,
                "align": "center",
                "children": ["approve_btn", "auto_heal_chk", "scale_slider"]
            },
            {
                "id": "approve_btn",
                "component": "Button",
                "label": "Approve Rollout ({/cluster/targetRev})",
                "action": "rollout.approve"
            },
            {
                "id": "auto_heal_chk",
                "component": "CheckBox",
                "label": "Enforce Equation Gate",
                "checkedPath": "/policy/gateEnabled"
            },
            {
                "id": "scale_slider",
                "component": "Slider",
                "label": "Replicas: {/metrics/replicas}",
                "valuePath": "/metrics/replicas",
                "min": 1.0,
                "max": 16.0
            }
        ]
    });
    (create, components)
}

#[test]
fn genui_01_agui_streaming_json_patch_partial_chunks_and_png_proof() {
    let (create, components) = sample_a2ui_create_and_components();

    // Assemble a real SSE AG-UI event stream with RUN_STARTED, STATE_SNAPSHOT, A2UI CUSTOM
    // events, and a live RFC 6902 STATE_DELTA JSON-Patch!
    let ev1 = json!({ "type": "RUN_STARTED", "threadId": "thr-42", "runId": "run-101" });
    let ev2 = json!({
        "type": "STATE_SNAPSHOT",
        "snapshot": {
            "cluster": { "name": "KAGE-Prod", "status": "INITIALIZING", "targetRev": "v2.0" },
            "metrics": { "gpuPct": 42, "frameMs": 4.1, "region": "us-east", "replicas": 4 },
            "policy": { "gateEnabled": true }
        }
    });
    let ev3 = json!({ "type": "CUSTOM", "name": "a2ui", "value": create });
    let ev4 = json!({ "type": "CUSTOM", "name": "a2ui", "value": components });
    let ev5 = json!({
        "type": "STATE_DELTA",
        "delta": [
            { "op": "replace", "path": "/cluster/status", "value": "VERIFIED LIVE" },
            { "op": "replace", "path": "/metrics/gpuPct", "value": 78 },
            { "op": "replace", "path": "/metrics/frameMs", "value": 2.4 },
            { "op": "replace", "path": "/metrics/replicas", "value": 12 }
        ]
    });
    let ev6 = json!({ "type": "RUN_FINISHED", "threadId": "thr-42", "runId": "run-101" });

    let full_sse = format!(
        "data: {}\n\ndata: {}\n\ndata: {}\n\ndata: {}\n\ndata: {}\n\ndata: {}\n\ndata: {{\"type\":\"STATE_DELTA\",\"delta\":[{{\"op\":\"re",
        ev1, ev2, ev3, ev4, ev5, ev6
    );

    // Feed in fragmented 37-byte chunks to prove true partial-stream tolerance!
    let mut session = AguiStreamSession::new();
    for chunk in full_sse.as_bytes().chunks(37) {
        let s = std::str::from_utf8(chunk).expect("ASCII test SSE");
        session.push_chunk(s).expect("partial chunk stream must never fail");
    }

    assert_eq!(session.events_processed, 6);
    assert!(!session.running);
    assert!(
        session.buffered_partial_bytes() > 0,
        "Truncated trailing LLM JSON token must remain safely buffered without crashing"
    );

    let surf = session
        .registry()
        .surface("agent-ops-1")
        .expect("A2UI surface must be materialized");
    assert_eq!(surf.data_model["cluster"]["status"], json!("VERIFIED LIVE"));
    assert_eq!(surf.data_model["metrics"]["gpuPct"], json!(78));
    assert_eq!(surf.data_model["metrics"]["replicas"], json!(12));

    // Pass surface through the Pre-Render Equation Verification Gate!
    let mut gate = GenUiVerificationGate::new();
    let (tree, layout, receipt) = match gate.verify_surface(surf, 840.0, 440.0) {
        VerificationGateResult::Approved { tree, layout, receipt, .. } => (tree, layout, receipt),
        VerificationGateResult::Rejected { feedback, .. } => {
            panic!("Valid GenUI surface was unexpectedly rejected:\n{}", feedback.repair_prompt);
        }
        VerificationGateResult::InvalidSurface(e) => panic!("Invalid surface: {e}"),
    };

    assert_eq!(receipt.surface_id, "agent-ops-1");
    assert_eq!(receipt.layout_sha256.len(), 64);
    assert!(receipt.a11y_node_count >= 12);

    // Regression guard: verify JSON-Pointer camelCase bindings (`valuePath` / `checkedPath`)
    // actually propagated live RFC 6902 patch values into Progress, CheckBox, and Slider widgets!
    let mut saw_progress = false;
    let mut saw_checkbox = false;
    let mut saw_slider = false;
    for node in tree.nodes.values() {
        match (&*node.key, &node.kind) {
            ("cpu_bar", vux_runtime::UiNodeKind::Progress { value, max }) => {
                assert!((*value - 78.0).abs() < 1e-6 && (*max - 100.0).abs() < 1e-6);
                saw_progress = true;
            }
            ("auto_heal_chk", vux_runtime::UiNodeKind::Checkbox { checked, .. }) => {
                assert!(*checked, "CheckBox checkedPath '/policy/gateEnabled' must be true");
                saw_checkbox = true;
            }
            ("scale_slider", vux_runtime::UiNodeKind::Slider { value, .. }) => {
                assert!((*value - 12.0).abs() < 1e-6, "Slider valuePath '/metrics/replicas' must be 12");
                saw_slider = true;
            }
            _ => {}
        }
    }
    assert!(saw_progress && saw_checkbox && saw_slider);

    // Render approved GenUI surface to PNG proof for direct visual inspection!
    let mut renderer = VelloVectorRenderer::new();
    let frame = renderer.render(&tree, &layout, 840, 440);
    let png_bytes = frame.to_png_bytes().expect("encode GenUI PNG proof");
    assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

    let proof_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("proofs")
        .join("v2");
    std::fs::create_dir_all(&proof_dir).expect("create proofs/v2");
    let png_path = proof_dir.join("genui_a2ui_surface.png");
    std::fs::write(&png_path, &png_bytes).expect("write genui_a2ui_surface.png");

    // Verify MCP Apps `ui://` resource descriptor & Draft 2020-12 JSON Schema
    let mcp = mcp_resource_for_surface("shadow-dojo", surf);
    assert_eq!(mcp.uri, "ui://shadow-dojo/agent-ops-1");
    assert_eq!(mcp.tool_meta.resource_uri, mcp.uri);
    assert!(mcp.capabilities.pre_render_equation_gate);
    assert!(mcp.capabilities.zero_arbitrary_html_js);

    let schema = export_a2ui_json_schema();
    assert_eq!(schema["$schema"], json!("https://json-schema.org/draft/2020-12/schema"));
    assert_eq!(schema["additionalProperties"], json!(false));
    let catalog = schema["$defs"]["component"]["properties"]["component"]["enum"]
        .as_array()
        .expect("catalog enum");
    assert!(catalog.iter().any(|v| v == "SplatView"));
    assert!(catalog.iter().any(|v| v == "ScrollView"));
    assert!(catalog.iter().any(|v| v == "Switch"));
    assert!(catalog.iter().any(|v| v == "Table"));
    assert!(catalog.iter().any(|v| v == "TreeView"));
    assert!(catalog.iter().any(|v| v == "Tabs"));
    assert!(catalog.iter().any(|v| v == "Select"));
    assert!(catalog.iter().any(|v| v == "Combobox"));
    assert_eq!(catalog.len(), 21);
}

#[test]
fn genui_02_verification_gate_rejects_bad_llm_uis_and_self_heals() {
    let mut session = AguiStreamSession::new();
    session
        .apply_a2ui_message(serde_json::from_value::<A2uiMessage>(json!({
            "type": "createSurface",
            "surfaceId": "bad-llm-ui",
            "rootId": "root"
        })).unwrap())
        .unwrap();

    // Hallucinated bad LLM UI containing ALL 3 classic GenUI failures simultaneously:
    // 1. Low contrast text ([38, 42, 54] on [22, 28, 42] -> ~1.18:1 < 4.5:1)
    // 2. Tiny 14x14px interactive button (< 24x24px WCAG 2.2 SC 2.5.8)
    // 3. Negative-margin overlapping sibling cards
    session
        .apply_a2ui_message(serde_json::from_value::<A2uiMessage>(json!({
            "type": "updateComponents",
            "surfaceId": "bad-llm-ui",
            "components": [
                { "id": "root", "component": "Column", "gap": 8.0, "children": ["card_a", "card_b"] },
                { "id": "card_a", "component": "Card", "children": ["bad_contrast_txt", "tiny_btn"] },
                {
                    "id": "bad_contrast_txt",
                    "component": "Text",
                    "text": "Unreadable low-contrast hallucinated text",
                    "color": [38, 42, 54, 255]
                },
                {
                    "id": "tiny_btn",
                    "component": "Button",
                    "label": "X",
                    "action": "close",
                    "width": 14.0,
                    "height": 14.0
                },
                {
                    "id": "card_b",
                    "component": "Card",
                    "layout": { "margin": [-48.0, 0.0, 0.0, 0.0] },
                    "children": ["ok_txt"]
                },
                { "id": "ok_txt", "component": "Text", "text": "Overlapping card B" }
            ]
        })).unwrap())
        .unwrap();

    let mut gate = GenUiVerificationGate::new();
    let surf = session.registry().surface("bad-llm-ui").unwrap();
    match gate.verify_surface(surf, 640.0, 400.0) {
        VerificationGateResult::Rejected { audit, feedback } => {
            assert!(!audit.passed);
            let kinds: Vec<UxViolationKind> = audit.violations.iter().map(|v| v.kind).collect();
            assert!(
                kinds.contains(&UxViolationKind::ContrastBelowWcagAa),
                "Must detect WCAG contrast violation: {kinds:?}"
            );
            assert!(
                kinds.contains(&UxViolationKind::TouchTargetBelow24px),
                "Must detect < 24x24px button violation: {kinds:?}"
            );
            assert!(
                kinds.contains(&UxViolationKind::SiblingOverlap),
                "Must detect sibling overlap violation: {kinds:?}"
            );
            assert!(feedback.repair_prompt.contains("bad_contrast_txt"));
            assert!(feedback.repair_prompt.contains("tiny_btn"));
            assert!(feedback.repair_prompt.contains("card_a"));
        }
        VerificationGateResult::Approved { .. } => {
            panic!("Verification Gate MUST REJECT low-contrast, 14x14px, overlapping LLM UI!");
        }
        VerificationGateResult::InvalidSurface(e) => panic!("Unexpected error: {e}"),
    }

    // Apply self-healing LLM A2UI patch fixing the exact 3 failing components -> MUST APPROVE!
    session
        .apply_a2ui_message(serde_json::from_value::<A2uiMessage>(json!({
            "type": "updateComponents",
            "surfaceId": "bad-llm-ui",
            "components": [
                {
                    "id": "bad_contrast_txt",
                    "component": "Text",
                    "text": "High-contrast self-healed text",
                    "color": [244, 248, 255, 255]
                },
                {
                    "id": "tiny_btn",
                    "component": "Button",
                    "label": "Close",
                    "action": "close",
                    "width": 88.0,
                    "height": 36.0
                },
                {
                    "id": "card_b",
                    "component": "Card",
                    "layout": { "margin": [0.0, 0.0, 0.0, 0.0] },
                    "children": ["ok_txt"]
                }
            ]
        })).unwrap())
        .unwrap();

    let healed = session.registry().surface("bad-llm-ui").unwrap();
    match gate.verify_surface(healed, 640.0, 400.0) {
        VerificationGateResult::Approved { audit, .. } => assert!(audit.passed),
        VerificationGateResult::Rejected { feedback, .. } => {
            panic!("Self-healed surface must pass gate:\n{}", feedback.repair_prompt);
        }
        VerificationGateResult::InvalidSurface(e) => panic!("Unexpected error: {e}"),
    }
}

#[test]
fn genui_03_rfc6902_patch_atomicity_and_cycle_protection() {
    // 1. Atomic rollback when an RFC 6902 `test` op fails partway through a patch
    let mut doc = json!({ "items": ["a", "b"], "count": 2 });
    let err = apply_json_patch(
        &mut doc,
        &[
            JsonPatchOp::Add {
                path: "/items/-".into(),
                value: json!("c"),
            },
            JsonPatchOp::Test {
                path: "/count".into(),
                value: json!(999),
            },
        ],
    );
    assert!(err.is_err());
    assert_eq!(
        doc,
        json!({ "items": ["a", "b"], "count": 2 }),
        "Failed RFC 6902 patch MUST roll back atomically!"
    );

    // 2. Cyclic component graph protection (`a -> b -> a`)
    let mut session = AguiStreamSession::new();
    session
        .apply_a2ui_message(serde_json::from_value::<A2uiMessage>(json!({
            "type": "createSurface",
            "surfaceId": "cyclic",
            "rootId": "a"
        })).unwrap())
        .unwrap();
    session
        .apply_a2ui_message(serde_json::from_value::<A2uiMessage>(json!({
            "type": "updateComponents",
            "surfaceId": "cyclic",
            "components": [
                { "id": "a", "component": "Column", "children": ["b"] },
                { "id": "b", "component": "Column", "children": ["a"] }
            ]
        })).unwrap())
        .unwrap();
    let surf = session.registry().surface("cyclic").unwrap();
    assert!(matches!(
        surf.to_ui_tree(),
        Err(A2uiError::CyclicComponentGraph { .. })
    ));
}

#[test]
fn adv_round1_a2ui_dag_bomb_bounds_atomicity_and_utf8_textfield() {
    use vux_genui::A2uiSurfaceRegistry;

    // 1. DAG bomb rejection (shared component referenced twice -> DuplicateComponentReference)
    let mut reg = A2uiSurfaceRegistry::new();
    let dag_json = json!({
        "version": "1.0",
        "messages": [
            { "type": "createSurface", "surfaceId": "dag", "rootId": "n0" },
            {
                "type": "updateComponents",
                "surfaceId": "dag",
                "components": [
                    { "id": "n0", "component": "Column", "children": ["n1", "n1"] },
                    { "id": "n1", "component": "Text", "text": "Leaf" }
                ]
            }
        ]
    });
    reg.apply_json(&dag_json.to_string()).unwrap();
    assert!(matches!(
        reg.surface("dag").unwrap().to_ui_tree(),
        Err(A2uiError::DuplicateComponentReference { .. })
    ));

    // 2. Missing child reference -> UnknownComponent
    reg.apply_json(&json!({
        "version": "1.0",
        "messages": [
            { "type": "createSurface", "surfaceId": "missing_child", "rootId": "r" },
            { "type": "updateComponents", "surfaceId": "missing_child", "components": [
                { "id": "r", "component": "Column", "children": ["does_not_exist"] }
            ]}
        ]
    }).to_string()).unwrap();
    assert!(matches!(
        reg.surface("missing_child").unwrap().to_ui_tree(),
        Err(A2uiError::UnknownComponent { .. })
    ));

    // 3. Invalid Slider (min >= max), Progress (max <= 0), Grid (columns == 0), multiple open modals
    for bad_comp in [
        json!({ "id": "bad", "component": "Slider", "label": "S", "min": 100.0, "max": 0.0, "value": 50.0 }),
        json!({ "id": "bad", "component": "Progress", "max": 0.0, "value": 10.0 }),
        json!({ "id": "bad", "component": "Grid", "columns": 0, "children": [] }),
        json!({ "id": "bad", "component": "Button", "label": "Big", "action": "x", "width": 200000.0 }),
    ] {
        let mut r = A2uiSurfaceRegistry::new();
        r.apply_json(&json!({
            "version": "1.0",
            "messages": [
                { "type": "createSurface", "surfaceId": "s", "rootId": "bad" },
                { "type": "updateComponents", "surfaceId": "s", "components": [bad_comp] }
            ]
        }).to_string()).unwrap();
        assert!(
            matches!(r.surface("s").unwrap().to_ui_tree(), Err(A2uiError::InvalidComponentProperty { .. })),
            "invalid numeric/catalog prop must be rejected"
        );
    }

    // 4. Multibyte UTF-8 TextField caret uses char count (NOT byte length!) + O(N) unclosed `{/`
    let mut utf8_reg = A2uiSurfaceRegistry::new();
    let unclosed = "{/foo".repeat(5_000);
    utf8_reg.apply_json(&json!({
        "version": "1.0",
        "messages": [
            { "type": "createSurface", "surfaceId": "u", "rootId": "r" },
            { "type": "updateComponents", "surfaceId": "u", "components": [
                { "id": "r", "component": "Column", "children": ["tf", "t_big"] },
                { "id": "tf", "component": "TextField", "value": "héllo🚀", "placeholder": "Input" },
                { "id": "t_big", "component": "Text", "text": unclosed }
            ]}
        ]
    }).to_string()).unwrap();
    let tree = utf8_reg.surface("u").unwrap().to_ui_tree().unwrap();
    let tf_node = tree.nodes.values().find(|n| n.key == "tf").unwrap();
    if let vux_runtime::UiNodeKind::Input { value, caret, .. } = &tf_node.kind {
        assert_eq!(value, "héllo🚀");
        assert_eq!(*caret, 6, "caret must be char count (6), not UTF-8 byte len (10)");
    } else {
        panic!("expected Input");
    }
    let big_node = tree.nodes.values().find(|n| n.key == "t_big").unwrap();
    if let vux_runtime::UiNodeKind::Text { content } = &big_node.kind {
        assert!(content.len() <= 16_384);
    }

    // 5. Atomic apply_json rollback + wrong version + callRendererFunction surface check + deleteSurface purge
    let mut atom_reg = A2uiSurfaceRegistry::new();
    assert!(atom_reg.apply_json(&json!({
        "version": "2.0",
        "messages": [{ "type": "createSurface", "surfaceId": "a", "rootId": "r" }]
    }).to_string()).is_err());
    assert!(atom_reg.apply_json(&json!({
        "version": "1.0",
        "messages": [
            { "type": "createSurface", "surfaceId": "a", "rootId": "r" },
            { "type": "callRendererFunction", "surfaceId": "ghost", "callId": "1", "functionName": "toast" }
        ]
    }).to_string()).is_err());
    assert!(atom_reg.surface("a").is_none(), "atomic apply_json MUST roll back surface 'a' on message 2 failure!");

    atom_reg.apply_json(&json!({
        "version": "1.0",
        "messages": [
            { "type": "createSurface", "surfaceId": "a", "rootId": "r" },
            { "type": "callRendererFunction", "surfaceId": "a", "callId": "1", "functionName": "toast" }
        ]
    }).to_string()).unwrap();
    assert_eq!(atom_reg.pending_renderer_calls.len(), 1);
    // Recreating surface preserves monotonic revision
    atom_reg.apply_json(&json!({
        "version": "1.0",
        "messages": [{ "type": "createSurface", "surfaceId": "a", "rootId": "r" }]
    }).to_string()).unwrap();
    assert_eq!(atom_reg.surface("a").unwrap().revision, 2);
    // Deleting surface purges queued renderer calls for that surface
    atom_reg.apply_json(&json!({
        "version": "1.0",
        "messages": [{ "type": "deleteSurface", "surfaceId": "a" }]
    }).to_string()).unwrap();
    assert!(atom_reg.pending_renderer_calls.is_empty());
}

#[test]
fn adv_round1_strict_rfc6901_and_rfc6902_conformance() {
    use vux_genui::resolve_json_pointer;

    let doc = json!({
        "": "empty_key_val",
        "a/b": "slash_key",
        "m~n": "tilde_key",
        "~1": "tilde_one_key",
        "arr": ["x", "y", "z"]
    });
    // RFC 6901: "" is root; "/" is empty-string key ""
    assert_eq!(resolve_json_pointer(&doc, ""), Some(&doc));
    assert_eq!(resolve_json_pointer(&doc, "/"), Some(&json!("empty_key_val")));
    assert_eq!(resolve_json_pointer(&doc, "/a~1b"), Some(&json!("slash_key")));
    assert_eq!(resolve_json_pointer(&doc, "/m~0n"), Some(&json!("tilde_key")));
    assert_eq!(resolve_json_pointer(&doc, "/~01"), Some(&json!("tilde_one_key")));
    // Reject invalid escapes, missing leading '/', leading zero / '+' array indices
    assert_eq!(resolve_json_pointer(&doc, "arr/0"), None);
    assert_eq!(resolve_json_pointer(&doc, "/arr/01"), None);
    assert_eq!(resolve_json_pointer(&doc, "/arr/+0"), None);
    assert_eq!(resolve_json_pointer(&doc, "/~2"), None);
    assert_eq!(resolve_json_pointer(&doc, "/bad~"), None);

    // RFC 6902: add INSERTS into array (shifts right!), never overwrites
    let mut target = json!({ "arr": [1, 3], "a": { "b": 1 } });
    apply_json_patch(
        &mut target,
        &[JsonPatchOp::Add {
            path: "/arr/1".into(),
            value: json!(2),
        }],
    )
    .unwrap();
    assert_eq!(target["arr"], json!([1, 2, 3]));

    // RFC 6902: add MUST NOT auto-vivify missing intermediate parents
    assert!(apply_json_patch(
        &mut target,
        &[JsonPatchOp::Add {
            path: "/missing/child".into(),
            value: json!(1),
        }],
    )
    .is_err());

    // RFC 6902: replace rejects "-" on arrays
    assert!(apply_json_patch(
        &mut target,
        &[JsonPatchOp::Replace {
            path: "/arr/-".into(),
            value: json!(9),
        }],
    )
    .is_err());

    // RFC 6902: move cannot move a location into its own child; self-move is valid no-op
    assert!(apply_json_patch(
        &mut target,
        &[JsonPatchOp::Move {
            from: "/a".into(),
            path: "/a/nested".into(),
        }],
    )
    .is_err());
    apply_json_patch(
        &mut target,
        &[JsonPatchOp::Move {
            from: "/a".into(),
            path: "/a".into(),
        }],
    )
    .unwrap();

    // RFC 6902 §4.6: numeric equality 1 == 1.0 in `test`
    apply_json_patch(
        &mut target,
        &[JsonPatchOp::Test {
            path: "/a/b".into(),
            value: json!(1.0),
        }],
    )
    .unwrap();
}

#[test]
fn adv_round1_multiline_sse_surface_delta_gate_a11y_and_mcp_schema() {
    // 1. Multi-line WHATWG SSE with CRLF + id/retry/comment + CUSTOM A2uiEnvelope + surface-scoped STATE_DELTA
    let mut session = AguiStreamSession::new();
    let sse = concat!(
        ": heartbeat comment\r\n",
        "id: 1\r\n",
        "retry: 1000\r\n",
        "data: {\"type\":\"STATE_SNAPSHOT\",\r\n",
        "data: \"snapshot\":{\"title\":\"Hydrated\",\"n\":1}}\r\n\r\n",
        "data: {\"type\":\"CUSTOM\",\"name\":\"a2ui\",\"value\":{\"version\":\"1.0\",\"messages\":[",
        "{\"type\":\"createSurface\",\"surfaceId\":\"s1\",\"rootId\":\"r\"},",
        "{\"type\":\"updateComponents\",\"surfaceId\":\"s1\",\"components\":[",
        "{\"id\":\"r\",\"component\":\"Column\",\"children\":[\"b_empty\"]},",
        "{\"id\":\"b_empty\",\"component\":\"Button\",\"label\":\"\",\"action\":\"noop\"}",
        "]}]}}\r\n\r\n",
        "data: {\"type\":\"STATE_DELTA\",\"surfaceId\":\"s1\",\"delta\":[{\"op\":\"replace\",\"path\":\"/n\",\"value\":42}]}\r\n\r\n"
    );
    let n = session.push_chunk(sse).expect("multi-line SSE parse");
    assert_eq!(n, 3);
    let surf = session.registry().surface("s1").expect("s1 created via A2uiEnvelope");
    // Envelope surface hydrated from shared_state AND surface-scoped delta patched ONLY s1!
    assert_eq!(surf.data_model["title"], json!("Hydrated"));
    assert_eq!(surf.data_model["n"], json!(42));
    assert_eq!(session.shared_state["n"], json!(1), "surface-scoped delta must NOT mutate global shared_state");

    // 2. Gate rejects invalid viewport (NaN / <=0) AND unlabelled interactive button (MissingAccessibleName!)
    let mut gate = GenUiVerificationGate::new();
    assert!(matches!(
        gate.verify_surface(surf, f32::NAN, 400.0),
        VerificationGateResult::InvalidSurface(_)
    ));
    match gate.verify_surface(surf, 640.0, 400.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback
                    .directives
                    .iter()
                    .any(|d| d.violation_kind == "MissingAccessibleName" && d.component_id == "b_empty"),
                "Empty Button label must trigger MissingAccessibleName, got {:?}",
                feedback.directives
            );
        }
        _ => panic!("Unlabelled interactive button MUST be rejected by Verification Gate!"),
    }

    // 3. MCP resource URI percent-encoding prevents collision + no contradictory text/html MIME
    let mut surf_slash = surf.clone();
    surf_slash.surface_id = "foo/bar".into();
    let mut surf_dash = surf.clone();
    surf_dash.surface_id = "foobar".into();
    let r1 = mcp_resource_for_surface("ns", &surf_slash);
    let r2 = mcp_resource_for_surface("ns", &surf_dash);
    assert_ne!(r1.uri, r2.uri);
    assert_eq!(r1.uri, "ui://ns/foo%2Fbar");
    assert_eq!(
        r1.capabilities.supported_mime_types,
        vec!["application/a2ui+json", "application/vnd.vectorux.a2ui+json"]
    );

    // 4. Schema covers ALL 6 message variants & ALL 21 component oneOf branches (incl. ScrollView, Switch, SplatView, Table, TreeView, Tabs, Select, Combobox) with additionalProperties: false
    let schema = export_a2ui_json_schema();
    assert_eq!(schema["properties"]["messages"]["items"]["oneOf"].as_array().unwrap().len(), 6);
    let comp_enum = schema["$defs"]["component"]["properties"]["component"]["enum"]
        .as_array()
        .unwrap();
    assert!(comp_enum.iter().any(|v| v == "SplatView"));
    assert!(comp_enum.iter().any(|v| v == "ScrollView"));
    assert!(comp_enum.iter().any(|v| v == "Switch"));
    assert!(comp_enum.iter().any(|v| v == "Table"));
    assert!(comp_enum.iter().any(|v| v == "TreeView"));
    assert!(comp_enum.iter().any(|v| v == "Tabs"));
    assert!(comp_enum.iter().any(|v| v == "Select"));
    assert!(comp_enum.iter().any(|v| v == "Combobox"));
    let one_of = schema["$defs"]["component"]["oneOf"].as_array().unwrap();
    assert_eq!(one_of.len(), 21);
    assert!(one_of.iter().all(|b| b["additionalProperties"] == json!(false)));
}

#[test]
fn adv_round2_batch_c_dos_sse_utf8_precision_state_and_gate_hardening() {
    // 1. CRITICAL #1: RFC 6902 exponential `copy` bomb MUST fail cleanly without OOM!
    let mut bomb_target = json!({ "a": [1, 2, 3, 4, 5, 6, 7, 8] });
    let mut bomb_ops = Vec::new();
    for i in 0..32 {
        bomb_ops.push(JsonPatchOp::Copy {
            from: "/a".into(),
            path: "/a/-".into(),
        });
        let _ = i;
    }
    assert!(
        apply_json_patch(&mut bomb_target, &bomb_ops).is_err(),
        "Exponential 2^32 RFC 6902 copy bomb must be rejected before cloning"
    );
    assert_eq!(bomb_target["a"].as_array().unwrap().len(), 8, "Atomic rollback must keep original state");

    // 2. CRITICAL #2: `sse_data_lines` byte + line count DoS cap
    let mut dos_sess = AguiStreamSession::new();
    let big_line = format!("data: {}\n", "x".repeat(512 * 1024));
    let mut hit_err = false;
    for _ in 0..16 {
        if dos_sess.push_chunk(&big_line).is_err() {
            hit_err = true;
            break;
        }
    }
    assert!(hit_err, "Accumulated sse_data_lines > 4 MiB must fail closed");

    // 3. HIGH #3: Deep JSON pointer (> 64 segments) rejected cleanly
    let deep_ptr = "/a".repeat(80);
    assert_eq!(vux_genui::resolve_json_pointer(&json!({}), &deep_ptr), None);

    // 4. HIGH #4 & #5 & MED #11/#12: Split multi-byte UTF-8 SSE bytes + BOM + bare `data` + unknown field + EOF `\r`
    let mut bs = AguiStreamSession::new();
    let ev_str = "\u{FEFF}unknownfield: ignored\ndata: {\"type\":\"TEXT_MESSAGE_CONTENT\",\"messageId\":\"m1\",\ndata\ndata: \"delta\":\"héllo🚀\"}\r";
    let ev_bytes = ev_str.as_bytes();
    // Feed in 2-byte chunks splitting multi-byte UTF-8 BOM, 'é', and '🚀' right across chunk boundaries!
    for chunk in ev_bytes.chunks(2) {
        let _ = bs.push_sse_bytes(chunk).expect("byte chunk ok");
    }
    let flushed = bs.finish_stream().expect("EOF flush handles trailing \\r and unterminated event");
    assert_eq!(flushed, 1);
    assert_eq!(bs.transcript, "héllo🚀");

    // 5. HIGH #6: 64-bit integer vs f64 precision in RFC 6902 `test` (2^53+1 != 2^53 as f64)
    let mut prec = json!({ "big": 9007199254740993i64 });
    assert!(
        apply_json_patch(
            &mut prec,
            &[JsonPatchOp::Test {
                path: "/big".into(),
                value: json!(9007199254740992.0_f64),
            }],
        )
        .is_err(),
        "9007199254740993i64 must NOT equal 9007199254740992.0f64 in RFC 6902 test"
    );

    // 6. HIGH #7: Unknown surface StateSnapshot returns Err; detached surface preserves custom keys on global delta
    let mut s = AguiStreamSession::new();
    assert!(
        s.apply_event(AguiEvent::StateSnapshot {
            surface_id: Some("missing".into()),
            snapshot: json!({"k": 1}),
        })
        .is_err(),
        "Surface-scoped StateSnapshot on unknown surface must return Err(UnknownSurface)"
    );
    s.apply_event(AguiEvent::StateSnapshot {
        surface_id: None,
        snapshot: json!({"g": 1}),
    })
    .unwrap();
    s.apply_event(AguiEvent::Custom {
        name: "a2ui".into(),
        value: json!({
            "version": "1.0",
            "messages": [
                { "type": "createSurface", "surfaceId": "s_keep", "rootId": "r" },
                { "type": "updateDataModel", "surfaceId": "s_keep", "path": "/local", "value": "mine" }
            ]
        }),
    })
    .unwrap();
    // CreateSurface hydrated `g: 1` BEFORE UpdateDataModel wrote `local: "mine"`!
    assert_eq!(s.registry().surface("s_keep").unwrap().data_model["g"], json!(1));
    assert_eq!(s.registry().surface("s_keep").unwrap().data_model["local"], json!("mine"));
    // Subsequent global delta MUST NOT clobber detached surface `s_keep`!
    s.apply_event(AguiEvent::StateDelta {
        surface_id: None,
        delta: vec![JsonPatchOp::Replace {
            path: "/g".into(),
            value: json!(99),
        }],
    })
    .unwrap();
    assert_eq!(s.registry().surface("s_keep").unwrap().data_model["local"], json!("mine"));

    // 7. HIGH #8, #9, #10 & MED #14/#15/#16/#17:
    // - Open modal cannot hide background unlabelled button from Verification Gate!
    // - TextField with value="typed" and empty placeholder MUST trigger MissingAccessibleName!
    // - Invisible root triggers AccessKitTreeEmpty!
    // - Empty Button.action rejected!
    // - "." / ".." URI segments escaped to %2E / %2E%2E!
    let mut g_reg = A2uiSurfaceRegistry::new();
    g_reg
        .apply_json(
            &json!({
                "version": "1.0",
                "messages": [
                    { "type": "createSurface", "surfaceId": "m_gate", "rootId": "r" },
                    { "type": "updateComponents", "surfaceId": "m_gate", "components": [
                        { "id": "r", "component": "Column", "children": ["bg_bad", "tf_noname", "dlg"] },
                        { "id": "bg_bad", "component": "Button", "label": "", "action": "go" },
                        { "id": "tf_noname", "component": "TextField", "value": "user typed text", "placeholder": "" },
                        { "id": "dlg", "component": "Modal", "title": "Confirm", "open": true, "children": ["ok"] },
                        { "id": "ok", "component": "Button", "label": "OK", "action": "confirm" }
                    ]}
                ]
            })
            .to_string(),
        )
        .unwrap();
    let mut gate = GenUiVerificationGate::new();
    match gate.verify_surface(g_reg.surface("m_gate").unwrap(), 640.0, 480.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(
                feedback.directives.iter().any(|d| d.component_id == "bg_bad" && d.violation_kind == "MissingAccessibleName"),
                "Open modal must NOT hide background unlabelled button from Gate"
            );
            assert!(
                feedback.directives.iter().any(|d| d.component_id == "tf_noname" && d.violation_kind == "MissingAccessibleName"),
                "TextField.value must NOT satisfy accessible name requirement"
            );
        }
        _ => panic!("Expected Gate rejection for modal-hidden unlabelled button & unlabelled TextField"),
    }

    // Invisible root -> AccessKitTreeEmpty
    let mut inv_surf = g_reg.surface("m_gate").unwrap().clone();
    inv_surf.components.get_mut("r").unwrap().visible = false;
    match gate.verify_surface(&inv_surf, 640.0, 480.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(feedback.directives.iter().any(|d| d.violation_kind == "AccessKitTreeEmpty"));
        }
        _ => panic!("Invisible root surface must fail with AccessKitTreeEmpty"),
    }

    // Dot-segment URI escaping
    let mut dot_surf = g_reg.surface("m_gate").unwrap().clone();
    dot_surf.surface_id = "..".into();
    assert_eq!(mcp_resource_for_surface(".", &dot_surf).uri, "ui://%2E/%2E%2E");
}

#[test]
fn round3_adversarial_genui_regressions() {
    use serde_json::json;
    use vux_genui::A2uiTextValue;
    use vux_genui::a2ui::{MAX_JSON_VALUE_BYTES, MAX_RESOLVED_TEXT_BYTES};
    use vux_genui::agui::{MAX_PENDING_BUF_BYTES, MAX_TRANSCRIPT_BYTES};

    // 1. CRITICAL: String byte-amplification copy bomb MUST be rejected BEFORE cloning!
    let big_str = "A".repeat(1_500_000);
    let mut bomb_state = json!({ "b": [big_str.clone()] });
    let bomb_ops: Vec<JsonPatchOp> = (0..14)
        .map(|_| JsonPatchOp::Copy {
            from: "/b".into(),
            path: "/b/-".into(),
        })
        .collect();
    let err = apply_json_patch(&mut bomb_state, &bomb_ops)
        .expect_err("2^14 copy bomb of 1.5 MiB string must reject via MAX_JSON_VALUE_BYTES");
    assert!(err.to_string().contains("MAX_JSON_VALUE_BYTES"), "got: {err}");
    assert_eq!(bomb_state["b"].as_array().unwrap().len(), 1, "state must roll back atomically");

    // 2. HIGH: Copy overwriting an existing key MUST subtract replaced budget (no node/byte leak!)
    let mut overwrite_state = json!({ "src": big_str.clone(), "dst": "" });
    let overwrite_ops: Vec<JsonPatchOp> = (0..20)
        .map(|_| JsonPatchOp::Copy {
            from: "/src".into(),
            path: "/dst".into(),
        })
        .collect();
    apply_json_patch(&mut overwrite_state, &overwrite_ops)
        .expect("20x copy overwriting /dst must stay within 3 MiB < 4 MiB without leaking budget");
    assert_eq!(overwrite_state["dst"].as_str().unwrap().len(), 1_500_000);

    // 3. HIGH: UpdateDataModel enforces MAX_JSON_VALUE_BYTES & depth budget atomically
    let mut reg = A2uiSurfaceRegistry::new();
    reg.apply_json(
        &json!({
            "version": "1.0",
            "messages": [{ "type": "createSurface", "surfaceId": "dm_cap", "rootId": "r" }]
        })
        .to_string(),
    )
    .unwrap();
    let huge_dm = "X".repeat(MAX_JSON_VALUE_BYTES + 1024);
    let dm_err = reg
        .apply_message(A2uiMessage::UpdateDataModel {
            surface_id: "dm_cap".into(),
            path: "/huge".into(),
            value: json!(huge_dm),
        })
        .expect_err("UpdateDataModel exceeding MAX_JSON_VALUE_BYTES must be rejected");
    assert!(matches!(dm_err, A2uiError::ResourceLimitExceeded(_)));
    assert!(reg.surface("dm_cap").unwrap().data_model.get("huge").is_none());

    // 4. HIGH: SSE single 2.5 MiB event MUST NOT be double-counted against MAX_PENDING_BUF_BYTES (4 MiB)!
    let mut s = AguiStreamSession::new();
    let large_payload = format!(
        "data: {{\"type\":\"TEXT_MESSAGE_CONTENT\",\"messageId\":\"m1\",\"delta\":\"{}\"}}\n\n",
        "z".repeat(2_500_000)
    );
    assert!(large_payload.len() < MAX_PENDING_BUF_BYTES);
    let applied = s
        .push_chunk(&large_payload)
        .expect("2.5 MiB single SSE event must not fail due to pending_line_buf double counting");
    assert_eq!(applied, 1);
    assert!(s.transcript_truncated);
    assert_eq!(s.transcript.len(), MAX_TRANSCRIPT_BYTES);

    // 5. MED: Monotonic truncation on TextMessageContent & ToolCallArgs (no post-truncation splicing!)
    let mut s_trunc = AguiStreamSession::new();
    // Fill to MAX_TRANSCRIPT_BYTES - 1 bytes, then send a 4-byte emoji (triggers truncation at boundary)
    s_trunc
        .apply_event(AguiEvent::TextMessageContent {
            message_id: "m1".into(),
            delta: "a".repeat(MAX_TRANSCRIPT_BYTES - 1),
        })
        .unwrap();
    s_trunc
        .apply_event(AguiEvent::TextMessageContent {
            message_id: "m1".into(),
            delta: "🔥".into(),
        })
        .unwrap();
    assert!(s_trunc.transcript_truncated);
    let len_after_trunc = s_trunc.transcript.len();
    assert_eq!(len_after_trunc, MAX_TRANSCRIPT_BYTES - 1);
    s_trunc
        .apply_event(AguiEvent::TextMessageContent {
            message_id: "m1".into(),
            delta: "!".into(),
        })
        .unwrap();
    assert_eq!(
        s_trunc.transcript.len(),
        len_after_trunc,
        "Subsequent 1-byte delta must NOT splice after transcript_truncated = true"
    );

    s_trunc
        .apply_event(AguiEvent::ToolCallStart {
            tool_call_id: "tc1".into(),
            tool_call_name: "run".into(),
        })
        .unwrap();
    s_trunc
        .apply_event(AguiEvent::ToolCallArgs {
            tool_call_id: "tc1".into(),
            delta: "{".to_string() + &"a".repeat(65_530),
        })
        .unwrap();
    s_trunc
        .apply_event(AguiEvent::ToolCallArgs {
            tool_call_id: "tc1".into(),
            delta: "oversized_middle_segment".into(),
        })
        .unwrap();
    assert!(s_trunc.tool_calls["tc1"].args_truncated);
    let tc_len = s_trunc.tool_calls["tc1"].args_buf.len();
    s_trunc
        .apply_event(AguiEvent::ToolCallArgs {
            tool_call_id: "tc1".into(),
            delta: "}".into(),
        })
        .unwrap();
    assert_eq!(
        s_trunc.tool_calls["tc1"].args_buf.len(),
        tc_len,
        "Subsequent tiny arg delta must NOT splice onto truncated ToolCallArgs"
    );

    // 6. HIGH/MED: Oversized SSE clears poisoned sse_data_lines & NDJSON survives Event 1 flush error
    let mut s_err = AguiStreamSession::new();
    // Trigger an SSE flush error (unknown surfaceId) followed immediately by a valid NDJSON event!
    let bad_sse_then_ndjson = concat!(
        "data: {\"type\":\"STATE_SNAPSHOT\",\"surfaceId\":\"missing\",\"snapshot\":{}}\n",
        "{\"type\":\"RUN_STARTED\",\"threadId\":\"t1\",\"runId\":\"r1\"}\n"
    );
    assert!(s_err.push_chunk(bad_sse_then_ndjson).is_err());
    // Event 2 (NDJSON) MUST still be buffered in pending_line_buf and apply on next call!
    assert_eq!(s_err.finish_stream().unwrap(), 1);
    assert!(s_err.running);
    assert_eq!(s_err.active_run_id.as_deref(), Some("r1"));

    // Empty initial chunk must NOT disable BOM stripping, and trailing '\r' + incomplete UTF-8 EOF must flush!
    let mut s_bom = AguiStreamSession::new();
    assert_eq!(s_bom.push_chunk("").unwrap(), 0);
    let mut bom_bytes = Vec::new();
    bom_bytes.extend_from_slice("\u{FEFF}data: {\"type\":\"RUN_STARTED\",\"threadId\":\"tb\",\"runId\":\"rb\"}\r".as_bytes());
    bom_bytes.push(0xE2); // truncated 3-byte UTF-8 lead byte at EOF
    assert_eq!(s_bom.push_sse_bytes(&bom_bytes).unwrap(), 0);
    assert_eq!(s_bom.finish_stream().unwrap(), 1);
    assert_eq!(s_bom.active_run_id.as_deref(), Some("rb"));

    // 7. MED: Bounded JSON display on large nested object + ancestor visibility & root_id=="root"
    let big_obj = json!({ "arr": vec!["0123456789abcdef"; 4096] });
    let resolved = A2uiTextValue::Bound { path: "/arr".into() }.resolve(&big_obj);
    assert_eq!(resolved.len(), MAX_RESOLVED_TEXT_BYTES);

    let mut vis_reg = A2uiSurfaceRegistry::new();
    vis_reg
        .apply_json(
            &json!({
                "version": "1.0",
                "messages": [
                    { "type": "createSurface", "surfaceId": "vis", "rootId": "root" },
                    { "type": "updateComponents", "surfaceId": "vis", "components": [
                        { "id": "root", "component": "Column", "children": ["ok_btn", "hidden_box", "closed_dlg", "open_dlg"] },
                        { "id": "ok_btn", "component": "Button", "label": "Continue", "action": "go" },
                        { "id": "hidden_box", "component": "Column", "visible": false, "children": ["hidden_modal", "hidden_unlabelled"] },
                        { "id": "hidden_modal", "component": "Modal", "title": "Hidden", "open": true, "children": [] },
                        { "id": "hidden_unlabelled", "component": "Button", "label": "", "action": "noop" },
                        { "id": "closed_dlg", "component": "Modal", "title": "Closed", "open": false, "children": ["closed_unlabelled"] },
                        { "id": "closed_unlabelled", "component": "Button", "label": "", "action": "noop" },
                        { "id": "open_dlg", "component": "Modal", "title": "Active Dialog", "open": true, "children": ["dlg_ok"] },
                        { "id": "dlg_ok", "component": "Button", "label": "Accept", "action": "accept" }
                    ]}
                ]
            })
            .to_string(),
        )
        .unwrap();
    let mut gate = GenUiVerificationGate::new();
    // Surface has open_dlg (visible) + hidden_modal (inside visible:false) + unlabelled buttons ONLY in inert subtrees -> MUST APPROVE!
    match gate.verify_surface(vis_reg.surface("vis").unwrap(), 800.0, 600.0) {
        VerificationGateResult::Approved { .. } => {}
        VerificationGateResult::Rejected { feedback, .. } => {
            panic!("Inert closed modal / invisible ancestor must NOT cause false rejection: {feedback:?}")
        }
        VerificationGateResult::InvalidSurface(e) => {
            panic!("Hidden modal inside visible:false ancestor must NOT fail lowering: {e}")
        }
    }
    // Now mark root_id == "root" invisible -> MUST NOT collide with synthetic tree.root ("root") and MUST fail AccessKitTreeEmpty!
    let mut inv_root = vis_reg.surface("vis").unwrap().clone();
    inv_root.components.get_mut("root").unwrap().visible = false;
    match gate.verify_surface(&inv_root, 800.0, 600.0) {
        VerificationGateResult::Rejected { feedback, .. } => {
            assert!(feedback.directives.iter().any(|d| d.violation_kind == "AccessKitTreeEmpty"));
        }
        VerificationGateResult::Approved { .. } => {
            panic!("Invisible root_id='root' must fail AccessKitTreeEmpty")
        }
        VerificationGateResult::InvalidSurface(e) => {
            panic!("Invisible root_id='root' must fail AccessKitTreeEmpty, not InvalidSurface: {e}")
        }
    }

    // 8. Round 4: finish_stream() drains multi-line surviving SSE & NDJSON events after mid-chunk error
    {
        let mut s_sse = AguiStreamSession::new();
        let chunk_sse = concat!(
            "data: {\"type\":\"STATE_DELTA\",\"delta\":[{\"op\":\"remove\",\"path\":\"/missing\"}]}\n\n",
            "event: msg\n",
            "data: {\"type\":\"RUN_STARTED\",\"threadId\":\"t1\",\"runId\":\"r_sse\"}\n\n",
        );
        assert!(s_sse.push_chunk(chunk_sse).is_err());
        assert_eq!(s_sse.finish_stream().unwrap(), 1);
        assert!(s_sse.running);
        assert_eq!(s_sse.active_run_id.as_deref(), Some("r_sse"));

        let mut s_nd = AguiStreamSession::new();
        let chunk_nd = concat!(
            "{\"type\":\"STATE_DELTA\",\"delta\":[{\"op\":\"remove\",\"path\":\"/missing\"}]}\n",
            "{\"type\":\"RUN_STARTED\",\"threadId\":\"t2\",\"runId\":\"r_nd\"}\n",
            "{\"type\":\"TEXT_MESSAGE_CONTENT\",\"messageId\":\"m1\",\"delta\":\"ok\"}\n",
        );
        assert!(s_nd.push_chunk(chunk_nd).is_err());
        assert_eq!(s_nd.finish_stream().unwrap(), 2);
        assert!(s_nd.running);
        assert_eq!(s_nd.transcript, "ok");
    }

    // 9. Round 5: `finish_stream()` drains complete `\r`-terminated line at exact `MAX_PENDING_BUF_BYTES - 1`
    //    BEFORE flushing a trailing truncated UTF-8 byte (`0xE2`), preventing false `BufferOverflow`!
    {
        let mut s_edge = AguiStreamSession::new();
        let prefix = "data: {\"type\":\"RUN_STARTED\",\"threadId\":\"te\",\"runId\":\"r_edge\"";
        let suffix = "}\r";
        let pad_len = MAX_PENDING_BUF_BYTES - 1 - prefix.len() - suffix.len();
        let mut payload = Vec::with_capacity(MAX_PENDING_BUF_BYTES);
        payload.extend_from_slice(prefix.as_bytes());
        payload.extend(std::iter::repeat_n(b' ', pad_len));
        payload.extend_from_slice(suffix.as_bytes());
        assert_eq!(payload.len(), MAX_PENDING_BUF_BYTES - 1);
        payload.push(0xE2); // truncated UTF-8 lead byte at EOF
        assert_eq!(s_edge.push_sse_bytes(&payload).expect("push exact cap"), 0);
        assert_eq!(
            s_edge.finish_stream().expect("finish_stream must drain \\r line before appending U+FFFD"),
            1
        );
        assert!(s_edge.running);
        assert_eq!(s_edge.active_run_id.as_deref(), Some("r_edge"));
    }
}

#[test]
fn p0_stress01_sealed_gate_transactions_and_negative_controls() {
    use vux_genui::{AguiTransactionError, VerificationGateFailure};

    let mut session = AguiStreamSession::new();
    let mut gate = GenUiVerificationGate::new();

    // 1. MANDATORY P0 NEGATIVE CONTROL:
    //    Inject an unverified A2uiSurface with a 12x12px button (< 24x24px) and ~1.5:1 contrast
    //    via AguiSessionTransaction -> MUST reject and commit 0 mutations / render 0 frames!
    let bad_env = AguiEvent::Custom {
        name: String::from("a2ui"),
        value: json!({
            "version": "1.0",
            "messages": [
                { "type": "createSurface", "surfaceId": "neg-ctrl", "rootId": "root" },
                {
                    "type": "updateComponents",
                    "surfaceId": "neg-ctrl",
                    "components": [
                        { "id": "root", "component": "Column", "gap": 8.0, "children": ["tiny_low"] },
                        {
                            "id": "tiny_low",
                            "component": "Button",
                            "label": "Go",
                            "action": "go",
                            "width": 12.0,
                            "height": 12.0,
                            "background": [24, 30, 46, 255],
                            "color": [58, 66, 84, 255]
                        }
                    ]
                }
            ]
        }),
    };
    let res = session.apply_verified_event(bad_env, &mut gate, 640.0, 400.0);
    match res {
        Err(AguiTransactionError::GateRejected {
            surface_id,
            failure: VerificationGateFailure::Rejected { feedback, .. },
        }) => {
            assert_eq!(surface_id, "neg-ctrl");
            let kinds: Vec<&str> = feedback
                .directives
                .iter()
                .map(|d| d.violation_kind.as_str())
                .collect();
            assert!(kinds.contains(&"TouchTargetBelow24px"), "expected touch target fail: {kinds:?}");
            assert!(kinds.contains(&"ContrastBelowWcagAa"), "expected text contrast fail: {kinds:?}");
            assert!(kinds.contains(&"NonTextContrastBelow3To1"), "expected SC 1.4.11 fail: {kinds:?}");
        }
        other => panic!("Expected GateRejected rollback, got {other:?}"),
    }
    assert!(
        session.surface("neg-ctrl").is_none(),
        "Rejected transaction MUST roll back completely (0 surfaces committed)"
    );
    assert!(session.verified_surface("neg-ctrl", 640.0, 400.0).is_none());

    // 2. New catalog components (`Row { wrap: true }`, `ScrollView`, `Switch`) pass gate & seal cleanly
    let good_env = AguiEvent::Custom {
        name: String::from("a2ui"),
        value: json!({
            "version": "1.0",
            "messages": [
                { "type": "createSurface", "surfaceId": "good-p0", "rootId": "root" },
                {
                    "type": "updateComponents",
                    "surfaceId": "good-p0",
                    "components": [
                        { "id": "root", "component": "Column", "gap": 10.0, "children": ["wrap_row", "scroll_box"] },
                        { "id": "wrap_row", "component": "Row", "gap": 8.0, "wrap": true, "children": ["sw_1", "btn_1"] },
                        { "id": "sw_1", "component": "Switch", "label": "Auto-Sync", "checkedPath": "/cfg/sync" },
                        { "id": "btn_1", "component": "Button", "label": "Apply", "action": "apply", "width": 96.0, "height": 36.0 },
                        { "id": "scroll_box", "component": "ScrollView", "height": 120.0, "children": ["s_txt"] },
                        { "id": "s_txt", "component": "Text", "text": "Sync: {/cfg/sync}" }
                    ]
                },
                { "type": "updateDataModel", "surfaceId": "good-p0", "path": "/cfg", "value": { "sync": true } }
            ]
        }),
    };
    let receipts = session
        .apply_verified_event(good_env, &mut gate, 640.0, 400.0)
        .expect("Valid Row(wrap)+ScrollView+Switch surface must commit & seal");
    assert_eq!(receipts.len(), 1);
    let sealed = session
        .verified_surface("good-p0", 640.0, 400.0)
        .expect("Sealed VerifiedUiSurface must be cached at verified viewport");
    let mut renderer = VelloVectorRenderer::new();
    assert!(
        sealed.render_with(&mut renderer, 320, 200).is_err(),
        "VerifiedUiSurface must refuse rendering at an unverified viewport size"
    );
    let frame = sealed
        .render_with(&mut renderer, 640, 400)
        .expect("VerifiedUiSurface renders at exact verified viewport");
    assert_eq!(frame.width, 640);

    // Receipt invalidates automatically on UpdateDataModel revision bump!
    session
        .apply_a2ui_message(serde_json::from_value::<A2uiMessage>(json!({
            "type": "updateDataModel",
            "surfaceId": "good-p0",
            "path": "/cfg/sync",
            "value": false
        })).unwrap())
        .unwrap();
    assert!(
        session.verified_surface("good-p0", 640.0, 400.0).is_none(),
        "Mutating dataModel MUST invalidate cached VerifiedUiSurface until re-verified"
    );

    // 3. Open Modal without focusable dismiss control -> rejected (`ModalMissingFocusableDismiss`)
    let trap_modal = AguiEvent::Custom {
        name: String::from("a2ui"),
        value: json!({
            "version": "1.0",
            "messages": [
                { "type": "createSurface", "surfaceId": "trap-modal", "rootId": "root" },
                {
                    "type": "updateComponents",
                    "surfaceId": "trap-modal",
                    "components": [
                        { "id": "root", "component": "Column", "children": ["m1"] },
                        { "id": "m1", "component": "Modal", "title": "Blocking Alert", "open": true, "children": ["mt"] },
                        { "id": "mt", "component": "Text", "text": "No button to dismiss!" }
                    ]
                }
            ]
        }),
    };
    let modal_err = session
        .apply_verified_event(trap_modal, &mut gate, 640.0, 400.0)
        .expect_err("Focus-trap modal with 0 focusable controls must be rejected");
    assert!(modal_err.to_string().contains("ModalMissingFocusableDismiss"));

    // 4. Parley text-vs-inner-box overflow -> rejected (`TextOverflow`)
    let overflow_txt = AguiEvent::Custom {
        name: String::from("a2ui"),
        value: json!({
            "version": "1.0",
            "messages": [
                { "type": "createSurface", "surfaceId": "txt-ovf", "rootId": "root" },
                {
                    "type": "updateComponents",
                    "surfaceId": "txt-ovf",
                    "components": [
                        { "id": "root", "component": "Column", "children": ["cramped_btn"] },
                        {
                            "id": "cramped_btn",
                            "component": "Button",
                            "label": "SupercalifragilisticexpialidociousActionLabel",
                            "action": "go",
                            "width": 44.0,
                            "height": 36.0
                        }
                    ]
                }
            ]
        }),
    };
    let ovf_err = session
        .apply_verified_event(overflow_txt, &mut gate, 640.0, 400.0)
        .expect_err("Text overflowing 44px button box must be rejected");
    assert!(ovf_err.to_string().contains("TextOverflow"), "got: {ovf_err}");

    // 5. Stale post-deleteSurface STATE_DELTA skips cleanly without halting trailing SSE frames,
    //    and unknown AG-UI event type is tracked separately from truncated JSON!
    session
        .apply_a2ui_message(serde_json::from_value::<A2uiMessage>(json!({
            "type": "deleteSurface",
            "surfaceId": "good-p0"
        })).unwrap())
        .unwrap();
    let mixed_sse = concat!(
        "data: {\"type\":\"STATE_DELTA\",\"surfaceId\":\"good-p0\",\"delta\":[{\"op\":\"replace\",\"path\":\"/cfg/sync\",\"value\":true}]}\n\n",
        "data: {\"type\":\"FUTURE_AGUI_EXTENSION\",\"foo\":123}\n\n",
        "data: {\"type\":\"TEXT_MESSAGE_CONTENT\",\"messageId\":\"m9\",\"delta\":\"survived\"}\n\n"
    );
    let processed = session
        .push_chunk(mixed_sse)
        .expect("Stale post-delete STATE_DELTA must NOT halt trailing SSE frames");
    assert_eq!(processed, 2); // stale delta skipped cleanly + text message applied
    assert_eq!(session.stale_deltas_ignored, 1);
    assert_eq!(session.unknown_event_types_ignored, 1);
    assert_eq!(session.ignored_incomplete_chunks, 0);
    assert_eq!(session.transcript, "survived");
}
