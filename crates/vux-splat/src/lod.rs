//! Hierarchical LOD Splat Tree & Fixed-Budget Progressive Streaming (`VUX-SPEC-14` §3.1.2).
//!
//! 100% original first-party Rust (`#![forbid(unsafe_code)]`, zero external crates):
//! - Deterministic longest-axis spatial BVH construction (`O(N log N)`) over `1,000,000+` splats.
//! - Covariance-preserving bottom-up parent splat merging:
//!   - `mu_parent = sum(w_i * mu_i) / sum(w_i)`
//!   - `Sigma_parent = sum((w_i / W) * (Sigma_i + (mu_i - mu_parent)(mu_i - mu_parent)^T))`
//!   - `opacity_parent = 1 - prod(1 - opacity_i)`
//!   - Exact 3x3 Jacobi eigendecomposition extracting `(rot_quat, scale)` in `det_f64`.
//! - Screen-space projected solid-angle error priority-queue LOD cut (`select_lod_cut`) strictly
//!   enforcing `selected_splats <= budget_splats` across every camera pose and zoom distance.
//! - Deterministic `lod-meta.json` + `.vuxs` chunk serialization (`encode_lod_bundle`,
//!   `decode_lod_chunk`, `parse_lod_manifest_json`).

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use vux_bsp::{DecodeBudget, VuxsView, encode_vuxs};
use vux_math::det_f64::{abs_f64, sqrt_f64, tan_f64};
use vux_math::{Camera3D, GaussianSplat3D, LinearRgb, Sha256Hasher, Vec3, VuxError};

use crate::spz::rot_matrix_to_quat;
use crate::{linear_rgb_to_oklch, oklch_to_linear_rgb};

/// Axis-aligned 3D bounding box for a [`SplatLodNode`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplatLodAabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl SplatLodAabb {
    pub fn from_indices(splats: &[GaussianSplat3D], indices: &[usize]) -> Self {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for &idx in indices {
            let s = &splats[idx];
            let r = 3.0 * s.scale.x.max(s.scale.y).max(s.scale.z);
            min[0] = min[0].min(s.center.x - r);
            min[1] = min[1].min(s.center.y - r);
            min[2] = min[2].min(s.center.z - r);
            max[0] = max[0].max(s.center.x + r);
            max[1] = max[1].max(s.center.y + r);
            max[2] = max[2].max(s.center.z + r);
        }
        if !min[0].is_finite() {
            Self {
                min: [0.0; 3],
                max: [0.0; 3],
            }
        } else {
            Self { min, max }
        }
    }

    pub fn union(a: Self, b: Self) -> Self {
        Self {
            min: [
                a.min[0].min(b.min[0]),
                a.min[1].min(b.min[1]),
                a.min[2].min(b.min[2]),
            ],
            max: [
                a.max[0].max(b.max[0]),
                a.max[1].max(b.max[1]),
                a.max[2].max(b.max[2]),
            ],
        }
    }

    #[inline]
    pub fn center(&self) -> Vec3 {
        Vec3::new(
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
            0.5 * (self.min[2] + self.max[2]),
        )
    }

    #[inline]
    pub fn radius(&self) -> f64 {
        let dx = 0.5 * (self.max[0] - self.min[0]);
        let dy = 0.5 * (self.max[1] - self.min[1]);
        let dz = 0.5 * (self.max[2] - self.min[2]);
        sqrt_f64(dx * dx + dy * dy + dz * dz)
    }

    #[inline]
    pub fn longest_axis(&self) -> usize {
        let ex = self.max[0] - self.min[0];
        let ey = self.max[1] - self.min[1];
        let ez = self.max[2] - self.min[2];
        if ex >= ey && ex >= ez {
            0
        } else if ey >= ez {
            1
        } else {
            2
        }
    }
}

/// Single interior or leaf node inside [`SplatLodTree`].
#[derive(Debug, Clone, PartialEq)]
pub struct SplatLodNode {
    pub node_id: u32,
    pub depth: u16,
    pub aabb: SplatLodAabb,
    pub children: Vec<u32>,
    /// Leaf nodes hold original splats; interior nodes hold covariance-merged representative splats.
    pub splats: Vec<GaussianSplat3D>,
    pub total_leaf_splats: usize,
    /// Characteristic world-space approximation error radius (`0.0` at leaf nodes).
    pub geometric_error: f64,
}

