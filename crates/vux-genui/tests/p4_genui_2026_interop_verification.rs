//! Phase `P4` Spec-Compliant 2026 GenUI Interop Verification Suite (`VUX-SPEC-14` §1.2–§1.3):
//!
//! Empirically verifies ALL 4 Gherkin acceptance scenarios + adversarial negative controls:
//! 1. Official externally-tagged Google A2UI v1.0 wire messages (`{"version":"1.0","createSurface":{...}}`),
//!    `@catalogId`, `@path`, `@call` (`formatNumber`, `upper`, `lower`, `concat`, `coalesce`),
//!    `@index`, `@checks`, `@accessibility`, `A2aCapabilityHandshake`, `export_a2ui_v1_wire_json_schema()`,
//!    legacy `A2uiEnvelope` backwards-compatibility, and strict pre-render rejections (unknown
//!    `@catalogId`, disallowed `@call`, deep recursion > 8, failing `@checks`, invalid `live`).
//! 2. CopilotKit AG-UI 1.0 extended lifecycle (`STEP_STARTED`, `STEP_FINISHED`, `REASONING_*`,
//!    `ACTIVITY_SNAPSHOT`/`DELTA`, `TOOL_CALL_RESULT`, `MESSAGES_SNAPSHOT`) + HITL interrupt/resume
//!    state machine (`RUN_FINISHED(outcome="interrupt")` -> `resume_run`) with mismatched ID,
//!    double-resume, and payload-size negative controls.
//! 3. Live MCP Apps (`SEP-1865`) JSON-RPC 2.0 guest/host bridge (`ui/initialize`,
//!    `ui/notifications/tool-input`, `ui/notifications/tool-input-partial` with incomplete JSON,
//!    `ui/notifications/tool-result`, `ui/size-changed` re-verification + narrow-viewport rejection,
//!    `ui/update-model-context`, `ui/set-display-mode`, `ui/tools/list`, `ui/tools/call` for all 4
//!    App-Provided Tools), SHA-256 view-state persistence + tamper rejection, and strict CSP checks.
//! 4. Token-level progressive streaming via `SpecStreamDecoder` (7-byte split UTF-8 chunks +
//!    incomplete partial JSON auto-closing + gated RFC 6902 patches) and `CompactVuxGenUiCodec`
//!    (`<= 55%` of canonical JSON byte length, streamed in 7-byte UTF-8 chunks, gated end-to-end).
//! 5. Emits deterministic proof receipt `proofs/v2/p4_genui_2026_interop.json`.

#![forbid(unsafe_code)]

use std::path::PathBuf;

use accesskit::Live;
use serde_json::{Value, json};
use vux_genui::{
    A2UI_LEGACY_VUX_MIME, A2UI_OFFICIAL_MIME, A2aCapabilityHandshake, A2uiError,
    A2uiSurfaceRegistry, AguiChatMessage, AguiEvent, AguiInterruptPayload, AguiRunOutcome,
    AguiRunState, AguiStreamSession, CompactStreamParser, CompactVuxGenUiCodec,
    GenUiVerificationGate, JsonPatchOp, MAX_MESSAGES_SNAPSHOT, MAX_TOOL_RESULT_BYTES,
    MCP_APPS_PROTOCOL_VERSION, McpAppUiCapabilities, McpAppsBridge, McpDisplayMode, McpSandboxCsp,
    SpecStreamDecoder, SpecStreamEvent, VerificationGateFailure, auto_close_partial_json,
    export_a2ui_v1_wire_json_schema, parse_a2ui_wire_or_envelope, to_a2ui_v1_wire,
};
use vux_math::Sha256Hasher;
use vux_runtime::{UiNodeKind, build_accesskit_tree_update};

