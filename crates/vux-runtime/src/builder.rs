//! Fluent Declarative Pure-Vector UI Builder (`VUX-SPEC-10`, `ADR-23`).
//!
//! Cuts native VectorUX application boilerplate by `> 70%` while remaining 100% pure analytical
//! vectors, OKLCH-themed, WCAG 2.1 AA compliant, and state-preserving via [`crate::reconcile`].

use std::collections::{BTreeMap, BTreeSet};

use vux_math::OklchColor;

use crate::enterprise::PermissionPolicy;
use crate::icons::{IconAnimation, VectorIconName};
use crate::keymap::CursorHint;
use crate::scene::{
    A11yProps, AlignMode, Direction, FileBrowserEntry, JustifyMode, LayoutStyle, MenuItemSpec,
    MenuSpec, PaintSpec, SizeLength, SplatAccessibilitySummary, SplatCamera, SplatSourceRef,
    TableColumn, TextAlignMode, TextStyle, ToastItem, TreeItem, UiNodeId, UiNodeKind, UiTree,
    VectorChartKind, VectorDrawCmd, oklch_to_srgb_u8,
};
use crate::text_edit::TextBuffer;
use crate::theme::Theme;

/// Visual emphasis variant for [`button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    #[default]
    Primary,
    Secondary,
    Ghost,
    Danger,
    Success,
}

/// Declarative composable UI element tree compiled cleanly into a retained [`UiTree`].
#[derive(Debug, Clone)]
pub struct Element {
    pub key: Option<String>,
    pub kind: UiNodeKind,
    pub visible: bool,
    pub z_index: i32,
    pub layout: LayoutStyle,
    pub paint: PaintSpec,
    pub text_style: TextStyle,
    pub a11y: A11yProps,
    pub permission: PermissionPolicy,
    pub action_contexts: Vec<String>,
    pub children: Vec<Element>,
    pub masked_input: bool,
    pub indeterminate: bool,
    pub tooltip: Option<String>,
    pub cursor: Option<CursorHint>,
    pub button_variant: Option<ButtonVariant>,
    pub use_theme_surface: bool,
    pub use_theme_muted_text: bool,
    pub use_theme_heading: bool,
    pub use_mono_font: bool,
}