/// Hierarchical LOD Splat Tree supporting progressive streaming and strict fixed-budget cuts.
#[derive(Debug, Clone, PartialEq)]
pub struct SplatLodTree {
    pub root_id: u32,
    pub leaf_capacity: usize,
    pub interior_target_splats: usize,
    pub total_source_splats: usize,
    pub nodes: Vec<SplatLodNode>,
}

/// Output of [`SplatLodTree::select_lod_cut`] enforcing `splats.len() <= budget_splats`.
#[derive(Debug, Clone, PartialEq)]
pub struct LodCutResult {
    pub selected_node_ids: Vec<u32>,
    pub splats: Vec<GaussianSplat3D>,
    pub budget_splats: usize,
    pub source_total_splats: usize,
    pub max_projected_error_px: f64,
}

/// Manifest entry for a single node chunk serialized in `lod-meta.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct SplatLodManifestNode {
    pub node_id: u32,
    pub depth: u16,
    pub aabb: SplatLodAabb,
    pub children: Vec<u32>,
    pub chunk_file: String,
    pub splat_count: usize,
    pub total_leaf_splats: usize,
    pub geometric_error: f64,
    pub chunk_sha256: String,
}

/// Deterministic `lod-meta.json` manifest describing a chunked `.vuxs` LOD splat bundle.
#[derive(Debug, Clone, PartialEq)]
pub struct SplatLodManifest {
    pub schema_version: String,
    pub root_id: u32,
    pub total_source_splats: usize,
    pub node_count: usize,
    pub leaf_capacity: usize,
    pub nodes: Vec<SplatLodManifestNode>,
}

/// Complete serialized progressive streaming bundle (`lod-meta.json` + per-node `.vuxs` chunks).
#[derive(Debug, Clone, PartialEq)]
pub struct SplatLodBundle {
    pub manifest: SplatLodManifest,
    pub manifest_json: String,
    pub chunks: Vec<(u32, Vec<u8>)>,
}

impl SplatLodTree {
    /// Builds a deterministic hierarchical LOD splat tree in `O(N log N)`.
    ///
    /// - `leaf_capacity`: maximum splats per leaf node (clamped to `>= 1`; e.g., `4096` for 1M splats).
    /// - `interior_target_splats`: target covariance-merged representative splat count per interior node.
    pub fn build(
        splats: &[GaussianSplat3D],
        leaf_capacity: usize,
        interior_target_splats: usize,
    ) -> Result<Self, VuxError> {
        if splats.is_empty() {
            return Err(VuxError::InvalidDimension);
        }
        let leaf_cap = leaf_capacity.max(1);
        let target = interior_target_splats.max(1).min(leaf_cap);
        let mut indices: Vec<usize> = (0..splats.len()).collect();
        let mut nodes: Vec<SplatLodNode> = Vec::new();
        let root_id = build_node_recursive(splats, &mut indices, 0, leaf_cap, target, &mut nodes)?;

        Ok(Self {
            root_id,
            leaf_capacity: leaf_cap,
            interior_target_splats: target,
            total_source_splats: splats.len(),
            nodes,
        })
    }

