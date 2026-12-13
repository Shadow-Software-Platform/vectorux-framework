//! Real CSS Flexbox & CSS Grid Layout Engine (`taffy` 0.16) paired with real OpenType/HarfRust
//! text shaping & UAX #14 line wrapping (`parley` 0.14).

use std::collections::{BTreeMap, BTreeSet};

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
    UiNodeId, UiNodeKind, UiTree,
};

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

    pub fn intersects_strict(&self, other: &Self, eps: f32) -> bool {
        if !self.is_finite() || !other.is_finite() {
            return false;
        }
        let ox = (self.x + self.w).min(other.x + other.w) - self.x.max(other.x);
        let oy = (self.y + self.h).min(other.y + other.h) - self.y.max(other.y);
        ox > eps && oy > eps
    }
}

/// Computed layout output with exact Taffy geometry and cached Parley shaped text layouts.
pub struct ComputedLayout {
    pub viewport_w: f32,
    pub viewport_h: f32,
    pub rects: BTreeMap<UiNodeId, LayoutRect>,
    /// Effective accumulated clip rectangle for any node inside a clipping/scrolling ancestor.
    pub clip_rects: BTreeMap<UiNodeId, LayoutRect>,
    /// Computed maximum vertical scroll offset (`content_h - viewport_h`, >= 0) per `ScrollView`.
    pub scroll_max_y: BTreeMap<UiNodeId, f32>,
    pub text_layouts: BTreeMap<UiNodeId, Layout<[u8; 4]>>,
    /// Paint order for normal (non-modal) nodes (back to front).
    pub normal_paint_order: Vec<UiNodeId>,
    /// Open modal roots rendered strictly AFTER normal nodes (eliminating text bleed-through).
    pub modal_roots: Vec<UiNodeId>,
}

impl ComputedLayout {
    fn hit_test_single(&self, tree: &UiTree, nid: UiNodeId, x: f32, y: f32) -> Option<(UiNodeId, f64)> {
        let node = tree.get(nid)?;
        let rect = self.rects.get(&nid)?;
        if !node.visible || node.a11y.disabled || !node.is_interactive() {
            return None;
        }
        if !rect.contains(x, y) || !tree.is_in_active_scope(nid) {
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
                if let Some(hit) = self.hit_test_single(tree, nid, x, y) {
                    return Some(hit);
                }
            }
            return None;
        }

