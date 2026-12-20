//! Domain-Agnostic Multidimensional Spatial Graph, Navigation State, Command Registry,
//! Undo/Redo Stack, Focus Trap Stack & Loadable State (`REQ-SEM-04`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use vux_dsl::intellisense::score_fuzzy;
use vux_math::{MotionProfile, Vec3};

use crate::error::{SemDiagCode, SemError, norm_zero_f64, require_finite_f64};

/// Maximum navigation history entries retained in [`NavigatorState`].
pub const MAX_SPATIAL_HISTORY: usize = 256;

/// Minimum capacity guaranteed by [`UndoStack`].
pub const MIN_UNDO_CAPACITY: usize = 128;

/// Domain-agnostic identifier for a node in a [`SpatialGraph`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpatialNodeId(pub String);

impl SpatialNodeId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for SpatialNodeId {
    fn from(s: &str) -> Self {
        Self(String::from(s))
    }
}

impl From<String> for SpatialNodeId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl fmt::Display for SpatialNodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Multidimensional semantic coordinate combining discrete 3-axis lattice, world position, and arbitrary extra axes.
#[derive(Debug, Clone, PartialEq)]
pub struct SemanticCoord {
    pub lattice: [i32; 3],
    pub world_pos: Vec3,
    pub axes: Vec<f64>,
}

impl SemanticCoord {
    pub fn new(lattice: [i32; 3], world_pos: Vec3, axes: Vec<f64>) -> Result<Self, SemError> {
        let coord = Self {
            lattice,
            world_pos,
            axes,
        };
        coord.validate()?;
        Ok(coord)
    }

    pub fn validate(&self) -> Result<(), SemError> {
        self.world_pos.require_finite()?;
        for (i, &ax) in self.axes.iter().enumerate() {
            require_finite_f64(ax, &format!("SemanticCoord::axes[{i}]"))?;
        }
        Ok(())
    }
}

/// Semantic traversal relationship between two nodes in [`SpatialGraph`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EdgeKind {
    Next,
    Prev,
    AxisStep,
    Branch,
    Hyperlink,
    DrillDown,
    Overview,
}

/// Directed navigation edge connecting two [`SpatialNode`]s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationEdge {
    pub from: SpatialNodeId,
    pub to: SpatialNodeId,
    pub kind: EdgeKind,
    pub label: String,
}

/// Domain-agnostic spatial node inside [`SpatialGraph`].
#[derive(Debug, Clone, PartialEq)]
pub struct SpatialNode {
    pub id: SpatialNodeId,
    pub title: String,
    pub coord: SemanticCoord,
    pub motion_override: Option<MotionProfile>,
}

/// Reachability & dimensionality audit summary returned by [`SpatialGraph::verify`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpatialReachabilityReport {
    pub total_nodes: usize,
    pub reachable_from_start: usize,
    pub active_axes_mask: u8,
    pub reach1_pass: bool,
    pub reach2_pass: bool,
}

/// Domain-agnostic multidimensional spatial navigation graph enforcing `REACH-1`, `REACH-2`,
/// coordinate uniqueness, and hierarchical acyclicity.
#[derive(Debug, Clone, PartialEq)]
pub struct SpatialGraph {
    pub nodes: Vec<SpatialNode>,
    pub edges: Vec<NavigationEdge>,
    pub dimensions: u8,
    pub start_node: SpatialNodeId,
    pub tolerate_single_node: bool,
}

