//! Multiplayer Property-LWW State, Fractional Indexing, Structural Tombstones,
//! Ancestor Cycle Rejection & Per-User Inverse-Delta Undo (`VUX-SPEC-12` P5.1, `R-11`).
//!
//! Guarantees Strong Eventual Consistency (SEC):
//! - Any permutation of concurrent `SyncOp` delivery across clients converges to the
//!   exact same validated `VuxScreenGraph` v2 canonical JSON & SHA-256 hash.
//! - Direct cyclic reparenting (`A -> B -> A` or `A -> A`) is immediately rejected with
//!   `ERR_ANCESTOR_CYCLE` and `0` mutations; concurrent conflicting reparents are broken
//!   deterministically by `(stamp, node_id)` order so replicas never diverge or cycle.
//! - Per-user inverse-delta undo (`undo_actor`) reverts ONLY that actor's prior mutations
//!   without ever deleting or reverting collaborator nodes.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use vux_math::{
    Camera3D, ConformanceTier, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, Transform3D,
    Vec3, Viewport,
};
use vux_render::screen_sor::{
    BuilderMode, LayoutRule, SCREEN_SOR_SCHEMA_VERSION, ScreenNode, StateMachineSpec,
    VuxScreenGraph, fractional_index_between,
};

use crate::PlatformError;
use crate::project_store::sha256_hex;

/// Hybrid Logical Clock timestamp with deterministic `(ts_ms, counter, actor_id)` total ordering.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct HlcStamp {
    pub ts_ms: u64,
    pub counter: u32,
    pub actor_id: String,
}

impl HlcStamp {
    pub fn new(ts_ms: u64, counter: u32, actor_id: impl Into<String>) -> Self {
        Self {
            ts_ms,
            counter,
            actor_id: actor_id.into(),
        }
    }