    /// Selects an optimal active LOD cut for `camera` strictly guaranteeing
    /// `result.splats.len() <= budget_splats` across every camera pose and zoom distance.
    pub fn select_lod_cut(
        &self,
        camera: &Camera3D,
        viewport_w: f64,
        viewport_h: f64,
        budget_splats: usize,
    ) -> Result<LodCutResult, VuxError> {
        camera.eye.require_finite()?;
        camera.target.require_finite()?;
        camera.up.require_finite()?;
        if viewport_w < 1.0 || viewport_h < 1.0 || !viewport_w.is_finite() || !viewport_h.is_finite()
        {
            return Err(VuxError::InvalidDimension);
        }
        if budget_splats == 0 || self.nodes.is_empty() {
            return Ok(LodCutResult {
                selected_node_ids: Vec::new(),
                splats: Vec::new(),
                budget_splats,
                source_total_splats: self.total_source_splats,
                max_projected_error_px: 0.0,
            });
        }

        let fov_tan = tan_f64((0.5 * camera.fov_y_rad).clamp(1e-4, 1.55));
        let to_target = camera.target - camera.eye;
        let focus_dist = to_target.length().max(1.0);
        let proj_scale = if camera.orthographic {
            let ortho_h = (focus_dist * fov_tan) / camera.zoom.max(1e-6);
            (0.5 * viewport_h) / ortho_h.max(1e-6)
        } else {
            (0.5 * viewport_h) / fov_tan
        };
        let forward = to_target.normalized_or(Vec3::new(0.0, 0.0, -1.0));

        let root = &self.nodes[self.root_id as usize];
        if root.splats.len() > budget_splats {
            let mut ranked: Vec<(f64, usize)> = root
                .splats
                .iter()
                .enumerate()
                .map(|(i, s)| (s.opacity * s.scale.x.max(s.scale.y).max(s.scale.z), i))
                .collect();
            ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            let mut truncated = Vec::with_capacity(budget_splats);
            for &(_, idx) in ranked.iter().take(budget_splats) {
                truncated.push(root.splats[idx]);
            }
            return Ok(LodCutResult {
                selected_node_ids: vec![self.root_id],
                splats: truncated,
                budget_splats,
                source_total_splats: self.total_source_splats,
                max_projected_error_px: projected_error_px(
                    root,
                    camera,
                    forward,
                    proj_scale,
                ),
            });
        }

        let mut active = vec![false; self.nodes.len()];
        active[self.root_id as usize] = true;
        let mut used_splats = root.splats.len();

        let mut heap: BinaryHeap<LodPriorityItem> = BinaryHeap::new();
        if !root.children.is_empty() {
            heap.push(LodPriorityItem {
                err_px: projected_error_px(root, camera, forward, proj_scale),
                node_id: self.root_id,
            });
        }

        while let Some(top) = heap.pop() {
            let node = &self.nodes[top.node_id as usize];
            if !active[top.node_id as usize] || node.children.is_empty() {
                continue;
            }
            let child_splats: usize = node
                .children
                .iter()
                .map(|&cid| self.nodes[cid as usize].splats.len())
                .sum();
            let new_used = used_splats
                .saturating_sub(node.splats.len())
                .saturating_add(child_splats);
            if new_used <= budget_splats {
                active[top.node_id as usize] = false;
                used_splats = new_used;
                for &cid in &node.children {
                    active[cid as usize] = true;
                    let cnode = &self.nodes[cid as usize];
                    if !cnode.children.is_empty() {
                        heap.push(LodPriorityItem {
                            err_px: projected_error_px(cnode, camera, forward, proj_scale),
                            node_id: cid,
                        });
                    }
                }
            }
        }

        let mut selected_node_ids = Vec::new();
        let mut out_splats = Vec::with_capacity(used_splats.min(budget_splats));
        let mut max_err_px = 0.0f64;

        for (idx, &is_act) in active.iter().enumerate() {
            if is_act {
                let n = &self.nodes[idx];
                selected_node_ids.push(n.node_id);
                out_splats.extend_from_slice(&n.splats);
                let e = projected_error_px(n, camera, forward, proj_scale);
                if e > max_err_px {
                    max_err_px = e;
                }
            }
        }

        debug_assert!(out_splats.len() <= budget_splats);
        Ok(LodCutResult {
            selected_node_ids,
            splats: out_splats,
            budget_splats,
            source_total_splats: self.total_source_splats,
            max_projected_error_px: max_err_px,
        })
    }

    /// Serializes this tree into deterministic `lod-meta.json` + `.vuxs` per-node chunks.
    pub fn encode_lod_bundle(&self) -> Result<SplatLodBundle, VuxError> {
        let mut manifest_nodes = Vec::with_capacity(self.nodes.len());
        let mut chunks = Vec::with_capacity(self.nodes.len());

        for node in &self.nodes {
            let chunk_bytes = encode_vuxs(&node.splats)?;
            let mut h = Sha256Hasher::new();
            h.update(&chunk_bytes);
            let sha = bytes_to_hex(&h.finalize());
            manifest_nodes.push(SplatLodManifestNode {
                node_id: node.node_id,
                depth: node.depth,
                aabb: node.aabb,
                children: node.children.clone(),
                chunk_file: format!("chunks/node_{:06}.vuxs", node.node_id),
                splat_count: node.splats.len(),
                total_leaf_splats: node.total_leaf_splats,
                geometric_error: node.geometric_error,
                chunk_sha256: sha,
            });
            chunks.push((node.node_id, chunk_bytes));
        }

        let manifest = SplatLodManifest {
            schema_version: String::from("vux-splat-lod-meta/v1"),
            root_id: self.root_id,
            total_source_splats: self.total_source_splats,
            node_count: self.nodes.len(),
            leaf_capacity: self.leaf_capacity,
            nodes: manifest_nodes,
        };
        let manifest_json = format_lod_manifest_json(&manifest);
        Ok(SplatLodBundle {
            manifest,
            manifest_json,
            chunks,
        })
    }
}

