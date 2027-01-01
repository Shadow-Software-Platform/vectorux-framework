//! Google **A2UI v1.0** Declarative Component Catalog, Surface Registry & `UiTree` Lowering
//! (`VUX-SPEC-09` ADR-21).
//!
//! Supports:
//! - `createSurface` / `updateComponents` / `updateDataModel` / `deleteSurface`
//! - Bidirectional `callRendererFunction` / `callAgentFunction`
//! - Strict RFC 6901 JSON-Pointer data-model bindings (`{"path": "/metrics/cpu"}` & `"{/metrics/cpu}"`)
//! - Strictly typed component catalog with DAG-bomb, depth, node-count, and float-finiteness guards

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vux_math::{GaussianSplat2D, GaussianSplat3D, OklchColor, SplatRenderMode, Vec2, Vec3};
use vux_runtime::{
    AlignMode, AriaLive, Direction, GradientPaint, JustifyMode, SizeLength,
    SplatAccessibilitySummary, SplatCamera, SplatSourceRef, TableColumn, TextAlignMode, TreeItem,
    UiNodeKind, UiTree, scene::UiNodeId,
};

/// Official Google A2UI v1.0 wire MIME type (`a2ui.org/specification/v1.0-a2ui/`).
pub const A2UI_OFFICIAL_MIME: &str = "application/a2ui+json";
/// Legacy VectorUX A2UI MIME type preserved for 100% backwards compatibility.
pub const A2UI_LEGACY_VUX_MIME: &str = "application/vnd.vectorux.a2ui+json";
/// Maximum allowed recursion depth for nested A2UI `@call` expressions.
pub const MAX_CALL_RECURSION_DEPTH: usize = 8;
/// Maximum arguments permitted in a single A2UI `@call` expression.
pub const MAX_CALL_ARGS: usize = 16;
/// Maximum pre-render `@checks` rules permitted on a single A2UI component.
pub const MAX_CHECKS_PER_COMPONENT: usize = 16;
/// Standard allowlisted A2UI catalog identifiers recognized by VectorUX.
pub const STANDARD_CATALOG_IDS: &[&str] = &["vectorux.standard.v1", "a2ui.standard.v1"];
/// Strictly allowlisted pure built-in functions for A2UI `@call` expressions (zero arbitrary eval).
pub const ALLOWED_A2UI_CALL_FUNCTIONS: &[&str] =
    &["formatNumber", "upper", "lower", "concat", "coalesce"];

/// Maximum nesting depth of an A2UI component tree (prevents stack exhaustion).
pub const MAX_TREE_DEPTH: usize = 64;
/// Maximum lowered `UiTree` nodes per A2UI surface (prevents exponential expansion DoS).
pub const MAX_LOWERED_NODES: usize = 4_096;
/// Maximum columns permitted on an A2UI `Table` component (`VUX-SPEC-13` §4.2.5).
pub const MAX_A2UI_TABLE_COLUMNS: usize = 32;
/// Maximum rows permitted on an A2UI `Table` component (`VUX-SPEC-13` §4.2.5).
pub const MAX_A2UI_TABLE_ROWS: usize = 4_096;
/// Maximum items permitted on an A2UI `TreeView` component (`VUX-SPEC-13` §4.2.5).
pub const MAX_A2UI_TREE_ITEMS: usize = 1_024;
/// Maximum tabs permitted on an A2UI `Tabs` component (`VUX-SPEC-13` §4.2.5).
pub const MAX_A2UI_TABS: usize = 32;
/// Maximum options permitted on an A2UI `Select` or `Combobox` component (`VUX-SPEC-13` §4.2.5).
pub const MAX_A2UI_SELECT_OPTIONS: usize = 256;
/// Maximum inline Gaussian splats permitted inside a single A2UI `SplatView` payload.
pub const MAX_INLINE_A2UI_SPLATS: usize = 4_096;
/// Maximum Class 3 splat count permitted per `SplatView` surface (`INV-SPLAT-02`).
pub const MAX_CLASS3_SPLATS: u64 = 2_000_000;
/// Maximum Class 3 GPU splat VRAM budget in bytes (`256 MiB`, `INV-SPLAT-02`).
pub const MAX_CLASS3_VRAM_BYTES: u64 = 256 * 1024 * 1024;
/// Maximum concurrent surfaces retained in [`A2uiSurfaceRegistry`].
pub const MAX_SURFACES: usize = 64;
/// Maximum component records retained in a single [`A2uiSurface`].
pub const MAX_COMPONENTS_PER_SURFACE: usize = 2_048;
/// Maximum pending renderer calls or outbound agent actions queued per registry.
pub const MAX_QUEUED_CALLS: usize = 1_024;
/// Maximum byte length of an interpolated text string produced from JSON-Pointer bindings.
pub const MAX_RESOLVED_TEXT_BYTES: usize = 16_384;
/// Maximum RFC 6901 JSON Pointer segment depth (prevents recursive Drop stack overflow on deep objects).
pub const MAX_JSON_POINTER_DEPTH: usize = 64;
/// Maximum JSON AST nodes permitted in a data model / patched state value.
pub const MAX_JSON_VALUE_NODES: usize = 65_536;
/// Maximum JSON nesting depth permitted in a data model / patched state value.
pub const MAX_JSON_VALUE_DEPTH: usize = 64;
/// Maximum serialized/heap byte budget permitted in a data model / patched state value (4 MiB).
pub const MAX_JSON_VALUE_BYTES: usize = 4 * 1024 * 1024;
/// Per-node structural overhead charged against [`MAX_JSON_VALUE_BYTES`].
pub(crate) const JSON_NODE_OVERHEAD_BYTES: usize = 32;
/// Maximum absolute pixel magnitude permitted on A2UI numeric layout properties.
const MAX_ABS_LAYOUT_PX: f32 = 100_000.0;

/// Errors produced when validating or lowering A2UI v1.0 surfaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum A2uiError {
    UnknownSurface(String),
    UnknownComponentRoot {
        surface_id: String,
        root_id: String,
    },
    UnknownComponent {
        surface_id: String,
        component_id: String,
    },
    CyclicComponentGraph {
        surface_id: String,
        component_id: String,
    },
    DuplicateComponentReference {
        surface_id: String,
        component_id: String,
    },
    TreeLimitExceeded {
        surface_id: String,
        detail: String,
    },
    InvalidComponentProperty {
        surface_id: String,
        component_id: String,
        detail: String,
    },
    InvalidProtocolMessage(String),
    ResourceLimitExceeded(String),
    InvalidJsonPointer(String),
    JsonParseError(String),
}

impl core::fmt::Display for A2uiError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnknownSurface(id) => write!(f, "unknown A2UI surface '{id}'"),
            Self::UnknownComponentRoot {
                surface_id,
                root_id,
            } => write!(
                f,
                "surface '{surface_id}' missing root component '{root_id}'"
            ),
            Self::UnknownComponent {
                surface_id,
                component_id,
            } => write!(
                f,
                "surface '{surface_id}' references unknown child component '{component_id}'"
            ),
            Self::CyclicComponentGraph {
                surface_id,
                component_id,
            } => write!(
                f,
                "cyclic component graph in surface '{surface_id}' at '{component_id}'"
            ),
            Self::DuplicateComponentReference {
                surface_id,
                component_id,
            } => write!(
                f,
                "shared DAG reference to component '{component_id}' in surface '{surface_id}' (strict tree topology required)"
            ),
            Self::TreeLimitExceeded { surface_id, detail } => {
                write!(f, "surface '{surface_id}' exceeded tree limit: {detail}")
            }
            Self::InvalidComponentProperty {
                surface_id,
                component_id,
                detail,
            } => write!(
                f,
                "invalid property on component '{component_id}' in surface '{surface_id}': {detail}"
            ),
            Self::InvalidProtocolMessage(m) => write!(f, "invalid A2UI message: {m}"),
            Self::ResourceLimitExceeded(m) => write!(f, "A2UI resource limit exceeded: {m}"),
            Self::InvalidJsonPointer(p) => write!(f, "invalid RFC 6901 JSON pointer '{p}'"),
            Self::JsonParseError(m) => write!(f, "A2UI JSON parse error: {m}"),
        }
    }
}

impl std::error::Error for A2uiError {}

/// Canonical A2UI v1.0 protocol envelope wrapping one or more surface operations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiEnvelope {
    #[serde(default = "default_a2ui_version")]
    pub version: String,
    pub messages: Vec<A2uiMessage>,
}

fn default_a2ui_version() -> String {
    String::from("1.0")
}

/// Core Google A2UI v1.0 declarative surface protocol messages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum A2uiMessage {
    #[serde(rename_all = "camelCase")]
    CreateSurface {
        surface_id: String,
        #[serde(default = "default_catalog_id")]
        catalog_id: String,
        root_id: String,
        #[serde(default)]
        theme: A2uiTheme,
    },
    #[serde(rename_all = "camelCase")]
    UpdateComponents {
        surface_id: String,
        components: Vec<A2uiComponent>,
    },
    #[serde(rename_all = "camelCase")]
    UpdateDataModel {
        surface_id: String,
        /// Strict RFC 6901 JSON pointer (`""` replaces root; `"/metrics/cpu"` writes path).
        #[serde(default)]
        path: String,
        value: Value,
    },
    #[serde(rename_all = "camelCase")]
    DeleteSurface { surface_id: String },
    #[serde(rename_all = "camelCase")]
    CallRendererFunction {
        surface_id: String,
        call_id: String,
        function_name: String,
        #[serde(default)]
        args: Value,
    },
    #[serde(rename_all = "camelCase")]
    CallAgentFunction {
        surface_id: String,
        action_name: String,
        #[serde(default)]
        context: Value,
    },
}

fn default_catalog_id() -> String {
    String::from("vectorux.standard.v1")
}

/// Official Google A2UI v1.0 externally-tagged single wire message:
/// `{"version":"1.0","createSurface":{...}}`, `{"version":"1.0","updateComponents":{...}}`, etc.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiV1WireMessage {
    pub version: String,
    #[serde(flatten)]
    pub op: A2uiV1WireOp,
}

/// Official Google A2UI v1.0 externally-tagged operation variants (`VUX-SPEC-14` §1.1.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum A2uiV1WireOp {
    #[serde(rename_all = "camelCase")]
    CreateSurface {
        surface_id: String,
        #[serde(rename = "@catalogId", alias = "catalogId", default = "default_catalog_id")]
        catalog_id: String,
        root_id: String,
        #[serde(default)]
        theme: A2uiTheme,
    },
    #[serde(rename_all = "camelCase")]
    UpdateComponents {
        surface_id: String,
        components: Vec<A2uiComponent>,
    },
    #[serde(rename_all = "camelCase")]
    UpdateDataModel {
        surface_id: String,
        #[serde(default)]
        path: String,
        value: Value,
    },
    #[serde(rename_all = "camelCase")]
    DeleteSurface { surface_id: String },
    #[serde(rename_all = "camelCase")]
    CallRendererFunction {
        surface_id: String,
        call_id: String,
        function: String,
        #[serde(default)]
        args: Value,
    },
    #[serde(rename_all = "camelCase")]
    CallAgentFunction {
        surface_id: String,
        #[serde(default)]
        call_id: String,
        function: String,
        #[serde(default)]
        args: Value,
    },
}

/// Agent-to-Agent (A2A) A2UI v1.0 capability handshake descriptor (`VUX-SPEC-14` §1.1.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2aCapabilityHandshake {
    pub supported_versions: Vec<String>,
    pub supported_mime_types: Vec<String>,
    pub catalog_ids: Vec<String>,
    pub pre_render_equation_gate: bool,
    #[serde(default = "default_true")]
    pub supports_streaming_spec: bool,
    #[serde(default = "default_true")]
    pub supports_compact_dsl_wire: bool,
}

impl Default for A2aCapabilityHandshake {
    fn default() -> Self {
        Self {
            supported_versions: vec![String::from("1.0")],
            supported_mime_types: vec![
                String::from(A2UI_OFFICIAL_MIME),
                String::from(A2UI_LEGACY_VUX_MIME),
            ],
            catalog_ids: STANDARD_CATALOG_IDS.iter().map(|s| (*s).to_string()).collect(),
            pre_render_equation_gate: true,
            supports_streaming_spec: true,
            supports_compact_dsl_wire: true,
        }
    }
}

fn wire_message_to_canonical(wire: A2uiV1WireMessage) -> Result<A2uiMessage, A2uiError> {
    if wire.version != "1.0" {
        return Err(A2uiError::InvalidProtocolMessage(format!(
            "unsupported A2UI wire version '{}' (expected '1.0')",
            wire.version
        )));
    }
    Ok(match wire.op {
        A2uiV1WireOp::CreateSurface {
            surface_id,
            catalog_id,
            root_id,
            theme,
        } => A2uiMessage::CreateSurface {
            surface_id,
            catalog_id,
            root_id,
            theme,
        },
        A2uiV1WireOp::UpdateComponents {
            surface_id,
            components,
        } => A2uiMessage::UpdateComponents {
            surface_id,
            components,
        },
        A2uiV1WireOp::UpdateDataModel {
            surface_id,
            path,
            value,
        } => A2uiMessage::UpdateDataModel {
            surface_id,
            path,
            value,
        },
        A2uiV1WireOp::DeleteSurface { surface_id } => A2uiMessage::DeleteSurface { surface_id },
        A2uiV1WireOp::CallRendererFunction {
            surface_id,
            call_id,
            function,
            args,
        } => A2uiMessage::CallRendererFunction {
            surface_id,
            call_id,
            function_name: function,
            args,
        },
        A2uiV1WireOp::CallAgentFunction {
            surface_id,
            call_id: _,
            function,
            args,
        } => A2uiMessage::CallAgentFunction {
            surface_id,
            action_name: function,
            context: args,
        },
    })
}

