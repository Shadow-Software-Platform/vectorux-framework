//! Real offline & runtime BFOS / Quadtree Region Raster-to-Vector Converter
//! (`VUX-SPEC-03` §3.4.1, FR-06).
//!
//! Converts any RGBA8 raster buffer into strictly analytical `VuxImagePolygon` vector regions
//! with exact OKLCH affine lightness/chroma planes (`grad_l`, `grad_c`) and honestly measured
//! pixel-by-pixel reconstruction RMSE & PSNR. ZERO raw pixel buffers are retained in the
//! returned `VuxImageAsset` or downstream `SceneIr`.

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use vux_math::{
    OklchColor, Srgb8, Vec2, VuxError, atan2_f64, hypot_f64, linear_srgb_to_srgb8, ln_f64,
    oklch_to_linear_srgb_clamped, require_finite, sincos_f64, sqrt_f64, srgb8_to_oklch,
};

use crate::scene_ir::{VuxImageAsset, VuxImagePolygon, polygons_to_primitives};

/// Finite PSNR ceiling (in dB) reported for exact zero-error (`MSE <= 1e-12`) vectorizations.
pub const LOSSLESS_PSNR_DB: f64 = 120.0;

/// Maximum pixel count permitted in a single vectorization call (64 MP anti-OOM guard).
const MAX_VECTORIZER_PIXELS: usize = 64 * 1024 * 1024;

/// 2D Summed-Area Table (Integral Image) in perceptual OKLab + alpha space enabling exact `O(1)`
/// affine `(L, C)` + orthogonal hue-deviation SSE queries over any rectangle `[x0, x1) x [y0, y1)`.
struct OklabIntegralImage {
    w: usize,
    h: usize,
    stride: usize,
    // Sums of (L, a, b, alpha)
    s_l: Vec<f64>,
    s_a: Vec<f64>,
    s_b: Vec<f64>,
    s_al: Vec<f64>,
    // Sums of squares & cross-term (L^2, a^2, b^2, a*b, alpha^2)
    s_l2: Vec<f64>,
    s_a2: Vec<f64>,
    s_b2: Vec<f64>,
    s_ab: Vec<f64>,
    s_al2: Vec<f64>,
    // First spatial moments (x*L, y*L, x*a, y*a, x*b, y*b) in top-down pixel coordinates
    s_xl: Vec<f64>,
    s_yl: Vec<f64>,
    s_xa: Vec<f64>,
    s_ya: Vec<f64>,
    s_xb: Vec<f64>,
    s_yb: Vec<f64>,
}

#[derive(Debug, Clone, Copy)]
struct RegionFit {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    base_color: OklchColor,
    /// Affine lightness gradient `(dL/dx, dL/dy)` in `+Y UP` coordinates.
    grad_l: [f64; 2],
    /// Affine chroma gradient `(dC/dx, dC/dy)` in `+Y UP` coordinates.
    grad_c: [f64; 2],
    /// Scaled perceptual SSE matching `[0, 255]^2 * 4` units for MSE/lambda comparison.
    sse_scaled: f64,
}

