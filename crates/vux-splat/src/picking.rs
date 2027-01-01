//! Analytic 3D Ray-Ellipsoid Picking & Frustum Marquee Selection (`VUX-SPEC-14` §3.1.3).
//!
//! 100% original first-party Rust (`#![forbid(unsafe_code)]`, zero third-party dependencies):
//! - Compact longest-axis AABB BVH (`SplatPickBvh`) over exact rotated `k_sigma` Gaussian
//!   ellipsoid bounds (`O(N log N)` build, iterative stack-based ray traversal).
//! - Analytic ray-ellipsoid intersection (`pick_splat_ray`): transforms ray into each candidate's
//!   local rotated+scaled ellipsoid frame in `det_f64`, solves exact quadratic `a t^2 + 2 b t + c = 0`,
//!   evaluates peak Gaussian density `opacity * exp(-0.5 * d_min^2)` along the ray chord, and
//!   returns the deterministic front-most valid hit.
//! - Marquee/box frustum selection (`pick_splats_in_frustum`).

#![forbid(unsafe_code)]

use vux_math::det_f64::{abs_f64, exp_f64, sqrt_f64, tan_f64};
use vux_math::{Camera3D, GaussianSplat3D, Vec3, VuxError};

/// Analytic 3D ray-ellipsoid hit result returned by [`pick_splat_ray`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplatPickHit {
    pub splat_index: usize,
    pub cluster_id: u32,
    /// Ray parameter `t >= 0` at the chord's peak Gaussian density point.
    pub t_hit: f64,
    /// Exact world-space hit point `ray_origin + ray_dir_unit * t_hit`.
    pub world_pos: Vec3,
    /// Evaluated peak Gaussian opacity `opacity * exp(-0.5 * mahalanobis_sq)`.
    pub peak_alpha: f64,
    /// Minimum squared Mahalanobis distance `||p_local(t_hit)||^2` along the ray.
    pub mahalanobis_sq: f64,
}

#[derive(Debug, Clone, Copy)]
struct PickAabb {
    min: [f64; 3],
    max: [f64; 3],
}

impl PickAabb {
    const EMPTY: Self = Self {
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
    };

    #[inline]
    fn from_splat(s: &GaussianSplat3D, k_sigma: f64) -> Self {
        let r = s.rotation_matrix();
        let sx = s.scale.x;
        let sy = s.scale.y;
        let sz = s.scale.z;
        // Exact tight world-space AABB half-extent of rotated ellipsoid R * diag(sx, sy, sz):
        // h_a = k_sigma * sqrt((r[a][0]*sx)^2 + (r[a][1]*sy)^2 + (r[a][2]*sz)^2).
        let hx = k_sigma
            * sqrt_f64(
                (r.m[0][0] * sx) * (r.m[0][0] * sx)
                    + (r.m[0][1] * sy) * (r.m[0][1] * sy)
                    + (r.m[0][2] * sz) * (r.m[0][2] * sz),
            );
        let hy = k_sigma
            * sqrt_f64(
                (r.m[1][0] * sx) * (r.m[1][0] * sx)
                    + (r.m[1][1] * sy) * (r.m[1][1] * sy)
                    + (r.m[1][2] * sz) * (r.m[1][2] * sz),
            );
        let hz = k_sigma
            * sqrt_f64(
                (r.m[2][0] * sx) * (r.m[2][0] * sx)
                    + (r.m[2][1] * sy) * (r.m[2][1] * sy)
                    + (r.m[2][2] * sz) * (r.m[2][2] * sz),
            );
        Self {
            min: [s.center.x - hx, s.center.y - hy, s.center.z - hz],
            max: [s.center.x + hx, s.center.y + hy, s.center.z + hz],
        }
    }

    #[inline]
    fn extend(&mut self, other: Self) {
        for a in 0..3 {
            if other.min[a] < self.min[a] {
                self.min[a] = other.min[a];
            }
            if other.max[a] > self.max[a] {
                self.max[a] = other.max[a];
            }
        }
    }