impl Element {
    pub fn new(kind: UiNodeKind) -> Self {
        // Seed sensible layout/paint defaults from UiNode::new without allocating an id
        let tmp = crate::scene::UiNode::new(0, "", kind.clone());
        Self {
            key: None,
            kind,
            visible: true,
            z_index: 0,
            layout: tmp.layout,
            paint: tmp.paint,
            text_style: tmp.text_style,
            a11y: tmp.a11y,
            permission: PermissionPolicy::Allowed,
            action_contexts: Vec::new(),
            children: Vec::new(),
            masked_input: false,
            indeterminate: false,
            tooltip: None,
            cursor: None,
            button_variant: None,
            use_theme_surface: false,
            use_theme_muted_text: false,
            use_theme_heading: false,
            use_mono_font: false,
        }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn z_index(mut self, z: i32) -> Self {
        self.z_index = z;
        self
    }

    pub fn direction(mut self, dir: Direction) -> Self {
        self.layout.direction = dir;
        self
    }

    pub fn wrap(mut self, wrap: bool) -> Self {
        self.layout.wrap = wrap;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.layout.gap = gap;
        self
    }

    pub fn col_span(mut self, span: u16) -> Self {
        self.layout.grid_col_span = Some(span.clamp(1, 64));
        self
    }

    pub fn col_start(mut self, start: u16) -> Self {
        self.layout.grid_col_start = Some(start.clamp(1, 64));
        self
    }

    pub fn gaps(mut self, col_gap: f32, row_gap: f32) -> Self {
        self.layout.column_gap = Some(col_gap);
        self.layout.row_gap = Some(row_gap);
        self
    }

    pub fn pad(mut self, all: f32) -> Self {
        self.layout.padding = [all, all, all, all];
        self
    }

    pub fn pad_xy(mut self, x: f32, y: f32) -> Self {
        self.layout.padding = [y, x, y, x];
        self
    }

    pub fn padding(mut self, top: f32, right: f32, bottom: f32, left: f32) -> Self {
        self.layout.padding = [top, right, bottom, left];
        self
    }

    pub fn margin(mut self, top: f32, right: f32, bottom: f32, left: f32) -> Self {
        self.layout.margin = [top, right, bottom, left];
        self
    }

    pub fn width(mut self, w: SizeLength) -> Self {
        self.layout.width = w;
        self
    }

    pub fn width_px(mut self, px: f32) -> Self {
        self.layout.width = SizeLength::Px(px);
        self
    }

    pub fn width_pct(mut self, pct: f32) -> Self {
        self.layout.width = SizeLength::Percent(pct);
        self
    }

    pub fn height(mut self, h: SizeLength) -> Self {
        self.layout.height = h;
        self
    }

    pub fn height_px(mut self, px: f32) -> Self {
        self.layout.height = SizeLength::Px(px);
        self
    }

    pub fn height_pct(mut self, pct: f32) -> Self {
        self.layout.height = SizeLength::Percent(pct);
        self
    }

    pub fn min_size(mut self, w: f32, h: f32) -> Self {
        self.layout.min_width = SizeLength::Px(w);
        self.layout.min_height = SizeLength::Px(h);
        self
    }

    pub fn grow(mut self, flex_grow: f32) -> Self {
        self.layout.flex_grow = flex_grow;
        self
    }

    pub fn align(mut self, align: AlignMode) -> Self {
        self.layout.align_items = align;
        self
    }

    pub fn justify(mut self, justify: JustifyMode) -> Self {
        self.layout.justify_content = justify;
        self
    }

    pub fn clip(mut self, clip: bool) -> Self {
        self.layout.clip_overflow = clip;
        self
    }

    pub fn bg(mut self, rgba: [u8; 4]) -> Self {
        self.paint.background = Some(rgba);
        self.paint.gradient = None;
        self
    }

    pub fn bg_oklch(mut self, l: f64, c: f64, h_deg: f64, a: f64) -> Self {
        self.paint.background = Some(oklch_to_srgb_u8(OklchColor::new(
            l,
            c,
            h_deg.to_radians(),
            a,
        )));
        self.paint.gradient = None;
        self
    }

    pub fn border(mut self, width: f32, color: [u8; 4]) -> Self {
        self.paint.border_width = width;
        self.paint.border_color = Some(color);
        self
    }

    pub fn radius(mut self, r: f32) -> Self {
        self.paint.corner_radius = r;
        self
    }

    pub fn opacity(mut self, op: f32) -> Self {
        self.paint.opacity = op;
        self
    }

    pub fn font_size(mut self, px: f32) -> Self {
        self.text_style.font_size = px;
        self
    }

    pub fn font_weight(mut self, w: f32) -> Self {
        self.text_style.weight = w;
        self
    }

    pub fn mono(mut self) -> Self {
        self.use_mono_font = true;
        self
    }

    pub fn text_color(mut self, rgba: [u8; 4]) -> Self {
        self.text_style.color = rgba;
        self
    }

    pub fn text_align(mut self, align: TextAlignMode) -> Self {
        self.text_style.align = align;
        self
    }

    pub fn muted(mut self) -> Self {
        self.use_theme_muted_text = true;
        self
    }

    pub fn nowrap(mut self) -> Self {
        self.text_style.wrap = false;
        self
    }

    pub fn variant(mut self, v: ButtonVariant) -> Self {
        self.button_variant = Some(v);
        self
    }

    pub fn masked(mut self, enabled: bool) -> Self {
        self.masked_input = enabled;
        self
    }

    pub fn indeterminate(mut self, enabled: bool) -> Self {
        self.indeterminate = enabled;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.a11y.disabled = disabled;
        self
    }

    /// Attaches an RBAC [`PermissionPolicy`] enforcing `0.0 px` layout invariance (`VUX-SPEC-13` §4.2.3).
    pub fn permission(mut self, policy: PermissionPolicy) -> Self {
        self.permission = policy;
        self
    }

    /// Convenience RBAC helper: `Allowed` when `allowed == true`, otherwise `ReadOnly { reason }`.
    pub fn permission_aware(mut self, allowed: bool, reason: impl Into<String>) -> Self {
        self.permission = if allowed {
            PermissionPolicy::Allowed
        } else {
            PermissionPolicy::ReadOnly {
                reason: reason.into(),
            }
        };
        self
    }

    pub fn aria_label(mut self, label: impl Into<String>) -> Self {
        self.a11y.label = Some(label.into());
        self
    }

    pub fn aria_description(mut self, desc: impl Into<String>) -> Self {
        self.a11y.description = Some(desc.into());
        self
    }

    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn cursor(mut self, hint: CursorHint) -> Self {
        self.cursor = Some(hint);
        self
    }

    /// Attaches a hierarchical action dispatch context tag (`VUX-SPEC-14` §5.1.4).
    pub fn action_context(mut self, ctx: impl Into<String>) -> Self {
        self.action_contexts.push(ctx.into());
        self
    }

    pub fn child(mut self, child: Element) -> Self {
        self.children.push(child);
        self
    }

    pub fn children<I: IntoIterator<Item = Element>>(mut self, iter: I) -> Self {
        self.children.extend(iter);
        self
    }

    /// Compiles this declarative [`Element`] tree into a themed, pure-vector [`UiTree`].
    pub fn build_tree(self, theme: &Theme) -> UiTree {
        let mut tree = UiTree::new(theme.bg);
        let mut auto_idx = 0usize;
        let mut key_counts: BTreeMap<String, usize> = BTreeMap::new();
        let root_id = tree.root;
        // Configure root from this element when it's a Container, else mount under root
        if matches!(self.kind, UiNodeKind::Container) {
            if let Some(root) = tree.get_mut(root_id) {
                root.layout = self.layout.clone();
                if matches!(root.layout.width, SizeLength::Auto) {
                    root.layout.width = SizeLength::Percent(100.0);
                }
                if matches!(root.layout.height, SizeLength::Auto) {
                    root.layout.height = SizeLength::Percent(100.0);
                }
                root.paint = self.paint.clone();
                root.visible = self.visible;
                root.a11y = self.a11y.clone();
                root.permission = self.permission.clone();
                root.action_contexts = self.action_contexts.clone();
            }
            for ch in self.children {
                mount_element(&mut tree, root_id, ch, theme, &mut auto_idx, &mut key_counts);
            }
        } else {
            mount_element(&mut tree, root_id, self, theme, &mut auto_idx, &mut key_counts);
        }
        tree
    }
}

fn mount_element(
    tree: &mut UiTree,
    parent: UiNodeId,
    mut el: Element,
    theme: &Theme,
    auto_idx: &mut usize,
    key_counts: &mut BTreeMap<String, usize>,
) -> UiNodeId {
    apply_theme_defaults(&mut el, theme);
    let base_key = el.key.take().unwrap_or_else(|| {
        *auto_idx += 1;
        format!("auto_{}", *auto_idx)
    });
    let count = key_counts.entry(base_key.clone()).or_insert(0);
    let unique_key = if *count == 0 {
        base_key
    } else {
        format!("{base_key}#{}", *count)
    };
    *count += 1;

    let id = tree.add_node(parent, unique_key, el.kind);
    if let Some(node) = tree.get_mut(id) {
        node.visible = el.visible;
        node.z_index = el.z_index;
        node.layout = el.layout;
        node.paint = el.paint;
        node.text_style = el.text_style;
        node.a11y = el.a11y;
        node.permission = el.permission;
        node.action_contexts = el.action_contexts;
    }
    if el.masked_input {
        tree.set_input_masked(id, el.masked_input);
    }
    if el.indeterminate {
        tree.set_checkbox_indeterminate(id, true);
    }
    if let Some(tip) = el.tooltip {
        tree.node_tooltips.insert(id, tip);
    }
    if let Some(cur) = el.cursor {
        tree.node_cursors.insert(id, cur);
    }
    for ch in el.children {
        mount_element(tree, id, ch, theme, auto_idx, key_counts);
    }
    id
}

fn apply_theme_defaults(el: &mut Element, theme: &Theme) {
    if el.use_mono_font {
        el.text_style.family = theme.font_mono.clone();
    } else if el.text_style.family == "sans-serif" {
        el.text_style.family = theme.font_family.clone();
    }

    match &el.kind {
        UiNodeKind::Button { .. } => {
            let v = el.button_variant.unwrap_or(ButtonVariant::Primary);
            match v {
                ButtonVariant::Primary => {
                    el.paint.background = Some(theme.accent);
                    el.paint.gradient = Some(theme.accent_gradient());
                    el.text_style.color = theme.accent_ink;
                }
                ButtonVariant::Secondary => {
                    el.paint.background = Some(theme.surface_elevated);
                    el.paint.gradient = None;
                    el.paint.border_color = Some(theme.border);
                    el.paint.border_width = 1.0;
                    el.text_style.color = theme.ink;
                }
                ButtonVariant::Ghost => {
                    el.paint.background = None;
                    el.paint.gradient = None;
                    el.paint.border_color = Some(theme.border);
                    el.paint.border_width = 1.0;
                    el.text_style.color = theme.ink;
                }
                ButtonVariant::Danger => {
                    el.paint.background = Some(theme.danger);
                    el.paint.gradient = None;
                    el.text_style.color = theme.danger_ink;
                }
                ButtonVariant::Success => {
                    el.paint.background = Some(theme.success);
                    el.paint.gradient = None;
                    el.text_style.color = theme.success_ink;
                }
            }
            el.paint.corner_radius = theme.radius_md;
        }
        UiNodeKind::Card => {
            if el.use_theme_surface {
                el.paint.background = Some(theme.surface);
                el.paint.border_color = Some(theme.border);
                el.paint.shadow_color = Some(theme.shadow);
                el.paint.corner_radius = theme.radius_lg;
            }
        }
        UiNodeKind::Input { .. }
        | UiNodeKind::Textarea { .. }
        | UiNodeKind::NumberInput { .. }
        | UiNodeKind::Select { .. }
        | UiNodeKind::Combobox { .. } => {
            el.paint.background = Some(theme.input_bg);
            el.paint.border_color = Some(theme.border);
            el.text_style.color = theme.ink;
            el.paint.corner_radius = theme.radius_sm;
        }
        UiNodeKind::Badge { .. } => {
            if el.paint.background == Some([36, 84, 168, 255]) {
                el.paint.background = Some(theme.accent);
                el.text_style.color = theme.accent_ink;
            }
        }
        UiNodeKind::Divider => {
            el.paint.background = Some(theme.border);
        }
        UiNodeKind::Modal { .. } => {
            el.paint.background = Some(theme.surface_elevated);
            el.paint.border_color = Some(theme.border_strong);
            el.text_style.color = theme.ink;
            el.paint.shadow_color = Some(theme.shadow);
        }
        UiNodeKind::Tabs { .. }
        | UiNodeKind::Table { .. }
        | UiNodeKind::TreeView { .. }
        | UiNodeKind::Accordion { .. }
        | UiNodeKind::MenuBar { .. }
        | UiNodeKind::ColorPicker { .. }
        | UiNodeKind::VectorChart { .. }
        | UiNodeKind::FileBrowser { .. }
        | UiNodeKind::SlideToConfirm { .. } => {
            el.paint.background = Some(theme.surface);
            el.paint.border_color = Some(theme.border);
            el.text_style.color = theme.ink;
        }
        _ => {
            if el.text_style.color == [236, 240, 248, 255] {
                el.text_style.color = if el.use_theme_muted_text {
                    theme.ink_muted
                } else {
                    theme.ink
                };
            }
        }
    }

    if el.use_theme_heading {
        el.text_style.font_size = theme.font_xl;
        el.text_style.weight = 700.0;
        el.text_style.color = theme.ink;
    } else if el.use_theme_muted_text {
        el.text_style.color = theme.ink_muted;
    }
}

// =========================================================================
// ERGONOMIC FLUENT CONSTRUCTORS (ALL 28+ PURE-VECTOR WIDGETS)
// =========================================================================

pub fn col() -> Element {
    Element::new(UiNodeKind::Container).direction(Direction::Column)
}

pub fn row() -> Element {
    Element::new(UiNodeKind::Container)
        .direction(Direction::Row)
        .align(AlignMode::Center)
}

pub fn grid(columns: u16) -> Element {
    Element::new(UiNodeKind::Container).direction(Direction::Grid {
        columns: columns.max(1),
    })
}

pub fn card() -> Element {
    let mut e = Element::new(UiNodeKind::Card);
    e.use_theme_surface = true;
    e
}

pub fn text(content: impl Into<String>) -> Element {
    Element::new(UiNodeKind::Text {
        content: content.into(),
    })
}

pub fn heading(content: impl Into<String>) -> Element {
    let mut e = text(content);
    e.use_theme_heading = true;
    e
}

pub fn button(label: impl Into<String>, action_id: impl Into<String>) -> Element {
    Element::new(UiNodeKind::Button {
        label: label.into(),
        action_id: action_id.into(),
    })
    .variant(ButtonVariant::Primary)
}

pub fn button_secondary(label: impl Into<String>, action_id: impl Into<String>) -> Element {
    button(label, action_id).variant(ButtonVariant::Secondary)
}

pub fn button_ghost(label: impl Into<String>, action_id: impl Into<String>) -> Element {
    button(label, action_id).variant(ButtonVariant::Ghost)
}

pub fn button_danger(label: impl Into<String>, action_id: impl Into<String>) -> Element {
    button(label, action_id).variant(ButtonVariant::Danger)
}

pub fn input(value: impl Into<String>, placeholder: impl Into<String>) -> Element {
    let val = value.into();
    let caret = val.chars().count();
    Element::new(UiNodeKind::Input {
        value: val,
        placeholder: placeholder.into(),
        caret,
        focused: false,
    })
}

pub fn password_input(value: impl Into<String>, placeholder: impl Into<String>) -> Element {
    input(value, placeholder).masked(true)
}

pub fn textarea(value: impl Into<String>, placeholder: impl Into<String>, rows: u16) -> Element {
    Element::new(UiNodeKind::Textarea {
        buffer: TextBuffer::multiline(value),
        placeholder: placeholder.into(),
        focused: false,
        rows: rows.max(2),
    })
}

pub fn number_input(
    label: impl Into<String>,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
) -> Element {
    Element::new(UiNodeKind::NumberInput {
        label: label.into(),
        value,
        min,
        max,
        step,
        decimals: if step.fract().abs() > 1e-6 { 2 } else { 0 },
    })
}

pub fn checkbox(label: impl Into<String>, checked: bool) -> Element {
    Element::new(UiNodeKind::Checkbox {
        label: label.into(),
        checked,
    })
}

pub fn switch(label: impl Into<String>, checked: bool) -> Element {
    Element::new(UiNodeKind::Switch {
        label: label.into(),
        checked,
    })
}

pub fn radio_group<I, S>(label: impl Into<String>, options: I, selected: usize) -> Element
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let opts: Vec<String> = options.into_iter().map(Into::into).collect();
    let sel = selected.min(opts.len().saturating_sub(1));
    Element::new(UiNodeKind::RadioGroup {
        label: label.into(),
        options: opts,
        selected: sel,
        horizontal: false,
    })
}

