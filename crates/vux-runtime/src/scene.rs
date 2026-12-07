//! Retained UI Tree IR for `vux-runtime` (`VUX-SPEC-09` ADR-20).
//!
//! Bridges both native Rust builders, VUX-DSL compiled worlds (`from_dsl_world`), and
//! GenUI (A2UI v1.0 / AG-UI) component trees into a unified Flexbox/Grid + OKLCH + A11y IR.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use vux_math::{OklchColor, linear_srgb_to_srgb8, oklch_to_linear_srgb_clamped};

/// Unique node identifier within a [`UiTree`].
pub type UiNodeId = u64;

/// Converts an `OklchColor` deterministically into sRGB8 `[r, g, b, a]` via `vux-math`.
pub fn oklch_to_srgb_u8(c: OklchColor) -> [u8; 4] {
    match oklch_to_linear_srgb_clamped(c) {
        Ok(lin) => {
            let s = linear_srgb_to_srgb8(lin);
            [s.r, s.g, s.b, s.a]
        }
        Err(_) => [128, 128, 128, 255],
    }
}

/// Dimension unit supporting `auto`, exact pixels, and true containing-block percentages.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum SizeLength {
    #[default]
    Auto,
    Px(f32),
    Percent(f32),
}

/// Flexbox/Grid container direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Direction {
    #[default]
    Column,
    Row,
    Grid { columns: u16 },
}

/// Cross-axis alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AlignMode {
    #[default]
    Stretch,
    Start,
    Center,
    End,
}

/// Main-axis justification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum JustifyMode {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
    SpaceAround,
}

/// Text alignment inside a text run or button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextAlignMode {
    #[default]
    Start,
    Center,
    End,
}

/// Real CSS Flexbox & CSS Grid style properties lowered directly into `taffy::Style`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutStyle {
    pub direction: Direction,
    pub wrap: bool,
    pub width: SizeLength,
    pub height: SizeLength,
    pub min_width: SizeLength,
    pub min_height: SizeLength,
    pub max_width: SizeLength,
    pub max_height: SizeLength,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub gap: f32,
    pub padding: [f32; 4], // top, right, bottom, left
    pub margin: [f32; 4],  // top, right, bottom, left
    pub align_items: AlignMode,
    pub justify_content: JustifyMode,
    pub clip_overflow: bool,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            direction: Direction::Column,
            wrap: false,
            width: SizeLength::Auto,
            height: SizeLength::Auto,
            min_width: SizeLength::Auto,
            min_height: SizeLength::Auto,
            max_width: SizeLength::Auto,
            max_height: SizeLength::Auto,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            gap: 0.0,
            padding: [0.0; 4],
            margin: [0.0; 4],
            align_items: AlignMode::Stretch,
            justify_content: JustifyMode::Start,
            clip_overflow: false,
        }
    }
}

/// Two-stop linear gradient in sRGB8 (converted from OKLCH).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GradientPaint {
    pub start: [u8; 4],
    pub end: [u8; 4],
    pub angle_deg: f32,
}

/// Visual paint specification rendered by `vello_cpu` / GPU Vello.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaintSpec {
    pub background: Option<[u8; 4]>,
    pub gradient: Option<GradientPaint>,
    pub border_color: Option<[u8; 4]>,
    pub border_width: f32,
    pub corner_radius: f32,
    pub opacity: f32,
    pub shadow_blur: f32,
    pub shadow_offset_y: f32,
    pub shadow_color: Option<[u8; 4]>,
}

impl Default for PaintSpec {
    fn default() -> Self {
        Self {
            background: None,
            gradient: None,
            border_color: None,
            border_width: 0.0,
            corner_radius: 0.0,
            opacity: 1.0,
            shadow_blur: 0.0,
            shadow_offset_y: 0.0,
            shadow_color: None,
        }
    }
}

/// Typography style lowered directly into `parley` (`FontStack`, `FontWeight`, `FontSize`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub family: String,
    pub font_size: f32,
    pub weight: f32,
    pub color: [u8; 4],
    pub line_height: f32,
    pub align: TextAlignMode,
    pub wrap: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            family: String::from("sans-serif"),
            font_size: 15.0,
            weight: 400.0,
            color: [236, 240, 248, 255],
            line_height: 1.35,
            align: TextAlignMode::Start,
            wrap: true,
        }
    }
}

/// Semantic Accessibility properties compiled into `accesskit::Node`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct A11yProps {
    pub label: Option<String>,
    pub description: Option<String>,
    pub disabled: bool,
    pub focused: bool,
}

