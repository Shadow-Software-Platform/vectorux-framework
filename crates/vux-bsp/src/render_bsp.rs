//! Tier 2 Z-Buffer-Free 3D Render BSP (`#[cfg(feature = "f64")]`).
//!
//! Implements:
//! - Zero-alloc `RenderBspSlice<'a>` with strictly iterative explicit-stack traversal
//!   (`MAX_RENDER_BSP_DEPTH = 64`), supporting `BackToFront` (Painter's Algorithm),
//!   `FrontToBack` (Class 2 HPGL-2 hidden-line clipping), and mandatory Theorem 4.4
//!   coplanar emission when `s_v(eye) == 0`.
//! - `RenderBsp3D`: SAH + planar auto-partitioning static builder (`rho <= 2.5` on
//!   canonical 3D UI scenes, split-cap guarded on adversarial Paterson-Yao scenes),
//!   Two-Level Static + Dynamic 60 FPS insertion (`traverse_two_level` /
//!   `update_dynamic_primitives`), fast `O(K log K)` live Stiefel leaf-hull rebuild
//!   (`build_stiefel_leaves`), non-capped convex portal ray clipping for curved SDFs,
//!   and `quantize_to_q30` bridge to Class 0/1A.

#[cfg(feature = "alloc")]
use alloc::vec;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;

use vux_math::det_f64::{abs_f64, require_finite};
#[cfg(feature = "alloc")]
use vux_math::scene_prim::{q16_from_f64_checked, q30_from_f64_checked};
#[cfg(feature = "alloc")]
use vux_math::{PrimitiveGeom, RenderPrimitive};
use vux_math::{Aabb3D, Vec3, VuxError};

pub use vux_math::Plane3D;

use crate::render_bsp_q30::{
    BspTraverseOrder, INVALID_NODE_IDX, MAX_RENDER_BSP_DEPTH,
};
#[cfg(feature = "alloc")]
use crate::render_bsp_q30::{INVALID_NODE_U16, Plane3DQ30, RenderBspNodeQ30};

/// Hard `<iframe>` portal nesting ceiling (`VUX-SPEC-03` §3.4.1 / §5.1).
pub const MAX_PORTAL_DEPTH: u8 = 8;

/// Host `f64` Tier 2 Render BSP node (`VUX-SPEC-03` §3.3.3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderBspNode {
    pub plane: Plane3D,
    pub neg_child: u32,
    pub pos_child: u32,
    pub coplanar_start: u32,
    pub coplanar_count: u16,
    pub leaf_id: u32,
}

impl RenderBspNode {
    #[inline]
    pub const fn new(
        plane: Plane3D,
        neg_child: u32,
        pos_child: u32,
        coplanar_start: u32,
        coplanar_count: u16,
        leaf_id: u32,
    ) -> Self {
        Self {
            plane,
            neg_child,
            pos_child,
            coplanar_start,
            coplanar_count,
            leaf_id,
        }
    }
}

/// Dynamic 3D UI bounding slab inserted per-frame into a static Tier 2 BSP (60 FPS updates).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicSlab {
    pub prim_index: u32,
    pub aabb: Aabb3D,
    pub is_top_layer: bool,
    pub layer_order: u32,
}

/// Convex 3D `<iframe>` portal aperture descriptor (`VUX-SPEC-03` §3.3.3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PortalAperture {
    pub portal_id: u16,
    pub parent_portal_id: u16,
    pub depth: u8,
    pub corners: [Vec3; 4],
}

/// Open half-space raymarch interval `[t_enter, t_exit]` for non-capped curved SDF portal slabs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PortalInterval {
    pub t_enter: f64,
    pub t_exit: f64,
}

/// Clips a ray `origin + t * dir` against the convex open portal cell `{ p : n_i . p - d_i <= 0 }`.
///
/// Curved SDF raymarchers evaluate `f(origin + t * dir)` strictly inside `[t_enter, t_exit]`
/// without treating any splitting plane as a solid CSG cap (zero false cap artifacts).
pub fn clip_ray_to_portal_planes(
    origin: Vec3,
    dir: Vec3,
    planes: &[Plane3D],
    t_min: f64,
    t_max: f64,
) -> Result<Option<PortalInterval>, VuxError> {
    origin.require_finite()?;
    dir.require_finite()?;
    require_finite(t_min)?;
    require_finite(t_max)?;
    if t_min > t_max {
        return Ok(None);
    }

    let mut enter = t_min;
    let mut exit = t_max;

    for plane in planes {
        plane.normal.require_finite()?;
        require_finite(plane.dist)?;
        let num = plane.signed_distance(origin);
        let denom = plane.normal.dot(dir);
        if !num.is_finite() || !denom.is_finite() {
            return Err(VuxError::DomainOverflow);
        }
        if abs_f64(denom) <= 1.0e-15 {
            // Ray is parallel to plane: outside half-space => empty intersection.
            if num > 0.0 {
                return Ok(None);
            }
        } else {
            let t_hit = -num / denom;
            if !t_hit.is_finite() {
                return Err(VuxError::DomainOverflow);
            }
            if denom > 0.0 {
                // Moving from interior (<= 0) to exterior (> 0): upper bound on t.
                if t_hit < exit {
                    exit = t_hit;
                }
            } else {
                // Moving from exterior (> 0) to interior (<= 0): lower bound on t.
                if t_hit > enter {
                    enter = t_hit;
                }
            }
            if enter > exit {
                return Ok(None);
            }
        }
    }

    Ok(Some(PortalInterval {
        t_enter: enter,
        t_exit: exit,
    }))
}

/// Validates portal apertures for finite coordinates, unique `portal_id`s, cycle freedom
/// (checked across the full graph BEFORE depth capping), and true topological nesting cap `<= 8`.
pub fn validate_portals(portals: &[PortalAperture]) -> Result<(), VuxError> {
    // Pass 0: Finite coordinates and unique `portal_id`s (zero-alloc).
    for (i, p) in portals.iter().enumerate() {
        for c in &p.corners {
            c.require_finite()?;
        }
        for q in &portals[i + 1..] {
            if q.portal_id == p.portal_id {
                return Err(VuxError::InvalidDimension);
            }
        }
    }

    let n = portals.len();
    let find_parent_idx = |parent_id: u16| -> Option<usize> {
        for (idx, cand) in portals.iter().enumerate() {
            if cand.portal_id == parent_id {
                return Some(idx);
            }
        }
        None
    };

    // Pass 1: Exhaustive cycle detection across ALL portals BEFORE any depth capping.
    // Every portal has out-degree <= 1 (unique parent_portal_id), so any acyclic path terminates
    // in strictly fewer than `n` transitions; reaching `n` transitions proves a cycle!
    for start_idx in 0..n {
        let mut cur_idx = start_idx;
        let mut steps = 0usize;
        loop {
            let cur = portals[cur_idx];
            if cur.portal_id == 0 && cur.parent_portal_id == 0 {
                break;
            }
            if cur.parent_portal_id == cur.portal_id {
                return Err(VuxError::CyclicReference);
            }
            let Some(p_idx) = find_parent_idx(cur.parent_portal_id) else {
                break;
            };
            steps += 1;
            if steps >= n {
                return Err(VuxError::CyclicReference);
            }
            cur_idx = p_idx;
        }
    }

    // Pass 2: Recompute true topological depth from the acyclic parent DAG (never trusting
    // caller-supplied `depth` to under-report!) while also enforcing declared `depth <= 8`.
    for start_idx in 0..n {
        let mut cur_idx = start_idx;
        let mut edges = 0usize;
        let topo_depth = loop {
            let cur = portals[cur_idx];
            if cur.portal_id == 0 && cur.parent_portal_id == 0 {
                break edges;
            }
            let Some(p_idx) = find_parent_idx(cur.parent_portal_id) else {
                // External root viewport (e.g. viewport 0) is one level above `cur`.
                break edges + 1;
            };
            edges += 1;
            cur_idx = p_idx;
        };

        if topo_depth > MAX_PORTAL_DEPTH as usize || portals[start_idx].depth > MAX_PORTAL_DEPTH {
            return Err(VuxError::MaxNestingExceeded {
                limit: MAX_PORTAL_DEPTH as u16,
            });
        }
    }

    Ok(())
}

/// Explicit iterative traversal frame for `RenderBspSlice<'a>`.
#[derive(Clone, Copy)]
struct StackFrameF64 {
    node_idx: u32,
    second_child: u32,
    depth: u8,
}

impl StackFrameF64 {
    const EMPTY: Self = Self {
        node_idx: INVALID_NODE_IDX,
        second_child: INVALID_NODE_IDX,
        depth: 0,
    };
}

/// Zero-copy borrowed slice view over a host `f64` Tier 2 Render BSP (`VUX-SPEC-03` §3.3.3).
#[derive(Debug, Clone, Copy)]
pub struct RenderBspSlice<'a> {
    pub nodes: &'a [RenderBspNode],
    pub coplanar_prim_refs: &'a [u32],
    pub root: u32,
    pub max_depth: u8,
}

impl<'a> RenderBspSlice<'a> {
    /// Empty slice view (safe zero-primitive no-op).
    pub const EMPTY: Self = Self {
        nodes: &[],
        coplanar_prim_refs: &[],
        root: INVALID_NODE_IDX,
        max_depth: 0,
    };

    #[inline]
    pub const fn new(
        nodes: &'a [RenderBspNode],
        coplanar_prim_refs: &'a [u32],
        root: u32,
        max_depth: u8,
    ) -> Self {
        Self {
            nodes,
            coplanar_prim_refs,
            root,
            max_depth,
        }
    }

    #[inline]
    fn emit_coplanar<F: FnMut(u32)>(
        &self,
        node: &RenderBspNode,
        order: BspTraverseOrder,
        emit: &mut F,
    ) {
        let start = node.coplanar_start as usize;
        let count = node.coplanar_count as usize;
        if count == 0 || start >= self.coplanar_prim_refs.len() {
            return;
        }
        let end = start.saturating_add(count).min(self.coplanar_prim_refs.len());
        match order {
            BspTraverseOrder::BackToFront => {
                let mut i = start;
                while i < end {
                    emit(self.coplanar_prim_refs[i]);
                    i += 1;
                }
            }
            BspTraverseOrder::FrontToBack => {
                // Reverse painter's order for coplanar 2D layers so topmost occluders emit first
                let mut i = end;
                while i > start {
                    i -= 1;
                    emit(self.coplanar_prim_refs[i]);
                }
            }
        }
    }

    /// Strictly iterative explicit-stack `f64` traversal (`h <= 64`, zero heap, coplanar emitted at `s == 0`).
    ///
    /// Returns maximum tree depth visited (`0..=64`).
    pub fn traverse_f64_with_stats<F: FnMut(u32)>(
        &self,
        eye: Vec3,
        order: BspTraverseOrder,
        mut emit: F,
    ) -> u8 {
        if self.nodes.is_empty() || self.root == INVALID_NODE_IDX || !eye.is_finite() {
            return 0;
        }

        let mut stack = [StackFrameF64::EMPTY; MAX_RENDER_BSP_DEPTH];
        let mut sp: usize = 0;
        let mut cur: u32 = self.root;
        let mut cur_depth: u8 = 0;
        let mut max_depth_visited: u8 = 0;
        let mut visited: usize = 0;
        let max_visits = self.nodes.len().saturating_mul(2).saturating_add(1);

        loop {
            while cur != INVALID_NODE_IDX {
                let idx = cur as usize;
                if idx >= self.nodes.len()
                    || (cur_depth as usize) >= MAX_RENDER_BSP_DEPTH
                    || visited >= max_visits
                {
                    break;
                }
                visited += 1;
                let level = cur_depth.saturating_add(1);
                if level > max_depth_visited {
                    max_depth_visited = level;
                }

                let node = &self.nodes[idx];
                let s = node.plane.signed_distance(eye);
                // Theorem 4.4: at s == 0, traverse neg -> EXPLICIT coplanar -> pos (BTF),
                // or pos -> EXPLICIT coplanar -> neg (FTB).
                let (first, second) = match order {
                    BspTraverseOrder::BackToFront => {
                        if s >= 0.0 {
                            (node.neg_child, node.pos_child)
                        } else {
                            (node.pos_child, node.neg_child)
                        }
                    }
                    BspTraverseOrder::FrontToBack => {
                        if s >= 0.0 {
                            (node.pos_child, node.neg_child)
                        } else {
                            (node.neg_child, node.pos_child)
                        }
                    }
                };

                let next_depth = cur_depth.saturating_add(1);
                if first != INVALID_NODE_IDX
                    && (next_depth as usize) < MAX_RENDER_BSP_DEPTH
                    && sp < MAX_RENDER_BSP_DEPTH
                {
                    stack[sp] = StackFrameF64 {
                        node_idx: cur,
                        second_child: second,
                        depth: cur_depth,
                    };
                    sp += 1;
                    cur = first;
                    cur_depth = next_depth;
                } else {
                    self.emit_coplanar(node, order, &mut emit);
                    cur = second;
                    cur_depth = next_depth;
                }
            }

            if sp == 0 {
                break;
            }
            sp -= 1;
            let frame = stack[sp];
            let f_idx = frame.node_idx as usize;
            if f_idx < self.nodes.len() {
                self.emit_coplanar(&self.nodes[f_idx], order, &mut emit);
            }
            if visited >= max_visits {
                cur = INVALID_NODE_IDX;
            } else {
                cur = frame.second_child;
                cur_depth = frame.depth.saturating_add(1);
            }
        }

        max_depth_visited
    }