/// Serializes a canonical [`A2uiMessage`] into official externally-tagged A2UI v1.0 wire JSON.
pub fn to_a2ui_v1_wire(msg: &A2uiMessage) -> A2uiV1WireMessage {
    let op = match msg {
        A2uiMessage::CreateSurface {
            surface_id,
            catalog_id,
            root_id,
            theme,
        } => A2uiV1WireOp::CreateSurface {
            surface_id: surface_id.clone(),
            catalog_id: catalog_id.clone(),
            root_id: root_id.clone(),
            theme: theme.clone(),
        },
        A2uiMessage::UpdateComponents {
            surface_id,
            components,
        } => A2uiV1WireOp::UpdateComponents {
            surface_id: surface_id.clone(),
            components: components.clone(),
        },
        A2uiMessage::UpdateDataModel {
            surface_id,
            path,
            value,
        } => A2uiV1WireOp::UpdateDataModel {
            surface_id: surface_id.clone(),
            path: path.clone(),
            value: value.clone(),
        },
        A2uiMessage::DeleteSurface { surface_id } => A2uiV1WireOp::DeleteSurface {
            surface_id: surface_id.clone(),
        },
        A2uiMessage::CallRendererFunction {
            surface_id,
            call_id,
            function_name,
            args,
        } => A2uiV1WireOp::CallRendererFunction {
            surface_id: surface_id.clone(),
            call_id: call_id.clone(),
            function: function_name.clone(),
            args: args.clone(),
        },
        A2uiMessage::CallAgentFunction {
            surface_id,
            action_name,
            context,
        } => A2uiV1WireOp::CallAgentFunction {
            surface_id: surface_id.clone(),
            call_id: format!("agent:{action_name}"),
            function: action_name.clone(),
            args: context.clone(),
        },
    };
    A2uiV1WireMessage {
        version: String::from("1.0"),
        op,
    }
}

/// Parses a single JSON [`Value`] as an official externally-tagged A2UI v1.0 wire message,
/// an array of wire/canonical messages, a legacy [`A2uiEnvelope`], or a legacy [`A2uiMessage`].
pub(crate) fn parse_a2ui_value_or_envelope(val: Value) -> Result<Vec<A2uiMessage>, A2uiError> {
    match val {
        Value::Array(items) => {
            if items.is_empty() {
                return Err(A2uiError::InvalidProtocolMessage(String::from(
                    "A2UI wire message array must not be empty",
                )));
            }
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.extend(parse_a2ui_value_or_envelope(item)?);
            }
            Ok(out)
        }
        Value::Object(ref map) => {
            if map.contains_key("messages") {
                let env: A2uiEnvelope = serde_json::from_value(val)
                    .map_err(|e| A2uiError::JsonParseError(e.to_string()))?;
                if env.version != "1.0" {
                    return Err(A2uiError::InvalidProtocolMessage(format!(
                        "unsupported A2UI envelope version '{}' (expected '1.0')",
                        env.version
                    )));
                }
                if env.messages.is_empty() {
                    return Err(A2uiError::InvalidProtocolMessage(String::from(
                        "A2UI envelope messages array must not be empty",
                    )));
                }
                Ok(env.messages)
            } else if map.contains_key("type") {
                let msg: A2uiMessage = serde_json::from_value(val)
                    .map_err(|e| A2uiError::JsonParseError(e.to_string()))?;
                Ok(vec![msg])
            } else {
                let wire: A2uiV1WireMessage = serde_json::from_value(val)
                    .map_err(|e| A2uiError::JsonParseError(e.to_string()))?;
                Ok(vec![wire_message_to_canonical(wire)?])
            }
        }
        _ => Err(A2uiError::InvalidProtocolMessage(String::from(
            "expected JSON object or array for A2UI payload",
        ))),
    }
}

/// Parses EITHER official externally-tagged A2UI v1.0 wire JSON (single object, JSON array, or
/// newline-delimited JSONL stream) OR legacy internally-tagged [`A2uiEnvelope`]/[`A2uiMessage`]
/// into canonical `Vec<A2uiMessage>`.
pub fn parse_a2ui_wire_or_envelope(raw: &str) -> Result<Vec<A2uiMessage>, A2uiError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(A2uiError::InvalidProtocolMessage(String::from(
            "empty A2UI JSON input",
        )));
    }
    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
        return parse_a2ui_value_or_envelope(val);
    }
    // JSONL fallback: one JSON wire object per non-empty line
    let mut out = Vec::new();
    let mut saw_line = false;
    for line in trimmed.lines() {
        let lt = line.trim();
        if lt.is_empty() {
            continue;
        }
        saw_line = true;
        let val: Value =
            serde_json::from_str(lt).map_err(|e| A2uiError::JsonParseError(e.to_string()))?;
        out.extend(parse_a2ui_value_or_envelope(val)?);
    }
    if !saw_line || out.is_empty() {
        return Err(A2uiError::JsonParseError(String::from(
            "failed to parse A2UI JSON or JSONL stream",
        )));
    }
    Ok(out)
}

/// Surface theme tokens in sRGB8 RGBA.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiTheme {
    #[serde(default = "default_bg")]
    pub background: [u8; 4],
    #[serde(default = "default_surface")]
    pub surface: [u8; 4],
    #[serde(default = "default_primary")]
    pub primary: [u8; 4],
    #[serde(default = "default_text")]
    pub text: [u8; 4],
    #[serde(default = "default_muted_text")]
    pub muted_text: [u8; 4],
    #[serde(default = "default_border")]
    pub border: [u8; 4],
}

fn default_bg() -> [u8; 4] {
    [13, 17, 26, 255]
}
fn default_surface() -> [u8; 4] {
    [22, 28, 42, 255]
}
fn default_primary() -> [u8; 4] {
    [36, 98, 224, 255]
}
fn default_text() -> [u8; 4] {
    [240, 244, 252, 255]
}
fn default_muted_text() -> [u8; 4] {
    [186, 198, 220, 255]
}
fn default_border() -> [u8; 4] {
    [54, 66, 92, 255]
}

impl Default for A2uiTheme {
    fn default() -> Self {
        Self {
            background: default_bg(),
            surface: default_surface(),
            primary: default_primary(),
            text: default_text(),
            muted_text: default_muted_text(),
            border: default_border(),
        }
    }
}

/// Typed argument passed to an A2UI v1.0 `@call` built-in expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum A2uiCallArg {
    Text(A2uiTextValue),
    Number(f64),
    Bool(bool),
    Null,
}

impl A2uiCallArg {
    fn validate(&self, depth: usize) -> Result<(), String> {
        match self {
            Self::Text(tv) => tv.validate_text_value(depth),
            Self::Number(n) => {
                if !n.is_finite() {
                    return Err(format!("non-finite numeric argument {n} in @call"));
                }
                Ok(())
            }
            Self::Bool(_) | Self::Null => Ok(()),
        }
    }

    fn resolve_str(&self, data_model: &Value, index: Option<usize>, depth: usize) -> String {
        match self {
            Self::Text(tv) => tv.resolve_inner(data_model, index, depth),
            Self::Number(n) => {
                if n.is_finite() {
                    let c = if *n == 0.0 { 0.0 } else { *n };
                    c.to_string()
                } else {
                    String::new()
                }
            }
            Self::Bool(b) => String::from(if *b { "true" } else { "false" }),
            Self::Null => String::new(),
        }
    }

    fn resolve_num(&self, data_model: &Value, index: Option<usize>, depth: usize) -> Option<f64> {
        match self {
            Self::Number(n) => n.is_finite().then_some(*n),
            Self::Text(A2uiTextValue::Bound { path }) => resolve_json_pointer(data_model, path)
                .and_then(|v| match v {
                    Value::Number(n) => n.as_f64(),
                    Value::String(s) => s.trim().parse::<f64>().ok(),
                    _ => None,
                })
                .filter(|n| n.is_finite()),
            Self::Text(A2uiTextValue::Index { index: true }) => {
                Some(index.unwrap_or(0) as f64)
            }
            Self::Text(tv) => tv
                .resolve_inner(data_model, index, depth)
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite()),
            Self::Bool(_) | Self::Null => None,
        }
    }

    fn is_present_non_empty(&self, data_model: &Value, index: Option<usize>, depth: usize) -> bool {
        match self {
            Self::Null => false,
            Self::Text(A2uiTextValue::Bound { path }) => {
                let Some(v) = resolve_json_pointer(data_model, path) else {
                    return false;
                };
                match v {
                    Value::Null => false,
                    Value::String(s) => !s.is_empty(),
                    _ => true,
                }
            }
            other => !other.resolve_str(data_model, index, depth).is_empty(),
        }
    }
}

/// Official Google A2UI v1.0 deterministic `@call` expression (`formatNumber`, `upper`, `lower`,
/// `concat`, `coalesce` — strictly allowlisted, zero arbitrary eval, bounded recursion <= 8).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiCallExpr {
    pub function: String,
    #[serde(default)]
    pub args: Vec<A2uiCallArg>,
}

/// A2UI text value supporting:
/// - Official `@call`: `{"@call": {"function": "formatNumber", "args": [{"@path": "/cpu"}, 1]}}`
/// - Official `@index`: `{"@index": true}` (template list index)
/// - Official `@path` and legacy `path`: `{"@path": "/metrics/status"}` or `{"path": "/metrics/status"}`
/// - Literal text with inline RFC 6901 interpolation: `"Status: {/metrics/status}"`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum A2uiTextValue {
    Call {
        #[serde(rename = "@call")]
        call: A2uiCallExpr,
    },
    Index {
        #[serde(rename = "@index")]
        index: bool,
    },
    Bound {
        #[serde(rename = "path", alias = "@path")]
        path: String,
    },
    Literal(String),
}

impl A2uiTextValue {
    /// Validates `@call` function allowlist, argument arity, numeric finiteness, and recursion depth.
    pub fn validate_text_value(&self, depth: usize) -> Result<(), String> {
        if depth > MAX_CALL_RECURSION_DEPTH {
            return Err(format!(
                "A2UI @call recursion depth exceeds MAX_CALL_RECURSION_DEPTH ({MAX_CALL_RECURSION_DEPTH})"
            ));
        }
        if let Self::Call { call } = self {
            if !ALLOWED_A2UI_CALL_FUNCTIONS.contains(&call.function.as_str()) {
                return Err(format!(
                    "disallowed A2UI @call function '{}' (allowed: {})",
                    call.function,
                    ALLOWED_A2UI_CALL_FUNCTIONS.join(", ")
                ));
            }
            if call.args.len() > MAX_CALL_ARGS {
                return Err(format!(
                    "A2UI @call '{}' arg count {} exceeds MAX_CALL_ARGS ({MAX_CALL_ARGS})",
                    call.function,
                    call.args.len()
                ));
            }
            match call.function.as_str() {
                "formatNumber" => {
                    if call.args.is_empty() || call.args.len() > 2 {
                        return Err(format!(
                            "A2UI @call 'formatNumber' requires 1..=2 args, got {}",
                            call.args.len()
                        ));
                    }
                }
                "upper" | "lower" => {
                    if call.args.len() != 1 {
                        return Err(format!(
                            "A2UI @call '{}' requires exactly 1 arg, got {}",
                            call.function,
                            call.args.len()
                        ));
                    }
                }
                "concat" | "coalesce" => {
                    if call.args.is_empty() {
                        return Err(format!(
                            "A2UI @call '{}' requires at least 1 arg",
                            call.function
                        ));
                    }
                }
                _ => unreachable!(),
            }
            for arg in &call.args {
                arg.validate(depth + 1)?;
            }
        }
        Ok(())
    }

    pub fn resolve(&self, data_model: &Value) -> String {
        self.resolve_with_index(data_model, None)
    }

    pub fn resolve_with_index(&self, data_model: &Value, index: Option<usize>) -> String {
        self.resolve_inner(data_model, index, 0)
    }

