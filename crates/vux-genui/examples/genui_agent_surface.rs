//! VectorUX v2.0 Example 2: Verified GenUI Agent Surface (Google A2UI v1.0 + CopilotKit AG-UI
//! RFC 6902 JSON-Patch + MCP Apps `ui://` Manifest + Pre-Render Equation Verification Gate).
//!
//! Usage:
//! - Headless verified snapshot: `cargo run -p vux-genui --example genui_agent_surface --release -- --snapshot proofs/v2/example_genui_agent.png`
//! - Live native GPU window: `cargo run -p vux-genui --example genui_agent_surface --release`

use std::path::PathBuf;

use serde_json::json;
use vux_genui::{
    AguiStreamSession, GenUiVerificationGate, VerificationGateResult, mcp_resource_for_surface,
};
use vux_runtime::{
    NativeAppHandler, UiEvent, UiTree, VelloVectorRenderer, WindowConfig, run_native_window,
};

struct GenUiApp {
    tree: UiTree,
}

impl NativeAppHandler for GenUiApp {
    fn tree(&self) -> &UiTree {
        &self.tree
    }
    fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }
    fn on_event(&mut self, event: UiEvent) {
        println!("Agent callback event: {event:?}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    let mut session = AguiStreamSession::new();
    let stream_events = [
        json!({ "type": "RUN_STARTED", "threadId": "agent-ui-demo", "runId": "run-01" }),
        json!({
            "type": "STATE_SNAPSHOT",
            "snapshot": {
                "service": { "name": "Payment Gateway", "env": "Production", "badge": "GATE VERIFIED" },
                "slo": { "availability": "99.99%", "p99Ms": 14.2, "budgetPct": 86.0 },
                "rollout": { "canaryPct": 25.0, "autoRollback": true }
            }
        }),
        json!({
            "type": "CUSTOM",
            "name": "a2ui",
            "value": {
                "type": "createSurface",
                "surfaceId": "slo-cockpit",
                "rootId": "root"
            }
        }),
        json!({
            "type": "CUSTOM",
            "name": "a2ui",
            "value": {
                "type": "updateComponents",
                "surfaceId": "slo-cockpit",
                "components": [
                    { "id": "root", "component": "Column", "gap": 14.0, "children": ["hdr", "grid", "actions"] },
                    { "id": "hdr", "component": "Row", "justify": "spaceBetween", "align": "center", "children": ["h1", "b1"] },
                    { "id": "h1", "component": "Text", "variant": "h1", "text": "GenUI Agent — {/service/name} ({/service/env})" },
                    { "id": "b1", "component": "Badge", "label": { "path": "/service/badge" } },
                    { "id": "grid", "component": "Grid", "columns": 2, "gap": 12.0, "children": ["c1", "c2"] },
                    { "id": "c1", "component": "Card", "children": ["t1", "p1"] },
                    { "id": "t1", "component": "Text", "variant": "h2", "text": "SLO Error Budget: {/slo/budgetPct}%" },
                    { "id": "p1", "component": "Progress", "valuePath": "/slo/budgetPct", "max": 100.0 },
                    { "id": "c2", "component": "Card", "children": ["t2", "t3"] },
                    { "id": "t2", "component": "Text", "variant": "h2", "text": "Availability: {/slo/availability}" },
                    { "id": "t3", "component": "Text", "variant": "caption", "text": "P99 Latency: {/slo/p99Ms} ms (Streamed via AG-UI RFC 6902 Patch)" },
                    { "id": "actions", "component": "Card", "children": ["act_row"] },
                    { "id": "act_row", "component": "Row", "gap": 16.0, "align": "center", "children": ["btn", "chk", "sld"] },
                    { "id": "btn", "component": "Button", "label": "Promote Canary", "action": "canary.promote" },
                    { "id": "chk", "component": "CheckBox", "label": "Auto-Rollback Guard", "checkedPath": "/rollout/autoRollback" },
                    { "id": "sld", "component": "Slider", "label": "Canary Traffic: {/rollout/canaryPct}%", "valuePath": "/rollout/canaryPct", "min": 0.0, "max": 100.0 }
                ]
            }
        }),
        json!({
            "type": "STATE_DELTA",
            "delta": [
                { "op": "replace", "path": "/rollout/canaryPct", "value": 50.0 },
                { "op": "replace", "path": "/slo/p99Ms", "value": 11.8 }
            ]
        }),
        json!({ "type": "RUN_FINISHED", "threadId": "agent-ui-demo", "runId": "run-01" }),
    ];

    for ev in stream_events {
        let line = format!("data: {ev}\n\n");
        session.push_chunk(&line).expect("AG-UI event");
    }

    let surf = session.registry().surface("slo-cockpit").expect("surface");
    let mcp = mcp_resource_for_surface("vectorux", surf);
    let mut gate = GenUiVerificationGate::new();
    let (tree, layout, receipt) = match gate.verify_surface(surf, 860.0, 440.0) {
        VerificationGateResult::Approved { tree, layout, receipt, .. } => (tree, layout, receipt),
        VerificationGateResult::Rejected { feedback, .. } => {
            eprintln!("{}", feedback.repair_prompt);
            std::process::exit(1);
        }
        VerificationGateResult::InvalidSurface(e) => {
            eprintln!("Invalid A2UI surface: {e}");
            std::process::exit(1);
        }
    };

    if let Some(pos) = args.iter().position(|a| a == "--snapshot") {
        let out = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("proofs/v2/example_genui_agent.png"));
        let mut renderer = VelloVectorRenderer::new();
        let frame = renderer.render(&tree, &layout, 860, 440);
        if let Some(parent) = out.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(&out, frame.to_png_bytes().expect("png")).expect("write png");
        println!(
            "genui_agent_surface OK: uri={} sha256={} nodes={} render_ms={:.2} out={}",
            mcp.uri,
            &receipt.layout_sha256[..16],
            receipt.checked_nodes,
            frame.render_time_ms,
            out.display()
        );
        return;
    }

    let gpu_snap = args
        .iter()
        .position(|a| a == "--gpu-snapshot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    let cfg = WindowConfig {
        title: format!("VectorUX GenUI — {}", mcp.uri),
        width: 860,
        height: 440,
        snapshot_and_exit_path: gpu_snap,
    };
    if let Err(e) = run_native_window(cfg, GenUiApp { tree }) {
        eprintln!("native window error: {e}");
        std::process::exit(1);
    }
}
