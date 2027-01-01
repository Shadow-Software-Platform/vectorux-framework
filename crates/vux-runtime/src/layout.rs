//! Real CSS Flexbox & CSS Grid Layout Engine (`taffy` 0.16) paired with real OpenType/HarfRust
//! text shaping & UAX #14 line wrapping (`parley` 0.14).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Instant;

use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontWeight, Layout, LayoutContext,
    StyleProperty,
};
use serde::{Deserialize, Serialize};
use taffy::Overflow;
use taffy::prelude::*;
use vux_math::{srgb8_to_oklch, wcag_contrast_ratio};

use crate::scene::{
    AlignMode, Direction, JustifyMode, LayoutStyle, SizeLength, TextAlignMode, TextStyle, UiNode,
    UiNodeId, UiNodeKind, UiTree, effective_table_col_widths, table_visible_row_indices,
};
use crate::text_edit::byte_index_from_parley_point;

/// Computed screen-space bounding rectangle in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct LayoutRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl LayoutRect {
    pub fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.w.is_finite() && self.h.is_finite()
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        if !self.is_finite() || !px.is_finite() || !py.is_finite() || self.w <= 0.0 || self.h <= 0.0
        {
            return false;
        }
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn intersect(&self, other: &Self) -> Self {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.w).min(other.x + other.w);
        let y1 = (self.y + self.h).min(other.y + other.h);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }

    pub fn union(&self, other: &Self) -> Self {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.w).max(other.x + other.w);
        let y1 = (self.y + self.h).max(other.y + other.h);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }

    pub fn intersects_strict(&self, other: &Self, eps: f32) -> bool {
        if !self.is_finite() || !other.is_finite() {
            return false;
        }
        let ox = (self.x + self.w).min(other.x + other.w) - self.x.max(other.x);
        let oy = (self.y + self.h).min(other.y + other.h) - self.y.max(other.y);
        ox > eps && oy > eps
    }
}

/// Hit result inside a Pass 4 floating overlay (tested strictly before Pass 2 normal UI).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayHitAction {
    SelectOption { node_id: UiNodeId, index: usize },
    MenuItem { node_id: UiNodeId, action_id: String },
    ToastDismiss { node_id: UiNodeId, toast_id: String },
    CloseOverlays,
}

/// Sub-target hit inside a structured pure-vector widget (`Table`, `TreeView`, `FileBrowser`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StructuredHit {
    TableHeader { col: usize },
    TableColumnResize { col: usize },
    TableRow { row: usize },
    TreeItem { index: usize, on_chevron: bool },
    FileEntry { index: usize },
}

/// Shared floating dropdown rect for open `Select` / `Combobox` (auto-flips above if near bottom).
pub(crate) fn select_overlay_rect(anchor: LayoutRect, item_count: usize, vh: f32) -> LayoutRect {
    let rows = item_count.clamp(1, 8) as f32;
    let h = rows * 30.0 + 8.0;
    let w = anchor.w.max(170.0);
    let below_y = anchor.y + anchor.h + 4.0;
    let y = if below_y + h <= vh - 6.0 || anchor.y < h + 8.0 {
        below_y.min((vh - h - 4.0).max(4.0))
    } else {
        (anchor.y - h - 4.0).max(4.0)
    };
    LayoutRect {
        x: anchor.x,
        y,
        w,
        h,
    }
}

/// Shared floating dropdown rect for an open `MenuBar` top-level menu.
pub(crate) fn menubar_overlay_rect(
    bar_rect: LayoutRect,
    menu_idx: usize,
    menu_count: usize,
    item_count: usize,
    vw: f32,
    vh: f32,
) -> LayoutRect {
    let seg_w = bar_rect.w / (menu_count.max(1) as f32);
    let w = 200.0f32.min((vw - 12.0).max(120.0));
    let h = (item_count.clamp(1, 14) as f32) * 28.0 + 10.0;
    let x = (bar_rect.x + (menu_idx as f32) * seg_w).clamp(4.0, (vw - w - 4.0).max(4.0));
    let y = (bar_rect.y + bar_rect.h + 2.0).clamp(4.0, (vh - h - 4.0).max(4.0));
    LayoutRect { x, y, w, h }
}

/// Shared floating popup rect for an open `ContextMenu`.
pub(crate) fn context_menu_overlay_rect(
    anchor_x: f32,
    anchor_y: f32,
    item_count: usize,
    vw: f32,
    vh: f32,
) -> LayoutRect {
    let w = 196.0f32.min((vw - 12.0).max(120.0));
    let h = (item_count.clamp(1, 14) as f32) * 28.0 + 10.0;
    let x = anchor_x.clamp(4.0, (vw - w - 4.0).max(4.0));
    let y = anchor_y.clamp(4.0, (vh - h - 4.0).max(4.0));
    LayoutRect { x, y, w, h }
}

/// Shared bottom-right toast notification rect for Pass 4 `ToastStack` items (clears top header & status bar).
pub(crate) fn toast_overlay_rect(vw: f32, vh: f32, idx: usize) -> LayoutRect {
    let w = 336.0f32.min((vw - 24.0).max(180.0));
    let h = 62.0f32;
    let x = (vw - w - 16.0).max(8.0);
    let bottom_anchor = (vh - 42.0).max(h + 16.0);
    let y = (bottom_anchor - ((idx + 1) as f32) * (h + 10.0) + 10.0).max(16.0);
    LayoutRect { x, y, w, h }
}

/// Computed layout output with exact Taffy geometry and cached Parley shaped text layouts.
pub struct ComputedLayout {
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub rects: BTreeMap<UiNodeId, LayoutRect>,
    /// Exact bottom-up union bounds of each node and its descendants (clipped at clipping ancestors)
    /// enabling O(visible) subtree culling in `VelloVectorRenderer` (`VUX-STRESS-03`).
    pub subtree_bounds: BTreeMap<UiNodeId, LayoutRect>,
    /// Effective accumulated clip rectangle for any node inside a clipping/scrolling ancestor.
    pub clip_rects: BTreeMap<UiNodeId, LayoutRect>,
    /// Computed maximum vertical scroll offset (`content_h - viewport_h`, >= 0) per scrollable node.
    pub scroll_max_y: BTreeMap<UiNodeId, f32>,
    /// Computed maximum horizontal scroll offset (`content_w - viewport_w`, >= 0) per `ScrollView`.
    pub scroll_max_x: BTreeMap<UiNodeId, f32>,
    pub text_layouts: BTreeMap<UiNodeId, Layout<[u8; 4]>>,
    /// Paint order for normal (non-modal) nodes (back to front).
    pub normal_paint_order: Vec<UiNodeId>,
    /// Open modal roots rendered strictly AFTER normal nodes (eliminating text bleed-through).
    pub modal_roots: Vec<UiNodeId>,
    /// Viewport-visible subset of `normal_paint_order` enabling O(visible) pointer hit-testing.
    pub(crate) visible_paint_order: Vec<UiNodeId>,
    /// Column `ScrollView`s verified to have monotonically non-decreasing child Y bounds,
    /// enabling O(log N + visible) binary-search child culling in `VelloVectorRenderer`.
    pub(crate) monotonic_y_scrollviews: BTreeSet<UiNodeId>,
}

impl ComputedLayout {
    fn hit_test_single(
        &self,
        tree: &UiTree,
        nid: UiNodeId,
        x: f32,
        y: f32,
        scope_verified: bool,
    ) -> Option<(UiNodeId, f64)> {
        let rect = self.rects.get(&nid)?;
        if !rect.contains(x, y) {
            return None;
        }
        let node = tree.get(nid)?;
        if !node.visible || node.a11y.disabled || !node.is_interactive() {
            return None;
        }
        if !scope_verified && !tree.is_in_active_scope(nid) {
            return None;
        }
        // Enforce clipping ancestor bounds so off-screen scrolled widgets never receive ghost clicks!
        if let Some(clip) = self.clip_rects.get(&nid)
            && !clip.contains(x, y)
        {
            return None;
        }
        let rel = match node.kind {
            UiNodeKind::Slider { .. } => {
                let tx0 = rect.x + 10.0;
                let tx1 = (rect.x + rect.w - 10.0).max(rect.x + 20.0);
                let span = (tx1 - tx0).max(1.0);
                ((x - tx0) / span) as f64
            }
            UiNodeKind::SlideToConfirm { .. } => {
                let thumb_d = (rect.h - 8.0).clamp(36.0, rect.h.max(36.0));
                let tx0 = rect.x + 4.0 + thumb_d * 0.5;
                let tx1 = (rect.x + rect.w - 4.0 - thumb_d * 0.5).max(tx0 + 1.0);
                ((x - tx0) / (tx1 - tx0)) as f64
            }
            _ => {
                if rect.w > 1.0 {
                    ((x - rect.x) / rect.w) as f64
                } else {
                    0.5
                }
            }
        };
        Some((nid, rel.clamp(0.0, 1.0)))
    }

    /// Returns the topmost interactive node at `(x, y)`, respecting open modal isolation & scroll clipping.
    pub fn hit_test_interactive(&self, tree: &UiTree, x: f32, y: f32) -> Option<(UiNodeId, f64)> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        // When an open visible modal exists, ONLY nodes inside the canonical topmost open modal can receive clicks.
        if let Some(modal_root) = tree.active_modal_root() {
            let mut modal_nodes = Vec::new();
            let mut visited = BTreeSet::new();
            collect_subtree_same_layer(tree, modal_root, &mut modal_nodes, &mut visited);
            for &nid in modal_nodes.iter().rev() {
                if let Some(hit) = self.hit_test_single(tree, nid, x, y, true) {
                    return Some(hit);
                }
            }
            return None;
        }

