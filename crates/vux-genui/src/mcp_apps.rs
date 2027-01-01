//! **MCP Apps (`SEP-1865` / `ext-apps`, `io.modelcontextprotocol/ui`)** Live JSON-RPC 2.0
//! Guest/Host Bridge, Resource Descriptors, CSP Sandbox Guard & Strict JSON Schema Draft 2020-12
//! Exporters for LLM Constrained Decoding (`VUX-SPEC-09` ADR-21 + `VUX-SPEC-14` §1.1.3).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vux_math::Sha256Hasher;
use vux_runtime::build_accesskit_tree_update;

use crate::a2ui::{
    A2UI_LEGACY_VUX_MIME, A2UI_OFFICIAL_MIME, A2uiMessage, A2uiSurface, A2uiTheme,
    MAX_JSON_VALUE_BYTES, MAX_JSON_VALUE_DEPTH, MAX_JSON_VALUE_NODES, MAX_QUEUED_CALLS,
    check_json_value_budget, is_private_ipv4, is_private_ipv6,
};
use crate::agui::AguiStreamSession;
use crate::gate::{GenUiVerificationGate, VerificationGateFailure, VerifiedSurfaceReceipt};
use crate::streaming::auto_close_partial_json;

/// MCP Apps SEP-1865 protocol revision identifier (`VUX-SPEC-14` §1.1.3).
pub const MCP_APPS_PROTOCOL_VERSION: &str = "2026-01-26";
/// Maximum model-context updates retained per [`McpAppsBridge`] instance.
pub const MAX_MCP_MODEL_CONTEXT_ENTRIES: usize = 64;

fn default_mcp_protocol_version() -> String {
    String::from(MCP_APPS_PROTOCOL_VERSION)
}

fn default_display_modes() -> Vec<McpDisplayMode> {
    vec![
        McpDisplayMode::Inline,
        McpDisplayMode::Fullscreen,
        McpDisplayMode::Pip,
    ]
}

/// Supported MCP Apps SEP-1865 host display presentation modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum McpDisplayMode {
    #[default]
    Inline,
    Fullscreen,
    Pip,
}

/// Strict MCP Apps CSP allowlist (`VUX-SPEC-14` §1.1.3).
/// Defaults to empty allowlists (zero external network fetches permitted unless explicitly allowlisted).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSandboxCsp {
    #[serde(default)]
    pub connect_domains: Vec<String>,
    #[serde(default)]
    pub resource_domains: Vec<String>,
}

impl McpSandboxCsp {
    /// Validates every declared CSP origin against strict public-HTTPS security bounds:
    /// blocks `javascript:`, `data:`, `file:`, `vbscript:`, `http://`, `*` wildcards,
    /// loopback/private/link-local/metadata IPs, userinfo `@`, and control chars.
    pub fn validate(&self) -> Result<(), String> {
        for (field, list) in [
            ("connectDomains", &self.connect_domains),
            ("resourceDomains", &self.resource_domains),
        ] {
            if list.len() > 64 {
                return Err(format!("CSP {field} exceeds 64 allowlisted origins"));
            }
            for origin in list {
                validate_csp_https_origin(field, origin)?;
            }
        }
        Ok(())
    }
}

fn validate_csp_https_origin(field: &str, origin: &str) -> Result<(), String> {
    let trimmed = origin.trim();
    if trimmed.is_empty() || trimmed.len() > 256 {
        return Err(format!("CSP {field}: empty or oversized origin '{trimmed}'"));
    }
    if trimmed
        .bytes()
        .any(|b| b <= 0x20 || b == 0x7f || b == b'\\' || b == b'*')
    {
        return Err(format!(
            "CSP {field}: whitespace, wildcard '*', backslash, or control char forbidden in '{trimmed}'"
        ));
    }
    let lower = trimmed.to_ascii_lowercase();
    for bad in ["javascript:", "data:", "file:", "vbscript:", "blob:", "http://", "ws://"] {
        if lower.starts_with(bad) {
            return Err(format!(
                "CSP {field}: forbidden non-HTTPS scheme '{bad}' in '{trimmed}'"
            ));
        }
    }
    let Some(rest) = lower.strip_prefix("https://") else {
        return Err(format!(
            "CSP {field}: origin '{trimmed}' must start with 'https://'"
        ));
    };
    if rest.is_empty()
        || rest.contains('/')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains('@')
        || rest.contains('%')
    {
        return Err(format!(
            "CSP {field}: origin '{trimmed}' must be a pure https://host[:port] origin without path/query/userinfo"
        ));
    }
    if let Some(after_open) = rest.strip_prefix('[') {
        let Some((ip6_s, tail)) = after_open.split_once(']') else {
            return Err(format!("CSP {field}: malformed IPv6 bracket in '{trimmed}'"));
        };
        if !tail.is_empty() {
            let Some(port) = tail.strip_prefix(':') else {
                return Err(format!("CSP {field}: malformed IPv6 port in '{trimmed}'"));
            };
            if port.parse::<u16>().is_err() {
                return Err(format!("CSP {field}: invalid port in '{trimmed}'"));
            }
        }
        let ip6: std::net::Ipv6Addr = ip6_s
            .parse()
            .map_err(|_| format!("CSP {field}: invalid IPv6 '{ip6_s}'"))?;
        if is_private_ipv6(ip6) {
            return Err(format!(
                "CSP {field}: private/loopback/metadata IPv6 '{ip6}' blocked"
            ));
        }
        return Ok(());
    }
    let host_raw = match rest.rsplit_once(':') {
        Some((h, p)) => {
            if p.parse::<u16>().is_err() {
                return Err(format!("CSP {field}: invalid port '{p}' in '{trimmed}'"));
            }
            h
        }
        None => rest,
    };
    let host = host_raw.trim_end_matches('.');
    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host == "metadata"
        || host == "instance-data"
    {
        return Err(format!(
            "CSP {field}: internal/metadata host '{host}' blocked"
        ));
    }
    if let Ok(ip4) = host.parse::<std::net::Ipv4Addr>() {
        if is_private_ipv4(ip4) {
            return Err(format!(
                "CSP {field}: private/loopback/metadata IPv4 '{ip4}' blocked"
            ));
        }
        return Ok(());
    }
    let parts: Vec<&str> = host.split('.').collect();
    if host.starts_with("0x")
        || host.chars().all(|c| c.is_ascii_digit())
        || (parts.len() <= 4
            && parts.iter().all(|p| {
                !p.is_empty()
                    && (p.chars().all(|c| c.is_ascii_digit())
                        || (p.starts_with("0x")
                            && p.len() > 2
                            && p[2..].chars().all(|c| c.is_ascii_hexdigit())))
            }))
    {
        return Err(format!(
            "CSP {field}: obfuscated numeric IP '{host}' blocked"
        ));
    }
    if !host.contains('.')
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    {
        return Err(format!("CSP {field}: invalid FQDN host '{host}'"));
    }
    Ok(())
}