impl SpatialGraph {
    pub fn new(dimensions: u8, start_node: impl Into<SpatialNodeId>) -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            dimensions,
            start_node: start_node.into(),
            tolerate_single_node: false,
        }
    }

    pub fn node(&self, id: &SpatialNodeId) -> Option<&SpatialNode> {
        self.nodes.iter().find(|n| &n.id == id)
    }

    pub fn outgoing(&self, from: &SpatialNodeId) -> Vec<&NavigationEdge> {
        self.edges.iter().filter(|e| &e.from == from).collect()
    }

    /// Validates non-empty graph, unique IDs & lattice coords, valid edges, acyclic `DrillDown`
    /// hierarchy, `REACH-1` non-collinear axis coverage, and `REACH-2` full reachability from `start_node`.
    pub fn verify(&self) -> Result<SpatialReachabilityReport, SemError> {
        if self.nodes.is_empty() {
            return Err(SemError::ReachabilityFailure {
                code: SemDiagCode::GraphEmpty,
                detail: String::from("SpatialGraph must contain >= 1 node"),
            });
        }
        if !(1..=3).contains(&self.dimensions) {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!(
                    "SpatialGraph dimensions must be in 1..=3, got {}",
                    self.dimensions
                ),
            });
        }

        let mut id_to_idx: BTreeMap<&str, usize> = BTreeMap::new();
        let mut coord_to_idx: BTreeMap<[i32; 3], usize> = BTreeMap::new();
        for (idx, n) in self.nodes.iter().enumerate() {
            if n.id.0.trim().is_empty() {
                return Err(SemError::InvalidConstraint {
                    code: SemDiagCode::UnknownNode,
                    detail: String::from("SpatialNode id must not be empty"),
                });
            }
            n.coord.validate()?;
            if id_to_idx.insert(n.id.as_str(), idx).is_some() {
                return Err(SemError::InvalidConstraint {
                    code: SemDiagCode::DuplicateFieldId,
                    detail: format!("Duplicate SpatialNodeId '{}'", n.id),
                });
            }
            if coord_to_idx.insert(n.coord.lattice, idx).is_some() {
                return Err(SemError::InvalidConstraint {
                    code: SemDiagCode::CoordCollision,
                    detail: format!(
                        "SpatialGraph lattice coordinate collision at {:?}",
                        n.coord.lattice
                    ),
                });
            }
        }

        // Validate edges & check for self-loops and DrillDown cycles.
        let mut adj_drill: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut adj_all: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for edge in &self.edges {
            let Some(&u) = id_to_idx.get(edge.from.as_str()) else {
                return Err(SemError::UnknownId {
                    code: SemDiagCode::UnknownNode,
                    detail: format!("Edge source '{}' not found in SpatialGraph", edge.from),
                });
            };
            let Some(&v) = id_to_idx.get(edge.to.as_str()) else {
                return Err(SemError::UnknownId {
                    code: SemDiagCode::UnknownNode,
                    detail: format!("Edge target '{}' not found in SpatialGraph", edge.to),
                });
            };
            if u == v {
                return Err(SemError::InvalidConstraint {
                    code: SemDiagCode::EdgeCycleDetected,
                    detail: format!("Self-loop edge rejected on node '{}'", edge.from),
                });
            }
            adj_all.entry(u).or_default().push(v);
            if edge.kind == EdgeKind::DrillDown {
                adj_drill.entry(u).or_default().push(v);
            }
        }

        // Cycle detection on DrillDown edges via 3-color DFS.
        let mut color = vec![0u8; self.nodes.len()];
        for start in 0..self.nodes.len() {
            if color[start] != 0 {
                continue;
            }
            let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
            color[start] = 1;
            while let Some((u, ei)) = stack.pop() {
                let neighbors = adj_drill.get(&u).map(Vec::as_slice).unwrap_or(&[]);
                if ei < neighbors.len() {
                    stack.push((u, ei + 1));
                    let v = neighbors[ei];
                    if color[v] == 1 {
                        return Err(SemError::InvalidConstraint {
                            code: SemDiagCode::EdgeCycleDetected,
                            detail: format!(
                                "Cycle detected in DrillDown hierarchy involving '{}'",
                                self.nodes[v].id
                            ),
                        });
                    } else if color[v] == 0 {
                        color[v] = 1;
                        stack.push((v, 0));
                    }
                } else {
                    color[u] = 2;
                }
            }
        }

        let Some(&start_idx) = id_to_idx.get(self.start_node.as_str()) else {
            return Err(SemError::ReachabilityFailure {
                code: SemDiagCode::Reach2Disconnected,
                detail: format!(
                    "Start node '{}' does not exist in SpatialGraph",
                    self.start_node
                ),
            });
        };

        if self.nodes.len() == 1 {
            if !self.tolerate_single_node {
                return Err(SemError::ReachabilityFailure {
                    code: SemDiagCode::Reach1Collapse,
                    detail: String::from(
                        "Single-node SpatialGraph failed REACH-1 without tolerate_single_node",
                    ),
                });
            }
            return Ok(SpatialReachabilityReport {
                total_nodes: 1,
                reachable_from_start: 1,
                active_axes_mask: 0,
                reach1_pass: true,
                reach2_pass: true,
            });
        }

        let dims = self.dimensions as usize;
        const ALL_DELTAS: [[i32; 3]; 6] = [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 1, 0],
            [0, -1, 0],
            [0, 0, 1],
            [0, 0, -1],
        ];
        let active_deltas = &ALL_DELTAS[..(dims * 2)];

        // REACH-1: every declared dimension 0..dims must have active traversal coverage
        // (either a unit lattice neighbor OR an explicit edge spanning that axis).
        let mut active_axes_mask = 0u8;
        for &c in coord_to_idx.keys() {
            for (di, d) in active_deltas.iter().enumerate() {
                let (Some(nx), Some(ny), Some(nz)) = (
                    c[0].checked_add(d[0]),
                    c[1].checked_add(d[1]),
                    c[2].checked_add(d[2]),
                ) else {
                    continue;
                };
                if coord_to_idx.contains_key(&[nx, ny, nz]) {
                    active_axes_mask |= 1u8 << ((di / 2) as u8);
                }
            }
        }
        for (&u, targets) in &adj_all {
            let cu = self.nodes[u].coord.lattice;
            for &v in targets {
                let cv = self.nodes[v].coord.lattice;
                for axis in 0..dims {
                    if cu[axis] != cv[axis] {
                        active_axes_mask |= 1u8 << (axis as u8);
                    }
                }
            }
        }
        let required_mask: u8 = (1u8 << dims) - 1;
        if (active_axes_mask & required_mask) != required_mask {
            return Err(SemError::ReachabilityFailure {
                code: SemDiagCode::Reach1Collapse,
                detail: format!(
                    "REACH-1 collapsed below declared {dims}D axes (mask=0b{active_axes_mask:03b})"
                ),
            });
        }

        // REACH-2: BFS from start_node over both lattice unit neighbors and explicit NavigationEdges.
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        visited.insert(start_idx);
        queue.push_back(start_idx);

        while let Some(u) = queue.pop_front() {
            let c = self.nodes[u].coord.lattice;
            for d in active_deltas {
                let (Some(nx), Some(ny), Some(nz)) = (
                    c[0].checked_add(d[0]),
                    c[1].checked_add(d[1]),
                    c[2].checked_add(d[2]),
                ) else {
                    continue;
                };
                if let Some(&nb_idx) = coord_to_idx.get(&[nx, ny, nz])
                    && visited.insert(nb_idx)
                {
                    queue.push_back(nb_idx);
                }
            }
            if let Some(targets) = adj_all.get(&u) {
                for &v in targets {
                    if visited.insert(v) {
                        queue.push_back(v);
                    }
                }
            }
        }

        if visited.len() != self.nodes.len() {
            return Err(SemError::ReachabilityFailure {
                code: SemDiagCode::Reach2Disconnected,
                detail: format!(
                    "REACH-2 disconnected: reachable {} of {} nodes from '{}'",
                    visited.len(),
                    self.nodes.len(),
                    self.start_node
                ),
            });
        }

        Ok(SpatialReachabilityReport {
            total_nodes: self.nodes.len(),
            reachable_from_start: visited.len(),
            active_axes_mask,
            reach1_pass: true,
            reach2_pass: true,
        })
    }
}

