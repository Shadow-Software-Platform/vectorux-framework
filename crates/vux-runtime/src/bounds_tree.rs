//! Deterministic 2D R-Tree `BoundsTree` Draw-Call Batcher (`VUX-SPEC-14` §5.1.5).
//!
//! Groups non-overlapping sibling draw primitives (fills, borders, text runs, vector icons) into
//! minimum painter-order batches while strictly preserving exact back-to-front painter order for
//! EVERY pair of intersecting bounding boxes (`0` visual regressions, `0 B` hardware Z-buffer).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::layout::LayoutRect;
use crate::scene::UiNodeId;

/// Maximum entries per R-tree node before deterministic split.
const RTREE_MAX_FANOUT: usize = 8;
/// Strict overlap epsilon in logical pixels (touching edges do not invert painter order).
const OVERLAP_EPS: f32 = 1e-3;

/// Categorical draw-call bucket compatible with batched GPU/CPU vector passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DrawBatchKind {
    FillRect,
    BorderStroke,
    TextRun,
    VectorIcon,
    SplatQuad,
    CustomPath,
}

/// Atomic 2D draw primitive submitted in source painter order (`draw_index`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DrawCallItem {
    pub draw_index: usize,
    pub node_id: UiNodeId,
    pub kind: DrawBatchKind,
    pub style_key: u64,
    pub bounds: LayoutRect,
}

/// Batched draw group sharing identical `(order_layer, kind, style_key)` with `0` internal
/// overlap inversions relative to source painter order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawBatch {
    pub order_layer: u32,
    pub kind: DrawBatchKind,
    pub style_key: u64,
    pub items: Vec<DrawCallItem>,
    pub merged_bounds: LayoutRect,
}

/// Empirical draw-call batching telemetry (`z_buffer_bytes` is structurally `0`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct BoundsTreeStats {
    pub raw_draws: usize,
    pub visible_draws: usize,
    pub merged_batches: usize,
    pub culled_draws: usize,
    pub max_order_layer: u32,
    pub batch_reduction_ratio: f64,
    /// Structurally constant `0` (strict painter-order batching, zero Z-buffer).
    pub z_buffer_bytes: usize,
}

#[derive(Debug, Clone, Copy)]
struct LeafEntry {
    bounds: LayoutRect,
    order: u32,
}

#[derive(Debug, Clone)]
enum RTreeNodeKind {
    Leaf(Vec<LeafEntry>),
    Internal(Vec<usize>),
}

#[derive(Debug, Clone)]
struct RTreeNode {
    bounds: LayoutRect,
    max_order: u32,
    kind: RTreeNodeKind,
}

#[inline]
fn rects_overlap(a: LayoutRect, b: LayoutRect) -> bool {
    a.intersects_strict(&b, OVERLAP_EPS)
}

#[inline]
fn rect_area(r: LayoutRect) -> f32 {
    if r.w > 0.0 && r.h > 0.0 {
        r.w * r.h
    } else {
        0.0
    }
}

/// Deterministic 2D R-Tree painter-order interval structure (`VUX-SPEC-14` §5.1.5).
#[derive(Debug, Clone, Default)]
pub struct BoundsTree {
    nodes: Vec<RTreeNode>,
    root: Option<usize>,
    len: usize,
    max_order: u32,
}

impl BoundsTree {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.root = None;
        self.len = 0;
        self.max_order = 0;
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn max_order(&self) -> u32 {
        self.max_order
    }

    /// Inserts `bounds` and returns the smallest non-negative painter `order_layer` strictly
    /// greater than the `order_layer` of every previously inserted overlapping rectangle!
    pub fn insert(&mut self, bounds: LayoutRect) -> u32 {
        let mut max_intersecting: Option<u32> = None;
        if let Some(root_idx) = self.root {
            self.query_max_order(root_idx, bounds, &mut max_intersecting);
        }
        let order = match max_intersecting {
            Some(prev) => prev.saturating_add(1),
            None => 0,
        };
        let entry = LeafEntry { bounds, order };
        match self.root {
            None => {
                self.nodes.push(RTreeNode {
                    bounds,
                    max_order: order,
                    kind: RTreeNodeKind::Leaf(vec![entry]),
                });
                self.root = Some(0);
            }
            Some(root_idx) => {
                if let Some(split_sibling) = self.insert_recursive(root_idx, entry) {
                    let b0 = self.nodes[root_idx].bounds;
                    let b1 = self.nodes[split_sibling].bounds;
                    let m0 = self.nodes[root_idx].max_order;
                    let m1 = self.nodes[split_sibling].max_order;
                    let new_root = self.nodes.len();
                    self.nodes.push(RTreeNode {
                        bounds: b0.union(&b1),
                        max_order: m0.max(m1),
                        kind: RTreeNodeKind::Internal(vec![root_idx, split_sibling]),
                    });
                    self.root = Some(new_root);
                }
            }
        }
        self.len += 1;
        if order > self.max_order {
            self.max_order = order;
        }
        order
    }