    fn resolve_inner(&self, data_model: &Value, index: Option<usize>, depth: usize) -> String {
        if depth > MAX_CALL_RECURSION_DEPTH {
            return String::new();
        }
        match self {
            Self::Call { call } => {
                let raw = match call.function.as_str() {
                    "formatNumber" => {
                        let Some(val) = call
                            .args
                            .first()
                            .and_then(|a| a.resolve_num(data_model, index, depth + 1))
                        else {
                            return String::new();
                        };
                        let decimals = call
                            .args
                            .get(1)
                            .and_then(|a| a.resolve_num(data_model, index, depth + 1))
                            .map(|d| d.clamp(0.0, 6.0).round() as usize)
                            .unwrap_or(2);
                        let canonical = if val == 0.0 { 0.0 } else { val };
                        let formatted = format!("{canonical:.decimals$}");
                        if formatted == "-0" || formatted.starts_with("-0.") && formatted[3..].bytes().all(|b| b == b'0') {
                            formatted.trim_start_matches('-').to_string()
                        } else {
                            formatted
                        }
                    }
                    "upper" => call
                        .args
                        .first()
                        .map(|a| a.resolve_str(data_model, index, depth + 1).to_uppercase())
                        .unwrap_or_default(),
                    "lower" => call
                        .args
                        .first()
                        .map(|a| a.resolve_str(data_model, index, depth + 1).to_lowercase())
                        .unwrap_or_default(),
                    "concat" => {
                        let mut acc = String::new();
                        for a in &call.args {
                            let part = a.resolve_str(data_model, index, depth + 1);
                            let rem = MAX_RESOLVED_TEXT_BYTES.saturating_sub(acc.len());
                            if rem == 0 {
                                break;
                            }
                            acc.push_str(&truncate_utf8(&part, rem));
                        }
                        acc
                    }
                    "coalesce" => call
                        .args
                        .iter()
                        .find(|a| a.is_present_non_empty(data_model, index, depth + 1))
                        .map(|a| a.resolve_str(data_model, index, depth + 1))
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                truncate_utf8(&raw, MAX_RESOLVED_TEXT_BYTES)
            }
            Self::Index { index: enabled } => {
                if *enabled {
                    index.unwrap_or(0).to_string()
                } else {
                    String::new()
                }
            }
            Self::Bound { path } => resolve_json_pointer(data_model, path)
                .map(|v| json_value_to_display_bounded(v, MAX_RESOLVED_TEXT_BYTES).0)
                .unwrap_or_default(),
            Self::Literal(s) => interpolate_json_pointers(s, data_model),
        }
    }
}

/// Official Google A2UI v1.0 declarative pre-render check (`@checks`) evaluated against `data_model`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "camelCase")]
pub enum A2uiCheckRule {
    Required {
        #[serde(rename = "@path", alias = "path")]
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    NonEmpty {
        #[serde(rename = "@path", alias = "path")]
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    MinLength {
        #[serde(rename = "@path", alias = "path")]
        path: String,
        min: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    MaxLength {
        #[serde(rename = "@path", alias = "path")]
        path: String,
        max: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    Range {
        #[serde(rename = "@path", alias = "path")]
        path: String,
        min: f64,
        max: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
}

impl A2uiCheckRule {
    /// Evaluates this check deterministically against `data_model`. Returns `Err(reason)` on failure.
    pub fn evaluate(&self, data_model: &Value) -> Result<(), String> {
        match self {
            Self::Required { path, message } => {
                let ok = resolve_json_pointer(data_model, path)
                    .is_some_and(|v| !matches!(v, Value::Null));
                if ok {
                    Ok(())
                } else {
                    Err(message
                        .clone()
                        .unwrap_or_else(|| format!("@checks required failed at '{path}'")))
                }
            }
            Self::NonEmpty { path, message } => {
                let ok = resolve_json_pointer(data_model, path).is_some_and(|v| match v {
                    Value::Null => false,
                    Value::String(s) => !s.trim().is_empty(),
                    Value::Array(a) => !a.is_empty(),
                    Value::Object(m) => !m.is_empty(),
                    Value::Bool(_) | Value::Number(_) => true,
                });
                if ok {
                    Ok(())
                } else {
                    Err(message
                        .clone()
                        .unwrap_or_else(|| format!("@checks nonEmpty failed at '{path}'")))
                }
            }
            Self::MinLength { path, min, message } => {
                let len = resolve_json_pointer(data_model, path).and_then(|v| match v {
                    Value::String(s) => Some(s.chars().count()),
                    Value::Array(a) => Some(a.len()),
                    _ => None,
                });
                if len.is_some_and(|n| n >= *min) {
                    Ok(())
                } else {
                    Err(message.clone().unwrap_or_else(|| {
                        format!("@checks minLength({min}) failed at '{path}' (got {len:?})")
                    }))
                }
            }
            Self::MaxLength { path, max, message } => {
                let len = resolve_json_pointer(data_model, path).and_then(|v| match v {
                    Value::String(s) => Some(s.chars().count()),
                    Value::Array(a) => Some(a.len()),
                    _ => None,
                });
                if len.is_some_and(|n| n <= *max) {
                    Ok(())
                } else {
                    Err(message.clone().unwrap_or_else(|| {
                        format!("@checks maxLength({max}) failed at '{path}' (got {len:?})")
                    }))
                }
            }
            Self::Range {
                path,
                min,
                max,
                message,
            } => {
                if !min.is_finite() || !max.is_finite() || min > max {
                    return Err(format!("invalid @checks range bounds [{min}, {max}] at '{path}'"));
                }
                let val = resolve_json_pointer(data_model, path)
                    .and_then(|v| match v {
                        Value::Number(n) => n.as_f64(),
                        Value::String(s) => s.trim().parse::<f64>().ok(),
                        _ => None,
                    })
                    .filter(|n| n.is_finite());
                if val.is_some_and(|n| n >= *min && n <= *max) {
                    Ok(())
                } else {
                    Err(message.clone().unwrap_or_else(|| {
                        format!("@checks range([{min}, {max}]) failed at '{path}' (got {val:?})")
                    }))
                }
            }
        }
    }
}

/// Official Google A2UI v1.0 accessibility override (`@accessibility`) compiled onto `UiNode.a11y`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiAccessibilityOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// `"off"` | `"polite"` | `"assertive"` mapped onto `vux_runtime::AriaLive`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_hint: Option<String>,
}

/// Inline 3D Gaussian splat payload in A2UI `SplatView`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiSplat3D {
    pub center: [f64; 3],
    pub scale: [f64; 3],
    #[serde(alias = "rot_quat")]
    pub rot_quat: [f64; 4],
    pub opacity: f64,
    #[serde(default = "default_splat_color")]
    pub color: [f64; 4],
}

/// Inline 2D Gaussian splat payload in A2UI `SplatView`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiSplat2D {
    pub center: [f64; 2],
    #[serde(alias = "cov_2d")]
    pub cov_2d: [f64; 3],
    #[serde(default = "default_splat_color")]
    pub color: [f64; 4],
    pub opacity: f64,
}

/// Camera configuration DTO for A2UI `SplatView`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiSplatCamera {
    #[serde(default = "default_cam_eye")]
    pub eye: [f64; 3],
    #[serde(default)]
    pub target: [f64; 3],
    #[serde(default = "default_cam_up")]
    pub up: [f64; 3],
    #[serde(default = "default_cam_fov", alias = "fov_y_rad")]
    pub fov_y_rad: f64,
    #[serde(default = "default_cam_near", alias = "z_near")]
    pub z_near: f64,
    #[serde(default = "default_cam_far", alias = "z_far")]
    pub z_far: f64,
    #[serde(default)]
    pub orthographic: bool,
}

impl Default for A2uiSplatCamera {
    fn default() -> Self {
        Self {
            eye: default_cam_eye(),
            target: [0.0, 0.0, 0.0],
            up: default_cam_up(),
            fov_y_rad: default_cam_fov(),
            z_near: default_cam_near(),
            z_far: default_cam_far(),
            orthographic: false,
        }
    }
}

fn default_splat_color() -> [f64; 4] {
    [0.72, 0.14, 240.0, 1.0]
}
fn default_cam_eye() -> [f64; 3] {
    [0.0, 0.0, 5.0]
}
fn default_cam_up() -> [f64; 3] {
    [0.0, 1.0, 0.0]
}
fn default_cam_fov() -> f64 {
    core::f64::consts::FRAC_PI_4
}
fn default_cam_near() -> f64 {
    0.1
}
fn default_cam_far() -> f64 {
    100.0
}
fn default_col_width() -> f32 {
    140.0
}

/// Column specification DTO for A2UI `Table` (`VUX-SPEC-13` §4.2.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiTableColumn {
    pub title: String,
    #[serde(default = "default_col_width")]
    pub width: f32,
    #[serde(default = "default_true")]
    pub sortable: bool,
}

/// Hierarchical item DTO for A2UI `TreeView` (`VUX-SPEC-13` §4.2.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiTreeItem {
    pub id: String,
    pub label: A2uiTextValue,
    #[serde(default)]
    pub depth: u16,
    #[serde(default, alias = "has_children")]
    pub has_children: bool,
    #[serde(default)]
    pub expanded: bool,
}

/// Strictly bounded A2UI v1.0 standard component catalog (`21` components, no raw HTML/JS injection possible!).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "component", rename_all = "PascalCase")]
pub enum A2uiCatalogKind {
    Column {
        #[serde(default)]
        children: Vec<String>,
        #[serde(default = "default_gap")]
        gap: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        padding: Option<f32>,
    },
    Row {
        #[serde(default)]
        children: Vec<String>,
        #[serde(default = "default_gap")]
        gap: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        justify: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(default)]
        wrap: bool,
    },
    ScrollView {
        #[serde(default)]
        children: Vec<String>,
        #[serde(default = "default_gap")]
        gap: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        padding: Option<f32>,
    },
    Grid {
        #[serde(default)]
        children: Vec<String>,
        #[serde(default = "default_columns")]
        columns: u16,
        #[serde(default = "default_gap")]
        gap: f32,
    },
    Card {
        #[serde(default)]
        children: Vec<String>,
        #[serde(default = "default_gap")]
        gap: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        padding: Option<f32>,
    },
    Text {
        text: A2uiTextValue,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        variant: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 4]>,
    },
    Badge {
        label: A2uiTextValue,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background: Option<[u8; 4]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 4]>,
    },
    Button {
        label: A2uiTextValue,
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background: Option<[u8; 4]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<[u8; 4]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<f32>,
    },
    CheckBox {
        label: A2uiTextValue,
        #[serde(default)]
        checked: bool,
        #[serde(
            default,
            rename = "checkedPath",
            alias = "checked_path",
            skip_serializing_if = "Option::is_none"
        )]
        checked_path: Option<String>,
    },
    Switch {
        label: A2uiTextValue,
        #[serde(default)]
        checked: bool,
        #[serde(
            default,
            rename = "checkedPath",
            alias = "checked_path",
            skip_serializing_if = "Option::is_none"
        )]
        checked_path: Option<String>,
    },
    TextField {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<A2uiTextValue>,
        #[serde(default)]
        placeholder: String,
    },
    Slider {
        label: A2uiTextValue,
        #[serde(default)]
        value: f64,
        #[serde(
            default,
            rename = "valuePath",
            alias = "value_path",
            skip_serializing_if = "Option::is_none"
        )]
        value_path: Option<String>,
        #[serde(default)]
        min: f64,
        #[serde(default = "default_slider_max")]
        max: f64,
    },
    Progress {
        #[serde(default)]
        value: f64,
        #[serde(
            default,
            rename = "valuePath",
            alias = "value_path",
            skip_serializing_if = "Option::is_none"
        )]
        value_path: Option<String>,
        #[serde(default = "default_slider_max")]
        max: f64,
    },
    Divider,
    Modal {
        title: A2uiTextValue,
        #[serde(default = "default_true")]
        open: bool,
        #[serde(default)]
        children: Vec<String>,
    },
    SplatView {
        #[serde(default, rename = "sourceUri", alias = "source_uri", skip_serializing_if = "Option::is_none")]
        source_uri: Option<String>,
        #[serde(default, rename = "inlineSplats3d", alias = "inline_splats_3d", skip_serializing_if = "Option::is_none")]
        inline_splats_3d: Option<Vec<A2uiSplat3D>>,
        #[serde(default, rename = "inlineSplats2d", alias = "inline_splats_2d", skip_serializing_if = "Option::is_none")]
        inline_splats_2d: Option<Vec<A2uiSplat2D>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mode: Option<String>,
        #[serde(default)]
        wireframe: bool,
        #[serde(default, rename = "wireframeBudget", alias = "wireframe_budget", skip_serializing_if = "Option::is_none")]
        wireframe_budget: Option<u32>,
        #[serde(default, rename = "maxSplats", alias = "max_splats", skip_serializing_if = "Option::is_none")]
        max_splats: Option<u32>,
        #[serde(default, rename = "slicePlane", alias = "slice_plane", skip_serializing_if = "Option::is_none")]
        slice_plane: Option<Box<[f64; 4]>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        camera: Option<Box<A2uiSplatCamera>>,
        #[serde(default, rename = "a11ySummary", alias = "a11y_summary")]
        a11y_summary: String,
        #[serde(default, rename = "overlayChildren", alias = "overlay_children")]
        overlay_children: Vec<String>,
        #[serde(default, rename = "overlayScrimColor", alias = "overlay_scrim_color", skip_serializing_if = "Option::is_none")]
        overlay_scrim_color: Option<[u8; 4]>,
        #[serde(default, rename = "peakLumaEstimate", alias = "peak_luma_estimate", skip_serializing_if = "Option::is_none")]
        peak_luma_estimate: Option<f32>,
    },
    Table {
        columns: Vec<A2uiTableColumn>,
        #[serde(default)]
        rows: Vec<Vec<A2uiTextValue>>,
        #[serde(default, rename = "rowsPath", alias = "rows_path", skip_serializing_if = "Option::is_none")]
        rows_path: Option<String>,
        #[serde(default)]
        editable: bool,
        #[serde(default, rename = "filterQuery", alias = "filter_query", skip_serializing_if = "Option::is_none")]
        filter_query: Option<String>,
        #[serde(default, rename = "rowHeight", alias = "row_height", skip_serializing_if = "Option::is_none")]
        row_height: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<f32>,
    },
    TreeView {
        items: Vec<A2uiTreeItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected: Option<String>,
        #[serde(default, rename = "selectedPath", alias = "selected_path", skip_serializing_if = "Option::is_none")]
        selected_path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        height: Option<f32>,
    },
    Tabs {
        tabs: Vec<A2uiTextValue>,
        #[serde(default)]
        active: usize,
        #[serde(default, rename = "activePath", alias = "active_path", skip_serializing_if = "Option::is_none")]
        active_path: Option<String>,
    },
    Select {
        label: A2uiTextValue,
        options: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected: Option<usize>,
        #[serde(default, rename = "selectedPath", alias = "selected_path", skip_serializing_if = "Option::is_none")]
        selected_path: Option<String>,
        #[serde(default)]
        placeholder: String,
    },
    Combobox {
        label: A2uiTextValue,
        options: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
        #[serde(default, rename = "queryPath", alias = "query_path", skip_serializing_if = "Option::is_none")]
        query_path: Option<String>,
        #[serde(default)]
        placeholder: String,
    },
}

fn default_gap() -> f32 {
    12.0
}
fn default_columns() -> u16 {
    2
}
fn default_slider_max() -> f64 {
    100.0
}
fn default_true() -> bool {
    true
}

/// Optional layout/style overrides on any A2UI component (also used to test negative gate controls!).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiLayoutOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<[u8; 4]>,
}

/// Single flat A2UI v1.0 component record in the adjacency list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiComponent {
    pub id: String,
    #[serde(flatten)]
    pub kind: A2uiCatalogKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<A2uiLayoutOverride>,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(rename = "@checks", alias = "checks", default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<A2uiCheckRule>,
    #[serde(
        rename = "@accessibility",
        alias = "accessibility",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub accessibility: Option<A2uiAccessibilityOverride>,
    #[serde(
        rename = "@catalogId",
        alias = "catalogId",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub catalog_id: Option<String>,
}

impl A2uiComponent {
    /// Constructs a visible component with default metadata (`checks: []`, `accessibility: None`, `catalog_id: None`).
    pub fn new(id: impl Into<String>, kind: A2uiCatalogKind) -> Self {
        Self {
            id: id.into(),
            kind,
            layout: None,
            visible: true,
            checks: Vec::new(),
            accessibility: None,
            catalog_id: None,
        }
    }
}

fn validate_component_text_values(kind: &A2uiCatalogKind) -> Result<(), String> {
    match kind {
        A2uiCatalogKind::Text { text, .. } => text.validate_text_value(0),
        A2uiCatalogKind::Badge { label, .. }
        | A2uiCatalogKind::Button { label, .. }
        | A2uiCatalogKind::CheckBox { label, .. }
        | A2uiCatalogKind::Switch { label, .. }
        | A2uiCatalogKind::Slider { label, .. }
        | A2uiCatalogKind::Select { label, .. }
        | A2uiCatalogKind::Combobox { label, .. } => label.validate_text_value(0),
        A2uiCatalogKind::TextField { value, .. } => {
            if let Some(v) = value {
                v.validate_text_value(0)?;
            }
            Ok(())
        }
        A2uiCatalogKind::Modal { title, .. } => title.validate_text_value(0),
        A2uiCatalogKind::Table { rows, .. } => {
            for row in rows {
                for cell in row {
                    cell.validate_text_value(0)?;
                }
            }
            Ok(())
        }
        A2uiCatalogKind::TreeView { items, .. } => {
            for it in items {
                it.label.validate_text_value(0)?;
            }
            Ok(())
        }
        A2uiCatalogKind::Tabs { tabs, .. } => {
            for t in tabs {
                t.validate_text_value(0)?;
            }
            Ok(())
        }
        A2uiCatalogKind::Column { .. }
        | A2uiCatalogKind::Row { .. }
        | A2uiCatalogKind::ScrollView { .. }
        | A2uiCatalogKind::Grid { .. }
        | A2uiCatalogKind::Card { .. }
        | A2uiCatalogKind::Progress { .. }
        | A2uiCatalogKind::Divider
        | A2uiCatalogKind::SplatView { .. } => Ok(()),
    }
}