/// Decodes a single `.vuxs` LOD chunk produced by [`SplatLodTree::encode_lod_bundle`],
/// optionally verifying its expected SHA-256 digest and strictly enforcing `budget`.
pub fn decode_lod_chunk(
    chunk_bytes: &[u8],
    expected_sha256: Option<&str>,
    budget: DecodeBudget,
) -> Result<Vec<GaussianSplat3D>, VuxError> {
    if let Some(exp) = expected_sha256 {
        let mut h = Sha256Hasher::new();
        h.update(chunk_bytes);
        let actual = bytes_to_hex(&h.finalize());
        if actual != exp {
            return Err(VuxError::CorruptStream);
        }
    }
    let view = VuxsView::parse(chunk_bytes)?;
    view.decode_all(&budget)
}

/// Convenience wrapper matching spec name `encode_lod_bundle(tree)`.
pub fn encode_lod_bundle(tree: &SplatLodTree) -> Result<SplatLodBundle, VuxError> {
    tree.encode_lod_bundle()
}

/// Convenience wrapper matching spec name `select_lod_cut(tree, camera, viewport_w, viewport_h, budget_splats)`.
pub fn select_lod_cut(
    tree: &SplatLodTree,
    camera: &Camera3D,
    viewport_w: f64,
    viewport_h: f64,
    budget_splats: usize,
) -> Result<LodCutResult, VuxError> {
    tree.select_lod_cut(camera, viewport_w, viewport_h, budget_splats)
}

/// Formats deterministic `lod-meta.json` without any external JSON crate.
pub fn format_lod_manifest_json(m: &SplatLodManifest) -> String {
    use core::fmt::Write;
    let mut s = String::with_capacity(m.nodes.len() * 220 + 256);
    let _ = writeln!(s, "{{");
    let _ = writeln!(s, "  \"schema_version\": \"{}\",", m.schema_version);
    let _ = writeln!(s, "  \"root_id\": {},", m.root_id);
    let _ = writeln!(s, "  \"total_source_splats\": {},", m.total_source_splats);
    let _ = writeln!(s, "  \"node_count\": {},", m.node_count);
    let _ = writeln!(s, "  \"leaf_capacity\": {},", m.leaf_capacity);
    let _ = writeln!(s, "  \"nodes\": [");
    for (idx, n) in m.nodes.iter().enumerate() {
        let comma = if idx + 1 < m.nodes.len() { "," } else { "" };
        let mut ch_str = String::new();
        for (ci, &cid) in n.children.iter().enumerate() {
            if ci > 0 {
                ch_str.push(',');
            }
            let _ = write!(ch_str, "{cid}");
        }
        let _ = writeln!(
            s,
            "    {{\"node_id\":{},\"depth\":{},\"aabb_min\":[{:.6},{:.6},{:.6}],\"aabb_max\":[{:.6},{:.6},{:.6}],\"children\":[{}],\"chunk_file\":\"{}\",\"splat_count\":{},\"total_leaf_splats\":{},\"geometric_error\":{:.6},\"chunk_sha256\":\"{}\"}}{}",
            n.node_id,
            n.depth,
            n.aabb.min[0],
            n.aabb.min[1],
            n.aabb.min[2],
            n.aabb.max[0],
            n.aabb.max[1],
            n.aabb.max[2],
            ch_str,
            n.chunk_file,
            n.splat_count,
            n.total_leaf_splats,
            n.geometric_error,
            n.chunk_sha256,
            comma
        );
    }
    let _ = writeln!(s, "  ]");
    let _ = write!(s, "}}");
    s
}