/// Stateful navigation history, breadcrumb trail, and zoom controller (`<= 256` entries).
#[derive(Debug, Clone, PartialEq)]
pub struct NavigatorState {
    pub current: SpatialNodeId,
    pub history: Vec<SpatialNodeId>,
    pub history_cursor: usize,
    pub breadcrumbs: Vec<SpatialNodeId>,
    pub zoom_level: f64,
}

impl NavigatorState {
    pub fn new(start: impl Into<SpatialNodeId>, zoom_level: f64) -> Result<Self, SemError> {
        let z = require_finite_f64(zoom_level, "NavigatorState::zoom_level")?;
        if z <= 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("NavigatorState zoom_level must be > 0, got {z}"),
            });
        }
        let s = start.into();
        Ok(Self {
            current: s.clone(),
            history: vec![s.clone()],
            history_cursor: 0,
            breadcrumbs: vec![s],
            zoom_level: norm_zero_f64(z),
        })
    }

    pub fn navigate_to(
        &mut self,
        graph: &SpatialGraph,
        target: &SpatialNodeId,
        kind: EdgeKind,
    ) -> Result<(), SemError> {
        if graph.node(target).is_none() {
            return Err(SemError::UnknownId {
                code: SemDiagCode::UnknownNode,
                detail: format!("Target node '{}' not found in SpatialGraph", target),
            });
        }
        if &self.current == target {
            return Ok(());
        }
        self.history.truncate(self.history_cursor + 1);
        self.history.push(target.clone());
        if self.history.len() > MAX_SPATIAL_HISTORY {
            let overflow = self.history.len() - MAX_SPATIAL_HISTORY;
            self.history.drain(..overflow);
        }
        self.history_cursor = self.history.len() - 1;
        self.current = target.clone();

        match kind {
            EdgeKind::DrillDown => self.breadcrumbs.push(target.clone()),
            EdgeKind::Overview => {
                self.breadcrumbs.clear();
                self.breadcrumbs.push(target.clone());
            }
            EdgeKind::Prev => {
                if self.breadcrumbs.len() > 1 {
                    self.breadcrumbs.pop();
                }
            }
            _ => {
                if let Some(last) = self.breadcrumbs.last_mut() {
                    *last = target.clone();
                } else {
                    self.breadcrumbs.push(target.clone());
                }
            }
        }
        Ok(())
    }

    pub fn can_go_back(&self) -> bool {
        self.history_cursor > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.history_cursor + 1 < self.history.len()
    }

    pub fn go_back(&mut self) -> Option<&SpatialNodeId> {
        if self.history_cursor > 0 {
            self.history_cursor -= 1;
            self.current = self.history[self.history_cursor].clone();
            Some(&self.current)
        } else {
            None
        }
    }

    pub fn go_forward(&mut self) -> Option<&SpatialNodeId> {
        if self.history_cursor + 1 < self.history.len() {
            self.history_cursor += 1;
            self.current = self.history[self.history_cursor].clone();
            Some(&self.current)
        } else {
            None
        }
    }

    pub fn set_zoom(&mut self, zoom_level: f64) -> Result<(), SemError> {
        let z = require_finite_f64(zoom_level, "NavigatorState::zoom_level")?;
        if z <= 0.0 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!("NavigatorState zoom_level must be > 0, got {z}"),
            });
        }
        self.zoom_level = z;
        Ok(())
    }

    /// Removes any deleted/undone node IDs from `history`, `breadcrumbs`, and `current`
    /// so back/forward navigation never resolves to a non-existent node.
    pub fn prune_missing(&mut self, graph: &SpatialGraph) {
        self.history.retain(|id| graph.node(id).is_some());
        self.history.dedup();
        self.breadcrumbs.retain(|id| graph.node(id).is_some());
        self.breadcrumbs.dedup();

        if graph.node(&self.current).is_none() {
            if let Some(last) = self.history.last().cloned() {
                self.current = last;
            } else {
                self.current = graph.start_node.clone();
            }
        }
        if self.history.is_empty() {
            self.history.push(self.current.clone());
        }
        self.history_cursor = self
            .history
            .iter()
            .rposition(|id| id == &self.current)
            .unwrap_or_else(|| self.history.len().saturating_sub(1));
        if self.breadcrumbs.is_empty() {
            self.breadcrumbs.push(self.current.clone());
        }
    }
}

