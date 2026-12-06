//! Real CSS Flexbox & CSS Grid Layout Engine (`taffy` 0.16) paired with real OpenType/HarfRust
//! text shaping & UAX #14 line wrapping (`parley` 0.14).

use std::collections::BTreeMap;

use parley::{
    Alignment, AlignmentOptions, FontContext, FontFamily, FontWeight, Layout, LayoutContext,
    StyleProperty,
};
use serde::{Deserialize, Serialize};
use taffy::prelude::*;
use vux_math::{srgb8_to_oklch, wcag_contrast_ratio};

use crate::scene::{
    AlignMode, Direction, JustifyMode, LayoutStyle, SizeLength, TextAlignMode, TextStyle,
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
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn intersects_strict(&self, other: &Self, eps: f32) -> bool {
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
    pub text_layouts: BTreeMap<UiNodeId, Layout<[u8; 4]>>,
    /// Paint order for normal (non-modal) nodes (back to front).
    pub normal_paint_order: Vec<UiNodeId>,
    /// Open modal roots rendered strictly AFTER normal nodes (eliminating text bleed-through).
    pub modal_roots: Vec<UiNodeId>,
}

impl ComputedLayout {
    /// Returns the topmost interactive node at `(x, y)`, respecting open modal isolation.
    pub fn hit_test_interactive(&self, tree: &UiTree, x: f32, y: f32) -> Option<(UiNodeId, f64)> {
        // When an open modal exists, ONLY nodes inside the topmost open modal can receive clicks.
        if let Some(&modal_root) = self.modal_roots.last() {
            let mut modal_nodes = Vec::new();
            collect_subtree(tree, modal_root, &mut modal_nodes);
            for &nid in modal_nodes.iter().rev() {
                if let (Some(node), Some(rect)) = (tree.get(nid), self.rects.get(&nid))
                    && node.visible
                    && !node.a11y.disabled
                    && node.is_interactive()
                    && rect.contains(x, y)
                {
                    let rel = if rect.w > 1.0 {
                        ((x - rect.x) / rect.w) as f64
                    } else {
                        0.5
                    };
                    return Some((nid, rel.clamp(0.0, 1.0)));
                }
            }
            return None;
        }

        for &nid in self.normal_paint_order.iter().rev() {
            if let (Some(node), Some(rect)) = (tree.get(nid), self.rects.get(&nid))
                && node.visible
                && !node.a11y.disabled
                && node.is_interactive()
                && rect.contains(x, y)
            {
                let rel = if rect.w > 1.0 {
                    ((x - rect.x) / rect.w) as f64
                } else {
                    0.5
                };
                return Some((nid, rel.clamp(0.0, 1.0)));
            }
        }
        None
    }

    /// Runs honest, real geometric & perceptual UX equation audits on the computed Taffy layout:
    /// - Sibling overlap check (zero accidental interactive/leaf overlap)
    /// - WCAG 2.2 AA `>= 24x24px` interactive target sizing
    /// - WCAG 2.1 AA `>= 4.5:1` text-on-background contrast
    /// - Viewport boundary containment
    pub fn audit_ux_equations(&self, tree: &UiTree) -> UxAuditReport {
        let mut violations = Vec::new();

        // 1. Check every visible interactive node for WCAG 2.2 AA >= 24x24px target size & bounds
        for (&nid, rect) in &self.rects {
            let Some(node) = tree.get(nid) else {
                continue;
            };
            if !node.visible {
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
            if rect.x < -1.0
                || rect.y < -1.0
                || rect.x + rect.w > self.viewport_w + 1.5
                || rect.y + rect.h > self.viewport_h + 1.5
            {
                violations.push(UxViolation {
                    kind: UxViolationKind::OutOfViewportBounds,
                    node_id: nid,
                    node_key: node.key.clone(),
                    detail: format!(
                        "Node '{}' rect ({:.1},{:.1},{:.1}x{:.1}) overflows viewport {:.0}x{:.0}",
                        node.key, rect.x, rect.y, rect.w, rect.h, self.viewport_w, self.viewport_h
                    ),
                });
            }

            // 2. WCAG 2.1 AA contrast check for nodes with text
            if node.display_text().is_some_and(|t| !t.trim().is_empty()) {
                let bg = effective_bg_color(tree, nid);
                let fg = node.text_style.color;
                let cr = contrast_srgb8(fg, bg);
                let min_ratio = if node.text_style.font_size >= 18.0 {
                    3.0
                } else {
                    4.5
                };
                if cr < min_ratio {
                    violations.push(UxViolation {
                        kind: UxViolationKind::ContrastBelowWcagAa,
                        node_id: nid,
                        node_key: node.key.clone(),
                        detail: format!(
                            "Node '{}' text contrast {:.2}:1 < {:.1}:1 WCAG AA (fg={:?}, bg={:?})",
                            node.key, cr, min_ratio, fg, bg
                        ),
                    });
                }
            }
        }

        // 3. Sibling overlap check across every container's children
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

        UxAuditReport {
            passed: violations.is_empty(),
            checked_nodes: self.rects.len(),
            violations,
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
        let mut taffy: TaffyTree<UiNodeId> = TaffyTree::new();
        let mut taffy_map: BTreeMap<UiNodeId, taffy::NodeId> = BTreeMap::new();
        let mut normal_paint_order = Vec::new();
        let mut modal_roots = Vec::new();

        // Build normal document tree (excluding open top-layer Modals, laid out centered over viewport)
        let root_taffy = Self::build_taffy_subtree(
            &mut taffy,
            tree,
            tree.root,
            &mut taffy_map,
            &mut normal_paint_order,
            &mut modal_roots,
        );

        let font_cx = &mut self.font_cx;
        let layout_cx = &mut self.layout_cx;

        if let Some(rt) = root_taffy {
            let _ = taffy.compute_layout_with_measure(
                rt,
                Size {
                    width: AvailableSpace::Definite(viewport_w),
                    height: AvailableSpace::Definite(viewport_h),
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
        if let Some(rt) = root_taffy {
            collect_rects(&taffy, rt, 0.0, 0.0, &mut rects);
        }

        // Layout each open top-layer modal independently centered over the viewport
        for &m_id in &modal_roots {
            let mut modal_taffy: TaffyTree<UiNodeId> = TaffyTree::new();
            let mut m_map = BTreeMap::new();
            let mut m_order = Vec::new();
            let mut nested_modals = Vec::new();
            if let Some(m_root) = Self::build_taffy_subtree_force(
                &mut modal_taffy,
                tree,
                m_id,
                &mut m_map,
                &mut m_order,
                &mut nested_modals,
            ) {
                let max_mw = (viewport_w * 0.72).clamp(260.0, 680.0);
                let max_mh = (viewport_h * 0.78).clamp(160.0, 620.0);
                let _ = modal_taffy.compute_layout_with_measure(
                    m_root,
                    Size {
                        width: AvailableSpace::MaxContent,
                        height: AvailableSpace::MaxContent,
                    },
                    |inputs: taffy::LayoutInput, _node_id, node_ctx, _style| {
                        let avail = Size {
                            width: match inputs.available_space.width {
                                AvailableSpace::Definite(v) => AvailableSpace::Definite(v.min(max_mw)),
                                _ => AvailableSpace::Definite(max_mw),
                            },
                            height: match inputs.available_space.height {
                                AvailableSpace::Definite(v) => AvailableSpace::Definite(v.min(max_mh)),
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
                if let Ok(ml) = modal_taffy.layout(m_root) {
                    let ox = ((viewport_w - ml.size.width) * 0.5).max(16.0);
                    let oy = ((viewport_h - ml.size.height) * 0.5).max(16.0);
                    collect_rects(&modal_taffy, m_root, ox, oy, &mut rects);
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
                let pad_x = node.layout.padding[1] + node.layout.padding[3];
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
        Self::build_taffy_subtree_force(taffy, tree, node_id, map, paint_order, modal_roots)
    }

    fn build_taffy_subtree_force(
        taffy: &mut TaffyTree<UiNodeId>,
        tree: &UiTree,
        node_id: UiNodeId,
        map: &mut BTreeMap<UiNodeId, taffy::NodeId>,
        paint_order: &mut Vec<UiNodeId>,
        modal_roots: &mut Vec<UiNodeId>,
    ) -> Option<taffy::NodeId> {
        let node = tree.get(node_id)?;
        if !node.visible {
            return None;
        }
        paint_order.push(node_id);
        let style = to_taffy_style(&node.layout);
        let mut child_ids = Vec::with_capacity(node.children.len());
        for &cid in &node.children {
            if let Some(tid) = Self::build_taffy_subtree(taffy, tree, cid, map, paint_order, modal_roots) {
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

fn to_dim(l: SizeLength) -> Dimension {
    match l {
        SizeLength::Auto => Dimension::auto(),
        SizeLength::Px(px) => Dimension::length(px.max(0.0)),
        SizeLength::Percent(p) => Dimension::percent((p / 100.0).clamp(0.0, 10.0)),
    }
}

fn to_lpa(l: SizeLength) -> LengthPercentageAuto {
    match l {
        SizeLength::Auto => LengthPercentageAuto::auto(),
        SizeLength::Px(px) => LengthPercentageAuto::length(px.max(0.0)),
        SizeLength::Percent(p) => LengthPercentageAuto::percent((p / 100.0).clamp(0.0, 10.0)),
    }
}

fn to_taffy_style(s: &LayoutStyle) -> Style {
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
        flex_grow: s.flex_grow,
        flex_shrink: s.flex_shrink,
        gap: Size {
            width: LengthPercentage::length(s.gap.max(0.0)),
            height: LengthPercentage::length(s.gap.max(0.0)),
        },
        padding: Rect {
            top: LengthPercentage::length(s.padding[0].max(0.0)),
            right: LengthPercentage::length(s.padding[1].max(0.0)),
            bottom: LengthPercentage::length(s.padding[2].max(0.0)),
            left: LengthPercentage::length(s.padding[3].max(0.0)),
        },
        margin: Rect {
            top: LengthPercentageAuto::length(s.margin[0]),
            right: LengthPercentageAuto::length(s.margin[1]),
            bottom: LengthPercentageAuto::length(s.margin[2]),
            left: LengthPercentageAuto::length(s.margin[3]),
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
            let cols = columns.max(1);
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
    let mut builder = layout_cx.ranged_builder(font_cx, text, 1.0, true);
    builder.push_default(StyleProperty::FontFamily(FontFamily::from(
        style.family.as_str(),
    )));
    builder.push_default(StyleProperty::FontSize(style.font_size.clamp(8.0, 144.0)));
    builder.push_default(StyleProperty::FontWeight(FontWeight::new(
        style.weight.clamp(100.0, 900.0),
    )));
    builder.push_default(StyleProperty::LineHeight(parley::LineHeight::FontSizeRelative(
        style.line_height.clamp(1.0, 3.0),
    )));
    builder.push_default(StyleProperty::Brush(style.color));
    let mut layout = builder.build(text);
    let align = match style.align {
        TextAlignMode::Start => Alignment::Start,
        TextAlignMode::Center => Alignment::Center,
        TextAlignMode::End => Alignment::End,
    };
    layout.set_alignment(align, AlignmentOptions::default());
    layout.break_all_lines(max_width);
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
        return Size { width: w, height: h };
    }
    let Some(nid) = node_ctx.copied() else {
        return Size::ZERO;
    };
    let Some(node) = tree.get(nid) else {
        return Size::ZERO;
    };
    let pad_x = node.layout.padding[1] + node.layout.padding[3];
    let pad_y = node.layout.padding[0] + node.layout.padding[2];
    let extra_w = match node.kind {
        UiNodeKind::Checkbox { .. } => 26.0,
        UiNodeKind::Switch { .. } => 46.0,
        _ => 0.0,
    };

    if let Some(txt) = node.display_text() {
        let max_w = if let Some(kw) = known_dims.width {
            Some((kw - pad_x - extra_w).max(16.0))
        } else {
            match available_space.width {
                AvailableSpace::Definite(w) if node.text_style.wrap => {
                    Some((w - pad_x - extra_w).max(16.0))
                }
                AvailableSpace::MinContent => Some(16.0),
                _ => None,
            }
        };
        let shaped = shape_parley_text(txt, &node.text_style, max_w, font_cx, layout_cx);
        let tw = shaped.width().ceil() + extra_w + pad_x;
        let th = shaped.height().ceil().max(node.text_style.font_size * 1.2) + pad_y;
        return Size {
            width: known_dims.width.unwrap_or(tw),
            height: known_dims.height.unwrap_or(th),
        };
    }

    match node.kind {
        UiNodeKind::Slider { .. } => Size {
            width: known_dims.width.unwrap_or(160.0),
            height: known_dims.height.unwrap_or(32.0),
        },
        UiNodeKind::Progress { .. } => Size {
            width: known_dims.width.unwrap_or(160.0),
            height: known_dims.height.unwrap_or(12.0),
        },
        UiNodeKind::Divider => Size {
            width: known_dims.width.unwrap_or(100.0),
            height: known_dims.height.unwrap_or(1.0),
        },
        _ => Size {
            width: known_dims.width.unwrap_or(0.0),
            height: known_dims.height.unwrap_or(0.0),
        },
    }
}

fn collect_rects(
    taffy: &TaffyTree<UiNodeId>,
    tid: taffy::NodeId,
    offset_x: f32,
    offset_y: f32,
    out: &mut BTreeMap<UiNodeId, LayoutRect>,
) {
    let Ok(l) = taffy.layout(tid) else {
        return;
    };
    let x = offset_x + l.location.x;
    let y = offset_y + l.location.y;
    if let Some(&uid) = taffy.get_node_context(tid) {
        out.insert(
            uid,
            LayoutRect {
                x,
                y,
                w: l.size.width,
                h: l.size.height,
            },
        );
    }
    if let Ok(children) = taffy.children(tid) {
        for c in children {
            collect_rects(taffy, c, x, y, out);
        }
    }
}

fn collect_subtree(tree: &UiTree, nid: UiNodeId, out: &mut Vec<UiNodeId>) {
    out.push(nid);
    if let Some(n) = tree.get(nid) {
        for &c in &n.children {
            collect_subtree(tree, c, out);
        }
    }
}

fn effective_bg_color(tree: &UiTree, nid: UiNodeId) -> [u8; 4] {
    if let Some(n) = tree.get(nid)
        && let Some(bg) = n.paint.background
        && bg[3] > 200
    {
        return bg;
    }
    // Walk ancestors for nearest opaque surface background
    let mut cur = nid;
    for _ in 0..32 {
        let parent = tree
            .nodes
            .values()
            .find(|p| p.children.contains(&cur))
            .map(|p| p.id);
        let Some(pid) = parent else {
            break;
        };
        if let Some(pn) = tree.get(pid)
            && let Some(bg) = pn.paint.background
            && bg[3] > 200
        {
            return bg;
        }
        cur = pid;
    }
    tree.background
}

fn contrast_srgb8(fg: [u8; 4], bg: [u8; 4]) -> f64 {
    let a = srgb8_to_oklch(vux_math::Srgb8::new(fg[0], fg[1], fg[2], 255));
    let b = srgb8_to_oklch(vux_math::Srgb8::new(bg[0], bg[1], bg[2], 255));
    wcag_contrast_ratio(a, b).unwrap_or(1.0)
}