pub fn slider(label: impl Into<String>, value: f64, min: f64, max: f64) -> Element {
    Element::new(UiNodeKind::Slider {
        label: label.into(),
        value,
        min,
        max,
    })
}

/// High-intent slide-to-confirm micro-interaction (`VUX-SPEC-13` §4.2.2).
pub fn slide_to_confirm(
    label: impl Into<String>,
    confirm_label: impl Into<String>,
    action_id: impl Into<String>,
) -> Element {
    Element::new(UiNodeKind::SlideToConfirm {
        label: label.into(),
        confirm_label: confirm_label.into(),
        action_id: action_id.into(),
        progress: 0.0,
        threshold: 0.85,
        confirmed: false,
    })
}

pub fn select<I, S>(
    label: impl Into<String>,
    options: I,
    selected: Option<usize>,
    placeholder: impl Into<String>,
) -> Element
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    Element::new(UiNodeKind::Select {
        label: label.into(),
        options: options.into_iter().map(Into::into).collect(),
        selected,
        placeholder: placeholder.into(),
        open: false,
    })
}

pub fn combobox<I, S>(
    label: impl Into<String>,
    options: I,
    query: impl Into<String>,
    placeholder: impl Into<String>,
) -> Element
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    Element::new(UiNodeKind::Combobox {
        label: label.into(),
        options: options.into_iter().map(Into::into).collect(),
        selected: None,
        query: query.into(),
        placeholder: placeholder.into(),
        open: false,
    })
}

