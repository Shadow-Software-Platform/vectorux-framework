//! Browser Web Accessibility v2 Incremental `TreeDelta` Engine (`VUX-SPEC-14` §4.1.2).
//!
//! Powered by real `accesskit_consumer 0.39.3` (`accesskit_consumer::Tree` + `ChangeHandler`,
//! `#![forbid(unsafe_code)]`):
//! - Consumes `accesskit::TreeUpdate` streams and emits deterministic compact [`A11yTreeDelta`]
//!   packets (`added`, `updated`, `removed`, `focus_id`, `live_announcement`) capped to
//!   `<= MAX_WEB_A11Y_NODES` (`256`) active browser nodes.
//! - Projects virtualized [`UiNodeKind::Table`] ARIA grid metadata (`row_count`, `col_count`,
//!   `row_index`, `pos_in_set`, `set_size`) so `10,000`-row tables expose `aria-rowcount="10000"`
//!   while staying strictly within `<= 256` mounted DOM nodes!
//! - Maps [`AutocompleteHint`] (`email`, `username`, `current-password`, `new-password`, `name`,
//!   `organization`, `search`, `off`) onto browser `<input autocomplete="...">` attributes.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use accesskit::{Live, Role, Toggled, TreeUpdate};
use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler};
use serde::{Deserialize, Serialize};

use crate::a11y::build_accesskit_tree_update_scaled;
use crate::layout::ComputedLayout;
use crate::scene::{UiNode, UiNodeId, UiNodeKind, UiTree, table_visible_row_indices};

/// Hard cap on simultaneously projected browser ARIA nodes (`DIR-07` CompatMode budget).
pub const MAX_WEB_A11Y_NODES: usize = 256;

/// Canonical HTML `<input autocomplete="...">` tokens for password manager & browser autofill interop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AutocompleteHint {
    #[default]
    Off,
    Email,
    Username,
    CurrentPassword,
    NewPassword,
    Name,
    Organization,
    Search,
}

impl AutocompleteHint {
    pub const fn as_html_attr(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Email => "email",
            Self::Username => "username",
            Self::CurrentPassword => "current-password",
            Self::NewPassword => "new-password",
            Self::Name => "name",
            Self::Organization => "organization",
            Self::Search => "search",
        }
    }

    /// Deterministically infers an appropriate [`AutocompleteHint`] from an input's key,
    /// placeholder, A11y label, and password-masking state.
    pub fn infer_for_node(tree: &UiTree, node: &UiNode) -> Option<Self> {
        let masked = tree.text_buffer(node.id).is_some_and(|b| b.masked);
        let (is_text_input, placeholder) = match &node.kind {
            UiNodeKind::Input { placeholder, .. } => (true, placeholder.as_str()),
            UiNodeKind::Combobox { placeholder, .. } => (true, placeholder.as_str()),
            _ => (false, ""),
        };
        if !is_text_input {
            return None;
        }
        let hay = format!(
            "{} {} {}",
            node.key,
            placeholder,
            node.a11y.label.as_deref().unwrap_or("")
        )
        .to_ascii_lowercase();
        if masked || hay.contains("password") || hay.contains("passcode") {
            if hay.contains("new") || hay.contains("confirm") {
                return Some(Self::NewPassword);
            }
            return Some(Self::CurrentPassword);
        }
        if hay.contains("email") || hay.contains("e-mail") {
            return Some(Self::Email);
        }
        if hay.contains("username") || hay.contains("user_name") || hay.contains("login") {
            return Some(Self::Username);
        }
        if hay.contains("org") || hay.contains("company") || hay.contains("tenant") {
            return Some(Self::Organization);
        }
        if hay.contains("search") || hay.contains("filter") || hay.contains("query") {
            return Some(Self::Search);
        }
        if hay.contains("full_name") || hay.contains("fullname") || hay.contains("name") {
            return Some(Self::Name);
        }
        Some(Self::Off)
    }
}

/// Compact serialized browser accessibility node emitted inside [`A11yTreeDelta`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WebA11yNode {
    pub id: u64,
    pub role: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<[f64; 4]>,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_now: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub col_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos_in_set: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_size: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autocomplete: Option<AutocompleteHint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live: Option<String>,
}