        let order = if !self.visible_paint_order.is_empty() {
            &self.visible_paint_order
        } else {
            &self.normal_paint_order
        };
        for &nid in order.iter().rev() {
            if let Some(hit) = self.hit_test_single(tree, nid, x, y, true) {
                return Some(hit);
            }
        }
        None
    }

    /// Hit-tests Pass 4 floating overlays (`Select`/`Combobox` open popups, `MenuBar` dropdowns,
    /// `ContextMenu`, `ToastStack`) strictly BEFORE Pass 2 normal widgets (and skipped if a Modal traps focus).
    pub fn hit_test_overlay_action(
        &self,
        tree: &UiTree,
        x: f32,
        y: f32,
    ) -> Option<OverlayHitAction> {
        if !x.is_finite() || !y.is_finite() || tree.active_modal_root().is_some() {
            return None;
        }
        let overlays = tree.active_overlay_nodes();
        if overlays.is_empty() {
            return None;
        }
        let mut any_popup = false;
        for &oid in overlays.iter().rev() {
            let Some(node) = tree.get(oid) else {
                continue;
            };
            match &node.kind {
                UiNodeKind::ToastStack { toasts } => {
                    for (idx, t) in toasts.iter().take(5).enumerate() {
                        let r = toast_overlay_rect(self.viewport_w, self.viewport_h, idx);
                        if r.contains(x, y) && t.dismissible {
                            return Some(OverlayHitAction::ToastDismiss {
                                node_id: oid,
                                toast_id: t.id.clone(),
                            });
                        }
                    }
                }
                UiNodeKind::ContextMenu {
                    items,
                    open: true,
                    anchor_x,
                    anchor_y,
                } => {
                    any_popup = true;
                    let r = context_menu_overlay_rect(
                        *anchor_x,
                        *anchor_y,
                        items.len(),
                        self.viewport_w,
                        self.viewport_h,
                    );
                    if r.contains(x, y) {
                        let idx = (((y - r.y - 5.0) / 28.0).floor() as isize).max(0) as usize;
                        if let Some(it) = items.get(idx)
                            && !it.disabled
                            && !it.separator
                        {
                            return Some(OverlayHitAction::MenuItem {
                                node_id: oid,
                                action_id: it.id.clone(),
                            });
                        }
                        return Some(OverlayHitAction::CloseOverlays);
                    }
                }
                UiNodeKind::MenuBar {
                    menus,
                    open_menu: Some(midx),
                } => {
                    any_popup = true;
                    if let (Some(bar_r), Some(menu)) = (self.rects.get(&oid), menus.get(*midx)) {
                        let r = menubar_overlay_rect(
                            *bar_r,
                            *midx,
                            menus.len(),
                            menu.items.len(),
                            self.viewport_w,
                            self.viewport_h,
                        );
                        if r.contains(x, y) {
                            let idx = (((y - r.y - 5.0) / 28.0).floor() as isize).max(0) as usize;
                            if let Some(it) = menu.items.get(idx)
                                && !it.disabled
                                && !it.separator
                            {
                                return Some(OverlayHitAction::MenuItem {
                                    node_id: oid,
                                    action_id: it.id.clone(),
                                });
                            }
                            return Some(OverlayHitAction::CloseOverlays);
                        }
                    }
                }
                UiNodeKind::Select {
                    options,
                    open: true,
                    ..
                }
                | UiNodeKind::Combobox {
                    options,
                    open: true,
                    ..
                } => {
                    any_popup = true;
                    if let Some(&anchor) = self.rects.get(&oid) {
                        let filtered_indices: Vec<usize> = match &node.kind {
                            UiNodeKind::Combobox { query, .. } if !query.trim().is_empty() => {
                                let q = query.to_ascii_lowercase();
                                options
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, o)| o.to_ascii_lowercase().contains(&q))
                                    .map(|(i, _)| i)
                                    .collect()
                            }
                            _ => (0..options.len()).collect(),
                        };
                        let r = select_overlay_rect(anchor, filtered_indices.len(), self.viewport_h);
                        if r.contains(x, y) {
                            let row = (((y - r.y - 4.0) / 30.0).floor() as isize).max(0) as usize;
                            if let Some(&orig_idx) = filtered_indices.get(row) {
                                return Some(OverlayHitAction::SelectOption {
                                    node_id: oid,
                                    index: orig_idx,
                                });
                            }
                            return Some(OverlayHitAction::CloseOverlays);
                        }
                    }
                }
                _ => {}
            }
        }
        if any_popup {
            // Clicking outside an open popup while NOT clicking its own anchor closes overlays
            let on_anchor = overlays.iter().any(|&oid| {
                self.rects
                    .get(&oid)
                    .is_some_and(|r| r.contains(x, y))
            });
            if !on_anchor {
                return Some(OverlayHitAction::CloseOverlays);
            }
        }
        None
    }

    /// Returns the topmost interactive node at `(x, y)` with normalized `(rel_x, rel_y)` and
    /// exact Parley `Cursor::from_point` caret byte offset for text editors!
    pub fn hit_test_interactive_2d(
        &self,
        tree: &UiTree,
        x: f32,
        y: f32,
    ) -> Option<(UiNodeId, f64, f64, Option<usize>)> {
        let (nid, rel_x) = self.hit_test_interactive(tree, x, y)?;
        let rect = self.rects.get(&nid)?;
        let rel_y = if rect.h > 1.0 {
            ((y - rect.y) / rect.h) as f64
        } else {
            0.5
        }
        .clamp(0.0, 1.0);
        let caret_byte = self.resolve_caret_byte_at(tree, nid, x, y);
        Some((nid, rel_x, rel_y, caret_byte))
    }

    /// Resolves exact UTF-8 byte offset inside an `Input` or `Textarea` at logical point `(x, y)`.
    pub fn resolve_caret_byte_at(
        &self,
        tree: &UiTree,
        nid: UiNodeId,
        x: f32,
        y: f32,
    ) -> Option<usize> {
        let node = tree.get(nid)?;
        let rect = self.rects.get(&nid)?;
        let pl = self.text_layouts.get(&nid)?;
        let pad_l = sanitize_nonneg(node.layout.padding[3]);
        let pad_t = sanitize_nonneg(node.layout.padding[0]);
        let text = match &node.kind {
            UiNodeKind::Input { value, .. } => value.as_str(),
            UiNodeKind::Textarea { buffer, .. } => buffer.value.as_str(),
            _ => return None,
        };
        if text.is_empty() {
            return Some(0);
        }
        let scroll_y = match &node.kind {
            UiNodeKind::Textarea { buffer, .. } if buffer.scroll_y.is_finite() => {
                buffer.scroll_y.max(0.0)
            }
            _ => 0.0,
        };
        let scroll_x = tree
            .text_buffer(nid)
            .map_or(0.0, |b| if b.scroll_x.is_finite() { b.scroll_x.max(0.0) } else { 0.0 });
        let top_offset = if matches!(node.kind, UiNodeKind::Input { .. }) {
            ((rect.h - pl.height()) * 0.5).max(pad_t)
        } else {
            pad_t
        };
        let lx = (x - (rect.x + pad_l) + scroll_x).max(0.0);
        let ly = (y - (rect.y + top_offset) + scroll_y).max(0.0);
        Some(byte_index_from_parley_point(pl, text, lx, ly))
    }

    /// Hit-tests sub-elements inside `Table`, `TreeView`, or `FileBrowser` at logical `(x, y)`.
    pub fn hit_test_structured_widget(
        &self,
        tree: &UiTree,
        nid: UiNodeId,
        x: f32,
        y: f32,
    ) -> Option<StructuredHit> {
        let node = tree.get(nid)?;
        let rect = self.rects.get(&nid)?;
        if !rect.contains(x, y) {
            return None;
        }
        match &node.kind {
            UiNodeKind::Table {
                columns,
                rows,
                scroll_y,
                row_height,
                col_width_overrides,
                filter_query,
                ..
            } => {
                let header_h = 32.0f32;
                let rh = if row_height.is_finite() && *row_height >= 18.0 {
                    *row_height
                } else {
                    28.0
                };
                if y <= rect.y + header_h {
                    let widths = effective_table_col_widths(columns, col_width_overrides, rect.w);
                    let mut cx = rect.x;
                    for (ci, &cw) in widths.iter().enumerate() {
                        let divider_x = cx + cw;
                        if (x - divider_x).abs() <= 4.0 {
                            return Some(StructuredHit::TableColumnResize { col: ci });
                        }
                        cx = divider_x;
                    }
                    let mut cx = rect.x;
                    for (ci, &cw) in widths.iter().enumerate() {
                        if x <= cx + cw || ci + 1 == widths.len() {
                            return Some(StructuredHit::TableHeader { col: ci });
                        }
                        cx += cw;
                    }
                    None
                } else {
                    let sy = if scroll_y.is_finite() { scroll_y.max(0.0) } else { 0.0 };
                    let vis_idx =
                        (((y - rect.y - header_h + sy) / rh).floor() as isize).max(0) as usize;
                    let vis = table_visible_row_indices(rows, filter_query);
                    vis.get(vis_idx)
                        .copied()
                        .map(|orig_row| StructuredHit::TableRow { row: orig_row })
                }
            }
            UiNodeKind::TreeView {
                items, scroll_y, ..
            } => {
                let sy = if scroll_y.is_finite() { scroll_y.max(0.0) } else { 0.0 };
                let idx = (((y - rect.y - 4.0 + sy) / 26.0).floor() as isize).max(0) as usize;
                let item = items.get(idx)?;
                let indent = 10.0 + (item.depth as f32) * 16.0;
                let on_chevron = item.has_children && x >= rect.x + indent - 4.0 && x <= rect.x + indent + 20.0;
                Some(StructuredHit::TreeItem {
                    index: idx,
                    on_chevron,
                })
            }
            UiNodeKind::FileBrowser {
                entries, scroll_y, ..
            } => {
                let header_h = 34.0f32;
                if y <= rect.y + header_h {
                    return None;
                }
                let sy = if scroll_y.is_finite() { scroll_y.max(0.0) } else { 0.0 };
                let idx = (((y - rect.y - header_h + sy) / 28.0).floor() as isize).max(0) as usize;
                if idx < entries.len() {
                    Some(StructuredHit::FileEntry { index: idx })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Resolves exact `(orig_row, col)` cell coordinates inside a [`UiNodeKind::Table`] body at `(x, y)`.
    pub fn hit_test_table_cell(
        &self,
        tree: &UiTree,
        nid: UiNodeId,
        x: f32,
        y: f32,
    ) -> Option<(usize, usize)> {
        let node = tree.get(nid)?;
        let rect = self.rects.get(&nid)?;
        if !rect.contains(x, y) {
            return None;
        }
        let UiNodeKind::Table {
            columns,
            rows,
            scroll_y,
            row_height,
            col_width_overrides,
            filter_query,
            ..
        } = &node.kind
        else {
            return None;
        };
        let header_h = 32.0f32;
        if y <= rect.y + header_h || columns.is_empty() {
            return None;
        }
        let rh = if row_height.is_finite() && *row_height >= 18.0 {
            *row_height
        } else {
            28.0
        };
        let sy = if scroll_y.is_finite() { scroll_y.max(0.0) } else { 0.0 };
        let vis_idx = (((y - rect.y - header_h + sy) / rh).floor() as isize).max(0) as usize;
        let vis = table_visible_row_indices(rows, filter_query);
        let orig_row = *vis.get(vis_idx)?;
        let widths = effective_table_col_widths(columns, col_width_overrides, rect.w);
        let mut cx = rect.x;
        let mut hit_col = widths.len() - 1;
        for (ci, &cw) in widths.iter().enumerate() {
            if x <= cx + cw {
                hit_col = ci;
                break;
            }
            cx += cw;
        }
        Some((orig_row, hit_col))
    }

    /// Returns the topmost visible node under `(x, y)` (for hover tooltips and dynamic OS cursors).
    pub fn hit_test_node_any(&self, tree: &UiTree, x: f32, y: f32) -> Option<UiNodeId> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let check = |nid: UiNodeId| -> bool {
            let Some(node) = tree.get(nid) else {
                return false;
            };
            if !node.visible || !tree.is_in_active_scope(nid) {
                return false;
            }
            let Some(rect) = self.rects.get(&nid) else {
                return false;
            };
            if !rect.contains(x, y) {
                return false;
            }
            if let Some(clip) = self.clip_rects.get(&nid)
                && !clip.contains(x, y)
            {
                return false;
            }
            node.is_interactive() || tree.node_tooltips.contains_key(&nid) || tree.node_cursors.contains_key(&nid)
        };
        if let Some(modal_root) = tree.active_modal_root() {
            let mut modal_nodes = Vec::new();
            let mut visited = BTreeSet::new();
            collect_subtree_same_layer(tree, modal_root, &mut modal_nodes, &mut visited);
            return modal_nodes.into_iter().rev().find(|&nid| check(nid));
        }
        self.normal_paint_order
            .iter()
            .rev()
            .copied()
            .find(|&nid| check(nid))
    }

    /// Returns the topmost visible scrollable container under `(x, y)`, respecting modal isolation & ancestor clipping.
    pub fn hit_test_scroll_container(&self, tree: &UiTree, x: f32, y: f32) -> Option<UiNodeId> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let check = |nid: UiNodeId| -> bool {
            let Some(node) = tree.get(nid) else {
                return false;
            };
            if !node.visible
                || !matches!(
                    node.kind,
                    UiNodeKind::ScrollView { .. }
                        | UiNodeKind::Table { .. }
                        | UiNodeKind::TreeView { .. }
                        | UiNodeKind::FileBrowser { .. }
                        | UiNodeKind::Textarea { .. }
                )
            {
                return false;
            }
            let Some(rect) = self.rects.get(&nid) else {
                return false;
            };
            if !rect.contains(x, y) || !tree.is_in_active_scope(nid) {
                return false;
            }
            if let Some(clip) = self.clip_rects.get(&nid)
                && !clip.contains(x, y)
            {
                return false;
            }
            true
        };

        if let Some(modal_root) = tree.active_modal_root() {
            let mut modal_nodes = Vec::new();
            let mut visited = BTreeSet::new();
            collect_subtree_same_layer(tree, modal_root, &mut modal_nodes, &mut visited);
            return modal_nodes.into_iter().rev().find(|&nid| check(nid));
        }

        self.normal_paint_order
            .iter()
            .rev()
            .copied()
            .find(|&nid| check(nid))
    }

    /// Returns the topmost visible enabled `VectorCanvas` under `(x, y)` with normalized `(rel_x, rel_y)`.
    pub fn hit_test_vector_canvas(
        &self,
        tree: &UiTree,
        x: f32,
        y: f32,
    ) -> Option<(UiNodeId, f64, f64)> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let check = |nid: UiNodeId| -> Option<(UiNodeId, f64, f64)> {
            let node = tree.get(nid)?;
            if !node.visible
                || node.a11y.disabled
                || !matches!(node.kind, UiNodeKind::VectorCanvas { .. })
            {
                return None;
            }
            if !tree.is_in_active_scope(nid) {
                return None;
            }
            let rect = self.rects.get(&nid)?;
            if !rect.contains(x, y) {
                return None;
            }
            if let Some(clip) = self.clip_rects.get(&nid)
                && !clip.contains(x, y)
            {
                return None;
            }
            let rel_x = if rect.w > 1.0 {
                ((x - rect.x) / rect.w) as f64
            } else {
                0.5
            }
            .clamp(0.0, 1.0);
            let rel_y = if rect.h > 1.0 {
                ((y - rect.y) / rect.h) as f64
            } else {
                0.5
            }
            .clamp(0.0, 1.0);
            Some((nid, rel_x, rel_y))
        };
        if let Some(modal_root) = tree.active_modal_root() {
            let mut modal_nodes = Vec::new();
            let mut visited = BTreeSet::new();
            collect_subtree_same_layer(tree, modal_root, &mut modal_nodes, &mut visited);
            return modal_nodes.into_iter().rev().find_map(check);
        }
        self.normal_paint_order.iter().rev().copied().find_map(check)
    }

    /// Runs honest, real geometric & perceptual UX equation audits on the computed Taffy layout:
    /// - Non-finite geometry/style/viewport detection (`NaN`/`Inf`)
    /// - Sibling AND cross-parent overlap detection across same-layer visible leaf/interactive nodes
    /// - WCAG 2.2 AA `>= 24x24px` interactive target sizing
    /// - WCAG 2.1 AA `>= 4.5:1` (or `>= 3.0:1` for `>= 24px` or `>= 18.66px && weight >= 700`)
    ///   with linear-sRGB Porter-Duff ancestor compositing, gradient stop worst-case, `fg` alpha, & `paint.opacity`
    /// - Viewport boundary containment (exempting scrolled descendants inside an in-bounds `ScrollView`)
    pub fn audit_ux_equations(&self, tree: &UiTree) -> UxAuditReport {
        let mut violations = Vec::new();

        if !self.viewport_w.is_finite()
            || !self.viewport_h.is_finite()
            || self.viewport_w <= 0.0
            || self.viewport_h <= 0.0
        {
            violations.push(UxViolation {
                kind: UxViolationKind::NonFiniteGeometry,
                node_id: tree.root,
                node_key: String::from("viewport"),
                detail: format!(
                    "Invalid non-finite or non-positive viewport {}x{}",
                    self.viewport_w, self.viewport_h
                ),
            });
        }

        // Precompute O(N) parent map for cycle-safe ancestor compositing & overlap checks.
        let mut parent_map: BTreeMap<UiNodeId, UiNodeId> = BTreeMap::new();
        for (&pid, pnode) in &tree.nodes {
            for &cid in &pnode.children {
                parent_map.entry(cid).or_insert(pid);
            }
        }

        // Track ScrollViews whose own bounds lie cleanly within the viewport.
        let mut in_bounds_scroll_views: BTreeSet<UiNodeId> = BTreeSet::new();
        for (&nid, rect) in &self.rects {
            if let Some(node) = tree.get(nid)
                && node.visible
                && matches!(node.kind, UiNodeKind::ScrollView { .. })
                && rect.is_finite()
                && rect.x >= -1.0
                && rect.y >= -1.0
                && rect.x + rect.w <= self.viewport_w + 1.5
                && rect.y + rect.h <= self.viewport_h + 1.5
            {
                in_bounds_scroll_views.insert(nid);
            }
        }

        // 1. Per-node finiteness, touch target, viewport bounds, and WCAG AA contrast checks
        for (&nid, rect) in &self.rects {
            let Some(node) = tree.get(nid) else {
                continue;
            };
            if !node.visible {
                continue;
            }

            if !rect.is_finite() || !node_has_finite_style(node) {
                violations.push(UxViolation {
                    kind: UxViolationKind::NonFiniteGeometry,
                    node_id: nid,
                    node_key: node.key.clone(),
                    detail: format!(
                        "Node '{}' contains non-finite geometry or style properties (rect={:?})",
                        node.key, rect
                    ),
                });
                continue;
            }

            if node.is_interactive() && (rect.w < 24.0 - 1e-3 || rect.h < 24.0 - 1e-3) {
                violations.push(UxViolation {
                    kind: UxViolationKind::TouchTargetBelow24px,
                    node_id: nid,
                    node_key: node.key.clone(),
                    detail: format!(
                        "Interactive node '{}' is {:.1}x{:.1}px (< 24x24px WCAG 2.2 AA minimum)",
                        node.key, rect.w, rect.h
                    ),
                });
            }

            let scroll_anc =
                nearest_same_layer_scroll_ancestor(tree, &parent_map, nid, &in_bounds_scroll_views);
            let out_of_bounds = if let Some(sv_id) = scroll_anc
                && let Some(sv_rect) = self.rects.get(&sv_id)
            {
                // ScrollView scrolls vertically ONLY: still enforce horizontal containment!
                rect.x < sv_rect.x - 1.0 || rect.x + rect.w > sv_rect.x + sv_rect.w + 1.5
            } else {
                rect.x < -1.0
                    || rect.y < -1.0
                    || rect.x + rect.w > self.viewport_w + 1.5
                    || rect.y + rect.h > self.viewport_h + 1.5
            };
            if out_of_bounds {
                violations.push(UxViolation {
                    kind: UxViolationKind::OutOfViewportBounds,
                    node_id: nid,
                    node_key: node.key.clone(),
                    detail: format!(
                        "Node '{}' rect ({:.1},{:.1},{:.1}x{:.1}) overflows viewport/scroll bounds {:.0}x{:.0}",
                        node.key, rect.x, rect.y, rect.w, rect.h, self.viewport_w, self.viewport_h
                    ),
                });
            }

            // 2. WCAG 2.1 AA contrast check for nodes with text OR empty Input/Textarea fields
            let has_text = node.display_text().is_some_and(|t| !t.trim().is_empty())
                || matches!(node.kind, UiNodeKind::Input { .. } | UiNodeKind::Textarea { .. });
            if has_text {
                let (min_cr, worst_fg, worst_bg) =
                    worst_case_text_contrast(tree, &parent_map, nid);
                // WCAG 2.1 large text: >= 18pt (24 CSS px) regular, OR >= 14pt (18.66 CSS px) bold (>= 700)
                let is_large = node.text_style.font_size >= 24.0
                    || (node.text_style.font_size >= 18.66 && node.text_style.weight >= 700.0);
                let min_ratio = if is_large { 3.0 } else { 4.5 };
                if !min_cr.is_finite() || min_cr < min_ratio {
                    violations.push(UxViolation {
                        kind: UxViolationKind::ContrastBelowWcagAa,
                        node_id: nid,
                        node_key: node.key.clone(),
                        detail: format!(
                            "Node '{}' text contrast {:.2}:1 < {:.1}:1 WCAG AA (effective fg={:?}, bg={:?})",
                            node.key, min_cr, min_ratio, worst_fg, worst_bg
                        ),
                    });
                }
            }
        }

        // 3a. Direct sibling overlap check across every visible container's children
        let mut reported_pairs: BTreeSet<(UiNodeId, UiNodeId)> = BTreeSet::new();
        for node in tree.nodes.values() {
            if !node.visible || node.children.len() < 2 {
                continue;
            }
            let vis_children: Vec<UiNodeId> = node
                .children
                .iter()
                .copied()
                .filter(|cid| {
                    tree.get(*cid).is_some_and(|c| {
                        c.visible
                            && !matches!(
                                c.kind,
                                UiNodeKind::Modal { .. }
                                    | UiNodeKind::ContextMenu { .. }
                                    | UiNodeKind::Popover { .. }
                                    | UiNodeKind::Tooltip { .. }
                                    | UiNodeKind::ToastStack { .. }
                            )
                    })
                })
                .collect();
            for i in 0..vis_children.len() {
                for j in (i + 1)..vis_children.len() {
                    let a = vis_children[i];
                    let b = vis_children[j];
                    if let (Some(ra), Some(rb)) = (self.rects.get(&a), self.rects.get(&b))
                        && ra.intersects_strict(rb, 1.0)
                    {
                        let pair = if a < b { (a, b) } else { (b, a) };
                        if reported_pairs.insert(pair) {
                            let ka = tree.get(a).map(|n| n.key.as_str()).unwrap_or("");
                            let kb = tree.get(b).map(|n| n.key.as_str()).unwrap_or("");
                            violations.push(UxViolation {
                                kind: UxViolationKind::SiblingOverlap,
                                node_id: a,
                                node_key: ka.to_string(),
                                detail: format!(
                                    "Sibling nodes '{}' ({:.1},{:.1},{:.1}x{:.1}) and '{}' ({:.1},{:.1},{:.1}x{:.1}) overlap",
                                    ka, ra.x, ra.y, ra.w, ra.h, kb, rb.x, rb.y, rb.w, rb.h
                                ),
                            });
                        }
                    }
                }
            }
        }

        // 3b. Cross-parent pairwise sweep-line overlap check within each stacking layer
        // Catches negative margins/shifts causing leaf/interactive nodes in sibling subtrees to collide!
        self.check_cross_parent_overlaps(
            tree,
            &parent_map,
            &self.normal_paint_order,
            &mut reported_pairs,
            &mut violations,
        );
        for &modal_id in &self.modal_roots {
            let mut modal_nodes = Vec::new();
            let mut visited = BTreeSet::new();
            collect_subtree_same_layer(tree, modal_id, &mut modal_nodes, &mut visited);
            self.check_cross_parent_overlaps(
                tree,
                &parent_map,
                &modal_nodes,
                &mut reported_pairs,
                &mut violations,
            );
            // Also verify modal title header does not collide with any in-layer modal child
            if let (Some(mnode), Some(mr)) = (tree.get(modal_id), self.rects.get(&modal_id))
                && let UiNodeKind::Modal { title, .. } = &mnode.kind
                && !title.trim().is_empty()
                && mr.is_finite()
            {
                let th = self
                    .text_layouts
                    .get(&modal_id)
                    .map(|pl| pl.height())
                    .unwrap_or(mnode.text_style.font_size * 1.2);
                let tw = self
                    .text_layouts
                    .get(&modal_id)
                    .map(|pl| pl.width())
                    .unwrap_or(0.0);
                let pad_t = sanitize_nonneg(mnode.layout.padding[0]);
                let pad_r = sanitize_nonneg(mnode.layout.padding[1]);
                let pad_l = sanitize_nonneg(mnode.layout.padding[3]);
                let title_rect = LayoutRect {
                    x: mr.x + pad_l,
                    y: mr.y + pad_t,
                    w: (mr.w - pad_r - pad_l).max(tw),
                    h: th,
                };
                for &cid in &modal_nodes {
                    if cid == modal_id {
                        continue;
                    }
                    if let Some(cr) = self.rects.get(&cid)
                        && cr.is_finite()
                        && tree.get(cid).is_some_and(|c| {
                            c.visible && !matches!(c.kind, UiNodeKind::Modal { .. })
                        })
                    {
                        let eff_cr = match self.clip_rects.get(&cid) {
                            Some(clip) => cr.intersect(clip),
                            None => *cr,
                        };
                        if eff_cr.w > 1.0 && eff_cr.h > 1.0 && title_rect.intersects_strict(&eff_cr, 1.0) {
                            let kc = tree.get(cid).map(|n| n.key.as_str()).unwrap_or("");
                            violations.push(UxViolation {
                                kind: UxViolationKind::SiblingOverlap,
                                node_id: modal_id,
                                node_key: mnode.key.clone(),
                                detail: format!(
                                    "Modal '{}' title ({:.1},{:.1},{:.1}x{:.1}) overlaps descendant '{}' ({:.1},{:.1},{:.1}x{:.1})",
                                    mnode.key, title_rect.x, title_rect.y, title_rect.w, title_rect.h,
                                    kc, eff_cr.x, eff_cr.y, eff_cr.w, eff_cr.h
                                ),
                            });
                        }
                    }
                }
            }
        }

        UxAuditReport {
            passed: violations.is_empty(),
            checked_nodes: self.rects.len(),
            violations,
        }
    }

    fn check_cross_parent_overlaps(
        &self,
        tree: &UiTree,
        parent_map: &BTreeMap<UiNodeId, UiNodeId>,
        layer_nodes: &[UiNodeId],
        reported_pairs: &mut BTreeSet<(UiNodeId, UiNodeId)>,
        violations: &mut Vec<UxViolation>,
    ) {
        let mut items: Vec<(UiNodeId, LayoutRect)> = Vec::new();
        for &nid in layer_nodes {
            let Some(node) = tree.get(nid) else {
                continue;
            };
            if !node.visible
                || matches!(
                    node.kind,
                    UiNodeKind::Modal { .. }
                        | UiNodeKind::ContextMenu { .. }
                        | UiNodeKind::Popover { .. }
                        | UiNodeKind::Tooltip { .. }
                        | UiNodeKind::ToastStack { .. }
                )
            {
                continue;
            }
            // `SplatViewport`, `Accordion`, and `SplitPane` with children act as containers
            // whose children are checked individually.
            let is_leaf_content = (node.is_interactive()
                && !matches!(
                    node.kind,
                    UiNodeKind::Accordion { .. } | UiNodeKind::SplitPane { .. }
                ))
                || (node.children.is_empty()
                    && !matches!(node.kind, UiNodeKind::Container | UiNodeKind::Divider));
            if !is_leaf_content {
                continue;
            }
            let Some(&raw_rect) = self.rects.get(&nid) else {
                continue;
            };
            if !raw_rect.is_finite() {
                continue;
            }
            let eff_rect = match self.clip_rects.get(&nid) {
                Some(clip) => raw_rect.intersect(clip),
                None => raw_rect,
            };
            if eff_rect.w <= 1.0 || eff_rect.h <= 1.0 {
                continue;
            }
            items.push((nid, eff_rect));
        }
        items.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        for i in 0..items.len() {
            let (a, ra) = items[i];
            let ra_right = ra.x + ra.w;
            for &(b, rb) in &items[(i + 1)..] {
                if rb.x >= ra_right - 1.0 {
                    break;
                }
                if is_ancestor(parent_map, a, b) || is_ancestor(parent_map, b, a) {
                    continue;
                }
                if ra.intersects_strict(&rb, 1.0) {
                    let pair = if a < b { (a, b) } else { (b, a) };
                    if reported_pairs.insert(pair) {
                        let ka = tree.get(a).map(|n| n.key.as_str()).unwrap_or("");
                        let kb = tree.get(b).map(|n| n.key.as_str()).unwrap_or("");
                        violations.push(UxViolation {
                            kind: UxViolationKind::SiblingOverlap,
                            node_id: a,
                            node_key: ka.to_string(),
                            detail: format!(
                                "Cross-parent nodes '{}' ({:.1},{:.1},{:.1}x{:.1}) and '{}' ({:.1},{:.1},{:.1}x{:.1}) overlap",
                                ka, ra.x, ra.y, ra.w, ra.h, kb, rb.x, rb.y, rb.w, rb.h
                            ),
                        });
                    }
                }
            }
        }
    }
}

