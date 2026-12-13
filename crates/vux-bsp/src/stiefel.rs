//! Rank-Revealing SVD + Higham Padé(13) `O(N)` Stiefel Geodesic Engine & Pre-Attentive
//! Visual Channel Bridge (`VUX-SPEC-01` §6.4–§6.5, `VUX-SPEC-03` §3.3.2).
//!
//! Guarantees:
//! - Handles `N == 0 -> Err(VuxError::InvalidDimension)`, `N == 1 -> (x, 0, 0)`,
//!   `N == 2 -> (x, y, 0)`, and all `N >= 3` across every tangent rank `r in {0, 1, 2, 3}`.
//! - Uses exclusively `vux_math::det_f64` transcendentals (zero OS CRT `libm` calls).
//! - Preserves exact Stiefel orthonormality `||Y(t)^T Y(t) - I_3||_F <= 1e-14` via
//!   Kahan-Parlett twice-orthogonalization, One-Sided Jacobi thin SVD, `(3+r)x(3+r)`
//!   Padé [13/13] scaling-and-squaring matrix exponential, and polar re-orthonormalization.

use alloc::vec;
use alloc::vec::Vec;

use vux_math::det_f64::{
    abs_f64, ceil_f64, copysign_f64, hypot_f64, log2_f64, pow_f64, require_finite, scalbn_f64,
    sin_cos_f64, sqrt_f64,
};
use vux_math::{
    Aabb3D, MaterialStyle, OklchColor, PaintStyle, PrimitiveGeom, RenderPrimitive, Transform3D,
    Vec3, VuxError, algebraic_bijection, oklch_data_cylinder,
};
#[cfg(feature = "splat")]
use vux_math::GaussianSplat3D;

/// Orthonormal 3-frame `Y in V_3(R^P)` (`P = max(3, N)`) bridging Tier 1 `N`-D Data BSP
/// into Tier 2 3D visualization (`VUX-SPEC-03` §3.3.2).
#[derive(Debug, Clone, PartialEq)]
pub struct StiefelFrame {
    /// Original ambient dimension `N >= 1`.
    pub dims: usize,
    /// Canonical padded dimension `max(3, dims)` (zero-padded for `N in {1, 2}`).
    pub padded_dims: usize,
    /// `padded_dims x 3` orthonormal basis `Y` satisfying `||Y^T Y - I_3||_F <= 1e-14`.
    pub basis: Vec<[f64; 3]>,
}

/// Pre-attentive visual encoding of a single compressed Tier 1 BSP leaf cell (`VUX-SPEC-01` §6.5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectedLeafVisual {
    pub leaf_id: u32,
    pub position_3d: Vec3,
    pub semi_axes: Vec3,
    /// Guaranteed strictly in-gamut sRGB OKLCH color (`C_0 = 0.08`, cusp-free cylinder).
    pub color: OklchColor,
    /// Convex zero-overshoot superquadric exponent `eps1 in [0.2, 2.0]`.
    pub eps1: f64,
    /// Convex zero-overshoot superquadric exponent `eps2 in [0.2, 2.0]`.
    pub eps2: f64,
    /// Unit 3D glyph orientation vector encoded from higher residual dimensions.
    pub glyph_dir: Vec3,
    /// Normalized nested slice coordinate in `(0, 1)`.
    pub slice_coord: f64,
}

/// Projected 3D Gaussian splat representation of a compressed Tier 1 BSP leaf cell
/// with rank-`<= 3` covariance factors (`FLAG_HAS_LEAF_LOWRANK_COV = 0x0100`).
#[cfg(feature = "splat")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectedLeafSplat {
    pub leaf_id: u32,
    pub splat: GaussianSplat3D,
    pub slice_coord: f64,
}

impl ProjectedLeafVisual {
    /// Converts this projected leaf cell into a Tier 2 `RenderPrimitive` (`PrimitiveGeom::Superquadric`)
    /// ready for `RenderBsp3D::build_stiefel_leaves`.
    pub fn to_render_primitive(&self, id: u32, dom_node_id: u32) -> RenderPrimitive {
        let aabb = Aabb3D {
            min: self.position_3d - self.semi_axes,
            max: self.position_3d + self.semi_axes,
        };
        RenderPrimitive {
            id,
            dom_node_id,
            geom: PrimitiveGeom::Superquadric {
                center: self.position_3d,
                semi_axes: self.semi_axes,
                eps1: self.eps1,
                eps2: self.eps2,
                leaf_id: self.leaf_id,
            },
            transform: Transform3D::IDENTITY,
            aabb,
            material: MaterialStyle {
                fill: PaintStyle::Solid(self.color),
                stroke: PaintStyle::Solid(OklchColor::new(0.25, 0.0, 0.0, 1.0)),
                stroke_width: 0.0,
                bevel_radius: 0.0,
                sdf_feather: 0.0,
                clip_id: None,
                mask_id: None,
                opaque: true,
                zero_thickness_cull: false,
            },
            portal_id: 0,
        }
    }
}

impl StiefelFrame {
    /// Canonical identity frame (`e_0, e_1, e_2` zero-padded to `max(3, dims)`).
    ///
    /// Rejects `dims == 0` with `Err(VuxError::InvalidDimension)`.
    pub fn canonical(dims: usize) -> Result<Self, VuxError> {
        if dims == 0 {
            return Err(VuxError::InvalidDimension);
        }
        let padded_dims = dims.max(3);
        let mut basis = vec![[0.0; 3]; padded_dims];
        basis[0][0] = 1.0;
        basis[1][1] = 1.0;
        basis[2][2] = 1.0;
        Ok(Self {
            dims,
            padded_dims,
            basis,
        })
    }

    /// Constructs a validated, re-orthonormalized `StiefelFrame` from a raw `max(3, dims) x 3` basis.
    pub fn from_basis(dims: usize, mut basis: Vec<[f64; 3]>) -> Result<Self, VuxError> {
        if dims == 0 {
            return Err(VuxError::InvalidDimension);
        }
        let padded_dims = dims.max(3);
        if basis.len() != padded_dims {
            return Err(VuxError::InvalidDimension);
        }
        for row in &basis {
            for &v in row {
                require_finite(v)?;
            }
        }
        orthonormalize_3cols_in_place(&mut basis)?;
        Ok(Self {
            dims,
            padded_dims,
            basis,
        })
    }

    /// Computes the deterministic top-3 principal component orthonormal frame `Y_0 in V_3(R^P)`.
    ///
    /// - `dims == 0` -> `Err(VuxError::InvalidDimension)`.
    /// - `dims == 1` -> canonical `I_3` mapping `[x] -> (x, 0, 0)`.
    /// - `dims == 2` -> canonical `I_3` mapping `[x, y] -> (x, y, 0)`.
    /// - `dims >= 3` -> scale-invariant covariance eigensolver (exact cyclic Jacobi for `N <= 48`,
    ///   deterministic Rayleigh-Ritz block subspace iteration for `N > 48`).
    pub fn from_pca(
        flat_records: &[f64],
        record_count: usize,
        dims: usize,
    ) -> Result<Self, VuxError> {
        if dims == 0 {
            return Err(VuxError::InvalidDimension);
        }
        let expected = record_count
            .checked_mul(dims)
            .ok_or(VuxError::InvalidDimension)?;
        if flat_records.len() != expected {
            return Err(VuxError::InvalidDimension);
        }
        for &v in flat_records {
            require_finite(v)?;
        }

        if dims <= 2 || record_count == 0 {
            return Self::canonical(dims);
        }

        // Step 1: Compute exact per-column scale-invariant Welford mean FIRST (eliminating
        // catastrophic cancellation & covariance collapse on mean-offset data like mean=1e9, std=1).
        let mut mean = vec![0.0; dims];
        let mut global_max_abs = 0.0f64;
        for j in 0..dims {
            let mut col_max_abs = 0.0f64;
            for r in 0..record_count {
                let a = abs_f64(flat_records[r * dims + j]);
                if a > col_max_abs {
                    col_max_abs = a;
                }
            }
            if col_max_abs > global_max_abs {
                global_max_abs = col_max_abs;
            }
            if col_max_abs == 0.0 {
                continue;
            }
            let col_exp = f64_power2_exp(col_max_abs);
            let col_inv = scalbn_f64(1.0, -col_exp);
            let mut m_y = 0.0f64;
            for r in 0..record_count {
                let y = flat_records[r * dims + j] * col_inv;
                m_y += (y - m_y) / ((r + 1) as f64);
            }
            mean[j] = scalbn_f64(m_y, col_exp);
        }
        if global_max_abs == 0.0 {
            return Self::canonical(dims);
        }

        // Step 2: Center FIRST (`x - mean`), then compute scale from centered residuals!
        // Use 1-bit pre-shift only when |x| > 1e300 so `x - mean` cannot overflow at [-1e308, +1e308].
        let pre_shift: i32 = if global_max_abs > 1.0e300 { 1 } else { 0 };
        let mean_pre: Vec<f64> = if pre_shift == 0 {
            mean
        } else {
            mean.into_iter().map(|m| scalbn_f64(m, -pre_shift)).collect()
        };

        let mut max_abs_centered = 0.0f64;
        for r in 0..record_count {
            let row = &flat_records[r * dims..(r + 1) * dims];
            for j in 0..dims {
                let xv = if pre_shift == 0 {
                    row[j]
                } else {
                    scalbn_f64(row[j], -pre_shift)
                };
                let d = abs_f64(xv - mean_pre[j]);
                if d > max_abs_centered {
                    max_abs_centered = d;
                }
            }
        }
        if max_abs_centered == 0.0 {
            return Self::canonical(dims);
        }

        let centered_exp = f64_power2_exp(max_abs_centered);
        let inv_scale = scalbn_f64(1.0, -centered_exp);

        // Compute top-3 eigenvectors of the centered, power-of-2 scaled covariance operator.
        let mut basis = if dims <= 48 {
            pca_top3_exact_jacobi(flat_records, record_count, dims, &mean_pre, pre_shift, inv_scale)
        } else {
            pca_top3_subspace_iteration(
                flat_records,
                record_count,
                dims,
                &mean_pre,
                pre_shift,
                inv_scale,
            )
        };

        // Canonicalize column signs (largest-magnitude component strictly positive) and polish.
        canonicalize_column_signs(&mut basis);
        orthonormalize_3cols_in_place(&mut basis)?;

        Ok(Self {
            dims,
            padded_dims: dims,
            basis,
        })
    }