    /// Frozen host `f64` Tier 2 BSP traversal entrypoint (`VUX-SPEC-03` §3.3.3).
    #[inline]
    pub fn traverse_f64<F: FnMut(u32)>(&self, eye: Vec3, order: BspTraverseOrder, emit: F) {
        let _ = self.traverse_f64_with_stats(eye, order, emit);
    }

    /// Back-to-Front Painter's Algorithm traversal.
    #[inline]
    pub fn traverse_btf<F: FnMut(u32)>(&self, eye: Vec3, emit: F) {
        let _ = self.traverse_f64_with_stats(eye, BspTraverseOrder::BackToFront, emit);
    }

    /// Front-to-Back visibility traversal for Class 2 analytical hidden-line clipping.
    #[inline]
    pub fn traverse_ftb<F: FnMut(u32)>(&self, eye: Vec3, emit: F) {
        let _ = self.traverse_f64_with_stats(eye, BspTraverseOrder::FrontToBack, emit);
    }
}

// ============================================================================
// Owned Tier 2 3D Render BSP Builder & Two-Level Dynamic Engine (alloc + f64)
// ============================================================================

#[cfg(feature = "alloc")]
#[derive(Debug, Clone)]
struct BuildEntry {
    prim_idx: u32,
    aabb: Aabb3D,
    /// If present, exact convex planar polygon vertices (for thin `QuadPanel` / `ColorSlice2D`).
    planar_verts: Option<Vec<Vec3>>,
    /// Preferred splitting plane derived from planar primitive geometry (if any).
    own_plane: Option<Plane3D>,
}

#[cfg(feature = "alloc")]
#[inline]
fn vec3_axis(v: Vec3, axis: usize) -> f64 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

#[cfg(feature = "alloc")]
#[inline]
fn axis_plane(axis: usize, dist: f64) -> Plane3D {
    let normal = match axis {
        0 => Vec3::X,
        1 => Vec3::Y,
        _ => Vec3::Z,
    };
    Plane3D { normal, dist }
}

#[cfg(feature = "alloc")]
#[inline]
fn aabb_signed_range(aabb: &Aabb3D, plane: &Plane3D) -> (f64, f64) {
    let n = plane.normal;
    let min_x = if n.x >= 0.0 { aabb.min.x } else { aabb.max.x };
    let max_x = if n.x >= 0.0 { aabb.max.x } else { aabb.min.x };
    let min_y = if n.y >= 0.0 { aabb.min.y } else { aabb.max.y };
    let max_y = if n.y >= 0.0 { aabb.max.y } else { aabb.min.y };
    let min_z = if n.z >= 0.0 { aabb.min.z } else { aabb.max.z };
    let max_z = if n.z >= 0.0 { aabb.max.z } else { aabb.min.z };
    let s_min = n.x * min_x + n.y * min_y + n.z * min_z - plane.dist;
    let s_max = n.x * max_x + n.y * max_y + n.z * max_z - plane.dist;
    (s_min, s_max)
}

#[cfg(feature = "alloc")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlaneSide {
    Coplanar,
    Neg,
    Pos,
    Straddle,
}

#[cfg(feature = "alloc")]
fn classify_entry(entry: &BuildEntry, plane: &Plane3D, eps: f64) -> PlaneSide {
    if let Some(verts) = &entry.planar_verts {
        let mut has_neg = false;
        let mut has_pos = false;
        for &v in verts {
            let s = plane.signed_distance(v);
            if s < -eps {
                has_neg = true;
            } else if s > eps {
                has_pos = true;
            }
            if has_neg && has_pos {
                return PlaneSide::Straddle;
            }
        }
        match (has_neg, has_pos) {
            (false, false) => PlaneSide::Coplanar,
            (true, false) => PlaneSide::Neg,
            (false, true) => PlaneSide::Pos,
            (true, true) => PlaneSide::Straddle,
        }
    } else {
        let (s_min, s_max) = aabb_signed_range(&entry.aabb, plane);
        if s_max <= eps && s_min >= -eps {
            PlaneSide::Coplanar
        } else if s_max <= eps {
            PlaneSide::Neg
        } else if s_min >= -eps {
            PlaneSide::Pos
        } else {
            PlaneSide::Straddle
        }
    }
}

/// Sutherland-Hodgman polygon split across `plane`, returning strictly disjoint `(neg_verts, pos_verts)`.
#[cfg(feature = "alloc")]
fn split_polygon_by_plane(verts: &[Vec3], plane: &Plane3D, eps: f64) -> (Vec<Vec3>, Vec<Vec3>) {
    let n = verts.len();
    let mut neg = Vec::with_capacity(n + 1);
    let mut pos = Vec::with_capacity(n + 1);
    if n == 0 {
        return (neg, pos);
    }

    let mut prev = verts[n - 1];
    let mut prev_s = plane.signed_distance(prev);

    for &curr in verts {
        let curr_s = plane.signed_distance(curr);
        let prev_neg = prev_s < -eps;
        let prev_pos = prev_s > eps;
        let curr_neg = curr_s < -eps;
        let curr_pos = curr_s > eps;

        if (prev_neg && curr_pos) || (prev_pos && curr_neg) {
            let denom = prev_s - curr_s;
            let t = if abs_f64(denom) > 1.0e-18 {
                (prev_s / denom).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let hit = prev.lerp(curr, t);
            neg.push(hit);
            pos.push(hit);
        }

        if curr_neg {
            neg.push(curr);
        } else if curr_pos {
            pos.push(curr);
        } else {
            neg.push(curr);
            pos.push(curr);
        }

        prev = curr;
        prev_s = curr_s;
    }

    (neg, pos)
}

#[cfg(feature = "alloc")]
fn aabb_from_points(pts: &[Vec3], fallback: Aabb3D) -> Aabb3D {
    if pts.is_empty() {
        return fallback;
    }
    let mut mn = pts[0];
    let mut mx = pts[0];
    for &p in &pts[1..] {
        mn = mn.min(p);
        mx = mx.max(p);
    }
    Aabb3D { min: mn, max: mx }
}

/// Clips an `Aabb3D` against an arbitrary oriented plane into tight `(neg_aabb, pos_aabb)` in O(1).
#[cfg(feature = "alloc")]
fn split_aabb_by_plane(aabb: &Aabb3D, plane: &Plane3D, eps: f64) -> (Aabb3D, Aabb3D) {
    // Fast exact path for axis-aligned planes.
    if abs_f64(plane.normal.x - 1.0) <= 1.0e-12
        && abs_f64(plane.normal.y) <= 1.0e-12
        && abs_f64(plane.normal.z) <= 1.0e-12
    {
        let c = plane.dist.clamp(aabb.min.x, aabb.max.x);
        let mut neg = *aabb;
        let mut pos = *aabb;
        neg.max.x = c;
        pos.min.x = c;
        return (neg, pos);
    }
    if abs_f64(plane.normal.y - 1.0) <= 1.0e-12
        && abs_f64(plane.normal.x) <= 1.0e-12
        && abs_f64(plane.normal.z) <= 1.0e-12
    {
        let c = plane.dist.clamp(aabb.min.y, aabb.max.y);
        let mut neg = *aabb;
        let mut pos = *aabb;
        neg.max.y = c;
        pos.min.y = c;
        return (neg, pos);
    }
    if abs_f64(plane.normal.z - 1.0) <= 1.0e-12
        && abs_f64(plane.normal.x) <= 1.0e-12
        && abs_f64(plane.normal.y) <= 1.0e-12
    {
        let c = plane.dist.clamp(aabb.min.z, aabb.max.z);
        let mut neg = *aabb;
        let mut pos = *aabb;
        neg.max.z = c;
        pos.min.z = c;
        return (neg, pos);
    }

    // General oblique plane: clip 8 corners + 12 edges of the box.
    let corners = [
        Vec3::new(aabb.min.x, aabb.min.y, aabb.min.z),
        Vec3::new(aabb.max.x, aabb.min.y, aabb.min.z),
        Vec3::new(aabb.min.x, aabb.max.y, aabb.min.z),
        Vec3::new(aabb.max.x, aabb.max.y, aabb.min.z),
        Vec3::new(aabb.min.x, aabb.min.y, aabb.max.z),
        Vec3::new(aabb.max.x, aabb.min.y, aabb.max.z),
        Vec3::new(aabb.min.x, aabb.max.y, aabb.max.z),
        Vec3::new(aabb.max.x, aabb.max.y, aabb.max.z),
    ];
    let mut dists = [0.0f64; 8];
    let mut neg_init = false;
    let mut pos_init = false;
    let mut neg_min = Vec3::ZERO;
    let mut neg_max = Vec3::ZERO;
    let mut pos_min = Vec3::ZERO;
    let mut pos_max = Vec3::ZERO;

    let mut expand = |p: Vec3, is_neg: bool| {
        if is_neg {
            if !neg_init {
                neg_min = p;
                neg_max = p;
                neg_init = true;
            } else {
                neg_min = neg_min.min(p);
                neg_max = neg_max.max(p);
            }
        } else if !pos_init {
            pos_min = p;
            pos_max = p;
            pos_init = true;
        } else {
            pos_min = pos_min.min(p);
            pos_max = pos_max.max(p);
        }
    };

    for i in 0..8 {
        let s = plane.signed_distance(corners[i]);
        dists[i] = s;
        if s <= eps {
            expand(corners[i], true);
        }
        if s >= -eps {
            expand(corners[i], false);
        }
    }

    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];

    for (a, b) in EDGES {
        let sa = dists[a];
        let sb = dists[b];
        if (sa < -eps && sb > eps) || (sa > eps && sb < -eps) {
            let t = (sa / (sa - sb)).clamp(0.0, 1.0);
            let hit = corners[a].lerp(corners[b], t);
            expand(hit, true);
            expand(hit, false);
        }
    }

    let neg_aabb = if neg_init {
        Aabb3D {
            min: neg_min,
            max: neg_max,
        }
    } else {
        *aabb
    };
    let pos_aabb = if pos_init {
        Aabb3D {
            min: pos_min,
            max: pos_max,
        }
    } else {
        *aabb
    };
    (neg_aabb, pos_aabb)
}