impl OklabIntegralImage {
    fn build(width: u32, height: u32, rgba: &[u8]) -> Result<Self, VuxError> {
        let w = width as usize;
        let h = height as usize;
        if w == 0 || h == 0 {
            return Err(VuxError::InvalidDimension);
        }
        let pixels = w
            .checked_mul(h)
            .ok_or(VuxError::ResourceLimitExceeded {
                limit: MAX_VECTORIZER_PIXELS,
                requested: usize::MAX,
            })?;
        if pixels > MAX_VECTORIZER_PIXELS {
            return Err(VuxError::ResourceLimitExceeded {
                limit: MAX_VECTORIZER_PIXELS,
                requested: pixels,
            });
        }
        let expected_bytes = pixels.checked_mul(4).ok_or(VuxError::InvalidDimension)?;
        if rgba.len() != expected_bytes {
            return Err(VuxError::InvalidDimension);
        }

        let stride = w + 1;
        let table_len = stride
            .checked_mul(h + 1)
            .ok_or(VuxError::InvalidDimension)?;

        let mut sat = Self {
            w,
            h,
            stride,
            s_l: vec![0.0; table_len],
            s_a: vec![0.0; table_len],
            s_b: vec![0.0; table_len],
            s_al: vec![0.0; table_len],
            s_l2: vec![0.0; table_len],
            s_a2: vec![0.0; table_len],
            s_b2: vec![0.0; table_len],
            s_ab: vec![0.0; table_len],
            s_al2: vec![0.0; table_len],
            s_xl: vec![0.0; table_len],
            s_yl: vec![0.0; table_len],
            s_xa: vec![0.0; table_len],
            s_ya: vec![0.0; table_len],
            s_xb: vec![0.0; table_len],
            s_yb: vec![0.0; table_len],
        };

        for py in 0..h {
            let fy = py as f64;
            let row_cur = (py + 1) * stride;
            let row_prev = py * stride;
            let mut rl = 0.0;
            let mut ra = 0.0;
            let mut rb = 0.0;
            let mut ral = 0.0;
            let mut rl2 = 0.0;
            let mut ra2 = 0.0;
            let mut rb2 = 0.0;
            let mut rab = 0.0;
            let mut ral2 = 0.0;
            let mut rxl = 0.0;
            let mut ryl = 0.0;
            let mut rxa = 0.0;
            let mut rya = 0.0;
            let mut rxb = 0.0;
            let mut ryb = 0.0;

            for px in 0..w {
                let off = (py * w + px) * 4;
                let col = srgb8_to_oklch(Srgb8::new(
                    rgba[off],
                    rgba[off + 1],
                    rgba[off + 2],
                    rgba[off + 3],
                ));
                let (sh, ch) = sincos_f64(col.h);
                let l = col.l;
                let a = col.c * ch;
                let b = col.c * sh;
                let al = col.a;
                let fx = px as f64;

                rl += l;
                ra += a;
                rb += b;
                ral += al;
                rl2 += l * l;
                ra2 += a * a;
                rb2 += b * b;
                rab += a * b;
                ral2 += al * al;
                rxl += fx * l;
                ryl += fy * l;
                rxa += fx * a;
                rya += fy * a;
                rxb += fx * b;
                ryb += fy * b;

                let c = row_cur + px + 1;
                let up = row_prev + px + 1;
                sat.s_l[c] = sat.s_l[up] + rl;
                sat.s_a[c] = sat.s_a[up] + ra;
                sat.s_b[c] = sat.s_b[up] + rb;
                sat.s_al[c] = sat.s_al[up] + ral;
                sat.s_l2[c] = sat.s_l2[up] + rl2;
                sat.s_a2[c] = sat.s_a2[up] + ra2;
                sat.s_b2[c] = sat.s_b2[up] + rb2;
                sat.s_ab[c] = sat.s_ab[up] + rab;
                sat.s_al2[c] = sat.s_al2[up] + ral2;
                sat.s_xl[c] = sat.s_xl[up] + rxl;
                sat.s_yl[c] = sat.s_yl[up] + ryl;
                sat.s_xa[c] = sat.s_xa[up] + rxa;
                sat.s_ya[c] = sat.s_ya[up] + rya;
                sat.s_xb[c] = sat.s_xb[up] + rxb;
                sat.s_yb[c] = sat.s_yb[up] + ryb;
            }
        }

        Ok(sat)
    }

    #[inline]
    fn rect_sum(&self, table: &[f64], x0: usize, y0: usize, x1: usize, y1: usize) -> f64 {
        let s = self.stride;
        table[y1 * s + x1] - table[y0 * s + x1] - table[y1 * s + x0] + table[y0 * s + x0]
    }