/// Parses a `lod-meta.json` string emitted by [`format_lod_manifest_json`] cleanly without
/// external JSON dependencies.
pub fn parse_lod_manifest_json(json: &str) -> Result<SplatLodManifest, VuxError> {
    let schema_version = extract_json_string(json, "\"schema_version\"")?;
    if schema_version != "vux-splat-lod-meta/v1" {
        return Err(VuxError::InvalidFormat);
    }
    let root_id = extract_json_u64(json, "\"root_id\"")? as u32;
    let total_source_splats = extract_json_u64(json, "\"total_source_splats\"")? as usize;
    let node_count = extract_json_u64(json, "\"node_count\"")? as usize;
    let leaf_capacity = extract_json_u64(json, "\"leaf_capacity\"")? as usize;

    let nodes_key = json.find("\"nodes\"").ok_or(VuxError::ParseFailure)?;
    let arr_start = json[nodes_key..].find('[').ok_or(VuxError::ParseFailure)? + nodes_key + 1;
    let arr_end = json.rfind(']').ok_or(VuxError::ParseFailure)?;
    if arr_end < arr_start {
        return Err(VuxError::ParseFailure);
    }
    let arr_body = &json[arr_start..arr_end];

    let mut nodes = Vec::with_capacity(node_count);
    let mut cursor = 0usize;
    while let Some(rel_open) = arr_body[cursor..].find('{') {
        let open = cursor + rel_open;
        let rel_close = arr_body[open..].find('}').ok_or(VuxError::ParseFailure)?;
        let close = open + rel_close;
        let obj = &arr_body[open..=close];

        let node_id = extract_json_u64(obj, "\"node_id\"")? as u32;
        let depth = extract_json_u64(obj, "\"depth\"")? as u16;
        let aabb_min = extract_json_f64_triple(obj, "\"aabb_min\"")?;
        let aabb_max = extract_json_f64_triple(obj, "\"aabb_max\"")?;
        let children = extract_json_u32_vec(obj, "\"children\"")?;
        let chunk_file = extract_json_string(obj, "\"chunk_file\"")?;
        let splat_count = extract_json_u64(obj, "\"splat_count\"")? as usize;
        let total_leaf_splats = extract_json_u64(obj, "\"total_leaf_splats\"")? as usize;
        let geometric_error = extract_json_f64(obj, "\"geometric_error\"")?;
        let chunk_sha256 = extract_json_string(obj, "\"chunk_sha256\"")?;

        nodes.push(SplatLodManifestNode {
            node_id,
            depth,
            aabb: SplatLodAabb {
                min: aabb_min,
                max: aabb_max,
            },
            children,
            chunk_file,
            splat_count,
            total_leaf_splats,
            geometric_error,
            chunk_sha256,
        });
        cursor = close + 1;
    }

    if nodes.len() != node_count {
        return Err(VuxError::CorruptStream);
    }

    Ok(SplatLodManifest {
        schema_version,
        root_id,
        total_source_splats,
        node_count,
        leaf_capacity,
        nodes,
    })
}

fn find_json_val<'a>(src: &'a str, key: &str) -> Result<&'a str, VuxError> {
    let idx = src.find(key).ok_or(VuxError::ParseFailure)? + key.len();
    let after_colon = src[idx..].find(':').ok_or(VuxError::ParseFailure)? + idx + 1;
    Ok(src[after_colon..].trim_start())
}

fn extract_json_string(src: &str, key: &str) -> Result<String, VuxError> {
    let rest = find_json_val(src, key)?;
    let inner = rest.strip_prefix('"').ok_or(VuxError::ParseFailure)?;
    let end = inner.find('"').ok_or(VuxError::ParseFailure)?;
    Ok(inner[..end].to_string())
}

fn extract_json_u64(src: &str, key: &str) -> Result<u64, VuxError> {
    let rest = find_json_val(src, key)?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse::<u64>().map_err(|_| VuxError::ParseFailure)
}

fn extract_json_f64(src: &str, key: &str) -> Result<f64, VuxError> {
    let rest = find_json_val(src, key)?;
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')))
        .unwrap_or(rest.len());
    let v = rest[..end].parse::<f64>().map_err(|_| VuxError::ParseFailure)?;
    if !v.is_finite() {
        return Err(VuxError::NonFiniteInput);
    }
    Ok(v)
}