/// Widget semantics with real interactive state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UiNodeKind {
    Container,
    Card,
    Text {
        content: String,
    },
    Button {
        label: String,
        action_id: String,
    },
    Input {
        value: String,
        placeholder: String,
        caret: usize,
        focused: bool,
    },
    Checkbox {
        label: String,
        checked: bool,
    },
    Switch {
        label: String,
        checked: bool,
    },
    Slider {
        label: String,
        value: f64,
        min: f64,
        max: f64,
    },
    Progress {
        value: f64,
        max: f64,
    },
    Badge {
        label: String,
    },
    Divider,
    ScrollView {
        scroll_y: f32,
    },
    /// Top-layer modal overlay: ALWAYS rendered strictly AFTER normal layers with backdrop scrim,
    /// mathematically eliminating background text bleed-through.
    Modal {
        title: String,
        open: bool,
        scrim_color: [u8; 4],
    },
}

/// A retained UI node in [`UiTree`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiNode {
    pub id: UiNodeId,
    pub key: String,
    pub kind: UiNodeKind,
    pub visible: bool,
    pub z_index: i32,
    pub layout: LayoutStyle,
    pub paint: PaintSpec,
    pub text_style: TextStyle,
    pub a11y: A11yProps,
    pub children: Vec<UiNodeId>,
}

impl UiNode {
    pub fn new(id: UiNodeId, key: impl Into<String>, kind: UiNodeKind) -> Self {
        let mut layout = LayoutStyle::default();
        let mut paint = PaintSpec::default();
        let mut text_style = TextStyle::default();

        match &kind {
            UiNodeKind::Button { .. } => {
                // Enforce WCAG 2.2 AA >= 24x24px (default 36px touch-comfortable height)
                layout.min_height = SizeLength::Px(36.0);
                layout.min_width = SizeLength::Px(44.0);
                layout.padding = [8.0, 16.0, 8.0, 16.0];
                layout.align_items = AlignMode::Center;
                layout.justify_content = JustifyMode::Center;
                paint.background = Some([48, 110, 232, 255]);
                paint.corner_radius = 8.0;
                text_style.weight = 600.0;
                text_style.align = TextAlignMode::Center;
                text_style.color = [255, 255, 255, 255];
                text_style.wrap = false;
            }
            UiNodeKind::Input { .. } => {
                layout.min_height = SizeLength::Px(36.0);
                layout.min_width = SizeLength::Px(140.0);
                layout.padding = [8.0, 12.0, 8.0, 12.0];
                layout.clip_overflow = true;
                paint.background = Some([22, 27, 38, 255]);
                paint.border_color = Some([72, 86, 112, 255]);
                paint.border_width = 1.5;
                paint.corner_radius = 6.0;
                text_style.wrap = false;
            }
            UiNodeKind::Checkbox { .. } | UiNodeKind::Switch { .. } => {
                layout.min_height = SizeLength::Px(28.0);
                layout.min_width = SizeLength::Px(28.0);
                layout.padding = [4.0, 8.0, 4.0, 8.0];
            }
            UiNodeKind::Slider { .. } => {
                layout.min_height = SizeLength::Px(42.0);
                layout.min_width = SizeLength::Px(180.0);
                layout.padding = [4.0, 8.0, 6.0, 8.0];
            }
            UiNodeKind::Progress { .. } => {
                layout.height = SizeLength::Px(12.0);
                layout.min_width = SizeLength::Px(80.0);
                paint.background = Some([35, 42, 58, 255]);
                paint.corner_radius = 6.0;
            }
            UiNodeKind::Card => {
                layout.padding = [16.0, 16.0, 16.0, 16.0];
                layout.gap = 10.0;
                paint.background = Some([24, 30, 44, 255]);
                paint.border_color = Some([56, 68, 92, 255]);
                paint.border_width = 1.0;
                paint.corner_radius = 12.0;
                paint.shadow_blur = 10.0;
                paint.shadow_offset_y = 4.0;
                paint.shadow_color = Some([0, 0, 0, 110]);
            }
            UiNodeKind::Badge { .. } => {
                layout.padding = [4.0, 10.0, 4.0, 10.0];
                layout.min_height = SizeLength::Px(24.0);
                paint.background = Some([36, 84, 168, 255]);
                paint.corner_radius = 12.0;
                text_style.font_size = 12.0;
                text_style.weight = 600.0;
                text_style.wrap = false;
            }
            UiNodeKind::Divider => {
                layout.height = SizeLength::Px(1.0);
                layout.width = SizeLength::Percent(100.0);
                paint.background = Some([62, 74, 98, 255]);
            }
            UiNodeKind::ScrollView { .. } => {
                layout.clip_overflow = true;
                layout.gap = 8.0;
            }
            UiNodeKind::Modal { .. } => {
                layout.padding = [20.0, 24.0, 20.0, 24.0];
                layout.gap = 12.0;
                layout.min_width = SizeLength::Px(320.0);
                paint.background = Some([26, 33, 48, 255]);
                paint.border_color = Some([94, 134, 224, 255]);
                paint.border_width = 1.5;
                paint.corner_radius = 14.0;
                paint.shadow_blur = 20.0;
                paint.shadow_offset_y = 8.0;
                paint.shadow_color = Some([0, 0, 0, 180]);
            }
            UiNodeKind::Container | UiNodeKind::Text { .. } => {}
        }

        Self {
            id,
            key: key.into(),
            kind,
            visible: true,
            z_index: 0,
            layout,
            paint,
            text_style,
            a11y: A11yProps::default(),
            children: Vec::new(),
        }
    }