    /// Exact `O(1)` affine-OKLCH least-squares fit & perceptual residual SSE for `[x0, x1) x [y0, y1)`.
    fn fit_region(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> RegionFit {
        let rw = (x1 - x0) as f64;
        let rh = (y1 - y0) as f64;
        let n = rw * rh;

        let sl = self.rect_sum(&self.s_l, x0, y0, x1, y1);
        let sa = self.rect_sum(&self.s_a, x0, y0, x1, y1);
        let sb = self.rect_sum(&self.s_b, x0, y0, x1, y1);
        let sal = self.rect_sum(&self.s_al, x0, y0, x1, y1);

        let sl2 = self.rect_sum(&self.s_l2, x0, y0, x1, y1);
        let sa2 = self.rect_sum(&self.s_a2, x0, y0, x1, y1);
        let sb2 = self.rect_sum(&self.s_b2, x0, y0, x1, y1);
        let sab = self.rect_sum(&self.s_ab, x0, y0, x1, y1);
        let sal2 = self.rect_sum(&self.s_al2, x0, y0, x1, y1);

        let ml = sl / n;
        let ma = sa / n;
        let mb = sb / n;
        let mal = sal / n;

        let mc = hypot_f64(ma, mb);
        let (hue, ch, sh) = if mc > 1.0e-9 {
            let mut h = atan2_f64(mb, ma);
            if h < 0.0 {
                h += vux_math::TAU;
            }
            (h, ma / mc, mb / mc)
        } else {
            (0.0, 1.0, 0.0)
        };

        // Orthogonal coordinate moments on integer grid [x0..x1) x [y0..y1)
        let cx = (x0 as f64) + 0.5 * (rw - 1.0);
        let cy = (y0 as f64) + 0.5 * (rh - 1.0);
        let var_x = if x1 - x0 > 1 {
            rh * rw * (rw * rw - 1.0) / 12.0
        } else {
            0.0
        };
        let var_y = if y1 - y0 > 1 {
            rw * rh * (rh * rh - 1.0) / 12.0
        } else {
            0.0
        };

        let sxl = self.rect_sum(&self.s_xl, x0, y0, x1, y1);
        let syl = self.rect_sum(&self.s_yl, x0, y0, x1, y1);
        let sxa = self.rect_sum(&self.s_xa, x0, y0, x1, y1);
        let sya = self.rect_sum(&self.s_ya, x0, y0, x1, y1);
        let sxb = self.rect_sum(&self.s_xb, x0, y0, x1, y1);
        let syb = self.rect_sum(&self.s_yb, x0, y0, x1, y1);

        let gl_x = if var_x > 0.0 {
            (sxl - cx * sl) / var_x
        } else {
            0.0
        };
        let gl_y_down = if var_y > 0.0 {
            (syl - cy * sl) / var_y
        } else {
            0.0
        };

        // Projected chroma along fixed hue axis u_h = (ch, sh)
        let sc = sa * ch + sb * sh;
        let sc2 = ch * ch * sa2 + 2.0 * ch * sh * sab + sh * sh * sb2;
        let sxc = sxa * ch + sxb * sh;
        let syc = sya * ch + syb * sh;

        let gc_x = if var_x > 0.0 {
            (sxc - cx * sc) / var_x
        } else {
            0.0
        };
        let gc_y_down = if var_y > 0.0 {
            (syc - cy * sc) / var_y
        } else {
            0.0
        };

        // Residual SSE along L, along C_proj, perpendicular to hue u_h, and along alpha
        let sse_l = ((sl2 - n * ml * ml) - gl_x * gl_x * var_x - gl_y_down * gl_y_down * var_y)
            .max(0.0);
        let sse_c_proj =
            ((sc2 - n * mc * mc) - gc_x * gc_x * var_x - gc_y_down * gc_y_down * var_y).max(0.0);
        let sse_hue_perp = (sh * sh * sa2 - 2.0 * sh * ch * sab + ch * ch * sb2).max(0.0);
        let sse_alpha = (sal2 - n * mal * mal).max(0.0);

        // Scale normalized OKLab SSE into approximate 4-channel [0, 255]^2 scale
        const SCALE: f64 = 255.0 * 255.0;
        let sse_scaled = (sse_l + 4.0 * (sse_c_proj + sse_hue_perp) + sse_alpha) * SCALE;

        RegionFit {
            x0,
            y0,
            x1,
            y1,
            base_color: OklchColor::new(ml.clamp(0.0, 1.0), mc.max(0.0), hue, mal.clamp(0.0, 1.0)),
            // Flip d/dy sign because VuxImagePolygon vertices use +Y UP world coordinates!
            grad_l: [gl_x, -gl_y_down],
            grad_c: [gc_x, -gc_y_down],
            sse_scaled,
        }
    }
}

/// Converts an RGBA8 raster buffer into strictly analytical `VuxImagePolygon` vector regions
/// using adaptive Quadtree / Axis-BSP splitting bounded by `max_error_mse` (on `[0, 255]^2` scale)
/// and `max_regions`, reporting exact pixel-by-pixel measured `rmse` and `psnr_db`.
pub fn vectorize_raster_rgba(
    width: u32,
    height: u32,
    rgba: &[u8],
    max_error_mse: f64,
    max_regions: usize,
) -> Result<VuxImageAsset, VuxError> {
    require_finite(max_error_mse)?;
    if max_error_mse < 0.0 || max_regions == 0 {
        return Err(VuxError::InvalidDimension);
    }

    let sat = OklabIntegralImage::build(width, height, rgba)?;
    let total_channels = (width as f64) * (height as f64) * 4.0;
    let sse_budget = max_error_mse * total_channels;

    // Deterministic priority queue keyed by (descending quantized SSE, y0, x0, x1, y1, token)
    let root = sat.fit_region(0, 0, sat.w, sat.h);
    let mut leaves: BTreeMap<usize, RegionFit> = BTreeMap::new();
    let mut pq: BTreeMap<(u64, usize, usize, usize), usize> = BTreeMap::new();
    let mut next_id = 0usize;

    let mut total_sse = root.sse_scaled;
    leaves.insert(next_id, root);
    if (root.x1 - root.x0 > 1 || root.y1 - root.y0 > 1) && root.sse_scaled > 1.0e-9 {
        pq.insert(priority_key(&root, next_id), next_id);
    }
    next_id += 1;

    while leaves.len() < max_regions && total_sse > sse_budget {
        let Some((key, leaf_id)) = pq.pop_first() else {
            break;
        };
        let _ = key;
        let Some(region) = leaves.get(&leaf_id).copied() else {
            continue;
        };
        if region.sse_scaled <= 1.0e-9 {
            break;
        }

        let rw = region.x1 - region.x0;
        let rh = region.y1 - region.y0;
        let spare = max_regions - leaves.len();

        // Evaluate candidate 2-way (V/H) and 4-way (Quadtree) splits, selecting highest SSE gain per added region
        let mut best_children: Vec<RegionFit> = Vec::new();
        let mut best_gain_per_leaf = -1.0f64;

        // Candidate 1: 4-way Quadtree split (if both dims >= 2 and room for +3 leaves)
        if rw >= 2 && rh >= 2 && spare >= 3 {
            let mx = region.x0 + rw / 2;
            let my = region.y0 + rh / 2;
            let c0 = sat.fit_region(region.x0, region.y0, mx, my);
            let c1 = sat.fit_region(mx, region.y0, region.x1, my);
            let c2 = sat.fit_region(region.x0, my, mx, region.y1);
            let c3 = sat.fit_region(mx, my, region.x1, region.y1);
            let child_sse = c0.sse_scaled + c1.sse_scaled + c2.sse_scaled + c3.sse_scaled;
            let gain = (region.sse_scaled - child_sse).max(0.0) / 3.0;
            if gain > best_gain_per_leaf {
                best_gain_per_leaf = gain;
                best_children = vec![c0, c1, c2, c3];
            }
        }

        // Candidate 2: 2-way Vertical BSP splits (midpoint & quarters)
        if rw >= 2 && spare >= 1 {
            let cuts = candidate_cuts(region.x0, region.x1);
            for mx in cuts {
                let c0 = sat.fit_region(region.x0, region.y0, mx, region.y1);
                let c1 = sat.fit_region(mx, region.y0, region.x1, region.y1);
                let gain = (region.sse_scaled - (c0.sse_scaled + c1.sse_scaled)).max(0.0);
                if gain > best_gain_per_leaf {
                    best_gain_per_leaf = gain;
                    best_children = vec![c0, c1];
                }
            }
        }

        // Candidate 3: 2-way Horizontal BSP splits (midpoint & quarters)
        if rh >= 2 && spare >= 1 {
            let cuts = candidate_cuts(region.y0, region.y1);
            for my in cuts {
                let c0 = sat.fit_region(region.x0, region.y0, region.x1, my);
                let c1 = sat.fit_region(region.x0, my, region.x1, region.y1);
                let gain = (region.sse_scaled - (c0.sse_scaled + c1.sse_scaled)).max(0.0);
                if gain > best_gain_per_leaf {
                    best_gain_per_leaf = gain;
                    best_children = vec![c0, c1];
                }
            }
        }

        if best_children.is_empty() {
            continue;
        }

        leaves.remove(&leaf_id);
        total_sse -= region.sse_scaled;

        for child in best_children {
            total_sse += child.sse_scaled;
            let cid = next_id;
            next_id += 1;
            leaves.insert(cid, child);
            if (child.x1 - child.x0 > 1 || child.y1 - child.y0 > 1) && child.sse_scaled > 1.0e-9 {
                pq.insert(priority_key(&child, cid), cid);
            }
        }
    }

    // Order leaves deterministically by (y0, x0, y1, x1)
    let mut final_regions: Vec<RegionFit> = leaves.into_values().collect();
    final_regions.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));

    finalize_asset(&sat, rgba, &final_regions)
}

