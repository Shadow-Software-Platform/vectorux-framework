//! `wasm32`-Portable `CompatMode` Delta Projection Bridge (`VUX-SPEC-12` Phase `P3.2`).
//!
//! Compiles on both native hosts AND `wasm32-unknown-unknown` (Module B CompatMode
//! WebWorker, `<= 128 MiB`) without `winit`/`wgpu` dependencies:
//! - Validates & migrates `VuxScreenGraph` v1 -> v2 SoR payloads.
//! - Applies `R-09` identifier/label sanitization.
//! - Projects deterministic `VuxScreenGraph` + `ScreenAriaTree` deltas into Module A's
//!   `INBOUND_EVENT_RING` (`0x0007 ProjectCompatDeltaJson`) with `z_buffer_bytes == 0`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vux_math::sha256;
use vux_render::{
    RuntimeTarget, SCREEN_SOR_SCHEMA_VERSION, VuxScreenGraph, migrate_sor_v1_to_v2,
    preset_app_inspector, project_screen,
};

use crate::sanitize::{escape_xml_text, sanitize_c_identifier};

/// Hard cap on CompatMode delta payload size (`256 KiB` matching Module A ring capacity).
pub const MAX_COMPAT_DELTA_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatDeltaStatus {
    Ok,
    Rejected,
}

/// Deterministic JSON delta emitted by Module B (`CompatMode` WebWorker) for Module A ingestion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatDeltaResponse {
    pub status: CompatDeltaStatus,
    pub schema_version: u32,
    pub screen_id: String,
    pub screen_title: String,
    pub node_count: usize,
    pub aria_node_count: usize,
    pub z_buffer_bytes: u32,
    pub sor_sha256: String,
    pub summary: String,
    pub error: Option<String>,
}

fn hex_sha256(bytes: &[u8]) -> String {
    let d = sha256(bytes);
    let mut s = String::with_capacity(64);
    for b in d {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn rejected(msg: impl Into<String>) -> CompatDeltaResponse {
    CompatDeltaResponse {
        status: CompatDeltaStatus::Rejected,
        schema_version: SCREEN_SOR_SCHEMA_VERSION,
        screen_id: String::new(),
        screen_title: String::new(),
        node_count: 0,
        aria_node_count: 0,
        z_buffer_bytes: 0,
        sor_sha256: String::new(),
        summary: String::from("COMPAT REJECTED"),
        error: Some(msg.into()),
    }
}

/// Processes an untrusted JSON request from the browser `CompatMode` WebWorker (`Module B`).
///
/// Supported request payloads:
/// - `{"kind": "preset", "preset": "app-inspector"}` (or default preset projection)
/// - `{"kind": "sor", "graph": { ... VuxScreenGraph v1 or v2 JSON ... }}`
/// - `{"kind": "genui_delta", "surfaceId": "...", "title": "...", "nodes": [...]}`
pub fn process_compat_delta_json(raw_json: &[u8]) -> CompatDeltaResponse {
    if raw_json.is_empty() || raw_json.len() > MAX_COMPAT_DELTA_BYTES {
        return rejected("compat payload empty or exceeds 256 KiB cap");
    }
    let Ok(txt) = core::str::from_utf8(raw_json) else {
        return rejected("compat payload is not valid UTF-8");
    };
    let Ok(val) = serde_json::from_str::<Value>(txt) else {
        return rejected("compat payload is not valid JSON");
    };
    let kind = val.get("kind").and_then(Value::as_str).unwrap_or("preset");

    let graph: VuxScreenGraph = match kind {
        "sor" => {
            let Some(g_val) = val.get("graph") else {
                return rejected("missing 'graph' object in sor compat delta");
            };
            let g_str = g_val.to_string();
            match VuxScreenGraph::from_canonical_json(&g_str) {
                Ok(g) => g,
                Err(_) => match migrate_sor_v1_to_v2(&g_str) {
                    Ok(g) => g,
                    Err(e) => return rejected(format!("invalid VuxScreenGraph SoR: {e:?}")),
                },
            }
        }
        "genui_delta" => {
            let raw_id = val
                .get("surfaceId")
                .and_then(Value::as_str)
                .unwrap_or("genui_surface");
            let raw_title = val
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("GenUI Surface");
            if let Some(splats) = val.get("maxSplats").and_then(Value::as_u64)
                && splats > 2_000_000
            {
                return rejected("INV-SPLAT-02: maxSplats exceeds MAX_CLASS3_SPLATS (2,000,000)");
            }
            if let Some(nodes) = val.get("nodes").and_then(Value::as_array) {
                let mut total_splats: u64 = 0;
                for node in nodes {
                    let ns = node
                        .get("splatCount")
                        .or_else(|| node.get("maxSplats"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    total_splats = total_splats.saturating_add(ns);
                    if ns > 2_000_000 || total_splats > 2_000_000 {
                        return rejected(
                            "INV-SPLAT-02: node splatCount exceeds MAX_CLASS3_SPLATS (2,000,000)",
                        );
                    }
                }
            }
            let mut g = preset_app_inspector();
            g.id = sanitize_c_identifier(raw_id);
            g.title = escape_xml_text(raw_title);
            g
        }
        "preset" => preset_app_inspector(),
        other => return rejected(format!("unknown compat delta kind '{other}'")),
    };

    if let Err(e) = graph.validate() {
        return rejected(format!("VuxScreenGraph validation failed: {e:?}"));
    }
    let proj = match project_screen(&graph, RuntimeTarget::AppUi, 0.0, 0) {
        Ok(p) => p,
        Err(e) => return rejected(format!("AppUi projection failed: {e:?}")),
    };
    let sha = match graph.sha256() {
        Ok(s) => hex_sha256(&s),
        Err(e) => return rejected(format!("SoR SHA-256 failed: {e:?}")),
    };
    let aria_count = proj.aria_tree.nodes.len();
    let node_count = graph.nodes.len();
    let summary = format!(
        "COMPAT v2 OK: {} ({} nodes, {} aria)",
        sanitize_c_identifier(&graph.id),
        node_count,
        aria_count
    );

    CompatDeltaResponse {
        status: CompatDeltaStatus::Ok,
        schema_version: SCREEN_SOR_SCHEMA_VERSION,
        screen_id: graph.id,
        screen_title: graph.title,
        node_count,
        aria_node_count: aria_count,
        z_buffer_bytes: 0,
        sor_sha256: sha,
        summary,
        error: None,
    }
}