/// Command entry registered in [`CommandRegistry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandItem {
    pub id: String,
    pub label: String,
    pub category: String,
    pub shortcut: Option<String>,
}

/// Fuzzy-searchable command palette registry powered by `vux_dsl::intellisense::score_fuzzy`.
#[derive(Debug, Clone, Default)]
pub struct CommandRegistry {
    items: Vec<CommandItem>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, item: CommandItem) {
        if let Some(existing) = self.items.iter_mut().find(|c| c.id == item.id) {
            *existing = item;
        } else {
            self.items.push(item);
        }
    }

    pub fn all(&self) -> &[CommandItem] {
        &self.items
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<(&CommandItem, i32)> {
        let q = query.trim();
        let mut matches: Vec<(&CommandItem, i32)> = self
            .items
            .iter()
            .filter_map(|item| {
                let s_label = score_fuzzy(q, &item.label).map(|(s, _)| s);
                let s_id = score_fuzzy(q, &item.id).map(|(s, _)| s - 5);
                let best = match (s_label, s_id) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    (Some(a), None) => Some(a),
                    (None, Some(b)) => Some(b),
                    (None, None) => None,
                }?;
                Some((item, best))
            })
            .collect();
        matches.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.id.cmp(&b.0.id)));
        matches.truncate(limit);
        matches
    }
}