/// Materialized A2UI v1.0 surface state holding flat component map + live JSON data model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiSurface {
    pub surface_id: String,
    pub catalog_id: String,
    pub root_id: String,
    pub theme: A2uiTheme,
    pub components: BTreeMap<String, A2uiComponent>,
    pub data_model: Value,
    pub revision: u64,
}

struct LowerCtx {
    active_stack: BTreeSet<String>,
    emitted: BTreeSet<String>,
    total_nodes: usize,
    open_modals: usize,
}

impl A2uiSurface {
    fn prop_err(&self, comp_id: &str, detail: impl Into<String>) -> A2uiError {
        A2uiError::InvalidComponentProperty {
            surface_id: self.surface_id.clone(),
            component_id: comp_id.to_string(),
            detail: detail.into(),
        }
    }

    fn check_nonneg_f32(&self, comp_id: &str, field: &str, v: f32) -> Result<f32, A2uiError> {
        if !v.is_finite() || v < 0.0 || v > MAX_ABS_LAYOUT_PX {
            return Err(self.prop_err(
                comp_id,
                format!("{field} must be finite in 0..={MAX_ABS_LAYOUT_PX}, got {v}"),
            ));
        }
        Ok(v)
    }

    fn check_pos_f32(&self, comp_id: &str, field: &str, v: f32) -> Result<f32, A2uiError> {
        if !v.is_finite() || v <= 0.0 || v > MAX_ABS_LAYOUT_PX {
            return Err(self.prop_err(
                comp_id,
                format!("{field} must be finite in (0, {MAX_ABS_LAYOUT_PX}], got {v}"),
            ));
        }
        Ok(v)
    }

    fn check_bounded_f32(&self, comp_id: &str, field: &str, v: f32) -> Result<f32, A2uiError> {
        if !v.is_finite() || v.abs() > MAX_ABS_LAYOUT_PX {
            return Err(self.prop_err(
                comp_id,
                format!("{field} must be finite with |v| <= {MAX_ABS_LAYOUT_PX}, got {v}"),
            ));
        }
        Ok(v)
    }

    /// Lowers this declarative A2UI v1.0 surface + live JSON data model into a `vux_runtime::UiTree`.
    /// Enforces strict tree topology (no cycles, no shared DAG bombs), depth & node caps,
    /// component existence, and numeric finiteness/range bounds.
    pub fn to_ui_tree(&self) -> Result<UiTree, A2uiError> {
        if !self.components.contains_key(&self.root_id) {
            return Err(A2uiError::UnknownComponentRoot {
                surface_id: self.surface_id.clone(),
                root_id: self.root_id.clone(),
            });
        }
        let mut tree = UiTree::new(self.theme.background);
        let root_parent = tree.root;
        let mut ctx = LowerCtx {
            active_stack: BTreeSet::new(),
            emitted: BTreeSet::new(),
            total_nodes: 0,
            open_modals: 0,
        };
        self.lower_component(&self.root_id, root_parent, 0, true, &mut tree, &mut ctx)?;
        Ok(tree)
    }