fn extract_json_f64_triple(src: &str, key: &str) -> Result<[f64; 3], VuxError> {
    let rest = find_json_val(src, key)?;
    let inner = rest.strip_prefix('[').ok_or(VuxError::ParseFailure)?;
    let end = inner.find(']').ok_or(VuxError::ParseFailure)?;
    let parts: Vec<&str> = inner[..end].split(',').collect();
    if parts.len() != 3 {
        return Err(VuxError::ParseFailure);
    }
    let mut out = [0.0f64; 3];
    for (i, p) in parts.iter().enumerate() {
        let v = p.trim().parse::<f64>().map_err(|_| VuxError::ParseFailure)?;
        if !v.is_finite() {
            return Err(VuxError::NonFiniteInput);
        }
        out[i] = v;
    }
    Ok(out)
}

fn extract_json_u32_vec(src: &str, key: &str) -> Result<Vec<u32>, VuxError> {
    let rest = find_json_val(src, key)?;
    let inner = rest.strip_prefix('[').ok_or(VuxError::ParseFailure)?;
    let end = inner.find(']').ok_or(VuxError::ParseFailure)?;
    let body = inner[..end].trim();
    if body.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for tok in body.split(',') {
        let v = tok
            .trim()
            .parse::<u32>()
            .map_err(|_| VuxError::ParseFailure)?;
        out.push(v);
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy)]
struct LodPriorityItem {
    err_px: f64,
    node_id: u32,
}

impl PartialEq for LodPriorityItem {
    fn eq(&self, other: &Self) -> bool {
        self.node_id == other.node_id && self.err_px.to_bits() == other.err_px.to_bits()
    }
}
impl Eq for LodPriorityItem {}

impl PartialOrd for LodPriorityItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for LodPriorityItem {
    fn cmp(&self, other: &Self) -> Ordering {
        self.err_px
            .total_cmp(&other.err_px)
            .then_with(|| other.node_id.cmp(&self.node_id))
    }
}

fn projected_error_px(
    node: &SplatLodNode,
    camera: &Camera3D,
    forward: Vec3,
    proj_scale: f64,
) -> f64 {
    if node.geometric_error <= 0.0 {
        return 0.0;
    }
    let delta = node.aabb.center() - camera.eye;
    let z_proj = delta.dot(forward);
    let behind_weight = if z_proj + node.aabb.radius() < 0.0 {
        0.15
    } else {
        1.0
    };
    if camera.orthographic {
        return behind_weight * node.geometric_error * proj_scale;
    }
    let dist_center = delta.length();
    let dist_surf = (dist_center - node.aabb.radius()).max(camera.z_near.max(1e-3));
    behind_weight * (node.geometric_error * proj_scale) / dist_surf
}

fn build_node_recursive(
    splats: &[GaussianSplat3D],
    indices: &mut [usize],
    depth: u16,
    leaf_capacity: usize,
    interior_target: usize,
    nodes: &mut Vec<SplatLodNode>,
) -> Result<u32, VuxError> {
    let aabb = SplatLodAabb::from_indices(splats, indices);

    if indices.len() <= leaf_capacity || depth >= 24 {
        let mut leaf_splats = Vec::with_capacity(indices.len());
        for &idx in indices.iter() {
            leaf_splats.push(splats[idx]);
        }
        let node_id = nodes.len() as u32;
        nodes.push(SplatLodNode {
            node_id,
            depth,
            aabb,
            children: Vec::new(),
            total_leaf_splats: leaf_splats.len(),
            splats: leaf_splats,
            geometric_error: 0.0,
        });
        return Ok(node_id);
    }

    let axis = aabb.longest_axis();
    let mid = indices.len() / 2;
    indices.select_nth_unstable_by(mid, |&ia, &ib| {
        let ca = axis_coord(splats[ia].center, axis);
        let cb = axis_coord(splats[ib].center, axis);
        ca.total_cmp(&cb).then_with(|| ia.cmp(&ib))
    });

    let (left_idx, right_idx) = indices.split_at_mut(mid);
    let left_id = build_node_recursive(
        splats,
        left_idx,
        depth + 1,
        leaf_capacity,
        interior_target,
        nodes,
    )?;
    let right_id = build_node_recursive(
        splats,
        right_idx,
        depth + 1,
        leaf_capacity,
        interior_target,
        nodes,
    )?;

    let mut pooled = Vec::with_capacity(
        nodes[left_id as usize].splats.len() + nodes[right_id as usize].splats.len(),
    );
    pooled.extend_from_slice(&nodes[left_id as usize].splats);
    pooled.extend_from_slice(&nodes[right_id as usize].splats);

    let (merged, merge_err) = merge_splats_to_target(&pooled, interior_target)?;
    let child_max_err = nodes[left_id as usize]
        .geometric_error
        .max(nodes[right_id as usize].geometric_error);
    let total_leaf =
        nodes[left_id as usize].total_leaf_splats + nodes[right_id as usize].total_leaf_splats;
    let combined_aabb = SplatLodAabb::union(nodes[left_id as usize].aabb, nodes[right_id as usize].aabb);

    let node_id = nodes.len() as u32;
    nodes.push(SplatLodNode {
        node_id,
        depth,
        aabb: combined_aabb,
        children: vec![left_id, right_id],
        splats: merged,
        total_leaf_splats: total_leaf,
        geometric_error: (child_max_err + merge_err).max(1e-5),
    });
    Ok(node_id)
}