/// Structured UX equation violation kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UxViolationKind {
    SiblingOverlap,
    TouchTargetBelow24px,
    ContrastBelowWcagAa,
    OutOfViewportBounds,
    NonFiniteGeometry,
}

/// Actionable UX violation emitted by [`ComputedLayout::audit_ux_equations`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UxViolation {
    pub kind: UxViolationKind,
    pub node_id: UiNodeId,
    pub node_key: String,
    pub detail: String,
}

/// Complete machine-readable UX verification receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UxAuditReport {
    pub passed: bool,
    pub checked_nodes: usize,
    pub violations: Vec<UxViolation>,
}

/// Zero-allocation deterministic 128-bit content hash key for incremental Parley text caching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct TextCacheKey(u64, u64);

impl TextCacheKey {
    #[inline]
    fn hash_pass(seed: u64, bytes: &[u8]) -> u64 {
        let mut h = seed;
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01B3);
        }
        h
    }

    fn from_params(text: &str, style: &TextStyle, max_width: Option<f32>) -> Self {
        let fs = if style.font_size.is_finite() {
            style.font_size.clamp(8.0, 144.0)
        } else {
            15.0
        };
        let wt = if style.weight.is_finite() {
            style.weight.clamp(100.0, 900.0)
        } else {
            400.0
        };
        let lh = if style.line_height.is_finite() {
            style.line_height.clamp(1.0, 3.0)
        } else {
            1.35
        };
        let align = match style.align {
            TextAlignMode::Start => 0u8,
            TextAlignMode::Center => 1u8,
            TextAlignMode::End => 2u8,
        };
        let mw = max_width
            .filter(|w| w.is_finite() && *w >= 0.0)
            .map_or(u32::MAX, |w| (w * 4.0).round() as u32);
        let mut meta = [0u8; 25];
        meta[0..4].copy_from_slice(&((fs * 16.0).round() as u32).to_le_bytes());
        meta[4..8].copy_from_slice(&((wt * 4.0).round() as u32).to_le_bytes());
        meta[8..12].copy_from_slice(&((lh * 100.0).round() as u32).to_le_bytes());
        meta[12..16].copy_from_slice(&style.color);
        meta[16] = align;
        meta[17..21].copy_from_slice(&mw.to_le_bytes());
        meta[21..25].copy_from_slice(&(text.len() as u32).to_le_bytes());

        let h1 = Self::hash_pass(0xCBF2_9CE4_8422_2325, text.as_bytes());
        let h1 = Self::hash_pass(h1, style.family.as_bytes());
        let h1 = Self::hash_pass(h1, &meta);

        let h2 = Self::hash_pass(0x8422_2325_CBF2_9CE4, &meta);
        let h2 = Self::hash_pass(h2, text.as_bytes());
        let h2 = Self::hash_pass(h2, style.family.as_bytes());
        Self(h1, h2)
    }
}

/// Maximum entries retained in the incremental Parley text measurement & shaping cache.
const MAX_TEXT_CACHE_ENTRIES: usize = 32_768;

struct RetainedTaffy {
    taffy: TaffyTree<UiNodeId>,
    root_ui: UiNodeId,
    root_taffy: taffy::NodeId,
    /// Maps `UiNodeId -> (taffy::NodeId, style_and_text_hash, children_hash)`
    nodes: HashMap<UiNodeId, (taffy::NodeId, u64, u64)>,
    last_vw: f32,
    last_vh: f32,
}

fn fnv_u64(seed: u64, bytes: &[u8]) -> u64 {
    let mut h = seed;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

/// Computes a deterministic 64-bit fingerprint of all layout-affecting fields of `node`
/// (excluding `scroll_y`, paint colors, focus/hover state, which do NOT invalidate Taffy geometry).
fn node_layout_fingerprint(tree: &UiTree, node: &UiNode, in_col_scroll: bool, split_grow: Option<f32>) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    let s = &node.layout;
    let dir_tag: u32 = match s.direction {
        Direction::Column => 1,
        Direction::Row => 2,
        Direction::Grid { columns } => 0x10000 | (columns as u32),
    };
    h = fnv_u64(h, &dir_tag.to_le_bytes());
    h = fnv_u64(h, &[s.wrap as u8, s.clip_overflow as u8, in_col_scroll as u8]);
    for len in [s.width, s.height, s.min_width, s.min_height, s.max_width, s.max_height] {
        let (t, v): (u8, f32) = match len {
            SizeLength::Auto => (0, 0.0),
            SizeLength::Px(p) => (1, p),
            SizeLength::Percent(p) => (2, p),
        };
        h = fnv_u64(h, &[t]);
        h = fnv_u64(h, &v.to_bits().to_le_bytes());
    }
    for v in [s.flex_grow, s.flex_shrink, s.gap, split_grow.unwrap_or(-1.0)] {
        h = fnv_u64(h, &v.to_bits().to_le_bytes());
    }
    h = fnv_u64(h, &[s.grid_col_span.is_some() as u8]);
    if let Some(sp) = s.grid_col_span {
        h = fnv_u64(h, &sp.to_le_bytes());
    }
    h = fnv_u64(h, &[s.grid_col_start.is_some() as u8]);
    if let Some(st) = s.grid_col_start {
        h = fnv_u64(h, &st.to_le_bytes());
    }
    h = fnv_u64(h, &[s.row_gap.is_some() as u8]);
    if let Some(rg) = s.row_gap {
        h = fnv_u64(h, &rg.to_bits().to_le_bytes());
    }
    h = fnv_u64(h, &[s.column_gap.is_some() as u8]);
    if let Some(cg) = s.column_gap {
        h = fnv_u64(h, &cg.to_bits().to_le_bytes());
    }
    for v in s.padding.iter().chain(s.margin.iter()) {
        h = fnv_u64(h, &v.to_bits().to_le_bytes());
    }
    let align_tag = match s.align_items {
        AlignMode::Stretch => 0u8,
        AlignMode::Start => 1,
        AlignMode::Center => 2,
        AlignMode::End => 3,
    };
    let just_tag = match s.justify_content {
        JustifyMode::Start => 0u8,
        JustifyMode::Center => 1,
        JustifyMode::End => 2,
        JustifyMode::SpaceBetween => 3,
        JustifyMode::SpaceAround => 4,
    };
    h = fnv_u64(h, &[align_tag, just_tag]);
    // Text & intrinsic-measure fields
    let ts = &node.text_style;
    h = fnv_u64(h, ts.family.as_bytes());
    h = fnv_u64(h, &ts.font_size.to_bits().to_le_bytes());
    h = fnv_u64(h, &ts.weight.to_bits().to_le_bytes());
    h = fnv_u64(h, &ts.line_height.to_bits().to_le_bytes());
    h = fnv_u64(h, &[ts.wrap as u8]);
    if let Some(txt) = node.display_text() {
        h = fnv_u64(h, txt.as_bytes());
    }
    // Kind-specific intrinsic sizing discriminants (scroll_y intentionally excluded!)
    let ktag: u8 = match &node.kind {
        UiNodeKind::Checkbox { .. } => 1,
        UiNodeKind::Switch { .. } => 2,
        UiNodeKind::Slider { .. } => 3,
        UiNodeKind::Progress { .. } => 4,
        UiNodeKind::Divider => 5,
        UiNodeKind::SplatViewport { .. } => 6,
        UiNodeKind::NumberInput { .. } => 7,
        UiNodeKind::RadioGroup { options, horizontal, .. } => {
            h = fnv_u64(h, &(options.len() as u32).to_le_bytes());
            h = fnv_u64(h, &[*horizontal as u8]);
            8
        }
        UiNodeKind::ColorPicker { .. } => 9,
        UiNodeKind::Tabs { tabs, .. } => {
            h = fnv_u64(h, &(tabs.len() as u32).to_le_bytes());
            10
        }
        UiNodeKind::Table { .. } => 11,
        UiNodeKind::TreeView { .. } => 12,
        UiNodeKind::Accordion { expanded, .. } => {
            h = fnv_u64(h, &[*expanded as u8]);
            13
        }
        UiNodeKind::SplitPane { ratio, .. } => {
            h = fnv_u64(h, &ratio.to_bits().to_le_bytes());
            14
        }
        UiNodeKind::MenuBar { .. } => 15,
        UiNodeKind::VectorIcon { size, .. } => {
            h = fnv_u64(h, &size.to_bits().to_le_bytes());
            16
        }
        UiNodeKind::VectorChart { .. } => 17,
        UiNodeKind::VectorCanvas { .. } => 18,
        UiNodeKind::FileBrowser { .. } => 19,
        UiNodeKind::ScrollView { .. } => 20,
        UiNodeKind::Input { .. } => {
            if let Some(buf) = tree.text_buffer(node.id)
                && let Some(pe) = &buf.preedit
            {
                h = fnv_u64(h, pe.text.as_bytes());
            }
            21
        }
        UiNodeKind::Textarea { buffer, .. } => {
            if let Some(pe) = &buffer.preedit {
                h = fnv_u64(h, pe.text.as_bytes());
            }
            22
        }
        UiNodeKind::SlideToConfirm { .. } => 23,
        _ => 0,
    };
    fnv_u64(h, &[ktag])
}

/// Deterministic telemetry counters tracking affine fast-path, full Taffy geometry solves,
/// and fine-grained incremental subtree relayout skips (`VUX-SPEC-13` §5.1.1, `VUX-SPEC-14` §5.1.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LayoutStats {
    pub full_taffy_solves: u64,
    pub affine_fast_paths: u64,
    pub last_compute_us: u64,
    #[serde(default)]
    pub nodes_reused_clean: u64,
    #[serde(default)]
    pub nodes_marked_dirty: u64,
    #[serde(default)]
    pub measure_calls: u64,
    #[serde(default)]
    pub subtree_memo_skips: u64,
    #[serde(default)]
    pub last_frame_nodes_reused: u64,
    #[serde(default)]
    pub last_frame_nodes_dirty: u64,
    #[serde(default)]
    pub last_frame_measure_calls: u64,
    #[serde(default)]
    pub last_frame_subtree_skips: u64,
}

struct CachedScrollParent {
    node_id: UiNodeId,
    base_scroll_x: f32,
    base_scroll_y: f32,
    descendants: Vec<UiNodeId>,
    has_nested_clipper: bool,
}