    pub fn is_interactive(&self) -> bool {
        matches!(
            self.kind,
            UiNodeKind::Button { .. }
                | UiNodeKind::Input { .. }
                | UiNodeKind::Checkbox { .. }
                | UiNodeKind::Switch { .. }
                | UiNodeKind::Slider { .. }
        )
    }

    pub fn display_text(&self) -> Option<&str> {
        match &self.kind {
            UiNodeKind::Text { content } => Some(content.as_str()),
            UiNodeKind::Button { label, .. }
            | UiNodeKind::Checkbox { label, .. }
            | UiNodeKind::Switch { label, .. }
            | UiNodeKind::Slider { label, .. }
            | UiNodeKind::Badge { label } => Some(label.as_str()),
            UiNodeKind::Input { value, placeholder, .. } => {
                if value.is_empty() {
                    Some(placeholder.as_str())
                } else {
                    Some(value.as_str())
                }
            }
            UiNodeKind::Modal { title, .. } => Some(title.as_str()),
            _ => None,
        }
    }
}

/// Interactive UI events dispatched by [`UiTree`] or native OS windows.
#[derive(Debug, Clone, PartialEq)]
pub enum UiEvent {
    Click { node_id: UiNodeId, action_id: String },
    Toggle { node_id: UiNodeId, checked: bool },
    SliderChanged { node_id: UiNodeId, value: f64 },
    TextChanged { node_id: UiNodeId, value: String },
    Scroll { node_id: UiNodeId, scroll_y: f32 },
    ModalClosed { node_id: UiNodeId },
}

/// Retained arena-backed UI tree with deterministic `BTreeMap` indexing and interactive mutations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiTree {
    pub root: UiNodeId,
    pub background: [u8; 4],
    pub focused_node: Option<UiNodeId>,
    pub nodes: BTreeMap<UiNodeId, UiNode>,
    next_id: UiNodeId,
}

impl UiTree {
    pub fn new(background: [u8; 4]) -> Self {
        let mut root_node = UiNode::new(1, "root", UiNodeKind::Container);
        root_node.layout.width = SizeLength::Percent(100.0);
        root_node.layout.height = SizeLength::Percent(100.0);
        root_node.layout.padding = [16.0, 16.0, 16.0, 16.0];
        root_node.layout.gap = 12.0;
        let mut nodes = BTreeMap::new();
        nodes.insert(1, root_node);
        Self {
            root: 1,
            background,
            focused_node: None,
            nodes,
            next_id: 2,
        }
    }

    pub fn add_node(&mut self, parent: UiNodeId, key: impl Into<String>, kind: UiNodeKind) -> UiNodeId {
        let id = self.next_id;
        self.next_id += 1;
        let node = UiNode::new(id, key, kind);
        self.nodes.insert(id, node);
        if let Some(p) = self.nodes.get_mut(&parent) {
            p.children.push(id);
        }
        id
    }

    pub fn get(&self, id: UiNodeId) -> Option<&UiNode> {
        self.nodes.get(&id)
    }

    pub fn get_mut(&mut self, id: UiNodeId) -> Option<&mut UiNode> {
        self.nodes.get_mut(&id)
    }

    pub fn find_by_key(&self, key: &str) -> Option<UiNodeId> {
        self.nodes
            .values()
            .find(|n| n.key == key)
            .map(|n| n.id)
    }