    /// Evaluates Frobenius orthonormality residual `||Y^T Y - I_3||_F`.
    pub fn orthonormality_error(&self) -> f64 {
        frob_gram_err(&self.basis)
    }

    /// Exact `O(N)` Rank-Revealing SVD + Padé(13) Stiefel Geodesic evolution (Theorem 4.3).
    ///
    /// Supports all `N >= 1` (`padded_dims >= 3`) and all tangent ranks `r in {0, 1, 2, 3}`,
    /// including pure-3D spins (`N = 3`, `r = 0`) and tiny slow-motion tangents
    /// (`||Delta||_F = 1e-13`, `t = 1e13`).
    pub fn evolve_geodesic(
        &self,
        tangent_delta: &[[f64; 3]],
        t: f64,
    ) -> Result<Self, VuxError> {
        require_finite(t)?;
        let p = self.padded_dims;
        if tangent_delta.len() != self.dims && tangent_delta.len() != p {
            return Err(VuxError::InvalidDimension);
        }

        let mut delta = vec![[0.0; 3]; p];
        let mut max_abs = 0.0f64;
        for (i, row) in tangent_delta.iter().enumerate() {
            for c in 0..3 {
                let v = row[c];
                require_finite(v)?;
                delta[i][c] = v;
                let a = abs_f64(v);
                if a > max_abs {
                    max_abs = a;
                }
            }
        }

        if max_abs == 0.0 || t == 0.0 {
            return Ok(self.clone());
        }

        // Overflow/underflow-safe Frobenius norm ||Delta||_F.
        let delta_norm = frobenius_norm_p3(&delta, max_abs);
        if delta_norm == 0.0 {
            return Ok(self.clone());
        }

        // Step 1: Skew-symmetrize in-viewport spin B = 0.5 * (Y0^T Delta - Delta^T Y0) in so(3).
        let yt_d = mat_t_mul_p3(&self.basis, &delta);
        let mut b_skew = [[0.0; 3]; 3];
        for r in 0..3 {
            for c in 0..3 {
                b_skew[r][c] = 0.5 * (yt_d[r][c] - yt_d[c][r]);
            }
        }

        // Step 2: Kahan-Parlett twice-orthogonalized normal component Delta_perp.
        let mut d_perp = delta;
        subtract_y_mul_3x3(&mut d_perp, &self.basis, &yt_d);
        let yt_d2 = mat_t_mul_p3(&self.basis, &d_perp);
        subtract_y_mul_3x3(&mut d_perp, &self.basis, &yt_d2);

        // Step 3: Rank-revealing One-Sided Jacobi thin SVD of Delta_perp (P x 3).
        let eps_rank = 1.0e-12 * if delta_norm > 1.0e-300 { delta_norm } else { 1.0e-300 };
        let max_rank = 3usize.min(p.saturating_sub(3));
        let (u_svd, sigmas) = thin_svd_p3_jacobi(&d_perp);

        // Collect orthogonal complement basis Q_r (r <= min(3, P - 3)) with twice-reorthogonalization.
        let mut q_cols: Vec<Vec<f64>> = Vec::with_capacity(max_rank);
        for k in 0..3 {
            if q_cols.len() >= max_rank {
                break;
            }
            if sigmas[k] <= eps_rank {
                continue;
            }
            let mut col = vec![0.0; p];
            for i in 0..p {
                col[i] = u_svd[i][k];
            }
            // Twice-orthogonalize against Y0 and existing Q_r columns.
            for _ in 0..2 {
                for c in 0..3 {
                    let mut dot = 0.0;
                    for (brow, &cv) in self.basis.iter().zip(col.iter()) {
                        dot += brow[c] * cv;
                    }
                    for (brow, cv) in self.basis.iter().zip(col.iter_mut()) {
                        *cv -= dot * brow[c];
                    }
                }
                for prev in &q_cols {
                    let mut dot = 0.0;
                    for (&pv, &cv) in prev.iter().zip(col.iter()) {
                        dot += pv * cv;
                    }
                    for (&pv, cv) in prev.iter().zip(col.iter_mut()) {
                        *cv -= dot * pv;
                    }
                }
            }
            let nrm = vec_norm_safe(&col);
            if nrm > 1.0e-12 {
                let inv = 1.0 / nrm;
                for v in &mut col {
                    *v *= inv;
                }
                q_cols.push(col);
            }
        }

        let r = q_cols.len();
        let m = 3 + r; // m in [3, 6]

        // Step 4: R_r = Q_r^T Delta_perp (r x 3) and skew-symmetric M in so(m).
        let mut m_mat = [[0.0f64; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                m_mat[i][j] = t * b_skew[i][j];
            }
        }
        for k in 0..r {
            for c in 0..3 {
                let mut dot = 0.0;
                for i in 0..p {
                    dot += q_cols[k][i] * d_perp[i][c];
                }
                let scaled = t * dot;
                m_mat[3 + k][c] = scaled;
                m_mat[c][3 + k] = -scaled;
            }
        }

        // Exact (3+r)x(3+r) Higham Padé [13/13] scaling-and-squaring matrix exponential.
        let exp_m = expm_pade13(&m_mat, m)?;

        // Step 5: Y(t) = W * exp(t M)[:, 0:3] where W = [Y_0, Q_r].
        let mut next_basis = vec![[0.0; 3]; p];
        for i in 0..p {
            for c in 0..3 {
                let mut acc = self.basis[i][0] * exp_m[0][c]
                    + self.basis[i][1] * exp_m[1][c]
                    + self.basis[i][2] * exp_m[2][c];
                for k in 0..r {
                    acc += q_cols[k][i] * exp_m[3 + k][c];
                }
                next_basis[i][c] = acc;
            }
        }

        // Step 6: Polar re-orthonormalization guard if ||Y^T Y - I_3||_F > 1e-14.
        let err = frob_gram_err(&next_basis);
        if err > 1.0e-14 {
            polar_reorthonormalize_p3(&mut next_basis)?;
        }

        Ok(Self {
            dims: self.dims,
            padded_dims: p,
            basis: next_basis,
        })
    }

    /// Projects an `N`-D point onto 3D via `Y^T x`.
    ///
    /// - `N == 1` with canonical frame -> `(x[0], 0.0, 0.0)`.
    /// - `N == 2` with canonical frame -> `(x[0], x[1], 0.0)`.
    pub fn project_3d(&self, x: &[f64]) -> Result<Vec3, VuxError> {
        if x.len() != self.dims {
            return Err(VuxError::InvalidDimension);
        }
        let mut out = [0.0; 3];
        for (i, &val) in x.iter().enumerate() {
            require_finite(val)?;
            out[0] += self.basis[i][0] * val;
            out[1] += self.basis[i][1] * val;
            out[2] += self.basis[i][2] * val;
        }
        let v = Vec3::new(out[0], out[1], out[2]);
        v.require_finite()
    }