#[cfg(feature = "alloc")]
fn extract_build_entry(prim_idx: u32, p: &RenderPrimitive) -> Result<BuildEntry, VuxError> {
    p.transform.require_finite()?;
    p.aabb.min.require_finite()?;
    p.aabb.max.require_finite()?;
    if p.aabb.min.x > p.aabb.max.x || p.aabb.min.y > p.aabb.max.y || p.aabb.min.z > p.aabb.max.z {
        return Err(VuxError::InvalidDimension);
    }

    match p.geom {
        PrimitiveGeom::QuadPanel {
            corners, thickness, ..
        } => {
            require_finite(thickness)?;
            let mut world_corners = Vec::with_capacity(4);
            for &c in &corners {
                c.require_finite()?;
                let wc = p.transform.transform_point(c);
                wc.require_finite()?;
                world_corners.push(wc);
            }
            let e1 = world_corners[1] - world_corners[0];
            let e2 = world_corners[2] - world_corners[0];
            let mut cross = e1.cross(e2);
            if cross.length() <= 1.0e-12 {
                cross = e1.cross(world_corners[3] - world_corners[0]);
            }
            let own_plane = cross.try_normalize().ok().and_then(|n| {
                let d = n.dot(world_corners[0]);
                d.is_finite().then_some(Plane3D { normal: n, dist: d })
            });

            if abs_f64(thickness) <= 1.0e-4 && own_plane.is_some() {
                let tight = aabb_from_points(&world_corners, p.aabb);
                Ok(BuildEntry {
                    prim_idx,
                    aabb: tight,
                    planar_verts: Some(world_corners),
                    own_plane,
                })
            } else {
                Ok(BuildEntry {
                    prim_idx,
                    aabb: p.aabb,
                    planar_verts: None,
                    own_plane,
                })
            }
        }
        PrimitiveGeom::ColorSlice2D {
            center,
            half_extents,
            ..
        } => {
            center.require_finite()?;
            half_extents.require_finite()?;
            let c0 = Vec3::new(center.x - half_extents.x, center.y - half_extents.y, center.z);
            let c1 = Vec3::new(center.x + half_extents.x, center.y - half_extents.y, center.z);
            let c2 = Vec3::new(center.x + half_extents.x, center.y + half_extents.y, center.z);
            let c3 = Vec3::new(center.x - half_extents.x, center.y + half_extents.y, center.z);
            let world_corners = vec![
                p.transform.transform_point(c0),
                p.transform.transform_point(c1),
                p.transform.transform_point(c2),
                p.transform.transform_point(c3),
            ];
            for &wc in &world_corners {
                wc.require_finite()?;
            }
            let n = (world_corners[1] - world_corners[0])
                .cross(world_corners[2] - world_corners[0])
                .try_normalize()
                .ok();
            let own_plane = n.and_then(|normal| {
                let dist = normal.dot(world_corners[0]);
                dist.is_finite().then_some(Plane3D { normal, dist })
            });
            let tight = aabb_from_points(&world_corners, p.aabb);
            Ok(BuildEntry {
                prim_idx,
                aabb: tight,
                planar_verts: if own_plane.is_some() {
                    Some(world_corners)
                } else {
                    None
                },
                own_plane,
            })
        }
        PrimitiveGeom::ExtrudedRoundedRect {
            center,
            half_extents_xy,
            half_depth_z,
            ..
        } => {
            center.require_finite()?;
            require_finite(half_extents_xy[0])?;
            require_finite(half_extents_xy[1])?;
            require_finite(half_depth_z)?;
            let wc = p.transform.transform_point(center);
            wc.require_finite()?;
            let wn = p.transform.transform_vector(Vec3::Z).try_normalize().ok();
            let own_plane = wn.and_then(|normal| {
                let dist = normal.dot(wc);
                dist.is_finite().then_some(Plane3D { normal, dist })
            });
            if abs_f64(half_depth_z) <= 1.0e-4 && own_plane.is_some() {
                let c0 = Vec3::new(
                    center.x - half_extents_xy[0],
                    center.y - half_extents_xy[1],
                    center.z,
                );
                let c1 = Vec3::new(
                    center.x + half_extents_xy[0],
                    center.y - half_extents_xy[1],
                    center.z,
                );
                let c2 = Vec3::new(
                    center.x + half_extents_xy[0],
                    center.y + half_extents_xy[1],
                    center.z,
                );
                let c3 = Vec3::new(
                    center.x - half_extents_xy[0],
                    center.y + half_extents_xy[1],
                    center.z,
                );
                let world_corners = vec![
                    p.transform.transform_point(c0),
                    p.transform.transform_point(c1),
                    p.transform.transform_point(c2),
                    p.transform.transform_point(c3),
                ];
                for &corner in &world_corners {
                    corner.require_finite()?;
                }
                let tight = aabb_from_points(&world_corners, p.aabb);
                Ok(BuildEntry {
                    prim_idx,
                    aabb: tight,
                    planar_verts: Some(world_corners),
                    own_plane,
                })
            } else {
                Ok(BuildEntry {
                    prim_idx,
                    aabb: p.aabb,
                    planar_verts: None,
                    own_plane,
                })
            }
        }
        _ => Ok(BuildEntry {
            prim_idx,
            aabb: p.aabb,
            planar_verts: None,
            own_plane: None,
        }),
    }
}

#[cfg(feature = "alloc")]
#[derive(Clone, Copy)]
struct SplitCandidateEval {
    plane: Plane3D,
    neg: usize,
    pos: usize,
    coplanar: usize,
    splits: usize,
    score: f64,
}

#[cfg(feature = "alloc")]
#[inline]
fn split_candidate_penalty(splits: usize, len: usize, prefer_zero_split: bool) -> f64 {
    if splits == 0 {
        0.0
    } else if prefer_zero_split {
        (len as f64) * 0.8 + (splits as f64) * 6.0
    } else {
        (splits as f64) * 6.0
    }
}

#[cfg(feature = "alloc")]
fn evaluate_candidate(
    entries: &[BuildEntry],
    plane: Plane3D,
    prefer_zero_split: bool,
) -> Option<SplitCandidateEval> {
    let eps = 1.0e-6 * (1.0 + abs_f64(plane.dist));
    let mut neg = 0usize;
    let mut pos = 0usize;
    let mut coplanar = 0usize;
    let mut splits = 0usize;

    for e in entries {
        match classify_entry(e, &plane, eps) {
            PlaneSide::Coplanar => coplanar += 1,
            PlaneSide::Neg => neg += 1,
            PlaneSide::Pos => pos += 1,
            PlaneSide::Straddle => splits += 1,
        }
    }

    let len = entries.len();
    // All coplanar on this plane -> ideal terminal leaf!
    if coplanar == len {
        return Some(SplitCandidateEval {
            plane,
            neg: 0,
            pos: 0,
            coplanar,
            splits: 0,
            score: -1.0e9,
        });
    }

    // Must strictly reduce both children to guarantee termination.
    let left_total = neg + splits;
    let right_total = pos + splits;
    if left_total >= len || right_total >= len {
        return None;
    }

    let imbalance = left_total.abs_diff(right_total) as f64;
    // Heavily penalize splits to keep rho <= 2.5; reward balanced zero-split planes.
    let split_penalty = split_candidate_penalty(splits, len, prefer_zero_split);
    let empty_side_penalty = if left_total == 0 || right_total == 0 {
        (len as f64) * 0.25
    } else {
        0.0
    };
    let score = split_penalty + imbalance * 0.35 + empty_side_penalty - (coplanar as f64) * 0.5;

    Some(SplitCandidateEval {
        plane,
        neg,
        pos,
        coplanar,
        splits,
        score,
    })
}

/// Fast O(|S| log |S|) sweep-line (small nodes) / O(|S|) binned SAH sweep (large nodes) across 3 axes.
#[cfg(feature = "alloc")]
fn find_best_axis_candidate(
    entries: &[BuildEntry],
    bins: usize,
    prefer_zero_split: bool,
    events: &mut Vec<(f64, i8)>,
) -> Option<SplitCandidateEval> {
    let len = entries.len();
    if len <= 1 {
        return None;
    }

    let mut best: Option<SplitCandidateEval> = None;

    // Scene bounds for this node.
    let mut scene_min = entries[0].aabb.min;
    let mut scene_max = entries[0].aabb.max;
    for e in &entries[1..] {
        scene_min = scene_min.min(e.aabb.min);
        scene_max = scene_max.max(e.aabb.max);
    }

    for axis in 0..3 {
        let lo = vec3_axis(scene_min, axis);
        let hi = vec3_axis(scene_max, axis);
        let half_span = 0.5 * hi - 0.5 * lo;
        if half_span <= 0.5e-12 || !half_span.is_finite() {
            continue;
        }

        if len <= 64 {
            // Exact O(len log len) sweep-line over interval start/end events reusing caller buffer.
            events.clear();
            for e in entries {
                let emin = vec3_axis(e.aabb.min, axis);
                let emax = vec3_axis(e.aabb.max, axis);
                events.push((emin, 1));
                events.push((emax, -1));
            }
            // Sort by coordinate ascending; at equal coordinate, process ends (-1) before starts (+1).
            events.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

            let mut started = 0usize;
            let mut ended = 0usize;
            let mut best_sweep_score = f64::INFINITY;
            let mut best_sweep_pos: Option<f64> = None;

            let mut i = 0usize;
            while i < events.len() {
                let c = events[i].0;
                // Consume all ends at `c` first.
                while i < events.len() && abs_f64(events[i].0 - c) <= 1.0e-12 && events[i].1 < 0 {
                    ended += 1;
                    i += 1;
                }
                // Candidate plane right at `c` (between intervals ending at <= c and starting at >= c).
                let neg = ended;
                let pos = len.saturating_sub(started);
                let splits = started.saturating_sub(ended);
                let left = neg + splits;
                let right = pos + splits;
                if left < len && right < len {
                    let score = split_candidate_penalty(splits, len, prefer_zero_split)
                        + (left.abs_diff(right) as f64) * 0.35
                        + if left == 0 || right == 0 {
                            (len as f64) * 0.25
                        } else {
                            0.0
                        };
                    if score < best_sweep_score {
                        best_sweep_score = score;
                        best_sweep_pos = Some(c);
                    }
                }
                // Now consume all remaining events at `c` (tracking starts AND ends cleanly for thin slabs).
                while i < events.len() && abs_f64(events[i].0 - c) <= 1.0e-12 {
                    if events[i].1 > 0 {
                        started += 1;
                    } else {
                        ended += 1;
                    }
                    i += 1;
                }
                // Test exact midpoint of the gap (c, next_c) if a gap exists (overflow-safe).
                if i < events.len() {
                    let next_c = events[i].0;
                    if 0.5 * next_c - 0.5 * c > 0.5e-9 {
                        let mid = 0.5 * c + 0.5 * next_c;
                        let neg_m = ended;
                        let pos_m = len.saturating_sub(started);
                        let splits_m = started.saturating_sub(ended);
                        let left_m = neg_m + splits_m;
                        let right_m = pos_m + splits_m;
                        if left_m < len && right_m < len {
                            let score = split_candidate_penalty(splits_m, len, prefer_zero_split)
                                + (left_m.abs_diff(right_m) as f64) * 0.35
                                + if left_m == 0 || right_m == 0 {
                                    (len as f64) * 0.25
                                } else {
                                    0.0
                                };
                            if score < best_sweep_score {
                                best_sweep_score = score;
                                best_sweep_pos = Some(mid);
                            }
                        }
                    }
                }
            }

            if let Some(pos_val) = best_sweep_pos
                && let Some(ev) =
                    evaluate_candidate(entries, axis_plane(axis, pos_val), prefer_zero_split)
                && best.is_none_or(|b| ev.score < b.score)
            {
                best = Some(ev);
            }
        } else {
            // O(len) binned sweep to locate minimum-split plane along `axis` (overflow-safe).
            let b_cnt = bins.min(32);
            let mut end_counts = [0usize; 32];
            let mut start_counts = [0usize; 32];

            for e in entries {
                let emin = vec3_axis(e.aabb.min, axis);
                let emax = vec3_axis(e.aabb.max, axis);
                let f0 = ((0.5 * emin - 0.5 * lo) / half_span) * (b_cnt as f64);
                let f1 = ((0.5 * emax - 0.5 * lo) / half_span) * (b_cnt as f64);
                let b0 = (f0 as isize).clamp(0, (b_cnt - 1) as isize) as usize;
                let b1 = (f1 as isize).clamp(0, (b_cnt - 1) as isize) as usize;
                start_counts[b0] += 1;
                end_counts[b1] += 1;
            }

            let mut best_bin = 1usize;
            let mut best_bin_score = f64::INFINITY;
            let mut ended_before = 0usize;
            let mut started_before = 0usize;
            for b in 1..b_cnt {
                ended_before += end_counts[b - 1];
                started_before += start_counts[b - 1];
                let neg = ended_before;
                let pos = len.saturating_sub(started_before);
                let splits = started_before.saturating_sub(ended_before);
                let left = neg + splits;
                let right = pos + splits;
                if left < len && right < len {
                    let score = split_candidate_penalty(splits, len, prefer_zero_split)
                        + (left.abs_diff(right) as f64) * 0.35;
                    if score < best_bin_score {
                        best_bin_score = score;
                        best_bin = b;
                    }
                }
            }

            let t_bin = (best_bin as f64) / (b_cnt as f64);
            let split_pos = lo * (1.0 - t_bin) + hi * t_bin;
            if let Some(ev) =
                evaluate_candidate(entries, axis_plane(axis, split_pos), prefer_zero_split)
                && best.is_none_or(|b| ev.score < b.score)
            {
                best = Some(ev);
            }
            // Also test centroid midpoint for robust balance (overflow-safe).
            let mid = 0.5 * lo + 0.5 * hi;
            if let Some(ev) = evaluate_candidate(entries, axis_plane(axis, mid), prefer_zero_split)
                && best.is_none_or(|b| ev.score < b.score)
            {
                best = Some(ev);
            }
        }
    }

    best
}