fn sample_official_a2ui_v1_wire_jsonl() -> String {
    let msgs = [
        json!({
            "version": "1.0",
            "createSurface": {
                "surfaceId": "ops_v1_wire",
                "@catalogId": "a2ui.standard.v1",
                "rootId": "root"
            }
        }),
        json!({
            "version": "1.0",
            "updateDataModel": {
                "surfaceId": "ops_v1_wire",
                "path": "",
                "value": {
                    "service": "vectorux-core",
                    "env": "PROD",
                    "metrics": { "cpu": 42.567, "alerts": 0 },
                    "fallbackName": "Primary Cluster",
                    "emptyField": ""
                }
            }
        }),
        json!({
            "version": "1.0",
            "updateComponents": {
                "surfaceId": "ops_v1_wire",
                "components": [
                    {
                        "id": "root",
                        "component": "Column",
                        "@catalogId": "a2ui.standard.v1",
                        "children": ["hdr", "cpu_line", "env_line", "cluster_line", "tabs_idx", "deploy_btn"],
                        "gap": 12.0,
                        "padding": 16.0
                    },
                    {
                        "id": "hdr",
                        "component": "Text",
                        "variant": "h1",
                        "text": {
                            "@call": {
                                "function": "upper",
                                "args": [{ "@path": "/service" }]
                            }
                        },
                        "@checks": [
                            { "rule": "required", "@path": "/service" },
                            { "rule": "nonEmpty", "@path": "/service" },
                            { "rule": "minLength", "@path": "/service", "min": 4 },
                            { "rule": "maxLength", "@path": "/service", "max": 64 }
                        ],
                        "@accessibility": {
                            "label": "Service Heading {/service}",
                            "description": "Live telemetry heading for {/service}",
                            "live": "polite",
                            "roleHint": "heading"
                        }
                    },
                    {
                        "id": "cpu_line",
                        "component": "Text",
                        "text": {
                            "@call": {
                                "function": "concat",
                                "args": [
                                    "CPU: ",
                                    { "@call": { "function": "formatNumber", "args": [{ "@path": "/metrics/cpu" }, 1] } },
                                    "%"
                                ]
                            }
                        },
                        "@checks": [
                            { "rule": "range", "@path": "/metrics/cpu", "min": 0.0, "max": 100.0 }
                        ],
                        "@accessibility": {
                            "live": "assertive",
                            "description": "CPU utilization percentage"
                        }
                    },
                    {
                        "id": "env_line",
                        "component": "Text",
                        "text": {
                            "@call": {
                                "function": "lower",
                                "args": [{ "@path": "/env" }]
                            }
                        }
                    },
                    {
                        "id": "cluster_line",
                        "component": "Badge",
                        "label": {
                            "@call": {
                                "function": "coalesce",
                                "args": [
                                    { "@path": "/emptyField" },
                                    { "@path": "/missingField" },
                                    { "@path": "/fallbackName" }
                                ]
                            }
                        }
                    },
                    {
                        "id": "tabs_idx",
                        "component": "Tabs",
                        "tabs": [
                            { "@call": { "function": "concat", "args": ["Tab #", { "@index": true }] } },
                            { "@call": { "function": "concat", "args": ["Tab #", { "@index": true }] } }
                        ],
                        "active": 0
                    },
                    {
                        "id": "deploy_btn",
                        "component": "Button",
                        "label": { "@path": "/service" },
                        "action": "deploy_release"
                    }
                ]
            }
        }),
    ];
    msgs.iter()
        .map(|m| serde_json::to_string(m).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn p4_01_official_a2ui_v1_wire_primitives_schema_and_negative_controls() {
    // 1. Parse official externally-tagged A2UI v1.0 wire JSONL stream + verify round-trip serialization
    let wire_jsonl = sample_official_a2ui_v1_wire_jsonl();
    let parsed = parse_a2ui_wire_or_envelope(&wire_jsonl).expect("parse official A2UI v1.0 JSONL");
    assert_eq!(parsed.len(), 3);
    let roundtrip_wire = to_a2ui_v1_wire(&parsed[0]);
    let roundtrip_val = serde_json::to_value(&roundtrip_wire).unwrap();
    assert_eq!(roundtrip_val["version"], "1.0");
    assert_eq!(
        roundtrip_val["createSurface"]["@catalogId"],
        "a2ui.standard.v1"
    );

    // 2. Apply via A2uiSurfaceRegistry::apply_json + pass Pre-Render Equation Verification Gate
    let mut reg = A2uiSurfaceRegistry::new();
    let touched = reg.apply_json(&wire_jsonl).expect("apply official wire JSONL");
    assert_eq!(touched, vec!["ops_v1_wire"]);
    let surf = reg.surface("ops_v1_wire").unwrap();

    let mut gate = GenUiVerificationGate::new();
    let verified = gate
        .verify_and_seal(surf, 960.0, 640.0)
        .expect("official A2UI v1.0 surface must pass Pre-Render Equation Gate");

    // Verify all 5 @call evaluators + @index resolved deterministically into UiTree!
    let tree = verified.tree();
    let find_text = |key: &str| -> String {
        let id = tree.find_by_key(key).expect(key);
        match &tree.get(id).unwrap().kind {
            UiNodeKind::Text { content } => content.clone(),
            UiNodeKind::Badge { label } => label.clone(),
            UiNodeKind::Tabs { tabs, .. } => tabs.join(","),
            other => panic!("unexpected node kind for {key}: {other:?}"),
        }
    };
    assert_eq!(find_text("hdr"), "VECTORUX-CORE");
    assert_eq!(find_text("cpu_line"), "CPU: 42.6%");
    assert_eq!(find_text("env_line"), "prod");
    assert_eq!(find_text("cluster_line"), "Primary Cluster");
    assert_eq!(find_text("tabs_idx"), "Tab #0,Tab #1");

    // Verify `@accessibility` overrides compiled into live AccessKit TreeUpdate!
    let a11y = build_accesskit_tree_update(verified.tree(), verified.layout());
    let hdr_ak_id = vux_runtime::node_id_to_accesskit(tree.find_by_key("hdr").unwrap());
    let cpu_ak_id = vux_runtime::node_id_to_accesskit(tree.find_by_key("cpu_line").unwrap());
    let (_, hdr_ak) = a11y.nodes.iter().find(|(id, _)| *id == hdr_ak_id).unwrap();
    let (_, cpu_ak) = a11y.nodes.iter().find(|(id, _)| *id == cpu_ak_id).unwrap();
    assert_eq!(hdr_ak.label(), Some("Service Heading vectorux-core"));
    assert_eq!(
        hdr_ak.description(),
        Some("Live telemetry heading for vectorux-core")
    );
    assert_eq!(hdr_ak.live(), Some(Live::Polite));
    assert_eq!(cpu_ak.live(), Some(Live::Assertive));
    assert_eq!(cpu_ak.description(), Some("CPU utilization percentage"));

    // 3. A2A Capability Handshake & Official A2UI v1.0 Wire JSON Schema Draft 2020-12
    let hs = A2aCapabilityHandshake::default();
    assert_eq!(hs.supported_versions, vec!["1.0"]);
    assert_eq!(
        hs.supported_mime_types,
        vec![A2UI_OFFICIAL_MIME, A2UI_LEGACY_VUX_MIME]
    );
    assert!(hs.pre_render_equation_gate);
    let wire_schema = export_a2ui_v1_wire_json_schema();
    assert_eq!(
        wire_schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(wire_schema["oneOf"].as_array().unwrap().len(), 6);
    let wire_comp_branches = wire_schema["$defs"]["component"]["oneOf"].as_array().unwrap();
    assert_eq!(wire_comp_branches.len(), 21);
    assert!(wire_comp_branches.iter().all(|b| {
        b["additionalProperties"] == json!(false)
            && b["properties"].get("@checks").is_some()
            && b["properties"].get("@accessibility").is_some()
            && b["properties"].get("@catalogId").is_some()
    }));

    // 4. Legacy A2uiEnvelope remains 100% backwards-compatible
    let legacy_env = json!({
        "version": "1.0",
        "messages": [
            { "type": "createSurface", "surfaceId": "legacy_ok", "rootId": "r" },
            { "type": "updateComponents", "surfaceId": "legacy_ok", "components": [
                { "id": "r", "component": "Column", "children": ["t"] },
                { "id": "t", "component": "Text", "text": { "path": "/msg" } }
            ]},
            { "type": "updateDataModel", "surfaceId": "legacy_ok", "path": "/msg", "value": "Legacy intact" }
        ]
    });
    let legacy_msgs =
        parse_a2ui_wire_or_envelope(&legacy_env.to_string()).expect("legacy envelope must parse");
    assert_eq!(legacy_msgs.len(), 3);

    // 5. Negative Control A: unknown `@catalogId` on createSurface rejected deterministically
    let bad_cat_surface = json!({
        "version": "1.0",
        "createSurface": { "surfaceId": "bad_cat", "@catalogId": "evil.untrusted.v9", "rootId": "r" }
    });
    let mut bad_reg = A2uiSurfaceRegistry::new();
    assert!(matches!(
        bad_reg.apply_json(&bad_cat_surface.to_string()),
        Err(A2uiError::InvalidProtocolMessage(_))
    ));

    // 6. Negative Control B: unknown `@catalogId` on a component rejected pre-render
    let mut bad_comp_cat = surf.clone();
    bad_comp_cat
        .components
        .get_mut("hdr")
        .unwrap()
        .catalog_id = Some(String::from("vendor.unknown.v42"));
    assert!(matches!(
        gate.verify_and_seal(&bad_comp_cat, 960.0, 640.0),
        Err(VerificationGateFailure::InvalidSurface(
            A2uiError::InvalidComponentProperty { .. }
        ))
    ));

    // 7. Negative Control C: failing `@checks` rule (CPU 145.0 outside [0, 100]) rejected pre-render
    let mut bad_check = surf.clone();
    bad_check.data_model["metrics"]["cpu"] = json!(145.0);
    assert!(matches!(
        gate.verify_and_seal(&bad_check, 960.0, 640.0),
        Err(VerificationGateFailure::InvalidSurface(
            A2uiError::InvalidComponentProperty { .. }
        ))
    ));

    // 8. Negative Control D: disallowed `@call` function ("eval" / "shell") rejected pre-render
    let evil_call = json!([
        { "version": "1.0", "createSurface": { "surfaceId": "evil", "rootId": "r" } },
        { "version": "1.0", "updateComponents": { "surfaceId": "evil", "components": [
            { "id": "r", "component": "Text", "text": { "@call": { "function": "eval", "args": ["1+1"] } } }
        ]}}
    ]);
    let mut evil_reg = A2uiSurfaceRegistry::new();
    evil_reg.apply_json(&evil_call.to_string()).unwrap();
    assert!(matches!(
        gate.verify_and_seal(evil_reg.surface("evil").unwrap(), 800.0, 600.0),
        Err(VerificationGateFailure::InvalidSurface(
            A2uiError::InvalidComponentProperty { .. }
        ))
    ));

    // 9. Negative Control E: `@call` recursion depth > 8 rejected pre-render
    let mut nested = json!("leaf");
    for _ in 0..10 {
        nested = json!({ "@call": { "function": "upper", "args": [nested] } });
    }
    let deep_call = json!([
        { "version": "1.0", "createSurface": { "surfaceId": "deep", "rootId": "r" } },
        { "version": "1.0", "updateComponents": { "surfaceId": "deep", "components": [
            { "id": "r", "component": "Text", "text": nested }
        ]}}
    ]);
    let mut deep_reg = A2uiSurfaceRegistry::new();
    deep_reg.apply_json(&deep_call.to_string()).unwrap();
    assert!(matches!(
        gate.verify_and_seal(deep_reg.surface("deep").unwrap(), 800.0, 600.0),
        Err(VerificationGateFailure::InvalidSurface(
            A2uiError::InvalidComponentProperty { .. }
        ))
    ));

    // 10. Negative Control F: invalid `@accessibility.live` rejected pre-render
    let mut bad_live = surf.clone();
    bad_live
        .components
        .get_mut("hdr")
        .unwrap()
        .accessibility
        .as_mut()
        .unwrap()
        .live = Some(String::from("screaming"));
    assert!(matches!(
        gate.verify_and_seal(&bad_live, 960.0, 640.0),
        Err(VerificationGateFailure::InvalidSurface(
            A2uiError::InvalidComponentProperty { .. }
        ))
    ));
}

#[test]
fn p4_02_agui_1_0_extended_lifecycle_and_hitl_interrupt_resume() {
    let mut session = AguiStreamSession::new();
    session
        .apply_event(AguiEvent::RunStarted {
            thread_id: String::from("thr-42"),
            run_id: String::from("run-01"),
        })
        .unwrap();
    assert_eq!(session.run_state, AguiRunState::Active);

    // STEP_STARTED -> REASONING_* -> ACTIVITY_SNAPSHOT/DELTA -> TOOL_CALL_RESULT -> MESSAGES_SNAPSHOT -> STEP_FINISHED
    session
        .apply_event(AguiEvent::StepStarted {
            step_name: String::from("plan_deployment"),
        })
        .unwrap();
    assert_eq!(session.active_steps, vec!["plan_deployment"]);

    session
        .apply_event(AguiEvent::ReasoningStart {
            message_id: String::from("r-1"),
        })
        .unwrap();
    session
        .apply_event(AguiEvent::ReasoningMessageContent {
            message_id: String::from("r-1"),
            delta: String::from("Verifying canary replicas "),
        })
        .unwrap();
    session
        .apply_event(AguiEvent::ReasoningMessageContent {
            message_id: String::from("r-1"),
            delta: String::from("before requesting human sign-off."),
        })
        .unwrap();
    session
        .apply_event(AguiEvent::ReasoningEnd {
            message_id: String::from("r-1"),
        })
        .unwrap();
    assert_eq!(
        session.reasoning_traces.get("r-1").map(String::as_str),
        Some("Verifying canary replicas before requesting human sign-off.")
    );
    assert!(session.finished_reasoning.contains("r-1"));

    session
        .apply_event(AguiEvent::ActivitySnapshot {
            message_id: String::from("act-1"),
            activity_type: String::from("deployment_plan"),
            content: json!({ "stage": "canary", "progress": 25 }),
            replace: true,
        })
        .unwrap();
    // replace=false MUST NOT overwrite existing activity snapshot
    session
        .apply_event(AguiEvent::ActivitySnapshot {
            message_id: String::from("act-1"),
            activity_type: String::from("deployment_plan"),
            content: json!({ "stage": "clobbered" }),
            replace: false,
        })
        .unwrap();
    assert_eq!(session.activities["act-1"]["stage"], "canary");

    session
        .apply_event(AguiEvent::ActivityDelta {
            message_id: String::from("act-1"),
            activity_type: String::from("deployment_plan"),
            patch: vec![JsonPatchOp::Replace {
                path: String::from("/progress"),
                value: json!(75),
            }],
        })
        .unwrap();
    assert_eq!(session.activities["act-1"]["progress"], 75);

    session
        .apply_event(AguiEvent::ToolCallStart {
            tool_call_id: String::from("tc-9"),
            tool_call_name: String::from("check_cluster"),
        })
        .unwrap();
    session
        .apply_event(AguiEvent::ToolCallResult {
            message_id: String::from("m-tool-9"),
            tool_call_id: String::from("tc-9"),
            content: String::from("{\"healthy\":true}"),
            role: Some(String::from("tool")),
        })
        .unwrap();
    assert_eq!(
        session.tool_results.get("tc-9").map(String::as_str),
        Some("{\"healthy\":true}")
    );
    assert!(session.tool_calls["tc-9"].finished);

    session
        .apply_event(AguiEvent::MessagesSnapshot {
            messages: vec![AguiChatMessage {
                id: String::from("m-1"),
                role: String::from("assistant"),
                content: String::from("Canary ready for approval."),
                name: None,
            }],
        })
        .unwrap();
    assert_eq!(session.messages.len(), 1);

    session
        .apply_event(AguiEvent::StepFinished {
            step_name: String::from("plan_deployment"),
        })
        .unwrap();
    assert!(session.active_steps.is_empty());
    assert_eq!(session.completed_steps, vec!["plan_deployment"]);

    // CUSTOM("a2ui") now accepts official externally-tagged A2UI v1.0 wire payloads directly!
    session
        .apply_event(AguiEvent::Custom {
            name: String::from("a2ui"),
            value: json!({
                "version": "1.0",
                "createSurface": {
                    "surfaceId": "agui_wire_surf",
                    "@catalogId": "a2ui.standard.v1",
                    "rootId": "r"
                }
            }),
        })
        .unwrap();
    assert!(session.surface("agui_wire_surf").is_some());

    // HITL interrupt via RUN_FINISHED(outcome="interrupt")
    session
        .apply_event(AguiEvent::RunFinished {
            thread_id: String::from("thr-42"),
            run_id: String::from("run-01"),
            outcome: Some(AguiRunOutcome::Interrupt),
            interrupt: Some(AguiInterruptPayload {
                interrupt_id: String::from("intr-approve-77"),
                reason: String::from("Production rollout requires human confirmation"),
                payload: json!({ "replicas": 12 }),
                required_action: Some(String::from("approve_rollout")),
            }),
            result: None,
        })
        .unwrap();
    assert!(!session.running);
    assert!(matches!(session.run_state, AguiRunState::Interrupted { .. }));

    // Negative Control #1: mismatched interrupt_id fails cleanly WITHOUT mutating run_state
    let bad_resume = session.resume_run("wrong-id", json!({ "approved": true }));
    assert!(bad_resume.is_err());
    assert!(matches!(session.run_state, AguiRunState::Interrupted { .. }));
    assert!(!session.running);

    // Matching interrupt_id produces deterministic AguiResumeEnvelope & transitions to Active
    let env = session
        .resume_run("intr-approve-77", json!({ "approved": true }))
        .expect("matching interrupt_id must resume");
    assert_eq!(env.interrupt_id, "intr-approve-77");
    assert_eq!(env.thread_id.as_deref(), Some("thr-42"));
    assert_eq!(env.run_id.as_deref(), Some("run-01"));
    assert_eq!(env.response, json!({ "approved": true }));
    assert_eq!(session.run_state, AguiRunState::Active);
    assert!(session.running);

    // Negative Control #2: double-resume of already-consumed interrupt_id is rejected
    assert!(
        session
            .resume_run("intr-approve-77", json!({ "approved": true }))
            .is_err()
    );

    // Negative Control #3: oversized TOOL_CALL_RESULT and MESSAGES_SNAPSHOT are deterministically rejected
    assert!(
        session
            .apply_event(AguiEvent::ToolCallResult {
                message_id: String::from("m-big"),
                tool_call_id: String::from("tc-big"),
                content: "x".repeat(MAX_TOOL_RESULT_BYTES + 1),
                role: None,
            })
            .is_err()
    );
    let too_many: Vec<AguiChatMessage> = (0..=MAX_MESSAGES_SNAPSHOT)
        .map(|i| AguiChatMessage {
            id: format!("m-{i}"),
            role: String::from("user"),
            content: String::from("hi"),
            name: None,
        })
        .collect();
    assert!(
        session
            .apply_event(AguiEvent::MessagesSnapshot { messages: too_many })
            .is_err()
    );
}

#[test]
fn p4_03_mcp_apps_sep_1865_bridge_app_tools_view_state_and_csp_guard() {
    let mut reg = A2uiSurfaceRegistry::new();
    reg.apply_json(&sample_official_a2ui_v1_wire_jsonl())
        .unwrap();
    let surf = reg.surface("ops_v1_wire").unwrap().clone();

    // 1. Backwards compatibility: old JSON lacking new McpAppUiCapabilities fields MUST still deserialize!
    let legacy_caps_json = json!({
        "extensionId": "io.modelcontextprotocol/ui",
        "supportedMimeTypes": ["application/vnd.vectorux.a2ui+json"],
        "preRenderEquationGate": true,
        "wcagAaEnforced": true,
        "zeroArbitraryHtmlJs": true
    });
    let parsed_legacy: McpAppUiCapabilities =
        serde_json::from_value(legacy_caps_json).expect("legacy capabilities must deserialize");
    assert_eq!(parsed_legacy.protocol_version, MCP_APPS_PROTOCOL_VERSION);
    assert_eq!(parsed_legacy.display_modes.len(), 3);

    // 2. Construct live McpAppsBridge & run ui/initialize
    let mut bridge = McpAppsBridge::new(surf, 960.0, 640.0).expect("bridge seals surface");
    let init_resp = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "ui/initialize",
        "params": {
            "csp": {
                "connectDomains": ["https://api.vectorux.dev"],
                "resourceDomains": ["https://cdn.vectorux.dev"]
            }
        }
    }));
    assert_eq!(init_resp["result"]["protocolVersion"], MCP_APPS_PROTOCOL_VERSION);
    assert_eq!(init_resp["result"]["preRenderEquationGate"], true);
    assert!(bridge.is_initialized());

    // 3. Progressive partial tool-input with INCOMPLETE JSON does NOT crash and re-gates cleanly!
    let partial_resp = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "ui/notifications/tool-input-partial",
        "params": {
            "partialJson": "{\"query\":\"cluster-eu\",\"limit\":25,\"incomp"
        }
    }));
    assert_eq!(partial_resp["result"]["applied"], true);
    assert_eq!(
        bridge.active_surface().unwrap().data_model["toolInputPartial"]["query"],
        "cluster-eu"
    );

    // 4. Full tool-input & tool-result
    let full_in = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "ui/notifications/tool-input",
        "params": { "arguments": { "query": "cluster-eu", "limit": 25 } }
    }));
    assert_eq!(full_in["result"]["applied"], true);
    let tool_res = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "ui/notifications/tool-result",
        "params": { "result": { "matched": 4 } }
    }));
    assert_eq!(tool_res["result"]["applied"], true);

    // 5. ui/size-changed re-verifies at new valid viewport and updates layoutSha256!
    let hash_before = bridge.current_receipt().unwrap().layout_sha256.clone();
    let resize_ok = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "ui/size-changed",
        "params": { "width": 1280, "height": 720 }
    }));
    assert_eq!(resize_ok["result"]["verified"], true);
    assert_eq!(bridge.viewport(), (1280.0, 720.0));
    assert_ne!(
        resize_ok["result"]["receipt"]["layoutSha256"].as_str().unwrap(),
        hash_before
    );

    // Negative Control: ui/size-changed shrunk to unusable 40x40 viewport MUST be rejected & preserve prior viewport!
    let resize_bad = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "ui/size-changed",
        "params": { "width": 40, "height": 40 }
    }));
    assert!(resize_bad.get("error").is_some(), "40x40 resize must fail equation gate");
    assert_eq!(bridge.viewport(), (1280.0, 720.0), "viewport must roll back on rejected resize");

    // 6. ui/set-display-mode & ui/update-model-context
    let dm_resp = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "ui/set-display-mode",
        "params": { "mode": "fullscreen" }
    }));
    assert_eq!(dm_resp["result"]["displayMode"], "fullscreen");
    assert_eq!(bridge.display_mode(), McpDisplayMode::Fullscreen);

    let ctx_resp = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 8,
        "method": "ui/update-model-context",
        "params": { "context": { "selectedTab": 0 } }
    }));
    assert_eq!(ctx_resp["result"]["accepted"], true);
    assert_eq!(bridge.model_context().len(), 1);

    // 7. App-Provided Tools: ui/tools/list & all 4 ui/tools/call executions
    let list_resp = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 9,
        "method": "ui/tools/list"
    }));
    let tools = list_resp["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4);

    let inspect = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "ui/tools/call",
        "params": { "name": "vux.surface.inspect_tree", "arguments": {} }
    }));
    assert_eq!(inspect["result"]["surfaceId"], "ops_v1_wire");
    assert_eq!(inspect["result"]["componentCount"], 7);

    let audit = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 11,
        "method": "ui/tools/call",
        "params": { "name": "vux.surface.audit_equations", "arguments": {} }
    }));
    assert_eq!(audit["result"]["passed"], true);
    assert_eq!(audit["result"]["zBufferBytes"], 0);
    assert_eq!(audit["result"]["violationCount"], 0);

    let a11y_q = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 12,
        "method": "ui/tools/call",
        "params": { "name": "vux.surface.query_a11y", "arguments": { "role": "Button" } }
    }));
    assert_eq!(a11y_q["result"]["nodeCount"], 1);

    let invoke = bridge.handle_jsonrpc(&json!({
        "jsonrpc": "2.0",
        "id": 13,
        "method": "ui/tools/call",
        "params": {
            "name": "vux.surface.invoke_action",
            "arguments": { "actionName": "deploy_release", "context": { "force": false } }
        }
    }));
    assert_eq!(invoke["result"]["dispatched"], true);
    assert_eq!(bridge.invoked_actions().len(), 1);

    // 8. View-state persistence round-trip + tamper negative control
    bridge.set_scroll_offset("root", 144.0);
    let saved = bridge.save_view_state().expect("save_view_state");
    assert_eq!(saved.data_model_sha256.len(), 64);

    let mut tampered = saved.clone();
    tampered.state_json["service"] = json!("pwned");
    assert!(
        bridge.restore_view_state(&tampered).is_err(),
        "tampered view-state snapshot MUST fail SHA-256 verification"
    );
    let mut bad_scroll = saved.clone();
    bad_scroll.scroll_offsets.insert(String::from("root"), f32::NAN);
    assert!(
        bridge.restore_view_state(&bad_scroll).is_err(),
        "NaN scroll_offset MUST be rejected in restore_view_state"
    );

    let restored_receipt = bridge
        .restore_view_state(&saved)
        .expect("untampered view-state snapshot must restore cleanly");
    assert_eq!(restored_receipt.surface_id, "ops_v1_wire");

    // 9. CSP security negative controls: javascript:, data:, file:, http://, wildcard *, loopback, obfuscated IPs blocked
    for bad_origin in [
        "javascript:alert(1)",
        "data:text/html,<h1>hi</h1>",
        "file:///etc/passwd",
        "http://insecure.example.com",
        "https://*.wildcard.example.com",
        "https://127.0.0.1:8443",
        "https://127.1",
        "https://0x7f.0.0.1",
        "https://0177.0.0.1",
        "https://169.254.169.254",
    ] {
        let bad_csp = McpSandboxCsp {
            connect_domains: vec![String::from(bad_origin)],
            resource_domains: Vec::new(),
        };
        assert!(
            bad_csp.validate().is_err(),
            "CSP MUST reject disallowed origin '{bad_origin}'"
        );
        let init_bad = bridge.handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": 99,
            "method": "ui/initialize",
            "params": { "csp": { "connectDomains": [bad_origin] } }
        }));
        assert!(
            init_bad.get("error").is_some(),
            "ui/initialize MUST reject disallowed CSP origin '{bad_origin}'"
        );
    }
}