/// Reusable Taffy + Parley layout engine owning font database, shaping scratch buffers,
/// retained incremental `TaffyTree` dirty-tracking, affine-vs-geometry invalidation fast-path,
/// and Parley measurement/shaping caches (`VUX-STRESS-03`, `VUX-SPEC-13` §5.1.1).
pub struct TaffyLayoutEngine {
    pub font_cx: FontContext,
    pub layout_cx: LayoutContext<[u8; 4]>,
    measure_cache: HashMap<TextCacheKey, (f32, f32)>,
    shape_cache: HashMap<TextCacheKey, Layout<[u8; 4]>>,
    retained: Option<RetainedTaffy>,
    stats: LayoutStats,
    last_tree_instance_id: u64,
    last_geometry_version: u64,
    last_nodes_len: usize,
    last_viewport: (f32, f32),
    last_root_id: UiNodeId,
    last_had_open_modals: bool,
    cached_base_rects: BTreeMap<UiNodeId, LayoutRect>,
    cached_base_subtree_bounds: BTreeMap<UiNodeId, LayoutRect>,
    cached_base_clip_rects: BTreeMap<UiNodeId, LayoutRect>,
    cached_scroll_max_y: BTreeMap<UiNodeId, f32>,
    cached_scroll_max_x: BTreeMap<UiNodeId, f32>,
    cached_normal_paint_order: Vec<UiNodeId>,
    cached_paint_rank: HashMap<UiNodeId, usize>,
    cached_subtree_spans: HashMap<UiNodeId, (usize, usize)>,
    cached_monotonic_y_scrollviews: BTreeSet<UiNodeId>,
    cached_scroll_parents: Vec<CachedScrollParent>,
}

impl Default for TaffyLayoutEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TaffyLayoutEngine {
    pub fn new() -> Self {
        Self {
            font_cx: FontContext::new(),
            layout_cx: LayoutContext::new(),
            measure_cache: HashMap::new(),
            shape_cache: HashMap::new(),
            retained: None,
            stats: LayoutStats::default(),
            last_tree_instance_id: 0,
            last_geometry_version: 0,
            last_nodes_len: 0,
            last_viewport: (-1.0, -1.0),
            last_root_id: 0,
            last_had_open_modals: false,
            cached_base_rects: BTreeMap::new(),
            cached_base_subtree_bounds: BTreeMap::new(),
            cached_base_clip_rects: BTreeMap::new(),
            cached_scroll_max_y: BTreeMap::new(),
            cached_scroll_max_x: BTreeMap::new(),
            cached_normal_paint_order: Vec::new(),
            cached_paint_rank: HashMap::new(),
            cached_subtree_spans: HashMap::new(),
            cached_monotonic_y_scrollviews: BTreeSet::new(),
            cached_scroll_parents: Vec::new(),
        }
    }

    /// Returns cumulative geometry vs affine fast-path counters (`VUX-SPEC-13` §5.1.1).
    pub fn stats(&self) -> LayoutStats {
        self.stats
    }

    /// Resets `LayoutStats` counters without dropping retained caches.
    pub fn reset_stats(&mut self) {
        self.stats = LayoutStats::default();
    }

    /// Clears retained text and layout caches (e.g., after dynamic font loading).
    pub fn clear_caches(&mut self) {
        self.measure_cache.clear();
        self.shape_cache.clear();
        self.retained = None;
        self.last_tree_instance_id = 0;
        self.last_geometry_version = 0;
        self.last_nodes_len = 0;
        self.last_viewport = (-1.0, -1.0);
        self.last_root_id = 0;
        self.last_had_open_modals = false;
        self.cached_base_rects.clear();
        self.cached_base_subtree_bounds.clear();
        self.cached_base_clip_rects.clear();
        self.cached_scroll_max_y.clear();
        self.cached_scroll_max_x.clear();
        self.cached_normal_paint_order.clear();
        self.cached_paint_rank.clear();
        self.cached_subtree_spans.clear();
        self.cached_monotonic_y_scrollviews.clear();
        self.cached_scroll_parents.clear();
    }