/// Honest analytical occlusion classification for a 3D Render BSP scene (`VUX-STRESS-06`).
#[cfg(feature = "alloc")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BspOcclusionBound {
    /// Every primitive is an exact planar 2D/2.5D slab or curve with zero intersecting curved volumes:
    /// guarantees zero-inversion back-to-front painter's order with `0 B` Z-buffer.
    ExactPlanarZeroInversion,
    /// Scene contains 3D convex SDF primitives or thick opaque slabs with non-interlocking hulls:
    /// bounded convex painter's order without requiring volumetric subdivision.
    BoundedConvexProxy {
        non_planar_count: usize,
        thick_slab_count: usize,
        overlapping_pairs: usize,
    },
    /// Scene contains interlocking non-convex curved SDFs (`Torus`) or strictly interpenetrating
    /// 3D curved SDFs / intersecting thick translucent slabs where single-plane BSP separation is
    /// geometrically insufficient and volumetric subdivision / CSG splitting is required.
    RequiresVolumetricSubdivision {
        offending_prims: Vec<u32>,
    },
}

/// Owned host `f64` Tier 2 Z-Buffer-Free 3D Render BSP (`VUX-SPEC-03` §3.3.3).
#[cfg(feature = "alloc")]
#[derive(Debug, Clone)]
pub struct RenderBsp3D {
    pub nodes: Vec<RenderBspNode>,
    pub coplanar_prim_refs: Vec<u32>,
    pub root: u32,
    pub max_depth: u8,
    pub split_expansion_ratio: f64,
}

#[cfg(feature = "alloc")]
impl RenderBsp3D {
    /// Classifies the exact occlusion bound of `prims` under Z-buffer-free single-plane BSP sorting
    /// (`VUX-STRESS-06`), explicitly distinguishing planar 2.5D UI scenes (`ExactPlanarZeroInversion`),
    /// disjoint convex 3D proxies (`BoundedConvexProxy`), and interlocking curved SDFs or crossing
    /// thick translucent slabs (`RequiresVolumetricSubdivision`).
    pub fn classify_occlusion_bound(prims: &[RenderPrimitive]) -> Result<BspOcclusionBound, VuxError> {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum PrimClass {
            Planar,
            ThickSlab { opaque: bool },
            ConvexCurved,
            NonConvexTorus,
        }

        let mut classes = Vec::with_capacity(prims.len());
        let mut non_planar_count = 0usize;
        let mut thick_slab_count = 0usize;

        for p in prims {
            p.aabb.min.require_finite()?;
            p.aabb.max.require_finite()?;
            let cls = match p.geom {
                PrimitiveGeom::Line(_)
                | PrimitiveGeom::QuadBezier(_)
                | PrimitiveGeom::CubicBezier(_)
                | PrimitiveGeom::RationalArc(_)
                | PrimitiveGeom::Superellipse(_)
                | PrimitiveGeom::ColorSlice2D { .. } => PrimClass::Planar,
                PrimitiveGeom::QuadPanel { thickness, .. } => {
                    if abs_f64(thickness) <= 2.0e-4 {
                        PrimClass::Planar
                    } else {
                        thick_slab_count += 1;
                        PrimClass::ThickSlab {
                            opaque: p.material.opaque,
                        }
                    }
                }
                PrimitiveGeom::ExtrudedRoundedRect { half_depth_z, .. }
                | PrimitiveGeom::ClosedContour2D { half_depth_z, .. } => {
                    if abs_f64(half_depth_z) <= 1.0e-4 {
                        PrimClass::Planar
                    } else {
                        thick_slab_count += 1;
                        PrimClass::ThickSlab {
                            opaque: p.material.opaque,
                        }
                    }
                }
                PrimitiveGeom::Torus { .. } => {
                    non_planar_count += 1;
                    PrimClass::NonConvexTorus
                }
                PrimitiveGeom::Sphere { .. }
                | PrimitiveGeom::RoundedBox { .. }
                | PrimitiveGeom::Capsule { .. }
                | PrimitiveGeom::Superquadric { .. } => {
                    non_planar_count += 1;
                    PrimClass::ConvexCurved
                }
            };
            classes.push(cls);
        }

        if non_planar_count == 0 && thick_slab_count == 0 {
            return Ok(BspOcclusionBound::ExactPlanarZeroInversion);
        }

        let mut overlapping_pairs = 0usize;
        let mut offending_prims: Vec<u32> = Vec::new();
        let mut push_offender = |id: u32| {
            if !offending_prims.contains(&id) {
                offending_prims.push(id);
            }
        };

        const OVERLAP_EPS: f64 = 1.0e-5;
        let n = prims.len();
        for i in 0..n {
            if classes[i] == PrimClass::Planar {
                continue;
            }
            let a = prims[i].aabb;
            for j in (i + 1)..n {
                let b = prims[j].aabb;
                let ox = a.max.x.min(b.max.x) - a.min.x.max(b.min.x);
                let oy = a.max.y.min(b.max.y) - a.min.y.max(b.min.y);
                let oz = a.max.z.min(b.max.z) - a.min.z.max(b.min.z);
                if ox <= OVERLAP_EPS || oy <= OVERLAP_EPS || oz <= OVERLAP_EPS {
                    continue;
                }
                overlapping_pairs += 1;
                let requires_vol = match (classes[i], classes[j]) {
                    // Interlocking non-convex torus overlapping any primitive cannot be separated by a single plane.
                    (PrimClass::NonConvexTorus, _) | (_, PrimClass::NonConvexTorus) => true,
                    // Interpenetrating curved 3D SDFs have no planar separator.
                    (PrimClass::ConvexCurved, PrimClass::ConvexCurved) => true,
                    // Intersecting thick translucent slabs cannot be cleanly painter-sorted without volumetric split.
                    (PrimClass::ThickSlab { opaque: false }, PrimClass::ThickSlab { .. })
                    | (PrimClass::ThickSlab { .. }, PrimClass::ThickSlab { opaque: false })
                    | (PrimClass::ThickSlab { opaque: false }, PrimClass::ConvexCurved)
                    | (PrimClass::ConvexCurved, PrimClass::ThickSlab { opaque: false }) => true,
                    _ => false,
                };
                if requires_vol {
                    push_offender(prims[i].id);
                    push_offender(prims[j].id);
                }
            }
        }

        if !offending_prims.is_empty() {
            offending_prims.sort_unstable();
            Ok(BspOcclusionBound::RequiresVolumetricSubdivision { offending_prims })
        } else {
            Ok(BspOcclusionBound::BoundedConvexProxy {
                non_planar_count,
                thick_slab_count,
                overlapping_pairs,
            })
        }
    }

    /// Builds a static Tier 2 3D Render BSP and returns its verified [`BspOcclusionBound`].
    pub fn build_static_with_bound(
        prims: &[RenderPrimitive],
        max_split_factor: f64,
    ) -> Result<(Self, BspOcclusionBound), VuxError> {
        let bound = Self::classify_occlusion_bound(prims)?;
        let bsp = Self::build_static(prims, max_split_factor)?;
        Ok((bsp, bound))
    }