/// Incremental accessibility delta emitted by [`A11yWebConsumer`] (`accesskit_consumer 0.39.3`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct A11yTreeDelta {
    pub revision: u64,
    pub added: Vec<WebA11yNode>,
    pub updated: Vec<WebA11yNode>,
    pub removed: Vec<u64>,
    pub focus_id: Option<u64>,
    pub live_announcement: Option<String>,
    pub active_node_count: usize,
}

impl A11yTreeDelta {
    /// Returns `true` if no nodes were added/updated/removed and neither focus nor live region changed.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.updated.is_empty()
            && self.removed.is_empty()
            && self.live_announcement.is_none()
    }

    /// Serializes this delta to compact UTF-8 JSON suitable for `TLV_OUT_A11Y_DELTA_JSON (0x8006)`.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|e| format!("serialize A11yTreeDelta: {e}"))
    }
}

/// Stateful `accesskit_consumer 0.39.3` tree differ producing strictly bounded (`<= 256` node)
/// incremental [`A11yTreeDelta`] streams for browser screen readers & virtualized tables.
#[derive(Debug)]
pub struct A11yWebConsumer {
    tree: Option<Tree>,
    revision: u64,
    projected_nodes: BTreeMap<u64, WebA11yNode>,
    last_focus_id: Option<u64>,
    max_nodes: usize,
}

impl Default for A11yWebConsumer {
    fn default() -> Self {
        Self::new(MAX_WEB_A11Y_NODES)
    }
}

impl A11yWebConsumer {
    pub fn new(max_nodes: usize) -> Self {
        Self {
            tree: None,
            revision: 0,
            projected_nodes: BTreeMap::new(),
            last_focus_id: None,
            max_nodes: max_nodes.clamp(1, MAX_WEB_A11Y_NODES),
        }
    }

    /// Number of currently projected active browser ARIA nodes (`<= 256`).
    #[inline]
    pub fn active_node_count(&self) -> usize {
        self.projected_nodes.len()
    }

    /// Returns a snapshot of a projected node by ID.
    #[inline]
    pub fn projected_node(&self, id: u64) -> Option<&WebA11yNode> {
        self.projected_nodes.get(&id)
    }

    /// Consumes a raw `accesskit::TreeUpdate` through `accesskit_consumer::Tree` and returns the
    /// exact incremental [`A11yTreeDelta`].
    pub fn consume_tree_update(&mut self, update: TreeUpdate) -> A11yTreeDelta {
        self.consume_tree_update_enriched(update, None)
    }

    /// Builds an `accesskit::TreeUpdate` from `ui_tree` + `layout`, consumes it via
    /// `accesskit_consumer::Tree`, enriches virtualized `Table` rows (`aria-rowcount` /
    /// `aria-posinset` / `aria-setsize`) and `<input autocomplete="...">` hints, and emits the
    /// incremental [`A11yTreeDelta`].
    pub fn consume_ui_tree(
        &mut self,
        ui_tree: &UiTree,
        layout: &ComputedLayout,
        scale_factor: f64,
    ) -> A11yTreeDelta {
        let update = build_accesskit_tree_update_scaled(ui_tree, layout, scale_factor);
        self.consume_tree_update_enriched(update, Some((ui_tree, layout)))
    }