    fn lower_component(
        &self,
        comp_id: &str,
        parent: UiNodeId,
        depth: usize,
        ancestor_active: bool,
        tree: &mut UiTree,
        ctx: &mut LowerCtx,
    ) -> Result<(), A2uiError> {
        if depth > MAX_TREE_DEPTH {
            return Err(A2uiError::TreeLimitExceeded {
                surface_id: self.surface_id.clone(),
                detail: format!("component depth exceeds MAX_TREE_DEPTH ({MAX_TREE_DEPTH}) at '{comp_id}'"),
            });
        }
        if !ctx.active_stack.insert(comp_id.to_string()) {
            return Err(A2uiError::CyclicComponentGraph {
                surface_id: self.surface_id.clone(),
                component_id: comp_id.to_string(),
            });
        }
        if !ctx.emitted.insert(comp_id.to_string()) {
            ctx.active_stack.remove(comp_id);
            return Err(A2uiError::DuplicateComponentReference {
                surface_id: self.surface_id.clone(),
                component_id: comp_id.to_string(),
            });
        }
        ctx.total_nodes += 1;
        if ctx.total_nodes > MAX_LOWERED_NODES {
            ctx.active_stack.remove(comp_id);
            return Err(A2uiError::TreeLimitExceeded {
                surface_id: self.surface_id.clone(),
                detail: format!("total lowered nodes exceeds MAX_LOWERED_NODES ({MAX_LOWERED_NODES})"),
            });
        }

        let Some(comp) = self.components.get(comp_id) else {
            ctx.active_stack.remove(comp_id);
            return Err(A2uiError::UnknownComponent {
                surface_id: self.surface_id.clone(),
                component_id: comp_id.to_string(),
            });
        };

        // 1. Validate component-level `@catalogId` override (VUX-SPEC-14 §1.1.1)
        if let Some(cid) = comp.catalog_id.as_deref()
            && cid != self.catalog_id
            && !STANDARD_CATALOG_IDS.contains(&cid)
        {
            ctx.active_stack.remove(comp_id);
            return Err(self.prop_err(
                &comp.id,
                format!(
                    "unknown @catalogId '{cid}' (expected '{}' or standard catalog {:?})",
                    self.catalog_id, STANDARD_CATALOG_IDS
                ),
            ));
        }

        // 2. Validate & evaluate `@checks` declaratively pre-render against live `data_model`
        if comp.checks.len() > MAX_CHECKS_PER_COMPONENT {
            ctx.active_stack.remove(comp_id);
            return Err(self.prop_err(
                &comp.id,
                format!(
                    "@checks count {} exceeds MAX_CHECKS_PER_COMPONENT ({MAX_CHECKS_PER_COMPONENT})",
                    comp.checks.len()
                ),
            ));
        }
        for check in &comp.checks {
            if let Err(reason) = check.evaluate(&self.data_model) {
                ctx.active_stack.remove(comp_id);
                return Err(self.prop_err(&comp.id, reason));
            }
        }

        // 3. Validate all `@call` expressions (allowlist + recursion depth <= 8) pre-render
        if let Err(reason) = validate_component_text_values(&comp.kind) {
            ctx.active_stack.remove(comp_id);
            return Err(self.prop_err(&comp.id, reason));
        }

        let mut child_ids: &[String] = &[];
        let node_id = match &comp.kind {
            A2uiCatalogKind::Column {
                children,
                gap,
                padding,
            } => {
                let g = self.check_nonneg_f32(&comp.id, "gap", *gap)?;
                let p = match padding {
                    Some(v) => Some(self.check_nonneg_f32(&comp.id, "padding", *v)?),
                    None => None,
                };
                child_ids = children;
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Container);
                if let Some(n) = tree.get_mut(id) {
                    n.layout.direction = Direction::Column;
                    n.layout.gap = g;
                    if let Some(pv) = p {
                        n.layout.padding = [pv; 4];
                    }
                }
                id
            }
            A2uiCatalogKind::Row {
                children,
                gap,
                justify,
                align,
                wrap,
            } => {
                let g = self.check_nonneg_f32(&comp.id, "gap", *gap)?;
                child_ids = children;
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Container);
                if let Some(n) = tree.get_mut(id) {
                    n.layout.direction = Direction::Row;
                    n.layout.gap = g;
                    n.layout.wrap = *wrap;
                    n.layout.justify_content = match justify.as_deref() {
                        Some("spaceBetween") | Some("space-between") => JustifyMode::SpaceBetween,
                        Some("center") => JustifyMode::Center,
                        Some("end") => JustifyMode::End,
                        Some("spaceAround") | Some("space-around") => JustifyMode::SpaceAround,
                        _ => JustifyMode::Start,
                    };
                    n.layout.align_items = match align.as_deref() {
                        Some("center") => AlignMode::Center,
                        Some("start") => AlignMode::Start,
                        Some("end") => AlignMode::End,
                        _ => AlignMode::Stretch,
                    };
                }
                id
            }
            A2uiCatalogKind::ScrollView {
                children,
                gap,
                height,
                padding,
            } => {
                let g = self.check_nonneg_f32(&comp.id, "gap", *gap)?;
                let h = match height {
                    Some(v) => Some(self.check_pos_f32(&comp.id, "height", *v)?),
                    None => None,
                };
                let p = match padding {
                    Some(v) => Some(self.check_nonneg_f32(&comp.id, "padding", *v)?),
                    None => None,
                };
                child_ids = children;
                let id = tree.add_node(parent, &comp.id, UiNodeKind::ScrollView { scroll_y: 0.0 });
                if let Some(n) = tree.get_mut(id) {
                    n.layout.direction = Direction::Column;
                    n.layout.gap = g;
                    n.layout.clip_overflow = true;
                    if let Some(hv) = h {
                        n.layout.height = SizeLength::Px(hv);
                    }
                    if let Some(pv) = p {
                        n.layout.padding = [pv; 4];
                    }
                }
                id
            }
            A2uiCatalogKind::Grid {
                children,
                columns,
                gap,
            } => {
                if *columns == 0 || *columns > 24 {
                    ctx.active_stack.remove(comp_id);
                    return Err(self.prop_err(
                        &comp.id,
                        format!("Grid.columns must be in 1..=24, got {columns}"),
                    ));
                }
                let g = self.check_nonneg_f32(&comp.id, "gap", *gap)?;
                child_ids = children;
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Container);
                if let Some(n) = tree.get_mut(id) {
                    n.layout.direction = Direction::Grid { columns: *columns };
                    n.layout.gap = g;
                }
                id
            }
            A2uiCatalogKind::Card {
                children,
                gap,
                padding,
            } => {
                let g = self.check_nonneg_f32(&comp.id, "gap", *gap)?;
                let p = match padding {
                    Some(v) => Some(self.check_nonneg_f32(&comp.id, "padding", *v)?),
                    None => None,
                };
                child_ids = children;
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Card);
                if let Some(n) = tree.get_mut(id) {
                    n.layout.gap = g;
                    if let Some(pv) = p {
                        n.layout.padding = [pv; 4];
                    }
                    n.paint.background = Some(self.theme.surface);
                    n.paint.border_color = Some(self.theme.border);
                }
                id
            }
            A2uiCatalogKind::Text {
                text,
                variant,
                color,
            } => {
                let resolved = text.resolve(&self.data_model);
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Text { content: resolved });
                if let Some(n) = tree.get_mut(id) {
                    match variant.as_deref() {
                        Some("h1") | Some("headline") => {
                            n.text_style.font_size = 24.0;
                            n.text_style.weight = 700.0;
                            n.text_style.color = color.unwrap_or(self.theme.text);
                        }
                        Some("h2") | Some("title") => {
                            n.text_style.font_size = 18.0;
                            n.text_style.weight = 600.0;
                            n.text_style.color = color.unwrap_or(self.theme.text);
                        }
                        Some("caption") | Some("muted") => {
                            n.text_style.font_size = 13.0;
                            n.text_style.weight = 400.0;
                            n.text_style.color = color.unwrap_or(self.theme.muted_text);
                        }
                        _ => {
                            n.text_style.font_size = 15.0;
                            n.text_style.weight = 400.0;
                            n.text_style.color = color.unwrap_or(self.theme.text);
                        }
                    }
                }
                id
            }
            A2uiCatalogKind::Badge {
                label,
                background,
                color,
            } => {
                let resolved = label.resolve(&self.data_model);
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Badge { label: resolved });
                if let Some(n) = tree.get_mut(id) {
                    n.paint.background = Some(background.unwrap_or([14, 102, 72, 255]));
                    n.text_style.color = color.unwrap_or([240, 253, 244, 255]);
                }
                id
            }
            A2uiCatalogKind::Button {
                label,
                action,
                background,
                color,
                width,
                height,
            } => {
                if action.trim().is_empty() {
                    ctx.active_stack.remove(comp_id);
                    return Err(self.prop_err(&comp.id, "Button.action must not be empty or whitespace"));
                }
                let bw = match width {
                    Some(w) => Some(self.check_pos_f32(&comp.id, "width", *w)?),
                    None => None,
                };
                let bh = match height {
                    Some(h) => Some(self.check_pos_f32(&comp.id, "height", *h)?),
                    None => None,
                };
                let resolved = label.resolve(&self.data_model);
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Button {
                        label: resolved,
                        action_id: action.clone(),
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    if let Some(bg) = background {
                        n.paint.background = Some(*bg);
                        n.paint.gradient = None;
                    } else {
                        n.paint.background = Some(self.theme.primary);
                        n.paint.gradient = Some(GradientPaint {
                            start: self.theme.primary,
                            end: [
                                self.theme.primary[0].saturating_sub(14),
                                self.theme.primary[1].saturating_sub(20),
                                self.theme.primary[2].saturating_sub(10),
                                self.theme.primary[3],
                            ],
                            angle_deg: 180.0,
                        });
                    }
                    if let Some(fg) = color {
                        n.text_style.color = *fg;
                    }
                    if let Some(w) = bw {
                        n.layout.width = SizeLength::Px(w);
                        n.layout.min_width = SizeLength::Px(w);
                    }
                    if let Some(h) = bh {
                        n.layout.height = SizeLength::Px(h);
                        n.layout.min_height = SizeLength::Px(h);
                    }
                }
                id
            }
            A2uiCatalogKind::CheckBox {
                label,
                checked,
                checked_path,
            } => {
                let resolved_label = label.resolve(&self.data_model);
                let is_checked = checked_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_bool)
                    .unwrap_or(*checked);
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Checkbox {
                        label: resolved_label,
                        checked: is_checked,
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.text_style.color = self.theme.text;
                }
                id
            }
            A2uiCatalogKind::Switch {
                label,
                checked,
                checked_path,
            } => {
                let resolved_label = label.resolve(&self.data_model);
                let is_checked = checked_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_bool)
                    .unwrap_or(*checked);
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Switch {
                        label: resolved_label,
                        checked: is_checked,
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.text_style.color = self.theme.text;
                }
                id
            }
            A2uiCatalogKind::TextField { value, placeholder } => {
                let val_str = value
                    .as_ref()
                    .map(|v| v.resolve(&self.data_model))
                    .unwrap_or_default();
                let caret = val_str.chars().count();
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Input {
                        value: val_str,
                        placeholder: truncate_utf8(placeholder, MAX_RESOLVED_TEXT_BYTES),
                        caret,
                        focused: false,
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.paint.border_color = Some([112, 134, 170, 255]);
                    n.paint.border_width = 1.5;
                }
                id
            }
            A2uiCatalogKind::Slider {
                label,
                value,
                value_path,
                min,
                max,
            } => {
                let live_val = value_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_f64)
                    .unwrap_or(*value);
                if !min.is_finite()
                    || !max.is_finite()
                    || !live_val.is_finite()
                    || *min >= *max
                    || !(*max - *min).is_finite()
                {
                    ctx.active_stack.remove(comp_id);
                    return Err(self.prop_err(
                        &comp.id,
                        format!(
                            "Slider requires finite min < max and finite value (min={min}, max={max}, value={live_val})"
                        ),
                    ));
                }
                let resolved_label = label.resolve(&self.data_model);
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Slider {
                        label: resolved_label,
                        value: live_val.clamp(*min, *max),
                        min: *min,
                        max: *max,
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.text_style.color = self.theme.text;
                }
                id
            }
            A2uiCatalogKind::Progress {
                value,
                value_path,
                max,
            } => {
                let live_val = value_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_f64)
                    .unwrap_or(*value);
                if !max.is_finite() || !live_val.is_finite() || *max <= 0.0 {
                    ctx.active_stack.remove(comp_id);
                    return Err(self.prop_err(
                        &comp.id,
                        format!(
                            "Progress requires finite max > 0 and finite value (max={max}, value={live_val})"
                        ),
                    ));
                }
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Progress {
                        value: live_val.clamp(0.0, *max),
                        max: *max,
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.paint.border_color = Some([112, 134, 170, 255]);
                    n.paint.border_width = 1.0;
                }
                id
            }
            A2uiCatalogKind::Divider => tree.add_node(parent, &comp.id, UiNodeKind::Divider),
            A2uiCatalogKind::Modal {
                title,
                open,
                children,
            } => {
                if ancestor_active && *open && comp.visible {
                    if ctx.open_modals >= 1 {
                        ctx.active_stack.remove(comp_id);
                        return Err(self.prop_err(
                            &comp.id,
                            "multiple simultaneous open Modals in a single A2UI surface are prohibited",
                        ));
                    }
                    ctx.open_modals += 1;
                }
                child_ids = children;
                let resolved_title = title.resolve(&self.data_model);
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Modal {
                        title: resolved_title,
                        open: *open,
                        scrim_color: [6, 10, 18, 210],
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.paint.background = Some(self.theme.surface);
                    n.paint.border_color = Some(self.theme.border);
                    n.text_style.color = self.theme.text;
                }
                id
            }
            A2uiCatalogKind::SplatView {
                source_uri,
                inline_splats_3d,
                inline_splats_2d,
                mode,
                wireframe,
                wireframe_budget,
                max_splats,
                slice_plane,
                camera,
                a11y_summary,
                overlay_children,
                overlay_scrim_color,
                peak_luma_estimate,
            } => {
                child_ids = overlay_children;

                // Optional AG-UI incremental data-model bindings under `/splats/<id>` or `/splats`.
                let patch_obj = self
                    .data_model
                    .pointer(&format!("/splats/{}", comp.id))
                    .or_else(|| self.data_model.pointer("/splats"))
                    .and_then(Value::as_object);

                let resolved_uri = patch_obj
                    .and_then(|o| o.get("sourceUri").and_then(Value::as_str))
                    .map(str::to_string)
                    .or_else(|| {
                        source_uri
                            .as_deref()
                            .map(|s| interpolate_json_pointers(s, &self.data_model))
                    });

                let source = if let Some(s3d) = inline_splats_3d {
                    let vec3d = s3d
                        .iter()
                        .map(|s| GaussianSplat3D {
                            center: Vec3::new(s.center[0], s.center[1], s.center[2]),
                            scale: Vec3::new(s.scale[0], s.scale[1], s.scale[2]),
                            rot_quat: s.rot_quat,
                            opacity: s.opacity,
                            color: OklchColor::new(s.color[0], s.color[1], s.color[2], s.color[3]),
                            sh_offset: 0,
                            sh_degree: 0,
                            cluster_id: 0,
                        })
                        .collect();
                    SplatSourceRef::Procedural(vec3d)
                } else if let Some(s2d) = inline_splats_2d {
                    let vec2d = s2d
                        .iter()
                        .map(|s| GaussianSplat2D {
                            center: Vec2::new(s.center[0], s.center[1]),
                            inv_cov_upper: s.cov_2d,
                            opacity: s.opacity,
                            color: OklchColor::new(s.color[0], s.color[1], s.color[2], s.color[3]),
                        })
                        .collect();
                    SplatSourceRef::Procedural2D(vec2d)
                } else {
                    let uri = resolved_uri.unwrap_or_default();
                    if !uri.is_empty()
                        && let Err(reason) = validate_splat_source_uri(&uri)
                    {
                        return Err(self.prop_err(&comp.id, reason));
                    }
                    SplatSourceRef::AssetUri(uri)
                };

                let mode_str = patch_obj
                    .and_then(|o| o.get("mode").and_then(Value::as_str))
                    .or(mode.as_deref());
                let resolved_mode = match mode_str {
                    Some(s) => match SplatRenderMode::parse_mode(s) {
                        Ok(m) => m,
                        Err(_) => match s {
                            "splat_3d" | "hybrid" => SplatRenderMode::Radiance3D,
                            "splat_2d" => SplatRenderMode::PlanarDisk2D,
                            "splat_point" => SplatRenderMode::DataFieldAdditive,
                            "wireframe" => SplatRenderMode::DataFieldOit,
                            other => {
                                return Err(self.prop_err(
                                    &comp.id,
                                    format!("unknown SplatView mode '{other}'"),
                                ));
                            }
                        },
                    },
                    None => {
                        if inline_splats_2d.is_some() {
                            SplatRenderMode::Image2D
                        } else {
                            SplatRenderMode::Radiance3D
                        }
                    }
                };

                let mut cam_dto = camera.as_deref().cloned().unwrap_or_default();
                if let Some(cam_patch) = patch_obj
                    .and_then(|o| o.get("camera"))
                    .and_then(Value::as_object)
                {
                    if let Some(arr) = cam_patch.get("eye").and_then(Value::as_array)
                        && arr.len() == 3
                    {
                        cam_dto.eye = [
                            arr[0].as_f64().unwrap_or(cam_dto.eye[0]),
                            arr[1].as_f64().unwrap_or(cam_dto.eye[1]),
                            arr[2].as_f64().unwrap_or(cam_dto.eye[2]),
                        ];
                    }
                    if let Some(arr) = cam_patch.get("target").and_then(Value::as_array)
                        && arr.len() == 3
                    {
                        cam_dto.target = [
                            arr[0].as_f64().unwrap_or(cam_dto.target[0]),
                            arr[1].as_f64().unwrap_or(cam_dto.target[1]),
                            arr[2].as_f64().unwrap_or(cam_dto.target[2]),
                        ];
                    }
                    if let Some(arr) = cam_patch.get("up").and_then(Value::as_array)
                        && arr.len() == 3
                    {
                        cam_dto.up = [
                            arr[0].as_f64().unwrap_or(cam_dto.up[0]),
                            arr[1].as_f64().unwrap_or(cam_dto.up[1]),
                            arr[2].as_f64().unwrap_or(cam_dto.up[2]),
                        ];
                    }
                    if let Some(fov) = cam_patch.get("fovYRad").and_then(Value::as_f64) {
                        cam_dto.fov_y_rad = fov;
                    }
                    if let Some(zn) = cam_patch.get("zNear").and_then(Value::as_f64) {
                        cam_dto.z_near = zn;
                    }
                    if let Some(zf) = cam_patch.get("zFar").and_then(Value::as_f64) {
                        cam_dto.z_far = zf;
                    }
                    if let Some(ortho) = cam_patch.get("orthographic").and_then(Value::as_bool) {
                        cam_dto.orthographic = ortho;
                    }
                }

                let resolved_camera = SplatCamera {
                    eye: cam_dto.eye,
                    target: cam_dto.target,
                    up: cam_dto.up,
                    fov_y_rad: cam_dto.fov_y_rad,
                    z_near: cam_dto.z_near,
                    z_far: cam_dto.z_far,
                    orthographic: cam_dto.orthographic,
                };

                let resolved_max_splats = patch_obj
                    .and_then(|o| o.get("maxSplats").and_then(Value::as_u64))
                    .map(|n| n.min(u32::MAX as u64) as u32)
                    .or(*max_splats)
                    .unwrap_or(50_000);
                let resolved_wireframe = patch_obj
                    .and_then(|o| o.get("wireframe").and_then(Value::as_bool))
                    .unwrap_or(*wireframe || mode_str == Some("wireframe") || mode_str == Some("hybrid"));
                let resolved_wireframe_budget = patch_obj
                    .and_then(|o| o.get("wireframeBudget").and_then(Value::as_u64))
                    .map(|n| n.min(u32::MAX as u64) as u32)
                    .or(*wireframe_budget)
                    .unwrap_or(128);
                let resolved_slice_plane = patch_obj
                    .and_then(|o| {
                        o.get("slicePlane").or_else(|| {
                            o.get("filter").and_then(|f| f.get("slicePlane"))
                        })
                    })
                    .and_then(Value::as_array)
                    .and_then(|arr| {
                        if arr.len() == 4 {
                            Some([
                                arr[0].as_f64()? as f32,
                                arr[1].as_f64()? as f32,
                                arr[2].as_f64()? as f32,
                                arr[3].as_f64()? as f32,
                            ])
                        } else {
                            None
                        }
                    })
                    .or_else(|| {
                        slice_plane.as_deref().map(|sp| [sp[0] as f32, sp[1] as f32, sp[2] as f32, sp[3] as f32])
                    });
                let resolved_summary = patch_obj
                    .and_then(|o| o.get("a11ySummary").and_then(Value::as_str))
                    .map(str::to_string)
                    .unwrap_or_else(|| interpolate_json_pointers(a11y_summary, &self.data_model));
                let resolved_peak_luma = patch_obj
                    .and_then(|o| o.get("peakLumaEstimate").and_then(Value::as_f64))
                    .map(|v| v as f32)
                    .or(*peak_luma_estimate)
                    .unwrap_or(0.85);

                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::SplatViewport {
                        source,
                        mode: resolved_mode,
                        camera: resolved_camera,
                        wireframe: resolved_wireframe,
                        wireframe_budget: resolved_wireframe_budget,
                        max_splats: resolved_max_splats,
                        slice_plane: resolved_slice_plane,
                        iso_contours: Vec::new(),
                        semantics: SplatAccessibilitySummary {
                            summary: resolved_summary.clone(),
                            peak_luma_upper_bound: resolved_peak_luma,
                        },
                        clusters: Vec::new(),
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.layout.width = SizeLength::Px(480.0);
                    n.layout.height = SizeLength::Px(320.0);
                    n.layout.direction = Direction::Column;
                    n.layout.padding = [12.0; 4];
                    n.layout.gap = 8.0;
                    n.paint.background = *overlay_scrim_color;
                    n.paint.border_color = Some(self.theme.border);
                    if !resolved_summary.trim().is_empty() {
                        n.a11y.label = Some(resolved_summary);
                    }
                }
                id
            }
            A2uiCatalogKind::Table {
                columns,
                rows,
                rows_path,
                editable,
                filter_query,
                row_height,
                height,
            } => {
                if columns.is_empty() || columns.len() > MAX_A2UI_TABLE_COLUMNS {
                    ctx.active_stack.remove(comp_id);
                    return Err(self.prop_err(
                        &comp.id,
                        format!(
                            "Table.columns length must be in 1..={MAX_A2UI_TABLE_COLUMNS}, got {}",
                            columns.len()
                        ),
                    ));
                }
                let mut lowered_cols = Vec::with_capacity(columns.len());
                for (ci, col) in columns.iter().enumerate() {
                    let w = self.check_pos_f32(&comp.id, &format!("columns[{ci}].width"), col.width)?;
                    lowered_cols.push(TableColumn {
                        title: truncate_utf8(&col.title, MAX_RESOLVED_TEXT_BYTES),
                        width: w.clamp(40.0, 1200.0),
                        sortable: col.sortable,
                        align: TextAlignMode::Start,
                    });
                }
                let rh = match row_height {
                    Some(v) => self.check_pos_f32(&comp.id, "rowHeight", *v)?.clamp(18.0, 120.0),
                    None => 30.0,
                };
                let explicit_h = match height {
                    Some(v) => Some(self.check_pos_f32(&comp.id, "height", *v)?),
                    None => None,
                };
                let resolved_rows: Vec<Vec<String>> = if let Some(path) = rows_path.as_deref()
                    && let Some(Value::Array(arr)) = resolve_json_pointer(&self.data_model, path)
                {
                    if arr.len() > MAX_A2UI_TABLE_ROWS {
                        ctx.active_stack.remove(comp_id);
                        return Err(self.prop_err(
                            &comp.id,
                            format!(
                                "Table rows from '{path}' ({}) exceed MAX_A2UI_TABLE_ROWS ({MAX_A2UI_TABLE_ROWS})",
                                arr.len()
                            ),
                        ));
                    }
                    arr.iter()
                        .map(|r| match r {
                            Value::Array(cells) => cells
                                .iter()
                                .take(MAX_A2UI_TABLE_COLUMNS)
                                .map(|c| json_value_to_display_bounded(c, MAX_RESOLVED_TEXT_BYTES).0)
                                .collect(),
                            other => vec![json_value_to_display_bounded(other, MAX_RESOLVED_TEXT_BYTES).0],
                        })
                        .collect()
                } else {
                    if rows.len() > MAX_A2UI_TABLE_ROWS {
                        ctx.active_stack.remove(comp_id);
                        return Err(self.prop_err(
                            &comp.id,
                            format!(
                                "Table.rows length ({}) exceeds MAX_A2UI_TABLE_ROWS ({MAX_A2UI_TABLE_ROWS})",
                                rows.len()
                            ),
                        ));
                    }
                    rows.iter()
                        .enumerate()
                        .map(|(row_idx, r)| {
                            r.iter()
                                .take(MAX_A2UI_TABLE_COLUMNS)
                                .map(|c| c.resolve_with_index(&self.data_model, Some(row_idx)))
                                .collect()
                        })
                        .collect()
                };
                let fq = filter_query
                    .as_deref()
                    .map(|q| interpolate_json_pointers(q, &self.data_model))
                    .unwrap_or_default();
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Table {
                        columns: lowered_cols,
                        rows: resolved_rows,
                        sort_col: None,
                        sort_asc: true,
                        selected_row: None,
                        scroll_y: 0.0,
                        row_height: rh,
                        selected_rows: BTreeSet::new(),
                        focused_cell: None,
                        editing_cell: None,
                        edit_buffer: None,
                        col_width_overrides: BTreeMap::new(),
                        filter_query: fq,
                        editable: *editable,
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.paint.background = Some(self.theme.surface);
                    n.paint.border_color = Some([112, 134, 170, 255]);
                    n.paint.border_width = 1.5;
                    n.text_style.color = self.theme.text;
                    if let Some(h) = explicit_h {
                        n.layout.height = SizeLength::Px(h);
                        n.layout.min_height = SizeLength::Px(h.min(180.0));
                    }
                }
                id
            }
            A2uiCatalogKind::TreeView {
                items,
                selected,
                selected_path,
                height,
            } => {
                if items.len() > MAX_A2UI_TREE_ITEMS {
                    ctx.active_stack.remove(comp_id);
                    return Err(self.prop_err(
                        &comp.id,
                        format!(
                            "TreeView.items length ({}) exceeds MAX_A2UI_TREE_ITEMS ({MAX_A2UI_TREE_ITEMS})",
                            items.len()
                        ),
                    ));
                }
                let explicit_h = match height {
                    Some(v) => Some(self.check_pos_f32(&comp.id, "height", *v)?),
                    None => None,
                };
                let lowered_items: Vec<TreeItem> = items
                    .iter()
                    .enumerate()
                    .map(|(item_idx, it)| TreeItem {
                        id: truncate_utf8(&it.id, MAX_RESOLVED_TEXT_BYTES),
                        label: it.label.resolve_with_index(&self.data_model, Some(item_idx)),
                        depth: it.depth.min(32),
                        has_children: it.has_children,
                        expanded: it.expanded,
                        icon: None,
                    })
                    .collect();
                let resolved_sel = selected_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_str)
                    .map(String::from)
                    .or_else(|| selected.clone());
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::TreeView {
                        items: lowered_items,
                        selected: resolved_sel,
                        scroll_y: 0.0,
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.paint.background = Some(self.theme.surface);
                    n.paint.border_color = Some([112, 134, 170, 255]);
                    n.paint.border_width = 1.5;
                    n.text_style.color = self.theme.text;
                    if let Some(h) = explicit_h {
                        n.layout.height = SizeLength::Px(h);
                        n.layout.min_height = SizeLength::Px(h.min(140.0));
                    }
                }
                id
            }
            A2uiCatalogKind::Tabs {
                tabs,
                active,
                active_path,
            } => {
                if tabs.is_empty() || tabs.len() > MAX_A2UI_TABS {
                    ctx.active_stack.remove(comp_id);
                    return Err(self.prop_err(
                        &comp.id,
                        format!(
                            "Tabs.tabs length must be in 1..={MAX_A2UI_TABS}, got {}",
                            tabs.len()
                        ),
                    ));
                }
                let resolved_tabs: Vec<String> = tabs
                    .iter()
                    .enumerate()
                    .map(|(tab_idx, t)| t.resolve_with_index(&self.data_model, Some(tab_idx)))
                    .collect();
                let resolved_active = active_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                    .unwrap_or(*active)
                    .min(resolved_tabs.len() - 1);
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Tabs {
                        tabs: resolved_tabs,
                        active: resolved_active,
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.paint.background = Some(self.theme.surface);
                    n.paint.border_color = Some([112, 134, 170, 255]);
                    n.paint.border_width = 1.5;
                    n.text_style.color = self.theme.text;
                }
                id
            }
            A2uiCatalogKind::Select {
                label,
                options,
                selected,
                selected_path,
                placeholder,
            } => {
                if options.len() > MAX_A2UI_SELECT_OPTIONS {
                    ctx.active_stack.remove(comp_id);
                    return Err(self.prop_err(
                        &comp.id,
                        format!(
                            "Select.options length ({}) exceeds MAX_A2UI_SELECT_OPTIONS ({MAX_A2UI_SELECT_OPTIONS})",
                            options.len()
                        ),
                    ));
                }
                let resolved_label = label.resolve(&self.data_model);
                let resolved_sel = selected_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                    .or(*selected)
                    .filter(|&i| i < options.len());
                let bounded_opts: Vec<String> = options
                    .iter()
                    .map(|o| truncate_utf8(o, MAX_RESOLVED_TEXT_BYTES))
                    .collect();
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Select {
                        label: resolved_label.clone(),
                        options: bounded_opts,
                        selected: resolved_sel,
                        placeholder: truncate_utf8(placeholder, MAX_RESOLVED_TEXT_BYTES),
                        open: false,
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.paint.background = Some(self.theme.surface);
                    n.paint.border_color = Some([112, 134, 170, 255]);
                    n.paint.border_width = 1.5;
                    n.text_style.color = self.theme.text;
                    if !resolved_label.trim().is_empty() {
                        n.a11y.label = Some(resolved_label);
                    }
                }
                id
            }
            A2uiCatalogKind::Combobox {
                label,
                options,
                selected,
                query,
                query_path,
                placeholder,
            } => {
                if options.len() > MAX_A2UI_SELECT_OPTIONS {
                    ctx.active_stack.remove(comp_id);
                    return Err(self.prop_err(
                        &comp.id,
                        format!(
                            "Combobox.options length ({}) exceeds MAX_A2UI_SELECT_OPTIONS ({MAX_A2UI_SELECT_OPTIONS})",
                            options.len()
                        ),
                    ));
                }
                let resolved_label = label.resolve(&self.data_model);
                let resolved_query = query_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_str)
                    .map(String::from)
                    .or_else(|| {
                        query
                            .as_deref()
                            .map(|q| interpolate_json_pointers(q, &self.data_model))
                    })
                    .unwrap_or_default();
                let resolved_sel = (*selected).filter(|&i| i < options.len());
                let bounded_opts: Vec<String> = options
                    .iter()
                    .map(|o| truncate_utf8(o, MAX_RESOLVED_TEXT_BYTES))
                    .collect();
                let id = tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Combobox {
                        label: resolved_label.clone(),
                        options: bounded_opts,
                        selected: resolved_sel,
                        query: truncate_utf8(&resolved_query, MAX_RESOLVED_TEXT_BYTES),
                        placeholder: truncate_utf8(placeholder, MAX_RESOLVED_TEXT_BYTES),
                        open: false,
                    },
                );
                if let Some(n) = tree.get_mut(id) {
                    n.paint.background = Some(self.theme.surface);
                    n.paint.border_color = Some([112, 134, 170, 255]);
                    n.paint.border_width = 1.5;
                    n.text_style.color = self.theme.text;
                    if !resolved_label.trim().is_empty() {
                        n.a11y.label = Some(resolved_label);
                    }
                }
                id
            }
        };

        if let Some(ov) = &comp.layout {
            let ow = match ov.width {
                Some(w) => Some(self.check_pos_f32(&comp.id, "layout.width", w)?),
                None => None,
            };
            let oh = match ov.height {
                Some(h) => Some(self.check_pos_f32(&comp.id, "layout.height", h)?),
                None => None,
            };
            let omw = match ov.min_width {
                Some(mw) => Some(self.check_pos_f32(&comp.id, "layout.minWidth", mw)?),
                None => None,
            };
            let omh = match ov.min_height {
                Some(mh) => Some(self.check_pos_f32(&comp.id, "layout.minHeight", mh)?),
                None => None,
            };
            let om = match ov.margin {
                Some(m) => Some([
                    self.check_bounded_f32(&comp.id, "layout.margin[0]", m[0])?,
                    self.check_bounded_f32(&comp.id, "layout.margin[1]", m[1])?,
                    self.check_bounded_f32(&comp.id, "layout.margin[2]", m[2])?,
                    self.check_bounded_f32(&comp.id, "layout.margin[3]", m[3])?,
                ]),
                None => None,
            };
            if let Some(n) = tree.get_mut(node_id) {
                n.visible = comp.visible;
                if let Some(w) = ow {
                    n.layout.width = SizeLength::Px(w);
                }
                if let Some(h) = oh {
                    n.layout.height = SizeLength::Px(h);
                }
                if let Some(mw) = omw {
                    n.layout.min_width = SizeLength::Px(mw);
                }
                if let Some(mh) = omh {
                    n.layout.min_height = SizeLength::Px(mh);
                }
                if let Some(m) = om {
                    n.layout.margin = m;
                }
                if let Some(bg) = ov.background {
                    n.paint.background = Some(bg);
                    n.paint.gradient = None;
                }
            }
        } else if let Some(n) = tree.get_mut(node_id) {
            n.visible = comp.visible;
        }

        // 4. Apply official A2UI v1.0 `@accessibility` overrides onto `UiNode.a11y`
        if let Some(a11y_ov) = &comp.accessibility {
            let parsed_live = match a11y_ov.live.as_deref() {
                None => None,
                Some(s) if s.eq_ignore_ascii_case("off") => Some(AriaLive::Off),
                Some(s) if s.eq_ignore_ascii_case("polite") => Some(AriaLive::Polite),
                Some(s) if s.eq_ignore_ascii_case("assertive") => Some(AriaLive::Assertive),
                Some(other) => {
                    ctx.active_stack.remove(comp_id);
                    return Err(self.prop_err(
                        &comp.id,
                        format!(
                            "invalid @accessibility.live '{other}' (expected 'off', 'polite', or 'assertive')"
                        ),
                    ));
                }
            };
            if let Some(hint) = a11y_ov.role_hint.as_deref()
                && (hint.trim().is_empty()
                    || hint.len() > 64
                    || !hint
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
            {
                ctx.active_stack.remove(comp_id);
                return Err(self.prop_err(
                    &comp.id,
                    format!("invalid @accessibility.roleHint '{hint}'"),
                ));
            }
            if let Some(n) = tree.get_mut(node_id) {
                if let Some(lbl) = a11y_ov.label.as_deref() {
                    let resolved = interpolate_json_pointers(lbl, &self.data_model);
                    if !resolved.trim().is_empty() {
                        n.a11y.label = Some(resolved);
                    }
                }
                if let Some(desc) = a11y_ov.description.as_deref() {
                    let resolved = interpolate_json_pointers(desc, &self.data_model);
                    if !resolved.trim().is_empty() {
                        n.a11y.description = Some(resolved);
                    }
                }
                if let Some(live) = parsed_live {
                    n.a11y.live = live;
                }
            }
        }

        let children_active = ancestor_active
            && comp.visible
            && !matches!(comp.kind, A2uiCatalogKind::Modal { open: false, .. });
        for cid in child_ids {
            self.lower_component(cid, node_id, depth + 1, children_active, tree, ctx)?;
        }
        ctx.active_stack.remove(comp_id);
        Ok(())
    }
}