    fn query_max_order(&self, node_idx: usize, query: LayoutRect, best: &mut Option<u32>) {
        let node = &self.nodes[node_idx];
        if !rects_overlap(node.bounds, query) {
            return;
        }
        if let Some(cur_best) = *best
            && node.max_order <= cur_best
        {
            return;
        }
        match &node.kind {
            RTreeNodeKind::Leaf(entries) => {
                for e in entries {
                    if let Some(cur_best) = *best
                        && e.order <= cur_best
                    {
                        continue;
                    }
                    if rects_overlap(e.bounds, query) {
                        *best = Some(e.order);
                    }
                }
            }
            RTreeNodeKind::Internal(children) => {
                for &child_idx in children {
                    self.query_max_order(child_idx, query, best);
                }
            }
        }
    }

    fn insert_recursive(&mut self, node_idx: usize, entry: LeafEntry) -> Option<usize> {
        let is_leaf = matches!(self.nodes[node_idx].kind, RTreeNodeKind::Leaf(_));
        if is_leaf {
            if let RTreeNodeKind::Leaf(ref mut entries) = self.nodes[node_idx].kind {
                entries.push(entry);
            }
            self.recompute_node_meta(node_idx);
            let needs_split = match &self.nodes[node_idx].kind {
                RTreeNodeKind::Leaf(e) => e.len() > RTREE_MAX_FANOUT,
                _ => false,
            };
            if needs_split {
                return Some(self.split_leaf(node_idx));
            }
            return None;
        }

        // Choose child requiring minimal bounding-box enlargement (tie-break by smaller area).
        let chosen_child = match &self.nodes[node_idx].kind {
            RTreeNodeKind::Internal(children) => {
                let mut best_child = children[0];
                let mut best_enlargement = f32::INFINITY;
                let mut best_area = f32::INFINITY;
                for &cid in children {
                    let cb = self.nodes[cid].bounds;
                    let base_a = rect_area(cb);
                    let enlarged_a = rect_area(cb.union(&entry.bounds));
                    let delta = enlarged_a - base_a;
                    if delta < best_enlargement - 1e-4
                        || ((delta - best_enlargement).abs() <= 1e-4 && base_a < best_area)
                    {
                        best_enlargement = delta;
                        best_area = base_a;
                        best_child = cid;
                    }
                }
                best_child
            }
            _ => unreachable!(),
        };

        let split_opt = self.insert_recursive(chosen_child, entry);
        if let Some(new_child) = split_opt
            && let RTreeNodeKind::Internal(ref mut children) = self.nodes[node_idx].kind
        {
            children.push(new_child);
        }
        self.recompute_node_meta(node_idx);
        let needs_split = match &self.nodes[node_idx].kind {
            RTreeNodeKind::Internal(c) => c.len() > RTREE_MAX_FANOUT,
            _ => false,
        };
        if needs_split {
            return Some(self.split_internal(node_idx));
        }
        None
    }

    fn recompute_node_meta(&mut self, node_idx: usize) {
        let (bounds, max_order) = match &self.nodes[node_idx].kind {
            RTreeNodeKind::Leaf(entries) => {
                let mut b = entries[0].bounds;
                let mut m = entries[0].order;
                for e in &entries[1..] {
                    b = b.union(&e.bounds);
                    if e.order > m {
                        m = e.order;
                    }
                }
                (b, m)
            }
            RTreeNodeKind::Internal(children) => {
                let mut b = self.nodes[children[0]].bounds;
                let mut m = self.nodes[children[0]].max_order;
                for &cid in &children[1..] {
                    b = b.union(&self.nodes[cid].bounds);
                    if self.nodes[cid].max_order > m {
                        m = self.nodes[cid].max_order;
                    }
                }
                (b, m)
            }
        };
        self.nodes[node_idx].bounds = bounds;
        self.nodes[node_idx].max_order = max_order;
    }

    fn split_leaf(&mut self, node_idx: usize) -> usize {
        let mut entries = match &mut self.nodes[node_idx].kind {
            RTreeNodeKind::Leaf(e) => core::mem::take(e),
            _ => unreachable!(),
        };
        let node_b = self.nodes[node_idx].bounds;
        // Deterministic spatial median split along longest axis
        if node_b.w >= node_b.h {
            entries.sort_by(|a, b| {
                (a.bounds.x + a.bounds.w * 0.5).total_cmp(&(b.bounds.x + b.bounds.w * 0.5))
            });
        } else {
            entries.sort_by(|a, b| {
                (a.bounds.y + a.bounds.h * 0.5).total_cmp(&(b.bounds.y + b.bounds.h * 0.5))
            });
        }
        let mid = entries.len() / 2;
        let right = entries.split_off(mid);
        self.nodes[node_idx].kind = RTreeNodeKind::Leaf(entries);
        self.recompute_node_meta(node_idx);

        let right_idx = self.nodes.len();
        self.nodes.push(RTreeNode {
            bounds: LayoutRect::default(),
            max_order: 0,
            kind: RTreeNodeKind::Leaf(right),
        });
        self.recompute_node_meta(right_idx);
        right_idx
    }

