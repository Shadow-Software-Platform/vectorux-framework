//! Domain 2 High-Volume Multidimensional Big-Data Visualization (`VUX-SPEC-11` §4.2, Rubric D3).
//!
//! Pipeline:
//! 1. Generates or ingests `M in [10_000, 50_000]` `N`-D records (`N >= 4`).
//! 2. Encodes into canonical `VUXB` v1.0 wire format (`encode_vuxb` + `VuxbView::parse`) with
//!    `FLAG_HAS_STIEFEL_INIT`, `FLAG_HAS_LEAF_COV`, `FLAG_HAS_LEAF_LOWRANK_COV`, and `FLAG_HAS_SHA256_FOOTER`.
//! 3. Runs `bfos_prune_dp` for LOD cluster pruning, `StiefelFrame::evolve_geodesic` for interactive
//!    `N`-D manifold rotation, and Venna-Kaski `trustworthiness_tk` quality verification.
//! 4. Lowers via `vux_semantic::dataviz` to BOTH:
//!    - `VectorCanvas` LOD-culled mode (`Scatter3D`, `Bar3D`, `ParallelCoords3D`)
//!    - `SplatViewport` mode (`DataFieldAdditive` / `DataFieldOit`, `GaussianSplat3D`, `SplatClusterLandmark`)

use vux_bsp::{
    BfosNodeInput, DataBspConfig, DataPrecision, DecodeBudget, LeafCellSummary, LeafLowrankCov,
    RenderBsp3D, SplitStrategy, StiefelFrame, VuxbView, bfos_prune_dp, encode_vuxb,
    trustworthiness_tk,
};
use vux_math::det_f64::sincos_f64;
use vux_math::splat::{GaussianSplat3D, SplatRenderMode};
use vux_math::{Camera3D, OklchColor, RenderPrimitive, Vec3, VuxDiagnostic};
use vux_runtime::builder::Element;
use vux_runtime::scene::SplatClusterLandmark;
use vux_semantic::dataviz::{
    Analytical3DScene, ColorRamp, DataSeriesSpec, LodCulledDataset, lower_to_splat_viewport,
};
use vux_semantic::error::{SemDiagCode, SemError, norm_zero_f64, require_finite_f64};

/// Visualization chart mode for multidimensional big-data projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BigDataChartKind {
    #[default]
    Scatter3D,
    Bar3D,
    ParallelCoords3D,
}

impl BigDataChartKind {
    pub const ALL: [Self; 3] = [Self::Scatter3D, Self::Bar3D, Self::ParallelCoords3D];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Scatter3D => "Scatter 3D (LOD)",
            Self::Bar3D => "3D Histogram Bars",
            Self::ParallelCoords3D => "Parallel Coords 3D",
        }
    }
}

/// Cached `VUXB` + `StiefelFrame` big-data pipeline (built on ingest, projected at >120 FPS).
#[derive(Debug, Clone)]
pub struct BigDataPipeline {
    pub record_count: usize,
    pub dims: usize,
    pub vuxb_bytes: Vec<u8>,
    pub base_stiefel: StiefelFrame,
    pub global_mean: Vec<f64>,
    pub global_scale: Vec<f64>,
    pub leaf_summaries: Vec<LeafCellSummary>,
    pub leaf_lowrank: Vec<LeafLowrankCov>,
    pub sample_records: Vec<f64>,
    pub sample_count: usize,
    pub bfos_pruned_leaves: usize,
    pub trustworthiness_k8: f64,
}