/// Multi-surface A2UI v1.0 registry processing incremental envelopes & agent actions.
#[derive(Debug, Clone, Default)]
pub struct A2uiSurfaceRegistry {
    pub surfaces: BTreeMap<String, A2uiSurface>,
    pub pending_renderer_calls: Vec<(String, String, String, Value)>,
    pub outbound_agent_actions: Vec<(String, String, Value)>,
}

impl A2uiSurfaceRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses and applies an A2UI v1.0 JSON payload (official externally-tagged wire message,
    /// JSON array/JSONL, or legacy [`A2uiEnvelope`]) **atomically** (rolls back on any error).
    pub fn apply_json(&mut self, json_str: &str) -> Result<Vec<String>, A2uiError> {
        let messages = parse_a2ui_wire_or_envelope(json_str)?;
        let mut staged = self.clone();
        let mut touched = Vec::new();
        for msg in messages {
            if let Some(sid) = staged.apply_message(msg)?
                && !touched.contains(&sid)
            {
                touched.push(sid);
            }
        }
        *self = staged;
        Ok(touched)
    }

    /// Validates and applies an [`A2uiEnvelope`] **atomically** (all messages succeed or none).
    pub fn apply_envelope(&mut self, env: A2uiEnvelope) -> Result<Vec<String>, A2uiError> {
        if env.version != "1.0" {
            return Err(A2uiError::InvalidProtocolMessage(format!(
                "unsupported A2UI envelope version '{}' (expected '1.0')",
                env.version
            )));
        }
        if env.messages.is_empty() {
            return Err(A2uiError::InvalidProtocolMessage(String::from(
                "A2UI envelope messages array must not be empty",
            )));
        }
        let mut staged = self.clone();
        let mut touched = Vec::new();
        for msg in env.messages {
            if let Some(sid) = staged.apply_message(msg)?
                && !touched.contains(&sid)
            {
                touched.push(sid);
            }
        }
        *self = staged;
        Ok(touched)
    }

    pub fn apply_message(&mut self, msg: A2uiMessage) -> Result<Option<String>, A2uiError> {
        match msg {
            A2uiMessage::CreateSurface {
                surface_id,
                catalog_id,
                root_id,
                theme,
            } => {
                if surface_id.trim().is_empty()
                    || root_id.trim().is_empty()
                    || catalog_id.trim().is_empty()
                {
                    return Err(A2uiError::InvalidProtocolMessage(String::from(
                        "createSurface requires non-empty surfaceId, catalogId, and rootId",
                    )));
                }
                if !STANDARD_CATALOG_IDS.contains(&catalog_id.as_str()) {
                    return Err(A2uiError::InvalidProtocolMessage(format!(
                        "unknown A2UI catalogId '{}' (supported: {:?})",
                        catalog_id, STANDARD_CATALOG_IDS
                    )));
                }
                if !self.surfaces.contains_key(&surface_id) && self.surfaces.len() >= MAX_SURFACES {
                    return Err(A2uiError::ResourceLimitExceeded(format!(
                        "surface count exceeds MAX_SURFACES ({MAX_SURFACES})"
                    )));
                }
                let next_rev = self
                    .surfaces
                    .get(&surface_id)
                    .map_or(1, |s| s.revision.saturating_add(1));
                let sid = surface_id.clone();
                self.surfaces.insert(
                    surface_id.clone(),
                    A2uiSurface {
                        surface_id,
                        catalog_id,
                        root_id,
                        theme,
                        components: BTreeMap::new(),
                        data_model: Value::Object(serde_json::Map::new()),
                        revision: next_rev,
                    },
                );
                Ok(Some(sid))
            }
            A2uiMessage::UpdateComponents {
                surface_id,
                components,
            } => {
                let surf = self
                    .surfaces
                    .get_mut(&surface_id)
                    .ok_or_else(|| A2uiError::UnknownSurface(surface_id.clone()))?;
                for c in &components {
                    if c.id.trim().is_empty() {
                        return Err(A2uiError::InvalidProtocolMessage(String::from(
                            "updateComponents component id must not be empty",
                        )));
                    }
                }
                let unique_new: BTreeSet<&str> = components
                    .iter()
                    .map(|c| c.id.as_str())
                    .filter(|id| !surf.components.contains_key(*id))
                    .collect();
                if surf.components.len().saturating_add(unique_new.len()) > MAX_COMPONENTS_PER_SURFACE
                {
                    return Err(A2uiError::ResourceLimitExceeded(format!(
                        "surface '{surface_id}' exceeds MAX_COMPONENTS_PER_SURFACE ({MAX_COMPONENTS_PER_SURFACE})"
                    )));
                }
                for c in components {
                    surf.components.insert(c.id.clone(), c);
                }
                surf.revision = surf.revision.saturating_add(1);
                Ok(Some(surface_id))
            }
            A2uiMessage::UpdateDataModel {
                surface_id,
                path,
                value,
            } => {
                let surf = self
                    .surfaces
                    .get_mut(&surface_id)
                    .ok_or_else(|| A2uiError::UnknownSurface(surface_id.clone()))?;
                let segs = parse_rfc6901_pointer(&path)?;
                let (val_nodes, val_bytes) = check_json_value_budget(
                    &value,
                    segs.len(),
                    MAX_JSON_VALUE_NODES,
                    MAX_JSON_VALUE_BYTES,
                    MAX_JSON_VALUE_DEPTH,
                )
                .map_err(A2uiError::ResourceLimitExceeded)?;
                ensure_set_json_pointer_budget(
                    &surf.data_model,
                    &segs,
                    &path,
                    val_nodes,
                    val_bytes,
                )?;
                set_json_pointer(&mut surf.data_model, &path, value)?;
                surf.revision = surf.revision.saturating_add(1);
                Ok(Some(surface_id))
            }
            A2uiMessage::DeleteSurface { surface_id } => {
                self.surfaces.remove(&surface_id);
                self.pending_renderer_calls
                    .retain(|(sid, _, _, _)| sid != &surface_id);
                self.outbound_agent_actions
                    .retain(|(sid, _, _)| sid != &surface_id);
                Ok(Some(surface_id))
            }
            A2uiMessage::CallRendererFunction {
                surface_id,
                call_id,
                function_name,
                args,
            } => {
                if !self.surfaces.contains_key(&surface_id) {
                    return Err(A2uiError::UnknownSurface(surface_id));
                }
                if call_id.trim().is_empty() || function_name.trim().is_empty() {
                    return Err(A2uiError::InvalidProtocolMessage(String::from(
                        "callRendererFunction requires non-empty callId and functionName",
                    )));
                }
                if self.pending_renderer_calls.len() >= MAX_QUEUED_CALLS {
                    return Err(A2uiError::ResourceLimitExceeded(format!(
                        "pending_renderer_calls exceeds MAX_QUEUED_CALLS ({MAX_QUEUED_CALLS})"
                    )));
                }
                self.pending_renderer_calls
                    .push((surface_id.clone(), call_id, function_name, args));
                Ok(Some(surface_id))
            }
            A2uiMessage::CallAgentFunction {
                surface_id,
                action_name,
                context,
            } => {
                if !self.surfaces.contains_key(&surface_id) {
                    return Err(A2uiError::UnknownSurface(surface_id));
                }
                if action_name.trim().is_empty() {
                    return Err(A2uiError::InvalidProtocolMessage(String::from(
                        "callAgentFunction requires non-empty actionName",
                    )));
                }
                if self.outbound_agent_actions.len() >= MAX_QUEUED_CALLS {
                    return Err(A2uiError::ResourceLimitExceeded(format!(
                        "outbound_agent_actions exceeds MAX_QUEUED_CALLS ({MAX_QUEUED_CALLS})"
                    )));
                }
                self.outbound_agent_actions
                    .push((surface_id.clone(), action_name, context));
                Ok(Some(surface_id))
            }
        }
    }

    pub fn surface(&self, surface_id: &str) -> Option<&A2uiSurface> {
        self.surfaces.get(surface_id)
    }

    /// Drains all queued renderer calls so host runtimes do not leak memory across frames.
    pub fn drain_renderer_calls(&mut self) -> Vec<(String, String, String, Value)> {
        std::mem::take(&mut self.pending_renderer_calls)
    }

    /// Drains all queued outbound agent actions.
    pub fn drain_agent_actions(&mut self) -> Vec<(String, String, Value)> {
        std::mem::take(&mut self.outbound_agent_actions)
    }

    /// Emits an A2UI v1.0 `callAgentFunction` message when the user interacts with a widget.
    pub fn emit_user_action(
        &mut self,
        surface_id: &str,
        action_name: impl Into<String>,
        context: Value,
    ) -> A2uiMessage {
        let action_name = action_name.into();
        if self.outbound_agent_actions.len() >= MAX_QUEUED_CALLS {
            self.outbound_agent_actions.remove(0);
        }
        self.outbound_agent_actions
            .push((surface_id.to_string(), action_name.clone(), context.clone()));
        A2uiMessage::CallAgentFunction {
            surface_id: surface_id.to_string(),
            action_name,
            context,
        }
    }
}