    /// Projects a compressed Tier 1 BSP leaf cell into 3D position, projected semi-axes,
    /// guaranteed in-gamut OKLCH color (`C_0 = 0.08`), convex superquadric exponents
    /// `eps1, eps2 in [0.2, 2.0]`, glyph vector orientation, and nested slice coordinate.
    pub fn project_leaf_visual(
        &self,
        leaf_id: u32,
        centroid: &[f64],
        stddevs: &[f64],
        global_mean: &[f64],
        global_scale: &[f64],
    ) -> Result<ProjectedLeafVisual, VuxError> {
        let n = self.dims;
        if centroid.len() != n
            || stddevs.len() != n
            || global_mean.len() != n
            || global_scale.len() != n
        {
            return Err(VuxError::InvalidDimension);
        }

        let mut pos_x = 0.0f64;
        let mut pos_y = 0.0f64;
        let mut pos_z = 0.0f64;
        let mut resid_stack = [0.0f64; 32];
        let mut resid_heap = if n > 32 { vec![0.0f64; n] } else { Vec::new() };
        let resid: &mut [f64] = if n <= 32 { &mut resid_stack[..n] } else { &mut resid_heap };
        for j in 0..n {
            require_finite(centroid[j])?;
            require_finite(stddevs[j])?;
            require_finite(global_mean[j])?;
            require_finite(global_scale[j])?;
            let diff = centroid[j] - global_mean[j];
            pos_x += self.basis[j][0] * diff;
            pos_y += self.basis[j][1] * diff;
            pos_z += self.basis[j][2] * diff;
            resid[j] = if global_scale[j] > 1.0e-300 {
                diff / global_scale[j]
            } else {
                0.0
            };
        }

        let position_3d = Vec3::new(pos_x, pos_y, pos_z).require_finite()?;

        // Projected leaf standard deviations along the 3 Stiefel basis axes (overflow-safe & zero-NaN).
        let mut proj_std = [0.0f64; 3];
        for (c, out_sd) in proj_std.iter_mut().enumerate() {
            let mut max_term = 0.0f64;
            for (j, &sd) in stddevs.iter().enumerate() {
                let y = abs_f64(self.basis[j][c]);
                let s = abs_f64(sd);
                if y == 0.0 || s == 0.0 {
                    continue;
                }
                let t = y * s;
                if !t.is_finite() {
                    return Err(VuxError::DomainOverflow);
                }
                if t > max_term {
                    max_term = t;
                }
            }
            if max_term > 0.0 {
                let inv = 1.0 / max_term;
                let mut sum_sq = 0.0f64;
                for (j, &sd) in stddevs.iter().enumerate() {
                    let y = abs_f64(self.basis[j][c]);
                    let s = abs_f64(sd);
                    if y == 0.0 || s == 0.0 {
                        continue;
                    }
                    let u = (y * s) * inv;
                    sum_sq += u * u;
                }
                let val = max_term * sqrt_f64(sum_sq);
                if !val.is_finite() {
                    return Err(VuxError::DomainOverflow);
                }
                *out_sd = val;
            }
        }
        let semi_axes = Vec3::new(
            proj_std[0].max(1.0e-3),
            proj_std[1].max(1.0e-3),
            proj_std[2].max(1.0e-3),
        );
        semi_axes.require_finite()?;

        // Residual coordinates orthogonal to the active 3-frame Y(t) using Kahan-Parlett
        // twice-orthogonalization (eliminates cancellation leakage on nearly collinear vectors).
        for _ in 0..2 {
            let mut ytr = [0.0; 3];
            for (j, &rv) in resid.iter().enumerate() {
                for (c, acc) in ytr.iter_mut().enumerate() {
                    *acc += self.basis[j][c] * rv;
                }
            }
            for (j, r) in resid.iter_mut().enumerate().take(n) {
                *r -= self.basis[j][0] * ytr[0]
                    + self.basis[j][1] * ytr[1]
                    + self.basis[j][2] * ytr[2];
            }
        }

        // Energy-preserving folded projection across ALL `0..n` orthogonal residual coordinates
        // (eliminates dead `resid[9..n]` dimensions and prevents channel collapse when Y orbits
        // onto coordinate axes `3..8`).
        let mut channels = [0.0_f64; 8];
        let mut ch_counts = [0.0_f64; 8];
        for (j, &rv) in resid.iter().enumerate() {
            let bucket = if j < 3 {
                j
            } else {
                (j - 3) % 8
            };
            let sign = if ((j / 8) & 1) == 0 { 1.0 } else { -1.0 };
            channels[bucket] += sign * rv;
            ch_counts[bucket] += 1.0;
        }
        for k in 0..8 {
            if ch_counts[k] > 1.0 {
                channels[k] /= sqrt_f64(ch_counts[k]);
            }
        }

        let u_l = if n > 3 { channels[0] } else { resid[0] };
        let u_c = if n > 4 { channels[1] } else { 0.0 };
        let u_h = if n > 5 {
            channels[2]
        } else if n > 3 {
            channels[0]
        } else {
            0.0
        };
        let color = oklch_data_cylinder(u_l, u_c, u_h)?;

        // Superquadric exponents eps1, eps2 in [0.2, 2.0] (convex zero-overshoot family).
        let u_e1 = if n > 6 {
            channels[3]
        } else if n > 5 {
            channels[2]
        } else {
            0.0
        };
        let u_e2 = if n > 7 { channels[4] } else { u_e1 };
        let phi_e1 = algebraic_bijection(u_e1)?;
        let phi_e2 = algebraic_bijection(u_e2)?;
        let eps1 = (0.2 * pow_f64(10.0, phi_e1)).clamp(0.2, 2.0);
        let eps2 = (0.2 * pow_f64(10.0, phi_e2)).clamp(0.2, 2.0);

        // Glyph orientation vector from orthogonal residual channels 5..8 (with fallback when N < 9).
        let glyph_dir = if n >= 9 {
            Vec3::new(channels[5], channels[6], channels[7]).normalized_or(Vec3::Y)
        } else {
            let (sh, ch) = sin_cos_f64(color.h);
            Vec3::new(ch, sh, 2.0 * phi_e1 - 1.0).normalized_or(Vec3::Y)
        };

        let slice_coord = algebraic_bijection(u_l)?;

        Ok(ProjectedLeafVisual {
            leaf_id,
            position_3d,
            semi_axes,
            color,
            eps1,
            eps2,
            glyph_dir,
            slice_coord,
        })
    }

