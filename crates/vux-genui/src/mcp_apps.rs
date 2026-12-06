//! **MCP Apps (`ext-apps`, `io.modelcontextprotocol/ui`)** Resource Descriptors &
//! Strict JSON Schema Draft 2020-12 Exporter for LLM Constrained Decoding (`VUX-SPEC-09` ADR-21).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::a2ui::A2uiSurface;

/// MCP Apps UI capability declaration advertised via `io.modelcontextprotocol/ui`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAppUiCapabilities {
    pub extension_id: String,
    pub supported_mime_types: Vec<String>,
    pub pre_render_equation_gate: bool,
    pub wcag_aa_enforced: bool,
    pub zero_arbitrary_html_js: bool,
}

impl Default for McpAppUiCapabilities {
    fn default() -> Self {
        Self {
            extension_id: String::from("io.modelcontextprotocol/ui"),
            supported_mime_types: vec![
                String::from("application/vnd.vectorux.a2ui+json"),
                String::from("text/html;profile=mcp-app"),
            ],
            pre_render_equation_gate: true,
            wcag_aa_enforced: true,
            zero_arbitrary_html_js: true,
        }
    }
}

/// MCP Tool `_meta.ui` block binding a tool response to a `ui://` surface resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolUiMeta {
    pub resource_uri: String,
    pub visibility: Vec<String>,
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
}

/// Builds a compliant MCP Apps `ui://<namespace>/<surface_id>` resource descriptor from an A2UI surface.
pub fn mcp_resource_for_surface(namespace: &str, surface: &A2uiSurface) -> McpAppUiResource {
    let clean_ns = namespace
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect::<String>();
    let clean_id = surface
        .surface_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect::<String>();
    let uri = format!(
        "ui://{}/{}",
        if clean_ns.is_empty() { "vectorux" } else { &clean_ns },
        if clean_id.is_empty() { "surface" } else { &clean_id }
    );
    McpAppUiResource {
        uri: uri.clone(),
        name: format!("VectorUX Surface: {}", surface.surface_id),
        mime_type: String::from("application/vnd.vectorux.a2ui+json"),
        tool_meta: McpToolUiMeta {
            resource_uri: uri,
            visibility: vec![String::from("model"), String::from("app")],
        },
        capabilities: McpAppUiCapabilities::default(),
        surface_revision: surface.revision,
        payload: serde_json::to_value(surface).unwrap_or(Value::Null),
    }
}

/// Exports a strict **JSON Schema Draft 2020-12** for the VectorUX A2UI v1.0 catalog so LLMs
/// using constrained decoding / structured output can ONLY emit valid, safe, verifiable components.
pub fn export_a2ui_json_schema() -> Value {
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
                "items": {
                    "oneOf": [
                        {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["type", "surfaceId", "rootId"],
                            "properties": {
                                "type": { "const": "createSurface" },
                                "surfaceId": { "type": "string", "minLength": 1 },
                                "catalogId": { "type": "string", "default": "vectorux.standard.v1" },
                                "rootId": { "type": "string", "minLength": 1 },
                                "theme": { "$ref": "#/$defs/theme" }
                            }
                        },
                        {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["type", "surfaceId", "components"],
                            "properties": {
                                "type": { "const": "updateComponents" },
                                "surfaceId": { "type": "string", "minLength": 1 },
                                "components": {
                                    "type": "array",
                                    "items": { "$ref": "#/$defs/component" }
                                }
                            }
                        },
                        {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["type", "surfaceId", "value"],
                            "properties": {
                                "type": { "const": "updateDataModel" },
                                "surfaceId": { "type": "string", "minLength": 1 },
                                "path": { "type": "string", "pattern": "^(|/.*)$" },
                                "value": {}
                            }
                        },
                        {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["type", "surfaceId"],
                            "properties": {
                                "type": { "const": "deleteSurface" },
                                "surfaceId": { "type": "string", "minLength": 1 }
                            }
                        }
                    ]
                }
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
                    { "type": "string" },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["path"],
                        "properties": {
                            "path": { "type": "string", "pattern": "^/.*$" }
                        }
                    }
                ]
            },
            "component": {
                "type": "object",
                "required": ["id", "component"],
                "properties": {
                    "id": { "type": "string", "minLength": 1 },
                    "component": {
                        "enum": [
                            "Column", "Row", "Grid", "Card", "Text", "Badge",
                            "Button", "CheckBox", "TextField", "Slider",
                            "Progress", "Divider", "Modal"
                        ]
                    },
                    "visible": { "type": "boolean" },
                    "layout": {
                        "type": "object",
                        "properties": {
                            "width": { "type": "number", "minimum": 1 },
                            "height": { "type": "number", "minimum": 1 },
                            "minWidth": { "type": "number", "minimum": 24 },
                            "minHeight": { "type": "number", "minimum": 24 }
                        }
                    }
                }
            }
        }
    })
}
