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
use vux_runtime::{
    AlignMode, Direction, GradientPaint, JustifyMode, SizeLength, UiNodeKind, UiTree,
    scene::UiNodeId,
};

/// Maximum nesting depth of an A2UI component tree (prevents stack exhaustion).
pub const MAX_TREE_DEPTH: usize = 64;
/// Maximum lowered `UiTree` nodes per A2UI surface (prevents exponential expansion DoS).
pub const MAX_LOWERED_NODES: usize = 4_096;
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

/// A2UI text value: either literal text (supporting `"{/json/pointer}"` interpolation) or direct
/// JSON-Pointer binding `{"path": "/metrics/status"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum A2uiTextValue {
    Literal(String),
    Bound { path: String },
}

impl A2uiTextValue {
    pub fn resolve(&self, data_model: &Value) -> String {
        match self {
            Self::Bound { path } => resolve_json_pointer(data_model, path)
                .map(|v| json_value_to_display_bounded(v, MAX_RESOLVED_TEXT_BYTES).0)
                .unwrap_or_default(),
            Self::Literal(s) => interpolate_json_pointers(s, data_model),
        }
    }
}

/// Strictly bounded A2UI v1.0 standard component catalog (no raw HTML/JS injection possible!).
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
            } => {
                let g = self.check_nonneg_f32(&comp.id, "gap", *gap)?;
                child_ids = children;
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Container);
                if let Some(n) = tree.get_mut(id) {
                    n.layout.direction = Direction::Row;
                    n.layout.gap = g;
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
            A2uiCatalogKind::TextField { value, placeholder } => {
                let val_str = value
                    .as_ref()
                    .map(|v| v.resolve(&self.data_model))
                    .unwrap_or_default();
                let caret = val_str.chars().count();
                tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Input {
                        value: val_str,
                        placeholder: truncate_utf8(placeholder, MAX_RESOLVED_TEXT_BYTES),
                        caret,
                        focused: false,
                    },
                )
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
                tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Progress {
                        value: live_val.clamp(0.0, *max),
                        max: *max,
                    },
                )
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

    /// Parses and applies an A2UI v1.0 JSON envelope **atomically** (rolls back on any error).
    pub fn apply_json(&mut self, json_str: &str) -> Result<Vec<String>, A2uiError> {
        let env: A2uiEnvelope =
            serde_json::from_str(json_str).map_err(|e| A2uiError::JsonParseError(e.to_string()))?;
        self.apply_envelope(env)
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