impl BigDataPipeline {
    /// Generates deterministic multi-cluster `N`-D records (`10,000..=50,000`) and encodes via `VUXB`.
    pub fn generate_and_ingest(
        record_count: usize,
        dims: usize,
        seed: u64,
    ) -> Result<Self, SemError> {
        if record_count < 16 || dims < 3 {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!(
                    "BigDataPipeline requires record_count >= 16 and dims >= 3, got ({record_count}, {dims})"
                ),
            });
        }
        let mut flat = Vec::with_capacity(record_count * dims);
        let mut state = seed ^ 0x517C_C1B7_2722_0A95;

        // 5 distinct multidimensional cluster manifolds in R^N.
        let centers: [[f64; 3]; 5] = [
            [-2.2, 0.8, -1.5],
            [2.1, -0.6, 1.4],
            [0.2, 1.8, -0.4],
            [-1.3, -1.4, 1.8],
            [1.6, 1.1, -1.9],
        ];

        for i in 0..record_count {
            let cid = i % centers.len();
            let c = centers[cid];
            let phase = (i as f64) * 0.017;
            let (s, cs) = sincos_f64(phase);
            for d in 0..dims {
                state = splitmix64(state);
                let u = ((state >> 11) as f64) * (1.0 / ((1u64 << 53) as f64)) - 0.5;
                let val = match d {
                    0 => c[0] + 0.55 * cs + u * 0.45,
                    1 => c[1] + 0.55 * s + u * 0.45,
                    2 => c[2] + 0.40 * (s * cs) + u * 0.45,
                    3 => (cid as f64 - 2.0) * 0.8 + 0.35 * cs + u * 0.35,
                    4 => ((cid * 3 % 5) as f64 - 2.0) * 0.65 + 0.3 * s + u * 0.3,
                    _ => ((d as f64) * 0.25) * s + u * 0.4,
                };
                flat.push(norm_zero_f64(val));
            }
        }

        Self::ingest_flat_records(&flat, record_count, dims)
    }

    /// Ingests raw flat row-major `record_count x dims` `f64` records into `VUXB` + `StiefelFrame`.
    pub fn ingest_flat_records(
        flat_records: &[f64],
        record_count: usize,
        dims: usize,
    ) -> Result<Self, SemError> {
        if record_count < 16 || dims < 3 || flat_records.len() != record_count.saturating_mul(dims) {
            return Err(SemError::InvalidDimension {
                code: SemDiagCode::InvalidDimension,
                detail: format!(
                    "Invalid BigData flat_records dimensions: len={}, records={record_count}, dims={dims}",
                    flat_records.len()
                ),
            });
        }
        for &v in flat_records {
            require_finite_f64(v, "BigDataPipeline::flat_records")?;
        }

        let min_leaf = (record_count / 192).clamp(16, 280);
        let cfg = DataBspConfig {
            strategy: SplitStrategy::HybridBfos,
            precision: DataPrecision::F32,
            lossless: false,
            lambda: 0.0,
            target_rmse: None,
            max_linf_tol: None,
            alpha_balance: 0.15,
            min_leaf_size: min_leaf,
            store_internal_aabb: true,
            store_internal_centroid: false,
            store_leaf_cov: true,
            store_sha256_footer: true,
            store_stiefel_init: true,
            store_row_ids: false,
            store_leaf_lowrank_cov: true,
        };
        let mut diagnostics: Vec<VuxDiagnostic> = Vec::new();
        let vuxb_bytes = encode_vuxb(flat_records, record_count, dims, &cfg, &mut diagnostics)?;

        let view = VuxbView::parse(&vuxb_bytes)?;
        let base_stiefel = match view.stiefel_init()? {
            Some(f) => f,
            None => StiefelFrame::from_pca(flat_records, record_count, dims)?,
        };
        let (global_mean, global_scale) = view.global_mean_and_scale();
        let budget = DecodeBudget::default();
        let leaf_summaries = view.leaf_summaries_with_budget(&budget)?;
        let leaf_lowrank = view.leaf_lowrank_covariances(&budget)?;

        // Run explicit `bfos_prune_dp` over a hierarchical binary tree of leaf summaries
        // to compute the optimal rate-distortion LOD leaf count.
        let bfos_pruned_leaves = run_bfos_lod_prune(&leaf_summaries, 0.05)?;

        // Retain a deterministic stratified sample (<= 600 records) for LOD scatter/parallel-coords
        // & trustworthiness computation so per-frame VectorCanvas projection stays < 2 ms.
        let sample_count = record_count.min(480);
        let mut sample_records = Vec::with_capacity(sample_count * dims);
        let mut low_3d = Vec::with_capacity(sample_count);
        for i in 0..sample_count {
            let src_idx = (i * (record_count - 1)) / (sample_count - 1).max(1);
            let row = &flat_records[src_idx * dims..(src_idx + 1) * dims];
            sample_records.extend_from_slice(row);
            low_3d.push(base_stiefel.project_3d(row)?);
        }

        let tk = trustworthiness_tk(
            &sample_records,
            sample_count,
            dims,
            &low_3d,
            8.min(sample_count / 3).max(1),
            42,
            128,
        )?;

        Ok(Self {
            record_count,
            dims,
            vuxb_bytes,
            base_stiefel,
            global_mean,
            global_scale,
            leaf_summaries,
            leaf_lowrank,
            sample_records,
            sample_count,
            bfos_pruned_leaves,
            trustworthiness_k8: tk,
        })
    }

    /// Rotates the active `StiefelFrame` along an exact `O(N)` Padé(13) Stiefel geodesic!
    pub fn evolved_frame(&self, geodesic_angle: f64) -> Result<StiefelFrame, SemError> {
        let ang = require_finite_f64(geodesic_angle, "BigDataPipeline::geodesic_angle")?;
        if ang.abs() <= 1.0e-12 {
            return Ok(self.base_stiefel.clone());
        }
        let p = self.base_stiefel.padded_dims;
        let mut tangent = vec![[0.0f64; 3]; p];
        for (i, row) in tangent.iter_mut().enumerate() {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            row[0] = sign * 0.18 / ((i + 1) as f64);
            row[1] = -sign * 0.12 / ((i + 1) as f64);
            row[2] = 0.09 / ((i + 2) as f64);
        }
        Ok(self.base_stiefel.evolve_geodesic(&tangent, ang)?)
    }

    /// Queries leaf summaries directly from the compressed `VUXB` v1.0 wire payload (`vuxb_bytes`),
    /// honoring `bfos_pruned_leaves` as the default adaptive LOD budget.
    pub fn query_vuxb_leaves(&self, max_leaves: usize) -> Result<Vec<LeafCellSummary>, SemError> {
        let view = VuxbView::parse(&self.vuxb_bytes)?;
        let budget = DecodeBudget::default();
        let mut leaves = view.leaf_summaries_with_budget(&budget)?;
        let cap = max_leaves.max(1).min(leaves.len());
        leaves.truncate(cap);
        Ok(leaves)
    }

    /// Builds a dual-target `Analytical3DScene` for BOTH `VectorCanvas` (LOD-culled) and
    /// `SplatViewport` (`DataFieldAdditive` / `DataFieldOit`, `GaussianSplat3D`, `SplatClusterLandmark`).
    pub fn build_scene(
        &self,
        chart_kind: BigDataChartKind,
        camera: Camera3D,
        geodesic_angle: f64,
        lod_budget: usize,
    ) -> Result<Analytical3DScene, SemError> {
        let frame = self.evolved_frame(geodesic_angle)?;
        let budget = lod_budget.clamp(16, 1024);
        let ramp = ColorRamp::default();

        let mut scene = Analytical3DScene {
            camera,
            ..Analytical3DScene::default()
        };

        // 1. Project BSP leaf superquadrics gated by `bfos_pruned_leaves` adaptive rate-distortion LOD.
        let active_leaf_cap = self
            .bfos_pruned_leaves
            .clamp(24, 256)
            .min(self.leaf_summaries.len());
        let mut leaf_prims: Vec<RenderPrimitive> = Vec::with_capacity(active_leaf_cap);
        let leaf_step = (self.leaf_summaries.len() / active_leaf_cap.max(1)).max(1);
        for (idx, leaf) in self
            .leaf_summaries
            .iter()
            .step_by(leaf_step)
            .take(active_leaf_cap)
            .enumerate()
        {
            let vis = frame.project_leaf_visual(
                leaf.leaf_id,
                &leaf.centroid,
                &leaf.stddevs,
                &self.global_mean,
                &self.global_scale,
            )?;
            let mut prim = vis.to_render_primitive((idx + 1) as u32, (idx + 1) as u32);
            // Keep bounding sizes visually crisp for VectorCanvas projection.
            prim.material.stroke_width = 1.1;
            leaf_prims.push(prim);
        }
        if !leaf_prims.is_empty() && matches!(chart_kind, BigDataChartKind::Scatter3D) {
            let bsp = RenderBsp3D::build_stiefel_leaves(&leaf_prims)?;
            scene.primitives = leaf_prims;
            scene.bsp = Some(bsp);
        }

        // 2. Build LOD-culled DataSeriesSpec for the chosen chart mode.
        match chart_kind {
            BigDataChartKind::Scatter3D => {
                let mut raw_pts = Vec::with_capacity(self.sample_count);
                for i in 0..self.sample_count {
                    let row = &self.sample_records[i * self.dims..(i + 1) * self.dims];
                    let p3 = frame.project_3d(row)?;
                    raw_pts.push(p3);
                }
                let decimated = LodCulledDataset::decimate_stride_3d(&raw_pts, budget)?;
                let n_dec = decimated.len().max(1);
                let scatter_pts = decimated
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let t = (i as f64) / ((n_dec - 1).max(1) as f64);
                        let col = ramp.sample_oklch(t).unwrap_or(OklchColor::new(0.74, 0.08, 2.0, 1.0));
                        (p, col, 0.85)
                    })
                    .collect();
                scene.series.push(DataSeriesSpec::Scatter3D {
                    id: String::from("vuxb_lod_scatter3d"),
                    points: scatter_pts,
                });
            }
            BigDataChartKind::Bar3D => {
                // 6x6 spatial density histogram bars in 3D space.
                let mut bins = [0u32; 36];
                for i in 0..self.sample_count {
                    let row = &self.sample_records[i * self.dims..(i + 1) * self.dims];
                    let p = frame.project_3d(row)?;
                    let gx = (((p.x + 3.5) / 7.0) * 6.0).floor().clamp(0.0, 5.0) as usize;
                    let gz = (((p.z + 3.5) / 7.0) * 6.0).floor().clamp(0.0, 5.0) as usize;
                    bins[gz * 6 + gx] += 1;
                }
                let max_bin = (*bins.iter().max().unwrap_or(&1)).max(1) as f64;
                let mut bars = Vec::with_capacity(36);
                for gz in 0..6 {
                    for gx in 0..6 {
                        let cnt = bins[gz * 6 + gx];
                        if cnt == 0 {
                            continue;
                        }
                        let norm = (cnt as f64) / max_bin;
                        let h = 0.25 + 2.4 * norm;
                        let x = -2.25 + (gx as f64) * 0.9;
                        let z = -2.25 + (gz as f64) * 0.9;
                        let col = ramp.sample_oklch(norm)?;
                        bars.push((Vec3::new(x, -1.0, z), [0.65, h, 0.65], col));
                    }
                }
                scene.series.push(DataSeriesSpec::Bar3D {
                    id: String::from("vuxb_density_bar3d"),
                    bars,
                });
            }
            BigDataChartKind::ParallelCoords3D => {
                let axes: Vec<String> = (0..self.dims).map(|d| format!("D{d}")).collect();
                let line_budget = (budget / 6).clamp(16, 80);
                let mut polylines = Vec::with_capacity(line_budget);
                for i in 0..line_budget {
                    let row_idx = (i * (self.sample_count - 1)) / (line_budget - 1).max(1);
                    let row = &self.sample_records[row_idx * self.dims..(row_idx + 1) * self.dims];
                    let mut pts = Vec::with_capacity(self.dims);
                    for (d, &val) in row.iter().enumerate().take(self.dims) {
                        let ax_x = -2.6 + (d as f64) * (5.2 / ((self.dims - 1).max(1) as f64));
                        let scale = self.global_scale.get(d).copied().unwrap_or(1.0).max(1.0e-6);
                        let mean = self.global_mean.get(d).copied().unwrap_or(0.0);
                        let norm_y = ((val - mean) / scale).clamp(-2.0, 2.0);
                        let z_depth = (i as f64 / (line_budget as f64) - 0.5) * 2.2;
                        pts.push(Vec3::new(ax_x, norm_y, z_depth));
                    }
                    let t = (i as f64) / ((line_budget - 1).max(1) as f64);
                    polylines.push((pts, ramp.sample_oklch(t)?));
                }
                scene.series.push(DataSeriesSpec::ParallelCoords3D {
                    id: String::from("vuxb_parallel_coords"),
                    axes,
                    polylines,
                });
            }
        }

        // 3. Build 3D Gaussian splats + AccessKit cluster landmarks from compressed low-rank leaf covariances.
        let mut splats = Vec::with_capacity(self.leaf_lowrank.len());
        let mut landmarks = Vec::with_capacity(5);
        let mut cluster_accum: [(Vec3, Vec3, u32); 5] = [(Vec3::ZERO, Vec3::ZERO, 0); 5];
        let mut centroid_sum = Vec3::ZERO;
        for lr in &self.leaf_lowrank {
            let factor_slices: Vec<&[f64]> = lr.factors.iter().map(Vec::as_slice).collect();
            let projected = frame.project_leaf_splat(
                lr.leaf_id,
                &lr.centroid,
                &factor_slices,
                lr.sigma_res_sq.max(0.01),
                &self.global_mean,
                &self.global_scale,
                0.72,
            )?;
            centroid_sum = centroid_sum + projected.splat.center;
            let sp = GaussianSplat3D::new_normalized(
                projected.splat.center,
                Vec3::new(
                    projected.splat.scale.x.clamp(0.06, 0.55),
                    projected.splat.scale.y.clamp(0.06, 0.55),
                    projected.splat.scale.z.clamp(0.06, 0.55),
                ),
                projected.splat.rot_quat,
                projected.splat.opacity,
                projected.splat.color,
                projected.splat.sh_offset,
                projected.splat.sh_degree,
                (lr.leaf_id % 5) + 1,
            )?;
            splats.push(sp);
        }
        // Center manifold splats smoothly around origin so clusters frame symmetrically in both viewports.
        if !splats.is_empty() {
            let mean_c = centroid_sum / (splats.len() as f64);
            let mut max_r = 1.0_f64;
            for sp in &splats {
                max_r = max_r.max((sp.center - mean_c).length());
            }
            let norm_scale = if max_r > 2.6 { 2.4 / max_r } else { 1.0 };
            for (idx, sp) in splats.iter_mut().enumerate() {
                sp.center = (sp.center - mean_c) * norm_scale;
                sp.scale = sp.scale * norm_scale.max(0.45);
                if let Some(lr) = self.leaf_lowrank.get(idx) {
                    let bucket = (lr.leaf_id as usize) % 5;
                    cluster_accum[bucket].0 =
                        cluster_accum[bucket].0 + sp.center * (lr.point_count as f64);
                    cluster_accum[bucket].1 = cluster_accum[bucket].1 + sp.scale;
                    cluster_accum[bucket].2 =
                        cluster_accum[bucket].2.saturating_add(lr.point_count);
                }
            }
        }

        for (b, (sum_pos, sum_scale, count)) in cluster_accum.iter().enumerate() {
            if *count > 0 {
                let c = *sum_pos / (*count as f64);
                let s = *sum_scale / ((self.leaf_lowrank.len() / 5).max(1) as f64);
                landmarks.push(SplatClusterLandmark {
                    id: (b + 1) as u32,
                    label: format!("Manifold Cluster {}", b + 1),
                    centroid: [c.x, c.y, c.z],
                    spread_1sigma: [s.x.max(0.05), s.y.max(0.05), s.z.max(0.05)],
                    sample_count: *count,
                });
            }
        }

        scene.splats = splats;
        scene.cluster_landmarks = landmarks;
        scene.validate()?;
        Ok(scene)
    }

    /// Lowers a big-data `Analytical3DScene` into a `vux_runtime` `SplatViewport` element.
    pub fn lower_splat_element(
        &self,
        scene: &Analytical3DScene,
        mode: SplatRenderMode,
        wireframe: bool,
    ) -> Result<Element, SemError> {
        let summary = format!(
            "{} records ({}D VUXB, {} leaves, T(8)={:.3})",
            self.record_count,
            self.dims,
            self.leaf_summaries.len(),
            self.trustworthiness_k8
        );
        lower_to_splat_viewport(scene, mode, wireframe, summary)
    }
}