    /// Canonical ordered list of all reachable open visible top-layer modal roots.
    /// Uses layer-FIFO ordering matching `TaffyLayoutEngine` and halts strictly on any
    /// invisible node OR closed modal (`open == false`) so hidden/closed modals never leak.
    pub fn open_modal_roots(&self) -> Vec<UiNodeId> {
        let mut out = Vec::new();
        let mut processed = BTreeSet::new();
        let mut queue = std::collections::VecDeque::new();
        let mut visited_normal = BTreeSet::new();
        self.collect_direct_open_modals(self.root, true, &mut visited_normal, &mut queue);

        while let Some(mid) = queue.pop_front() {
            if !processed.insert(mid) {
                continue;
            }
            out.push(mid);
            let mut m_visited = BTreeSet::new();
            self.collect_direct_open_modals(mid, true, &mut m_visited, &mut queue);
        }
        out
    }

    fn collect_direct_open_modals(
        &self,
        nid: UiNodeId,
        is_scope_root: bool,
        visited: &mut BTreeSet<UiNodeId>,
        queue: &mut std::collections::VecDeque<UiNodeId>,
    ) {
        if !visited.insert(nid) {
            return;
        }
        let Some(node) = self.nodes.get(&nid) else {
            return;
        };
        if !node.visible {
            return;
        }
        if let UiNodeKind::Modal { open, .. } = node.kind {
            if !open {
                return;
            }
            if !is_scope_root {
                queue.push_back(nid);
                return;
            }
        }
        for &cid in &node.children {
            self.collect_direct_open_modals(cid, false, visited, queue);
        }
    }

    /// Returns the topmost open visible modal root (canonical across layout, input, and a11y).
    pub fn active_modal_root(&self) -> Option<UiNodeId> {
        self.open_modal_roots().last().copied()
    }

    /// Returns `true` iff `target` is reachable inside the active interaction scope (either the
    /// topmost open modal's subtree when a modal is open, or the visible root tree otherwise).
    pub fn is_in_active_scope(&self, target: UiNodeId) -> bool {
        let scope_root = self.active_modal_root().unwrap_or(self.root);
        let mut visited = BTreeSet::new();
        self.subtree_contains_visible(scope_root, target, scope_root, &mut visited)
    }

    fn subtree_contains_visible(
        &self,
        cur: UiNodeId,
        target: UiNodeId,
        scope_root: UiNodeId,
        visited: &mut BTreeSet<UiNodeId>,
    ) -> bool {
        if !visited.insert(cur) {
            return false;
        }
        let Some(node) = self.nodes.get(&cur) else {
            return false;
        };
        if !node.visible {
            return false;
        }
        if cur != scope_root && matches!(node.kind, UiNodeKind::Modal { .. }) {
            return false;
        }
        if cur == target {
            return true;
        }
        for &cid in &node.children {
            if self.subtree_contains_visible(cid, target, scope_root, visited) {
                return true;
            }
        }
        false
    }

    /// Collects all focusable interactive nodes inside the active scope in document order.
    pub fn focusable_nodes_in_active_scope(&self) -> Vec<UiNodeId> {
        let scope_root = self.active_modal_root().unwrap_or(self.root);
        let mut visited = BTreeSet::new();
        let mut out = Vec::new();
        self.collect_focusables(scope_root, scope_root, &mut visited, &mut out);
        out
    }

    fn collect_focusables(
        &self,
        cur: UiNodeId,
        scope_root: UiNodeId,
        visited: &mut BTreeSet<UiNodeId>,
        out: &mut Vec<UiNodeId>,
    ) {
        if !visited.insert(cur) {
            return;
        }
        let Some(node) = self.nodes.get(&cur) else {
            return;
        };
        if !node.visible {
            return;
        }
        if cur != scope_root && matches!(node.kind, UiNodeKind::Modal { .. }) {
            return;
        }
        if !node.a11y.disabled && node.is_interactive() {
            out.push(cur);
        }
        for &cid in &node.children {
            self.collect_focusables(cid, scope_root, visited, out);
        }
    }

    /// Sets focus cleanly on `node_id` (enforcing interactive, visibility, enabled, and modal isolation).
    pub fn set_focus(&mut self, node_id: UiNodeId) -> bool {
        if !self.is_in_active_scope(node_id) {
            return false;
        }
        let Some(target) = self.nodes.get(&node_id) else {
            return false;
        };
        if !target.visible || target.a11y.disabled || !target.is_interactive() {
            return false;
        }
        if let Some(prev) = self.focused_node
            && prev != node_id
            && let Some(prev_node) = self.nodes.get_mut(&prev)
        {
            prev_node.a11y.focused = false;
            if let UiNodeKind::Input { focused, .. } = &mut prev_node.kind {
                *focused = false;
            }
        }
        self.focused_node = Some(node_id);
        if let Some(node) = self.nodes.get_mut(&node_id) {
            node.a11y.focused = true;
            if let UiNodeKind::Input { value, caret, focused, .. } = &mut node.kind {
                *focused = true;
                *caret = (*caret).min(value.chars().count());
            }
        }
        true
    }