#[inline]
fn axis_coord(v: Vec3, axis: usize) -> f64 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

/// Clusters `input` splats spatially into `<= target` covariance-preserving parent splats.
fn merge_splats_to_target(
    input: &[GaussianSplat3D],
    target: usize,
) -> Result<(Vec<GaussianSplat3D>, f64), VuxError> {
    if input.len() <= target {
        return Ok((input.to_vec(), 0.0));
    }
    let mut order: Vec<usize> = (0..input.len()).collect();
    let mut out = Vec::with_capacity(target);
    let mut max_err = 0.0f64;
    cluster_partition_merge(input, &mut order, target, &mut out, &mut max_err)?;
    Ok((out, max_err))
}

fn cluster_partition_merge(
    splats: &[GaussianSplat3D],
    indices: &mut [usize],
    target_buckets: usize,
    out: &mut Vec<GaussianSplat3D>,
    max_err: &mut f64,
) -> Result<(), VuxError> {
    if indices.is_empty() {
        return Ok(());
    }
    if target_buckets <= 1 || indices.len() <= 1 {
        let (merged, err) = merge_splat_cluster(splats, indices)?;
        if err > *max_err {
            *max_err = err;
        }
        out.push(merged);
        return Ok(());
    }

    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for &i in indices.iter() {
        let c = splats[i].center;
        min[0] = min[0].min(c.x);
        min[1] = min[1].min(c.y);
        min[2] = min[2].min(c.z);
        max[0] = max[0].max(c.x);
        max[1] = max[1].max(c.y);
        max[2] = max[2].max(c.z);
    }
    let ex = max[0] - min[0];
    let ey = max[1] - min[1];
    let ez = max[2] - min[2];
    let axis = if ex >= ey && ex >= ez {
        0
    } else if ey >= ez {
        1
    } else {
        2
    };

    let mid = indices.len() / 2;
    indices.select_nth_unstable_by(mid, |&ia, &ib| {
        axis_coord(splats[ia].center, axis)
            .total_cmp(&axis_coord(splats[ib].center, axis))
            .then_with(|| ia.cmp(&ib))
    });

    let left_buckets = target_buckets / 2;
    let right_buckets = target_buckets - left_buckets;
    let (left, right) = indices.split_at_mut(mid);
    cluster_partition_merge(splats, left, left_buckets, out, max_err)?;
    cluster_partition_merge(splats, right, right_buckets, out, max_err)?;
    Ok(())
}