/// MCP Apps UI capability declaration advertised via `io.modelcontextprotocol/ui`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAppUiCapabilities {
    pub extension_id: String,
    pub supported_mime_types: Vec<String>,
    pub pre_render_equation_gate: bool,
    pub wcag_aa_enforced: bool,
    pub zero_arbitrary_html_js: bool,
    #[serde(default = "default_mcp_protocol_version")]
    pub protocol_version: String,
    #[serde(default = "default_display_modes")]
    pub display_modes: Vec<McpDisplayMode>,
    #[serde(default)]
    pub sandbox_csp: McpSandboxCsp,
}

impl Default for McpAppUiCapabilities {
    fn default() -> Self {
        Self {
            extension_id: String::from("io.modelcontextprotocol/ui"),
            // Official A2UI v1.0 MIME + legacy VectorUX A2UI MIME — zero arbitrary HTML/JS!
            supported_mime_types: vec![
                String::from(A2UI_OFFICIAL_MIME),
                String::from(A2UI_LEGACY_VUX_MIME),
            ],
            pre_render_equation_gate: true,
            wcag_aa_enforced: true,
            zero_arbitrary_html_js: true,
            protocol_version: default_mcp_protocol_version(),
            display_modes: default_display_modes(),
            sandbox_csp: McpSandboxCsp::default(),
        }
    }
}

/// MCP Tool `_meta.ui` block binding a tool response to a `ui://` surface resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolUiMeta {
    pub resource_uri: String,
    pub visibility: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_mode: Option<McpDisplayMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csp: Option<McpSandboxCsp>,
}

/// Complete MCP Apps `resources/read` descriptor for a verified VectorUX GenUI surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAppUiResource {
    pub uri: String,
    pub name: String,
    pub mime_type: String,
    pub tool_meta: McpToolUiMeta,
    pub capabilities: McpAppUiCapabilities,
    pub surface_revision: u64,
    pub payload: Value,
    #[serde(default)]
    pub csp: McpSandboxCsp,
}

/// Result returned by MCP Apps SEP-1865 `ui/initialize`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpUiInitializeResult {
    pub protocol_version: String,
    pub host_capabilities: McpAppUiCapabilities,
    pub display_modes: Vec<McpDisplayMode>,
    pub theme_tokens: A2uiTheme,
    pub pre_render_equation_gate: bool,
    pub sandbox_csp: McpSandboxCsp,
}

/// Descriptor for an App-Provided Tool exposed by a VectorUX guest surface (`ui/tools/list`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAppToolDescriptor {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// Deterministic view-state snapshot for MCP Apps save/restore persistence (`VUX-SPEC-14` §1.1.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpViewStateSnapshot {
    pub surface_id: String,
    pub revision: u64,
    pub display_mode: McpDisplayMode,
    pub scroll_offsets: BTreeMap<String, f32>,
    pub data_model_sha256: String,
    pub state_json: Value,
}