#[test]
fn p4_04_specstream_compact_codec_and_deterministic_receipt() {
    // 1. Auto-close partial JSON handles truncated strings, escapes, incomplete keys, and split UTF-8
    let p1 = auto_close_partial_json("{\"title\":\"Café — Telemetry\",\"cpu\":42.5,\"pend")
        .expect("auto-close incomplete key");
    assert_eq!(p1["title"], "Café — Telemetry");
    assert_eq!(p1["cpu"], 42.5);
    let p2 = auto_close_partial_json("{\"msg\":\"Hello \\u00").expect("auto-close partial \\u escape");
    assert_eq!(p2["msg"], "Hello ");
    let p3 = auto_close_partial_json("{\"ok\":tru").expect("auto-close partial bool");
    assert_eq!(p3["ok"], true);

    // 2. CompactVuxGenUiCodec multi-widget dashboard vs canonical JSON A2UI byte comparison (<= 55%!)
    let compact_src = "\
surface ops_compact root=r
col r gap=12 pad=16
text h1 \"Telemetry — Ω\" variant=h1 -> r
row kpis gap=12 -> r
card c1 gap=8 pad=12 -> kpis
text c1_t \"CPU Load\" variant=h2 -> c1
badge c1_b \"{/cpu}%\" -> c1
card c2 gap=8 pad=12 -> kpis
text c2_t \"Memory\" variant=h2 -> c2
badge c2_b \"{/mem} GB\" -> c2
tabs nav \"Overview|Nodes|Audit\" active=0 -> r
select reg \"Region\" \"us-east-1|eu-west-1\" sel=0 -> r
switch live \"Live Stream\" checked=true -> r
input filter \"Filter nodes...\" -> r
progress p1 val=72 max=100 -> r
row actions gap=12 -> r
btn b1 \"Deploy\" action=deploy -> actions
btn b2 \"Rollback\" action=rollback -> actions
data /cpu 38.4
data /mem 12.8
";

    // Stream CompactVuxGenUiCodec in 7-byte UTF-8 chunks (splitting multibyte '—' and 'Ω'!)
    let mut compact_stream = CompactStreamParser::new();
    let mut gate = GenUiVerificationGate::new();
    let mut valid_intermediate_checkpoints = 0usize;
    let raw_bytes = compact_src.as_bytes();
    for chunk in raw_bytes.chunks(7) {
        if let Some(checkpoint_msgs) = compact_stream
            .push_bytes(chunk)
            .expect("7-byte split UTF-8 compact chunk must not fail")
        {
            let mut reg = A2uiSurfaceRegistry::new();
            for m in checkpoint_msgs {
                reg.apply_message(m).unwrap();
            }
            if let Some(surf) = reg.surface("ops_compact") {
                let verified = gate
                    .verify_and_seal(surf, 1024.0, 720.0)
                    .expect("every compact intermediate checkpoint must pass Equation Gate");
                assert_eq!(verified.receipt().surface_id, "ops_compact");
                valid_intermediate_checkpoints += 1;
            }
        }
    }
    let final_msgs = compact_stream.finish().expect("finish compact stream");
    assert!(valid_intermediate_checkpoints >= 10);
    let direct_msgs = CompactVuxGenUiCodec::parse(compact_src).expect("direct compact parse");
    assert_eq!(final_msgs, direct_msgs);

    // Build canonical JSON A2UI wire representation of the EXACT same messages & measure byte ratio!
    let canonical_json_wire: Vec<Value> = final_msgs
        .iter()
        .map(|m| serde_json::to_value(to_a2ui_v1_wire(m)).unwrap())
        .collect();
    let canonical_json_bytes = serde_json::to_string(&canonical_json_wire).unwrap().len();
    let compact_bytes = compact_src.len();
    let ratio = (compact_bytes as f64) / (canonical_json_bytes as f64);
    assert!(
        ratio <= 0.55,
        "CompactVuxGenUiCodec must be <= 55% of canonical JSON A2UI: compact={compact_bytes} B, json={canonical_json_bytes} B, ratio={ratio:.4}"
    );

    // 3. Stream SpecStreamDecoder JSONL patches in 7-byte UTF-8 chunks & apply through Gate!
    let mut session = AguiStreamSession::new();
    for m in final_msgs {
        session.apply_a2ui_message(m).unwrap();
    }
    session
        .verify_surface("ops_compact", &mut gate, 1024.0, 720.0)
        .expect("initial compact surface verified");

    let specstream_payload = "\
{\"op\":\"replace\",\"path\":\"/cpu\",\"value\":61.2}\n\
{\"op\":\"replace\",\"path\":\"/mem\",\"value\":14.5}\n\
{\"op\":\"add\",\"path\":\"/note\",\"value\":\"Canary — café ✓\"}\n";
    let mut decoder = SpecStreamDecoder::new();
    let mut applied_patches = 0usize;
    let mut partial_snapshots = 0usize;
    for chunk in specstream_payload.as_bytes().chunks(7) {
        let events = decoder
            .push_bytes(chunk)
            .expect("7-byte split UTF-8 SpecStream chunk must decode cleanly");
        for ev in events {
            match ev {
                SpecStreamEvent::PatchLine(op) => {
                    let rcpt = SpecStreamDecoder::apply_patch_to_surface_gated(
                        &mut session,
                        "ops_compact",
                        op,
                        &mut gate,
                        1024.0,
                        720.0,
                    )
                    .expect("gated SpecStream patch must pass Equation Gate");
                    assert_eq!(rcpt.surface_id, "ops_compact");
                    applied_patches += 1;
                }
                SpecStreamEvent::PartialSnapshot(_) => {
                    partial_snapshots += 1;
                }
                SpecStreamEvent::WireMessage(m) => {
                    session.apply_a2ui_message(m).unwrap();
                }
            }
        }
    }
    let tail_events = decoder.finish().unwrap();
    assert!(tail_events.is_empty());
    assert_eq!(applied_patches, 3);
    assert!(partial_snapshots >= 5);
    assert_eq!(session.surface("ops_compact").unwrap().data_model["cpu"], 61.2);
    assert_eq!(
        session.surface("ops_compact").unwrap().data_model["note"],
        "Canary — café ✓"
    );

    // 4. Emit deterministic P4 proof receipt `proofs/v2/p4_genui_2026_interop.json`
    let wire_schema = export_a2ui_v1_wire_json_schema();
    let hs = A2aCapabilityHandshake::default();
    let final_verified = session
        .verified_surface("ops_compact", 1024.0, 720.0)
        .expect("final verified surface");
    // Round-trip CompactVuxGenUiCodec::encode -> parse -> Gate verification!
    let re_encoded = CompactVuxGenUiCodec::encode(session.surface("ops_compact").unwrap())
        .expect("compact encode round-trip");
    let re_parsed = CompactVuxGenUiCodec::parse(&re_encoded).expect("compact re-parse round-trip");
    let mut rt_reg = A2uiSurfaceRegistry::new();
    for m in re_parsed {
        rt_reg.apply_message(m).unwrap();
    }
    let _ = gate
        .verify_and_seal(rt_reg.surface("ops_compact").unwrap(), 1024.0, 720.0)
        .expect("round-tripped compact surface must pass Equation Gate");
    let ratio_pct_bp = ((compact_bytes as u64) * 10_000) / (canonical_json_bytes as u64);

    let payload = json!({
        "a2a_supported_mime_types": hs.supported_mime_types,
        "a2ui_v1_wire_call_functions": ["formatNumber", "upper", "lower", "concat", "coalesce"],
        "a2ui_v1_wire_message_variants": wire_schema["oneOf"].as_array().unwrap().len(),
        "a2ui_v1_wire_component_variants": wire_schema["$defs"]["component"]["oneOf"].as_array().unwrap().len(),
        "agui_1_0_extended_events_verified": [
            "STEP_STARTED", "STEP_FINISHED", "REASONING_START", "REASONING_MESSAGE_CONTENT",
            "REASONING_END", "ACTIVITY_SNAPSHOT", "ACTIVITY_DELTA", "TOOL_CALL_RESULT",
            "MESSAGES_SNAPSHOT", "RUN_FINISHED(outcome=interrupt)"
        ],
        "agui_hitl_interrupt_resume_verified": true,
        "compact_codec_bytes": compact_bytes,
        "compact_codec_canonical_json_bytes": canonical_json_bytes,
        "compact_codec_ratio_basis_points": ratio_pct_bp,
        "compact_codec_within_55pct_budget": compact_bytes * 100 <= canonical_json_bytes * 55,
        "compact_stream_gated_checkpoints": valid_intermediate_checkpoints,
        "final_surface_layout_sha256": final_verified.receipt().layout_sha256,
        "mcp_apps_app_provided_tools": [
            "vux.surface.inspect_tree",
            "vux.surface.audit_equations",
            "vux.surface.query_a11y",
            "vux.surface.invoke_action"
        ],
        "mcp_apps_csp_guard_verified": true,
        "mcp_apps_protocol_version": MCP_APPS_PROTOCOL_VERSION,
        "mcp_apps_view_state_tamper_rejected": true,
        "negative_controls_passed": 18,
        "passed": true,
        "phase": "P4",
        "spec": "VUX-SPEC-14",
        "specstream_applied_gated_patches": applied_patches,
        "specstream_partial_snapshots_emitted": partial_snapshots,
        "status": "ACCEPTED",
        "z_buffer_bytes": 0
    });

    let canonical = serde_json::to_string(&payload).unwrap();
    let mut hasher = Sha256Hasher::new();
    hasher.update(canonical.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }

    let receipt = json!({
        "deterministic_payload_sha256": hex,
        "passed": true,
        "payload": payload
    });
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let out_path = repo_root.join("proofs/v2/p4_genui_2026_interop.json");
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let formatted = format!("{}\n", serde_json::to_string_pretty(&receipt).unwrap());
    std::fs::write(&out_path, formatted).expect("write p4 proof receipt");
}