    /// Returns a zero-copy `RenderBspSlice<'_>` view for rendering and traversal.
    #[inline]
    pub fn as_slice(&self) -> RenderBspSlice<'_> {
        RenderBspSlice {
            nodes: &self.nodes,
            coplanar_prim_refs: &self.coplanar_prim_refs,
            root: self.root,
            max_depth: self.max_depth,
        }
    }

    /// Builds a static Tier 2 3D Render BSP using SAH + planar auto-partitioning with
    /// explicit split budget `max_split_factor` and hard depth cap `MAX_RENDER_BSP_DEPTH = 64`.
    pub fn build_static(
        prims: &[RenderPrimitive],
        max_split_factor: f64,
    ) -> Result<Self, VuxError> {
        Self::build_static_inner(prims, max_split_factor, false)
    }

    /// Builds a layered 2.5D UI Tier 2 Render BSP that prioritizes 0-split separating planes
    /// before spatial splits so full-viewport backdrop slabs never duplicate across foreground partitions.
    pub fn build_layered(
        prims: &[RenderPrimitive],
        max_split_factor: f64,
    ) -> Result<Self, VuxError> {
        Self::build_static_inner(prims, max_split_factor, true)
    }

    fn build_static_inner(
        prims: &[RenderPrimitive],
        max_split_factor: f64,
        prefer_zero_split: bool,
    ) -> Result<Self, VuxError> {
        require_finite(max_split_factor)?;
        if max_split_factor < 1.0 {
            return Err(VuxError::InvalidDimension);
        }
        if prims.is_empty() {
            return Ok(Self {
                nodes: Vec::new(),
                coplanar_prim_refs: Vec::new(),
                root: INVALID_NODE_IDX,
                max_depth: 0,
                split_expansion_ratio: 1.0,
            });
        }

        let mut entries = Vec::with_capacity(prims.len());
        for (i, p) in prims.iter().enumerate() {
            entries.push(extract_build_entry(i as u32, p)?);
        }

        let max_extra_splits = ((prims.len() as f64) * (max_split_factor - 1.0))
            .max(0.0) as usize;
        Self::build_internal(entries, prims.len(), max_extra_splits, true, 16, prefer_zero_split)
    }

    /// Fast `O(K log K)` Tier 2 Render BSP builder optimized for live Stiefel-orbiting
    /// superquadric leaf hulls (`<= 4.0 ms` for `K = 512`).
    pub fn build_stiefel_leaves(prims: &[RenderPrimitive]) -> Result<Self, VuxError> {
        build_stiefel_aabb_internal(prims)
    }

    fn build_internal(
        root_entries: Vec<BuildEntry>,
        orig_prim_count: usize,
        mut remaining_split_budget: usize,
        allow_oblique_planes: bool,
        sah_bins: usize,
        prefer_zero_split_root: bool,
    ) -> Result<Self, VuxError> {
        let mut nodes: Vec<RenderBspNode> = Vec::with_capacity(orig_prim_count.saturating_mul(2));
        let mut coplanar_prim_refs: Vec<u32> = Vec::with_capacity(orig_prim_count);
        let mut max_depth_seen: u8 = 0;
        let mut next_leaf_id: u32 = 0;

        enum ParentLink {
            Root,
            Neg(u32),
            Pos(u32),
        }

        struct WorkItem {
            entries: Vec<BuildEntry>,
            depth: u8,
            link: ParentLink,
        }

        let mut root_idx: u32 = INVALID_NODE_IDX;
        let mut work = Vec::with_capacity(64);
        let mut sweep_events: Vec<(f64, i8)> = Vec::with_capacity(128);
        work.push(WorkItem {
            entries: root_entries,
            depth: 0,
            link: ParentLink::Root,
        });

        while let Some(item) = work.pop() {
            let entries = item.entries;
            if entries.is_empty() {
                continue;
            }
            let level = item.depth.saturating_add(1);
            if level > max_depth_seen {
                max_depth_seen = level;
            }

            let node_idx = nodes.len() as u32;
            match item.link {
                ParentLink::Root => root_idx = node_idx,
                ParentLink::Neg(p) => nodes[p as usize].neg_child = node_idx,
                ParentLink::Pos(p) => nodes[p as usize].pos_child = node_idx,
            }

            // Base case: single primitive or hard depth limit reached -> leaf node.
            if entries.len() == 1 || (item.depth as usize + 1) >= MAX_RENDER_BSP_DEPTH {
                let plane = entries[0].own_plane.unwrap_or_else(|| {
                    let c = entries[0].aabb.center();
                    Plane3D {
                        normal: Vec3::Z,
                        dist: c.z,
                    }
                });
                let start = u32::try_from(coplanar_prim_refs.len()).map_err(|_| {
                    VuxError::ResourceLimitExceeded {
                        limit: u32::MAX as usize,
                        requested: coplanar_prim_refs.len(),
                    }
                })?;
                let count = u16::try_from(entries.len()).map_err(|_| {
                    VuxError::ResourceLimitExceeded {
                        limit: u16::MAX as usize,
                        requested: entries.len(),
                    }
                })?;
                for e in &entries {
                    coplanar_prim_refs.push(e.prim_idx);
                }
                let leaf_id = next_leaf_id;
                next_leaf_id = next_leaf_id.saturating_add(1);
                nodes.push(RenderBspNode::new(
                    plane,
                    INVALID_NODE_IDX,
                    INVALID_NODE_IDX,
                    start,
                    count,
                    leaf_id,
                ));
                continue;
            }

            // Select best splitting plane: axis SAH + optional planar primitive auto-partitioning.
            let prefer_zero_split = prefer_zero_split_root && item.depth < 32;
            let mut best = find_best_axis_candidate(
                &entries,
                sah_bins,
                prefer_zero_split,
                &mut sweep_events,
            );

            let need_oblique = allow_oblique_planes
                && best.is_none_or(|b| b.splits > 0 || entries.len() <= 24);
            if need_oblique {
                // Deterministically sample up to 16 planar primitive planes.
                let mut planar_indices = Vec::new();
                for (idx, e) in entries.iter().enumerate() {
                    if e.own_plane.is_some() {
                        planar_indices.push(idx);
                    }
                }
                if !planar_indices.is_empty() {
                    let max_samples = 16usize;
                    let step = (planar_indices.len() / max_samples).max(1);
                    let mut sampled = 0usize;
                    let mut i = 0usize;
                    while i < planar_indices.len() && sampled < max_samples {
                        if let Some(plane) = entries[planar_indices[i]].own_plane
                            && let Some(ev) = evaluate_candidate(&entries, plane, prefer_zero_split)
                            && best.is_none_or(|b| ev.score < b.score)
                        {
                            best = Some(ev);
                        }
                        i += step;
                        sampled += 1;
                    }
                }
            }

            // Enforce split expansion budget.
            let chosen = match best {
                Some(ev) if ev.splits <= remaining_split_budget => Some(ev),
                _ => None,
            };

            if let Some(ev) = chosen {
                // Special case: all primitives are coplanar on `ev.plane`.
                if ev.coplanar == entries.len() {
                    let start = u32::try_from(coplanar_prim_refs.len()).map_err(|_| {
                        VuxError::ResourceLimitExceeded {
                            limit: u32::MAX as usize,
                            requested: coplanar_prim_refs.len(),
                        }
                    })?;
                    let count = u16::try_from(entries.len()).map_err(|_| {
                        VuxError::ResourceLimitExceeded {
                            limit: u16::MAX as usize,
                            requested: entries.len(),
                        }
                    })?;
                    for e in &entries {
                        coplanar_prim_refs.push(e.prim_idx);
                    }
                    let leaf_id = next_leaf_id;
                    next_leaf_id = next_leaf_id.saturating_add(1);
                    nodes.push(RenderBspNode::new(
                        ev.plane,
                        INVALID_NODE_IDX,
                        INVALID_NODE_IDX,
                        start,
                        count,
                        leaf_id,
                    ));
                    continue;
                }

                remaining_split_budget = remaining_split_budget.saturating_sub(ev.splits);
                let eps = 1.0e-6 * (1.0 + abs_f64(ev.plane.dist));
                let mut neg_list = Vec::with_capacity(ev.neg + ev.splits);
                let mut pos_list = Vec::with_capacity(ev.pos + ev.splits);
                let mut coplanar_ids = Vec::with_capacity(ev.coplanar);

                for e in entries {
                    match classify_entry(&e, &ev.plane, eps) {
                        PlaneSide::Coplanar => coplanar_ids.push(e.prim_idx),
                        PlaneSide::Neg => neg_list.push(e),
                        PlaneSide::Pos => pos_list.push(e),
                        PlaneSide::Straddle => {
                            if let Some(verts) = e.planar_verts {
                                let (nv, pv) = split_polygon_by_plane(&verts, &ev.plane, eps);
                                if nv.len() >= 3 {
                                    let naabb = aabb_from_points(&nv, e.aabb);
                                    neg_list.push(BuildEntry {
                                        prim_idx: e.prim_idx,
                                        aabb: naabb,
                                        planar_verts: Some(nv),
                                        own_plane: e.own_plane,
                                    });
                                }
                                if pv.len() >= 3 {
                                    let paabb = aabb_from_points(&pv, e.aabb);
                                    pos_list.push(BuildEntry {
                                        prim_idx: e.prim_idx,
                                        aabb: paabb,
                                        planar_verts: Some(pv),
                                        own_plane: e.own_plane,
                                    });
                                }
                            } else {
                                let (naabb, paabb) = split_aabb_by_plane(&e.aabb, &ev.plane, eps);
                                neg_list.push(BuildEntry {
                                    prim_idx: e.prim_idx,
                                    aabb: naabb,
                                    planar_verts: None,
                                    own_plane: e.own_plane,
                                });
                                pos_list.push(BuildEntry {
                                    prim_idx: e.prim_idx,
                                    aabb: paabb,
                                    planar_verts: None,
                                    own_plane: e.own_plane,
                                });
                            }
                        }
                    }
                }

                let start = u32::try_from(coplanar_prim_refs.len()).map_err(|_| {
                    VuxError::ResourceLimitExceeded {
                        limit: u32::MAX as usize,
                        requested: coplanar_prim_refs.len(),
                    }
                })?;
                let count = u16::try_from(coplanar_ids.len()).map_err(|_| {
                    VuxError::ResourceLimitExceeded {
                        limit: u16::MAX as usize,
                        requested: coplanar_ids.len(),
                    }
                })?;
                for &id in &coplanar_ids {
                    coplanar_prim_refs.push(id);
                }
                let leaf_id = if neg_list.is_empty() && pos_list.is_empty() {
                    let id = next_leaf_id;
                    next_leaf_id = next_leaf_id.saturating_add(1);
                    id
                } else {
                    INVALID_NODE_IDX
                };
                nodes.push(RenderBspNode::new(
                    ev.plane,
                    INVALID_NODE_IDX,
                    INVALID_NODE_IDX,
                    start,
                    count,
                    leaf_id,
                ));

                // Push children onto explicit iterative stack (pos first so neg processes first).
                if !pos_list.is_empty() {
                    work.push(WorkItem {
                        entries: pos_list,
                        depth: item.depth + 1,
                        link: ParentLink::Pos(node_idx),
                    });
                }
                if !neg_list.is_empty() {
                    work.push(WorkItem {
                        entries: neg_list,
                        depth: item.depth + 1,
                        link: ParentLink::Neg(node_idx),
                    });
                }
            } else {
                // Split budget exhausted (adversarial Paterson-Yao scene):
                // Attempt zero-split centroid bisection along widest centroid axis so depth remains
                // balanced without violating `max_split_factor`.
                let mut c_min = entries[0].aabb.center();
                let mut c_max = c_min;
                for e in &entries[1..] {
                    let c = e.aabb.center();
                    c_min = c_min.min(c);
                    c_max = c_max.max(c);
                }
                let half_spans = [
                    0.5 * c_max.x - 0.5 * c_min.x,
                    0.5 * c_max.y - 0.5 * c_min.y,
                    0.5 * c_max.z - 0.5 * c_min.z,
                ];
                let mut axis = 0usize;
                if half_spans[1] > half_spans[axis] {
                    axis = 1;
                }
                if half_spans[2] > half_spans[axis] {
                    axis = 2;
                }

                if half_spans[axis] > 0.5e-12 && half_spans[axis].is_finite() {
                    let mut keyed: Vec<(f64, BuildEntry)> = entries
                        .into_iter()
                        .map(|e| (vec3_axis(e.aabb.center(), axis), e))
                        .collect();
                    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let mid = keyed.len() / 2;
                    let split_d = 0.5 * keyed[mid - 1].0 + 0.5 * keyed[mid].0;
                    let right_part = keyed.split_off(mid);
                    let neg_list: Vec<BuildEntry> = keyed.into_iter().map(|(_, e)| e).collect();
                    let pos_list: Vec<BuildEntry> = right_part.into_iter().map(|(_, e)| e).collect();
                    nodes.push(RenderBspNode::new(
                        axis_plane(axis, split_d),
                        INVALID_NODE_IDX,
                        INVALID_NODE_IDX,
                        0,
                        0,
                        INVALID_NODE_IDX,
                    ));
                    work.push(WorkItem {
                        entries: pos_list,
                        depth: item.depth + 1,
                        link: ParentLink::Pos(node_idx),
                    });
                    work.push(WorkItem {
                        entries: neg_list,
                        depth: item.depth + 1,
                        link: ParentLink::Neg(node_idx),
                    });
                } else {
                    // Coincident centroids: emit as coplanar leaf.
                    let plane = entries[0].own_plane.unwrap_or_else(|| {
                        let c = entries[0].aabb.center();
                        Plane3D {
                            normal: Vec3::Z,
                            dist: c.z,
                        }
                    });
                    let start = u32::try_from(coplanar_prim_refs.len()).map_err(|_| {
                        VuxError::ResourceLimitExceeded {
                            limit: u32::MAX as usize,
                            requested: coplanar_prim_refs.len(),
                        }
                    })?;
                    let count = u16::try_from(entries.len()).map_err(|_| {
                        VuxError::ResourceLimitExceeded {
                            limit: u16::MAX as usize,
                            requested: entries.len(),
                        }
                    })?;
                    for e in &entries {
                        coplanar_prim_refs.push(e.prim_idx);
                    }
                    let leaf_id = next_leaf_id;
                    next_leaf_id = next_leaf_id.saturating_add(1);
                    nodes.push(RenderBspNode::new(
                        plane,
                        INVALID_NODE_IDX,
                        INVALID_NODE_IDX,
                        start,
                        count,
                        leaf_id,
                    ));
                }
            }
        }

        let ratio = (coplanar_prim_refs.len() as f64) / (orig_prim_count.max(1) as f64);
        Ok(Self {
            nodes,
            coplanar_prim_refs,
            root: root_idx,
            max_depth: max_depth_seen,
            split_expansion_ratio: ratio,
        })
    }

    /// Two-Level Static-Backdrop + Dynamic-Object 60 FPS traversal (`VUX-SPEC-03` §3.3.3).
    ///
    /// Inserts non-top-layer `dynamics` into static BSP leaf/empty-child slots in
    /// `O(n_dyn * h)` time without rebuilding the static tree, locally resolves multi-dynamic
    /// buckets, and orders `is_top_layer` modals/popovers strictly above (BTF) or before (FTB)
    /// the static scene by `layer_order`.
    pub fn traverse_two_level<F: FnMut(u32)>(
        &self,
        eye: Vec3,
        order: BspTraverseOrder,
        _prims: &[RenderPrimitive],
        dynamics: &[DynamicSlab],
        mut emit: F,
    ) {
        if !eye.is_finite() {
            return;
        }
        if dynamics.is_empty() {
            self.as_slice().traverse_f64(eye, order, emit);
            return;
        }

        // Separate normal 3D dynamic slabs from HTML top-layer slabs (<dialog>/popover).
        let mut normal_dyn: Vec<&DynamicSlab> = Vec::new();
        let mut top_dyn: Vec<&DynamicSlab> = Vec::new();
        for d in dynamics {
            if !d.aabb.min.is_finite() || !d.aabb.max.is_finite() {
                continue;
            }
            if d.is_top_layer {
                top_dyn.push(d);
            } else {
                normal_dyn.push(d);
            }
        }
        top_dyn.sort_by_key(|d| (d.layer_order, d.prim_index));

        // In FrontToBack mode, top-layer occluders are nearest and emit FIRST (descending order).
        if order == BspTraverseOrder::FrontToBack {
            for d in top_dyn.iter().rev() {
                emit(d.prim_index);
            }
        }

        // If no static nodes exist, sort normal dynamics by eye distance directly.
        if self.nodes.is_empty() || self.root == INVALID_NODE_IDX {
            emit_dynamic_bucket(&normal_dyn, eye, order, &mut emit);
            if order == BspTraverseOrder::BackToFront {
                for d in &top_dyn {
                    emit(d.prim_index);
                }
            }
            return;
        }

        // Insert each normal dynamic slab into its containing static BSP empty-child slot(s).
        // Slot encoding: 0 = neg empty child, 1 = coplanar, 2 = pos empty child.
        let mut placements: Vec<(u32, u8, usize)> = Vec::with_capacity(normal_dyn.len() * 2);
        let mut desc_stack: Vec<(u32, Aabb3D, u8)> = Vec::with_capacity(16);

        for (dyn_i, d) in normal_dyn.iter().enumerate() {
            desc_stack.clear();
            desc_stack.push((self.root, d.aabb, 0));
            let mut split_count = 0u8;

            while let Some((node_idx, cur_aabb, depth)) = desc_stack.pop() {
                let idx = node_idx as usize;
                if idx >= self.nodes.len() || (depth as usize) >= MAX_RENDER_BSP_DEPTH {
                    continue;
                }
                let node = &self.nodes[idx];
                let eps = 1.0e-6 * (1.0 + abs_f64(node.plane.dist));
                let (s_min, s_max) = aabb_signed_range(&cur_aabb, &node.plane);

                if s_max <= eps && s_min >= -eps {
                    placements.push((node_idx, 1, dyn_i));
                } else if s_max <= eps {
                    if node.neg_child != INVALID_NODE_IDX {
                        desc_stack.push((node.neg_child, cur_aabb, depth + 1));
                    } else {
                        placements.push((node_idx, 0, dyn_i));
                    }
                } else if s_min >= -eps {
                    if node.pos_child != INVALID_NODE_IDX {
                        desc_stack.push((node.pos_child, cur_aabb, depth + 1));
                    } else {
                        placements.push((node_idx, 2, dyn_i));
                    }
                } else if split_count < 4 {
                    // Straddling a static splitting plane: clip slab cleanly to both sides.
                    split_count += 1;
                    let (naabb, paabb) = split_aabb_by_plane(&cur_aabb, &node.plane, eps);
                    if node.neg_child != INVALID_NODE_IDX {
                        desc_stack.push((node.neg_child, naabb, depth + 1));
                    } else {
                        placements.push((node_idx, 0, dyn_i));
                    }
                    if node.pos_child != INVALID_NODE_IDX {
                        desc_stack.push((node.pos_child, paabb, depth + 1));
                    } else {
                        placements.push((node_idx, 2, dyn_i));
                    }
                } else {
                    // Cap dynamic split expansion: route by slab center.
                    let sc = node.plane.signed_distance(cur_aabb.center());
                    if sc < 0.0 {
                        if node.neg_child != INVALID_NODE_IDX {
                            desc_stack.push((node.neg_child, cur_aabb, depth + 1));
                        } else {
                            placements.push((node_idx, 0, dyn_i));
                        }
                    } else if node.pos_child != INVALID_NODE_IDX {
                        desc_stack.push((node.pos_child, cur_aabb, depth + 1));
                    } else {
                        placements.push((node_idx, 2, dyn_i));
                    }
                }
            }
        }

        placements.sort_by_key(|&(n, s, di)| (n, s, di));

        let emit_slot = |node_idx: u32, slot: u8, emit: &mut F| {
            let start = placements.partition_point(|&(n, s, _)| (n, s) < (node_idx, slot));
            if start >= placements.len()
                || placements[start].0 != node_idx
                || placements[start].1 != slot
            {
                return;
            }
            let mut end = start + 1;
            while end < placements.len()
                && placements[end].0 == node_idx
                && placements[end].1 == slot
            {
                end += 1;
            }
            if end - start == 1 {
                emit(normal_dyn[placements[start].2].prim_index);
            } else {
                let mut bucket = Vec::with_capacity(end - start);
                for &(_, _, di) in &placements[start..end] {
                    bucket.push(normal_dyn[di]);
                }
                emit_dynamic_bucket(&bucket, eye, order, emit);
            }
        };

        // Iterative explicit-stack two-level traversal (`h <= 64`).
        #[derive(Clone, Copy)]
        struct DynFrame {
            node_idx: u32,
            second_child: u32,
            second_slot: u8,
            depth: u8,
        }
        const EMPTY_FRAME: DynFrame = DynFrame {
            node_idx: INVALID_NODE_IDX,
            second_child: INVALID_NODE_IDX,
            second_slot: 0,
            depth: 0,
        };

        let mut stack = [EMPTY_FRAME; MAX_RENDER_BSP_DEPTH];
        let mut sp = 0usize;
        let mut cur = self.root;
        let mut cur_depth: u8 = 0;
        let mut visited = 0usize;
        let max_visits = self.nodes.len().saturating_mul(2).saturating_add(1);

        loop {
            while cur != INVALID_NODE_IDX {
                let idx = cur as usize;
                if idx >= self.nodes.len()
                    || (cur_depth as usize) >= MAX_RENDER_BSP_DEPTH
                    || visited >= max_visits
                {
                    break;
                }
                visited += 1;
                let node = &self.nodes[idx];
                let s = node.plane.signed_distance(eye);

                let (first, first_slot, second, second_slot) = match order {
                    BspTraverseOrder::BackToFront => {
                        if s >= 0.0 {
                            (node.neg_child, 0u8, node.pos_child, 2u8)
                        } else {
                            (node.pos_child, 2u8, node.neg_child, 0u8)
                        }
                    }
                    BspTraverseOrder::FrontToBack => {
                        if s >= 0.0 {
                            (node.pos_child, 2u8, node.neg_child, 0u8)
                        } else {
                            (node.neg_child, 0u8, node.pos_child, 2u8)
                        }
                    }
                };

                let next_depth = cur_depth.saturating_add(1);
                if first != INVALID_NODE_IDX
                    && (next_depth as usize) < MAX_RENDER_BSP_DEPTH
                    && sp < MAX_RENDER_BSP_DEPTH
                {
                    stack[sp] = DynFrame {
                        node_idx: cur,
                        second_child: second,
                        second_slot,
                        depth: cur_depth,
                    };
                    sp += 1;
                    cur = first;
                    cur_depth = next_depth;
                } else {
                    if first == INVALID_NODE_IDX {
                        emit_slot(cur, first_slot, &mut emit);
                    }
                    match order {
                        BspTraverseOrder::BackToFront => {
                            self.as_slice().emit_coplanar(node, order, &mut emit);
                            emit_slot(cur, 1, &mut emit);
                        }
                        BspTraverseOrder::FrontToBack => {
                            emit_slot(cur, 1, &mut emit);
                            self.as_slice().emit_coplanar(node, order, &mut emit);
                        }
                    }
                    if second == INVALID_NODE_IDX {
                        emit_slot(cur, second_slot, &mut emit);
                        cur = INVALID_NODE_IDX;
                    } else {
                        cur = second;
                        cur_depth = next_depth;
                    }
                }
            }

            if sp == 0 {
                break;
            }
            sp -= 1;
            let frame = stack[sp];
            let f_idx = frame.node_idx as usize;
            if f_idx < self.nodes.len() {
                match order {
                    BspTraverseOrder::BackToFront => {
                        self.as_slice().emit_coplanar(&self.nodes[f_idx], order, &mut emit);
                        emit_slot(frame.node_idx, 1, &mut emit);
                    }
                    BspTraverseOrder::FrontToBack => {
                        emit_slot(frame.node_idx, 1, &mut emit);
                        self.as_slice().emit_coplanar(&self.nodes[f_idx], order, &mut emit);
                    }
                }
            }
            if visited >= max_visits {
                cur = INVALID_NODE_IDX;
            } else if frame.second_child == INVALID_NODE_IDX {
                emit_slot(frame.node_idx, frame.second_slot, &mut emit);
                cur = INVALID_NODE_IDX;
            } else {
                cur = frame.second_child;
                cur_depth = frame.depth.saturating_add(1);
            }
        }

        // In BackToFront mode, top-layer slabs emit LAST (ascending layer_order = painted on top).
        if order == BspTraverseOrder::BackToFront {
            for d in &top_dyn {
                emit(d.prim_index);
            }
        }
    }

    /// Convenience per-frame 60 FPS dynamic update emitting ordered primitive indices into `out_order`.
    pub fn update_dynamic_primitives(
        &self,
        eye: Vec3,
        order: BspTraverseOrder,
        prims: &[RenderPrimitive],
        dynamics: &[DynamicSlab],
        out_order: &mut Vec<u32>,
    ) {
        out_order.clear();
        self.traverse_two_level(eye, order, prims, dynamics, |idx| out_order.push(idx));
    }

    /// Quantizes this host `f64` Tier 2 BSP into pure-integer `Q2.30`/`Q16.16` buffers for Class 0/1A.
    ///
    /// Rejects scenes exceeding `u16::MAX - 1` nodes/refs or coordinates outside `D_Q = [-128, +128]`.
    pub fn quantize_to_q30(
        &self,
    ) -> Result<(Vec<RenderBspNodeQ30>, Vec<u16>, u16, u8), VuxError> {
        self.quantize_to_q30_rebased(Vec3::ZERO, 1.0)
    }

    /// Rebased variant of [`Self::quantize_to_q30`] mapping planes into `p' = (p - origin) * inv_scale`
    /// with `dist_rebased = (plane.dist - plane.normal.dot(origin)) * inv_scale`.
    pub fn quantize_to_q30_rebased(
        &self,
        origin: Vec3,
        inv_scale: f64,
    ) -> Result<(Vec<RenderBspNodeQ30>, Vec<u16>, u16, u8), VuxError> {
        origin.require_finite()?;
        if !inv_scale.is_finite() || inv_scale <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        if self.nodes.len() >= INVALID_NODE_U16 as usize
            || self.coplanar_prim_refs.len() >= INVALID_NODE_U16 as usize
        {
            return Err(VuxError::DomainOverflow);
        }

        let mut q_nodes = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            let nx = q30_from_f64_checked(node.plane.normal.x)?;
            let ny = q30_from_f64_checked(node.plane.normal.y)?;
            let nz = q30_from_f64_checked(node.plane.normal.z)?;
            let dist_rebased = (node.plane.dist - node.plane.normal.dot(origin)) * inv_scale;
            let dist = q16_from_f64_checked(dist_rebased)?;
            let neg_child = if node.neg_child == INVALID_NODE_IDX {
                INVALID_NODE_U16
            } else {
                u16::try_from(node.neg_child).map_err(|_| VuxError::DomainOverflow)?
            };
            let pos_child = if node.pos_child == INVALID_NODE_IDX {
                INVALID_NODE_U16
            } else {
                u16::try_from(node.pos_child).map_err(|_| VuxError::DomainOverflow)?
            };
            let coplanar_start =
                u16::try_from(node.coplanar_start).map_err(|_| VuxError::DomainOverflow)?;
            let leaf_id = if node.leaf_id == INVALID_NODE_IDX {
                INVALID_NODE_U16
            } else {
                u16::try_from(node.leaf_id).map_err(|_| VuxError::DomainOverflow)?
            };

            q_nodes.push(RenderBspNodeQ30::new(
                Plane3DQ30::new([nx, ny, nz], dist),
                neg_child,
                pos_child,
                coplanar_start,
                node.coplanar_count,
                leaf_id,
            ));
        }

        let mut q_refs = Vec::with_capacity(self.coplanar_prim_refs.len());
        for &r in &self.coplanar_prim_refs {
            q_refs.push(u16::try_from(r).map_err(|_| VuxError::DomainOverflow)?);
        }

        let q_root = if self.root == INVALID_NODE_IDX {
            INVALID_NODE_U16
        } else {
            u16::try_from(self.root).map_err(|_| VuxError::DomainOverflow)?
        };
        Ok((q_nodes, q_refs, q_root, self.max_depth))
    }

    /// Coalesces duplicate-primitive and (above bucket cap) adjacent/overlapping same-layer dynamic slabs.
    pub fn coalesce_dynamic_slabs(dynamics: &mut Vec<DynamicSlab>) -> usize {
        const DYNAMIC_BUCKET_THRESHOLD: usize = 32;
        const ADJACENT_GAP_TOL: f64 = 1.0e-3;

        let mut coalesced = 0usize;

        // Pass 1: Deduplicate identical `(prim_index, is_top_layer, layer_order)` fragments deterministically.
        let mut i = 0usize;
        while i < dynamics.len() {
            let mut j = i + 1;
            while j < dynamics.len() {
                if dynamics[j].prim_index == dynamics[i].prim_index
                    && dynamics[j].is_top_layer == dynamics[i].is_top_layer
                    && dynamics[j].layer_order == dynamics[i].layer_order
                {
                    dynamics[i].aabb = dynamics[i].aabb.union(&dynamics[j].aabb);
                    dynamics.remove(j);
                    coalesced += 1;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }

        // Pass 2: When normal dynamic buckets exceed threshold, coalesce overlapping/adjacent same-layer slabs.
        while dynamics.len() > DYNAMIC_BUCKET_THRESHOLD {
            let mut merged_any = false;
            let mut a = 0usize;
            'outer: while a < dynamics.len() {
                let mut b = a + 1;
                while b < dynamics.len() {
                    if dynamics[b].is_top_layer == dynamics[a].is_top_layer
                        && dynamics[b].layer_order == dynamics[a].layer_order
                        && aabb_intersects_or_adjacent(
                            &dynamics[a].aabb,
                            &dynamics[b].aabb,
                            ADJACENT_GAP_TOL,
                        )
                    {
                        dynamics[a].aabb = dynamics[a].aabb.union(&dynamics[b].aabb);
                        if dynamics[b].prim_index < dynamics[a].prim_index {
                            dynamics[a].prim_index = dynamics[b].prim_index;
                        }
                        dynamics.remove(b);
                        coalesced += 1;
                        merged_any = true;
                        break 'outer;
                    }
                    b += 1;
                }
                a += 1;
            }
            if !merged_any {
                break;
            }
        }

        coalesced
    }

    /// Maintains bounded split-expansion (`<= max_split_factor`) and tree depth (`<= max_depth_limit`)
    /// across multi-frame Two-Level dynamic updates (`ADR-05`).
    pub fn maintain_dynamic_stability(
        &mut self,
        static_prims: &[RenderPrimitive],
        dynamics: &mut Vec<DynamicSlab>,
        max_split_factor: f64,
        max_depth_limit: u8,
        stats: &mut DynamicBspStats,
    ) -> Result<bool, VuxError> {
        if !max_split_factor.is_finite() || max_split_factor < 1.0 || max_depth_limit == 0 {
            return Err(VuxError::InvalidDimension);
        }

        let coalesced = Self::coalesce_dynamic_slabs(dynamics);
        stats.coalesced_count += coalesced;
        stats.frames_processed += 1;

        let mut rebuilt = false;
        if self.split_expansion_ratio > max_split_factor || self.max_depth > max_depth_limit {
            *self = Self::build_static(static_prims, max_split_factor)?;
            stats.rebuild_count += 1;
            rebuilt = true;
        }

        let (dyn_placements, dyn_max_depth) = self.measure_dynamic_placements(dynamics);
        let effective_depth = self.max_depth.max(dyn_max_depth);
        let effective_split_factor = if dynamics.is_empty() {
            self.split_expansion_ratio
        } else {
            let total_refs = self.coplanar_prim_refs.len().saturating_add(dyn_placements) as f64;
            let total_inputs = static_prims.len().saturating_add(dynamics.len()).max(1) as f64;
            self.split_expansion_ratio.max(total_refs / total_inputs)
        };

        if effective_split_factor > stats.max_split_factor {
            stats.max_split_factor = effective_split_factor;
        }
        if effective_depth > stats.max_depth {
            stats.max_depth = effective_depth;
        }

        Ok(rebuilt)
    }

    fn measure_dynamic_placements(&self, dynamics: &[DynamicSlab]) -> (usize, u8) {
        let mut placements = 0usize;
        let mut max_depth_seen = 0u8;

        if self.nodes.is_empty() || self.root == INVALID_NODE_IDX {
            for d in dynamics {
                if d.aabb.min.is_finite() && d.aabb.max.is_finite() {
                    placements += 1;
                }
            }
            return (placements, 0);
        }

        let mut desc_stack: Vec<(u32, Aabb3D, u8)> = Vec::with_capacity(16);
        for d in dynamics {
            if !d.aabb.min.is_finite() || !d.aabb.max.is_finite() {
                continue;
            }
            if d.is_top_layer {
                placements += 1;
                continue;
            }
            desc_stack.clear();
            desc_stack.push((self.root, d.aabb, 0));
            let mut split_count = 0u8;

            while let Some((node_idx, cur_aabb, depth)) = desc_stack.pop() {
                let idx = node_idx as usize;
                if idx >= self.nodes.len() || (depth as usize) >= MAX_RENDER_BSP_DEPTH {
                    continue;
                }
                let level = depth.saturating_add(1);
                if level > max_depth_seen {
                    max_depth_seen = level;
                }
                let node = &self.nodes[idx];
                let eps = 1.0e-6 * (1.0 + abs_f64(node.plane.dist));
                let (s_min, s_max) = aabb_signed_range(&cur_aabb, &node.plane);

                if s_max <= eps && s_min >= -eps {
                    placements += 1;
                } else if s_max <= eps {
                    if node.neg_child != INVALID_NODE_IDX {
                        desc_stack.push((node.neg_child, cur_aabb, level));
                    } else {
                        placements += 1;
                    }
                } else if s_min >= -eps {
                    if node.pos_child != INVALID_NODE_IDX {
                        desc_stack.push((node.pos_child, cur_aabb, level));
                    } else {
                        placements += 1;
                    }
                } else if split_count < 4 {
                    split_count += 1;
                    let (naabb, paabb) = split_aabb_by_plane(&cur_aabb, &node.plane, eps);
                    if node.neg_child != INVALID_NODE_IDX {
                        desc_stack.push((node.neg_child, naabb, level));
                    } else {
                        placements += 1;
                    }
                    if node.pos_child != INVALID_NODE_IDX {
                        desc_stack.push((node.pos_child, paabb, level));
                    } else {
                        placements += 1;
                    }
                } else {
                    let sc = node.plane.signed_distance(cur_aabb.center());
                    if sc < 0.0 {
                        if node.neg_child != INVALID_NODE_IDX {
                            desc_stack.push((node.neg_child, cur_aabb, level));
                        } else {
                            placements += 1;
                        }
                    } else if node.pos_child != INVALID_NODE_IDX {
                        desc_stack.push((node.pos_child, cur_aabb, level));
                    } else {
                        placements += 1;
                    }
                }
            }
        }

        (placements, max_depth_seen)
    }
}