    #[inline]
    fn longest_axis(&self) -> usize {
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

    /// Slab ray-AABB intersection returning `Some(t_near_clamped)` if the ray intersects `[0, max_t]`.
    #[inline]
    fn intersect_ray(&self, origin: [f64; 3], inv_dir: [f64; 3], max_t: f64) -> Option<f64> {
        let mut tmin = 0.0f64;
        let mut tmax = max_t;
        for a in 0..3 {
            let t1 = (self.min[a] - origin[a]) * inv_dir[a];
            let t2 = (self.max[a] - origin[a]) * inv_dir[a];
            let (lo, hi) = if t1 <= t2 { (t1, t2) } else { (t2, t1) };
            if lo > tmin {
                tmin = lo;
            }
            if hi < tmax {
                tmax = hi;
            }
            if tmax < tmin {
                return None;
            }
        }
        Some(tmin)
    }
}

#[derive(Debug, Clone, Copy)]
struct BvhNode {
    aabb: PickAabb,
    /// When `count > 0`, leaf range in `SplatPickBvh::indices[first..first+count]`.
    /// When `count == 0`, internal node with `left = first`, `right = first + 1` (stored in `right`).
    left_or_first: u32,
    right_or_count: u32,
    is_leaf: bool,
}

/// Compact AABB BVH accelerating analytic 3D ray-ellipsoid Gaussian picking (`3σ` default bounds).
#[derive(Debug, Clone)]
pub struct SplatPickBvh {
    nodes: Vec<BvhNode>,
    indices: Vec<usize>,
    build_k_sigma: f64,
}

impl SplatPickBvh {
    /// Builds a compact AABB BVH over `splats` at `k_sigma` (typically `3.0`).
    pub fn build(splats: &[GaussianSplat3D], k_sigma: f64) -> Result<Self, VuxError> {
        if !k_sigma.is_finite() || k_sigma <= 0.0 {
            return Err(VuxError::InvalidDimension);
        }
        let n = splats.len();
        if n == 0 {
            return Ok(Self {
                nodes: Vec::new(),
                indices: Vec::new(),
                build_k_sigma: k_sigma,
            });
        }
        let aabbs: Vec<PickAabb> = splats
            .iter()
            .map(|s| PickAabb::from_splat(s, k_sigma))
            .collect();
        let mut indices: Vec<usize> = (0..n).collect();
        let mut nodes: Vec<BvhNode> = Vec::with_capacity((n / 4).max(16));
        build_bvh_rec(splats, &aabbs, &mut indices, 0, n, &mut nodes);
        Ok(Self {
            nodes,
            indices,
            build_k_sigma: k_sigma,
        })
    }

    /// Returns the `k_sigma` envelope used when constructing this BVH.
    #[inline]
    pub fn build_k_sigma(&self) -> f64 {
        self.build_k_sigma
    }

    /// Returns the number of BVH nodes.
    #[inline]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Casts a 3D ray against all ellipsoids in `splats`, returning the deterministic front-most
    /// hit satisfying `||p_local|| <= k_sigma` and `peak_alpha >= min_opacity`.
    pub fn pick_ray(
        &self,
        splats: &[GaussianSplat3D],
        ray_origin: Vec3,
        ray_dir: Vec3,
        k_sigma: f64,
        min_opacity: f64,
    ) -> Option<SplatPickHit> {
        if self.nodes.is_empty()
            || splats.is_empty()
            || !k_sigma.is_finite()
            || k_sigma <= 0.0
            || !min_opacity.is_finite()
            || !ray_origin.x.is_finite()
            || !ray_origin.y.is_finite()
            || !ray_origin.z.is_finite()
        {
            return None;
        }
        let dir = ray_dir.try_normalize().ok()?;
        let orig = [ray_origin.x, ray_origin.y, ray_origin.z];
        let inv_dir = [
            if abs_f64(dir.x) > 1e-18 {
                1.0 / dir.x
            } else {
                f64::INFINITY.copysign(dir.x)
            },
            if abs_f64(dir.y) > 1e-18 {
                1.0 / dir.y
            } else {
                f64::INFINITY.copysign(dir.y)
            },
            if abs_f64(dir.z) > 1e-18 {
                1.0 / dir.z
            } else {
                f64::INFINITY.copysign(dir.z)
            },
        ];

        let k2 = k_sigma * k_sigma;
        let mut best: Option<SplatPickHit> = None;
        let mut best_t = f64::INFINITY;

        // If query k_sigma exceeds the BVH's built AABB envelope, fall back cleanly to an exact
        // linear sweep so outer-tail hits are never silently pruned by tighter BVH boxes.
        if k_sigma > self.build_k_sigma + 1e-9 {
            for (si, s) in splats.iter().enumerate() {
                if s.opacity < min_opacity {
                    continue;
                }
                if let Some(hit) = intersect_ray_ellipsoid(si, s, ray_origin, dir, k2, min_opacity) {
                    let better = match best {
                        None => true,
                        Some(cur) => {
                            hit.t_hit < cur.t_hit - 1.0e-12
                                || (abs_f64(hit.t_hit - cur.t_hit) <= 1.0e-12
                                    && hit.splat_index < cur.splat_index)
                        }
                    };
                    if better {
                        best = Some(hit);
                    }
                }
            }
            return best;
        }

        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);