    fn consume_tree_update_enriched(
        &mut self,
        update: TreeUpdate,
        enrichment: Option<(&UiTree, &ComputedLayout)>,
    ) -> A11yTreeDelta {
        self.revision = self.revision.saturating_add(1);

        let mut raw_added: BTreeMap<u64, WebA11yNode> = BTreeMap::new();
        let mut raw_updated: BTreeMap<u64, WebA11yNode> = BTreeMap::new();
        let mut raw_removed: BTreeSet<u64> = BTreeSet::new();
        let mut live_announcement: Option<String> = None;

        if let Some(tree) = self.tree.as_mut() {
            let mut collector = DeltaCollector {
                added: &mut raw_added,
                updated: &mut raw_updated,
                removed: &mut raw_removed,
                live_announcement: &mut live_announcement,
            };
            tree.update_and_process_changes(update, &mut collector);
        } else {
            let tree = Tree::new(update, true);
            let state = tree.state();
            // Deterministic DFS from root to populate initial snapshot
            let mut stack = vec![state.root()];
            let mut visited = BTreeSet::new();
            while let Some(node) = stack.pop() {
                let id = local_node_id(&node);
                if !visited.insert(id) {
                    continue;
                }
                if let Some(wn) = node_ref_to_web_node(&node) {
                    if wn.live.is_some() && !wn.name.is_empty() && live_announcement.is_none() {
                        live_announcement = Some(wn.name.clone());
                    }
                    raw_added.insert(id, wn);
                }
                let children: Vec<_> = node.children().collect();
                for ch in children.into_iter().rev() {
                    stack.push(ch);
                }
            }
            self.tree = Some(tree);
        }

        let focus_id = self
            .tree
            .as_ref()
            .and_then(|t| t.state().focus().map(|n| local_node_id(&n)));

        // Enrich with AutocompleteHint & virtualized Table rows (staying strictly <= max_nodes!)
        let mut virtual_row_nodes: BTreeMap<u64, WebA11yNode> = BTreeMap::new();
        if let Some((ui_tree, layout)) = enrichment {
            for (id, wn) in raw_added.iter_mut().chain(raw_updated.iter_mut()) {
                if let Some(ui_node) = ui_tree.get(*id) {
                    enrich_node_from_ui(ui_tree, ui_node, wn);
                }
            }
            // Synthesize virtualized Table row descriptors for visible viewport window ONLY,
            // guaranteeing total active nodes remain strictly <= max_nodes (256) even for 10k rows!
            let max_virtual_rows_budget = 16usize;
            for (&nid, ui_node) in &ui_tree.nodes {
                if !ui_node.visible {
                    continue;
                }
                if let UiNodeKind::Table {
                    columns,
                    rows,
                    selected_row,
                    row_height,
                    scroll_y,
                    filter_query,
                    ..
                } = &ui_node.kind
                {
                    let filtered_indices = table_visible_row_indices(rows, filter_query);
                    let total_rows = filtered_indices.len();
                    if total_rows == 0 {
                        continue;
                    }
                    let table_rect = layout.rects.get(&nid).copied();
                    let rh = row_height.max(20.0) as f64;
                    let start_slot =
                        ((*scroll_y).max(0.0) as f64 / rh).floor() as usize;
                    let base_x = table_rect.map_or(0.0, |r| r.x as f64);
                    let base_y = table_rect.map_or(0.0, |r| (r.y + 32.0) as f64);
                    let base_w = table_rect.map_or(640.0, |r| r.w as f64);

                    for (vis_slot, &row_idx) in filtered_indices
                        .iter()
                        .skip(start_slot.min(total_rows))
                        .take(max_virtual_rows_budget)
                        .enumerate()
                    {
                        let synth_id = virtual_table_row_node_id(nid, row_idx);
                        let row_text = rows
                            .get(row_idx)
                            .map(|cells| cells.join(" | "))
                            .unwrap_or_default();
                        virtual_row_nodes.insert(
                            synth_id,
                            WebA11yNode {
                                id: synth_id,
                                role: String::from("row"),
                                name: row_text,
                                description: None,
                                value: None,
                                bounds: Some([
                                    base_x,
                                    base_y + (vis_slot as f64) * rh,
                                    base_w,
                                    rh,
                                ]),
                                disabled: false,
                                read_only: true,
                                pressed: None,
                                selected: Some(*selected_row == Some(row_idx)),
                                expanded: None,
                                value_now: None,
                                value_min: None,
                                value_max: None,
                                row_count: Some(total_rows),
                                col_count: Some(columns.len()),
                                row_index: Some(row_idx + 1),
                                pos_in_set: Some(row_idx + 1),
                                set_size: Some(total_rows),
                                autocomplete: None,
                                live: None,
                            },
                        );
                    }
                }
            }
        }

        // Compute desired bounded projection map (<= self.max_nodes, prioritizing focus + real nodes + virtual rows)
        let mut desired = self.projected_nodes.clone();
        for rid in &raw_removed {
            desired.remove(rid);
        }
        // Remove stale virtual row IDs not in current visible window
        let stale_virtuals: Vec<u64> = desired
            .keys()
            .copied()
            .filter(|&id| is_virtual_table_row_id(id) && !virtual_row_nodes.contains_key(&id))
            .collect();
        for vid in stale_virtuals {
            desired.remove(&vid);
        }
        for (id, wn) in raw_added {
            desired.insert(id, wn);
        }
        for (id, wn) in raw_updated {
            desired.insert(id, wn);
        }
        for (id, wn) in virtual_row_nodes {
            desired.insert(id, wn);
        }

        // Enforce strict <= self.max_nodes cap while preserving focus_id
        if desired.len() > self.max_nodes {
            let mut capped = BTreeMap::new();
            if let Some(fid) = focus_id
                && let Some(fn_node) = desired.get(&fid)
            {
                capped.insert(fid, fn_node.clone());
            }
            // Keep non-virtual nodes before virtual rows so interactive landmarks never starve
            for (&id, node) in &desired {
                if capped.len() >= self.max_nodes {
                    break;
                }
                if !is_virtual_table_row_id(id) {
                    capped.entry(id).or_insert_with(|| node.clone());
                }
            }
            for (&id, node) in &desired {
                if capped.len() >= self.max_nodes {
                    break;
                }
                capped.entry(id).or_insert_with(|| node.clone());
            }
            desired = capped;
        }

        // Diff `self.projected_nodes` -> `desired` deterministically
        let mut added = Vec::new();
        let mut updated = Vec::new();
        let mut removed = Vec::new();

        for (&id, new_node) in &desired {
            match self.projected_nodes.get(&id) {
                None => added.push(new_node.clone()),
                Some(old_node) if old_node != new_node => updated.push(new_node.clone()),
                Some(_) => {}
            }
        }
        for &old_id in self.projected_nodes.keys() {
            if !desired.contains_key(&old_id) {
                removed.push(old_id);
            }
        }

        self.projected_nodes = desired;
        self.last_focus_id = focus_id;

        A11yTreeDelta {
            revision: self.revision,
            added,
            updated,
            removed,
            focus_id,
            live_announcement,
            active_node_count: self.projected_nodes.len(),
        }
    }
}

