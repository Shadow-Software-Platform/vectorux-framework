//! Google **A2UI v1.0** Declarative Component Catalog, Surface Registry & `UiTree` Lowering
//! (`VUX-SPEC-09` ADR-21).
//!
//! Supports:
//! - `createSurface` / `updateComponents` / `updateDataModel` / `deleteSurface`
//! - Bidirectional `callRendererFunction` / `callAgentFunction`
//! - RFC 6901 JSON-Pointer data-model bindings (`{"path": "/metrics/cpu"}` & `"{/metrics/cpu}"`)
//! - Strictly typed component catalog (zero arbitrary HTML/JS execution!)

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vux_runtime::{
    AlignMode, Direction, GradientPaint, JustifyMode, SizeLength, UiNodeKind, UiTree,
    scene::UiNodeId,
};

/// Errors produced when validating or lowering A2UI v1.0 surfaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum A2uiError {
    UnknownSurface(String),
    UnknownComponentRoot { surface_id: String, root_id: String },
    CyclicComponentGraph { surface_id: String, component_id: String },
    InvalidJsonPointer(String),
    JsonParseError(String),
}

impl core::fmt::Display for A2uiError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnknownSurface(id) => write!(f, "unknown A2UI surface '{id}'"),
            Self::UnknownComponentRoot { surface_id, root_id } => {
                write!(f, "surface '{surface_id}' missing root component '{root_id}'")
            }
            Self::CyclicComponentGraph { surface_id, component_id } => {
                write!(f, "cyclic component graph in surface '{surface_id}' at '{component_id}'")
            }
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
        /// RFC 6901 JSON pointer (`""` or `"/"` replaces root object; `"/metrics/cpu"` writes path).
        #[serde(default)]
        path: String,
        value: Value,
    },
    #[serde(rename_all = "camelCase")]
    DeleteSurface {
        surface_id: String,
    },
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
    [42, 108, 232, 255]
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
                .map(json_value_to_display)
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
        #[serde(default)]
        padding: Option<f32>,
    },
    Row {
        #[serde(default)]
        children: Vec<String>,
        #[serde(default = "default_gap")]
        gap: f32,
        #[serde(default)]
        justify: Option<String>,
        #[serde(default)]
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
        #[serde(default)]
        padding: Option<f32>,
    },
    Text {
        text: A2uiTextValue,
        #[serde(default)]
        variant: Option<String>,
        #[serde(default)]
        color: Option<[u8; 4]>,
    },
    Badge {
        label: A2uiTextValue,
        #[serde(default)]
        background: Option<[u8; 4]>,
        #[serde(default)]
        color: Option<[u8; 4]>,
    },
    Button {
        label: A2uiTextValue,
        action: String,
        #[serde(default)]
        background: Option<[u8; 4]>,
        #[serde(default)]
        color: Option<[u8; 4]>,
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        height: Option<f32>,
    },
    CheckBox {
        label: A2uiTextValue,
        #[serde(default)]
        checked: bool,
        #[serde(default, rename = "checkedPath", alias = "checked_path")]
        checked_path: Option<String>,
    },
    TextField {
        #[serde(default)]
        value: Option<A2uiTextValue>,
        #[serde(default)]
        placeholder: String,
    },
    Slider {
        label: A2uiTextValue,
        #[serde(default)]
        value: f64,
        #[serde(default, rename = "valuePath", alias = "value_path")]
        value_path: Option<String>,
        #[serde(default)]
        min: f64,
        #[serde(default = "default_slider_max")]
        max: f64,
    },
    Progress {
        #[serde(default)]
        value: f64,
        #[serde(default, rename = "valuePath", alias = "value_path")]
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
    #[serde(default)]
    pub width: Option<f32>,
    #[serde(default)]
    pub height: Option<f32>,
    #[serde(default)]
    pub min_width: Option<f32>,
    #[serde(default)]
    pub min_height: Option<f32>,
    #[serde(default)]
    pub margin: Option<[f32; 4]>,
    #[serde(default)]
    pub background: Option<[u8; 4]>,
}