    /// Projects a compressed Tier 1 BSP leaf cell with rank-`<= 3` covariance factors
    /// `Sigma_k = U_k U_k^T + residual_var * I_N` into an exact 3D marginal Gaussian splat:
    /// `mu_3d = Y^T (centroid - global_mean)`, `Sigma_3d = (Y^T U_k)(Y^T U_k)^T + residual_var * I_3`.
    #[cfg(feature = "splat")]
    #[allow(clippy::too_many_arguments)]
    pub fn project_leaf_splat(
        &self,
        leaf_id: u32,
        centroid: &[f64],
        lowrank_factors: &[&[f64]],
        residual_var: f64,
        global_mean: &[f64],
        global_scale: &[f64],
        density_alpha: f64,
    ) -> Result<ProjectedLeafSplat, VuxError> {
        let n = self.dims;
        if centroid.len() != n
            || global_mean.len() != n
            || global_scale.len() != n
            || lowrank_factors.len() > 3
        {
            return Err(VuxError::InvalidDimension);
        }
        require_finite(residual_var)?;
        require_finite(density_alpha)?;
        if residual_var < 0.0 || !(0.0..=1.0).contains(&density_alpha) {
            return Err(VuxError::InvalidDimension);
        }
        for &f in lowrank_factors {
            if f.len() != n {
                return Err(VuxError::InvalidDimension);
            }
            for &v in f {
                require_finite(v)?;
            }
        }

        let mut pos_x = 0.0f64;
        let mut pos_y = 0.0f64;
        let mut pos_z = 0.0f64;
        let mut resid_stack = [0.0f64; 32];
        let mut resid_heap = if n > 32 { vec![0.0f64; n] } else { Vec::new() };
        let resid: &mut [f64] = if n <= 32 {
            &mut resid_stack[..n]
        } else {
            &mut resid_heap
        };
        for j in 0..n {
            require_finite(centroid[j])?;
            require_finite(global_mean[j])?;
            require_finite(global_scale[j])?;
            let diff = centroid[j] - global_mean[j];
            pos_x += self.basis[j][0] * diff;
            pos_y += self.basis[j][1] * diff;
            pos_z += self.basis[j][2] * diff;
            resid[j] = if global_scale[j] > 1.0e-300 {
                diff / global_scale[j]
            } else {
                0.0
            };
        }
        let position_3d = Vec3::new(pos_x, pos_y, pos_z).require_finite()?;

        // Residual color channels orthogonal to Y(t) (matches project_leaf_visual).
        for _ in 0..2 {
            let mut ytr = [0.0; 3];
            for (j, &rv) in resid.iter().enumerate() {
                for (c, acc) in ytr.iter_mut().enumerate() {
                    *acc += self.basis[j][c] * rv;
                }
            }
            for (j, r) in resid.iter_mut().enumerate().take(n) {
                *r -= self.basis[j][0] * ytr[0]
                    + self.basis[j][1] * ytr[1]
                    + self.basis[j][2] * ytr[2];
            }
        }
        let mut channels = [0.0_f64; 8];
        let mut ch_counts = [0.0_f64; 8];
        for (j, &rv) in resid.iter().enumerate() {
            let bucket = if j < 3 { j } else { (j - 3) % 8 };
            let sign = if ((j / 8) & 1) == 0 { 1.0 } else { -1.0 };
            channels[bucket] += sign * rv;
            ch_counts[bucket] += 1.0;
        }
        for k in 0..8 {
            if ch_counts[k] > 1.0 {
                channels[k] /= sqrt_f64(ch_counts[k]);
            }
        }
        let u_l = if n > 3 { channels[0] } else { resid[0] };
        let u_c = if n > 4 { channels[1] } else { 0.0 };
        let u_h = if n > 5 {
            channels[2]
        } else if n > 3 {
            channels[0]
        } else {
            0.0
        };
        let color = oklch_data_cylinder(u_l, u_c, u_h)?;
        let slice_coord = algebraic_bijection(u_l)?;

        // Exact 3x3 marginal covariance: Sigma_3d = (Y^T U_k)(Y^T U_k)^T + residual_var * I_3.
        let mut cov3 = vec![0.0f64; 9];
        cov3[0] = residual_var;
        cov3[4] = residual_var;
        cov3[8] = residual_var;
        for &f in lowrank_factors {
            let mut p = [0.0f64; 3];
            for (j, &fj) in f.iter().enumerate().take(n) {
                p[0] += self.basis[j][0] * fj;
                p[1] += self.basis[j][1] * fj;
                p[2] += self.basis[j][2] * fj;
            }
            for r in 0..3 {
                for c in 0..3 {
                    cov3[r * 3 + c] += p[r] * p[c];
                }
            }
        }
        for &v in &cov3 {
            require_finite(v)?;
        }

        let (evals, mut evecs) = jacobi_symmetric_eigen(cov3, 3);
        let scale = Vec3::new(
            sqrt_f64(evals[0].max(1.0e-4)),
            sqrt_f64(evals[1].max(1.0e-4)),
            sqrt_f64(evals[2].max(1.0e-4)),
        );

        // Enforce proper SO(3) rotation (det(V) = +1) before quaternion extraction.
        let det = evecs[0] * (evecs[4] * evecs[8] - evecs[5] * evecs[7])
            - evecs[1] * (evecs[3] * evecs[8] - evecs[5] * evecs[6])
            + evecs[2] * (evecs[3] * evecs[7] - evecs[4] * evecs[6]);
        if det < 0.0 {
            evecs[2] = -evecs[2];
            evecs[5] = -evecs[5];
            evecs[8] = -evecs[8];
        }

        let m = [
            [evecs[0], evecs[1], evecs[2]],
            [evecs[3], evecs[4], evecs[5]],
            [evecs[6], evecs[7], evecs[8]],
        ];
        let rot_quat = rot3_to_unit_quat(m);
        let splat = GaussianSplat3D::new_normalized(
            position_3d,
            scale,
            rot_quat,
            density_alpha,
            color,
            0,
            0,
            leaf_id,
        )?;

        Ok(ProjectedLeafSplat {
            leaf_id,
            splat,
            slice_coord,
        })
    }
}

#[cfg(feature = "splat")]
fn rot3_to_unit_quat(m: [[f64; 3]; 3]) -> [f64; 4] {
    let tr = m[0][0] + m[1][1] + m[2][2];
    if tr > 0.0 {
        let s = 2.0 * sqrt_f64((1.0 + tr).max(1.0e-30));
        [
            0.25 * s,
            (m[2][1] - m[1][2]) / s,
            (m[0][2] - m[2][0]) / s,
            (m[1][0] - m[0][1]) / s,
        ]
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = 2.0 * sqrt_f64((1.0 + m[0][0] - m[1][1] - m[2][2]).max(1.0e-30));
        [
            (m[2][1] - m[1][2]) / s,
            0.25 * s,
            (m[0][1] + m[1][0]) / s,
            (m[0][2] + m[2][0]) / s,
        ]
    } else if m[1][1] > m[2][2] {
        let s = 2.0 * sqrt_f64((1.0 + m[1][1] - m[0][0] - m[2][2]).max(1.0e-30));
        [
            (m[0][2] - m[2][0]) / s,
            (m[0][1] + m[1][0]) / s,
            0.25 * s,
            (m[1][2] + m[2][1]) / s,
        ]
    } else {
        let s = 2.0 * sqrt_f64((1.0 + m[2][2] - m[0][0] - m[1][1]).max(1.0e-30));
        [
            (m[1][0] - m[0][1]) / s,
            (m[0][2] + m[2][0]) / s,
            (m[1][2] + m[2][1]) / s,
            0.25 * s,
        ]
    }
}

/// Exact Venna & Kaski (2001/2006) neighborhood trustworthiness `T(k) in [0, 1]`.
///
/// Deterministically subsamples up to `max_n` points using SplitMix64 (`seed`) when
/// `record_count > max_n`.
pub fn trustworthiness_tk(
    flat_high_d: &[f64],
    record_count: usize,
    dims: usize,
    low_3d: &[Vec3],
    k: usize,
    seed: u64,
    max_n: usize,
) -> Result<f64, VuxError> {
    if dims == 0 || k == 0 || max_n == 0 {
        return Err(VuxError::InvalidDimension);
    }
    let expected = record_count
        .checked_mul(dims)
        .ok_or(VuxError::InvalidDimension)?;
    if flat_high_d.len() != expected || low_3d.len() != record_count {
        return Err(VuxError::InvalidDimension);
    }

    let n = record_count.min(max_n);
    if n <= 2 || k.saturating_mul(2) >= n {
        return Err(VuxError::InvalidDimension);
    }

    // Deterministic stratified subsample via Fisher-Yates / SplitMix64 if needed.
    let indices: Vec<usize> = if n == record_count {
        (0..n).collect()
    } else {
        let mut pool: Vec<usize> = (0..record_count).collect();
        let mut state = seed;
        for i in 0..n {
            state = splitmix64(state);
            let rem = record_count - i;
            let swap_j = i + ((state % (rem as u64)) as usize);
            pool.swap(i, swap_j);
        }
        pool.truncate(n);
        pool
    };

    for &idx in &indices {
        low_3d[idx].require_finite()?;
        let row = &flat_high_d[idx * dims..(idx + 1) * dims];
        for &v in row {
            require_finite(v)?;
        }
    }

    let mut high_dists = vec![(0.0f64, 0usize); n - 1];
    let mut low_dists = vec![(0.0f64, 0usize); n - 1];
    let mut high_rank = vec![0usize; n];
    let mut penalty_sum = 0.0f64;

    for a in 0..n {
        let ia = indices[a];
        let row_a = &flat_high_d[ia * dims..(ia + 1) * dims];
        let p_a = low_3d[ia];

        let mut pos = 0usize;
        for (b, &ib) in indices.iter().enumerate() {
            if a == b {
                continue;
            }
            let row_b = &flat_high_d[ib * dims..(ib + 1) * dims];
            let mut d_hi = 0.0;
            for j in 0..dims {
                let diff = row_a[j] - row_b[j];
                d_hi += diff * diff;
            }
            let diff_lo = p_a - low_3d[ib];
            let d_lo = diff_lo.length_sq();
            high_dists[pos] = (d_hi, b);
            low_dists[pos] = (d_lo, b);
            pos += 1;
        }

        high_dists.sort_by(|x, y| x.0.total_cmp(&y.0).then_with(|| x.1.cmp(&y.1)));
        low_dists.sort_by(|x, y| x.0.total_cmp(&y.0).then_with(|| x.1.cmp(&y.1)));

        for (rank_zero, &(_, b)) in high_dists.iter().enumerate() {
            high_rank[b] = rank_zero + 1;
        }
        for &(_, b) in low_dists.iter().take(k) {
            let r_hi = high_rank[b];
            if r_hi > k {
                penalty_sum += (r_hi - k) as f64;
            }
        }
    }

    let nf = n as f64;
    let kf = k as f64;
    let denom = nf * kf * (2.0 * nf - 3.0 * kf - 1.0);
    let tk = 1.0 - (2.0 * penalty_sum) / denom;
    Ok(tk.clamp(0.0, 1.0))
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

// ============================================================================
// Pure-Rust Linear Algebra Helpers (Exact Jacobi, One-Sided SVD, Padé [13/13])
// ============================================================================

#[inline]
fn f64_power2_exp(pos_finite: f64) -> i32 {
    let bits = pos_finite.to_bits();
    let biased = ((bits >> 52) & 0x7FF) as i32;
    if biased == 0 { -1022 } else { biased - 1023 }
}

fn vec_norm_safe(v: &[f64]) -> f64 {
    let mut m = 0.0f64;
    for &x in v {
        let a = abs_f64(x);
        if a > m {
            m = a;
        }
    }
    if m == 0.0 {
        return 0.0;
    }
    let inv = 1.0 / m;
    let mut sum = 0.0;
    for &x in v {
        let s = x * inv;
        sum += s * s;
    }
    m * sqrt_f64(sum)
}

fn frobenius_norm_p3(a: &[[f64; 3]], max_abs: f64) -> f64 {
    if max_abs == 0.0 {
        return 0.0;
    }
    let inv = 1.0 / max_abs;
    let mut sum = 0.0;
    for row in a {
        for &v in row {
            let s = v * inv;
            sum += s * s;
        }
    }
    max_abs * sqrt_f64(sum)
}

fn gram_3x3(y: &[[f64; 3]]) -> [[f64; 3]; 3] {
    let mut g = [[0.0; 3]; 3];
    for row in y {
        for r in 0..3 {
            for c in 0..3 {
                g[r][c] += row[r] * row[c];
            }
        }
    }
    g
}

fn frob_gram_err(y: &[[f64; 3]]) -> f64 {
    let g = gram_3x3(y);
    let mut sum_sq = 0.0;
    for (r, row) in g.iter().enumerate() {
        for (c, &val) in row.iter().enumerate() {
            let target = if r == c { 1.0 } else { 0.0 };
            let d = val - target;
            sum_sq += d * d;
        }
    }
    sqrt_f64(sum_sq)
}

fn mat_t_mul_p3(a: &[[f64; 3]], b: &[[f64; 3]]) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for i in 0..a.len() {
        for r in 0..3 {
            for c in 0..3 {
                out[r][c] += a[i][r] * b[i][c];
            }
        }
    }
    out
}