/// Rate-distortion BFOS Lagrangian DP Quadtree raster vectorizer (`VUX-SPEC-03` §3.4.1).
///
/// Minimizes strictly additive `J(T) = D(T) + lambda * |leaves(T)|` via bottom-up iterative
/// post-order BFOS Dynamic Programming (`J_leaf <= J_split`, zero recursion!).
pub fn vectorize_raster(
    rgba: &[u8],
    width: u32,
    height: u32,
    lambda: f64,
) -> Result<VuxImageAsset, VuxError> {
    require_finite(lambda)?;
    if lambda < 0.0 {
        return Err(VuxError::InvalidDimension);
    }

    let sat = OklabIntegralImage::build(width, height, rgba)?;

    struct QtNode {
        fit: RegionFit,
        children: [usize; 4],
        child_count: u8,
        pruned_to_leaf: bool,
        best_cost: f64,
    }

    // Hard tree node cap keeps offline/runtime BFOS bounded on large images
    const MAX_TREE_NODES: usize = 65_536;
    let mut tree: Vec<QtNode> = Vec::with_capacity(256);
    tree.push(QtNode {
        fit: sat.fit_region(0, 0, sat.w, sat.h),
        children: [0; 4],
        child_count: 0,
        pruned_to_leaf: true,
        best_cost: 0.0,
    });

    // Iterative breadth-first / pre-order quadtree expansion
    let mut expand_idx = 0usize;
    while expand_idx < tree.len() && tree.len() + 4 <= MAX_TREE_NODES {
        let fit = tree[expand_idx].fit;
        let rw = fit.x1 - fit.x0;
        let rh = fit.y1 - fit.y0;
        if fit.sse_scaled > 1.0e-6 && (rw > 1 || rh > 1) {
            let mut kids = [0usize; 4];
            let mut kcount = 0u8;
            if rw >= 2 && rh >= 2 {
                let mx = fit.x0 + rw / 2;
                let my = fit.y0 + rh / 2;
                let rects = [
                    (fit.x0, fit.y0, mx, my),
                    (mx, fit.y0, fit.x1, my),
                    (fit.x0, my, mx, fit.y1),
                    (mx, my, fit.x1, fit.y1),
                ];
                for (ax0, ay0, ax1, ay1) in rects {
                    let cid = tree.len();
                    tree.push(QtNode {
                        fit: sat.fit_region(ax0, ay0, ax1, ay1),
                        children: [0; 4],
                        child_count: 0,
                        pruned_to_leaf: true,
                        best_cost: 0.0,
                    });
                    kids[kcount as usize] = cid;
                    kcount += 1;
                }
            } else if rw >= 2 {
                let mx = fit.x0 + rw / 2;
                for (ax0, ax1) in [(fit.x0, mx), (mx, fit.x1)] {
                    let cid = tree.len();
                    tree.push(QtNode {
                        fit: sat.fit_region(ax0, fit.y0, ax1, fit.y1),
                        children: [0; 4],
                        child_count: 0,
                        pruned_to_leaf: true,
                        best_cost: 0.0,
                    });
                    kids[kcount as usize] = cid;
                    kcount += 1;
                }
            } else if rh >= 2 {
                let my = fit.y0 + rh / 2;
                for (ay0, ay1) in [(fit.y0, my), (my, fit.y1)] {
                    let cid = tree.len();
                    tree.push(QtNode {
                        fit: sat.fit_region(fit.x0, ay0, fit.x1, ay1),
                        children: [0; 4],
                        child_count: 0,
                        pruned_to_leaf: true,
                        best_cost: 0.0,
                    });
                    kids[kcount as usize] = cid;
                    kcount += 1;
                }
            }
            tree[expand_idx].children = kids;
            tree[expand_idx].child_count = kcount;
        }
        expand_idx += 1;
    }

    // Bottom-up BFOS DP (reverse node index is guaranteed topological post-order!)
    for idx in (0..tree.len()).rev() {
        let leaf_cost = tree[idx].fit.sse_scaled + lambda;
        let cc = tree[idx].child_count as usize;
        if cc == 0 {
            tree[idx].pruned_to_leaf = true;
            tree[idx].best_cost = leaf_cost;
        } else {
            let mut split_cost = 0.0f64;
            for k in 0..cc {
                split_cost += tree[tree[idx].children[k]].best_cost;
            }
            if leaf_cost <= split_cost {
                tree[idx].pruned_to_leaf = true;
                tree[idx].best_cost = leaf_cost;
            } else {
                tree[idx].pruned_to_leaf = false;
                tree[idx].best_cost = split_cost;
            }
        }
    }

    // Collect optimal pruned leaves strictly iteratively
    let mut final_regions = Vec::new();
    let mut stack = vec![0usize];
    while let Some(idx) = stack.pop() {
        let node = &tree[idx];
        if node.pruned_to_leaf || node.child_count == 0 {
            final_regions.push(node.fit);
        } else {
            for k in (0..(node.child_count as usize)).rev() {
                stack.push(node.children[k]);
            }
        }
    }
    final_regions.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));

    finalize_asset(&sat, rgba, &final_regions)
}