/// Exact covariance-preserving merge of a spatial splat cluster:
/// - `mu_parent = sum(w_i * mu_i) / W`
/// - `Sigma_parent = sum((w_i / W) * (Sigma_i + (mu_i - mu_parent)(mu_i - mu_parent)^T))`
/// - `alpha_parent = 1 - prod(1 - alpha_i)`
pub fn merge_splat_cluster(
    splats: &[GaussianSplat3D],
    indices: &[usize],
) -> Result<(GaussianSplat3D, f64), VuxError> {
    if indices.len() == 1 {
        return Ok((splats[indices[0]], 0.0));
    }

    let mut w_sum = 0.0f64;
    let mut mu = Vec3::ZERO;
    let mut rgb_acc = [0.0f64; 3];
    let mut one_minus_alpha = 1.0f64;
    let cluster_id = splats[indices[0]].cluster_id;

    for &idx in indices {
        let s = &splats[idx];
        let w = s.opacity.max(1e-6);
        w_sum += w;
        mu = mu + s.center * w;
        let lin = oklch_to_linear_rgb(s.color)?;
        rgb_acc[0] += w * lin.r;
        rgb_acc[1] += w * lin.g;
        rgb_acc[2] += w * lin.b;
        one_minus_alpha *= 1.0 - s.opacity.clamp(0.0, 0.9999);
    }

    let inv_w = 1.0 / w_sum.max(1e-12);
    let mu_parent = mu * inv_w;
    let opacity_parent = (1.0 - one_minus_alpha).clamp(0.0, 1.0);
    let color_parent = linear_rgb_to_oklch(
        LinearRgb::new(
            (rgb_acc[0] * inv_w).clamp(0.0, 1.0),
            (rgb_acc[1] * inv_w).clamp(0.0, 1.0),
            (rgb_acc[2] * inv_w).clamp(0.0, 1.0),
        ),
        1.0,
    )?;

    // Accumulate weighted covariance + outer-product spread
    let mut cov = [[0.0f64; 3]; 3];
    let mut max_disp = 0.0f64;
    for &idx in indices {
        let s = &splats[idx];
        let wn = s.opacity.max(1e-6) * inv_w;
        let sc = s.covariance_3d();
        let d = s.center - mu_parent;
        let dist = d.length();
        if dist > max_disp {
            max_disp = dist;
        }
        let dv = [d.x, d.y, d.z];
        for r in 0..3 {
            for c in 0..3 {
                cov[r][c] += wn * (sc.m[r][c] + dv[r] * dv[c]);
            }
        }
    }

    let (rot_mat, evals) = jacobi_eigen_sym3(cov);
    let rot_quat = rot_matrix_to_quat(&rot_mat);
    let scale = Vec3::new(
        sqrt_f64(evals[0].max(1e-10)),
        sqrt_f64(evals[1].max(1e-10)),
        sqrt_f64(evals[2].max(1e-10)),
    );

    let merged = GaussianSplat3D::new_normalized(
        mu_parent,
        scale,
        rot_quat,
        opacity_parent,
        color_parent,
        0,
        0,
        cluster_id,
    )?;
    Ok((merged, max_disp))
}

/// Deterministic 3x3 symmetric Jacobi eigendecomposition (`A = V diag(lambda) V^T`, `det(V) = +1`).
fn jacobi_eigen_sym3(mut a: [[f64; 3]; 3]) -> ([[f64; 3]; 3], [f64; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..12 {
        let pairs = [(0usize, 1usize), (0, 2), (1, 2)];
        let mut max_off = 0.0f64;
        for &(p, q) in &pairs {
            let apq = a[p][q];
            if abs_f64(apq) > max_off {
                max_off = abs_f64(apq);
            }
            if abs_f64(apq) <= 1e-15 {
                continue;
            }
            let tau = (a[q][q] - a[p][p]) / (2.0 * apq);
            let t = if tau >= 0.0 {
                1.0 / (tau + sqrt_f64(1.0 + tau * tau))
            } else {
                -1.0 / (-tau + sqrt_f64(1.0 + tau * tau))
            };
            let c = 1.0 / sqrt_f64(1.0 + t * t);
            let s = t * c;

            let app = a[p][p];
            let aqq = a[q][q];
            a[p][p] = app - t * apq;
            a[q][q] = aqq + t * apq;
            a[p][q] = 0.0;
            a[q][p] = 0.0;

            let other = 3 - p - q;
            let arp = a[other][p];
            let arq = a[other][q];
            a[other][p] = c * arp - s * arq;
            a[p][other] = a[other][p];
            a[other][q] = s * arp + c * arq;
            a[q][other] = a[other][q];
            for row in &mut v {
                let vrp = row[p];
                let vrq = row[q];
                row[p] = c * vrp - s * vrq;
                row[q] = s * vrp + c * vrq;
            }
        }
        if max_off <= 1e-14 {
            break;
        }
    }
    let det = v[0][0] * (v[1][1] * v[2][2] - v[1][2] * v[2][1])
        - v[0][1] * (v[1][0] * v[2][2] - v[1][2] * v[2][0])
        + v[0][2] * (v[1][0] * v[2][1] - v[1][1] * v[2][0]);
    if det < 0.0 {
        for row in &mut v {
            row[2] = -row[2];
        }
    }
    (v, [a[0][0], a[1][1], a[2][2]])
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    use core::fmt::Write;
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}