/// Parses an RFC 6901 JSON Pointer into unescaped reference tokens.
/// - `""` -> `Ok(vec![])` (the root document)
/// - `"/"` -> `Ok(vec![""])` (key `""` inside root object, strictly per RFC 6901 §5)
/// - Rejects non-empty pointers lacking a leading `'/'` or containing invalid `~` escapes (`~2`, bare `~`).
pub(crate) fn parse_rfc6901_pointer(pointer: &str) -> Result<Vec<String>, A2uiError> {
    if pointer.is_empty() {
        return Ok(Vec::new());
    }
    if !pointer.starts_with('/') {
        return Err(A2uiError::InvalidJsonPointer(pointer.to_string()));
    }
    let mut segs = Vec::new();
    for raw in pointer[1..].split('/') {
        if segs.len() >= MAX_JSON_POINTER_DEPTH {
            return Err(A2uiError::InvalidJsonPointer(format!(
                "JSON pointer exceeds MAX_JSON_POINTER_DEPTH ({MAX_JSON_POINTER_DEPTH})"
            )));
        }
        let unescaped = unescape_pointer_segment(raw)
            .map_err(|_| A2uiError::InvalidJsonPointer(pointer.to_string()))?;
        segs.push(unescaped);
    }
    Ok(segs)
}

/// Strict RFC 6901 §4 array index parser: `"0"` or `[1-9][0-9]*` (rejects `"01"`, `"+0"`, `"-1"`, whitespace).
pub(crate) fn parse_rfc6901_array_index(seg: &str) -> Option<usize> {
    let bytes = seg.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    if bytes == b"0" {
        return Some(0);
    }
    if !(b'1'..=b'9').contains(&bytes[0]) {
        return None;
    }
    if !bytes[1..].iter().all(|b| b.is_ascii_digit()) {
        return None;
    }
    seg.parse::<usize>().ok()
}

/// Iteratively counts JSON AST nodes and estimated memory bytes while verifying nesting depth
/// (zero recursion; rejects oversized containers BEFORE pushing onto the traversal stack).
pub(crate) fn check_json_value_budget(
    val: &Value,
    base_depth: usize,
    max_nodes: usize,
    max_bytes: usize,
    max_depth: usize,
) -> Result<(usize, usize), String> {
    let mut stack = vec![(val, base_depth)];
    let mut nodes = 0usize;
    let mut bytes = 0usize;
    while let Some((cur, depth)) = stack.pop() {
        if depth > max_depth {
            return Err(format!(
                "JSON value depth exceeds MAX_JSON_VALUE_DEPTH ({max_depth})"
            ));
        }
        nodes += 1;
        if nodes > max_nodes {
            return Err(format!(
                "JSON value node count exceeds MAX_JSON_VALUE_NODES ({max_nodes})"
            ));
        }
        bytes = bytes.saturating_add(JSON_NODE_OVERHEAD_BYTES);
        match cur {
            Value::String(s) => {
                bytes = bytes.saturating_add(s.len());
            }
            Value::Array(arr) => {
                if !arr.is_empty() && depth + 1 > max_depth {
                    return Err(format!(
                        "JSON value depth exceeds MAX_JSON_VALUE_DEPTH ({max_depth})"
                    ));
                }
                let rem_nodes = max_nodes.saturating_sub(nodes).saturating_sub(stack.len());
                if arr.len() > rem_nodes {
                    return Err(format!(
                        "JSON value node count exceeds MAX_JSON_VALUE_NODES ({max_nodes})"
                    ));
                }
                for item in arr {
                    stack.push((item, depth + 1));
                }
            }
            Value::Object(map) => {
                if !map.is_empty() && depth + 1 > max_depth {
                    return Err(format!(
                        "JSON value depth exceeds MAX_JSON_VALUE_DEPTH ({max_depth})"
                    ));
                }
                let rem_nodes = max_nodes.saturating_sub(nodes).saturating_sub(stack.len());
                if map.len() > rem_nodes {
                    return Err(format!(
                        "JSON value node count exceeds MAX_JSON_VALUE_NODES ({max_nodes})"
                    ));
                }
                for (k, v) in map {
                    bytes = bytes.saturating_add(k.len());
                    if bytes > max_bytes {
                        return Err(format!(
                            "JSON value byte budget exceeds MAX_JSON_VALUE_BYTES ({max_bytes})"
                        ));
                    }
                    stack.push((v, depth + 1));
                }
            }
            _ => {}
        }
        if bytes > max_bytes {
            return Err(format!(
                "JSON value byte budget exceeds MAX_JSON_VALUE_BYTES ({max_bytes})"
            ));
        }
    }
    Ok((nodes, bytes))
}

/// Resolves pre-parsed RFC 6901 pointer segments against `root` without string re-escaping.
pub(crate) fn resolve_json_segments<'a>(root: &'a Value, segs: &[String]) -> Option<&'a Value> {
    let mut cur = root;
    for seg in segs {
        match cur {
            Value::Object(map) => {
                cur = map.get(seg)?;
            }
            Value::Array(arr) => {
                let idx = parse_rfc6901_array_index(seg)?;
                cur = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(cur)
}

/// Validates path syntax & total resulting `(nodes, bytes)` budget BEFORE `set_json_pointer` mutates `root`.
fn ensure_set_json_pointer_budget(
    root: &Value,
    segs: &[String],
    pointer: &str,
    val_nodes: usize,
    val_bytes: usize,
) -> Result<(), A2uiError> {
    if segs.is_empty() {
        return Ok(());
    }
    let (cur_nodes, cur_bytes) = check_json_value_budget(
        root,
        0,
        MAX_JSON_VALUE_NODES,
        MAX_JSON_VALUE_BYTES,
        MAX_JSON_VALUE_DEPTH,
    )
    .map_err(A2uiError::ResourceLimitExceeded)?;

    let mut removed_nodes = 0usize;
    let mut removed_bytes = 0usize;
    let mut added_nodes = val_nodes;
    let mut added_bytes = val_bytes;

    let mut cur = root;
    for (idx, seg) in segs.iter().enumerate() {
        let is_last = idx + 1 == segs.len();
        if is_last {
            match cur {
                Value::Object(map) => {
                    if let Some(old) = map.get(seg) {
                        let (rn, rb) = check_json_value_budget(
                            old,
                            0,
                            MAX_JSON_VALUE_NODES,
                            MAX_JSON_VALUE_BYTES,
                            MAX_JSON_VALUE_DEPTH,
                        )
                        .unwrap_or((0, 0));
                        removed_nodes = rn;
                        removed_bytes = rb;
                    } else {
                        added_bytes = added_bytes.saturating_add(seg.len());
                    }
                }
                Value::Array(arr) => {
                    if seg != "-" {
                        let i = parse_rfc6901_array_index(seg)
                            .ok_or_else(|| A2uiError::InvalidJsonPointer(pointer.to_string()))?;
                        if i < arr.len() {
                            let (rn, rb) = check_json_value_budget(
                                &arr[i],
                                0,
                                MAX_JSON_VALUE_NODES,
                                MAX_JSON_VALUE_BYTES,
                                MAX_JSON_VALUE_DEPTH,
                            )
                            .unwrap_or((0, 0));
                            removed_nodes = rn;
                            removed_bytes = rb;
                        } else if i > arr.len() {
                            return Err(A2uiError::InvalidJsonPointer(pointer.to_string()));
                        }
                    }
                }
                _ => {
                    let (rn, rb) = check_json_value_budget(
                        cur,
                        0,
                        MAX_JSON_VALUE_NODES,
                        MAX_JSON_VALUE_BYTES,
                        MAX_JSON_VALUE_DEPTH,
                    )
                    .unwrap_or((0, 0));
                    removed_nodes = rn;
                    removed_bytes = rb;
                    added_nodes = added_nodes.saturating_add(1);
                    added_bytes = added_bytes
                        .saturating_add(JSON_NODE_OVERHEAD_BYTES)
                        .saturating_add(seg.len());
                }
            }
        } else {
            match cur {
                Value::Object(map) => {
                    if let Some(next) = map.get(seg) {
                        cur = next;
                    } else {
                        let new_objs = segs.len() - 1 - idx;
                        added_nodes = added_nodes.saturating_add(new_objs);
                        added_bytes = added_bytes
                            .saturating_add(new_objs.saturating_mul(JSON_NODE_OVERHEAD_BYTES));
                        for s in &segs[idx..] {
                            added_bytes = added_bytes.saturating_add(s.len());
                        }
                        break;
                    }
                }
                Value::Array(arr) => {
                    let i = parse_rfc6901_array_index(seg)
                        .ok_or_else(|| A2uiError::InvalidJsonPointer(pointer.to_string()))?;
                    cur = arr
                        .get(i)
                        .ok_or_else(|| A2uiError::InvalidJsonPointer(pointer.to_string()))?;
                }
                _ => {
                    let (rn, rb) = check_json_value_budget(
                        cur,
                        0,
                        MAX_JSON_VALUE_NODES,
                        MAX_JSON_VALUE_BYTES,
                        MAX_JSON_VALUE_DEPTH,
                    )
                    .unwrap_or((0, 0));
                    removed_nodes = rn;
                    removed_bytes = rb;
                    let new_objs = segs.len() - idx;
                    added_nodes = added_nodes.saturating_add(new_objs);
                    added_bytes = added_bytes
                        .saturating_add(new_objs.saturating_mul(JSON_NODE_OVERHEAD_BYTES));
                    for s in &segs[idx..] {
                        added_bytes = added_bytes.saturating_add(s.len());
                    }
                    break;
                }
            }
        }
    }

    let next_nodes = cur_nodes
        .saturating_sub(removed_nodes)
        .saturating_add(added_nodes);
    let next_bytes = cur_bytes
        .saturating_sub(removed_bytes)
        .saturating_add(added_bytes);
    if next_nodes > MAX_JSON_VALUE_NODES {
        return Err(A2uiError::ResourceLimitExceeded(format!(
            "updateDataModel exceeds MAX_JSON_VALUE_NODES ({MAX_JSON_VALUE_NODES})"
        )));
    }
    if next_bytes > MAX_JSON_VALUE_BYTES {
        return Err(A2uiError::ResourceLimitExceeded(format!(
            "updateDataModel exceeds MAX_JSON_VALUE_BYTES ({MAX_JSON_VALUE_BYTES})"
        )));
    }
    Ok(())
}

/// Resolves a strict RFC 6901 JSON Pointer (`""`, `"/metrics/cpu"`) against `root`.
pub fn resolve_json_pointer<'a>(root: &'a Value, pointer: &str) -> Option<&'a Value> {
    let segs = parse_rfc6901_pointer(pointer).ok()?;
    resolve_json_segments(root, &segs)
}