/// Single flat A2UI v1.0 component record in the adjacency list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct A2uiComponent {
    pub id: String,
    #[serde(flatten)]
    pub kind: A2uiCatalogKind,
    #[serde(default)]
    pub layout: Option<A2uiLayoutOverride>,
    #[serde(default = "default_true")]
    pub visible: bool,
}

/// Materialized A2UI v1.0 surface state holding flat component map + live JSON data model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct A2uiSurface {
    pub surface_id: String,
    pub catalog_id: String,
    pub root_id: String,
    pub theme: A2uiTheme,
    pub components: BTreeMap<String, A2uiComponent>,
    pub data_model: Value,
    pub revision: u64,
}

impl A2uiSurface {
    /// Lowers this declarative A2UI v1.0 surface + live JSON data model into a `vux_runtime::UiTree`.
    pub fn to_ui_tree(&self) -> Result<UiTree, A2uiError> {
        if !self.components.contains_key(&self.root_id) {
            return Err(A2uiError::UnknownComponentRoot {
                surface_id: self.surface_id.clone(),
                root_id: self.root_id.clone(),
            });
        }
        let mut tree = UiTree::new(self.theme.background);
        let root_parent = tree.root;
        let mut visited = BTreeSet::new();
        self.lower_component(&self.root_id, root_parent, &mut tree, &mut visited)?;
        Ok(tree)
    }