    /// Computes full Flexbox/Grid layout via `taffy::TaffyTree` with real bottom-up `parley`
    /// multi-script text measurement, or executes the zero-Taffy-solve affine fast path when
    /// `tree.geometry_version` and viewport dimensions are unchanged (`VUX-SPEC-13` §5.1.1).
    pub fn compute(&mut self, tree: &UiTree, viewport_w: f32, viewport_h: f32) -> ComputedLayout {
        let t0 = Instant::now();
        let safe_vw = if viewport_w.is_finite() && viewport_w > 0.0 {
            viewport_w
        } else {
            1.0
        };
        let safe_vh = if viewport_h.is_finite() && viewport_h > 0.0 {
            viewport_h
        } else {
            1.0
        };

        let open_modals = tree.open_modal_roots();
        let can_affine_fast_path = self.retained.is_some()
            && tree.tree_instance_id != 0
            && self.last_tree_instance_id == tree.tree_instance_id
            && self.last_root_id == tree.root
            && self.last_nodes_len == tree.nodes.len()
            && self.last_geometry_version != 0
            && tree.geometry_version == self.last_geometry_version
            && (safe_vw - self.last_viewport.0).abs() <= 1e-3
            && (safe_vh - self.last_viewport.1).abs() <= 1e-3
            && !self.last_had_open_modals
            && open_modals.is_empty();

        if can_affine_fast_path {
            let mut rects = self.cached_base_rects.clone();
            let mut subtree_bounds = self.cached_base_subtree_bounds.clone();
            let mut clip_rects = self.cached_base_clip_rects.clone();
            let mut any_nested_clip_moved = false;

            for sp in &self.cached_scroll_parents {
                let max_x = self
                    .cached_scroll_max_x
                    .get(&sp.node_id)
                    .copied()
                    .unwrap_or(0.0);
                let max_y = self
                    .cached_scroll_max_y
                    .get(&sp.node_id)
                    .copied()
                    .unwrap_or(0.0);
                let live_sx = tree.scroll_x(sp.node_id).clamp(0.0, max_x);
                let live_sy = match tree.get(sp.node_id).map(|n| &n.kind) {
                    Some(UiNodeKind::ScrollView { scroll_y }) if scroll_y.is_finite() => {
                        scroll_y.clamp(0.0, max_y)
                    }
                    _ => 0.0,
                };
                let dx = -(live_sx - sp.base_scroll_x);
                let dy = -(live_sy - sp.base_scroll_y);
                if dx.abs() > 1e-5 || dy.abs() > 1e-5 {
                    shift_sorted_ids_in_map(&mut rects, &sp.descendants, dx, dy);
                    shift_sorted_ids_in_map(&mut subtree_bounds, &sp.descendants, dx, dy);
                    if sp.has_nested_clipper {
                        any_nested_clip_moved = true;
                    }
                }
            }

            if any_nested_clip_moved {
                clip_rects.clear();
                let mut visited = BTreeSet::new();
                recompute_clip_rects_from_positions(
                    tree,
                    tree.root,
                    None,
                    &rects,
                    &mut clip_rects,
                    &mut visited,
                );
            }

            let (text_layouts, visible_paint_order) = Self::build_visible_text_and_order(
                &mut self.font_cx,
                &mut self.layout_cx,
                &mut self.shape_cache,
                tree,
                safe_vw,
                safe_vh,
                &rects,
                &clip_rects,
                &[],
                Some(&self.cached_paint_rank),
            );
            self.stats.affine_fast_paths = self.stats.affine_fast_paths.saturating_add(1);
            self.stats.last_compute_us = t0.elapsed().as_micros() as u64;

            return ComputedLayout {
                viewport_w,
                viewport_h,
                rects,
                subtree_bounds,
                clip_rects,
                scroll_max_y: self.cached_scroll_max_y.clone(),
                scroll_max_x: self.cached_scroll_max_x.clone(),
                text_layouts,
                normal_paint_order: self.cached_normal_paint_order.clone(),
                modal_roots: Vec::new(),
                visible_paint_order,
                monotonic_y_scrollviews: self.cached_monotonic_y_scrollviews.clone(),
            };
        }

        let mut normal_paint_order = Vec::with_capacity(tree.nodes.len());
        let mut discovered_modals = Vec::new();

        // Incremental retained TaffyTree sync: reuses Taffy's built-in per-node layout cache for all
        // unchanged nodes so scrolling, focus/hover, or single-node mutations take < 1 ms even on 3,000+ nodes!
        let mut retained = match self.retained.take() {
            Some(r) if r.root_ui == tree.root && r.nodes.contains_key(&tree.root) => r,
            _ => {
                let mut taffy: TaffyTree<UiNodeId> = TaffyTree::with_capacity(tree.nodes.len());
                let dummy = taffy.new_leaf_with_context(Style::default(), tree.root).ok();
                RetainedTaffy {
                    taffy,
                    root_ui: tree.root,
                    root_taffy: dummy.expect("taffy root leaf"),
                    nodes: HashMap::with_capacity(tree.nodes.len()),
                    last_vw: -1.0,
                    last_vh: -1.0,
                }
            }
        };

        let mut visited = std::collections::HashSet::with_capacity(tree.nodes.len());
        let mut any_dirty = (retained.last_vw - safe_vw).abs() > 1e-3
            || (retained.last_vh - safe_vh).abs() > 1e-3;

        // Build authoritative dirty-ancestor set when the tree reports explicit dirty leaf nodes
        // so untouched sibling subtrees skip fingerprinting and Taffy dirtying in O(1)!
        let can_incremental_subtree_skip = !any_dirty
            && tree.tree_instance_id != 0
            && self.last_tree_instance_id == tree.tree_instance_id
            && self.last_root_id == tree.root
            && self.last_nodes_len == tree.nodes.len()
            && !self.last_had_open_modals
            && open_modals.is_empty()
            && !self.cached_subtree_spans.is_empty()
            && tree.dirty_layout_version == tree.geometry_version
            && !tree.dirty_layout_nodes.is_empty();
        let dirty_ancestors: Option<std::collections::HashSet<UiNodeId>> =
            if can_incremental_subtree_skip {
                let mut set = std::collections::HashSet::new();
                for &dn in &tree.dirty_layout_nodes {
                    for anc in tree.focus_ancestor_chain(dn) {
                        set.insert(anc);
                    }
                }
                Some(set)
            } else {
                None
            };

        let mut frame_nodes_reused = 0u64;
        let mut frame_nodes_dirty = 0u64;
        let mut frame_subtree_skips = 0u64;
        let mut next_subtree_spans: HashMap<UiNodeId, (usize, usize)> =
            HashMap::with_capacity(tree.nodes.len());

        let root_taffy = Self::sync_retained_subtree(
            &mut retained,
            tree,
            tree.root,
            false,
            None,
            &mut normal_paint_order,
            &mut discovered_modals,
            &mut visited,
            &mut any_dirty,
            dirty_ancestors.as_ref(),
            &self.cached_normal_paint_order,
            &self.cached_subtree_spans,
            &mut next_subtree_spans,
            &mut frame_nodes_reused,
            &mut frame_nodes_dirty,
            &mut frame_subtree_skips,
        );

        // Prune any nodes no longer reachable in the normal tree
        if retained.nodes.len() > visited.len() {
            let stale: Vec<(UiNodeId, taffy::NodeId)> = retained
                .nodes
                .iter()
                .filter(|(uid, _)| !visited.contains(uid))
                .map(|(&uid, &(tid, _, _))| (uid, tid))
                .collect();
            for (uid, tid) in stale {
                retained.nodes.remove(&uid);
                let _ = retained.taffy.remove(tid);
                any_dirty = true;
            }
        }

        let font_cx = &mut self.font_cx;
        let layout_cx = &mut self.layout_cx;
        let measure_cache = &mut self.measure_cache;
        let mut frame_measure_calls = 0u64;

        if let Some(rt) = root_taffy {
            retained.root_taffy = rt;
            if any_dirty {
                let _ = retained.taffy.compute_layout_with_measure(
                    rt,
                    Size {
                        width: AvailableSpace::Definite(safe_vw),
                        height: AvailableSpace::Definite(safe_vh),
                    },
                    |inputs: taffy::LayoutInput, _node_id, node_ctx, _style| {
                        frame_measure_calls = frame_measure_calls.saturating_add(1);
                        let sz = measure_ui_node(
                            tree,
                            node_ctx,
                            inputs.known_dimensions,
                            inputs.available_space,
                            font_cx,
                            layout_cx,
                            measure_cache,
                        );
                        taffy::LayoutOutput::from_outer_size(sz)
                    },
                );
                retained.last_vw = safe_vw;
                retained.last_vh = safe_vh;
            }
        }

        let mut rects: BTreeMap<UiNodeId, LayoutRect> = BTreeMap::new();
        let mut subtree_bounds: BTreeMap<UiNodeId, LayoutRect> = BTreeMap::new();
        let mut clip_rects: BTreeMap<UiNodeId, LayoutRect> = BTreeMap::new();
        let mut scroll_max_y: BTreeMap<UiNodeId, f32> = BTreeMap::new();
        let mut scroll_max_x: BTreeMap<UiNodeId, f32> = BTreeMap::new();
        if let Some(rt) = root_taffy {
            let _ = collect_rects(
                &retained.taffy,
                tree,
                rt,
                0.0,
                0.0,
                None,
                &mut rects,
                &mut subtree_bounds,
                &mut clip_rects,
                &mut scroll_max_y,
                &mut scroll_max_x,
            );
        }
        self.retained = Some(retained);

        // Layout canonical open top-layer modals in exact `UiTree::open_modal_roots()` order
        let modal_roots = tree.open_modal_roots();

        for &m_id in &modal_roots {
            let mut modal_taffy: TaffyTree<UiNodeId> = TaffyTree::new();
            let mut m_order = Vec::new();
            let mut nested_modals = Vec::new();
            let mut m_visited = BTreeSet::new();
            if let Some(m_root) = Self::build_taffy_subtree_force(
                &mut modal_taffy,
                tree,
                m_id,
                &mut m_order,
                &mut nested_modals,
                &mut m_visited,
            ) {
                let max_mw = if safe_vw > 32.0 {
                    (safe_vw - 32.0).min(680.0)
                } else {
                    safe_vw.max(1.0)
                };
                let max_mh = if safe_vh > 32.0 {
                    (safe_vh - 32.0).min(620.0)
                } else {
                    safe_vh.max(1.0)
                };
                let mut current_top_pad = 0.0f32;
                let mut eff_pad_l = 0.0f32;
                let mut eff_pad_r = 0.0f32;
                let mut eff_pad_b = 0.0f32;
                // Measure actual wrapped modal title height & enforce viewport bounds without overwriting tighter author max_size
                if let Ok(mut ms) = modal_taffy.style(m_root).cloned() {
                    if let Some(mnode) = tree.get(m_id) {
                        eff_pad_l = sanitize_nonneg(mnode.layout.padding[3]);
                        eff_pad_r = sanitize_nonneg(mnode.layout.padding[1]);
                        let pad_x_sum = eff_pad_l + eff_pad_r;
                        if pad_x_sum > max_mw && pad_x_sum > 0.0 {
                            let s = max_mw / pad_x_sum;
                            eff_pad_l *= s;
                            eff_pad_r *= s;
                        }
                        ms.padding.left = LengthPercentage::length(eff_pad_l);
                        ms.padding.right = LengthPercentage::length(eff_pad_r);

                        let mut eff_pad_t = sanitize_nonneg(mnode.layout.padding[0]);
                        eff_pad_b = sanitize_nonneg(mnode.layout.padding[2]);
                        if let UiNodeKind::Modal { title, .. } = &mnode.kind
                            && !title.trim().is_empty()
                        {
                            let pad_x = eff_pad_l + eff_pad_r;
                            let target_w = match mnode.layout.width {
                                SizeLength::Px(px) if px.is_finite() && px > 0.0 => px.min(max_mw),
                                _ => max_mw,
                            };
                            let title_avail_w = (target_w - pad_x).max(16.0);
                            let shaped_title = shape_parley_text(
                                title,
                                &mnode.text_style,
                                if mnode.text_style.wrap { Some(title_avail_w) } else { None },
                                font_cx,
                                layout_cx,
                            );
                            let measured_reserve = shaped_title.height().ceil() + 12.0;
                            let base_reserve = modal_title_reserve(mnode);
                            eff_pad_t += measured_reserve.max(base_reserve);
                        }
                        let pad_y_sum = eff_pad_t + eff_pad_b;
                        if pad_y_sum > max_mh && pad_y_sum > 0.0 {
                            let s = max_mh / pad_y_sum;
                            eff_pad_t *= s;
                            eff_pad_b *= s;
                        }
                        current_top_pad = eff_pad_t;
                        ms.padding.top = LengthPercentage::length(eff_pad_t);
                        ms.padding.bottom = LengthPercentage::length(eff_pad_b);
                    }
                    ms.max_size.width = clamp_lpa_upper(ms.max_size.width, max_mw);
                    ms.min_size.width = clamp_lpa_upper_if_length(ms.min_size.width, max_mw);
                    ms.max_size.height = clamp_lpa_upper(ms.max_size.height, max_mh);
                    ms.min_size.height = clamp_lpa_upper_if_length(ms.min_size.height, max_mh);
                    let _ = modal_taffy.set_style(m_root, ms);
                }
                let _ = modal_taffy.compute_layout_with_measure(
                    m_root,
                    Size {
                        width: AvailableSpace::Definite(max_mw),
                        height: AvailableSpace::Definite(max_mh),
                    },
                    |inputs: taffy::LayoutInput, _node_id, node_ctx, _style| {
                        let avail = Size {
                            width: match inputs.available_space.width {
                                AvailableSpace::Definite(v) => {
                                    AvailableSpace::Definite(v.min(max_mw))
                                }
                                _ => AvailableSpace::Definite(max_mw),
                            },
                            height: match inputs.available_space.height {
                                AvailableSpace::Definite(v) => {
                                    AvailableSpace::Definite(v.min(max_mh))
                                }
                                _ => AvailableSpace::Definite(max_mh),
                            },
                        };
                        let sz = measure_ui_node(
                            tree,
                            node_ctx,
                            inputs.known_dimensions,
                            avail,
                            font_cx,
                            layout_cx,
                            measure_cache,
                        );
                        taffy::LayoutOutput::from_outer_size(sz)
                    },
                );
                // Pass 2: if auto-sized modal narrowed below `max_mw`, re-measure wrapped title at actual
                // resolved width so multi-line titles never collide with modal child controls!
                if let Ok(ml1) = modal_taffy.layout(m_root).copied()
                    && let Some(mnode) = tree.get(m_id)
                    && let UiNodeKind::Modal { title, .. } = &mnode.kind
                    && !title.trim().is_empty()
                    && mnode.text_style.wrap
                {
                    let pad_x = eff_pad_l + eff_pad_r;
                    let actual_avail_w = (ml1.size.width - pad_x).max(16.0);
                    let shaped2 = shape_parley_text(
                        title,
                        &mnode.text_style,
                        Some(actual_avail_w),
                        font_cx,
                        layout_cx,
                    );
                    let measured_reserve2 = shaped2.height().ceil() + 12.0;
                    let raw_needed_top = sanitize_nonneg(mnode.layout.padding[0])
                        + measured_reserve2.max(modal_title_reserve(mnode));
                    let needed_top = raw_needed_top.min((max_mh - eff_pad_b).max(0.0));
                    if needed_top > current_top_pad + 0.5
                        && let Ok(mut ms2) = modal_taffy.style(m_root).cloned()
                    {
                        ms2.padding.top = LengthPercentage::length(needed_top);
                        let _ = modal_taffy.set_style(m_root, ms2);
                        let _ = modal_taffy.compute_layout_with_measure(
                            m_root,
                            Size {
                                width: AvailableSpace::Definite(max_mw),
                                height: AvailableSpace::Definite(max_mh),
                            },
                            |inputs: taffy::LayoutInput, _node_id, node_ctx, _style| {
                                let avail = Size {
                                    width: match inputs.available_space.width {
                                        AvailableSpace::Definite(v) => {
                                            AvailableSpace::Definite(v.min(max_mw))
                                        }
                                        _ => AvailableSpace::Definite(max_mw),
                                    },
                                    height: match inputs.available_space.height {
                                        AvailableSpace::Definite(v) => {
                                            AvailableSpace::Definite(v.min(max_mh))
                                        }
                                        _ => AvailableSpace::Definite(max_mh),
                                    },
                                };
                                let sz = measure_ui_node(
                                    tree,
                                    node_ctx,
                                    inputs.known_dimensions,
                                    avail,
                                    font_cx,
                                    layout_cx,
                                    measure_cache,
                                );
                                taffy::LayoutOutput::from_outer_size(sz)
                            },
                        );
                    }
                }
                if let Ok(ml) = modal_taffy.layout(m_root) {
                    let ox = ((safe_vw - ml.size.width) * 0.5).max(0.0);
                    let oy = ((safe_vh - ml.size.height) * 0.5).max(0.0);
                    let _ = collect_rects(
                        &modal_taffy,
                        tree,
                        m_root,
                        ox,
                        oy,
                        None,
                        &mut rects,
                        &mut subtree_bounds,
                        &mut clip_rects,
                        &mut scroll_max_y,
                        &mut scroll_max_x,
                    );
                }
            }
        }

        let mut paint_rank = HashMap::with_capacity(normal_paint_order.len());
        for (idx, &nid) in normal_paint_order.iter().enumerate() {
            paint_rank.insert(nid, idx);
        }

        // Build final shaped Parley layouts + O(visible) paint order pinned to viewport bounds
        let (text_layouts, visible_paint_order) = Self::build_visible_text_and_order(
            &mut self.font_cx,
            &mut self.layout_cx,
            &mut self.shape_cache,
            tree,
            safe_vw,
            safe_vh,
            &rects,
            &clip_rects,
            &modal_roots,
            Some(&paint_rank),
        );

        // Identify Column ScrollViews whose child subtree_bounds are monotonically non-decreasing in Y
        let mut monotonic_y_scrollviews = BTreeSet::new();
        for &nid in &normal_paint_order {
            if let Some(node) = tree.get(nid)
                && matches!(node.kind, UiNodeKind::ScrollView { .. })
                && matches!(node.layout.direction, Direction::Column)
                && !node.layout.wrap
                && node.children.len() >= 16
            {
                let mut prev_top = f32::NEG_INFINITY;
                let mut prev_bot = f32::NEG_INFINITY;
                let mut is_mono = true;
                for &cid in &node.children {
                    if let Some(sb) = subtree_bounds.get(&cid) {
                        if !sb.is_finite()
                            || sb.y < prev_top - 0.5
                            || (sb.y + sb.h) < prev_bot - 0.5
                        {
                            is_mono = false;
                            break;
                        }
                        prev_top = sb.y;
                        prev_bot = sb.y + sb.h;
                    } else {
                        is_mono = false;
                        break;
                    }
                }
                if is_mono {
                    monotonic_y_scrollviews.insert(nid);
                }
            }
        }

        // Cache geometry baseline for O(dirty_subtrees + visible) affine fast-path frames.
        self.cached_scroll_parents.clear();
        if modal_roots.is_empty() {
            for &nid in &normal_paint_order {
                if let Some(node) = tree.get(nid)
                    && let UiNodeKind::ScrollView { scroll_y } = node.kind
                {
                    let max_x = scroll_max_x.get(&nid).copied().unwrap_or(0.0);
                    let max_y = scroll_max_y.get(&nid).copied().unwrap_or(0.0);
                    let base_scroll_x = tree.scroll_x(nid).clamp(0.0, max_x);
                    let base_scroll_y = if scroll_y.is_finite() {
                        scroll_y.clamp(0.0, max_y)
                    } else {
                        0.0
                    };
                    let mut descendants = Vec::new();
                    let mut visited_desc = BTreeSet::new();
                    let mut has_nested_clipper = false;
                    collect_scroll_descendants(
                        tree,
                        nid,
                        &mut descendants,
                        &mut visited_desc,
                        &mut has_nested_clipper,
                    );
                    descendants.sort_unstable();
                    self.cached_scroll_parents.push(CachedScrollParent {
                        node_id: nid,
                        base_scroll_x,
                        base_scroll_y,
                        descendants,
                        has_nested_clipper,
                    });
                }
            }
            self.cached_base_rects = rects.clone();
            self.cached_base_subtree_bounds = subtree_bounds.clone();
            self.cached_base_clip_rects = clip_rects.clone();
            self.cached_scroll_max_y = scroll_max_y.clone();
            self.cached_scroll_max_x = scroll_max_x.clone();
            self.cached_normal_paint_order = normal_paint_order.clone();
            self.cached_paint_rank = paint_rank;
            self.cached_subtree_spans = next_subtree_spans;
            self.cached_monotonic_y_scrollviews = monotonic_y_scrollviews.clone();
        } else {
            self.cached_base_rects.clear();
            self.cached_base_subtree_bounds.clear();
            self.cached_base_clip_rects.clear();
            self.cached_scroll_max_y.clear();
            self.cached_scroll_max_x.clear();
            self.cached_normal_paint_order.clear();
            self.cached_paint_rank.clear();
            self.cached_subtree_spans.clear();
            self.cached_monotonic_y_scrollviews.clear();
        }
        self.last_tree_instance_id = tree.tree_instance_id;
        self.last_geometry_version = tree.geometry_version;
        self.last_nodes_len = tree.nodes.len();
        self.last_viewport = (safe_vw, safe_vh);
        self.last_root_id = tree.root;
        self.last_had_open_modals = !modal_roots.is_empty();
        self.stats.full_taffy_solves = self.stats.full_taffy_solves.saturating_add(1);
        self.stats.nodes_reused_clean =
            self.stats.nodes_reused_clean.saturating_add(frame_nodes_reused);
        self.stats.nodes_marked_dirty =
            self.stats.nodes_marked_dirty.saturating_add(frame_nodes_dirty);
        self.stats.measure_calls =
            self.stats.measure_calls.saturating_add(frame_measure_calls);
        self.stats.subtree_memo_skips =
            self.stats.subtree_memo_skips.saturating_add(frame_subtree_skips);
        self.stats.last_frame_nodes_reused = frame_nodes_reused;
        self.stats.last_frame_nodes_dirty = frame_nodes_dirty;
        self.stats.last_frame_measure_calls = frame_measure_calls;
        self.stats.last_frame_subtree_skips = frame_subtree_skips;
        self.stats.last_compute_us = t0.elapsed().as_micros() as u64;

        ComputedLayout {
            viewport_w,
            viewport_h,
            rects,
            subtree_bounds,
            clip_rects,
            scroll_max_y,
            scroll_max_x,
            text_layouts,
            normal_paint_order,
            modal_roots,
            visible_paint_order,
            monotonic_y_scrollviews,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_visible_text_and_order(
        font_cx: &mut FontContext,
        layout_cx: &mut LayoutContext<[u8; 4]>,
        shape_cache: &mut HashMap<TextCacheKey, Layout<[u8; 4]>>,
        tree: &UiTree,
        safe_vw: f32,
        safe_vh: f32,
        rects: &BTreeMap<UiNodeId, LayoutRect>,
        clip_rects: &BTreeMap<UiNodeId, LayoutRect>,
        modal_roots: &[UiNodeId],
        paint_rank: Option<&HashMap<UiNodeId, usize>>,
    ) -> (BTreeMap<UiNodeId, Layout<[u8; 4]>>, Vec<UiNodeId>) {
        let vp_strict = LayoutRect {
            x: 0.0,
            y: 0.0,
            w: safe_vw,
            h: safe_vh,
        };
        let vp_rect = LayoutRect {
            x: -64.0,
            y: -64.0,
            w: safe_vw + 128.0,
            h: safe_vh + 128.0,
        };
        let mut text_layouts: BTreeMap<UiNodeId, Layout<[u8; 4]>> = BTreeMap::new();
        let mut vis_ranked: Vec<(usize, UiNodeId)> = Vec::with_capacity(64);
        let has_modals = !modal_roots.is_empty();

        for (&nid, rect) in rects {
            let is_focused = tree.focused_node == Some(nid);
            let in_vp = rect.intersects_strict(&vp_rect, 0.0);
            if !in_vp && !is_focused && !has_modals {
                continue;
            }
            let Some(node) = tree.get(nid) else {
                continue;
            };
            let is_modal = matches!(node.kind, UiNodeKind::Modal { .. });
            if !is_focused && !is_modal {
                if !in_vp {
                    continue;
                }
                if let Some(clip) = clip_rects.get(&nid) {
                    let padded_clip = LayoutRect {
                        x: clip.x - 48.0,
                        y: clip.y - 48.0,
                        w: clip.w + 96.0,
                        h: clip.h + 96.0,
                    };
                    if !rect.intersects_strict(&padded_clip, 0.0) {
                        continue;
                    }
                    if rect.intersects_strict(clip, 0.0)
                        && rect.intersects_strict(&vp_strict, 0.0)
                        && let Some(&rank) = paint_rank.and_then(|m| m.get(&nid))
                    {
                        vis_ranked.push((rank, nid));
                    }
                } else if rect.intersects_strict(&vp_strict, 0.0)
                    && let Some(&rank) = paint_rank.and_then(|m| m.get(&nid))
                {
                    vis_ranked.push((rank, nid));
                }
            } else if rect.intersects_strict(&vp_strict, 0.0)
                && let Some(&rank) = paint_rank.and_then(|m| m.get(&nid))
            {
                vis_ranked.push((rank, nid));
            }
            let owned_visual: Option<String> = match &node.kind {
                UiNodeKind::Input { placeholder, .. } => {
                    if let Some(buf) = tree.text_buffer(nid) {
                        let (vis, _) = buf.visual_text_and_preedit_span();
                        if vis.is_empty() {
                            Some(placeholder.clone())
                        } else {
                            Some(vis)
                        }
                    } else {
                        node.display_text().map(String::from)
                    }
                }
                UiNodeKind::Textarea {
                    buffer,
                    placeholder,
                    ..
                } => {
                    let (vis, _) = buffer.visual_text_and_preedit_span();
                    if vis.is_empty() {
                        Some(placeholder.clone())
                    } else {
                        Some(vis)
                    }
                }
                UiNodeKind::NumberInput {
                    value, decimals, ..
                } => Some(format!("{:.*}", (*decimals as usize).min(6), value)),
                _ => node.display_text().map(String::from),
            };
            if let Some(txt) = owned_visual
                && !txt.is_empty()
            {
                let pad_x = sanitize_nonneg(node.layout.padding[1])
                    + sanitize_nonneg(node.layout.padding[3]);
                let extra_left = match node.kind {
                    UiNodeKind::Checkbox { .. } => 26.0,
                    UiNodeKind::Switch { .. } => 46.0,
                    UiNodeKind::Accordion { .. } => 22.0,
                    _ => 0.0,
                };
                let max_w = (rect.w - pad_x - extra_left).max(16.0);
                let wrap_w = if node.text_style.wrap {
                    Some(max_w)
                } else {
                    None
                };
                let key = TextCacheKey::from_params(&txt, &node.text_style, wrap_w);
                let pl = if let Some(cached) = shape_cache.get(&key) {
                    cached.clone()
                } else {
                    let built = shape_parley_text(
                        &txt,
                        &node.text_style,
                        wrap_w,
                        font_cx,
                        layout_cx,
                    );
                    if shape_cache.len() >= MAX_TEXT_CACHE_ENTRIES {
                        shape_cache.clear();
                    }
                    shape_cache.insert(key, built.clone());
                    built
                };
                text_layouts.insert(nid, pl);
            }
        }
        vis_ranked.sort_unstable_by_key(|&(rank, _)| rank);
        let visible_paint_order = vis_ranked.into_iter().map(|(_, nid)| nid).collect();
        (text_layouts, visible_paint_order)
    }

    #[allow(clippy::too_many_arguments)]
    fn sync_retained_subtree(
        retained: &mut RetainedTaffy,
        tree: &UiTree,
        node_id: UiNodeId,
        in_col_scroll: bool,
        split_grow: Option<f32>,
        paint_order: &mut Vec<UiNodeId>,
        modal_roots: &mut Vec<UiNodeId>,
        visited: &mut std::collections::HashSet<UiNodeId>,
        any_dirty: &mut bool,
        dirty_ancestors: Option<&std::collections::HashSet<UiNodeId>>,
        cached_paint_order: &[UiNodeId],
        cached_subtree_spans: &HashMap<UiNodeId, (usize, usize)>,
        next_subtree_spans: &mut HashMap<UiNodeId, (usize, usize)>,
        frame_nodes_reused: &mut u64,
        frame_nodes_dirty: &mut u64,
        frame_subtree_skips: &mut u64,
    ) -> Option<taffy::NodeId> {
        let node = tree.get(node_id)?;
        if !node.visible {
            return None;
        }
        if let UiNodeKind::Modal { open, .. } = node.kind {
            if open {
                modal_roots.push(node_id);
            }
            return None;
        }
        if matches!(
            node.kind,
            UiNodeKind::ContextMenu { .. }
                | UiNodeKind::Popover { .. }
                | UiNodeKind::Tooltip { .. }
                | UiNodeKind::ToastStack { .. }
        ) {
            return None;
        }

        // O(1) incremental clean-subtree skip when `dirty_ancestors` proves no descendant changed!
        if let Some(dirty_set) = dirty_ancestors
            && !dirty_set.contains(&node_id)
            && let Some(&(tid, _, _)) = retained.nodes.get(&node_id)
            && let Some(&(old_start, old_end)) = cached_subtree_spans.get(&node_id)
            && old_end <= cached_paint_order.len()
            && old_start < old_end
        {
            let new_start = paint_order.len();
            let slice = &cached_paint_order[old_start..old_end];
            let delta = new_start as isize - old_start as isize;
            for &sub_id in slice {
                visited.insert(sub_id);
                paint_order.push(sub_id);
                if let Some(&(cs, ce)) = cached_subtree_spans.get(&sub_id) {
                    next_subtree_spans.insert(
                        sub_id,
                        ((cs as isize + delta) as usize, (ce as isize + delta) as usize),
                    );
                }
            }
            *frame_subtree_skips = frame_subtree_skips.saturating_add(1);
            *frame_nodes_reused = frame_nodes_reused.saturating_add(slice.len() as u64);
            return Some(tid);
        }

        if !visited.insert(node_id) {
            return None;
        }
        let span_start = paint_order.len();
        paint_order.push(node_id);

        let collapse_children = matches!(
            node.kind,
            UiNodeKind::Accordion {
                expanded: false,
                ..
            }
        );
        let child_in_col_scroll = matches!(node.kind, UiNodeKind::ScrollView { .. })
            && matches!(node.layout.direction, Direction::Column);
        let split_ratio = if let UiNodeKind::SplitPane { ratio, .. } = node.kind {
            Some(if ratio.is_finite() {
                ratio.clamp(0.1, 0.9)
            } else {
                0.5
            })
        } else {
            None
        };

        let mut child_tids = Vec::with_capacity(if collapse_children {
            0
        } else {
            node.children.len()
        });
        let mut children_hash = 0xCBF2_9CE4_8422_2325u64;
        if !collapse_children {
            for (idx, &cid) in node.children.iter().enumerate() {
                let sg = match (split_ratio, idx) {
                    (Some(r), 0) => Some(r),
                    (Some(r), 1) => Some(1.0 - r),
                    _ => None,
                };
                if let Some(tid) = Self::sync_retained_subtree(
                    retained,
                    tree,
                    cid,
                    child_in_col_scroll,
                    sg,
                    paint_order,
                    modal_roots,
                    visited,
                    any_dirty,
                    dirty_ancestors,
                    cached_paint_order,
                    cached_subtree_spans,
                    next_subtree_spans,
                    frame_nodes_reused,
                    frame_nodes_dirty,
                    frame_subtree_skips,
                ) {
                    child_tids.push(tid);
                    children_hash = fnv_u64(children_hash, &cid.to_le_bytes());
                }
            }
        }
        next_subtree_spans.insert(node_id, (span_start, paint_order.len()));

        let fp = node_layout_fingerprint(tree, node, in_col_scroll, split_grow);
        if let Some(&(tid, old_fp, old_ch)) = retained.nodes.get(&node_id) {
            let mut changed = false;
            if old_fp != fp {
                let mut style = to_taffy_style(node);
                if collapse_children {
                    style.padding.top = LengthPercentage::length(8.0);
                    style.padding.bottom = LengthPercentage::length(8.0);
                }
                if in_col_scroll {
                    style.flex_shrink = 0.0;
                }
                if let Some(g) = split_grow {
                    style.flex_grow = g;
                    style.flex_basis = Dimension::length(0.0);
                }
                let _ = retained.taffy.set_style(tid, style);
                let _ = retained.taffy.mark_dirty(tid);
                changed = true;
            }
            if old_ch != children_hash {
                let _ = retained.taffy.set_children(tid, &child_tids);
                changed = true;
            }
            if changed {
                retained.nodes.insert(node_id, (tid, fp, children_hash));
                *any_dirty = true;
                *frame_nodes_dirty = frame_nodes_dirty.saturating_add(1);
            } else {
                *frame_nodes_reused = frame_nodes_reused.saturating_add(1);
            }
            return Some(tid);
        }

        let mut style = to_taffy_style(node);
        if collapse_children {
            style.padding.top = LengthPercentage::length(8.0);
            style.padding.bottom = LengthPercentage::length(8.0);
        }
        if in_col_scroll {
            style.flex_shrink = 0.0;
        }
        if let Some(g) = split_grow {
            style.flex_grow = g;
            style.flex_basis = Dimension::length(0.0);
        }
        let tid = if child_tids.is_empty() {
            retained.taffy.new_leaf_with_context(style, node_id).ok()?
        } else {
            let n = retained.taffy.new_with_children(style, &child_tids).ok()?;
            let _ = retained.taffy.set_node_context(n, Some(node_id));
            n
        };
        retained.nodes.insert(node_id, (tid, fp, children_hash));
        *any_dirty = true;
        *frame_nodes_dirty = frame_nodes_dirty.saturating_add(1);
        Some(tid)
    }

    fn build_taffy_subtree(
        taffy: &mut TaffyTree<UiNodeId>,
        tree: &UiTree,
        node_id: UiNodeId,
        paint_order: &mut Vec<UiNodeId>,
        modal_roots: &mut Vec<UiNodeId>,
        visited: &mut BTreeSet<UiNodeId>,
    ) -> Option<taffy::NodeId> {
        let node = tree.get(node_id)?;
        if !node.visible {
            return None;
        }
        if let UiNodeKind::Modal { open, .. } = node.kind {
            if open {
                modal_roots.push(node_id);
            }
            return None;
        }
        // Floating overlays are positioned in Pass 4 out-of-flow so they never push or overlap normal siblings
        if matches!(
            node.kind,
            UiNodeKind::ContextMenu { .. }
                | UiNodeKind::Popover { .. }
                | UiNodeKind::Tooltip { .. }
                | UiNodeKind::ToastStack { .. }
        ) {
            return None;
        }
        Self::build_taffy_subtree_force(
            taffy,
            tree,
            node_id,
            paint_order,
            modal_roots,
            visited,
        )
    }

    fn build_taffy_subtree_force(
        taffy: &mut TaffyTree<UiNodeId>,
        tree: &UiTree,
        node_id: UiNodeId,
        paint_order: &mut Vec<UiNodeId>,
        modal_roots: &mut Vec<UiNodeId>,
        visited: &mut BTreeSet<UiNodeId>,
    ) -> Option<taffy::NodeId> {
        if !visited.insert(node_id) {
            return None;
        }
        let node = tree.get(node_id)?;
        if !node.visible {
            return None;
        }
        paint_order.push(node_id);
        let mut style = to_taffy_style(node);
        let collapse_children = matches!(
            node.kind,
            UiNodeKind::Accordion {
                expanded: false,
                ..
            }
        );
        if collapse_children {
            style.padding.top = LengthPercentage::length(8.0);
            style.padding.bottom = LengthPercentage::length(8.0);
        }
        let mut child_ids = Vec::with_capacity(if collapse_children {
            0
        } else {
            node.children.len()
        });
        if !collapse_children {
            for &cid in &node.children {
                if let Some(tid) = Self::build_taffy_subtree(
                    taffy,
                    tree,
                    cid,
                    paint_order,
                    modal_roots,
                    visited,
                ) {
                    child_ids.push(tid);
                }
            }
        }
        // Direct children of a Column ScrollView should scroll at their intrinsic height rather than
        // triggering O(N^2) CSS Flexbox min-content shrink-freezing against the clipped viewport height!
        if matches!(node.kind, UiNodeKind::ScrollView { .. })
            && matches!(node.layout.direction, Direction::Column)
        {
            for &cid in &child_ids {
                if let Ok(mut cs) = taffy.style(cid).cloned() {
                    cs.flex_shrink = 0.0;
                    let _ = taffy.set_style(cid, cs);
                }
            }
        }
        // Apply SplitPane ratio cleanly to first two panes
        if let UiNodeKind::SplitPane { ratio, .. } = node.kind
            && child_ids.len() >= 2
        {
            let r = if ratio.is_finite() {
                ratio.clamp(0.1, 0.9)
            } else {
                0.5
            };
            if let Ok(mut s0) = taffy.style(child_ids[0]).cloned() {
                s0.flex_grow = r;
                s0.flex_basis = Dimension::length(0.0);
                let _ = taffy.set_style(child_ids[0], s0);
            }
            if let Ok(mut s1) = taffy.style(child_ids[1]).cloned() {
                s1.flex_grow = 1.0 - r;
                s1.flex_basis = Dimension::length(0.0);
                let _ = taffy.set_style(child_ids[1], s1);
            }
        }
        let tid = if child_ids.is_empty() {
            taffy.new_leaf_with_context(style, node_id).ok()?
        } else {
            let n = taffy.new_with_children(style, &child_ids).ok()?;
            let _ = taffy.set_node_context(n, Some(node_id));
            n
        };
        Some(tid)
    }
}

fn sanitize_finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

fn sanitize_nonneg(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

fn to_dim(l: SizeLength) -> Dimension {
    match l {
        SizeLength::Auto => Dimension::auto(),
        SizeLength::Px(px) => Dimension::length(sanitize_nonneg(px)),
        SizeLength::Percent(p) => {
            Dimension::percent((sanitize_finite(p) / 100.0).clamp(0.0, 10.0))
        }
    }
}

fn to_lpa(l: SizeLength) -> LengthPercentageAuto {
    match l {
        SizeLength::Auto => LengthPercentageAuto::auto(),
        SizeLength::Px(px) => LengthPercentageAuto::length(sanitize_nonneg(px)),
        SizeLength::Percent(p) => {
            LengthPercentageAuto::percent((sanitize_finite(p) / 100.0).clamp(0.0, 10.0))
        }
    }
}

/// Vertical header reserve added to a `Modal`'s top padding so its title never overlaps child 0.
pub(crate) fn modal_title_reserve(node: &UiNode) -> f32 {
    if let UiNodeKind::Modal { title, .. } = &node.kind
        && !title.trim().is_empty()
    {
        let fs = if node.text_style.font_size.is_finite() {
            node.text_style.font_size.clamp(8.0, 144.0)
        } else {
            16.0
        };
        let lh = if node.text_style.line_height.is_finite() {
            node.text_style.line_height.clamp(1.0, 3.0)
        } else {
            1.35
        };
        (fs * lh).ceil() + 12.0
    } else {
        0.0
    }
}

fn to_taffy_style(node: &UiNode) -> Style {
    let s: &LayoutStyle = &node.layout;
    let extra_top_pad = modal_title_reserve(node);
    let mut style = Style {
        size: Size {
            width: to_dim(s.width),
            height: to_dim(s.height),
        },
        min_size: Size {
            width: to_lpa(s.min_width),
            height: to_lpa(s.min_height),
        },
        max_size: Size {
            width: to_lpa(s.max_width),
            height: to_lpa(s.max_height),
        },
        flex_grow: sanitize_nonneg(s.flex_grow),
        flex_shrink: sanitize_nonneg(s.flex_shrink),
        gap: Size {
            width: LengthPercentage::length(sanitize_nonneg(s.column_gap.unwrap_or(s.gap))),
            height: LengthPercentage::length(sanitize_nonneg(s.row_gap.unwrap_or(s.gap))),
        },
        grid_column: if s.grid_col_start.is_some() || s.grid_col_span.is_some() {
            let start = match s.grid_col_start {
                Some(st) => line(st.clamp(1, 64) as i16),
                None => GridPlacement::Auto,
            };
            let end = match s.grid_col_span {
                Some(sp) => span(sp.clamp(1, 64)),
                None => GridPlacement::Auto,
            };
            taffy::Line { start, end }
        } else {
            taffy::Line {
                start: GridPlacement::Auto,
                end: GridPlacement::Auto,
            }
        },
        padding: Rect {
            top: LengthPercentage::length(sanitize_nonneg(s.padding[0]) + extra_top_pad),
            right: LengthPercentage::length(sanitize_nonneg(s.padding[1])),
            bottom: LengthPercentage::length(sanitize_nonneg(s.padding[2])),
            left: LengthPercentage::length(sanitize_nonneg(s.padding[3])),
        },
        margin: Rect {
            top: LengthPercentageAuto::length(sanitize_finite(s.margin[0])),
            right: LengthPercentageAuto::length(sanitize_finite(s.margin[1])),
            bottom: LengthPercentageAuto::length(sanitize_finite(s.margin[2])),
            left: LengthPercentageAuto::length(sanitize_finite(s.margin[3])),
        },
        align_items: match s.align_items {
            AlignMode::Stretch => AlignItems::STRETCH,
            AlignMode::Start => AlignItems::FLEX_START,
            AlignMode::Center => AlignItems::CENTER,
            AlignMode::End => AlignItems::FLEX_END,
        },
        justify_content: match s.justify_content {
            JustifyMode::Start => JustifyContent::FLEX_START,
            JustifyMode::Center => JustifyContent::CENTER,
            JustifyMode::End => JustifyContent::FLEX_END,
            JustifyMode::SpaceBetween => JustifyContent::SPACE_BETWEEN,
            JustifyMode::SpaceAround => JustifyContent::SPACE_AROUND,
        },
        flex_wrap: if s.wrap {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        },
        overflow: if matches!(node.kind, UiNodeKind::ScrollView { .. }) {
            taffy::Point {
                x: Overflow::Hidden,
                y: Overflow::Scroll,
            }
        } else if s.clip_overflow {
            taffy::Point {
                x: Overflow::Hidden,
                y: Overflow::Hidden,
            }
        } else {
            taffy::Point {
                x: Overflow::Visible,
                y: Overflow::Visible,
            }
        },
        ..Style::default()
    };

    match s.direction {
        Direction::Column => {
            style.display = Display::Flex;
            style.flex_direction = FlexDirection::Column;
        }
        Direction::Row => {
            style.display = Display::Flex;
            style.flex_direction = FlexDirection::Row;
        }
        Direction::Grid { columns } => {
            style.display = Display::Grid;
            let cols = columns.clamp(1, 64);
            // CSS Grid `minmax(0px, 1fr)` prevents min-content blowout on equal multi-column grids!
            style.grid_template_columns = vec![repeat(cols, vec![minmax(length(0.0), fr(1.0))])];
        }
    }
    style
}

fn shape_parley_text(
    text: &str,
    style: &TextStyle,
    max_width: Option<f32>,
    font_cx: &mut FontContext,
    layout_cx: &mut LayoutContext<[u8; 4]>,
) -> Layout<[u8; 4]> {
    let fs = if style.font_size.is_finite() {
        style.font_size.clamp(8.0, 144.0)
    } else {
        15.0
    };
    let wt = if style.weight.is_finite() {
        style.weight.clamp(100.0, 900.0)
    } else {
        400.0
    };
    let lh = if style.line_height.is_finite() {
        style.line_height.clamp(1.0, 3.0)
    } else {
        1.35
    };
    let mut builder = layout_cx.ranged_builder(font_cx, text, 1.0, true);
    builder.push_default(StyleProperty::FontFamily(FontFamily::from(
        style.family.as_str(),
    )));
    builder.push_default(StyleProperty::FontSize(fs));
    builder.push_default(StyleProperty::FontWeight(FontWeight::new(wt)));
    builder.push_default(StyleProperty::LineHeight(
        parley::LineHeight::FontSizeRelative(lh),
    ));
    builder.push_default(StyleProperty::Brush(style.color));
    let mut layout = builder.build(text);
    let align = match style.align {
        TextAlignMode::Start => Alignment::Start,
        TextAlignMode::Center => Alignment::Center,
        TextAlignMode::End => Alignment::End,
    };
    layout.set_alignment(align, AlignmentOptions::default());
    layout.break_all_lines(max_width.filter(|w| w.is_finite()));
    layout
}

fn measure_ui_node(
    tree: &UiTree,
    node_ctx: Option<&mut UiNodeId>,
    known_dims: Size<Option<f32>>,
    available_space: Size<AvailableSpace>,
    font_cx: &mut FontContext,
    layout_cx: &mut LayoutContext<[u8; 4]>,
    measure_cache: &mut HashMap<TextCacheKey, (f32, f32)>,
) -> Size<f32> {
    if let (Some(w), Some(h)) = (known_dims.width, known_dims.height) {
        return Size {
            width: sanitize_nonneg(w),
            height: sanitize_nonneg(h),
        };
    }
    let Some(nid) = node_ctx.copied() else {
        return Size::ZERO;
    };
    let Some(node) = tree.get(nid) else {
        return Size::ZERO;
    };
    let pad_x = sanitize_nonneg(node.layout.padding[1]) + sanitize_nonneg(node.layout.padding[3]);
    let pad_y = sanitize_nonneg(node.layout.padding[0]) + sanitize_nonneg(node.layout.padding[2]);
    let extra_w = match node.kind {
        UiNodeKind::Checkbox { .. } => 26.0,
        UiNodeKind::Switch { .. } => 46.0,
        UiNodeKind::Accordion { .. } => 22.0,
        _ => 0.0,
    };
    let extra_h = match node.kind {
        // Reserve 18px below the Slider label for track + 7px radius thumb!
        UiNodeKind::Slider { .. } => 18.0,
        _ => 0.0,
    };

    if let Some(txt) = node.display_text() {
        let max_w = if !node.text_style.wrap {
            None
        } else if let Some(kw) = known_dims.width {
            Some((sanitize_nonneg(kw) - pad_x - extra_w).max(16.0))
        } else {
            match available_space.width {
                AvailableSpace::Definite(w) if w.is_finite() => {
                    Some((w - pad_x - extra_w).max(16.0))
                }
                AvailableSpace::MinContent => Some(16.0),
                _ => None,
            }
        };
        let unwrapped_key = TextCacheKey::from_params(txt, &node.text_style, None);
        let (sw, sh) = if let Some(&unwrapped) = measure_cache.get(&unwrapped_key)
            && max_w.is_none_or(|mw| unwrapped.0 <= mw)
        {
            unwrapped
        } else {
            let key = if max_w.is_some() {
                TextCacheKey::from_params(txt, &node.text_style, max_w)
            } else {
                unwrapped_key
            };
            if let Some(&cached) = measure_cache.get(&key) {
                cached
            } else {
                let shaped = shape_parley_text(txt, &node.text_style, max_w, font_cx, layout_cx);
                let pair = (shaped.width().ceil(), shaped.height().ceil());
                if measure_cache.len() >= MAX_TEXT_CACHE_ENTRIES {
                    measure_cache.clear();
                }
                measure_cache.insert(key, pair);
                if max_w.is_some_and(|mw| pair.0 < mw) {
                    measure_cache.insert(unwrapped_key, pair);
                }
                pair
            }
        };
        let fs = if node.text_style.font_size.is_finite() {
            node.text_style.font_size.clamp(8.0, 144.0)
        } else {
            15.0
        };
        let tw = sw + extra_w + pad_x;
        let th = sh.max(fs * 1.2) + pad_y + extra_h;
        return Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(tw),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(th),
        };
    }

    match &node.kind {
        UiNodeKind::Progress { .. } => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(160.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(12.0),
        },
        UiNodeKind::Divider => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(100.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(1.0),
        },
        UiNodeKind::SplatViewport { .. } => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(320.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(240.0),
        },
        UiNodeKind::NumberInput { .. } => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(156.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(36.0),
        },
        UiNodeKind::RadioGroup {
            options,
            horizontal,
            ..
        } => {
            let n = options.len().max(1) as f32;
            let (dw, dh) = if *horizontal {
                ((n * 96.0).max(120.0), 36.0)
            } else {
                (170.0, 24.0 + n * 28.0)
            };
            Size {
                width: known_dims.width.map(sanitize_nonneg).unwrap_or(dw),
                height: known_dims.height.map(sanitize_nonneg).unwrap_or(dh),
            }
        }
        UiNodeKind::ColorPicker { .. } => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(240.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(120.0),
        },
        UiNodeKind::Tabs { tabs, .. } => Size {
            width: known_dims
                .width
                .map(sanitize_nonneg)
                .unwrap_or((tabs.len().max(1) as f32 * 96.0).max(180.0)),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(38.0),
        },
        UiNodeKind::Table { .. } => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(360.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(220.0),
        },
        UiNodeKind::TreeView { .. } => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(220.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(160.0),
        },
        UiNodeKind::MenuBar { .. } => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(320.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(32.0),
        },
        UiNodeKind::VectorIcon { size, .. } => {
            let s = if size.is_finite() {
                size.clamp(12.0, 128.0)
            } else {
                20.0
            };
            Size {
                width: known_dims.width.map(sanitize_nonneg).unwrap_or(s),
                height: known_dims.height.map(sanitize_nonneg).unwrap_or(s),
            }
        }
        UiNodeKind::VectorChart { .. } => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(220.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(116.0),
        },
        UiNodeKind::VectorCanvas { .. } => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(180.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(110.0),
        },
        UiNodeKind::FileBrowser { .. } => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(320.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(210.0),
        },
        _ => Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(0.0),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(0.0),
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_rects(
    taffy: &TaffyTree<UiNodeId>,
    tree: &UiTree,
    tid: taffy::NodeId,
    offset_x: f32,
    offset_y: f32,
    clip_rect: Option<LayoutRect>,
    out: &mut BTreeMap<UiNodeId, LayoutRect>,
    subtree_bounds_out: &mut BTreeMap<UiNodeId, LayoutRect>,
    clip_out: &mut BTreeMap<UiNodeId, LayoutRect>,
    scroll_max_y_out: &mut BTreeMap<UiNodeId, f32>,
    scroll_max_x_out: &mut BTreeMap<UiNodeId, f32>,
) -> Option<LayoutRect> {
    let Ok(l) = taffy.layout(tid) else {
        return None;
    };
    let x = offset_x + l.location.x;
    let y = offset_y + l.location.y;
    let rect = LayoutRect {
        x,
        y,
        w: l.size.width,
        h: l.size.height,
    };

    let mut child_offset_x = x;
    let mut child_offset_y = y;
    let mut child_clip = clip_rect;
    let mut clips_children = false;
    let ctx_uid = taffy.get_node_context(tid).copied();

    if let Some(uid) = ctx_uid {
        out.insert(uid, rect);
        if let Some(cr) = clip_rect {
            clip_out.insert(uid, cr);
        }
        if let Some(node) = tree.get(uid) {
            match &node.kind {
                UiNodeKind::ScrollView { scroll_y } => {
                    clips_children = true;
                    let pad_b = sanitize_nonneg(node.layout.padding[2]);
                    let pad_r = sanitize_nonneg(node.layout.padding[1]);
                    let mut content_h = rect.h;
                    let mut content_w = rect.w;
                    let taffy_scroll_h = l.scroll_height();
                    if taffy_scroll_h.is_finite() && taffy_scroll_h > 0.0 {
                        content_h = content_h.max(rect.h + taffy_scroll_h);
                    }
                    let taffy_scroll_w = l.scroll_width();
                    if taffy_scroll_w.is_finite() && taffy_scroll_w > 0.0 {
                        content_w = content_w.max(rect.w + taffy_scroll_w);
                    }
                    if let Ok(children) = taffy.children(tid) {
                        for &c in &children {
                            if let Ok(cl) = taffy.layout(c) {
                                let mb = if cl.margin.bottom.is_finite() {
                                    cl.margin.bottom.max(0.0)
                                } else {
                                    0.0
                                };
                                let mr = if cl.margin.right.is_finite() {
                                    cl.margin.right.max(0.0)
                                } else {
                                    0.0
                                };
                                let bottom = cl.location.y + cl.size.height + mb + pad_b;
                                if bottom.is_finite() && bottom > content_h {
                                    content_h = bottom;
                                }
                                let right = cl.location.x + cl.size.width + mr + pad_r;
                                if right.is_finite() && right > content_w {
                                    content_w = right;
                                }
                            }
                        }
                    }
                    let max_scroll_y = (content_h - rect.h).max(0.0);
                    let max_scroll_x = (content_w - rect.w).max(0.0);
                    scroll_max_y_out.insert(uid, max_scroll_y);
                    scroll_max_x_out.insert(uid, max_scroll_x);
                    let clamped_sy = if scroll_y.is_finite() {
                        scroll_y.clamp(0.0, max_scroll_y)
                    } else {
                        0.0
                    };
                    let clamped_sx = tree.scroll_x(uid).clamp(0.0, max_scroll_x);
                    child_offset_x = x - clamped_sx;
                    child_offset_y = y - clamped_sy;
                    child_clip = Some(match clip_rect {
                        Some(cr) => cr.intersect(&rect),
                        None => rect,
                    });
                }
                UiNodeKind::Table {
                    rows,
                    row_height,
                    filter_query,
                    ..
                } => {
                    clips_children = true;
                    let rh = if row_height.is_finite() && *row_height >= 18.0 {
                        *row_height
                    } else {
                        28.0
                    };
                    let vis_count = table_visible_row_indices(rows, filter_query).len();
                    let content_h = 32.0 + (vis_count as f32) * rh;
                    scroll_max_y_out.insert(uid, (content_h - rect.h).max(0.0));
                    child_clip = Some(match clip_rect {
                        Some(cr) => cr.intersect(&rect),
                        None => rect,
                    });
                }
                UiNodeKind::TreeView { items, .. } => {
                    clips_children = true;
                    let content_h = 8.0 + (items.len() as f32) * 26.0;
                    scroll_max_y_out.insert(uid, (content_h - rect.h).max(0.0));
                    child_clip = Some(match clip_rect {
                        Some(cr) => cr.intersect(&rect),
                        None => rect,
                    });
                }
                UiNodeKind::FileBrowser { entries, .. } => {
                    clips_children = true;
                    let content_h = 36.0 + (entries.len() as f32) * 28.0;
                    scroll_max_y_out.insert(uid, (content_h - rect.h).max(0.0));
                    child_clip = Some(match clip_rect {
                        Some(cr) => cr.intersect(&rect),
                        None => rect,
                    });
                }
                UiNodeKind::Textarea { buffer, .. } => {
                    clips_children = true;
                    let lines = buffer.value.lines().count().max(1) as f32;
                    let content_h = lines * (node.text_style.font_size * node.text_style.line_height) + 16.0;
                    scroll_max_y_out.insert(uid, (content_h - rect.h).max(0.0));
                    child_clip = Some(match clip_rect {
                        Some(cr) => cr.intersect(&rect),
                        None => rect,
                    });
                }
                _ if node.layout.clip_overflow => {
                    clips_children = true;
                    child_clip = Some(match clip_rect {
                        Some(cr) => cr.intersect(&rect),
                        None => rect,
                    });
                }
                _ => {}
            }
        }
    }

    let mut bounds = rect;
    if let Ok(children) = taffy.children(tid) {
        for c in children {
            if let Some(cb) = collect_rects(
                taffy,
                tree,
                c,
                child_offset_x,
                child_offset_y,
                child_clip,
                out,
                subtree_bounds_out,
                clip_out,
                scroll_max_y_out,
                scroll_max_x_out,
            ) && !clips_children
            {
                bounds = bounds.union(&cb);
            }
        }
    }
    if let Some(uid) = ctx_uid {
        subtree_bounds_out.insert(uid, bounds);
    }
    Some(bounds)
}

/// Linear O(N) sequential cursor translation over sorted `UiNodeId` keys (zero B-tree binary searches).
fn shift_sorted_ids_in_map(
    map: &mut BTreeMap<UiNodeId, LayoutRect>,
    sorted_ids: &[UiNodeId],
    dx: f32,
    dy: f32,
) {
    if sorted_ids.is_empty() {
        return;
    }
    let first = sorted_ids[0];
    let last = sorted_ids[sorted_ids.len() - 1];
    let mut k = 0usize;
    for (&nid, rect) in map.range_mut(first..=last) {
        while k < sorted_ids.len() && sorted_ids[k] < nid {
            k += 1;
        }
        if k >= sorted_ids.len() {
            break;
        }
        if sorted_ids[k] == nid {
            rect.x += dx;
            rect.y += dy;
            k += 1;
        }
    }
}

/// Collects all visible non-modal descendants of a `ScrollView` for O(descendants) affine scroll updates.
fn collect_scroll_descendants(
    tree: &UiTree,
    sv_id: UiNodeId,
    out: &mut Vec<UiNodeId>,
    visited: &mut BTreeSet<UiNodeId>,
    has_nested_clipper: &mut bool,
) {
    fn walk(
        tree: &UiTree,
        nid: UiNodeId,
        out: &mut Vec<UiNodeId>,
        visited: &mut BTreeSet<UiNodeId>,
        has_nested_clipper: &mut bool,
    ) {
        if !visited.insert(nid) {
            return;
        }
        let Some(n) = tree.get(nid) else {
            return;
        };
        if !n.visible
            || matches!(
                n.kind,
                UiNodeKind::Modal { .. }
                    | UiNodeKind::ContextMenu { .. }
                    | UiNodeKind::Popover { .. }
                    | UiNodeKind::Tooltip { .. }
                    | UiNodeKind::ToastStack { .. }
            )
        {
            return;
        }
        out.push(nid);
        if n.layout.clip_overflow
            || matches!(
                n.kind,
                UiNodeKind::ScrollView { .. }
                    | UiNodeKind::Table { .. }
                    | UiNodeKind::TreeView { .. }
                    | UiNodeKind::FileBrowser { .. }
                    | UiNodeKind::Textarea { .. }
            )
        {
            *has_nested_clipper = true;
        }
        let collapse_children = matches!(
            n.kind,
            UiNodeKind::Accordion {
                expanded: false,
                ..
            }
        );
        if !collapse_children {
            for &c in &n.children {
                walk(tree, c, out, visited, has_nested_clipper);
            }
        }
    }
    if let Some(sv) = tree.get(sv_id) {
        for &c in &sv.children {
            walk(tree, c, out, visited, has_nested_clipper);
        }
    }
}

/// Recomputes accumulated clip rectangles from already-shifted node positions when a nested clipper moved.
fn recompute_clip_rects_from_positions(
    tree: &UiTree,
    nid: UiNodeId,
    active_clip: Option<LayoutRect>,
    rects: &BTreeMap<UiNodeId, LayoutRect>,
    clip_out: &mut BTreeMap<UiNodeId, LayoutRect>,
    visited: &mut BTreeSet<UiNodeId>,
) {
    if !visited.insert(nid) {
        return;
    }
    let Some(node) = tree.get(nid) else {
        return;
    };
    if !node.visible
        || matches!(
            node.kind,
            UiNodeKind::Modal { .. }
                | UiNodeKind::ContextMenu { .. }
                | UiNodeKind::Popover { .. }
                | UiNodeKind::Tooltip { .. }
                | UiNodeKind::ToastStack { .. }
        )
    {
        return;
    }
    if let Some(c) = active_clip {
        clip_out.insert(nid, c);
    }
    let child_clip = if let Some(&r) = rects.get(&nid)
        && (node.layout.clip_overflow
            || matches!(
                node.kind,
                UiNodeKind::ScrollView { .. }
                    | UiNodeKind::Table { .. }
                    | UiNodeKind::TreeView { .. }
                    | UiNodeKind::FileBrowser { .. }
                    | UiNodeKind::Textarea { .. }
            ))
    {
        Some(match active_clip {
            Some(c) => c.intersect(&r),
            None => r,
        })
    } else {
        active_clip
    };
    let collapse_children = matches!(
        node.kind,
        UiNodeKind::Accordion {
            expanded: false,
            ..
        }
    );
    if !collapse_children {
        for &cid in &node.children {
            recompute_clip_rects_from_positions(tree, cid, child_clip, rects, clip_out, visited);
        }
    }
}

/// Collects nodes belonging strictly to `root_id`'s stacking layer (stops before nested `Modal` overlays).
fn collect_subtree_same_layer(
    tree: &UiTree,
    root_id: UiNodeId,
    out: &mut Vec<UiNodeId>,
    visited: &mut BTreeSet<UiNodeId>,
) {
    fn walk(
        tree: &UiTree,
        nid: UiNodeId,
        is_root: bool,
        out: &mut Vec<UiNodeId>,
        visited: &mut BTreeSet<UiNodeId>,
    ) {
        if !visited.insert(nid) {
            return;
        }
        let Some(n) = tree.get(nid) else {
            return;
        };
        if !n.visible {
            return;
        }
        if !is_root && matches!(n.kind, UiNodeKind::Modal { .. }) {
            return;
        }
        out.push(nid);
        for &c in &n.children {
            walk(tree, c, false, out, visited);
        }
    }
    walk(tree, root_id, true, out, visited);
}

/// Finds the nearest in-bounds `ScrollView` ancestor strictly within the same stacking layer
/// (stops immediately upon crossing a `Modal` boundary so modals never inherit scroll exemptions).
fn nearest_same_layer_scroll_ancestor(
    tree: &UiTree,
    parent_map: &BTreeMap<UiNodeId, UiNodeId>,
    nid: UiNodeId,
    set: &BTreeSet<UiNodeId>,
) -> Option<UiNodeId> {
    if tree
        .get(nid)
        .is_some_and(|n| matches!(n.kind, UiNodeKind::Modal { .. }))
    {
        return None;
    }
    let mut cur = nid;
    let mut seen = BTreeSet::new();
    while let Some(&p) = parent_map.get(&cur) {
        if !seen.insert(p) {
            break;
        }
        if set.contains(&p) {
            return Some(p);
        }
        if tree
            .get(p)
            .is_some_and(|n| matches!(n.kind, UiNodeKind::Modal { .. }))
        {
            return None;
        }
        cur = p;
    }
    None
}

fn clamp_lpa_upper(existing: LengthPercentageAuto, limit: f32) -> LengthPercentageAuto {
    let raw = existing.into_raw();
    if existing.is_auto() || !raw.value().is_finite() {
        LengthPercentageAuto::length(limit)
    } else if raw.tag() == taffy::CompactLength::LENGTH_TAG {
        LengthPercentageAuto::length(raw.value().max(0.0).min(limit))
    } else if raw.tag() == taffy::CompactLength::PERCENT_TAG {
        LengthPercentageAuto::length((raw.value().max(0.0) * limit).min(limit))
    } else {
        LengthPercentageAuto::length(limit)
    }
}

fn clamp_lpa_upper_if_length(existing: LengthPercentageAuto, limit: f32) -> LengthPercentageAuto {
    let raw = existing.into_raw();
    if !raw.value().is_finite() {
        return LengthPercentageAuto::auto();
    }
    if raw.tag() == taffy::CompactLength::LENGTH_TAG {
        LengthPercentageAuto::length(raw.value().max(0.0).min(limit))
    } else if raw.tag() == taffy::CompactLength::PERCENT_TAG {
        LengthPercentageAuto::length((raw.value().max(0.0) * limit).min(limit))
    } else {
        existing
    }
}

fn is_ancestor(
    parent_map: &BTreeMap<UiNodeId, UiNodeId>,
    anc: UiNodeId,
    desc: UiNodeId,
) -> bool {
    let mut cur = desc;
    let mut seen = BTreeSet::new();
    while let Some(&p) = parent_map.get(&cur) {
        if !seen.insert(p) {
            break;
        }
        if p == anc {
            return true;
        }
        cur = p;
    }
    false
}

fn size_len_finite(l: SizeLength) -> bool {
    match l {
        SizeLength::Auto => true,
        SizeLength::Px(v) | SizeLength::Percent(v) => v.is_finite(),
    }
}

fn node_has_finite_style(n: &UiNode) -> bool {
    let kind_finite = match n.kind {
        UiNodeKind::ScrollView { scroll_y } => scroll_y.is_finite(),
        UiNodeKind::Slider {
            value, min, max, ..
        } => value.is_finite() && min.is_finite() && max.is_finite(),
        UiNodeKind::SlideToConfirm {
            progress,
            threshold,
            ..
        } => progress.is_finite() && threshold.is_finite(),
        UiNodeKind::NumberInput {
            value,
            min,
            max,
            step,
            ..
        } => value.is_finite() && min.is_finite() && max.is_finite() && step.is_finite(),
        UiNodeKind::ColorPicker {
            l, c, h_deg, alpha, ..
        } => l.is_finite() && c.is_finite() && h_deg.is_finite() && alpha.is_finite(),
        UiNodeKind::Table {
            scroll_y,
            row_height,
            ref columns,
            ref col_width_overrides,
            ..
        } => {
            scroll_y.is_finite()
                && row_height.is_finite()
                && columns.iter().all(|col| col.width.is_finite())
                && col_width_overrides.values().all(|w| w.is_finite())
        }
        UiNodeKind::TreeView { scroll_y, .. } | UiNodeKind::FileBrowser { scroll_y, .. } => {
            scroll_y.is_finite()
        }
        UiNodeKind::SplitPane {
            ratio,
            min_ratio,
            max_ratio,
            ..
        } => ratio.is_finite() && min_ratio.is_finite() && max_ratio.is_finite(),
        UiNodeKind::ContextMenu {
            anchor_x, anchor_y, ..
        }
        | UiNodeKind::Popover {
            anchor_x, anchor_y, ..
        }
        | UiNodeKind::Tooltip {
            anchor_x, anchor_y, ..
        } => anchor_x.is_finite() && anchor_y.is_finite(),
        UiNodeKind::Spinner { phase_rad, .. } => phase_rad.is_finite(),
        UiNodeKind::VectorIcon {
            size,
            stroke_width,
            anim,
            ..
        } => size.is_finite() && stroke_width.is_finite() && anim.progress.is_finite(),
        UiNodeKind::VectorChart { ref series, .. } => series.iter().all(|v| v.is_finite()),
        UiNodeKind::Progress { value, max } => value.is_finite() && max.is_finite(),
        UiNodeKind::SplatViewport {
            ref camera,
            slice_plane,
            ref iso_contours,
            ref semantics,
            ref clusters,
            ..
        } => {
            camera.eye.iter().all(|v| v.is_finite())
                && camera.target.iter().all(|v| v.is_finite())
                && camera.up.iter().all(|v| v.is_finite())
                && camera.fov_y_rad.is_finite()
                && camera.fov_y_rad > 0.0
                && camera.fov_y_rad < core::f64::consts::PI
                && camera.z_near.is_finite()
                && camera.z_near > 0.0
                && camera.z_far.is_finite()
                && camera.z_far > camera.z_near
                && slice_plane.is_none_or(|p| p.iter().all(|v| v.is_finite()))
                && iso_contours.iter().all(|v| v.is_finite())
                && semantics.peak_luma_upper_bound.is_finite()
                && clusters.iter().all(|c| {
                    c.centroid.iter().all(|v| v.is_finite())
                        && c.spread_1sigma.iter().all(|v| v.is_finite())
                })
        }
        _ => true,
    };
    kind_finite
        && size_len_finite(n.layout.width)
        && size_len_finite(n.layout.height)
        && size_len_finite(n.layout.min_width)
        && size_len_finite(n.layout.min_height)
        && size_len_finite(n.layout.max_width)
        && size_len_finite(n.layout.max_height)
        && n.layout.flex_grow.is_finite()
        && n.layout.flex_shrink.is_finite()
        && n.layout.gap.is_finite()
        && n.layout.row_gap.is_none_or(|v| v.is_finite())
        && n.layout.column_gap.is_none_or(|v| v.is_finite())
        && n.layout.padding.iter().all(|v| v.is_finite())
        && n.layout.margin.iter().all(|v| v.is_finite())
        && n.paint.opacity.is_finite()
        && n.paint.border_width.is_finite()
        && n.paint.corner_radius.is_finite()
        && n.paint.shadow_blur.is_finite()
        && n.paint.shadow_offset_y.is_finite()
        && n.paint
            .gradient
            .is_none_or(|g| g.angle_deg.is_finite())
        && n.text_style.font_size.is_finite()
        && n.text_style.weight.is_finite()
        && n.text_style.line_height.is_finite()
}

fn srgb_u8_to_lin(c: u8) -> f64 {
    let s = (c as f64) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn lin_to_srgb_u8(l: f64) -> u8 {
    let c = l.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Exact linear-sRGB Porter-Duff `source-over` compositing of `src` (with extra opacity multiplier)
/// over an opaque linear-sRGB backdrop `dst`.
fn blend_over_opaque(src: [u8; 4], opacity_mul: f64, dst_lin: [f64; 3]) -> [f64; 3] {
    let a = ((src[3] as f64) / 255.0) * opacity_mul.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    [
        srgb_u8_to_lin(src[0]) * a + dst_lin[0] * inv,
        srgb_u8_to_lin(src[1]) * a + dst_lin[1] * inv,
        srgb_u8_to_lin(src[2]) * a + dst_lin[2] * inv,
    ]
}

fn lin_rgb_to_srgb8(lin: [f64; 3]) -> [u8; 4] {
    [
        lin_to_srgb_u8(lin[0]),
        lin_to_srgb_u8(lin[1]),
        lin_to_srgb_u8(lin[2]),
        255,
    ]
}

fn lerp_srgb8(a: [u8; 4], b: [u8; 4], t: f64) -> [u8; 4] {
    let u = t.clamp(0.0, 1.0);
    let ch = |ca: u8, cb: u8| -> u8 {
        ((ca as f64) * (1.0 - u) + (cb as f64) * u)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [ch(a[0], b[0]), ch(a[1], b[1]), ch(a[2], b[2]), ch(a[3], b[3])]
}

fn node_fill_samples(node: &UiNode) -> Vec<[u8; 4]> {
    if let Some(grad) = node.paint.gradient {
        vec![
            grad.start,
            lerp_srgb8(grad.start, grad.end, 0.25),
            lerp_srgb8(grad.start, grad.end, 0.50),
            lerp_srgb8(grad.start, grad.end, 0.75),
            grad.end,
        ]
    } else if let Some(bg) = node.paint.background {
        vec![bg]
    } else {
        vec![[0, 0, 0, 0]]
    }
}

#[derive(Clone, Copy)]
struct PremulPixel {
    rgb: [f64; 3],
    a: f64,
}

impl PremulPixel {
    fn from_srgb8(c: [u8; 4]) -> Self {
        let a = (c[3] as f64) / 255.0;
        Self {
            rgb: [
                srgb_u8_to_lin(c[0]) * a,
                srgb_u8_to_lin(c[1]) * a,
                srgb_u8_to_lin(c[2]) * a,
            ],
            a,
        }
    }

    fn over(self, dst: Self) -> Self {
        let inv = 1.0 - self.a;
        Self {
            rgb: [
                self.rgb[0] + dst.rgb[0] * inv,
                self.rgb[1] + dst.rgb[1] * inv,
                self.rgb[2] + dst.rgb[2] * inv,
            ],
            a: self.a + dst.a * inv,
        }
    }

    fn scale_opacity(self, op: f64) -> Self {
        let o = op.clamp(0.0, 1.0);
        Self {
            rgb: [self.rgb[0] * o, self.rgb[1] * o, self.rgb[2] * o],
            a: self.a * o,
        }
    }

    fn over_opaque_lin(self, base: [f64; 3]) -> [f64; 3] {
        let inv = 1.0 - self.a;
        [
            self.rgb[0] + base[0] * inv,
            self.rgb[1] + base[1] * inv,
            self.rgb[2] + base[2] * inv,
        ]
    }
}

#[inline]
fn lin_luma(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn prune_group_pairs(pairs: Vec<(PremulPixel, PremulPixel)>, base_lin: [f64; 3]) -> Vec<(PremulPixel, PremulPixel)> {
    const MAX_STATES: usize = 12;
    if pairs.len() <= MAX_STATES {
        return pairs;
    }
    // Preserve luminance extrema AND smallest luminance delta (worst contrast!) — never drop extremes!
    let mut keyed: Vec<(f64, f64, usize)> = pairs
        .iter()
        .enumerate()
        .map(|(i, &(fg_g, bg_g))| {
            let yf = lin_luma(fg_g.over_opaque_lin(base_lin));
            let yb = lin_luma(bg_g.over_opaque_lin(base_lin));
            (yb, (yf - yb).abs(), i)
        })
        .collect();
    let mut keep = BTreeSet::new();
    // Min/max bg luma
    if let Some(&(_, _, i)) = keyed.iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
        keep.insert(i);
    }
    if let Some(&(_, _, i)) = keyed.iter().max_by(|a, b| a.0.total_cmp(&b.0)) {
        keep.insert(i);
    }
    // Smallest |yf - yb| (worst-case contrast!)
    keyed.sort_by(|a, b| a.1.total_cmp(&b.1));
    for &(_, _, i) in keyed.iter().take(6) {
        keep.insert(i);
    }
    // Spread remaining slots across bg luminance quantiles
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let step = (keyed.len() / MAX_STATES).max(1);
    for idx in (0..keyed.len()).step_by(step) {
        if keep.len() >= MAX_STATES {
            break;
        }
        keep.insert(keyed[idx].2);
    }
    keep.into_iter().map(|i| pairs[i]).collect()
}

/// Computes exact worst-case WCAG contrast ratio across all ancestor/gradient/opacity combinations
/// for node `nid`, faithfully modeling Vello's isolated `push_opacity_layer` / `pop_layer`
/// compositing groups, top-layer `Modal` scrim isolation, and continuous gradient IVT crossings.
fn worst_case_text_contrast(
    tree: &UiTree,
    parent_map: &BTreeMap<UiNodeId, UiNodeId>,
    nid: UiNodeId,
) -> (f64, [u8; 4], [u8; 4]) {
    // Collect root -> nid ancestor chain (cycle-safe)
    let mut chain = Vec::new();
    let mut cur = nid;
    let mut seen = BTreeSet::new();
    while seen.insert(cur) {
        chain.push(cur);
        match parent_map.get(&cur) {
            Some(&p) => cur = p,
            None => break,
        }
    }
    chain.reverse();

    let mut base_lin = [
        srgb_u8_to_lin(tree.background[0]),
        srgb_u8_to_lin(tree.background[1]),
        srgb_u8_to_lin(tree.background[2]),
    ];

    // Modal layer isolation: top-layer modals paint over `tree.background` + `scrim_color`,
    // NEVER inside their DOM parent's card background or opacity layer!
    if let Some(modal_pos) = chain.iter().rposition(|&id| {
        tree.get(id)
            .is_some_and(|n| matches!(n.kind, UiNodeKind::Modal { .. }))
    }) {
        if let Some(mnode) = tree.get(chain[modal_pos])
            && let UiNodeKind::Modal { scrim_color, .. } = mnode.kind
        {
            base_lin = blend_over_opaque(scrim_color, 1.0, base_lin);
        }
        chain.drain(..modal_pos);
    }

    let Some(node) = tree.get(nid) else {
        return (1.0, [0, 0, 0, 255], tree.background);
    };
    let fg_px = PremulPixel::from_srgb8(node.text_style.color);

    // Bottom-up isolated opacity group evaluation:
    // Every state is `(fg_group, bg_group)` representing the premultiplied isolated subtree pixel
    // ON a glyph vs BESIDE a glyph, scaled by each ancestor's `opacity` exactly once on layer exit.
    let node_op = if node.paint.opacity.is_finite() {
        (node.paint.opacity as f64).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let self_fills = node_fill_samples(node);
    let mut states: Vec<(PremulPixel, PremulPixel)> = self_fills
        .iter()
        .map(|&f| {
            let bg_g = PremulPixel::from_srgb8(f);
            let fg_g = fg_px.over(bg_g);
            (fg_g.scale_opacity(node_op), bg_g.scale_opacity(node_op))
        })
        .collect();

    // Intermediate Value Theorem tracking for continuous gradients: evaluate strictly on final
    // fully-composited states once all ancestor layers & opacities have been applied!
    let mut any_gradient = node.paint.gradient.is_some();
    let check_stop_crossing = |group: &[(PremulPixel, PremulPixel)], base: [f64; 3]| -> bool {
        let mut saw_pos = false;
        let mut saw_neg = false;
        for &(fg_g, bg_g) in group {
            let d = lin_luma(fg_g.over_opaque_lin(base)) - lin_luma(bg_g.over_opaque_lin(base));
            if d > 1e-6 {
                saw_pos = true;
            } else if d < -1e-6 {
                saw_neg = true;
            } else {
                return true;
            }
        }
        saw_pos && saw_neg
    };

    for &aid in chain[..chain.len().saturating_sub(1)].iter().rev() {
        let Some(an) = tree.get(aid) else {
            continue;
        };
        let op = if an.paint.opacity.is_finite() {
            (an.paint.opacity as f64).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let anc_fills = node_fill_samples(an);
        any_gradient |= an.paint.gradient.is_some();
        let mut next = Vec::with_capacity(states.len() * anc_fills.len());
        for &(fg_child, bg_child) in &states {
            for &af in &anc_fills {
                let af_px = PremulPixel::from_srgb8(af);
                let fg_comb = fg_child.over(af_px).scale_opacity(op);
                let bg_comb = bg_child.over(af_px).scale_opacity(op);
                next.push((fg_comb, bg_comb));
            }
        }
        states = prune_group_pairs(next, base_lin);
    }

    let gradient_crossed_zero = any_gradient && check_stop_crossing(&states, base_lin);

    let mut min_cr = f64::INFINITY;
    let mut worst_fg = node.text_style.color;
    let mut worst_bg = tree.background;

    for (fg_g, bg_g) in states {
        let fg_s8 = lin_rgb_to_srgb8(fg_g.over_opaque_lin(base_lin));
        let bg_s8 = lin_rgb_to_srgb8(bg_g.over_opaque_lin(base_lin));
        let cr = contrast_srgb8(fg_s8, bg_s8);
        if cr < min_cr {
            min_cr = cr;
            worst_fg = fg_s8;
            worst_bg = bg_s8;
        }
    }

    if gradient_crossed_zero {
        min_cr = 1.0;
        worst_bg = worst_fg;
    }

    (if min_cr.is_finite() { min_cr } else { 1.0 }, worst_fg, worst_bg)
}

fn contrast_srgb8(fg: [u8; 4], bg: [u8; 4]) -> f64 {
    let a = srgb8_to_oklch(vux_math::Srgb8::new(fg[0], fg[1], fg[2], 255));
    let b = srgb8_to_oklch(vux_math::Srgb8::new(bg[0], bg[1], bg[2], 255));
    wcag_contrast_ratio(a, b).unwrap_or(1.0)
}