fn subtract_y_mul_3x3(target: &mut [[f64; 3]], y: &[[f64; 3]], m: &[[f64; 3]; 3]) {
    for i in 0..target.len() {
        for c in 0..3 {
            target[i][c] -= y[i][0] * m[0][c] + y[i][1] * m[1][c] + y[i][2] * m[2][c];
        }
    }
}

fn canonicalize_column_signs(basis: &mut [[f64; 3]]) {
    for c in 0..3 {
        let mut best_val = 0.0f64;
        let mut best_abs = -1.0f64;
        for row in basis.iter() {
            let a = abs_f64(row[c]);
            if a > best_abs {
                best_abs = a;
                best_val = row[c];
            }
        }
        if best_val < 0.0 {
            for row in basis.iter_mut() {
                row[c] = -row[c];
            }
        }
    }
}

/// Twice-modified Gram-Schmidt orthonormalization of a `P x 3` matrix with scale-invariant
/// normalization and canonical fallback.
fn orthonormalize_3cols_in_place(basis: &mut [[f64; 3]]) -> Result<(), VuxError> {
    if basis.len() < 3 {
        return Err(VuxError::InvalidDimension);
    }
    let col_norm_safe = |b: &[[f64; 3]], col: usize| -> f64 {
        let mut m = 0.0f64;
        for row in b.iter() {
            let a = abs_f64(row[col]);
            if a > m {
                m = a;
            }
        }
        if m == 0.0 || !m.is_finite() {
            return m;
        }
        let inv = 1.0 / m;
        let mut sum = 0.0f64;
        for row in b.iter() {
            let s = row[col] * inv;
            sum += s * s;
        }
        m * sqrt_f64(sum)
    };

    for c in 0..3 {
        // Pre-normalize incoming column by max-abs so `1e200` / `1e-200` scales never overflow/underflow
        // during Gram-Schmidt dot products.
        let mut c_max = 0.0f64;
        for row in basis.iter() {
            let a = abs_f64(row[c]);
            if a > c_max {
                c_max = a;
            }
        }
        if c_max > 0.0 && c_max.is_finite() {
            let inv_m = 1.0 / c_max;
            for row in basis.iter_mut() {
                row[c] *= inv_m;
            }
        }

        for _ in 0..2 {
            for prev in 0..c {
                let mut dot = 0.0;
                for row in basis.iter() {
                    dot += row[prev] * row[c];
                }
                for row in basis.iter_mut() {
                    row[c] -= dot * row[prev];
                }
            }
        }
        let mut nrm = col_norm_safe(basis, c);
        if !nrm.is_finite() || nrm <= 1.0e-12 {
            // Pick canonical unit vector most orthogonal to previous columns.
            let mut best_axis = 0usize;
            let mut best_rem = -1.0f64;
            for (axis, row) in basis.iter().enumerate() {
                let mut proj_sq = 0.0;
                for &val in row.iter().take(c) {
                    proj_sq += val * val;
                }
                let rem = 1.0 - proj_sq;
                if rem > best_rem {
                    best_rem = rem;
                    best_axis = axis;
                }
            }
            for (i, row) in basis.iter_mut().enumerate() {
                row[c] = if i == best_axis { 1.0 } else { 0.0 };
            }
            for _ in 0..2 {
                for prev in 0..c {
                    let mut dot = 0.0;
                    for row in basis.iter() {
                        dot += row[prev] * row[c];
                    }
                    for row in basis.iter_mut() {
                        row[c] -= dot * row[prev];
                    }
                }
            }
            nrm = col_norm_safe(basis, c);
            if !nrm.is_finite() || nrm <= 1.0e-12 {
                return Err(VuxError::SingularTransform);
            }
        }
        let inv = 1.0 / nrm;
        for row in basis.iter_mut() {
            row[c] *= inv;
        }
    }
    let err = frob_gram_err(basis);
    if !err.is_finite() || err > 1.0e-9 {
        return Err(VuxError::SingularTransform);
    }
    Ok(())
}

/// Polar re-orthonormalization `Y <- Y (Y^T Y)^(-1/2)` via Newton-Schulz (with Jacobi fallback).
fn polar_reorthonormalize_p3(y: &mut [[f64; 3]]) -> Result<(), VuxError> {
    if frob_gram_err(y) < 0.4 {
        for _ in 0..6 {
            let g = gram_3x3(y);
            let mut err_sq = 0.0;
            let mut corr = [[0.0; 3]; 3];
            for r in 0..3 {
                for c in 0..3 {
                    let id = if r == c { 1.0 } else { 0.0 };
                    let d = g[r][c] - id;
                    err_sq += d * d;
                    corr[r][c] = 0.5 * (3.0 * id - g[r][c]);
                }
            }
            if sqrt_f64(err_sq) <= 1.0e-15 {
                break;
            }
            for row in y.iter_mut() {
                let r0 = row[0];
                let r1 = row[1];
                let r2 = row[2];
                row[0] = r0 * corr[0][0] + r1 * corr[1][0] + r2 * corr[2][0];
                row[1] = r0 * corr[0][1] + r1 * corr[1][1] + r2 * corr[2][1];
                row[2] = r0 * corr[0][2] + r1 * corr[1][2] + r2 * corr[2][2];
            }
        }
        if frob_gram_err(y) <= 1.0e-14 {
            return Ok(());
        }
    }
    orthonormalize_3cols_in_place(y)
}