fn sha256_canonical_json(val: &Value) -> String {
    let bytes = serde_json::to_vec(val).unwrap_or_default();
    let mut h = Sha256Hasher::new();
    h.update(b"vux-mcp-view-state/v1");
    h.update(&(bytes.len() as u64).to_le_bytes());
    h.update(&bytes);
    let digest = h.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

/// Transport-agnostic deterministic JSON-RPC 2.0 guest/host bridge implementing MCP Apps
/// `SEP-1865` (`ui/initialize`, `ui/notifications/tool-input*`, `ui/notifications/tool-result`,
/// `ui/size-changed`, `ui/update-model-context`, `ui/set-display-mode`, `ui/tools/list`,
/// `ui/tools/call`, plus view-state persistence & strict CSP enforcement).
pub struct McpAppsBridge {
    session: AguiStreamSession,
    gate: GenUiVerificationGate,
    active_surface_id: String,
    viewport: (f32, f32),
    display_mode: McpDisplayMode,
    sandbox_csp: McpSandboxCsp,
    model_context: Vec<Value>,
    scroll_offsets: BTreeMap<String, f32>,
    initialized: bool,
    invoked_actions: Vec<(String, Value)>,
}

impl McpAppsBridge {
    /// Creates a new MCP Apps bridge bound to `surface`, verifying & sealing it through
    /// [`GenUiVerificationGate::verify_and_seal`] immediately before exposing any tools!
    pub fn new(
        surface: A2uiSurface,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Result<Self, VerificationGateFailure> {
        let mut gate = GenUiVerificationGate::new();
        let _ = gate.verify_and_seal(&surface, viewport_w, viewport_h)?;
        let sid = surface.surface_id.clone();
        let mut session = AguiStreamSession::new();
        session
            .apply_a2ui_message(A2uiMessage::CreateSurface {
                surface_id: surface.surface_id.clone(),
                catalog_id: surface.catalog_id.clone(),
                root_id: surface.root_id.clone(),
                theme: surface.theme.clone(),
            })
            .map_err(|e| VerificationGateFailure::InvalidSurface(crate::a2ui::A2uiError::InvalidProtocolMessage(e.to_string())))?;
        session
            .apply_a2ui_message(A2uiMessage::UpdateComponents {
                surface_id: surface.surface_id.clone(),
                components: surface.components.values().cloned().collect(),
            })
            .map_err(|e| VerificationGateFailure::InvalidSurface(crate::a2ui::A2uiError::InvalidProtocolMessage(e.to_string())))?;
        if !surface.data_model.is_null()
            && surface.data_model != Value::Object(serde_json::Map::new())
        {
            session
                .apply_a2ui_message(A2uiMessage::UpdateDataModel {
                    surface_id: surface.surface_id.clone(),
                    path: String::new(),
                    value: surface.data_model.clone(),
                })
                .map_err(|e| VerificationGateFailure::InvalidSurface(crate::a2ui::A2uiError::InvalidProtocolMessage(e.to_string())))?;
        }
        session
            .verify_surface(&sid, &mut gate, viewport_w, viewport_h)
            .map_err(|e| match e {
                crate::agui::AguiTransactionError::GateRejected { failure, .. } => failure,
                crate::agui::AguiTransactionError::Agui(err) => {
                    VerificationGateFailure::InvalidSurface(
                        crate::a2ui::A2uiError::InvalidProtocolMessage(err.to_string()),
                    )
                }
            })?;

        Ok(Self {
            session,
            gate,
            active_surface_id: sid,
            viewport: (viewport_w, viewport_h),
            display_mode: McpDisplayMode::Inline,
            sandbox_csp: McpSandboxCsp::default(),
            model_context: Vec::new(),
            scroll_offsets: BTreeMap::new(),
            initialized: false,
            invoked_actions: Vec::new(),
        })
    }

    /// Configures and validates the sandbox CSP allowlist (rejects disallowed schemes/wildcards).
    pub fn with_csp(mut self, csp: McpSandboxCsp) -> Result<Self, String> {
        csp.validate()?;
        self.sandbox_csp = csp;
        Ok(self)
    }

    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    pub fn viewport(&self) -> (f32, f32) {
        self.viewport
    }

    pub fn display_mode(&self) -> McpDisplayMode {
        self.display_mode
    }

    pub fn sandbox_csp(&self) -> &McpSandboxCsp {
        &self.sandbox_csp
    }

    pub fn model_context(&self) -> &[Value] {
        &self.model_context
    }

    pub fn invoked_actions(&self) -> &[(String, Value)] {
        &self.invoked_actions
    }

    pub fn active_surface(&self) -> Option<&A2uiSurface> {
        self.session.surface(&self.active_surface_id)
    }

    pub fn current_receipt(&self) -> Option<&VerifiedSurfaceReceipt> {
        self.session
            .verified_surface(&self.active_surface_id, self.viewport.0, self.viewport.1)
            .map(|v| v.receipt())
    }

    pub fn set_scroll_offset(&mut self, component_id: impl Into<String>, offset_y: f32) {
        if offset_y.is_finite() && offset_y >= 0.0 {
            self.scroll_offsets.insert(component_id.into(), offset_y);
        }
    }

    /// Captures a deterministic, SHA-256-sealed view-state snapshot for host persistence.
    pub fn save_view_state(&self) -> Result<McpViewStateSnapshot, String> {
        let surf = self
            .active_surface()
            .ok_or_else(|| format!("missing active surface '{}'", self.active_surface_id))?;
        Ok(McpViewStateSnapshot {
            surface_id: surf.surface_id.clone(),
            revision: surf.revision,
            display_mode: self.display_mode,
            scroll_offsets: self.scroll_offsets.clone(),
            data_model_sha256: sha256_canonical_json(&surf.data_model),
            state_json: surf.data_model.clone(),
        })
    }

    /// Restores a previously saved view-state snapshot after verifying its SHA-256 integrity and
    /// re-running [`GenUiVerificationGate::verify_and_seal`] transactionally.
    pub fn restore_view_state(
        &mut self,
        snapshot: &McpViewStateSnapshot,
    ) -> Result<VerifiedSurfaceReceipt, String> {
        if snapshot.surface_id != self.active_surface_id {
            return Err(format!(
                "view-state snapshot surface '{}' does not match active surface '{}'",
                snapshot.surface_id, self.active_surface_id
            ));
        }
        let expected_hash = sha256_canonical_json(&snapshot.state_json);
        if expected_hash != snapshot.data_model_sha256 {
            return Err(format!(
                "view-state snapshot SHA-256 mismatch (expected {expected_hash}, got {})",
                snapshot.data_model_sha256
            ));
        }
        if snapshot.scroll_offsets.len() > MAX_QUEUED_CALLS {
            return Err(format!(
                "view-state snapshot scroll_offsets count {} exceeds limit ({MAX_QUEUED_CALLS})",
                snapshot.scroll_offsets.len()
            ));
        }
        for (k, &v) in &snapshot.scroll_offsets {
            if !v.is_finite() || v < 0.0 {
                return Err(format!(
                    "view-state snapshot invalid scroll offset for '{k}': {v}"
                ));
            }
        }
        let mut tx = self.session.begin_transaction();
        tx.apply_a2ui_message(A2uiMessage::UpdateDataModel {
            surface_id: self.active_surface_id.clone(),
            path: String::new(),
            value: snapshot.state_json.clone(),
        })
        .map_err(|e| e.to_string())?;
        let receipts = tx
            .verify_and_commit(&mut self.session, &mut self.gate, self.viewport.0, self.viewport.1)
            .map_err(|e| e.to_string())?;
        self.display_mode = snapshot.display_mode;
        self.scroll_offsets = snapshot.scroll_offsets.clone();
        receipts
            .into_iter()
            .next()
            .ok_or_else(|| String::from("restore_view_state produced no verified receipt"))
    }

    /// Returns the deterministic catalog of App-Provided Tools exposed by this VectorUX guest surface.
    pub fn app_tools(&self) -> Vec<McpAppToolDescriptor> {
        vec![
            McpAppToolDescriptor {
                name: String::from("vux.surface.inspect_tree"),
                description: String::from(
                    "Inspect the verified A2UI component tree, viewport, revision, and node count.",
                ),
                input_schema: json!({
                    "$schema": "https://json-schema.org/draft/2020-12/schema",
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {}
                }),
            },
            McpAppToolDescriptor {
                name: String::from("vux.surface.audit_equations"),
                description: String::from(
                    "Return Pre-Render Equation Verification Gate metrics, SHA-256 layout hash, and 0 B Z-buffer proof.",
                ),
                input_schema: json!({
                    "$schema": "https://json-schema.org/draft/2020-12/schema",
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {}
                }),
            },
            McpAppToolDescriptor {
                name: String::from("vux.surface.query_a11y"),
                description: String::from(
                    "Query the compiled AccessKit accessibility tree (roles, labels, descriptions, live regions, bounds).",
                ),
                input_schema: json!({
                    "$schema": "https://json-schema.org/draft/2020-12/schema",
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "role": { "type": "string" }
                    }
                }),
            },
            McpAppToolDescriptor {
                name: String::from("vux.surface.invoke_action"),
                description: String::from(
                    "Dispatch a named declarative action from the guest surface back to the host agent.",
                ),
                input_schema: json!({
                    "$schema": "https://json-schema.org/draft/2020-12/schema",
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["actionName"],
                    "properties": {
                        "actionName": { "type": "string", "minLength": 1 },
                        "context": {}
                    }
                }),
            },
        ]
    }

    /// Dispatches a single JSON-RPC 2.0 request/notification frame and returns the deterministic
    /// JSON-RPC 2.0 response frame (transport-agnostic: ready for PostMessage, stdio, or WS).
    pub fn handle_jsonrpc(&mut self, request: &Value) -> Value {
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        if request.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return jsonrpc_err(id, -32600, "Invalid Request: missing jsonrpc='2.0'", None);
        }
        let Some(method) = request.get("method").and_then(Value::as_str) else {
            return jsonrpc_err(id, -32600, "Invalid Request: missing method", None);
        };
        let params = request.get("params").cloned().unwrap_or_else(|| json!({}));

        match method {
            "ui/initialize" => self.handle_initialize(id, &params),
            "ui/notifications/tool-input" => self.handle_tool_input(id, &params),
            "ui/notifications/tool-input-partial" => self.handle_tool_input_partial(id, &params),
            "ui/notifications/tool-result" => self.handle_tool_result(id, &params),
            "ui/size-changed" => self.handle_size_changed(id, &params),
            "ui/update-model-context" => self.handle_update_model_context(id, &params),
            "ui/set-display-mode" => self.handle_set_display_mode(id, &params),
            "ui/tools/list" => jsonrpc_ok(id, json!({ "tools": self.app_tools() })),
            "ui/tools/call" => self.handle_tool_call(id, &params),
            other => jsonrpc_err(id, -32601, &format!("Method not found: '{other}'"), None),
        }
    }

    fn handle_initialize(&mut self, id: Value, params: &Value) -> Value {
        if let Some(csp_val) = params.get("csp") {
            match serde_json::from_value::<McpSandboxCsp>(csp_val.clone()) {
                Ok(csp) => {
                    if let Err(reason) = csp.validate() {
                        return jsonrpc_err(id, -32602, &reason, None);
                    }
                    self.sandbox_csp = csp;
                }
                Err(e) => {
                    return jsonrpc_err(id, -32602, &format!("invalid csp params: {e}"), None);
                }
            }
        }
        self.initialized = true;
        let theme = self
            .active_surface()
            .map(|s| s.theme.clone())
            .unwrap_or_default();
        let caps = McpAppUiCapabilities {
            sandbox_csp: self.sandbox_csp.clone(),
            ..McpAppUiCapabilities::default()
        };
        let res = McpUiInitializeResult {
            protocol_version: String::from(MCP_APPS_PROTOCOL_VERSION),
            host_capabilities: caps,
            display_modes: default_display_modes(),
            theme_tokens: theme,
            pre_render_equation_gate: true,
            sandbox_csp: self.sandbox_csp.clone(),
        };
        jsonrpc_ok(id, serde_json::to_value(res).unwrap_or(Value::Null))
    }

    fn apply_gated_data_update(&mut self, path: &str, value: Value) -> Result<VerifiedSurfaceReceipt, Value> {
        let mut tx = self.session.begin_transaction();
        tx.apply_a2ui_message(A2uiMessage::UpdateDataModel {
            surface_id: self.active_surface_id.clone(),
            path: path.to_string(),
            value,
        })
        .map_err(|e| json!({ "detail": e.to_string() }))?;
        let receipts = tx
            .verify_and_commit(&mut self.session, &mut self.gate, self.viewport.0, self.viewport.1)
            .map_err(|e| match e {
                crate::agui::AguiTransactionError::GateRejected {
                    failure: VerificationGateFailure::Rejected { feedback, .. },
                    ..
                } => serde_json::to_value(&*feedback).unwrap_or_else(|_| json!({})),
                other => json!({ "detail": other.to_string() }),
            })?;
        receipts
            .into_iter()
            .next()
            .ok_or_else(|| json!({ "detail": "surface verification produced no receipt" }))
    }

    fn handle_tool_input(&mut self, id: Value, params: &Value) -> Value {
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| params.clone());
        match self.apply_gated_data_update("/toolInput", args) {
            Ok(receipt) => jsonrpc_ok(id, json!({ "applied": true, "receipt": receipt })),
            Err(data) => jsonrpc_err(id, -32001, "tool-input rejected by Pre-Render Gate", Some(data)),
        }
    }

    fn handle_tool_input_partial(&mut self, id: Value, params: &Value) -> Value {
        let parsed = if let Some(partial_str) = params.get("partialJson").and_then(Value::as_str) {
            match auto_close_partial_json(partial_str) {
                Some(v) => v,
                None => {
                    return jsonrpc_ok(
                        id,
                        json!({
                            "applied": false,
                            "partialBuffered": true,
                            "receipt": self.current_receipt()
                        }),
                    );
                }
            }
        } else {
            params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| params.clone())
        };
        match self.apply_gated_data_update("/toolInputPartial", parsed) {
            Ok(receipt) => jsonrpc_ok(
                id,
                json!({ "applied": true, "partialBuffered": false, "receipt": receipt }),
            ),
            Err(data) => jsonrpc_err(
                id,
                -32001,
                "tool-input-partial rejected by Pre-Render Gate",
                Some(data),
            ),
        }
    }

    fn handle_tool_result(&mut self, id: Value, params: &Value) -> Value {
        let result_val = params
            .get("result")
            .cloned()
            .unwrap_or_else(|| params.clone());
        match self.apply_gated_data_update("/toolResult", result_val) {
            Ok(receipt) => jsonrpc_ok(id, json!({ "applied": true, "receipt": receipt })),
            Err(data) => jsonrpc_err(
                id,
                -32001,
                "tool-result rejected by Pre-Render Gate",
                Some(data),
            ),
        }
    }

    fn handle_size_changed(&mut self, id: Value, params: &Value) -> Value {
        let Some(w) = params.get("width").and_then(Value::as_f64).map(|v| v as f32) else {
            return jsonrpc_err(id, -32602, "ui/size-changed requires numeric width", None);
        };
        let Some(h) = params.get("height").and_then(Value::as_f64).map(|v| v as f32) else {
            return jsonrpc_err(id, -32602, "ui/size-changed requires numeric height", None);
        };
        if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 || w > 16_384.0 || h > 16_384.0 {
            return jsonrpc_err(
                id,
                -32602,
                &format!("ui/size-changed viewport {w}x{h} out of finite bounds (0, 16384]"),
                None,
            );
        }
        match self
            .session
            .verify_surface(&self.active_surface_id, &mut self.gate, w, h)
        {
            Ok(verified) => {
                let receipt = verified.receipt().clone();
                self.viewport = (w, h);
                jsonrpc_ok(
                    id,
                    json!({
                        "verified": true,
                        "viewport": [w, h],
                        "receipt": receipt
                    }),
                )
            }
            Err(crate::agui::AguiTransactionError::GateRejected {
                failure: VerificationGateFailure::Rejected { feedback, .. },
                ..
            }) => jsonrpc_err(
                id,
                -32001,
                "ui/size-changed rejected by Pre-Render Equation Gate",
                Some(serde_json::to_value(&*feedback).unwrap_or(Value::Null)),
            ),
            Err(other) => jsonrpc_err(id, -32001, &other.to_string(), None),
        }
    }

    fn handle_update_model_context(&mut self, id: Value, params: &Value) -> Value {
        let ctx_val = params
            .get("context")
            .cloned()
            .unwrap_or_else(|| params.clone());
        if let Err(reason) = check_json_value_budget(
            &ctx_val,
            0,
            MAX_JSON_VALUE_NODES,
            MAX_JSON_VALUE_BYTES,
            MAX_JSON_VALUE_DEPTH,
        ) {
            return jsonrpc_err(id, -32602, &reason, None);
        }
        if self.model_context.len() >= MAX_MCP_MODEL_CONTEXT_ENTRIES {
            self.model_context.remove(0);
        }
        self.model_context.push(ctx_val);
        jsonrpc_ok(
            id,
            json!({
                "accepted": true,
                "contextCount": self.model_context.len()
            }),
        )
    }

    fn handle_set_display_mode(&mut self, id: Value, params: &Value) -> Value {
        let Some(mode_val) = params.get("mode") else {
            return jsonrpc_err(id, -32602, "ui/set-display-mode requires 'mode'", None);
        };
        match serde_json::from_value::<McpDisplayMode>(mode_val.clone()) {
            Ok(mode) => {
                self.display_mode = mode;
                jsonrpc_ok(id, json!({ "displayMode": mode }))
            }
            Err(_) => jsonrpc_err(
                id,
                -32602,
                "invalid display mode (expected 'inline', 'fullscreen', or 'pip')",
                None,
            ),
        }
    }

    fn handle_tool_call(&mut self, id: Value, params: &Value) -> Value {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return jsonrpc_err(id, -32602, "ui/tools/call requires 'name'", None);
        };
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));

        match name {
            "vux.surface.inspect_tree" => {
                let Some(surf) = self.active_surface() else {
                    return jsonrpc_err(id, -32002, "no active surface", None);
                };
                let Some(verified) = self.session.verified_surface(
                    &self.active_surface_id,
                    self.viewport.0,
                    self.viewport.1,
                ) else {
                    return jsonrpc_err(id, -32002, "active surface has no valid sealed verification", None);
                };
                let comp_ids: Vec<&str> = surf.components.keys().map(String::as_str).collect();
                jsonrpc_ok(
                    id,
                    json!({
                        "surfaceId": surf.surface_id,
                        "catalogId": surf.catalog_id,
                        "rootId": surf.root_id,
                        "revision": surf.revision,
                        "viewport": [self.viewport.0, self.viewport.1],
                        "displayMode": self.display_mode,
                        "componentCount": surf.components.len(),
                        "loweredNodeCount": verified.tree().nodes.len(),
                        "componentIds": comp_ids
                    }),
                )
            }
            "vux.surface.audit_equations" => {
                let Some(verified) = self.session.verified_surface(
                    &self.active_surface_id,
                    self.viewport.0,
                    self.viewport.1,
                ) else {
                    return jsonrpc_err(id, -32002, "active surface has no valid sealed verification", None);
                };
                let receipt = verified.receipt();
                jsonrpc_ok(
                    id,
                    json!({
                        "passed": verified.audit().passed,
                        "surfaceId": receipt.surface_id,
                        "revision": receipt.revision,
                        "checkedNodes": receipt.checked_nodes,
                        "a11yNodeCount": receipt.a11y_node_count,
                        "viewport": receipt.viewport,
                        "layoutSha256": receipt.layout_sha256,
                        "zBufferBytes": 0,
                        "violationCount": verified.audit().violations.len()
                    }),
                )
            }
            "vux.surface.query_a11y" => {
                let Some(verified) = self.session.verified_surface(
                    &self.active_surface_id,
                    self.viewport.0,
                    self.viewport.1,
                ) else {
                    return jsonrpc_err(id, -32002, "active surface has no valid sealed verification", None);
                };
                let role_filter = args.get("role").and_then(Value::as_str);
                let update = build_accesskit_tree_update(verified.tree(), verified.layout());
                let nodes: Vec<Value> = update
                    .nodes
                    .iter()
                    .filter(|(_, n)| {
                        role_filter
                            .is_none_or(|rf| format!("{:?}", n.role()).eq_ignore_ascii_case(rf))
                    })
                    .map(|(nid, n)| {
                        let bounds = n.bounds().map(|b| json!([b.x0, b.y0, b.x1, b.y1]));
                        json!({
                            "nodeId": nid.0,
                            "role": format!("{:?}", n.role()),
                            "label": n.label(),
                            "description": n.description(),
                            "live": n.live().map(|l| format!("{l:?}")),
                            "bounds": bounds
                        })
                    })
                    .collect();
                jsonrpc_ok(
                    id,
                    json!({
                        "focusNodeId": update.focus.0,
                        "nodeCount": nodes.len(),
                        "nodes": nodes
                    }),
                )
            }
            "vux.surface.invoke_action" => {
                let Some(action_name) = args.get("actionName").and_then(Value::as_str) else {
                    return jsonrpc_err(
                        id,
                        -32602,
                        "vux.surface.invoke_action requires 'actionName'",
                        None,
                    );
                };
                if action_name.trim().is_empty() {
                    return jsonrpc_err(
                        id,
                        -32602,
                        "vux.surface.invoke_action requires non-empty 'actionName'",
                        None,
                    );
                }
                let context = args.get("context").cloned().unwrap_or_else(|| json!({}));
                if let Err(reason) = check_json_value_budget(
                    &context,
                    0,
                    MAX_JSON_VALUE_NODES,
                    MAX_JSON_VALUE_BYTES,
                    MAX_JSON_VALUE_DEPTH,
                ) {
                    return jsonrpc_err(id, -32602, &reason, None);
                }
                if self.invoked_actions.len() >= MAX_QUEUED_CALLS {
                    self.invoked_actions.remove(0);
                }
                self.invoked_actions
                    .push((action_name.to_string(), context.clone()));
                jsonrpc_ok(
                    id,
                    json!({
                        "dispatched": true,
                        "surfaceId": self.active_surface_id,
                        "actionName": action_name,
                        "context": context
                    }),
                )
            }
            other => jsonrpc_err(id, -32601, &format!("Unknown app tool: '{other}'"), None),
        }
    }
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