/// Bounded command undo/redo stack (`capacity >= 128`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoStack<C> {
    capacity: usize,
    entries: Vec<C>,
    cursor: usize,
}

impl<C> Default for UndoStack<C> {
    fn default() -> Self {
        Self::new(MIN_UNDO_CAPACITY)
    }
}

impl<C> UndoStack<C> {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(MIN_UNDO_CAPACITY),
            entries: Vec::new(),
            cursor: 0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor < self.entries.len()
    }

    pub fn push(&mut self, cmd: C) {
        self.entries.truncate(self.cursor);
        if self.entries.len() == self.capacity {
            self.entries.remove(0);
            self.cursor = self.entries.len();
        }
        self.entries.push(cmd);
        self.cursor = self.entries.len();
    }

    pub fn undo(&mut self) -> Option<&C> {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.entries.get(self.cursor)
        } else {
            None
        }
    }

    pub fn redo(&mut self) -> Option<&C> {
        if self.cursor < self.entries.len() {
            let item = self.entries.get(self.cursor);
            self.cursor += 1;
            item
        } else {
            None
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.cursor = 0;
    }
}

/// Focus trap entry recording trap identity and exact focus restoration node ID/key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusTrapFrame {
    pub trap_id: String,
    pub return_focus_id: u64,
    pub return_focus_key: Option<String>,
}

/// LIFO modal/drawer focus trap stack guaranteeing exact focus restoration on dismiss.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FocusTrapStack {
    frames: Vec<FocusTrapFrame>,
}

impl FocusTrapStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_trap(&mut self, trap_id: impl Into<String>, return_focus_id: u64) {
        self.frames.push(FocusTrapFrame {
            trap_id: trap_id.into(),
            return_focus_id,
            return_focus_key: None,
        });
    }

    /// Pushes a focus trap capturing both the numeric node ID and stable developer key for
    /// deterministic post-reconcile focus restoration via `CommandQueue::set_focus_key`.
    pub fn push_trap_with_key(
        &mut self,
        trap_id: impl Into<String>,
        return_focus_id: u64,
        return_focus_key: impl Into<String>,
    ) {
        self.frames.push(FocusTrapFrame {
            trap_id: trap_id.into(),
            return_focus_id,
            return_focus_key: Some(return_focus_key.into()),
        });
    }

    pub fn pop_trap(&mut self) -> Option<FocusTrapFrame> {
        self.frames.pop()
    }

    pub fn active_trap(&self) -> Option<&FocusTrapFrame> {
        self.frames.last()
    }

    pub fn depth(&self) -> usize {
        self.frames.len()
    }
}

/// Algebraic async/data load state (`Empty | Loading | Ready | Error`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Loadable<T> {
    #[default]
    Empty,
    Loading,
    Ready(T),
    Error(String),
}