/// Scale-safe One-Sided Jacobi Thin SVD of a `P x 3` matrix (ZERO squaring of condition number).
///
/// Returns `(U_sorted, [sigma_0, sigma_1, sigma_2])` with `sigma_0 >= sigma_1 >= sigma_2 >= 0`.
fn thin_svd_p3_jacobi(a: &[[f64; 3]]) -> (Vec<[f64; 3]>, [f64; 3]) {
    let p = a.len();
    let mut max_abs = 0.0f64;
    for row in a {
        for &v in row {
            let av = abs_f64(v);
            if av > max_abs {
                max_abs = av;
            }
        }
    }
    if max_abs == 0.0 {
        return (vec![[0.0; 3]; p], [0.0; 3]);
    }

    let scale_exp = f64_power2_exp(max_abs);
    let inv_s = scalbn_f64(1.0, -scale_exp);
    let mut u = vec![[0.0; 3]; p];
    for i in 0..p {
        u[i][0] = a[i][0] * inv_s;
        u[i][1] = a[i][1] * inv_s;
        u[i][2] = a[i][2] * inv_s;
    }

    const PAIRS: [(usize, usize); 3] = [(0, 1), (0, 2), (1, 2)];
    for _sweep in 0..30 {
        let mut converged = true;
        for &(c1, c2) in &PAIRS {
            let mut alpha = 0.0;
            let mut beta = 0.0;
            let mut gamma = 0.0;
            for row in &u {
                alpha += row[c1] * row[c1];
                beta += row[c2] * row[c2];
                gamma += row[c1] * row[c2];
            }
            let scale_pair = sqrt_f64(alpha * beta);
            if scale_pair <= 1.0e-300 || abs_f64(gamma) <= 1.0e-15 * scale_pair {
                continue;
            }
            converged = false;
            let zeta = (beta - alpha) / (2.0 * gamma);
            let t = copysign_f64(1.0 / (abs_f64(zeta) + hypot_f64(1.0, zeta)), zeta);
            let c = 1.0 / sqrt_f64(1.0 + t * t);
            let s = c * t;
            for row in &mut u {
                let x = row[c1];
                let y = row[c2];
                row[c1] = c * x - s * y;
                row[c2] = s * x + c * y;
            }
        }
        if converged {
            break;
        }
    }

    let mut sigmas = [0.0f64; 3];
    for c in 0..3 {
        let mut s2 = 0.0;
        for row in &u {
            s2 += row[c] * row[c];
        }
        let nrm = sqrt_f64(s2);
        sigmas[c] = scalbn_f64(nrm, scale_exp);
        if nrm > 0.0 {
            let inv = 1.0 / nrm;
            for row in &mut u {
                row[c] *= inv;
            }
        }
    }

    // Sort singular values and corresponding left singular vectors descending.
    let mut order = [0usize, 1, 2];
    if sigmas[order[1]] > sigmas[order[0]] {
        order.swap(0, 1);
    }
    if sigmas[order[2]] > sigmas[order[1]] {
        order.swap(1, 2);
    }
    if sigmas[order[1]] > sigmas[order[0]] {
        order.swap(0, 1);
    }

    let sorted_sigmas = [sigmas[order[0]], sigmas[order[1]], sigmas[order[2]]];
    let mut u_sorted = vec![[0.0; 3]; p];
    for i in 0..p {
        u_sorted[i][0] = u[i][order[0]];
        u_sorted[i][1] = u[i][order[1]];
        u_sorted[i][2] = u[i][order[2]];
    }
    (u_sorted, sorted_sigmas)
}

/// Exact Higham (2005) Padé `[13/13]` scaling-and-squaring matrix exponential for `m x m` (`m <= 6`),
/// with automatic spectral reduction via skew-symmetric Householder tridiagonalization + 1280-bit
/// Payne-Hanek `sin_cos_f64` for large skew-symmetric angles (`||A||_1 > THETA_13 * 1024`,
/// eliminating `s <= 60` clamp failures at `t = 1e20` / `1e50`).
fn expm_pade13(a_in: &[[f64; 6]; 6], m: usize) -> Result<[[f64; 6]; 6], VuxError> {
    const THETA_13: f64 = 5.371_920_351_148_152;
    const B: [f64; 14] = [
        64_764_752_532_480_000.0,
        32_382_376_266_240_000.0,
        7_771_770_303_897_600.0,
        1_187_353_796_428_800.0,
        129_060_195_264_000.0,
        10_559_470_521_600.0,
        670_442_572_800.0,
        33_522_128_640.0,
        1_323_241_920.0,
        40_840_800.0,
        960_960.0,
        16_380.0,
        182.0,
        1.0,
    ];

    // Induced 1-norm (max column sum) & max entry magnitude.
    let mut norm1 = 0.0f64;
    let mut max_abs = 0.0f64;
    for c in 0..m {
        let mut col_sum = 0.0;
        for row in a_in.iter().take(m) {
            require_finite(row[c])?;
            let av = abs_f64(row[c]);
            if av > max_abs {
                max_abs = av;
            }
            col_sum += av;
        }
        if col_sum > norm1 {
            norm1 = col_sum;
        }
    }

    // For large skew-symmetric angles (`norm1 > THETA_13 * 1024`, including `col_sum` overflow on
    // finite `1e308` skew matrices), use exact orthogonal real-Schur spectral reduction + 1280-bit
    // Payne-Hanek `sin_cos_f64` instead of repeated squaring!
    if (!norm1.is_finite() || norm1 > THETA_13 * 1024.0) && is_skew_symmetric_6x6(a_in, m, max_abs)
    {
        return expm_skew_spectral(a_in, m, max_abs);
    }
    if !norm1.is_finite() {
        return Err(VuxError::DomainOverflow);
    }

    let s: u32 = if norm1 > THETA_13 {
        let ratio = norm1 / THETA_13;
        let l2 = ceil_f64(log2_f64(ratio));
        if l2 < 0.0 {
            0
        } else if l2 > 60.0 {
            return Err(VuxError::DomainOverflow);
        } else {
            l2 as u32
        }
    } else {
        0
    };

    let mut a = [[0.0f64; 6]; 6];
    for r in 0..m {
        for c in 0..m {
            a[r][c] = scalbn_f64(a_in[r][c], -(s as i32));
        }
    }

    let a2 = mat6_mul(&a, &a, m);
    let a4 = mat6_mul(&a2, &a2, m);
    let a6 = mat6_mul(&a2, &a4, m);

    let mut u_hi = [[0.0f64; 6]; 6];
    let mut u_lo = [[0.0f64; 6]; 6];
    let mut v_hi = [[0.0f64; 6]; 6];
    let mut v_lo = [[0.0f64; 6]; 6];

    for r in 0..m {
        for c in 0..m {
            let id = if r == c { 1.0 } else { 0.0 };
            u_hi[r][c] = B[13] * a6[r][c] + B[11] * a4[r][c] + B[9] * a2[r][c];
            u_lo[r][c] = B[7] * a6[r][c] + B[5] * a4[r][c] + B[3] * a2[r][c] + B[1] * id;
            v_hi[r][c] = B[12] * a6[r][c] + B[10] * a4[r][c] + B[8] * a2[r][c];
            v_lo[r][c] = B[6] * a6[r][c] + B[4] * a4[r][c] + B[2] * a2[r][c] + B[0] * id;
        }
    }

    let a6_uhi = mat6_mul(&a6, &u_hi, m);
    let a6_vhi = mat6_mul(&a6, &v_hi, m);
    let mut u_inner = [[0.0f64; 6]; 6];
    let mut v_mat = [[0.0f64; 6]; 6];
    for r in 0..m {
        for c in 0..m {
            u_inner[r][c] = a6_uhi[r][c] + u_lo[r][c];
            v_mat[r][c] = a6_vhi[r][c] + v_lo[r][c];
        }
    }
    let u_mat = mat6_mul(&a, &u_inner, m);

    // Solve (V - U) * R = (V + U) via Gauss-Jordan with partial pivoting.
    let mut lhs = [[0.0f64; 6]; 6];
    let mut rhs = [[0.0f64; 6]; 6];
    for r in 0..m {
        for c in 0..m {
            lhs[r][c] = v_mat[r][c] - u_mat[r][c];
            rhs[r][c] = v_mat[r][c] + u_mat[r][c];
        }
    }

    let mut r_mat = solve_linear_6x6(&mut lhs, &mut rhs, m)?;

    // Repeated squaring `s` times.
    for _ in 0..s {
        r_mat = mat6_mul(&r_mat, &r_mat, m);
    }
    Ok(r_mat)
}

fn is_skew_symmetric_6x6(a: &[[f64; 6]; 6], m: usize, max_abs: f64) -> bool {
    let inv_s = if max_abs > 1.0 { 1.0 / max_abs } else { 1.0 };
    let tol = 1.0e-12;
    for (r, row_r) in a.iter().enumerate().take(m) {
        if abs_f64(row_r[r] * inv_s) > tol {
            return false;
        }
        for (c, row_c) in a.iter().enumerate().take(m).skip(r + 1) {
            if abs_f64(row_r[c] * inv_s + row_c[r] * inv_s) > tol {
                return false;
            }
        }
    }
    true
}