        while let Some(node_idx) = stack.pop() {
            let node = self.nodes[node_idx];
            if node.aabb.intersect_ray(orig, inv_dir, best_t).is_none() {
                continue;
            }
            if node.is_leaf {
                let start = node.left_or_first as usize;
                let end = start + (node.right_or_count as usize);
                for &si in &self.indices[start..end] {
                    if si >= splats.len() {
                        continue;
                    }
                    let s = &splats[si];
                    if s.opacity < min_opacity {
                        continue;
                    }
                    if let Some(hit) =
                        intersect_ray_ellipsoid(si, s, ray_origin, dir, k2, min_opacity)
                    {
                        let better = match best {
                            None => true,
                            Some(cur) => {
                                hit.t_hit < cur.t_hit - 1.0e-12
                                    || (abs_f64(hit.t_hit - cur.t_hit) <= 1.0e-12
                                        && hit.splat_index < cur.splat_index)
                            }
                        };
                        if better {
                            best_t = hit.t_hit;
                            best = Some(hit);
                        }
                    }
                }
            } else {
                let l = node.left_or_first as usize;
                let r = node.right_or_count as usize;
                let tl = self.nodes[l].aabb.intersect_ray(orig, inv_dir, best_t);
                let tr = self.nodes[r].aabb.intersect_ray(orig, inv_dir, best_t);
                match (tl, tr) {
                    (Some(dl), Some(dr)) => {
                        // Push farther child first so closer child pops first!
                        if dl <= dr {
                            stack.push(r);
                            stack.push(l);
                        } else {
                            stack.push(l);
                            stack.push(r);
                        }
                    }
                    (Some(_), None) => stack.push(l),
                    (None, Some(_)) => stack.push(r),
                    (None, None) => {}
                }
            }
        }
        best
    }
}

/// Convenience function matching spec signature `pick_splat_ray(bvh, splats, ray_origin, ray_dir, k_sigma, min_opacity)`.
pub fn pick_splat_ray(
    bvh: &SplatPickBvh,
    splats: &[GaussianSplat3D],
    ray_origin: Vec3,
    ray_dir: Vec3,
    k_sigma: f64,
    min_opacity: f64,
) -> Option<SplatPickHit> {
    bvh.pick_ray(splats, ray_origin, ray_dir, k_sigma, min_opacity)
}

/// Exact analytical ray-ellipsoid intersection in local rotated/scaled Gaussian coordinates (`det_f64`).
fn intersect_ray_ellipsoid(
    splat_index: usize,
    splat: &GaussianSplat3D,
    ray_origin: Vec3,
    ray_dir_unit: Vec3,
    k_sigma_sq: f64,
    min_opacity: f64,
) -> Option<SplatPickHit> {
    let r = splat.rotation_matrix();
    let r0 = Vec3::new(r.m[0][0], r.m[1][0], r.m[2][0]);
    let r1 = Vec3::new(r.m[0][1], r.m[1][1], r.m[2][1]);
    let r2 = Vec3::new(r.m[0][2], r.m[1][2], r.m[2][2]);

    let inv_sx = 1.0 / splat.scale.x.max(1e-12);
    let inv_sy = 1.0 / splat.scale.y.max(1e-12);
    let inv_sz = 1.0 / splat.scale.z.max(1e-12);

    let o_rel = ray_origin - splat.center;
    let o_l = Vec3::new(
        o_rel.dot(r0) * inv_sx,
        o_rel.dot(r1) * inv_sy,
        o_rel.dot(r2) * inv_sz,
    );
    let d_l = Vec3::new(
        ray_dir_unit.dot(r0) * inv_sx,
        ray_dir_unit.dot(r1) * inv_sy,
        ray_dir_unit.dot(r2) * inv_sz,
    );

    let a = d_l.dot(d_l);
    if !a.is_finite() || a <= 1e-24 {
        return None;
    }
    let b = o_l.dot(d_l);
    let c = o_l.dot(o_l) - k_sigma_sq;
    let disc = b * b - a * c;
    if disc < 0.0 {
        return None;
    }
    let sqrt_disc = sqrt_f64(disc);
    let t_enter = (-b - sqrt_disc) / a;
    let t_exit = (-b + sqrt_disc) / a;
    if t_exit < 0.0 {
        return None;
    }

    // Peak Gaussian density along the ray chord occurs at closest approach to local origin.
    let t_peak = (-b / a).clamp(t_enter.max(0.0), t_exit);
    let p_peak = o_l + d_l * t_peak;
    let mahal_sq = p_peak.dot(p_peak);
    if mahal_sq > k_sigma_sq + 1e-9 {
        return None;
    }
    let peak_alpha = splat.opacity * exp_f64(-0.5 * mahal_sq);
    if peak_alpha < min_opacity {
        return None;
    }

    Some(SplatPickHit {
        splat_index,
        cluster_id: splat.cluster_id,
        t_hit: t_peak,
        world_pos: ray_origin + ray_dir_unit * t_peak,
        peak_alpha,
        mahalanobis_sq: mahal_sq,
    })
}