fn jsonrpc_err(id: Value, code: i32, message: &str, data: Option<Value>) -> Value {
    let mut err = serde_json::Map::new();
    err.insert(String::from("code"), json!(code));
    err.insert(String::from("message"), json!(message));
    if let Some(d) = data {
        err.insert(String::from("data"), d);
    }
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": Value::Object(err)
    })
}

/// RFC 3986 percent-encoding for URI segments so distinct IDs (e.g. `a/b` vs `a_b`) and
/// dot-segments (`"."`, `".."`) NEVER collide or perform path traversal.
fn percent_encode_uri_segment(raw: &str) -> String {
    if raw == "." {
        return String::from("%2E");
    }
    if raw == ".." {
        return String::from("%2E%2E");
    }
    let mut out = String::with_capacity(raw.len());
    for &b in raw.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Builds a compliant MCP Apps `ui://<namespace>/<surface_id>` resource descriptor from an A2UI surface.
pub fn mcp_resource_for_surface(namespace: &str, surface: &A2uiSurface) -> McpAppUiResource {
    let enc_ns = percent_encode_uri_segment(namespace);
    let enc_id = percent_encode_uri_segment(&surface.surface_id);
    let uri = format!(
        "ui://{}/{}",
        if enc_ns.is_empty() { "vectorux" } else { &enc_ns },
        if enc_id.is_empty() { "surface" } else { &enc_id }
    );
    McpAppUiResource {
        uri: uri.clone(),
        name: format!("VectorUX Surface: {}", surface.surface_id),
        mime_type: String::from(A2UI_OFFICIAL_MIME),
        tool_meta: McpToolUiMeta {
            resource_uri: uri,
            visibility: vec![String::from("model"), String::from("app")],
            display_mode: Some(McpDisplayMode::Inline),
            csp: Some(McpSandboxCsp::default()),
        },
        capabilities: McpAppUiCapabilities::default(),
        surface_revision: surface.revision,
        payload: serde_json::to_value(surface).unwrap_or(Value::Null),
        csp: McpSandboxCsp::default(),
    }
}

/// Exports a complete, strict **JSON Schema Draft 2020-12** for the VectorUX A2UI v1.0 catalog
/// covering ALL 6 `A2uiMessage` types and ALL 21 `A2uiCatalogKind` component variants with
/// `additionalProperties: false` per branch so constrained-decoding LLMs cannot hallucinate fields.
pub fn export_a2ui_json_schema() -> Value {
    let message_variants = vec![
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["type", "surfaceId", "rootId"],
            "properties": {
                "type": { "const": "createSurface" },
                "surfaceId": { "type": "string", "minLength": 1 },
                "catalogId": { "type": "string", "minLength": 1, "default": "vectorux.standard.v1" },
                "rootId": { "type": "string", "minLength": 1 },
                "theme": { "$ref": "#/$defs/theme" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["type", "surfaceId", "components"],
            "properties": {
                "type": { "const": "updateComponents" },
                "surfaceId": { "type": "string", "minLength": 1 },
                "components": {
                    "type": "array",
                    "maxItems": 2048,
                    "items": { "$ref": "#/$defs/component" }
                }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["type", "surfaceId", "value"],
            "properties": {
                "type": { "const": "updateDataModel" },
                "surfaceId": { "type": "string", "minLength": 1 },
                "path": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                "value": {}
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["type", "surfaceId"],
            "properties": {
                "type": { "const": "deleteSurface" },
                "surfaceId": { "type": "string", "minLength": 1 }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["type", "surfaceId", "callId", "functionName"],
            "properties": {
                "type": { "const": "callRendererFunction" },
                "surfaceId": { "type": "string", "minLength": 1 },
                "callId": { "type": "string", "minLength": 1 },
                "functionName": { "type": "string", "minLength": 1 },
                "args": {}
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["type", "surfaceId", "actionName"],
            "properties": {
                "type": { "const": "callAgentFunction" },
                "surfaceId": { "type": "string", "minLength": 1 },
                "actionName": { "type": "string", "minLength": 1 },
                "context": {}
            }
        }),
    ];

    let mut component_variants = vec![
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Column" },
                "children": { "type": "array", "items": { "type": "string", "minLength": 1 } },
                "gap": { "type": "number", "minimum": 0, "maximum": 100000 },
                "padding": { "type": "number", "minimum": 0, "maximum": 100000 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Row" },
                "children": { "type": "array", "items": { "type": "string", "minLength": 1 } },
                "gap": { "type": "number", "minimum": 0, "maximum": 100000 },
                "justify": { "enum": ["start", "center", "end", "spaceBetween", "space-between", "spaceAround", "space-around"] },
                "align": { "enum": ["stretch", "start", "center", "end"] },
                "wrap": { "type": "boolean" },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "ScrollView" },
                "children": { "type": "array", "items": { "type": "string", "minLength": 1 } },
                "gap": { "type": "number", "minimum": 0, "maximum": 100000 },
                "height": { "type": "number", "exclusiveMinimum": 0, "maximum": 100000 },
                "padding": { "type": "number", "minimum": 0, "maximum": 100000 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Grid" },
                "children": { "type": "array", "items": { "type": "string", "minLength": 1 } },
                "columns": { "type": "integer", "minimum": 1, "maximum": 24 },
                "gap": { "type": "number", "minimum": 0, "maximum": 100000 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Card" },
                "children": { "type": "array", "items": { "type": "string", "minLength": 1 } },
                "gap": { "type": "number", "minimum": 0, "maximum": 100000 },
                "padding": { "type": "number", "minimum": 0, "maximum": 100000 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "text"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Text" },
                "text": { "$ref": "#/$defs/textValue" },
                "variant": { "enum": ["h1", "headline", "h2", "title", "body", "caption", "muted"] },
                "color": { "$ref": "#/$defs/rgba8" },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "label"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Badge" },
                "label": { "$ref": "#/$defs/textValue" },
                "background": { "$ref": "#/$defs/rgba8" },
                "color": { "$ref": "#/$defs/rgba8" },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "label", "action"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Button" },
                "label": { "$ref": "#/$defs/textValue" },
                "action": { "type": "string", "minLength": 1 },
                "background": { "$ref": "#/$defs/rgba8" },
                "color": { "$ref": "#/$defs/rgba8" },
                "width": { "type": "number", "minimum": 24, "maximum": 100000 },
                "height": { "type": "number", "minimum": 24, "maximum": 100000 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "label"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "CheckBox" },
                "label": { "$ref": "#/$defs/textValue" },
                "checked": { "type": "boolean" },
                "checkedPath": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "label"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Switch" },
                "label": { "$ref": "#/$defs/textValue" },
                "checked": { "type": "boolean" },
                "checkedPath": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "TextField" },
                "value": { "$ref": "#/$defs/textValue" },
                "placeholder": { "type": "string", "maxLength": 16384 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "label"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Slider" },
                "label": { "$ref": "#/$defs/textValue" },
                "value": { "type": "number" },
                "valuePath": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                "min": { "type": "number" },
                "max": { "type": "number" },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Progress" },
                "value": { "type": "number", "minimum": 0 },
                "valuePath": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                "max": { "type": "number", "exclusiveMinimum": 0 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Divider" },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "title"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Modal" },
                "title": { "$ref": "#/$defs/textValue" },
                "open": { "type": "boolean" },
                "children": { "type": "array", "items": { "type": "string", "minLength": 1 } },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "SplatView" },
                "sourceUri": { "type": "string", "maxLength": 16384 },
                "inlineSplats3d": {
                    "type": "array",
                    "maxItems": 4096,
                    "items": { "$ref": "#/$defs/splat3d" }
                },
                "inlineSplats2d": {
                    "type": "array",
                    "maxItems": 4096,
                    "items": { "$ref": "#/$defs/splat2d" }
                },
                "mode": {
                    "type": "string",
                    "enum": [
                        "data_field_additive", "data_field_oit", "radiance_3d",
                        "image_2d", "planar_disk_2d", "splat_3d", "splat_2d",
                        "splat_point", "wireframe", "hybrid"
                    ]
                },
                "wireframe": { "type": "boolean" },
                "wireframeBudget": { "type": "integer", "minimum": 0, "maximum": 250000 },
                "maxSplats": { "type": "integer", "minimum": 1, "maximum": 2000000 },
                "slicePlane": {
                    "type": "array",
                    "minItems": 4,
                    "maxItems": 4,
                    "items": { "type": "number" }
                },
                "camera": { "$ref": "#/$defs/splatCamera" },
                "a11ySummary": { "type": "string", "minLength": 1, "maxLength": 16384 },
                "overlayChildren": { "type": "array", "items": { "type": "string", "minLength": 1 } },
                "overlayScrimColor": { "$ref": "#/$defs/rgba8" },
                "peakLumaEstimate": { "type": "number", "minimum": 0.0, "maximum": 1.0 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "columns"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Table" },
                "columns": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 32,
                    "items": { "$ref": "#/$defs/tableColumn" }
                },
                "rows": {
                    "type": "array",
                    "maxItems": 4096,
                    "items": {
                        "type": "array",
                        "maxItems": 32,
                        "items": { "$ref": "#/$defs/textValue" }
                    }
                },
                "rowsPath": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                "editable": { "type": "boolean" },
                "filterQuery": { "type": "string", "maxLength": 1024 },
                "rowHeight": { "type": "number", "minimum": 18, "maximum": 120 },
                "height": { "type": "number", "exclusiveMinimum": 0, "maximum": 100000 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "items"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "TreeView" },
                "items": {
                    "type": "array",
                    "maxItems": 1024,
                    "items": { "$ref": "#/$defs/treeItem" }
                },
                "selected": { "type": "string", "maxLength": 16384 },
                "selectedPath": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                "height": { "type": "number", "exclusiveMinimum": 0, "maximum": 100000 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "tabs"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Tabs" },
                "tabs": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 32,
                    "items": { "$ref": "#/$defs/textValue" }
                },
                "active": { "type": "integer", "minimum": 0, "maximum": 31 },
                "activePath": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "label", "options"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Select" },
                "label": { "$ref": "#/$defs/textValue" },
                "options": {
                    "type": "array",
                    "maxItems": 256,
                    "items": { "type": "string", "maxLength": 16384 }
                },
                "selected": { "type": "integer", "minimum": 0, "maximum": 255 },
                "selectedPath": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                "placeholder": { "type": "string", "maxLength": 16384 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["id", "component", "label", "options"],
            "properties": {
                "id": { "type": "string", "minLength": 1 },
                "component": { "const": "Combobox" },
                "label": { "$ref": "#/$defs/textValue" },
                "options": {
                    "type": "array",
                    "maxItems": 256,
                    "items": { "type": "string", "maxLength": 16384 }
                },
                "selected": { "type": "integer", "minimum": 0, "maximum": 255 },
                "query": { "type": "string", "maxLength": 16384 },
                "queryPath": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                "placeholder": { "type": "string", "maxLength": 16384 },
                "visible": { "type": "boolean" },
                "layout": { "$ref": "#/$defs/layoutOverride" }
            }
        }),
    ];

    for branch in &mut component_variants {
        if let Some(props) = branch.get_mut("properties").and_then(Value::as_object_mut) {
            props.insert(
                String::from("@checks"),
                json!({ "type": "array", "maxItems": 16, "items": { "$ref": "#/$defs/checkRule" } }),
            );
            props.insert(
                String::from("@accessibility"),
                json!({ "$ref": "#/$defs/accessibilityOverride" }),
            );
            props.insert(
                String::from("@catalogId"),
                json!({ "enum": ["vectorux.standard.v1", "a2ui.standard.v1"] }),
            );
        }
    }

    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://vectorux.dev/schemas/a2ui-v1.0-catalog.schema.json",
        "title": "VectorUX A2UI v1.0 Verified Surface Envelope",
        "type": "object",
        "additionalProperties": false,
        "required": ["version", "messages"],
        "properties": {
            "version": { "type": "string", "const": "1.0" },
            "messages": {
                "type": "array",
                "minItems": 1,
                "items": { "oneOf": message_variants }
            }
        },
        "$defs": {
            "rgba8": {
                "type": "array",
                "minItems": 4,
                "maxItems": 4,
                "items": { "type": "integer", "minimum": 0, "maximum": 255 }
            },
            "theme": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "background": { "$ref": "#/$defs/rgba8" },
                    "surface": { "$ref": "#/$defs/rgba8" },
                    "primary": { "$ref": "#/$defs/rgba8" },
                    "text": { "$ref": "#/$defs/rgba8" },
                    "mutedText": { "$ref": "#/$defs/rgba8" },
                    "border": { "$ref": "#/$defs/rgba8" }
                }
            },
            "textValue": {
                "oneOf": [
                    { "type": "string", "maxLength": 16384 },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["path"],
                        "properties": {
                            "path": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" }
                        }
                    },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["@path"],
                        "properties": {
                            "@path": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" }
                        }
                    },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["@index"],
                        "properties": {
                            "@index": { "type": "boolean" }
                        }
                    },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["@call"],
                        "properties": {
                            "@call": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["function", "args"],
                                "properties": {
                                    "function": { "enum": ["formatNumber", "upper", "lower", "concat", "coalesce"] },
                                    "args": { "type": "array", "minItems": 1, "maxItems": 16 }
                                }
                            }
                        }
                    }
                ]
            },
            "checkRule": {
                "oneOf": [
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["rule", "@path"],
                        "properties": {
                            "rule": { "enum": ["required", "nonEmpty"] },
                            "@path": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                            "message": { "type": "string" }
                        }
                    },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["rule", "@path", "min"],
                        "properties": {
                            "rule": { "const": "minLength" },
                            "@path": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                            "min": { "type": "integer", "minimum": 0 },
                            "message": { "type": "string" }
                        }
                    },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["rule", "@path", "max"],
                        "properties": {
                            "rule": { "const": "maxLength" },
                            "@path": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                            "max": { "type": "integer", "minimum": 0 },
                            "message": { "type": "string" }
                        }
                    },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["rule", "@path", "min", "max"],
                        "properties": {
                            "rule": { "const": "range" },
                            "@path": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                            "min": { "type": "number" },
                            "max": { "type": "number" },
                            "message": { "type": "string" }
                        }
                    }
                ]
            },
            "accessibilityOverride": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "label": { "type": "string", "maxLength": 16384 },
                    "description": { "type": "string", "maxLength": 16384 },
                    "live": { "enum": ["off", "polite", "assertive"] },
                    "roleHint": { "type": "string", "maxLength": 64 }
                }
            },
            "layoutOverride": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "width": { "type": "number", "exclusiveMinimum": 0, "maximum": 100000 },
                    "height": { "type": "number", "exclusiveMinimum": 0, "maximum": 100000 },
                    "minWidth": { "type": "number", "minimum": 24, "maximum": 100000 },
                    "minHeight": { "type": "number", "minimum": 24, "maximum": 100000 },
                    "margin": {
                        "type": "array",
                        "minItems": 4,
                        "maxItems": 4,
                        "items": { "type": "number", "minimum": 0, "maximum": 100000 }
                    },
                    "background": { "$ref": "#/$defs/rgba8" }
                }
            },
            "splat3d": {
                "type": "object",
                "additionalProperties": false,
                "required": ["center", "scale", "rotQuat", "opacity"],
                "properties": {
                    "center": { "type": "array", "minItems": 3, "maxItems": 3, "items": { "type": "number" } },
                    "scale": { "type": "array", "minItems": 3, "maxItems": 3, "items": { "type": "number", "exclusiveMinimum": 0 } },
                    "rotQuat": { "type": "array", "minItems": 4, "maxItems": 4, "items": { "type": "number" } },
                    "opacity": { "type": "number", "minimum": 0.0, "maximum": 1.0 },
                    "color": { "type": "array", "minItems": 4, "maxItems": 4, "items": { "type": "number" } }
                }
            },
            "splat2d": {
                "type": "object",
                "additionalProperties": false,
                "required": ["center", "cov2d", "opacity"],
                "properties": {
                    "center": { "type": "array", "minItems": 2, "maxItems": 2, "items": { "type": "number" } },
                    "cov2d": { "type": "array", "minItems": 3, "maxItems": 3, "items": { "type": "number" } },
                    "color": { "type": "array", "minItems": 4, "maxItems": 4, "items": { "type": "number" } },
                    "opacity": { "type": "number", "minimum": 0.0, "maximum": 1.0 }
                }
            },
            "splatCamera": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "eye": { "type": "array", "minItems": 3, "maxItems": 3, "items": { "type": "number" } },
                    "target": { "type": "array", "minItems": 3, "maxItems": 3, "items": { "type": "number" } },
                    "up": { "type": "array", "minItems": 3, "maxItems": 3, "items": { "type": "number" } },
                    "fovYRad": { "type": "number", "exclusiveMinimum": 0.0, "maximum": core::f64::consts::PI },
                    "zNear": { "type": "number", "exclusiveMinimum": 0.0 },
                    "zFar": { "type": "number", "exclusiveMinimum": 0.0 },
                    "orthographic": { "type": "boolean" }
                }
            },
            "tableColumn": {
                "type": "object",
                "additionalProperties": false,
                "required": ["title"],
                "properties": {
                    "title": { "type": "string", "minLength": 1, "maxLength": 16384 },
                    "width": { "type": "number", "minimum": 40, "maximum": 1200 },
                    "sortable": { "type": "boolean" }
                }
            },
            "treeItem": {
                "type": "object",
                "additionalProperties": false,
                "required": ["id", "label"],
                "properties": {
                    "id": { "type": "string", "minLength": 1, "maxLength": 16384 },
                    "label": { "$ref": "#/$defs/textValue" },
                    "depth": { "type": "integer", "minimum": 0, "maximum": 32 },
                    "hasChildren": { "type": "boolean" },
                    "expanded": { "type": "boolean" }
                }
            },
            "component": {
                "type": "object",
                "required": ["id", "component"],
                "properties": {
                    "id": { "type": "string", "minLength": 1 },
                    "component": {
                        "enum": [
                            "Column", "Row", "ScrollView", "Grid", "Card", "Text", "Badge",
                            "Button", "CheckBox", "Switch", "TextField", "Slider",
                            "Progress", "Divider", "Modal", "SplatView",
                            "Table", "TreeView", "Tabs", "Select", "Combobox"
                        ]
                    },
                    "visible": { "type": "boolean" },
                    "layout": { "$ref": "#/$defs/layoutOverride" },
                    "@checks": { "type": "array", "maxItems": 16, "items": { "$ref": "#/$defs/checkRule" } },
                    "@accessibility": { "$ref": "#/$defs/accessibilityOverride" },
                    "@catalogId": { "enum": ["vectorux.standard.v1", "a2ui.standard.v1"] }
                },
                "oneOf": component_variants
            }
        }
    })
}