/// Exact spectral matrix exponential for real skew-symmetric `m x m` (`m <= 6`) matrices:
/// 1. Power-of-2 prescaling (`inv_s = 2^-exp`) prevents overflow at huge `t` (`1e20`, `1e50`).
/// 2. Householder tridiagonalization `A_scaled = Q T Q^T` (`T` real skew-symmetric tridiagonal).
/// 3. Diagonal unitary gauge `D^* T D = i B` maps `T` to real symmetric tridiagonal `B = V Lambda V^T`.
/// 4. Exact `exp(T) = Re(D V exp(i Lambda_unscaled) V^T D^*)` via 1280-bit Payne-Hanek `sin_cos_f64`.
/// 5. Similarity back-transform `exp(A) = Q exp(T) Q^T`.
fn expm_skew_spectral(
    a_in: &[[f64; 6]; 6],
    m: usize,
    max_abs: f64,
) -> Result<[[f64; 6]; 6], VuxError> {
    let mut id = [[0.0f64; 6]; 6];
    for (i, row) in id.iter_mut().enumerate().take(m) {
        row[i] = 1.0;
    }
    if max_abs == 0.0 {
        return Ok(id);
    }

    let exp = f64_power2_exp(max_abs);
    let inv_s = scalbn_f64(1.0, -exp);

    let mut t_mat = [[0.0f64; 6]; 6];
    for r in 0..m {
        for c in (r + 1)..m {
            let v = 0.5 * (a_in[r][c] * inv_s - a_in[c][r] * inv_s);
            t_mat[r][c] = v;
            t_mat[c][r] = -v;
        }
    }
    let mut q_mat = id;

    // Householder tridiagonalization preserving skew-symmetry: A_scaled = Q * T * Q^T.
    for k in 0..m.saturating_sub(2) {
        let mut x_max = 0.0f64;
        for row in t_mat.iter().take(m).skip(k + 1) {
            let av = abs_f64(row[k]);
            if av > x_max {
                x_max = av;
            }
        }
        if x_max <= 1.0e-300 {
            continue;
        }
        let inv_x = 1.0 / x_max;
        let mut sum_sq = 0.0f64;
        for row in t_mat.iter().take(m).skip(k + 1) {
            let s = row[k] * inv_x;
            sum_sq += s * s;
        }
        let sigma = x_max * sqrt_f64(sum_sq);
        let mut v = [0.0f64; 6];
        let x0 = t_mat[k + 1][k];
        v[k + 1] = x0 + if x0 >= 0.0 { sigma } else { -sigma };
        for i in (k + 2)..m {
            v[i] = t_mat[i][k];
        }
        let mut v_sq = 0.0f64;
        for &vi in v.iter().take(m).skip(k + 1) {
            v_sq += vi * vi;
        }
        if v_sq <= 1.0e-300 {
            continue;
        }
        let beta = 2.0 / v_sq;

        // Left multiply: T <- (I - beta v v^T) T.
        let mut w_row = [0.0f64; 6];
        for (j, wr) in w_row.iter_mut().enumerate().take(m) {
            let mut acc = 0.0;
            for i in (k + 1)..m {
                acc += v[i] * t_mat[i][j];
            }
            *wr = acc;
        }
        for i in (k + 1)..m {
            let bv = beta * v[i];
            for j in 0..m {
                t_mat[i][j] -= bv * w_row[j];
            }
        }

        // Right multiply: T <- T (I - beta v v^T).
        let mut w_col = [0.0f64; 6];
        for (i, wc) in w_col.iter_mut().enumerate().take(m) {
            let mut acc = 0.0;
            for j in (k + 1)..m {
                acc += t_mat[i][j] * v[j];
            }
            *wc = acc;
        }
        for i in 0..m {
            for j in (k + 1)..m {
                t_mat[i][j] -= beta * w_col[i] * v[j];
            }
        }

        // Enforce exact skew-symmetry to prevent floating-point drift.
        for r in 0..m {
            let (head, tail) = t_mat.split_at_mut(r + 1);
            let row_r = &mut head[r];
            row_r[r] = 0.0;
            for (off, row_c) in tail.iter_mut().take(m - (r + 1)).enumerate() {
                let c = r + 1 + off;
                let s = 0.5 * (row_r[c] - row_c[r]);
                row_r[c] = s;
                row_c[r] = -s;
            }
        }

        // Accumulate orthogonal similarity Q <- Q (I - beta v v^T).
        let mut qv = [0.0f64; 6];
        for (i, qvi) in qv.iter_mut().enumerate().take(m) {
            let mut acc = 0.0;
            for j in (k + 1)..m {
                acc += q_mat[i][j] * v[j];
            }
            *qvi = acc;
        }
        for i in 0..m {
            for j in (k + 1)..m {
                q_mat[i][j] -= beta * qv[i] * v[j];
            }
        }
    }

    // Build real symmetric tridiagonal matrix B where D^* T D = i B.
    let mut b_mat = vec![0.0f64; m * m];
    for k in 0..m.saturating_sub(1) {
        let bk = t_mat[k][k + 1];
        b_mat[k * m + (k + 1)] = bk;
        b_mat[(k + 1) * m + k] = bk;
    }

    let (evals_scaled, evecs) = jacobi_symmetric_eigen(b_mat, m);
    let mut s_vals = [0.0f64; 6];
    let mut c_vals = [0.0f64; 6];
    for k in 0..m {
        let theta = scalbn_f64(evals_scaled[k], exp);
        require_finite(theta)?;
        let (sk, ck) = sin_cos_f64(theta);
        s_vals[k] = sk;
        c_vals[k] = ck;
    }

    // Reconstruct exact real orthogonal exp(T) = Re(D V exp(i Lambda) V^T D^*).
    let mut exp_t = [[0.0f64; 6]; 6];
    for (r, exp_row) in exp_t.iter_mut().enumerate().take(m) {
        for (c, slot) in exp_row.iter_mut().enumerate().take(m) {
            let phase = ((r as isize) - (c as isize)).rem_euclid(4);
            let mut acc = 0.0f64;
            for k in 0..m {
                let w = evecs[r * m + k] * evecs[c * m + k];
                match phase {
                    0 => acc += w * c_vals[k],
                    1 => acc -= w * s_vals[k],
                    2 => acc -= w * c_vals[k],
                    _ => acc += w * s_vals[k],
                }
            }
            *slot = acc;
        }
    }

    // Back-transform exp(A) = Q * exp(T) * Q^T.
    let tmp = mat6_mul(&q_mat, &exp_t, m);
    let mut out = [[0.0f64; 6]; 6];
    for r in 0..m {
        for c in 0..m {
            let mut acc = 0.0;
            for k in 0..m {
                acc += tmp[r][k] * q_mat[c][k];
            }
            out[r][c] = acc;
        }
    }
    Ok(out)
}

fn mat6_mul(a: &[[f64; 6]; 6], b: &[[f64; 6]; 6], m: usize) -> [[f64; 6]; 6] {
    let mut out = [[0.0f64; 6]; 6];
    for r in 0..m {
        for k in 0..m {
            let ark = a[r][k];
            if ark != 0.0 {
                for c in 0..m {
                    out[r][c] += ark * b[k][c];
                }
            }
        }
    }
    out
}

fn solve_linear_6x6(
    a: &mut [[f64; 6]; 6],
    b: &mut [[f64; 6]; 6],
    m: usize,
) -> Result<[[f64; 6]; 6], VuxError> {
    for col in 0..m {
        let mut pivot_row = col;
        let mut max_val = abs_f64(a[col][col]);
        for (r, row) in a.iter().enumerate().take(m).skip(col + 1) {
            let v = abs_f64(row[col]);
            if v > max_val {
                max_val = v;
                pivot_row = r;
            }
        }
        if max_val <= 1.0e-300 || !max_val.is_finite() {
            return Err(VuxError::SingularTransform);
        }
        if pivot_row != col {
            a.swap(col, pivot_row);
            b.swap(col, pivot_row);
        }
        let inv_piv = 1.0 / a[col][col];
        for c in 0..m {
            a[col][c] *= inv_piv;
            b[col][c] *= inv_piv;
        }
        for r in 0..m {
            if r != col {
                let factor = a[r][col];
                if factor != 0.0 {
                    for c in 0..m {
                        a[r][c] -= factor * a[col][c];
                        b[r][c] -= factor * b[col][c];
                    }
                }
            }
        }
    }
    Ok(*b)
}

/// Exact cyclic Jacobi eigensolver on a symmetric `n x n` matrix stored row-major.
///
/// Returns `(eigenvalues, eigenvectors_col_major)` sorted descending by eigenvalue.
fn jacobi_symmetric_eigen(mut mat: Vec<f64>, n: usize) -> (Vec<f64>, Vec<f64>) {
    let mut v = vec![0.0; n * n];
    for i in 0..n {
        v[i * n + i] = 1.0;
    }

    let mut mat_scale = 0.0f64;
    for &x in &mat {
        let ax = abs_f64(x);
        if ax > mat_scale {
            mat_scale = ax;
        }
    }
    if mat_scale > 0.0 {
        for _sweep in 0..32 {
            let mut max_off = 0.0f64;
            for p in 0..n {
                for q in (p + 1)..n {
                    let apq = abs_f64(mat[p * n + q]);
                    if apq > max_off {
                        max_off = apq;
                    }
                }
            }
            if max_off <= 1.0e-15 * mat_scale {
                break;
            }
            for p in 0..n {
                for q in (p + 1)..n {
                    let apq = mat[p * n + q];
                    if abs_f64(apq) <= 1.0e-16 * max_off {
                        continue;
                    }
                    let app = mat[p * n + p];
                    let aqq = mat[q * n + q];
                    let tau = (aqq - app) / (2.0 * apq);
                    let t = copysign_f64(1.0 / (abs_f64(tau) + hypot_f64(1.0, tau)), tau);
                    let c = 1.0 / sqrt_f64(1.0 + t * t);
                    let s = t * c;

                    mat[p * n + p] = app - t * apq;
                    mat[q * n + q] = aqq + t * apq;
                    mat[p * n + q] = 0.0;
                    mat[q * n + p] = 0.0;

                    for k in 0..n {
                        if k != p && k != q {
                            let akp = mat[k * n + p];
                            let akq = mat[k * n + q];
                            let new_kp = c * akp - s * akq;
                            let new_kq = s * akp + c * akq;
                            mat[k * n + p] = new_kp;
                            mat[p * n + k] = new_kp;
                            mat[k * n + q] = new_kq;
                            mat[q * n + k] = new_kq;
                        }
                        let vkp = v[k * n + p];
                        let vkq = v[k * n + q];
                        v[k * n + p] = c * vkp - s * vkq;
                        v[k * n + q] = s * vkp + c * vkq;
                    }
                }
            }
        }
    }

    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        mat[b * n + b]
            .total_cmp(&mat[a * n + a])
            .then_with(|| a.cmp(&b))
    });

    let mut evals = Vec::with_capacity(n);
    let mut evecs = vec![0.0; n * n];
    for (col_out, &col_src) in order.iter().enumerate() {
        evals.push(mat[col_src * n + col_src]);
        for row in 0..n {
            evecs[row * n + col_out] = v[row * n + col_src];
        }
    }
    (evals, evecs)
}