    fn split_internal(&mut self, node_idx: usize) -> usize {
        let mut children = match &mut self.nodes[node_idx].kind {
            RTreeNodeKind::Internal(c) => core::mem::take(c),
            _ => unreachable!(),
        };
        let node_b = self.nodes[node_idx].bounds;
        let split_x = node_b.w >= node_b.h;
        children.sort_by(|&a, &b| {
            let ba = self.nodes[a].bounds;
            let bb = self.nodes[b].bounds;
            if split_x {
                (ba.x + ba.w * 0.5).total_cmp(&(bb.x + bb.w * 0.5))
            } else {
                (ba.y + ba.h * 0.5).total_cmp(&(bb.y + bb.h * 0.5))
            }
        });
        let mid = children.len() / 2;
        let right = children.split_off(mid);
        self.nodes[node_idx].kind = RTreeNodeKind::Internal(children);
        self.recompute_node_meta(node_idx);

        let right_idx = self.nodes.len();
        self.nodes.push(RTreeNode {
            bounds: LayoutRect::default(),
            max_order: 0,
            kind: RTreeNodeKind::Internal(right),
        });
        self.recompute_node_meta(right_idx);
        right_idx
    }
}

/// Batches `items` into minimum painter-order [`DrawBatch`] groups using [`BoundsTree`], optionally
/// viewport-culling items strictly outside `viewport` (`0 B` Z-buffer, `0` order inversions).
pub fn batch_draw_calls(
    items: &[DrawCallItem],
    viewport: Option<LayoutRect>,
) -> (Vec<DrawBatch>, BoundsTreeStats) {
    let mut tree = BoundsTree::new();
    let mut grouped: BTreeMap<(u32, DrawBatchKind, u64), Vec<DrawCallItem>> = BTreeMap::new();
    let mut culled = 0usize;
    let mut visible = 0usize;

    for &item in items {
        if !item.bounds.is_finite() || item.bounds.w <= 0.0 || item.bounds.h <= 0.0 {
            culled += 1;
            continue;
        }
        if let Some(vp) = viewport
            && !rects_overlap(item.bounds, vp)
        {
            culled += 1;
            continue;
        }
        visible += 1;
        let order_layer = tree.insert(item.bounds);
        grouped
            .entry((order_layer, item.kind, item.style_key))
            .or_default()
            .push(item);
    }

    let mut batches = Vec::with_capacity(grouped.len());
    for ((order_layer, kind, style_key), bucket) in grouped {
        let mut merged_bounds = bucket[0].bounds;
        for it in &bucket[1..] {
            merged_bounds = merged_bounds.union(&it.bounds);
        }
        batches.push(DrawBatch {
            order_layer,
            kind,
            style_key,
            items: bucket,
            merged_bounds,
        });
    }

    let ratio = if !batches.is_empty() {
        (visible as f64) / (batches.len() as f64)
    } else {
        1.0
    };
    let stats = BoundsTreeStats {
        raw_draws: items.len(),
        visible_draws: visible,
        merged_batches: batches.len(),
        culled_draws: culled,
        max_order_layer: tree.max_order(),
        batch_reduction_ratio: ratio,
        z_buffer_bytes: 0,
    };
    (batches, stats)
}

/// Brute-force $O(N^2)$ pairwise overlap verification oracle proving that EVERY pair of
/// overlapping draw calls in `raw` preserves exact relative back-to-front painter order in
/// `batches`. Returns `Ok(checked_overlapping_pairs)` or `Err(violation_detail)`.
pub fn verify_against_overlap_oracle(
    raw: &[DrawCallItem],
    batches: &[DrawBatch],
) -> Result<usize, String> {
    let mut emitted_pos: BTreeMap<usize, usize> = BTreeMap::new();
    let mut flat_idx = 0usize;
    for batch in batches {
        for item in &batch.items {
            if emitted_pos.insert(item.draw_index, flat_idx).is_some() {
                return Err(format!("duplicate draw_index {} in batches", item.draw_index));
            }
            flat_idx += 1;
        }
    }

    let mut overlapping_pairs = 0usize;
    for (i, item_i) in raw.iter().enumerate() {
        let Some(&pos_i) = emitted_pos.get(&item_i.draw_index) else {
            continue;
        };
        for item_j in &raw[(i + 1)..] {
            let Some(&pos_j) = emitted_pos.get(&item_j.draw_index) else {
                continue;
            };
            if rects_overlap(item_i.bounds, item_j.bounds) {
                overlapping_pairs += 1;
                if pos_i >= pos_j {
                    return Err(format!(
                        "painter order inversion: draw {} emitted at {} >= overlapping draw {} emitted at {}",
                        item_i.draw_index, pos_i, item_j.draw_index, pos_j
                    ));
                }
            }
        }
    }
    Ok(overlapping_pairs)
}