/// Exports a strict **JSON Schema Draft 2020-12** matching the official late-2026 externally-tagged
/// Google **A2UI v1.0** wire format (`{"version":"1.0","createSurface":{...}}`, `updateComponents`,
/// `updateDataModel`, `deleteSurface`, `callRendererFunction`, `callAgentFunction`) including
/// `@catalogId`, `@path`, `@call`, `@index`, `@checks`, and `@accessibility` across all 21 components.
pub fn export_a2ui_v1_wire_json_schema() -> Value {
    let base = export_a2ui_json_schema();
    let defs = base["$defs"].clone();

    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://vectorux.dev/schemas/a2ui-v1.0-wire.schema.json",
        "title": "Google A2UI v1.0 Official Externally-Tagged Wire Message (VectorUX Verified)",
        "oneOf": [
            {
                "type": "object",
                "additionalProperties": false,
                "required": ["version", "createSurface"],
                "properties": {
                    "version": { "const": "1.0" },
                    "createSurface": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["surfaceId", "rootId"],
                        "properties": {
                            "surfaceId": { "type": "string", "minLength": 1 },
                            "@catalogId": { "enum": ["vectorux.standard.v1", "a2ui.standard.v1"] },
                            "rootId": { "type": "string", "minLength": 1 },
                            "theme": { "$ref": "#/$defs/theme" }
                        }
                    }
                }
            },
            {
                "type": "object",
                "additionalProperties": false,
                "required": ["version", "updateComponents"],
                "properties": {
                    "version": { "const": "1.0" },
                    "updateComponents": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["surfaceId", "components"],
                        "properties": {
                            "surfaceId": { "type": "string", "minLength": 1 },
                            "components": {
                                "type": "array",
                                "maxItems": 2048,
                                "items": { "$ref": "#/$defs/component" }
                            }
                        }
                    }
                }
            },
            {
                "type": "object",
                "additionalProperties": false,
                "required": ["version", "updateDataModel"],
                "properties": {
                    "version": { "const": "1.0" },
                    "updateDataModel": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["surfaceId", "value"],
                        "properties": {
                            "surfaceId": { "type": "string", "minLength": 1 },
                            "path": { "type": "string", "pattern": "^(/([^~/]|~[01])*)*$" },
                            "value": {}
                        }
                    }
                }
            },
            {
                "type": "object",
                "additionalProperties": false,
                "required": ["version", "deleteSurface"],
                "properties": {
                    "version": { "const": "1.0" },
                    "deleteSurface": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["surfaceId"],
                        "properties": {
                            "surfaceId": { "type": "string", "minLength": 1 }
                        }
                    }
                }
            },
            {
                "type": "object",
                "additionalProperties": false,
                "required": ["version", "callRendererFunction"],
                "properties": {
                    "version": { "const": "1.0" },
                    "callRendererFunction": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["surfaceId", "callId", "function"],
                        "properties": {
                            "surfaceId": { "type": "string", "minLength": 1 },
                            "callId": { "type": "string", "minLength": 1 },
                            "function": { "type": "string", "minLength": 1 },
                            "args": {}
                        }
                    }
                }
            },
            {
                "type": "object",
                "additionalProperties": false,
                "required": ["version", "callAgentFunction"],
                "properties": {
                    "version": { "const": "1.0" },
                    "callAgentFunction": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["surfaceId", "function"],
                        "properties": {
                            "surfaceId": { "type": "string", "minLength": 1 },
                            "callId": { "type": "string" },
                            "function": { "type": "string", "minLength": 1 },
                            "args": {}
                        }
                    }
                }
            }
        ],
        "$defs": defs
    })
}