fn candidate_cuts(lo: usize, hi: usize) -> Vec<usize> {
    let span = hi - lo;
    let mut cuts = Vec::with_capacity(3);
    let mid = lo + span / 2;
    cuts.push(mid);
    if span >= 4 {
        let q1 = lo + span / 4;
        let q3 = lo + (3 * span) / 4;
        if q1 > lo && q1 < mid {
            cuts.push(q1);
        }
        if q3 > mid && q3 < hi {
            cuts.push(q3);
        }
    }
    cuts
}

fn priority_key(r: &RegionFit, id: usize) -> (u64, usize, usize, usize) {
    // Invert quantized SSE so BTreeMap::pop_first pops the HIGHEST-error region deterministically.
    let q = (r.sse_scaled.clamp(0.0, 1.0e15) * 1000.0) as u64;
    (u64::MAX - q, r.y0, r.x0, id)
}

fn finalize_asset(
    sat: &OklabIntegralImage,
    rgba: &[u8],
    regions: &[RegionFit],
) -> Result<VuxImageAsset, VuxError> {
    let wf = sat.w as f64;
    let hf = sat.h as f64;

    let mut polygons = Vec::with_capacity(regions.len());
    let mut total_sq_err = 0.0f64;

    for r in regions {
        let x0_f = r.x0 as f64;
        let x1_f = r.x1 as f64;
        // Map raster top-down y in [0, H] to right-handed +Y UP world space [0, H]
        let y_bot = hf - (r.y1 as f64);
        let y_top = hf - (r.y0 as f64);

        let poly = VuxImagePolygon {
            vertices: vec![
                Vec2::new(x0_f, y_bot),
                Vec2::new(x1_f, y_bot),
                Vec2::new(x1_f, y_top),
                Vec2::new(x0_f, y_top),
            ],
            base_color: r.base_color,
            grad_l: r.grad_l,
            grad_c: r.grad_c,
        };

        // Measure TRUE pixel-by-pixel reconstruction error of `poly` against source `rgba`
        let cx = 0.5 * (x0_f + x1_f);
        let cy = 0.5 * (y_bot + y_top);

        for py in r.y0..r.y1 {
            let wy = hf - ((py as f64) + 0.5);
            let dy = wy - cy;
            for px in r.x0..r.x1 {
                let wx = (px as f64) + 0.5;
                let dx = wx - cx;

                let l = (poly.base_color.l + poly.grad_l[0] * dx + poly.grad_l[1] * dy)
                    .clamp(0.0, 1.0);
                let c = (poly.base_color.c + poly.grad_c[0] * dx + poly.grad_c[1] * dy).max(0.0);
                let reconstructed_ok = OklchColor::new(l, c, poly.base_color.h, poly.base_color.a);
                let lin = oklch_to_linear_srgb_clamped(reconstructed_ok)?;
                let rec = linear_srgb_to_srgb8(lin);

                let off = (py * sat.w + px) * 4;
                let dr = (rgba[off] as f64) - (rec.r as f64);
                let dg = (rgba[off + 1] as f64) - (rec.g as f64);
                let db = (rgba[off + 2] as f64) - (rec.b as f64);
                let da = (rgba[off + 3] as f64) - (rec.a as f64);
                total_sq_err += dr * dr + dg * dg + db * db + da * da;
            }
        }

        polygons.push(poly);
    }

    let mse = total_sq_err / (wf * hf * 4.0);
    let rmse = sqrt_f64(mse);
    let psnr_db = if mse <= 1.0e-12 {
        LOSSLESS_PSNR_DB
    } else {
        let log10_ratio = ln_f64((255.0 * 255.0) / mse) / ln_f64(10.0);
        (10.0 * log10_ratio).min(LOSSLESS_PSNR_DB)
    };

    let primitives = polygons_to_primitives(&polygons, 0, 0.0);

    Ok(VuxImageAsset {
        width: wf,
        height: hf,
        polygons,
        primitives,
        rmse,
        psnr_db,
    })
}