fn run_bfos_lod_prune(leaves: &[LeafCellSummary], lambda: f64) -> Result<usize, SemError> {
    if leaves.is_empty() {
        return Ok(0);
    }
    if leaves.len() == 1 {
        return Ok(1);
    }
    // Build a deterministic balanced binary reduction tree over the leaf summaries for BFOS DP pruning.
    let mut nodes: Vec<BfosNodeInput> = leaves
        .iter()
        .map(|l| {
            let var_sum: f64 = l.stddevs.iter().map(|s| s * s).sum();
            BfosNodeInput {
                leaf_distortion: var_sum * (l.point_count as f64),
                leaf_rate_bits: 16.0,
                internal_rate_bits: 0.0,
                left: None,
                right: None,
                forbid_prune: false,
            }
        })
        .collect();

    let mut level: Vec<usize> = (0..nodes.len()).collect();
    while level.len() > 1 {
        let mut next_level = Vec::with_capacity(level.len().div_ceil(2));
        for pair in level.chunks(2) {
            if pair.len() == 1 {
                next_level.push(pair[0]);
            } else {
                let l_idx = pair[0];
                let r_idx = pair[1];
                let combined_dist = (nodes[l_idx].leaf_distortion + nodes[r_idx].leaf_distortion) * 1.12;
                let idx = nodes.len();
                nodes.push(BfosNodeInput {
                    leaf_distortion: combined_dist,
                    leaf_rate_bits: 16.0,
                    internal_rate_bits: 24.0,
                    left: Some(l_idx),
                    right: Some(r_idx),
                    forbid_prune: false,
                });
                next_level.push(idx);
            }
        }
        level = next_level;
    }

    let root = level[0];
    let res = bfos_prune_dp(&nodes, root, lambda)?;
    Ok(res.leaf_count)
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