#[cfg(feature = "alloc")]
#[derive(Clone, Copy)]
struct StiefelAabbEntry {
    prim_idx: u32,
    aabb: Aabb3D,
}

#[cfg(feature = "alloc")]
#[derive(Clone, Copy)]
struct StiefelSplitEval {
    axis: usize,
    pos: f64,
    coplanar: usize,
    splits: usize,
    score: f64,
}

#[cfg(feature = "alloc")]
#[inline]
fn eval_stiefel_axis_pos(
    entries: &[StiefelAabbEntry],
    axis: usize,
    pos: f64,
) -> Option<StiefelSplitEval> {
    let eps = 1.0e-6 * (1.0 + abs_f64(pos));
    let mut neg = 0usize;
    let mut pos_cnt = 0usize;
    let mut coplanar = 0usize;
    let mut splits = 0usize;

    for e in entries {
        let (emin, emax) = match axis {
            0 => (e.aabb.min.x, e.aabb.max.x),
            1 => (e.aabb.min.y, e.aabb.max.y),
            _ => (e.aabb.min.z, e.aabb.max.z),
        };
        if emax - pos <= eps && emin - pos >= -eps {
            coplanar += 1;
        } else if emax - pos <= eps {
            neg += 1;
        } else if emin - pos >= -eps {
            pos_cnt += 1;
        } else {
            splits += 1;
        }
    }

    let len = entries.len();
    if coplanar == len {
        return Some(StiefelSplitEval {
            axis,
            pos,
            coplanar,
            splits: 0,
            score: -1.0e9,
        });
    }
    let left_total = neg + splits;
    let right_total = pos_cnt + splits;
    if left_total >= len || right_total >= len {
        return None;
    }

    let split_penalty = (splits as f64) * 6.0;
    let imbalance = left_total.abs_diff(right_total) as f64;
    let empty_side_penalty = if left_total == 0 || right_total == 0 {
        (len as f64) * 0.25
    } else {
        0.0
    };
    let score = split_penalty + imbalance * 0.35 + empty_side_penalty - (coplanar as f64) * 0.5;
    Some(StiefelSplitEval {
        axis,
        pos,
        coplanar,
        splits,
        score,
    })
}