pub fn color_picker(label: impl Into<String>, l: f64, c: f64, h_deg: f64) -> Element {
    Element::new(UiNodeKind::ColorPicker {
        label: label.into(),
        l,
        c,
        h_deg,
        alpha: 1.0,
    })
}

pub fn tabs<I, S>(labels: I, active: usize) -> Element
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let list: Vec<String> = labels.into_iter().map(Into::into).collect();
    let idx = active.min(list.len().saturating_sub(1));
    Element::new(UiNodeKind::Tabs {
        tabs: list,
        active: idx,
    })
}

pub fn table(columns: Vec<TableColumn>, rows: Vec<Vec<String>>) -> Element {
    Element::new(UiNodeKind::Table {
        columns,
        rows,
        sort_col: None,
        sort_asc: true,
        selected_row: None,
        scroll_y: 0.0,
        row_height: 30.0,
        selected_rows: BTreeSet::new(),
        focused_cell: None,
        editing_cell: None,
        edit_buffer: None,
        col_width_overrides: BTreeMap::new(),
        filter_query: String::new(),
        editable: false,
    })
}

pub fn tree_view(items: Vec<TreeItem>, selected: Option<String>) -> Element {
    Element::new(UiNodeKind::TreeView {
        items,
        selected,
        scroll_y: 0.0,
    })
}