/// Writes `val` into `root` at an RFC 6901 JSON Pointer (used by A2UI `updateDataModel`).
pub(crate) fn set_json_pointer(
    root: &mut Value,
    pointer: &str,
    val: Value,
) -> Result<(), A2uiError> {
    let segs = parse_rfc6901_pointer(pointer)?;
    if segs.is_empty() {
        *root = val;
        return Ok(());
    }
    let mut cur = root;
    for (idx, seg) in segs.iter().enumerate() {
        let is_last = idx + 1 == segs.len();
        if is_last {
            match cur {
                Value::Object(map) => {
                    map.insert(seg.clone(), val);
                    return Ok(());
                }
                Value::Array(arr) => {
                    if seg == "-" {
                        arr.push(val);
                        return Ok(());
                    }
                    let i = parse_rfc6901_array_index(seg)
                        .ok_or_else(|| A2uiError::InvalidJsonPointer(pointer.to_string()))?;
                    if i < arr.len() {
                        arr[i] = val;
                    } else if i == arr.len() {
                        arr.push(val);
                    } else {
                        return Err(A2uiError::InvalidJsonPointer(pointer.to_string()));
                    }
                    return Ok(());
                }
                _ => {
                    *cur = Value::Object(serde_json::Map::new());
                    if let Value::Object(map) = cur {
                        map.insert(seg.clone(), val);
                    }
                    return Ok(());
                }
            }
        } else {
            if !cur.is_object() && !cur.is_array() {
                *cur = Value::Object(serde_json::Map::new());
            }
            match cur {
                Value::Object(map) => {
                    cur = map
                        .entry(seg.clone())
                        .or_insert_with(|| Value::Object(serde_json::Map::new()));
                }
                Value::Array(arr) => {
                    let i = parse_rfc6901_array_index(seg)
                        .ok_or_else(|| A2uiError::InvalidJsonPointer(pointer.to_string()))?;
                    cur = arr
                        .get_mut(i)
                        .ok_or_else(|| A2uiError::InvalidJsonPointer(pointer.to_string()))?;
                }
                _ => unreachable!(),
            }
        }
    }
    Ok(())
}

/// Strict RFC 6901 §3-§4 reference token unescaper (`~1` -> `/`, `~0` -> `~`; rejects any other `~`).
pub(crate) fn unescape_pointer_segment(s: &str) -> Result<String, ()> {
    if !s.contains('~') {
        return Ok(s.to_string());
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '~' {
            match chars.next() {
                Some('0') => out.push('~'),
                Some('1') => out.push('/'),
                _ => return Err(()),
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

struct BoundedJsonWriter {
    buf: Vec<u8>,
    limit: usize,
    truncated: bool,
}

impl std::io::Write for BoundedJsonWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.buf.len() >= self.limit {
            self.truncated = true;
            return Err(std::io::Error::other("bounded JSON display limit reached"));
        }
        let rem = self.limit - self.buf.len();
        let take = data.len().min(rem);
        self.buf.extend_from_slice(&data[..take]);
        if take < data.len() {
            self.truncated = true;
            return Err(std::io::Error::other("bounded JSON display limit reached"));
        }
        Ok(take)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Formats `v` for UI display strictly capped at `max_bytes` WITHOUT cloning/serializing unbounded
/// strings or multi-megabyte JSON subtrees. Returns `(text, was_truncated)`.
fn json_value_to_display_bounded(v: &Value, max_bytes: usize) -> (String, bool) {
    if max_bytes == 0 {
        let non_empty = !matches!(v, Value::Null) && !matches!(v, Value::String(s) if s.is_empty());
        return (String::new(), non_empty);
    }
    match v {
        Value::Null => (String::new(), false),
        Value::Bool(b) => {
            let s = if *b { "true" } else { "false" };
            let out = truncate_utf8(s, max_bytes);
            let trunc = out.len() < s.len();
            (out, trunc)
        }
        Value::Number(n) => {
            let s = n.to_string();
            let out = truncate_utf8(&s, max_bytes);
            let trunc = out.len() < s.len();
            (out, trunc)
        }
        Value::String(s) => {
            let out = truncate_utf8(s, max_bytes);
            let trunc = out.len() < s.len();
            (out, trunc)
        }
        other => {
            let mut w = BoundedJsonWriter {
                buf: Vec::with_capacity(max_bytes.min(1024).saturating_add(4)),
                limit: max_bytes.saturating_add(4),
                truncated: false,
            };
            let _ = serde_json::to_writer(&mut w, other);
            // Strip any incomplete trailing UTF-8 sequence created at the hard byte cutoff.
            let mut valid_len = w.buf.len();
            while valid_len > 0 {
                match std::str::from_utf8(&w.buf[..valid_len]) {
                    Ok(_) => break,
                    Err(e) => valid_len = e.valid_up_to(),
                }
            }
            let s = std::str::from_utf8(&w.buf[..valid_len]).unwrap_or("");
            let out = truncate_utf8(s, max_bytes);
            let trunc = w.truncated || out.len() < s.len();
            (out, trunc)
        }
    }
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

/// Strictly O(N) RFC 6901 template interpolator bounded to [`MAX_RESOLVED_TEXT_BYTES`].
fn interpolate_json_pointers(template: &str, data: &Value) -> String {
    if !template.contains("{/") {
        return truncate_utf8(template, MAX_RESOLVED_TEXT_BYTES);
    }
    let mut out = String::with_capacity(template.len().min(MAX_RESOLVED_TEXT_BYTES));
    let bytes = template.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && out.len() < MAX_RESOLVED_TEXT_BYTES {
        if i + 2 <= bytes.len() && bytes[i] == b'{' && bytes[i + 1] == b'/' {
            let Some(rel_end) = template[i + 1..].find('}') else {
                // No closing '}' anywhere ahead -> copy remainder once in O(N) and break!
                let rem = MAX_RESOLVED_TEXT_BYTES - out.len();
                out.push_str(&truncate_utf8(&template[i..], rem));
                break;
            };
            let rem = MAX_RESOLVED_TEXT_BYTES - out.len();
            if rem == 0 {
                break;
            }
            let ptr = &template[i + 1..i + 1 + rel_end];
            let (truncated, did_truncate) = if let Some(val) = resolve_json_pointer(data, ptr) {
                json_value_to_display_bounded(val, rem)
            } else {
                let raw_tok = &template[i..=i + 1 + rel_end];
                let t = truncate_utf8(raw_tok, rem);
                let trunc = t.len() < raw_tok.len();
                (t, trunc)
            };
            out.push_str(&truncated);
            if did_truncate || out.len() >= MAX_RESOLVED_TEXT_BYTES {
                break;
            }
            i += 1 + rel_end + 1;
            continue;
        }
        let ch = template[i..].chars().next().unwrap_or('\0');
        if out.len() + ch.len_utf8() > MAX_RESOLVED_TEXT_BYTES {
            break;
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Strict SSRF & path-traversal validator for A2UI `SplatView.sourceUri` (`VUX-SPEC-12` `R-07`).
///
/// Permits only `https://` (public hosts only), `asset://`, and `vuxs://`. Rejects `file://`,
/// `http://`, `ftp://`, `169.254.169.254`, RFC 1918 private ranges, loopback (`127/8`, `::1`),
/// link-local (`fe80::/10`), ULA (`fc00::/7`), IPv4-mapped IPv6 (`::ffff:*`), metadata hostnames,
/// obfuscated numeric IPs, userinfo (`@`), and `..` traversal.
pub fn validate_splat_source_uri(uri: &str) -> Result<(), String> {
    let trimmed = uri.trim();
    if trimmed.len() > 2048 {
        return Err(String::from("SSRF guard: sourceUri exceeds 2048 bytes"));
    }
    if trimmed
        .bytes()
        .any(|b| b < 0x20 || b == 0x7f || b == b'\\')
    {
        return Err(String::from("SSRF guard: control char or backslash in sourceUri"));
    }
    let Some((scheme_raw, rest)) = trimmed.split_once("://") else {
        return Err(format!(
            "SSRF guard: sourceUri '{trimmed}' missing permitted scheme (https://, asset://, vuxs://)"
        ));
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    match scheme.as_str() {
        "asset" | "vuxs" => {
            if rest.is_empty() || rest.starts_with('/') || rest.contains("..") || rest.contains('@') {
                return Err(format!("SSRF guard: unsafe virtual path in sourceUri '{trimmed}'"));
            }
            if rest.split('/').any(|s| s.is_empty() || s == "." || s == "..") {
                return Err(format!("SSRF guard: invalid path segment in sourceUri '{trimmed}'"));
            }
            Ok(())
        }
        "https" => {
            let (authority, path) = match rest.find(['/', '?', '#']) {
                Some(idx) => (&rest[..idx], &rest[idx..]),
                None => (rest, ""),
            };
            if authority.is_empty() || authority.contains('@') || authority.contains('%') {
                return Err(String::from(
                    "SSRF guard: invalid authority, userinfo, or zone ID in sourceUri",
                ));
            }
            if path.contains("..") {
                return Err(String::from("SSRF guard: path traversal '..' in sourceUri"));
            }
            if let Some(after_open) = authority.strip_prefix('[') {
                let Some((ip6_s, tail)) = after_open.split_once(']') else {
                    return Err(String::from("SSRF guard: malformed IPv6 bracket"));
                };
                if !tail.is_empty() && !tail.starts_with(':') {
                    return Err(String::from("SSRF guard: malformed IPv6 port"));
                }
                let ip6: std::net::Ipv6Addr = ip6_s
                    .parse()
                    .map_err(|_| format!("SSRF guard: invalid IPv6 '{ip6_s}'"))?;
                if is_private_ipv6(ip6) {
                    return Err(format!("SSRF guard: private/loopback/metadata IPv6 '{ip6}' blocked"));
                }
                return Ok(());
            }
            let host_raw = match authority.rsplit_once(':') {
                Some((h, p)) => {
                    if p.parse::<u16>().is_err() {
                        return Err(String::from("SSRF guard: invalid port in sourceUri"));
                    }
                    h
                }
                None => authority,
            };
            let host = host_raw.trim_end_matches('.').to_ascii_lowercase();
            if host.is_empty()
                || host == "localhost"
                || host.ends_with(".localhost")
                || host.ends_with(".local")
                || host.ends_with(".internal")
                || host == "metadata"
                || host == "instance-data"
            {
                return Err(format!("SSRF guard: internal/metadata host '{host}' blocked"));
            }
            if let Ok(ip4) = host.parse::<std::net::Ipv4Addr>() {
                if is_private_ipv4(ip4) {
                    return Err(format!("SSRF guard: private/loopback/metadata IPv4 '{ip4}' blocked"));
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
                return Err(format!("SSRF guard: obfuscated numeric IP '{host}' blocked"));
            }
            if !host.contains('.') {
                return Err(format!("SSRF guard: non-FQDN host '{host}' blocked"));
            }
            Ok(())
        }
        other => Err(format!(
            "SSRF guard: forbidden scheme '{other}://' in sourceUri (only https://, asset://, vuxs:// permitted)"
        )),
    }
}

pub(crate) fn is_private_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    a == 0
        || a == 10
        || (a == 100 && (64..=127).contains(&b))
        || a == 127
        || (a == 169 && b == 254)
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 0 && (c == 0 || c == 2))
        || (a == 192 && b == 168)
        || (a == 198 && (18..=19).contains(&b))
        || a >= 224
}

pub(crate) fn is_private_ipv6(ip: std::net::Ipv6Addr) -> bool {
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return true;
    }
    let s = ip.segments();
    if (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80 {
        return true;
    }
    if let Some(ip4) = ip.to_ipv4_mapped().or_else(|| ip.to_ipv4()) {
        return is_private_ipv4(ip4);
    }
    (s[0] == 0x0064 && s[1] == 0xff9b)
        || s[0] == 0x2002
        || (s[0] == 0x2001 && s[1] == 0x0000)
}