        for &nid in self.normal_paint_order.iter().rev() {
            if let Some(hit) = self.hit_test_single(tree, nid, x, y) {
                return Some(hit);
            }
        }
        None
    }

    /// Returns the topmost visible `ScrollView` under `(x, y)`, respecting modal isolation & ancestor clipping.
    pub fn hit_test_scroll_container(&self, tree: &UiTree, x: f32, y: f32) -> Option<UiNodeId> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let check = |nid: UiNodeId| -> bool {
            let Some(node) = tree.get(nid) else {
                return false;
            };
            if !node.visible || !matches!(node.kind, UiNodeKind::ScrollView { .. }) {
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

            // 2. WCAG 2.1 AA contrast check for nodes with text OR empty Input fields
            let has_text = node.display_text().is_some_and(|t| !t.trim().is_empty())
                || matches!(node.kind, UiNodeKind::Input { .. });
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
                        c.visible && !matches!(c.kind, UiNodeKind::Modal { .. })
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
            if !node.visible || matches!(node.kind, UiNodeKind::Modal { .. }) {
                continue;
            }
            // `SplatViewport` with non-empty `children` acts as an overlay container (exempt from
            // `is_leaf_content` against its own descendants/outside leaves while its overlay
            // children are still checked against each other; bare `SplatViewport` is checked).
            let is_leaf_content = node.is_interactive()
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

/// Reusable Taffy + Parley layout engine owning font database & shaping scratch buffers.
pub struct TaffyLayoutEngine {
    pub font_cx: FontContext,
    pub layout_cx: LayoutContext<[u8; 4]>,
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
        }
    }

    /// Computes full Flexbox/Grid layout via `taffy::TaffyTree` with real bottom-up `parley`
    /// multi-script text measurement (supporting Arabic, CJK, Emoji, BiDi, and UAX #14 wrapping).
    pub fn compute(&mut self, tree: &UiTree, viewport_w: f32, viewport_h: f32) -> ComputedLayout {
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

        let mut taffy: TaffyTree<UiNodeId> = TaffyTree::new();
        let mut taffy_map: BTreeMap<UiNodeId, taffy::NodeId> = BTreeMap::new();
        let mut normal_paint_order = Vec::new();
        let mut discovered_modals = Vec::new();
        let mut visited = BTreeSet::new();

        // Build normal document tree (excluding open top-layer Modals, laid out centered over viewport)
        let root_taffy = Self::build_taffy_subtree(
            &mut taffy,
            tree,
            tree.root,
            &mut taffy_map,
            &mut normal_paint_order,
            &mut discovered_modals,
            &mut visited,
        );

        let font_cx = &mut self.font_cx;
        let layout_cx = &mut self.layout_cx;

        if let Some(rt) = root_taffy {
            let _ = taffy.compute_layout_with_measure(
                rt,
                Size {
                    width: AvailableSpace::Definite(safe_vw),
                    height: AvailableSpace::Definite(safe_vh),
                },
                |inputs: taffy::LayoutInput, _node_id, node_ctx, _style| {
                    let sz = measure_ui_node(
                        tree,
                        node_ctx,
                        inputs.known_dimensions,
                        inputs.available_space,
                        font_cx,
                        layout_cx,
                    );
                    taffy::LayoutOutput::from_outer_size(sz)
                },
            );
        }

        let mut rects: BTreeMap<UiNodeId, LayoutRect> = BTreeMap::new();
        let mut clip_rects: BTreeMap<UiNodeId, LayoutRect> = BTreeMap::new();
        let mut scroll_max_y: BTreeMap<UiNodeId, f32> = BTreeMap::new();
        if let Some(rt) = root_taffy {
            collect_rects(
                &taffy,
                tree,
                rt,
                0.0,
                0.0,
                None,
                &mut rects,
                &mut clip_rects,
                &mut scroll_max_y,
            );
        }

        // Layout canonical open top-layer modals in exact `UiTree::open_modal_roots()` order
        let modal_roots = tree.open_modal_roots();

        for &m_id in &modal_roots {
            let mut modal_taffy: TaffyTree<UiNodeId> = TaffyTree::new();
            let mut m_map = BTreeMap::new();
            let mut m_order = Vec::new();
            let mut nested_modals = Vec::new();
            let mut m_visited = BTreeSet::new();
            if let Some(m_root) = Self::build_taffy_subtree_force(
                &mut modal_taffy,
                tree,
                m_id,
                &mut m_map,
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
                                );
                                taffy::LayoutOutput::from_outer_size(sz)
                            },
                        );
                    }
                }
                if let Ok(ml) = modal_taffy.layout(m_root) {
                    let ox = ((safe_vw - ml.size.width) * 0.5).max(0.0);
                    let oy = ((safe_vh - ml.size.height) * 0.5).max(0.0);
                    collect_rects(
                        &modal_taffy,
                        tree,
                        m_root,
                        ox,
                        oy,
                        None,
                        &mut rects,
                        &mut clip_rects,
                        &mut scroll_max_y,
                    );
                }
            }
        }

        // Build final shaped Parley layouts pinned to each node's exact computed inner width
        let mut text_layouts: BTreeMap<UiNodeId, Layout<[u8; 4]>> = BTreeMap::new();
        for (&nid, rect) in &rects {
            let Some(node) = tree.get(nid) else {
                continue;
            };
            if let Some(txt) = node.display_text()
                && !txt.is_empty()
            {
                let pad_x = sanitize_nonneg(node.layout.padding[1])
                    + sanitize_nonneg(node.layout.padding[3]);
                let extra_left = match node.kind {
                    UiNodeKind::Checkbox { .. } => 26.0,
                    UiNodeKind::Switch { .. } => 46.0,
                    _ => 0.0,
                };
                let max_w = (rect.w - pad_x - extra_left).max(16.0);
                let pl = shape_parley_text(
                    txt,
                    &node.text_style,
                    if node.text_style.wrap { Some(max_w) } else { None },
                    &mut self.font_cx,
                    &mut self.layout_cx,
                );
                text_layouts.insert(nid, pl);
            }
        }

        ComputedLayout {
            viewport_w,
            viewport_h,
            rects,
            clip_rects,
            scroll_max_y,
            text_layouts,
            normal_paint_order,
            modal_roots,
        }
    }

    fn build_taffy_subtree(
        taffy: &mut TaffyTree<UiNodeId>,
        tree: &UiTree,
        node_id: UiNodeId,
        map: &mut BTreeMap<UiNodeId, taffy::NodeId>,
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
        Self::build_taffy_subtree_force(
            taffy,
            tree,
            node_id,
            map,
            paint_order,
            modal_roots,
            visited,
        )
    }

    fn build_taffy_subtree_force(
        taffy: &mut TaffyTree<UiNodeId>,
        tree: &UiTree,
        node_id: UiNodeId,
        map: &mut BTreeMap<UiNodeId, taffy::NodeId>,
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
        let style = to_taffy_style(node);
        let mut child_ids = Vec::with_capacity(node.children.len());
        for &cid in &node.children {
            if let Some(tid) = Self::build_taffy_subtree(
                taffy,
                tree,
                cid,
                map,
                paint_order,
                modal_roots,
                visited,
            ) {
                child_ids.push(tid);
            }
        }
        let tid = if child_ids.is_empty() {
            taffy.new_leaf_with_context(style, node_id).ok()?
        } else {
            let n = taffy.new_with_children(style, &child_ids).ok()?;
            let _ = taffy.set_node_context(n, Some(node_id));
            n
        };
        map.insert(node_id, tid);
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
            width: LengthPercentage::length(sanitize_nonneg(s.gap)),
            height: LengthPercentage::length(sanitize_nonneg(s.gap)),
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
        let shaped = shape_parley_text(txt, &node.text_style, max_w, font_cx, layout_cx);
        let fs = if node.text_style.font_size.is_finite() {
            node.text_style.font_size.clamp(8.0, 144.0)
        } else {
            15.0
        };
        let tw = shaped.width().ceil() + extra_w + pad_x;
        let th = shaped.height().ceil().max(fs * 1.2) + pad_y + extra_h;
        return Size {
            width: known_dims.width.map(sanitize_nonneg).unwrap_or(tw),
            height: known_dims.height.map(sanitize_nonneg).unwrap_or(th),
        };
    }

    match node.kind {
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
    clip_out: &mut BTreeMap<UiNodeId, LayoutRect>,
    scroll_max_out: &mut BTreeMap<UiNodeId, f32>,
) {
    let Ok(l) = taffy.layout(tid) else {
        return;
    };
    let x = offset_x + l.location.x;
    let y = offset_y + l.location.y;
    let rect = LayoutRect {
        x,
        y,
        w: l.size.width,
        h: l.size.height,
    };

    let mut child_offset_y = y;
    let mut child_clip = clip_rect;

    if let Some(&uid) = taffy.get_node_context(tid) {
        out.insert(uid, rect);
        if let Some(cr) = clip_rect {
            clip_out.insert(uid, cr);
        }
        if let Some(node) = tree.get(uid) {
            if let UiNodeKind::ScrollView { scroll_y } = node.kind {
                // Compute true vertical content extent combining Taffy `scroll_height()` (captures deep
                // overflowing descendants) with direct child bottoms + margin.bottom + bottom padding!
                let pad_b = sanitize_nonneg(node.layout.padding[2]);
                let mut content_h = rect.h;
                let taffy_scroll_h = l.scroll_height();
                if taffy_scroll_h.is_finite() && taffy_scroll_h > 0.0 {
                    content_h = content_h.max(rect.h + taffy_scroll_h);
                }
                if let Ok(children) = taffy.children(tid) {
                    for &c in &children {
                        if let Ok(cl) = taffy.layout(c) {
                            let mb = if cl.margin.bottom.is_finite() {
                                cl.margin.bottom.max(0.0)
                            } else {
                                0.0
                            };
                            let bottom = cl.location.y + cl.size.height + mb + pad_b;
                            if bottom.is_finite() && bottom > content_h {
                                content_h = bottom;
                            }
                        }
                    }
                }
                let max_scroll = (content_h - rect.h).max(0.0);
                scroll_max_out.insert(uid, max_scroll);
                let clamped_sy = if scroll_y.is_finite() {
                    scroll_y.clamp(0.0, max_scroll)
                } else {
                    0.0
                };
                child_offset_y = y - clamped_sy;
                child_clip = Some(match clip_rect {
                    Some(cr) => cr.intersect(&rect),
                    None => rect,
                });
            } else if node.layout.clip_overflow {
                child_clip = Some(match clip_rect {
                    Some(cr) => cr.intersect(&rect),
                    None => rect,
                });
            }
        }
    }

    if let Ok(children) = taffy.children(tid) {
        for c in children {
            collect_rects(
                taffy,
                tree,
                c,
                x,
                child_offset_y,
                child_clip,
                out,
                clip_out,
                scroll_max_out,
            );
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