#[cfg(feature = "alloc")]
fn find_best_stiefel_axis_split(
    entries: &[StiefelAabbEntry],
    events: &mut Vec<(f64, i8)>,
) -> Option<StiefelSplitEval> {
    let len = entries.len();
    if len <= 1 {
        return None;
    }

    let mut scene_min = entries[0].aabb.min;
    let mut scene_max = entries[0].aabb.max;
    for e in &entries[1..] {
        scene_min = scene_min.min(e.aabb.min);
        scene_max = scene_max.max(e.aabb.max);
    }

    let mut best: Option<StiefelSplitEval> = None;
    for axis in 0..3usize {
        let (lo, hi) = match axis {
            0 => (scene_min.x, scene_max.x),
            1 => (scene_min.y, scene_max.y),
            _ => (scene_min.z, scene_max.z),
        };
        let half_span = 0.5 * hi - 0.5 * lo;
        if half_span <= 0.5e-12 || !half_span.is_finite() {
            continue;
        }

        if len <= 8 {
            events.clear();
            for e in entries {
                let (emin, emax) = match axis {
                    0 => (e.aabb.min.x, e.aabb.max.x),
                    1 => (e.aabb.min.y, e.aabb.max.y),
                    _ => (e.aabb.min.z, e.aabb.max.z),
                };
                events.push((emin, 1));
                events.push((emax, -1));
            }
            events.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

            let mut started = 0usize;
            let mut ended = 0usize;
            let mut best_sweep_score = f64::INFINITY;
            let mut best_sweep_pos: Option<f64> = None;
            let mut i = 0usize;
            while i < events.len() {
                let c = events[i].0;
                while i < events.len() && abs_f64(events[i].0 - c) <= 1.0e-12 && events[i].1 < 0 {
                    ended += 1;
                    i += 1;
                }
                let neg = ended;
                let pos = len.saturating_sub(started);
                let splits = started.saturating_sub(ended);
                let left = neg + splits;
                let right = pos + splits;
                if left < len && right < len {
                    let score = (splits as f64) * 6.0
                        + (left.abs_diff(right) as f64) * 0.35
                        + if left == 0 || right == 0 {
                            (len as f64) * 0.25
                        } else {
                            0.0
                        };
                    if score < best_sweep_score {
                        best_sweep_score = score;
                        best_sweep_pos = Some(c);
                    }
                }
                while i < events.len() && abs_f64(events[i].0 - c) <= 1.0e-12 {
                    if events[i].1 > 0 {
                        started += 1;
                    } else {
                        ended += 1;
                    }
                    i += 1;
                }
                if i < events.len() {
                    let next_c = events[i].0;
                    if 0.5 * next_c - 0.5 * c > 0.5e-9 {
                        let mid = 0.5 * c + 0.5 * next_c;
                        let neg_m = ended;
                        let pos_m = len.saturating_sub(started);
                        let splits_m = started.saturating_sub(ended);
                        let left_m = neg_m + splits_m;
                        let right_m = pos_m + splits_m;
                        if left_m < len && right_m < len {
                            let score = (splits_m as f64) * 6.0
                                + (left_m.abs_diff(right_m) as f64) * 0.35
                                + if left_m == 0 || right_m == 0 {
                                    (len as f64) * 0.25
                                } else {
                                    0.0
                                };
                            if score < best_sweep_score {
                                best_sweep_score = score;
                                best_sweep_pos = Some(mid);
                            }
                        }
                    }
                }
            }
            if let Some(pos_val) = best_sweep_pos
                && let Some(ev) = eval_stiefel_axis_pos(entries, axis, pos_val)
                && best.is_none_or(|b| ev.score < b.score)
            {
                best = Some(ev);
            }
        } else {
            const BINS: usize = 8;
            let mut end_counts = [0usize; BINS];
            let mut start_counts = [0usize; BINS];
            for e in entries {
                let (emin, emax) = match axis {
                    0 => (e.aabb.min.x, e.aabb.max.x),
                    1 => (e.aabb.min.y, e.aabb.max.y),
                    _ => (e.aabb.min.z, e.aabb.max.z),
                };
                let f0 = ((0.5 * emin - 0.5 * lo) / half_span) * (BINS as f64);
                let f1 = ((0.5 * emax - 0.5 * lo) / half_span) * (BINS as f64);
                let b0 = (f0 as isize).clamp(0, (BINS - 1) as isize) as usize;
                let b1 = (f1 as isize).clamp(0, (BINS - 1) as isize) as usize;
                start_counts[b0] += 1;
                end_counts[b1] += 1;
            }
            let mut best_bin = 1usize;
            let mut best_bin_score = f64::INFINITY;
            let mut ended_before = 0usize;
            let mut started_before = 0usize;
            for b in 1..BINS {
                ended_before += end_counts[b - 1];
                started_before += start_counts[b - 1];
                let neg = ended_before;
                let pos = len.saturating_sub(started_before);
                let splits = started_before.saturating_sub(ended_before);
                let left = neg + splits;
                let right = pos + splits;
                if left < len && right < len {
                    let score = (splits as f64) * 6.0 + (left.abs_diff(right) as f64) * 0.35;
                    if score < best_bin_score {
                        best_bin_score = score;
                        best_bin = b;
                    }
                }
            }
            let t_bin = (best_bin as f64) / (BINS as f64);
            let split_pos = lo * (1.0 - t_bin) + hi * t_bin;
            if let Some(ev) = eval_stiefel_axis_pos(entries, axis, split_pos)
                && best.is_none_or(|b| ev.score < b.score)
            {
                best = Some(ev);
            }
            let mid = 0.5 * lo + 0.5 * hi;
            if let Some(ev) = eval_stiefel_axis_pos(entries, axis, mid)
                && best.is_none_or(|b| ev.score < b.score)
            {
                best = Some(ev);
            }
        }
    }

    best
}