    /// Moves focus to the next (or previous if `reverse`) focusable control inside the active scope
    /// (`Tab` / `Shift+Tab`, strictly focus-trapped inside any open modal).
    pub fn focus_next(&mut self, reverse: bool) -> Option<UiNodeId> {
        let list = self.focusable_nodes_in_active_scope();
        if list.is_empty() {
            return None;
        }
        let next = match self.focused_node.and_then(|f| list.iter().position(|&id| id == f)) {
            Some(idx) => {
                if reverse {
                    list[(idx + list.len() - 1) % list.len()]
                } else {
                    list[(idx + 1) % list.len()]
                }
            }
            None => {
                if reverse {
                    *list.last().unwrap()
                } else {
                    list[0]
                }
            }
        };
        self.set_focus(next);
        Some(next)
    }

    /// Activates the currently focused interactive control via `Enter` / `Space`.
    pub fn activate_focused(&mut self) -> Option<UiEvent> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        match self.nodes.get(&fid).map(|n| &n.kind) {
            Some(UiNodeKind::Button { .. } | UiNodeKind::Checkbox { .. } | UiNodeKind::Switch { .. }) => {
                self.handle_click_on(fid, 0.5)
            }
            _ => None,
        }
    }

    /// Nudges a focused `Slider` by `step_fraction` (e.g. `+0.05` / `-0.05`) or moves an `Input` caret.
    pub fn nudge_focused(&mut self, dir: i32) -> Option<UiEvent> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        let node = self.nodes.get_mut(&fid)?;
        if node.a11y.disabled || !node.visible {
            return None;
        }
        match &mut node.kind {
            UiNodeKind::Slider { value, min, max, .. } => {
                if !min.is_finite() || !max.is_finite() || *max <= *min {
                    return None;
                }
                let step = (*max - *min) * 0.05 * (dir as f64);
                let cur = if value.is_finite() { *value } else { *min };
                *value = (cur + step).clamp(*min, *max);
                Some(UiEvent::SliderChanged {
                    node_id: fid,
                    value: *value,
                })
            }
            UiNodeKind::Input { value, caret, .. } => {
                let len = value.chars().count();
                let cur = (*caret).min(len);
                *caret = if dir < 0 {
                    cur.saturating_sub(1)
                } else {
                    (cur + 1).min(len)
                };
                None
            }
            _ => None,
        }
    }

    /// Closes ONLY the topmost open modal (if any), clears stale out-of-scope focus, and emits `UiEvent::ModalClosed`.
    pub fn close_topmost_modal(&mut self) -> Option<UiEvent> {
        let mid = self.active_modal_root()?;
        if let Some(m) = self.nodes.get_mut(&mid)
            && let UiNodeKind::Modal { open, .. } = &mut m.kind
        {
            *open = false;
            if let Some(fid) = self.focused_node
                && !self.is_in_active_scope(fid)
            {
                self.focused_node = None;
                if let Some(fnod) = self.nodes.get_mut(&fid) {
                    fnod.a11y.focused = false;
                    if let UiNodeKind::Input { focused, .. } = &mut fnod.kind {
                        *focused = false;
                    }
                }
            }
            return Some(UiEvent::ModalClosed { node_id: mid });
        }
        None
    }

    /// Handles a pointer click at `(x, y)` on a hit node, mutating interactive state (`Checkbox`,
    /// `Switch`, `Input` focus, `Slider` drag position) and returning any emitted [`UiEvent`].
    /// Strictly validates target interactivity, visibility, enabled state, and open modal scope BEFORE clearing prior focus!
    pub fn handle_click_on(&mut self, node_id: UiNodeId, rel_x_norm: f64) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        {
            let target = self.nodes.get(&node_id)?;
            if target.a11y.disabled || !target.visible || !target.is_interactive() {
                return None;
            }
        }
        // Clear previous focus cleanly now that target is validated
        if let Some(prev) = self.focused_node
            && prev != node_id
            && let Some(prev_node) = self.nodes.get_mut(&prev)
        {
            prev_node.a11y.focused = false;
            if let UiNodeKind::Input { focused, .. } = &mut prev_node.kind {
                *focused = false;
            }
        }
        let node = self.nodes.get_mut(&node_id)?;
        self.focused_node = Some(node_id);
        node.a11y.focused = true;

        match &mut node.kind {
            UiNodeKind::Button { action_id, .. } => Some(UiEvent::Click {
                node_id,
                action_id: action_id.clone(),
            }),
            UiNodeKind::Checkbox { checked, .. } | UiNodeKind::Switch { checked, .. } => {
                *checked = !*checked;
                Some(UiEvent::Toggle {
                    node_id,
                    checked: *checked,
                })
            }
            UiNodeKind::Slider { value, min, max, .. } => {
                if !rel_x_norm.is_finite() || !min.is_finite() || !max.is_finite() || *max <= *min {
                    return None;
                }
                let t = rel_x_norm.clamp(0.0, 1.0);
                *value = *min + (*max - *min) * t;
                Some(UiEvent::SliderChanged {
                    node_id,
                    value: *value,
                })
            }
            UiNodeKind::Input { value, caret, focused, .. } => {
                *focused = true;
                *caret = value.chars().count();
                None
            }
            _ => None,
        }
    }

    /// Sets numeric or text value directly (used by AccessKit `Action::SetValue` / assistive tech),
    /// strictly enforcing modal scope, visibility, and enabled invariants.
    pub fn set_text_value(&mut self, node_id: UiNodeId, new_val: &str) -> Option<UiEvent> {
        if !self.is_in_active_scope(node_id) {
            return None;
        }
        let node = self.nodes.get_mut(&node_id)?;
        if node.a11y.disabled || !node.visible {
            return None;
        }
        if let UiNodeKind::Input { value, caret, .. } = &mut node.kind {
            *value = new_val.chars().filter(|c| !c.is_control()).collect();
            *caret = value.chars().count();
            return Some(UiEvent::TextChanged {
                node_id,
                value: value.clone(),
            });
        }
        None
    }

    pub fn set_numeric_value(&mut self, node_id: UiNodeId, new_val: f64) -> Option<UiEvent> {
        if !new_val.is_finite() || !self.is_in_active_scope(node_id) {
            return None;
        }
        let node = self.nodes.get_mut(&node_id)?;
        if node.a11y.disabled || !node.visible {
            return None;
        }
        if let UiNodeKind::Slider { value, min, max, .. } = &mut node.kind {
            if !min.is_finite() || !max.is_finite() || *max <= *min {
                return None;
            }
            *value = new_val.clamp(*min, *max);
            return Some(UiEvent::SliderChanged {
                node_id,
                value: *value,
            });
        }
        None
    }

    /// Routes typed text into the currently focused `Input` node (respecting visibility, enabled & modal trap).
    pub fn handle_text_input(&mut self, text: &str) -> Option<UiEvent> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        let node = self.nodes.get_mut(&fid)?;
        if node.a11y.disabled || !node.visible {
            return None;
        }
        if let UiNodeKind::Input { value, caret, .. } = &mut node.kind {
            let filtered: String = text.chars().filter(|c| !c.is_control()).collect();
            if filtered.is_empty() {
                return None;
            }
            let char_len = value.chars().count();
            *caret = (*caret).min(char_len);
            let byte_idx = value
                .char_indices()
                .nth(*caret)
                .map(|(i, _)| i)
                .unwrap_or(value.len());
            value.insert_str(byte_idx, &filtered);
            *caret += filtered.chars().count();
            return Some(UiEvent::TextChanged {
                node_id: fid,
                value: value.clone(),
            });
        }
        None
    }

    /// Routes Backspace into the currently focused `Input` node (respecting visibility, enabled, modal trap & clamped caret).
    pub fn handle_backspace(&mut self) -> Option<UiEvent> {
        let fid = self.focused_node?;
        if !self.is_in_active_scope(fid) {
            return None;
        }
        let node = self.nodes.get_mut(&fid)?;
        if node.a11y.disabled || !node.visible {
            return None;
        }
        if let UiNodeKind::Input { value, caret, .. } = &mut node.kind {
            let char_len = value.chars().count();
            *caret = (*caret).min(char_len);
            if *caret > 0 {
                let target_char = *caret - 1;
                if let Some((byte_idx, ch)) = value.char_indices().nth(target_char) {
                    value.replace_range(byte_idx..byte_idx + ch.len_utf8(), "");
                    *caret -= 1;
                    return Some(UiEvent::TextChanged {
                        node_id: fid,
                        value: value.clone(),
                    });
                }
            }
        }
        None
    }

    /// Bridges a compiled `vux_dsl::RuntimeWorld` directly into a Taffy/Parley/Vello/AccessKit [`UiTree`].
    pub fn from_dsl_world(world: &vux_dsl::RuntimeWorld) -> Self {
        let bg_oklch = world
            .active_compiled_screen()
            .map(|s| s.graph.background)
            .unwrap_or(OklchColor::new(0.14, 0.02, 4.4, 1.0));
        let bg = oklch_to_srgb_u8(bg_oklch);
        let mut tree = Self::new(bg);
        let mut id_map: BTreeMap<u32, UiNodeId> = BTreeMap::new();
        let mut pending_focus: Option<UiNodeId> = None;

        for &eid in &world.entity_order {
            let Some(ent) = world.entities.get(&eid) else {
                continue;
            };
            let parent_id = ent
                .parent
                .and_then(|pid| id_map.get(&pid).copied())
                .unwrap_or(tree.root);
            let label = ent
                .node
                .text
                .as_ref()
                .map(|t| t.content.clone())
                .unwrap_or_default();
            let kind_lc = ent.kind.to_ascii_lowercase();
            let is_container_with_text =
                matches!(kind_lc.as_str(), "card" | "panel" | "rect" | "frame") && !label.is_empty();
            let kind = match kind_lc.as_str() {
                "button" => UiNodeKind::Button {
                    label: if label.is_empty() {
                        ent.dom_id.clone()
                    } else {
                        label.clone()
                    },
                    action_id: ent.dom_id.clone(),
                },
                "input" | "textarea" | "search" => {
                    let placeholder = ent
                        .attrs
                        .get("placeholder")
                        .and_then(vux_dsl::DslValue::as_str)
                        .map(String::from)
                        .unwrap_or_else(|| ent.dom_id.clone());
                    let value = ent
                        .attrs
                        .get("value")
                        .or_else(|| ent.attrs.get("text"))
                        .and_then(vux_dsl::DslValue::as_str)
                        .map(String::from)
                        .unwrap_or_else(|| {
                            if ent.attrs.contains_key("placeholder") && label == placeholder {
                                String::new()
                            } else {
                                label.clone()
                            }
                        });
                    let caret_pos = value.chars().count();
                    UiNodeKind::Input {
                        value,
                        placeholder,
                        caret: caret_pos,
                        focused: false,
                    }
                }
                "checkbox" => UiNodeKind::Checkbox {
                    label: label.clone(),
                    checked: ent
                        .attrs
                        .get("checked")
                        .is_some_and(vux_dsl::DslValue::as_bool),
                },
                "switch" => UiNodeKind::Switch {
                    label: label.clone(),
                    checked: ent
                        .attrs
                        .get("checked")
                        .is_some_and(vux_dsl::DslValue::as_bool),
                },
                "slider" => UiNodeKind::Slider {
                    label: label.clone(),
                    value: ent
                        .attrs
                        .get("value")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .unwrap_or(0.5),
                    min: ent
                        .attrs
                        .get("min")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .unwrap_or(0.0),
                    max: ent
                        .attrs
                        .get("max")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .unwrap_or(1.0),
                },
                "progress" | "meter" => UiNodeKind::Progress {
                    value: ent
                        .attrs
                        .get("value")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .unwrap_or(0.5),
                    max: ent
                        .attrs
                        .get("max")
                        .and_then(vux_dsl::DslValue::as_f64)
                        .unwrap_or(1.0),
                },
                "badge" => UiNodeKind::Badge { label: label.clone() },
                "text" | "heading" | "label" | "header" => UiNodeKind::Text {
                    content: label.clone(),
                },
                "divider" => UiNodeKind::Divider,
                "scroll" => UiNodeKind::ScrollView { scroll_y: 0.0 },
                "card" | "panel" => UiNodeKind::Card,
                "modal" | "dialog" => UiNodeKind::Modal {
                    title: label.clone(),
                    open: ent.visible,
                    scrim_color: [6, 10, 18, 185],
                },
                _ => UiNodeKind::Container,
            };

            let uid = tree.add_node(parent_id, ent.dom_id.clone(), kind);
            if ent.focused {
                pending_focus = Some(uid);
            }
            if let Some(n) = tree.get_mut(uid) {
                n.visible = ent.visible;
                n.a11y.disabled = !ent.enabled;
                n.a11y.focused = false;
                n.a11y.label = if matches!(n.kind, UiNodeKind::Input { .. }) {
                    ent.attrs
                        .get("aria_label")
                        .or_else(|| ent.attrs.get("label"))
                        .and_then(vux_dsl::DslValue::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(String::from)
                } else {
                    Some(if !label.is_empty() {
                        label.clone()
                    } else {
                        ent.dom_id.clone()
                    })
                };
                let explicit_gap = ent
                    .attrs
                    .get("gap")
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|g| g.is_finite() && *g >= 0.0)
                    .map(|g| g as f32);
                if matches!(kind_lc.as_str(), "row" | "hpanels" | "nav" | "tabs" | "breadcrumb") {
                    n.layout.direction = Direction::Row;
                    n.layout.gap = explicit_gap.unwrap_or(10.0);
                } else if kind_lc == "grid" {
                    let cols = ent
                        .attrs
                        .get("columns")
                        .or_else(|| ent.attrs.get("cols"))
                        .and_then(vux_dsl::DslValue::as_f64)
                        .map(|c| (c.round() as u16).clamp(1, 24))
                        .unwrap_or(2);
                    n.layout.direction = Direction::Grid { columns: cols };
                    n.layout.gap = explicit_gap.unwrap_or(12.0);
                } else if matches!(kind_lc.as_str(), "col" | "column" | "stack" | "panel" | "card" | "scroll") {
                    n.layout.direction = Direction::Column;
                    n.layout.gap = explicit_gap.unwrap_or(10.0);
                }
                if let Some(pad) = ent
                    .attrs
                    .get("pad")
                    .or_else(|| ent.attrs.get("padding"))
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v >= 0.0)
                {
                    n.layout.padding = [pad as f32; 4];
                }
                if let Some(r) = ent
                    .attrs
                    .get("radius")
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite() && *v >= 0.0)
                {
                    n.paint.corner_radius = r as f32;
                }
                if let vux_math::PaintStyle::Solid(stroke) = ent.node.material.stroke
                    && ent.node.material.stroke_width > 0.0
                    && !matches!(kind_lc.as_str(), "text" | "heading" | "label" | "header")
                {
                    n.paint.border_color = Some(oklch_to_srgb_u8(stroke));
                    n.paint.border_width = ent.node.material.stroke_width as f32;
                }
                // CRITICAL FIX: Never copy `fill.a` into `n.paint.opacity` (which hides transparent-bg
                // `text` nodes & fades `row`/`col` subtrees to 0.35^depth!). Encode fill alpha solely in
                // `paint.background` RGBA and preserve `paint.opacity = 1.0` unless explicitly overridden.
                if let vux_math::PaintStyle::Solid(fill) = ent.node.material.fill
                    && !matches!(
                        kind_lc.as_str(),
                        "text" | "heading" | "label" | "header" | "checkbox" | "switch"
                    )
                {
                    if fill.a > 0.01 {
                        n.paint.background = Some(oklch_to_srgb_u8(fill));
                    } else if matches!(kind_lc.as_str(), "card" | "panel") {
                        n.paint.background = None;
                        n.paint.shadow_blur = 0.0;
                        n.paint.shadow_color = None;
                    }
                }
                if let Some(op) = ent
                    .attrs
                    .get("opacity")
                    .and_then(vux_dsl::DslValue::as_f64)
                    .filter(|v| v.is_finite())
                {
                    n.paint.opacity = op.clamp(0.0, 1.0) as f32;
                } else {
                    n.paint.opacity = 1.0;
                }
                if let Some(ref txt) = ent.node.text {
                    n.text_style.color = oklch_to_srgb_u8(txt.color);
                    if txt.style.size_em > 0.0 {
                        n.text_style.font_size = (txt.style.size_em as f32).clamp(10.0, 72.0);
                    }
                    n.text_style.weight = if kind_lc == "header" {
                        700.0
                    } else {
                        txt.style.weight as f32
                    };
                }
            }
            if is_container_with_text {
                let txt_id = tree.add_node(
                    uid,
                    format!("{}_label", ent.dom_id),
                    UiNodeKind::Text { content: label },
                );
                if let (Some(tn), Some(txt)) = (tree.get_mut(txt_id), &ent.node.text) {
                    tn.text_style.color = oklch_to_srgb_u8(txt.color);
                    if txt.style.size_em > 0.0 {
                        tn.text_style.font_size = (txt.style.size_em as f32).clamp(10.0, 72.0);
                    }
                    tn.text_style.weight = txt.style.weight as f32;
                }
            }
            id_map.insert(ent.id, uid);
        }

        // Also surface any open navigation modals on top
        for modal_name in &world.nav.pointer.modal_stack {
            let mid = tree.add_node(
                tree.root,
                format!("modal_{modal_name}"),
                UiNodeKind::Modal {
                    title: modal_name.clone(),
                    open: true,
                    scrim_color: [6, 10, 18, 185],
                },
            );
            if let Some(m) = tree.get_mut(mid) {
                m.z_index = 1000;
            }
        }

        if let Some(fid) = pending_focus {
            let _ = tree.set_focus(fid);
        }

        tree
    }
}