/// Deterministic synthetic ID for a virtualized visible table row (`bit 62` namespace).
#[inline]
pub const fn virtual_table_row_node_id(table_id: UiNodeId, row_idx: usize) -> u64 {
    0x4000_0000_0000_0000u64 | ((table_id & 0xFFFF_FFFF) << 24) | ((row_idx as u64) & 0x00FF_FFFF)
}

#[inline]
const fn is_virtual_table_row_id(id: u64) -> bool {
    (id & 0x4000_0000_0000_0000u64) != 0
}

fn enrich_node_from_ui(ui_tree: &UiTree, ui_node: &UiNode, wn: &mut WebA11yNode) {
    if let Some(ac) = AutocompleteHint::infer_for_node(ui_tree, ui_node) {
        wn.autocomplete = Some(ac);
    }
    if let UiNodeKind::Table { columns, rows, .. } = &ui_node.kind {
        wn.role = String::from("grid");
        wn.row_count = Some(rows.len());
        wn.col_count = Some(columns.len());
        wn.set_size = Some(rows.len());
    }
}

struct DeltaCollector<'a> {
    added: &'a mut BTreeMap<u64, WebA11yNode>,
    updated: &'a mut BTreeMap<u64, WebA11yNode>,
    removed: &'a mut BTreeSet<u64>,
    live_announcement: &'a mut Option<String>,
}

impl TreeChangeHandler for DeltaCollector<'_> {
    fn node_added(&mut self, node: &NodeRef) {
        let id = local_node_id(node);
        if let Some(wn) = node_ref_to_web_node(node) {
            if wn.live.is_some() && !wn.name.is_empty() {
                *self.live_announcement = Some(wn.name.clone());
            }
            self.removed.remove(&id);
            self.added.insert(id, wn);
        }
    }

    fn node_updated(&mut self, old_node: &NodeRef, new_node: &NodeRef) {
        let id = local_node_id(new_node);
        if let Some(wn) = node_ref_to_web_node(new_node) {
            let old_name = old_node.data().label().unwrap_or("");
            if wn.live.is_some() && !wn.name.is_empty() && wn.name != old_name {
                *self.live_announcement = Some(wn.name.clone());
            }
            self.updated.insert(id, wn);
        }
    }

    fn focus_moved(&mut self, _old_node: Option<&NodeRef>, new_node: Option<&NodeRef>) {
        if let Some(n) = new_node {
            let id = local_node_id(n);
            if let Some(wn) = node_ref_to_web_node(n) {
                self.updated.entry(id).or_insert(wn);
            }
        }
    }

    fn node_removed(&mut self, node: &NodeRef) {
        let id = local_node_id(node);
        self.added.remove(&id);
        self.updated.remove(&id);
        self.removed.insert(id);
    }
}