#[cfg(feature = "alloc")]
fn build_stiefel_aabb_internal(prims: &[RenderPrimitive]) -> Result<RenderBsp3D, VuxError> {
    if prims.is_empty() {
        return Ok(RenderBsp3D {
            nodes: Vec::new(),
            coplanar_prim_refs: Vec::new(),
            root: INVALID_NODE_IDX,
            max_depth: 0,
            split_expansion_ratio: 1.0,
        });
    }

    let orig_prim_count = prims.len();
    let mut pool: Vec<StiefelAabbEntry> = Vec::with_capacity(orig_prim_count.saturating_mul(2));
    for (i, p) in prims.iter().enumerate() {
        p.aabb.min.require_finite()?;
        p.aabb.max.require_finite()?;
        if p.aabb.min.x > p.aabb.max.x
            || p.aabb.min.y > p.aabb.max.y
            || p.aabb.min.z > p.aabb.max.z
        {
            return Err(VuxError::InvalidDimension);
        }
        pool.push(StiefelAabbEntry {
            prim_idx: i as u32,
            aabb: p.aabb,
        });
    }

    enum ParentLink {
        Root,
        Neg(u32),
        Pos(u32),
    }

    struct WorkRange {
        start: usize,
        len: usize,
        depth: u8,
        link: ParentLink,
    }

    let mut nodes: Vec<RenderBspNode> = Vec::with_capacity(orig_prim_count.saturating_mul(2));
    let mut coplanar_prim_refs: Vec<u32> = Vec::with_capacity(orig_prim_count);
    let mut remaining_split_budget = orig_prim_count / 2;
    let mut max_depth_seen: u8 = 0;
    let mut next_leaf_id: u32 = 0;
    let mut root_idx: u32 = INVALID_NODE_IDX;

    let mut work: Vec<WorkRange> = Vec::with_capacity(64);
    work.push(WorkRange {
        start: 0,
        len: orig_prim_count,
        depth: 0,
        link: ParentLink::Root,
    });

    let mut events_buf: Vec<(f64, i8)> = Vec::with_capacity(32);
    let mut neg_tmp: Vec<StiefelAabbEntry> = Vec::with_capacity(orig_prim_count);
    let mut pos_tmp: Vec<StiefelAabbEntry> = Vec::with_capacity(orig_prim_count);

    while let Some(item) = work.pop() {
        if item.len == 0 {
            continue;
        }
        let level = item.depth.saturating_add(1);
        if level > max_depth_seen {
            max_depth_seen = level;
        }

        let node_idx = nodes.len() as u32;
        match item.link {
            ParentLink::Root => root_idx = node_idx,
            ParentLink::Neg(p) => nodes[p as usize].neg_child = node_idx,
            ParentLink::Pos(p) => nodes[p as usize].pos_child = node_idx,
        }

        if item.len == 1 || (item.depth as usize + 1) >= MAX_RENDER_BSP_DEPTH {
            let c = pool[item.start].aabb.center();
            let plane = Plane3D {
                normal: Vec3::Z,
                dist: c.z,
            };
            let start = u32::try_from(coplanar_prim_refs.len()).map_err(|_| {
                VuxError::ResourceLimitExceeded {
                    limit: u32::MAX as usize,
                    requested: coplanar_prim_refs.len(),
                }
            })?;
            let count = u16::try_from(item.len).map_err(|_| {
                VuxError::ResourceLimitExceeded {
                    limit: u16::MAX as usize,
                    requested: item.len,
                }
            })?;
            for e in &pool[item.start..item.start + item.len] {
                coplanar_prim_refs.push(e.prim_idx);
            }
            let leaf_id = next_leaf_id;
            next_leaf_id = next_leaf_id.saturating_add(1);
            nodes.push(RenderBspNode::new(
                plane,
                INVALID_NODE_IDX,
                INVALID_NODE_IDX,
                start,
                count,
                leaf_id,
            ));
            continue;
        }

        let best = {
            let slice = &pool[item.start..item.start + item.len];
            find_best_stiefel_axis_split(slice, &mut events_buf)
        };
        let chosen = match best {
            Some(ev) if ev.splits <= remaining_split_budget => Some(ev),
            _ => None,
        };

        if let Some(ev) = chosen {
            let plane = axis_plane(ev.axis, ev.pos);
            if ev.coplanar == item.len {
                let start = u32::try_from(coplanar_prim_refs.len()).map_err(|_| {
                    VuxError::ResourceLimitExceeded {
                        limit: u32::MAX as usize,
                        requested: coplanar_prim_refs.len(),
                    }
                })?;
                let count = u16::try_from(item.len).map_err(|_| {
                    VuxError::ResourceLimitExceeded {
                        limit: u16::MAX as usize,
                        requested: item.len,
                    }
                })?;
                for e in &pool[item.start..item.start + item.len] {
                    coplanar_prim_refs.push(e.prim_idx);
                }
                let leaf_id = next_leaf_id;
                next_leaf_id = next_leaf_id.saturating_add(1);
                nodes.push(RenderBspNode::new(
                    plane,
                    INVALID_NODE_IDX,
                    INVALID_NODE_IDX,
                    start,
                    count,
                    leaf_id,
                ));
                continue;
            }

            remaining_split_budget = remaining_split_budget.saturating_sub(ev.splits);
            let eps = 1.0e-6 * (1.0 + abs_f64(ev.pos));
            neg_tmp.clear();
            pos_tmp.clear();
            let c_start = coplanar_prim_refs.len();
            for i in 0..item.len {
                let e = pool[item.start + i];
                let (emin, emax) = match ev.axis {
                    0 => (e.aabb.min.x, e.aabb.max.x),
                    1 => (e.aabb.min.y, e.aabb.max.y),
                    _ => (e.aabb.min.z, e.aabb.max.z),
                };
                if emax - ev.pos <= eps && emin - ev.pos >= -eps {
                    coplanar_prim_refs.push(e.prim_idx);
                } else if emax - ev.pos <= eps {
                    neg_tmp.push(e);
                } else if emin - ev.pos >= -eps {
                    pos_tmp.push(e);
                } else {
                    let (naabb, paabb) = split_aabb_by_plane(&e.aabb, &plane, eps);
                    neg_tmp.push(StiefelAabbEntry {
                        prim_idx: e.prim_idx,
                        aabb: naabb,
                    });
                    pos_tmp.push(StiefelAabbEntry {
                        prim_idx: e.prim_idx,
                        aabb: paabb,
                    });
                }
            }

            let c_len = coplanar_prim_refs.len() - c_start;
            let c_start_u32 = u32::try_from(c_start).map_err(|_| {
                VuxError::ResourceLimitExceeded {
                    limit: u32::MAX as usize,
                    requested: c_start,
                }
            })?;
            let c_count_u16 = u16::try_from(c_len).map_err(|_| {
                VuxError::ResourceLimitExceeded {
                    limit: u16::MAX as usize,
                    requested: c_len,
                }
            })?;
            let leaf_id = if neg_tmp.is_empty() && pos_tmp.is_empty() {
                let id = next_leaf_id;
                next_leaf_id = next_leaf_id.saturating_add(1);
                id
            } else {
                INVALID_NODE_IDX
            };
            nodes.push(RenderBspNode::new(
                plane,
                INVALID_NODE_IDX,
                INVALID_NODE_IDX,
                c_start_u32,
                c_count_u16,
                leaf_id,
            ));

            let n_len = neg_tmp.len();
            let p_len = pos_tmp.len();
            let (neg_start, pos_start) = if n_len + p_len <= item.len {
                let ns = item.start;
                if n_len > 0 {
                    pool[ns..ns + n_len].copy_from_slice(&neg_tmp);
                }
                let ps = ns + n_len;
                if p_len > 0 {
                    pool[ps..ps + p_len].copy_from_slice(&pos_tmp);
                }
                (ns, ps)
            } else {
                let ns = pool.len();
                pool.extend_from_slice(&neg_tmp);
                let ps = pool.len();
                pool.extend_from_slice(&pos_tmp);
                (ns, ps)
            };

            if p_len > 0 {
                work.push(WorkRange {
                    start: pos_start,
                    len: p_len,
                    depth: item.depth + 1,
                    link: ParentLink::Pos(node_idx),
                });
            }
            if n_len > 0 {
                work.push(WorkRange {
                    start: neg_start,
                    len: n_len,
                    depth: item.depth + 1,
                    link: ParentLink::Neg(node_idx),
                });
            }
        } else {
            let slice = &mut pool[item.start..item.start + item.len];
            let c0 = slice[0].aabb.center();
            let mut c_min = c0;
            let mut c_max = c0;
            for e in &slice[1..] {
                let c = e.aabb.center();
                c_min = c_min.min(c);
                c_max = c_max.max(c);
            }
            let span = c_max - c_min;
            let axis = if span.x >= span.y && span.x >= span.z {
                0usize
            } else if span.y >= span.z {
                1usize
            } else {
                2usize
            };
            let axis_span = vec3_axis(span, axis);
            if axis_span > 1.0e-12 && item.len >= 2 {
                let mid = item.len / 2;
                slice.select_nth_unstable_by(mid, |a, b| {
                    vec3_axis(a.aabb.center(), axis)
                        .total_cmp(&vec3_axis(b.aabb.center(), axis))
                });
                let split_d = 0.5
                    * (vec3_axis(slice[mid - 1].aabb.center(), axis)
                        + vec3_axis(slice[mid].aabb.center(), axis));
                nodes.push(RenderBspNode::new(
                    axis_plane(axis, split_d),
                    INVALID_NODE_IDX,
                    INVALID_NODE_IDX,
                    0,
                    0,
                    INVALID_NODE_IDX,
                ));
                work.push(WorkRange {
                    start: item.start + mid,
                    len: item.len - mid,
                    depth: item.depth + 1,
                    link: ParentLink::Pos(node_idx),
                });
                work.push(WorkRange {
                    start: item.start,
                    len: mid,
                    depth: item.depth + 1,
                    link: ParentLink::Neg(node_idx),
                });
            } else {
                let plane = Plane3D {
                    normal: Vec3::Z,
                    dist: c0.z,
                };
                let start = u32::try_from(coplanar_prim_refs.len()).map_err(|_| {
                    VuxError::ResourceLimitExceeded {
                        limit: u32::MAX as usize,
                        requested: coplanar_prim_refs.len(),
                    }
                })?;
                let count = u16::try_from(item.len).map_err(|_| {
                    VuxError::ResourceLimitExceeded {
                        limit: u16::MAX as usize,
                        requested: item.len,
                    }
                })?;
                for e in slice.iter() {
                    coplanar_prim_refs.push(e.prim_idx);
                }
                let leaf_id = next_leaf_id;
                next_leaf_id = next_leaf_id.saturating_add(1);
                nodes.push(RenderBspNode::new(
                    plane,
                    INVALID_NODE_IDX,
                    INVALID_NODE_IDX,
                    start,
                    count,
                    leaf_id,
                ));
            }
        }
    }

    let ratio = (coplanar_prim_refs.len() as f64) / (orig_prim_count.max(1) as f64);
    Ok(RenderBsp3D {
        nodes,
        coplanar_prim_refs,
        root: root_idx,
        max_depth: max_depth_seen,
        split_expansion_ratio: ratio,
    })
}

/// Cumulative stability telemetry for 500+ frame Two-Level Dynamic BSP updates (`ADR-05`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DynamicBspStats {
    pub frames_processed: usize,
    pub max_split_factor: f64,
    pub max_depth: u8,
    pub coalesced_count: usize,
    pub rebuild_count: usize,
    pub total_depth_inversions: usize,
}

#[cfg(feature = "alloc")]
#[inline]
fn aabb_intersects_or_adjacent(a: &Aabb3D, b: &Aabb3D, tol: f64) -> bool {
    a.min.x <= b.max.x + tol
        && a.max.x + tol >= b.min.x
        && a.min.y <= b.max.y + tol
        && a.max.y + tol >= b.min.y
        && a.min.z <= b.max.z + tol
        && a.max.z + tol >= b.min.z
}

/// Locally sorts a bucket of multiple dynamic slabs residing in the same static BSP leaf/slot.
#[cfg(feature = "alloc")]
fn emit_dynamic_bucket<F: FnMut(u32)>(
    bucket: &[&DynamicSlab],
    eye: Vec3,
    order: BspTraverseOrder,
    emit: &mut F,
) {
    if bucket.is_empty() {
        return;
    }
    if bucket.len() == 1 {
        emit(bucket[0].prim_index);
        return;
    }
    let mut keyed: Vec<(f64, u32)> = bucket
        .iter()
        .map(|d| {
            let diff = d.aabb.center() - eye;
            (diff.length_sq(), d.prim_index)
        })
        .collect();
    match order {
        BspTraverseOrder::BackToFront => {
            keyed.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        }
        BspTraverseOrder::FrontToBack => {
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
        }
    }
    for (_, idx) in keyed {
        emit(idx);
    }
}