    fn lower_component(
        &self,
        comp_id: &str,
        parent: UiNodeId,
        tree: &mut UiTree,
        visited: &mut BTreeSet<String>,
    ) -> Result<(), A2uiError> {
        if !visited.insert(comp_id.to_string()) {
            return Err(A2uiError::CyclicComponentGraph {
                surface_id: self.surface_id.clone(),
                component_id: comp_id.to_string(),
            });
        }
        let Some(comp) = self.components.get(comp_id) else {
            visited.remove(comp_id);
            return Ok(());
        };

        let mut child_ids: &[String] = &[];
        let node_id = match &comp.kind {
            A2uiCatalogKind::Column { children, gap, padding } => {
                child_ids = children;
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Container);
                if let Some(n) = tree.get_mut(id) {
                    n.layout.direction = Direction::Column;
                    n.layout.gap = *gap;
                    if let Some(p) = padding {
                        n.layout.padding = [*p; 4];
                    }
                }
                id
            }
            A2uiCatalogKind::Row { children, gap, justify, align } => {
                child_ids = children;
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Container);
                if let Some(n) = tree.get_mut(id) {
                    n.layout.direction = Direction::Row;
                    n.layout.gap = *gap;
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
            A2uiCatalogKind::Grid { children, columns, gap } => {
                child_ids = children;
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Container);
                if let Some(n) = tree.get_mut(id) {
                    n.layout.direction = Direction::Grid {
                        columns: (*columns).max(1),
                    };
                    n.layout.gap = *gap;
                }
                id
            }
            A2uiCatalogKind::Card { children, gap, padding } => {
                child_ids = children;
                let id = tree.add_node(parent, &comp.id, UiNodeKind::Card);
                if let Some(n) = tree.get_mut(id) {
                    n.layout.gap = *gap;
                    if let Some(p) = padding {
                        n.layout.padding = [*p; 4];
                    }
                    n.paint.background = Some(self.theme.surface);
                    n.paint.border_color = Some(self.theme.border);
                }
                id
            }
            A2uiCatalogKind::Text { text, variant, color } => {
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
            A2uiCatalogKind::Badge { label, background, color } => {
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
                                255,
                            ],
                            angle_deg: 180.0,
                        });
                    }
                    if let Some(fg) = color {
                        n.text_style.color = *fg;
                    }
                    if let Some(w) = width {
                        n.layout.width = SizeLength::Px(*w);
                        n.layout.min_width = SizeLength::Px(*w);
                    }
                    if let Some(h) = height {
                        n.layout.height = SizeLength::Px(*h);
                        n.layout.min_height = SizeLength::Px(*h);
                    }
                }
                id
            }
            A2uiCatalogKind::CheckBox { label, checked, checked_path } => {
                let resolved_label = label.resolve(&self.data_model);
                let is_checked = checked_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_bool)
                    .unwrap_or(*checked);
                tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Checkbox {
                        label: resolved_label,
                        checked: is_checked,
                    },
                )
            }
            A2uiCatalogKind::TextField { value, placeholder } => {
                let val_str = value
                    .as_ref()
                    .map(|v| v.resolve(&self.data_model))
                    .unwrap_or_default();
                let caret = val_str.len();
                tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Input {
                        value: val_str,
                        placeholder: placeholder.clone(),
                        caret,
                        focused: false,
                    },
                )
            }
            A2uiCatalogKind::Slider { label, value, value_path, min, max } => {
                let resolved_label = label.resolve(&self.data_model);
                let live_val = value_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_f64)
                    .unwrap_or(*value);
                tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Slider {
                        label: resolved_label,
                        value: live_val.clamp(*min, *max),
                        min: *min,
                        max: *max,
                    },
                )
            }
            A2uiCatalogKind::Progress { value, value_path, max } => {
                let live_val = value_path
                    .as_deref()
                    .and_then(|p| resolve_json_pointer(&self.data_model, p))
                    .and_then(Value::as_f64)
                    .unwrap_or(*value);
                tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Progress {
                        value: live_val.clamp(0.0, *max),
                        max: (*max).max(1e-6),
                    },
                )
            }
            A2uiCatalogKind::Divider => tree.add_node(parent, &comp.id, UiNodeKind::Divider),
            A2uiCatalogKind::Modal { title, open, children } => {
                child_ids = children;
                let resolved_title = title.resolve(&self.data_model);
                tree.add_node(
                    parent,
                    &comp.id,
                    UiNodeKind::Modal {
                        title: resolved_title,
                        open: *open,
                        scrim_color: [6, 10, 18, 210],
                    },
                )
            }
        };

        if let Some(n) = tree.get_mut(node_id) {
            n.visible = comp.visible;
            if let Some(ov) = &comp.layout {
                if let Some(w) = ov.width {
                    n.layout.width = SizeLength::Px(w);
                }
                if let Some(h) = ov.height {
                    n.layout.height = SizeLength::Px(h);
                }
                if let Some(mw) = ov.min_width {
                    n.layout.min_width = SizeLength::Px(mw);
                }
                if let Some(mh) = ov.min_height {
                    n.layout.min_height = SizeLength::Px(mh);
                }
                if let Some(m) = ov.margin {
                    n.layout.margin = m;
                }
                if let Some(bg) = ov.background {
                    n.paint.background = Some(bg);
                    n.paint.gradient = None;
                }
            }
        }

        for cid in child_ids {
            self.lower_component(cid, node_id, tree, visited)?;
        }
        visited.remove(comp_id);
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

    pub fn apply_json(&mut self, json_str: &str) -> Result<Vec<String>, A2uiError> {
        let env: A2uiEnvelope =
            serde_json::from_str(json_str).map_err(|e| A2uiError::JsonParseError(e.to_string()))?;
        let mut touched = Vec::new();
        for msg in env.messages {
            if let Some(sid) = self.apply_message(msg)?
                && !touched.contains(&sid)
            {
                touched.push(sid);
            }
        }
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
                        revision: 1,
                    },
                );
                Ok(Some(sid))
            }
            A2uiMessage::UpdateComponents { surface_id, components } => {
                let surf = self
                    .surfaces
                    .get_mut(&surface_id)
                    .ok_or_else(|| A2uiError::UnknownSurface(surface_id.clone()))?;
                for c in components {
                    surf.components.insert(c.id.clone(), c);
                }
                surf.revision += 1;
                Ok(Some(surface_id))
            }
            A2uiMessage::UpdateDataModel { surface_id, path, value } => {
                let surf = self
                    .surfaces
                    .get_mut(&surface_id)
                    .ok_or_else(|| A2uiError::UnknownSurface(surface_id.clone()))?;
                set_json_pointer(&mut surf.data_model, &path, value)?;
                surf.revision += 1;
                Ok(Some(surface_id))
            }
            A2uiMessage::DeleteSurface { surface_id } => {
                self.surfaces.remove(&surface_id);
                Ok(Some(surface_id))
            }
            A2uiMessage::CallRendererFunction {
                surface_id,
                call_id,
                function_name,
                args,
            } => {
                self.pending_renderer_calls
                    .push((surface_id.clone(), call_id, function_name, args));
                Ok(Some(surface_id))
            }
            A2uiMessage::CallAgentFunction {
                surface_id,
                action_name,
                context,
            } => {
                self.outbound_agent_actions
                    .push((surface_id.clone(), action_name, context));
                Ok(Some(surface_id))
            }
        }
    }

    pub fn surface(&self, surface_id: &str) -> Option<&A2uiSurface> {
        self.surfaces.get(surface_id)
    }

    /// Emits an A2UI v1.0 `callAgentFunction` message when the user interacts with a widget.
    pub fn emit_user_action(
        &mut self,
        surface_id: &str,
        action_name: impl Into<String>,
        context: Value,
    ) -> A2uiMessage {
        let action_name = action_name.into();
        self.outbound_agent_actions
            .push((surface_id.to_string(), action_name.clone(), context.clone()));
        A2uiMessage::CallAgentFunction {
            surface_id: surface_id.to_string(),
            action_name,
            context,
        }
    }
}