pub fn accordion(title: impl Into<String>, expanded: bool) -> Element {
    Element::new(UiNodeKind::Accordion {
        title: title.into(),
        expanded,
    })
}

pub fn scroll_view() -> Element {
    Element::new(UiNodeKind::ScrollView { scroll_y: 0.0 })
}

pub fn split_pane(horizontal: bool, ratio: f32) -> Element {
    Element::new(UiNodeKind::SplitPane {
        horizontal,
        ratio: ratio.clamp(0.15, 0.85),
        min_ratio: 0.15,
        max_ratio: 0.85,
    })
}

pub fn menu_bar(menus: Vec<MenuSpec>) -> Element {
    Element::new(UiNodeKind::MenuBar {
        menus,
        open_menu: None,
    })
}

pub fn context_menu(items: Vec<MenuItemSpec>, open: bool, anchor_x: f32, anchor_y: f32) -> Element {
    Element::new(UiNodeKind::ContextMenu {
        items,
        open,
        anchor_x,
        anchor_y,
    })
}

pub fn popover(title: impl Into<String>, open: bool, anchor_x: f32, anchor_y: f32) -> Element {
    Element::new(UiNodeKind::Popover {
        title: title.into(),
        open,
        anchor_x,
        anchor_y,
    })
}

pub fn tooltip(text: impl Into<String>, visible: bool, anchor_x: f32, anchor_y: f32) -> Element {
    Element::new(UiNodeKind::Tooltip {
        text: text.into(),
        visible,
        anchor_x,
        anchor_y,
    })
}