/// Selects all splats whose projected centers fall inside `ndc_rect = [min_x, min_y, max_x, max_y]`
/// (in NDC `[-1, 1]^2`) within `[camera.z_near, camera.z_far]` and with `opacity >= min_opacity`.
pub fn pick_splats_in_frustum(
    splats: &[GaussianSplat3D],
    camera: &Camera3D,
    aspect: f64,
    ndc_rect: [f64; 4],
    min_opacity: f64,
) -> Result<Vec<usize>, VuxError> {
    camera.eye.require_finite()?;
    camera.target.require_finite()?;
    camera.up.require_finite()?;
    if !aspect.is_finite() || aspect <= 0.0 {
        return Err(VuxError::InvalidDimension);
    }
    let min_x = ndc_rect[0].min(ndc_rect[2]);
    let max_x = ndc_rect[0].max(ndc_rect[2]);
    let min_y = ndc_rect[1].min(ndc_rect[3]);
    let max_y = ndc_rect[1].max(ndc_rect[3]);

    let forward = (camera.target - camera.eye).try_normalize()?;
    let right = forward.cross(camera.up).try_normalize()?;
    let up = right.cross(forward).try_normalize()?;
    let half_h = tan_f64((0.5 * camera.fov_y_rad).clamp(1e-4, 1.55));
    let half_w = half_h * aspect;
    let focus_dist = (camera.target - camera.eye).length().max(1.0);
    let ortho_h = (focus_dist * half_h) / camera.zoom.max(1e-6);
    let ortho_w = ortho_h * aspect;

    let mut out = Vec::new();
    for (idx, s) in splats.iter().enumerate() {
        if s.opacity < min_opacity {
            continue;
        }
        let rel = s.center - camera.eye;
        let z_d = rel.dot(forward);
        if z_d < camera.z_near || z_d > camera.z_far {
            continue;
        }
        let tx = rel.dot(right);
        let ty = rel.dot(up);
        let (ndc_x, ndc_y) = if camera.orthographic {
            (tx / ortho_w, ty / ortho_h)
        } else {
            (tx / (z_d * half_w), ty / (z_d * half_h))
        };
        if ndc_x >= min_x && ndc_x <= max_x && ndc_y >= min_y && ndc_y <= max_y {
            out.push(idx);
        }
    }
    Ok(out)
}

fn build_bvh_rec(
    splats: &[GaussianSplat3D],
    aabbs: &[PickAabb],
    indices: &mut [usize],
    start: usize,
    end: usize,
    nodes: &mut Vec<BvhNode>,
) -> u32 {
    let mut bounds = PickAabb::EMPTY;
    for &i in &indices[start..end] {
        bounds.extend(aabbs[i]);
    }
    let count = end - start;
    let node_id = nodes.len() as u32;
    if count <= 8 {
        nodes.push(BvhNode {
            aabb: bounds,
            left_or_first: start as u32,
            right_or_count: count as u32,
            is_leaf: true,
        });
        return node_id;
    }

    // Reserve slot for internal node
    nodes.push(BvhNode {
        aabb: bounds,
        left_or_first: 0,
        right_or_count: 0,
        is_leaf: false,
    });

    let axis = bounds.longest_axis();
    let mid_rel = count / 2;
    indices[start..end].select_nth_unstable_by(mid_rel, |&ia, &ib| {
        let ca = match axis {
            0 => splats[ia].center.x,
            1 => splats[ia].center.y,
            _ => splats[ia].center.z,
        };
        let cb = match axis {
            0 => splats[ib].center.x,
            1 => splats[ib].center.y,
            _ => splats[ib].center.z,
        };
        ca.total_cmp(&cb).then_with(|| ia.cmp(&ib))
    });
    let mid = start + mid_rel;
    let left_id = build_bvh_rec(splats, aabbs, indices, start, mid, nodes);
    let right_id = build_bvh_rec(splats, aabbs, indices, mid, end, nodes);
    nodes[node_id as usize].left_or_first = left_id;
    nodes[node_id as usize].right_or_count = right_id;
    node_id
}