#[inline]
fn local_node_id(node: &NodeRef) -> u64 {
    node.tree_state
        .locate_node(node.id())
        .map(|(lid, _)| lid.0)
        .unwrap_or_else(|| (u128::from(node.id()) >> 64) as u64)
}

fn accesskit_role_to_aria(role: Role) -> Option<&'static str> {
    match role {
        Role::Button => Some("button"),
        Role::TextInput | Role::MultilineTextInput => Some("textbox"),
        Role::SpinButton => Some("spinbutton"),
        Role::CheckBox => Some("checkbox"),
        Role::Switch => Some("switch"),
        Role::RadioGroup => Some("radiogroup"),
        Role::Slider => Some("slider"),
        Role::ComboBox => Some("combobox"),
        Role::TabList => Some("tablist"),
        Role::Tab => Some("tab"),
        Role::Table => Some("grid"),
        Role::Tree => Some("tree"),
        Role::Dialog => Some("dialog"),
        Role::Alert => Some("alert"),
        Role::ProgressIndicator => Some("progressbar"),
        Role::GraphicsDocument => Some("img"),
        Role::GraphicsObject => Some("graphics-object"),
        Role::Canvas => Some("img"),
        Role::Label => Some("note"),
        Role::ScrollView | Role::Group => Some("region"),
        Role::Window => Some("application"),
        Role::MenuBar => Some("menubar"),
        Role::Menu => Some("menu"),
        Role::Tooltip => Some("tooltip"),
        Role::Splitter => Some("separator"),
        Role::ColorWell => Some("button"),
        Role::Image => Some("img"),
        _ => None,
    }
}

fn node_ref_to_web_node(node: &NodeRef) -> Option<WebA11yNode> {
    let data = node.data();
    let aria_role = accesskit_role_to_aria(data.role())?;
    let id = local_node_id(node);
    let name = data
        .label()
        .or_else(|| data.placeholder())
        .or_else(|| data.value())
        .unwrap_or("")
        .to_string();
    // Skip unnamed structural generic containers so node budget stays lean for semantic controls
    if matches!(data.role(), Role::Group | Role::ScrollView | Role::Label)
        && name.is_empty()
        && data.live().is_none()
    {
        return None;
    }

    let bounds = node.bounding_box().map(|r| {
        [
            (r.x0 * 10.0).round() / 10.0,
            (r.y0 * 10.0).round() / 10.0,
            ((r.x1 - r.x0).max(0.0) * 10.0).round() / 10.0,
            ((r.y1 - r.y0).max(0.0) * 10.0).round() / 10.0,
        ]
    });
    let pressed = data.toggled().map(|t| t == Toggled::True);
    let live = data.live().and_then(|l| match l {
        Live::Polite => Some(String::from("polite")),
        Live::Assertive => Some(String::from("assertive")),
        Live::Off => None,
    });

    Some(WebA11yNode {
        id,
        role: aria_role.to_string(),
        name,
        description: data.description().map(str::to_string),
        value: data.value().map(str::to_string),
        bounds,
        disabled: data.is_disabled(),
        read_only: data.is_read_only(),
        pressed,
        selected: data.is_selected(),
        expanded: data.is_expanded(),
        value_now: data.numeric_value(),
        value_min: data.min_numeric_value(),
        value_max: data.max_numeric_value(),
        row_count: data.row_count(),
        col_count: data.column_count(),
        row_index: data.row_index(),
        pos_in_set: data.position_in_set(),
        set_size: data.size_of_set(),
        autocomplete: None,
        live,
    })
}