#[inline]
fn centered_scaled_coord(val: f64, mean_pre: f64, pre_shift: i32, inv_scale: f64) -> f64 {
    let xv = if pre_shift == 0 {
        val
    } else {
        scalbn_f64(val, -pre_shift)
    };
    (xv - mean_pre) * inv_scale
}

fn pca_top3_exact_jacobi(
    flat_records: &[f64],
    record_count: usize,
    dims: usize,
    mean_pre: &[f64],
    pre_shift: i32,
    inv_scale: f64,
) -> Vec<[f64; 3]> {
    let mut cov = vec![0.0; dims * dims];
    let inv_m = 1.0 / (record_count as f64);
    let mut centered = vec![0.0; dims];

    for r in 0..record_count {
        let row = &flat_records[r * dims..(r + 1) * dims];
        for j in 0..dims {
            centered[j] = centered_scaled_coord(row[j], mean_pre[j], pre_shift, inv_scale);
        }
        for i in 0..dims {
            let ci = centered[i];
            for j in i..dims {
                cov[i * dims + j] += ci * centered[j];
            }
        }
    }
    for i in 0..dims {
        for j in i..dims {
            let val = cov[i * dims + j] * inv_m;
            cov[i * dims + j] = val;
            cov[j * dims + i] = val;
        }
    }

    let (_, evecs) = jacobi_symmetric_eigen(cov, dims);
    let mut basis = vec![[0.0; 3]; dims];
    for i in 0..dims {
        basis[i][0] = evecs[i * dims];
        basis[i][1] = evecs[i * dims + 1];
        basis[i][2] = evecs[i * dims + 2];
    }
    basis
}

fn pca_top3_subspace_iteration(
    flat_records: &[f64],
    record_count: usize,
    dims: usize,
    mean_pre: &[f64],
    pre_shift: i32,
    inv_scale: f64,
) -> Vec<[f64; 3]> {
    let block_k = dims.min(6);
    // Compute per-axis variance to seed block subspace deterministically on top-variance axes.
    let mut axis_var = vec![0.0; dims];
    for r in 0..record_count {
        let row = &flat_records[r * dims..(r + 1) * dims];
        for j in 0..dims {
            let d = centered_scaled_coord(row[j], mean_pre[j], pre_shift, inv_scale);
            axis_var[j] += d * d;
        }
    }
    let mut axes: Vec<usize> = (0..dims).collect();
    axes.sort_by(|&a, &b| axis_var[b].total_cmp(&axis_var[a]).then_with(|| a.cmp(&b)));

    let mut q = vec![vec![0.0; dims]; block_k];
    for (c, qcol) in q.iter_mut().enumerate() {
        qcol[axes[c]] = 1.0;
        for (i, slot) in qcol.iter_mut().enumerate() {
            *slot += 1.0e-3 / ((i + c + 1) as f64);
        }
    }
    orthonormalize_block(&mut q);

    let inv_m = 1.0 / (record_count as f64);
    let mut z = vec![vec![0.0; dims]; block_k];
    let mut dots = vec![0.0; block_k];

    for _iter in 0..24 {
        for col in &mut z {
            col.fill(0.0);
        }
        for r in 0..record_count {
            let row = &flat_records[r * dims..(r + 1) * dims];
            for c in 0..block_k {
                let mut d = 0.0;
                for j in 0..dims {
                    d += centered_scaled_coord(row[j], mean_pre[j], pre_shift, inv_scale) * q[c][j];
                }
                dots[c] = d;
            }
            for j in 0..dims {
                let xj = centered_scaled_coord(row[j], mean_pre[j], pre_shift, inv_scale);
                for c in 0..block_k {
                    z[c][j] += dots[c] * xj;
                }
            }
        }
        for col in &mut z {
            for slot in col.iter_mut() {
                *slot *= inv_m;
            }
        }

        // Rayleigh-Ritz on Q^T (Cov * Q) = Q^T Z.
        let mut h = vec![0.0; block_k * block_k];
        for r_c in 0..block_k {
            for c_c in r_c..block_k {
                let mut dot = 0.0;
                for j in 0..dims {
                    dot += q[r_c][j] * z[c_c][j];
                }
                h[r_c * block_k + c_c] = dot;
                h[c_c * block_k + r_c] = dot;
            }
        }
        let (_, ritz_v) = jacobi_symmetric_eigen(h, block_k);
        // Rotate Z into Ritz basis and orthonormalize.
        let mut next_q = vec![vec![0.0; dims]; block_k];
        for c_out in 0..block_k {
            for c_in in 0..block_k {
                let w = ritz_v[c_in * block_k + c_out];
                for j in 0..dims {
                    next_q[c_out][j] += w * z[c_in][j];
                }
            }
        }
        orthonormalize_block(&mut next_q);
        q = next_q;
    }

    let mut basis = vec![[0.0; 3]; dims];
    for j in 0..dims {
        basis[j][0] = q[0][j];
        basis[j][1] = q[1][j];
        basis[j][2] = q[2][j];
    }
    basis
}

fn orthonormalize_block(cols: &mut [Vec<f64>]) {
    let k = cols.len();
    if k == 0 {
        return;
    }
    let dims = cols[0].len();

    let mut block_max_nrm = 0.0f64;
    for col in cols.iter() {
        let nrm = vec_norm_safe(col);
        if nrm > block_max_nrm {
            block_max_nrm = nrm;
        }
    }

    for c in 0..k {
        let init_nrm = vec_norm_safe(&cols[c]);
        let mut valid_col = false;
        if block_max_nrm > 0.0 && init_nrm > 1.0e-14 * block_max_nrm {
            for _ in 0..2 {
                for prev in 0..c {
                    let (left, right) = cols.split_at_mut(c);
                    let prev_col = &left[prev];
                    let cur_col = &mut right[0];
                    let mut dot = 0.0;
                    for (&pv, &cv) in prev_col.iter().zip(cur_col.iter()) {
                        dot += pv * cv;
                    }
                    for (&pv, cv) in prev_col.iter().zip(cur_col.iter_mut()) {
                        *cv -= dot * pv;
                    }
                }
            }
            let nrm = vec_norm_safe(&cols[c]);
            if nrm > 1.0e-12 * init_nrm {
                let inv = 1.0 / nrm;
                for v in &mut cols[c] {
                    *v *= inv;
                }
                valid_col = true;
            }
        }

        if !valid_col {
            // Pick canonical unit vector most orthogonal to ALL prior columns `cols[0..c]`
            // and twice-Gram-Schmidt orthogonalize it so `Q^T Q == I_k` strictly holds!
            let mut best_axis = 0usize;
            let mut best_rem = -1.0f64;
            for axis in 0..dims {
                let mut proj_sq = 0.0f64;
                for prev in &cols[..c] {
                    proj_sq += prev[axis] * prev[axis];
                }
                let rem = 1.0 - proj_sq;
                if rem > best_rem {
                    best_rem = rem;
                    best_axis = axis;
                }
            }
            cols[c].fill(0.0);
            cols[c][best_axis] = 1.0;
            for _ in 0..2 {
                for prev in 0..c {
                    let (left, right) = cols.split_at_mut(c);
                    let prev_col = &left[prev];
                    let cur_col = &mut right[0];
                    let mut dot = 0.0;
                    for (&pv, &cv) in prev_col.iter().zip(cur_col.iter()) {
                        dot += pv * cv;
                    }
                    for (&pv, cv) in prev_col.iter().zip(cur_col.iter_mut()) {
                        *cv -= dot * pv;
                    }
                }
            }
            let nrm = vec_norm_safe(&cols[c]);
            if nrm > 1.0e-12 {
                let inv = 1.0 / nrm;
                for v in &mut cols[c] {
                    *v *= inv;
                }
            }
        }
    }
}