pub fn toast_stack(toasts: Vec<ToastItem>) -> Element {
    Element::new(UiNodeKind::ToastStack { toasts })
}

pub fn modal(title: impl Into<String>, open: bool, scrim_color: [u8; 4]) -> Element {
    Element::new(UiNodeKind::Modal {
        title: title.into(),
        open,
        scrim_color,
    })
}

pub fn progress(value: f64, max: f64) -> Element {
    Element::new(UiNodeKind::Progress { value, max })
}

pub fn spinner(label: impl Into<String>, phase_rad: f32) -> Element {
    Element::new(UiNodeKind::Spinner {
        label: label.into(),
        phase_rad,
    })
}

pub fn badge(label: impl Into<String>) -> Element {
    Element::new(UiNodeKind::Badge {
        label: label.into(),
    })
}

pub fn divider() -> Element {
    Element::new(UiNodeKind::Divider)
}

pub fn vector_icon(icon: VectorIconName, size: f32, color: [u8; 4]) -> Element {
    Element::new(UiNodeKind::VectorIcon {
        icon,
        size,
        stroke_width: 1.8,
        color,
        anim: IconAnimation::default(),
    })
}

pub fn vector_chart(
    kind: VectorChartKind,
    title: impl Into<String>,
    series: Vec<f64>,
    accent: [u8; 4],
) -> Element {
    Element::new(UiNodeKind::VectorChart {
        kind,
        title: title.into(),
        series,
        labels: Vec::new(),
        accent,
    })
}

pub fn vector_canvas(commands: Vec<VectorDrawCmd>) -> Element {
    Element::new(UiNodeKind::VectorCanvas { commands })
}

pub fn file_browser(
    current_dir: impl Into<String>,
    entries: Vec<FileBrowserEntry>,
    selected: Option<usize>,
) -> Element {
    Element::new(UiNodeKind::FileBrowser {
        current_dir: current_dir.into(),
        entries,
        selected,
        filter: String::new(),
        scroll_y: 0.0,
    })
}

pub fn splat_viewport(source: SplatSourceRef, summary: impl Into<String>) -> Element {
    Element::new(UiNodeKind::SplatViewport {
        source,
        mode: vux_math::splat::SplatRenderMode::Radiance3D,
        camera: SplatCamera::default(),
        wireframe: false,
        wireframe_budget: 2_048,
        max_splats: 100_000,
        slice_plane: None,
        iso_contours: Vec::new(),
        semantics: SplatAccessibilitySummary {
            summary: summary.into(),
            peak_luma_upper_bound: 0.9,
        },
        clusters: Vec::new(),
    })
}
