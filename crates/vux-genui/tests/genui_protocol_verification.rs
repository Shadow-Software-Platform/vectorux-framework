//! VectorUX v2.0 Step 6 Verification Suite (`EPIC-V2-06`):
//! - Google A2UI v1.0 declarative surface + JSON-Pointer data model bindings
//! - CopilotKit AG-UI streaming + real RFC 6902 JSON-Patch + partial-stream chunk tolerance
//! - MCP Apps (`ext-apps`) `ui://` resource descriptor + Draft 2020-12 JSON Schema
//! - Pre-Render Equation Verification Gate (positive approval + PNG visual proof + 3 negative
//!   controls proving bad LLM UIs are blocked with actionable self-healing repair feedback!)

use std::path::PathBuf;

use serde_json::json;
use vux_genui::{
    A2uiError, A2uiMessage, AguiStreamSession, GenUiVerificationGate, JsonPatchOp,
    VerificationGateResult, apply_json_patch, export_a2ui_json_schema, mcp_resource_for_surface,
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
        .registry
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
    assert_eq!(catalog.len(), 13);
}

#[test]
fn genui_02_verification_gate_rejects_bad_llm_uis_and_self_heals() {
    let mut session = AguiStreamSession::new();
    session
        .registry
        .apply_message(serde_json::from_value::<A2uiMessage>(json!({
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
        .registry
        .apply_message(serde_json::from_value::<A2uiMessage>(json!({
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
    let surf = session.registry.surface("bad-llm-ui").unwrap();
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
        .registry
        .apply_message(serde_json::from_value::<A2uiMessage>(json!({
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

    let healed = session.registry.surface("bad-llm-ui").unwrap();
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
        .registry
        .apply_message(serde_json::from_value::<A2uiMessage>(json!({
            "type": "createSurface",
            "surfaceId": "cyclic",
            "rootId": "a"
        })).unwrap())
        .unwrap();
    session
        .registry
        .apply_message(serde_json::from_value::<A2uiMessage>(json!({
            "type": "updateComponents",
            "surfaceId": "cyclic",
            "components": [
                { "id": "a", "component": "Column", "children": ["b"] },
                { "id": "b", "component": "Column", "children": ["a"] }
            ]
        })).unwrap())
        .unwrap();
    let surf = session.registry.surface("cyclic").unwrap();
    assert!(matches!(
        surf.to_ui_tree(),
        Err(A2uiError::CyclicComponentGraph { .. })
    ));
}
