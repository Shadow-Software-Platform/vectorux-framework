//! **MCP Apps (`ext-apps`, `io.modelcontextprotocol/ui`)** Resource Descriptors &
//! Complete Strict JSON Schema Draft 2020-12 Exporter for LLM Constrained Decoding
//! (`VUX-SPEC-09` ADR-21).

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
            // Strictly declarative A2UI JSON only — no arbitrary HTML/JS MIME advertised!
            supported_mime_types: vec![String::from("application/vnd.vectorux.a2ui+json")],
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

    let component_variants = vec![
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
                    }
                ]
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
                    "layout": { "$ref": "#/$defs/layoutOverride" }
                },
                "oneOf": component_variants
            }
        }
    })
}