    pub fn zero() -> Self {
        Self {
            ts_ms: 0,
            counter: 0,
            actor_id: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LwwRegister<T> {
    pub value: T,
    pub stamp: HlcStamp,
}

impl<T> LwwRegister<T> {
    pub fn new(value: T, stamp: HlcStamp) -> Self {
        Self { value, stamp }
    }

    /// Updates the register strictly when `incoming_stamp > self.stamp`.
    /// Returns `true` if the value changed.
    pub fn merge(&mut self, incoming: T, incoming_stamp: HlcStamp) -> bool {
        if incoming_stamp > self.stamp {
            self.value = incoming;
            self.stamp = incoming_stamp;
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropField {
    Label,
    X,
    Y,
    W,
    H,
    FillHex,
    OrderKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "val", rename_all = "snake_case")]
pub enum PropValue {
    Text(String),
    Int(i64),
}

/// Atomic multiplayer operation applied to `LwwDocument`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SyncOp {
    CreateNode {
        op_id: String,
        node_id: String,
        parent_id: Option<String>,
        order_key: String,
        label: String,
        x: i64,
        y: i64,
        w: i64,
        h: i64,
        fill_hex: String,
        stamp: HlcStamp,
    },
    SetProp {
        op_id: String,
        node_id: String,
        field: PropField,
        value: PropValue,
        stamp: HlcStamp,
    },
    ReparentNode {
        op_id: String,
        node_id: String,
        new_parent_id: Option<String>,
        new_order_key: String,
        stamp: HlcStamp,
    },
    DeleteNode {
        op_id: String,
        node_id: String,
        stamp: HlcStamp,
    },
    RestoreNode {
        op_id: String,
        node_id: String,
        stamp: HlcStamp,
    },
}

impl SyncOp {
    pub fn op_id(&self) -> &str {
        match self {
            Self::CreateNode { op_id, .. }
            | Self::SetProp { op_id, .. }
            | Self::ReparentNode { op_id, .. }
            | Self::DeleteNode { op_id, .. }
            | Self::RestoreNode { op_id, .. } => op_id,
        }
    }

    pub fn stamp(&self) -> &HlcStamp {
        match self {
            Self::CreateNode { stamp, .. }
            | Self::SetProp { stamp, .. }
            | Self::ReparentNode { stamp, .. }
            | Self::DeleteNode { stamp, .. }
            | Self::RestoreNode { stamp, .. } => stamp,
        }
    }
}

/// Per-node LWW state including fractional sibling order and structural deletion tombstone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LwwNodeRecord {
    pub node_id: String,
    pub parent_id: LwwRegister<Option<String>>,
    pub order_key: LwwRegister<String>,
    pub label: LwwRegister<String>,
    pub x: LwwRegister<i64>,
    pub y: LwwRegister<i64>,
    pub w: LwwRegister<i64>,
    pub h: LwwRegister<i64>,
    pub fill_hex: LwwRegister<String>,
    pub deleted: LwwRegister<bool>,
}

#[derive(Debug, Clone)]
enum UndoAction {
    DeleteCreatedNode {
        node_id: String,
    },
    RestoreProp {
        node_id: String,
        field: PropField,
        previous: PropValue,
    },
    RestoreParent {
        node_id: String,
        previous_parent: Option<String>,
        previous_order_key: String,
    },
    RestoreDeleted {
        node_id: String,
        was_deleted: bool,
    },
}

/// Convergent multiplayer document projecting deterministically to `VuxScreenGraph` v2.
#[derive(Debug, Clone, Default)]
pub struct LwwDocument {
    nodes: BTreeMap<String, LwwNodeRecord>,
    seen_ops: BTreeSet<String>,
    actor_undo: BTreeMap<String, Vec<UndoAction>>,
    undo_counter: u64,
}

impl LwwDocument {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn live_node_count(&self) -> usize {
        self.nodes.values().filter(|n| !n.deleted.value).count()
    }

    pub fn get_node(&self, node_id: &str) -> Option<&LwwNodeRecord> {
        self.nodes.get(node_id)
    }

    /// Generates a deterministic fractional index strictly between `before` and `after`.
    pub fn fractional_key_between(before: Option<&str>, after: Option<&str>) -> String {
        fractional_index_between(before, after)
    }

    /// Returns `true` iff `candidate_ancestor` is an ancestor of `node_id` (or equal to it)
    /// under the current effective acyclic parent map.
    pub fn is_ancestor(&self, candidate_ancestor: &str, node_id: &str) -> bool {
        if candidate_ancestor == node_id {
            return true;
        }
        let eff = self.effective_parent_map();
        let mut cur = node_id;
        let mut hops = 0usize;
        let max_hops = self.nodes.len() + 1;
        while let Some(Some(parent)) = eff.get(cur) {
            if parent == candidate_ancestor {
                return true;
            }
            cur = parent.as_str();
            hops += 1;
            if hops > max_hops {
                break;
            }
        }
        false
    }

    /// Applies one `SyncOp` with idempotency, cycle rejection, LWW convergence, and per-user undo capture.
    ///
    /// Returns `Ok(true)` if the op was newly observed and applied, `Ok(false)` if deduplicated.
    pub fn apply_op(&mut self, op: &SyncOp) -> Result<bool, PlatformError> {
        self.apply_op_internal(op, true)
    }

    fn apply_op_internal(
        &mut self,
        op: &SyncOp,
        record_undo: bool,
    ) -> Result<bool, PlatformError> {
        if self.seen_ops.contains(op.op_id()) {
            return Ok(false);
        }

        match op {
            SyncOp::CreateNode {
                op_id,
                node_id,
                parent_id,
                order_key,
                label,
                x,
                y,
                w,
                h,
                fill_hex,
                stamp,
            } => {
                if node_id.is_empty() || !is_safe_node_id(node_id) {
                    return Err(PlatformError::InvalidFormat(format!(
                        "invalid node_id '{node_id}'"
                    )));
                }
                if let Some(pid) = parent_id
                    && pid == node_id
                {
                    return Err(PlatformError::InvalidFormat(format!(
                        "ERR_ANCESTOR_CYCLE: node '{node_id}' cannot parent itself"
                    )));
                }
                let sanitized_order = sanitize_order_key(order_key);
                if let Some(existing) = self.nodes.get_mut(node_id) {
                    existing
                        .parent_id
                        .merge(parent_id.clone(), stamp.clone());
                    existing.order_key.merge(sanitized_order, stamp.clone());
                    existing.label.merge(label.clone(), stamp.clone());
                    existing.x.merge(*x, stamp.clone());
                    existing.y.merge(*y, stamp.clone());
                    existing.w.merge((*w).max(1), stamp.clone());
                    existing.h.merge((*h).max(1), stamp.clone());
                    existing.fill_hex.merge(fill_hex.clone(), stamp.clone());
                    existing.deleted.merge(false, stamp.clone());
                } else {
                    self.nodes.insert(
                        node_id.clone(),
                        LwwNodeRecord {
                            node_id: node_id.clone(),
                            parent_id: LwwRegister::new(parent_id.clone(), stamp.clone()),
                            order_key: LwwRegister::new(sanitized_order, stamp.clone()),
                            label: LwwRegister::new(label.clone(), stamp.clone()),
                            x: LwwRegister::new(*x, stamp.clone()),
                            y: LwwRegister::new(*y, stamp.clone()),
                            w: LwwRegister::new((*w).max(1), stamp.clone()),
                            h: LwwRegister::new((*h).max(1), stamp.clone()),
                            fill_hex: LwwRegister::new(fill_hex.clone(), stamp.clone()),
                            deleted: LwwRegister::new(false, stamp.clone()),
                        },
                    );
                    if record_undo {
                        self.actor_undo
                            .entry(stamp.actor_id.clone())
                            .or_default()
                            .push(UndoAction::DeleteCreatedNode {
                                node_id: node_id.clone(),
                            });
                    }
                }
                self.seen_ops.insert(op_id.clone());
                Ok(true)
            }
            SyncOp::SetProp {
                op_id,
                node_id,
                field,
                value,
                stamp,
            } => {
                // Ensure out-of-order SetProp before CreateNode still converges cleanly!
                let rec = self.ensure_placeholder(node_id);
                let prev_val = match field {
                    PropField::Label => PropValue::Text(rec.label.value.clone()),
                    PropField::X => PropValue::Int(rec.x.value),
                    PropField::Y => PropValue::Int(rec.y.value),
                    PropField::W => PropValue::Int(rec.w.value),
                    PropField::H => PropValue::Int(rec.h.value),
                    PropField::FillHex => PropValue::Text(rec.fill_hex.value.clone()),
                    PropField::OrderKey => PropValue::Text(rec.order_key.value.clone()),
                };
                let changed = match (field, value) {
                    (PropField::Label, PropValue::Text(s)) => rec.label.merge(s.clone(), stamp.clone()),
                    (PropField::X, PropValue::Int(v)) => rec.x.merge(*v, stamp.clone()),
                    (PropField::Y, PropValue::Int(v)) => rec.y.merge(*v, stamp.clone()),
                    (PropField::W, PropValue::Int(v)) => rec.w.merge((*v).max(1), stamp.clone()),
                    (PropField::H, PropValue::Int(v)) => rec.h.merge((*v).max(1), stamp.clone()),
                    (PropField::FillHex, PropValue::Text(s)) => {
                        rec.fill_hex.merge(s.clone(), stamp.clone())
                    }
                    (PropField::OrderKey, PropValue::Text(s)) => {
                        rec.order_key.merge(sanitize_order_key(s), stamp.clone())
                    }
                    _ => {
                        return Err(PlatformError::InvalidFormat(String::from(
                            "property value type mismatch",
                        )));
                    }
                };
                if changed && record_undo {
                    self.actor_undo
                        .entry(stamp.actor_id.clone())
                        .or_default()
                        .push(UndoAction::RestoreProp {
                            node_id: node_id.clone(),
                            field: *field,
                            previous: prev_val,
                        });
                }
                self.seen_ops.insert(op_id.clone());
                Ok(true)
            }
            SyncOp::ReparentNode {
                op_id,
                node_id,
                new_parent_id,
                new_order_key,
                stamp,
            } => {
                if let Some(np) = new_parent_id
                    && self.is_ancestor(node_id, np)
                {
                    return Err(PlatformError::InvalidFormat(format!(
                        "ERR_ANCESTOR_CYCLE: reparenting '{node_id}' under '{np}' creates a cycle"
                    )));
                }
                let rec = self.ensure_placeholder(node_id);
                let prev_parent = rec.parent_id.value.clone();
                let prev_order = rec.order_key.value.clone();
                let p_changed = rec.parent_id.merge(new_parent_id.clone(), stamp.clone());
                let o_changed = rec
                    .order_key
                    .merge(sanitize_order_key(new_order_key), stamp.clone());
                if (p_changed || o_changed) && record_undo {
                    self.actor_undo
                        .entry(stamp.actor_id.clone())
                        .or_default()
                        .push(UndoAction::RestoreParent {
                            node_id: node_id.clone(),
                            previous_parent: prev_parent,
                            previous_order_key: prev_order,
                        });
                }
                self.seen_ops.insert(op_id.clone());
                Ok(true)
            }
            SyncOp::DeleteNode {
                op_id,
                node_id,
                stamp,
            } => {
                let rec = self.ensure_placeholder(node_id);
                let was_deleted = rec.deleted.value;
                let changed = rec.deleted.merge(true, stamp.clone());
                if changed && record_undo {
                    self.actor_undo
                        .entry(stamp.actor_id.clone())
                        .or_default()
                        .push(UndoAction::RestoreDeleted {
                            node_id: node_id.clone(),
                            was_deleted,
                        });
                }
                self.seen_ops.insert(op_id.clone());
                Ok(true)
            }
            SyncOp::RestoreNode {
                op_id,
                node_id,
                stamp,
            } => {
                let rec = self.ensure_placeholder(node_id);
                let was_deleted = rec.deleted.value;
                let changed = rec.deleted.merge(false, stamp.clone());
                if changed && record_undo {
                    self.actor_undo
                        .entry(stamp.actor_id.clone())
                        .or_default()
                        .push(UndoAction::RestoreDeleted {
                            node_id: node_id.clone(),
                            was_deleted,
                        });
                }
                self.seen_ops.insert(op_id.clone());
                Ok(true)
            }
        }
    }

    /// Pops and emits one inverse-delta compensating `SyncOp` scoped exclusively to `actor_id`.
    /// Never modifies or deletes nodes owned/edited exclusively by other collaborators.
    pub fn undo_actor(
        &mut self,
        actor_id: &str,
        undo_stamp: HlcStamp,
    ) -> Result<Option<SyncOp>, PlatformError> {
        let Some(action) = self
            .actor_undo
            .get_mut(actor_id)
            .and_then(|stack| stack.pop())
        else {
            return Ok(None);
        };
        self.undo_counter = self.undo_counter.saturating_add(1);
        let op_id = format!("undo:{}:{}:{}", actor_id, undo_stamp.ts_ms, self.undo_counter);
        let compensating = match action {
            UndoAction::DeleteCreatedNode { node_id } => SyncOp::DeleteNode {
                op_id,
                node_id,
                stamp: undo_stamp,
            },
            UndoAction::RestoreProp {
                node_id,
                field,
                previous,
            } => SyncOp::SetProp {
                op_id,
                node_id,
                field,
                value: previous,
                stamp: undo_stamp,
            },
            UndoAction::RestoreParent {
                node_id,
                previous_parent,
                previous_order_key,
            } => SyncOp::ReparentNode {
                op_id,
                node_id,
                new_parent_id: previous_parent,
                new_order_key: previous_order_key,
                stamp: undo_stamp,
            },
            UndoAction::RestoreDeleted {
                node_id,
                was_deleted,
            } => {
                if was_deleted {
                    SyncOp::DeleteNode {
                        op_id,
                        node_id,
                        stamp: undo_stamp,
                    }
                } else {
                    SyncOp::RestoreNode {
                        op_id,
                        node_id,
                        stamp: undo_stamp,
                    }
                }
            }
        };
        let _ = self.apply_op_internal(&compensating, false)?;
        Ok(Some(compensating))
    }

    /// Resolves parent pointers in deterministic descending `(parent_stamp, node_id)` priority order,
    /// guaranteeing an acyclic tree invariant identically on every replica regardless of delivery order.
    fn effective_parent_map(&self) -> BTreeMap<String, Option<String>> {
        let mut live_ids: BTreeSet<&str> = BTreeSet::new();
        for (id, rec) in &self.nodes {
            if !rec.deleted.value {
                live_ids.insert(id.as_str());
            }
        }
        let mut ordered: Vec<&LwwNodeRecord> = self
            .nodes
            .values()
            .filter(|r| !r.deleted.value)
            .collect();
        ordered.sort_by(|a, b| {
            b.parent_id
                .stamp
                .cmp(&a.parent_id.stamp)
                .then_with(|| a.node_id.cmp(&b.node_id))
        });

        let mut eff: BTreeMap<String, Option<String>> = BTreeMap::new();
        for rec in &ordered {
            eff.insert(rec.node_id.clone(), None);
        }
        for rec in ordered {
            let Some(ref cand_parent) = rec.parent_id.value else {
                continue;
            };
            if cand_parent == &rec.node_id || !live_ids.contains(cand_parent.as_str()) {
                continue;
            }
            // Check if linking rec.node_id -> cand_parent would form a cycle
            let mut cur = cand_parent.as_str();
            let mut creates_cycle = false;
            let mut hops = 0usize;
            while let Some(Some(next_p)) = eff.get(cur) {
                if next_p == &rec.node_id {
                    creates_cycle = true;
                    break;
                }
                cur = next_p.as_str();
                hops += 1;
                if hops > live_ids.len() + 1 {
                    creates_cycle = true;
                    break;
                }
            }
            if !creates_cycle {
                eff.insert(rec.node_id.clone(), Some(cand_parent.clone()));
            }
        }
        eff
    }

    /// Projects the live LWW document deterministically into a validated `VuxScreenGraph` v2 SoR!
    pub fn to_screen_graph(&self, screen_id: &str) -> Result<VuxScreenGraph, PlatformError> {
        let eff = self.effective_parent_map();
        let mut live: Vec<&LwwNodeRecord> = self
            .nodes
            .values()
            .filter(|r| !r.deleted.value)
            .collect();
        // Deterministic canonical order: parent_id, fractional order_key, then node_id
        live.sort_by(|a, b| {
            let pa = eff.get(&a.node_id).and_then(|o| o.as_deref()).unwrap_or("");
            let pb = eff.get(&b.node_id).and_then(|o| o.as_deref()).unwrap_or("");
            pa.cmp(pb)
                .then_with(|| a.order_key.value.cmp(&b.order_key.value))
                .then_with(|| a.node_id.cmp(&b.node_id))
        });

        let mut num_ids: BTreeMap<&str, u32> = BTreeMap::new();
        for (idx, rec) in live.iter().enumerate() {
            num_ids.insert(rec.node_id.as_str(), (idx as u32) + 1);
        }

        let mut screen_nodes: Vec<ScreenNode> = Vec::with_capacity(live.len());
        for rec in &live {
            let id = num_ids[rec.node_id.as_str()];
            let parent = eff
                .get(&rec.node_id)
                .and_then(|p| p.as_deref())
                .and_then(|pid| num_ids.get(pid).copied());
            let fill = parse_hex_oklch(&rec.fill_hex.value);
            let w_f = (rec.w.value.max(1)) as f64;
            let h_f = (rec.h.value.max(1)) as f64;
            let x_f = rec.x.value as f64;
            let y_f = rec.y.value as f64;
            screen_nodes.push(ScreenNode {
                id,
                name: rec.node_id.clone(),
                role: String::from("region"),
                aria_label: rec.label.value.clone(),
                focusable: true,
                tab_index: Some(0),
                parent,
                layout: LayoutRule::Fixed {
                    x: x_f,
                    y: y_f,
                    w: w_f,
                    h: h_f,
                    depth_z: 0.0,
                },
                geom: Some(PrimitiveGeom::ExtrudedRoundedRect {
                    center: Vec3::new(x_f + w_f * 0.5, y_f + h_f * 0.5, 0.0),
                    half_extents_xy: [w_f * 0.5, h_f * 0.5],
                    corner_radius: 6.0_f64.min(w_f * 0.25).min(h_f * 0.25),
                    half_depth_z: 0.01,
                    bevel_radius: 0.0,
                }),
                material: MaterialStyle {
                    fill: PaintStyle::Solid(fill),
                    stroke: PaintStyle::Solid(OklchColor::new(0.95, 0.01, 250.0, 1.0)),
                    stroke_width: 1.0,
                    bevel_radius: 0.0,
                    sdf_feather: 0.5,
                    clip_id: None,
                    mask_id: None,
                    opaque: true,
                    zero_thickness_cull: false,
                },
                transform: Transform3D::IDENTITY,
                text: None,
                spring: None,
                field: None,
                smin_k: None,
                morph_target_center: None,
                visible_in_states: None,
                source_node_id: Some(rec.node_id.clone()),
                fractional_order: rec.order_key.value.clone(),
            });
        }

        let graph = VuxScreenGraph {
            schema_version: SCREEN_SOR_SCHEMA_VERSION,
            id: screen_id.to_string(),
            title: format!("VUX Multiplayer Screen ({screen_id})"),
            mode_hint: BuilderMode::Craft,
            camera: Camera3D {
                eye: Vec3::new(0.0, 0.0, 10.0),
                target: Vec3::ZERO,
                up: Vec3::Y,
                fov_y_rad: core::f64::consts::FRAC_PI_4,
                z_near: 0.1,
                z_far: 100.0,
                zoom: 1.0,
                orthographic: true,
            },
            background: OklchColor::new(0.14, 0.02, 255.0, 1.0),
            design_viewport: Viewport::new(1280, 720, 1.0, 32),
            nodes: screen_nodes,
            gradient_stops: Vec::new(),
            contour_segs: Vec::new(),
            snap_blocks: Vec::new(),
            state_machine: StateMachineSpec::default(),
            keyframes: Vec::new(),
            conformance_tier: ConformanceTier::Certified,
            bsp_occlusion_bound: None,
        };
        graph
            .validate()
            .map_err(|e| PlatformError::InvalidFormat(format!("VuxScreenGraph validate: {e:?}")))?;
        Ok(graph)
    }

    /// Computes canonical SHA-256 of the projected `VuxScreenGraph` v2 JSON.
    pub fn screen_graph_sha256(&self, screen_id: &str) -> Result<String, PlatformError> {
        let graph = self.to_screen_graph(screen_id)?;
        let json = graph
            .to_canonical_json()
            .map_err(|e| PlatformError::InvalidFormat(format!("to_canonical_json: {e:?}")))?;
        Ok(sha256_hex(json.as_bytes()))
    }

    fn ensure_placeholder(&mut self, node_id: &str) -> &mut LwwNodeRecord {
        self.nodes
            .entry(node_id.to_string())
            .or_insert_with(|| LwwNodeRecord {
                node_id: node_id.to_string(),
                parent_id: LwwRegister::new(None, HlcStamp::zero()),
                order_key: LwwRegister::new(String::from("V"), HlcStamp::zero()),
                label: LwwRegister::new(String::new(), HlcStamp::zero()),
                x: LwwRegister::new(0, HlcStamp::zero()),
                y: LwwRegister::new(0, HlcStamp::zero()),
                w: LwwRegister::new(120, HlcStamp::zero()),
                h: LwwRegister::new(40, HlcStamp::zero()),
                fill_hex: LwwRegister::new(String::from("#2666e4"), HlcStamp::zero()),
                deleted: LwwRegister::new(false, HlcStamp::zero()),
            })
    }
}

fn is_safe_node_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b':')
}

fn sanitize_order_key(k: &str) -> String {
    let filtered: String = k
        .bytes()
        .filter(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
        .take(48)
        .map(|b| b as char)
        .collect();
    if filtered.is_empty() {
        String::from("V")
    } else {
        filtered
    }
}

fn parse_hex_oklch(hex: &str) -> OklchColor {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        )
    {
        return vux_math::srgb8_to_oklch(vux_math::Srgb8::new(r, g, b, 255));
    }
    OklchColor::new(0.54, 0.17, 255.0, 1.0)
}