/// Resolves an RFC 6901 JSON Pointer (`"/metrics/cpu"`) against `root`.
pub fn resolve_json_pointer<'a>(root: &'a Value, pointer: &str) -> Option<&'a Value> {
    if pointer.is_empty() || pointer == "/" {
        return Some(root);
    }
    let trimmed = pointer.strip_prefix('/').unwrap_or(pointer);
    let mut cur = root;
    for raw_seg in trimmed.split('/') {
        let seg = unescape_pointer_segment(raw_seg);
        match cur {
            Value::Object(map) => {
                cur = map.get(&seg)?;
            }
            Value::Array(arr) => {
                let idx: usize = seg.parse().ok()?;
                cur = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(cur)
}

pub(crate) fn set_json_pointer(root: &mut Value, pointer: &str, val: Value) -> Result<(), A2uiError> {
    if pointer.is_empty() || pointer == "/" {
        *root = val;
        return Ok(());
    }
    if !pointer.starts_with('/') {
        return Err(A2uiError::InvalidJsonPointer(pointer.to_string()));
    }
    let segs: Vec<String> = pointer[1..]
        .split('/')
        .map(unescape_pointer_segment)
        .collect();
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
                    let i: usize = seg
                        .parse()
                        .map_err(|_| A2uiError::InvalidJsonPointer(pointer.to_string()))?;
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
                    let i: usize = seg
                        .parse()
                        .map_err(|_| A2uiError::InvalidJsonPointer(pointer.to_string()))?;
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

pub(crate) fn unescape_pointer_segment(s: &str) -> String {
    s.replace("~1", "/").replace("~0", "~")
}

fn json_value_to_display(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn interpolate_json_pointers(template: &str, data: &Value) -> String {
    if !template.contains("{/") {
        return template.to_string();
    }
    let mut out = String::with_capacity(template.len());
    let bytes = template.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 2 < bytes.len()
            && bytes[i] == b'{'
            && bytes[i + 1] == b'/'
            && let Some(rel_end) = template[i + 1..].find('}')
        {
            let ptr = &template[i + 1..i + 1 + rel_end];
            if let Some(val) = resolve_json_pointer(data, ptr) {
                out.push_str(&json_value_to_display(val));
            } else {
                out.push_str(&template[i..=i + 1 + rel_end]);
            }
            i += 1 + rel_end + 1;
            continue;
        }
        let ch = template[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}
